use crate::atomic::{atomic_write_bytes, atomic_write_json};
use crate::safety::{
    is_inside_vault, is_vault_dir, should_exclude_dir, should_exclude_file, validate_safe_filename,
    validate_target_directory, VAULT_INDEX_FILE, VAULT_MARKER_FILE,
};
use crate::state::{KnownVaultRef, StateStore};
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chrono::{DateTime, Utc};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use uuid::Uuid;
use walkdir::WalkDir;
use zeroize::{Zeroize, Zeroizing};

pub const CHUNK_SIZE: usize = 1024 * 1024; // 1 MiB streaming chunks
pub const MAX_PREVIEW_BYTES: u64 = 35 * 1024 * 1024; // 35 MiB in-memory preview guard

const BLOB_MAGIC: &[u8; 8] = b"FNVLT001";
const INDEX_MAGIC: &[u8; 8] = b"FNIDX001";
const RECOVERY_ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KdfParams {
    pub algorithm: String,
    pub m_cost_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl Default for KdfParams {
    fn default() -> Self {
        Self {
            algorithm: "argon2id".to_string(),
            #[cfg(not(test))]
            m_cost_kib: 65_536, // 64 MiB memory-hard cost in production
            #[cfg(test)]
            m_cost_kib: 16_384, // 16 MiB in unit tests for fast suite execution
            t_cost: 3,
            p_cost: 1,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WrappedKeySlot {
    pub salt_b64: String,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultHeaderFile {
    pub format: String,
    pub version: u32,
    pub vault_id: String,
    pub name: String,
    pub created_at: String,
    pub kdf: KdfParams,
    pub password_slot: WrappedKeySlot,
    pub recovery_slot: WrappedKeySlot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultEntry {
    pub id: String,
    pub original_name: String,
    pub size_bytes: u64,
    pub mime_type: String,
    pub added_at: String,
    pub modified_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VaultIndex {
    version: u32,
    vault_id: String,
    entries: Vec<VaultEntry>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultSummary {
    pub id: String,
    pub name: String,
    pub path: String,
    pub unlocked: bool,
    pub missing_on_disk: bool,
    pub last_opened_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultCreateResponse {
    pub vault: VaultSummary,
    pub recovery_key: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultDetail {
    pub vault: VaultSummary,
    pub entries: Vec<VaultEntry>,
}

fn create_private_temp_dir(dir: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true).mode(0o700);
        builder
            .create(dir)
            .map_err(|e| format!("Failed creating private temporary folder: {}", e))?;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("Failed setting private permissions on temporary folder: {}", e))?;
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(dir)
            .map_err(|e| format!("Failed creating private temporary folder: {}", e))?;
    }
    Ok(())
}

fn best_effort_remove_temp_file(path: &Path) {
    if path.is_file() {
        let _ = OpenOptions::new().write(true).truncate(true).open(path);
        let _ = fs::remove_file(path);
    }
}

struct UnlockedSession {
    vault_path: PathBuf,
    dek: Zeroizing<[u8; 32]>,
    last_activity: Instant,
    temp_session_dir: Option<PathBuf>,
    temp_opened_files: Vec<PathBuf>,
}

impl Drop for UnlockedSession {
    fn drop(&mut self) {
        for temp_file in self.temp_opened_files.drain(..) {
            best_effort_remove_temp_file(&temp_file);
        }
        if let Some(ref dir) = self.temp_session_dir {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

pub struct VaultSessionManager {
    sessions: Mutex<HashMap<String, UnlockedSession>>,
}

impl Default for VaultSessionManager {
    fn default() -> Self {
        Self::new()
    }
}

impl VaultSessionManager {
    pub fn new() -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
        }
    }

    pub fn is_unlocked(&self, vault_id: &str) -> bool {
        self.sessions
            .lock()
            .map(|g| g.contains_key(vault_id))
            .unwrap_or(false)
    }

    pub fn insert_session(&self, vault_id: String, vault_path: PathBuf, dek: Zeroizing<[u8; 32]>) {
        if let Ok(mut guard) = self.sessions.lock() {
            guard.insert(
                vault_id,
                UnlockedSession {
                    vault_path,
                    dek,
                    last_activity: Instant::now(),
                    temp_session_dir: None,
                    temp_opened_files: Vec::new(),
                },
            );
        }
    }

    /// Clones DEK inside a `Zeroizing` wrapper and refreshes `last_activity`.
    pub fn obtain_dek(&self, vault_id: &str) -> Result<(PathBuf, Zeroizing<[u8; 32]>), String> {
        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| "Vault session lock poisoned.".to_string())?;

        let session = guard
            .get_mut(vault_id)
            .ok_or_else(|| "Vault is locked. Please unlock it first.".to_string())?;

        session.last_activity = Instant::now();
        Ok((session.vault_path.clone(), session.dek.clone()))
    }

    /// Clones DEK and ensures a private `0700` per-session temporary directory exists for external opens.
    pub fn obtain_dek_and_temp_dir(
        &self,
        vault_id: &str,
    ) -> Result<(PathBuf, Zeroizing<[u8; 32]>, PathBuf), String> {
        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| "Vault session lock poisoned.".to_string())?;

        let session = guard
            .get_mut(vault_id)
            .ok_or_else(|| "Vault is locked. Please unlock it first.".to_string())?;

        let temp_root = match &session.temp_session_dir {
            Some(existing) => {
                if !existing.exists() {
                    create_private_temp_dir(existing)?;
                }
                existing.clone()
            }
            None => {
                let dir = std::env::temp_dir()
                    .join(format!("filenest-session-{}", Uuid::new_v4().simple()));
                create_private_temp_dir(&dir)?;
                session.temp_session_dir = Some(dir.clone());
                dir
            }
        };

        session.last_activity = Instant::now();
        Ok((session.vault_path.clone(), session.dek.clone(), temp_root))
    }

    /// Tracks a decrypted temporary file inside the active session so it is automatically wiped
    /// when the vault locks or FileNest exits. Cleans up immediately if the vault locked mid-open.
    pub fn register_temp_file(
        &self,
        vault_id: &str,
        temp_file: PathBuf,
        entry_temp_dir: &Path,
    ) -> Result<(), String> {
        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| "Vault session lock poisoned.".to_string())?;

        if let Some(session) = guard.get_mut(vault_id) {
            session.last_activity = Instant::now();
            if !session.temp_opened_files.contains(&temp_file) {
                session.temp_opened_files.push(temp_file);
            }
            Ok(())
        } else {
            best_effort_remove_temp_file(&temp_file);
            let _ = fs::remove_dir_all(entry_temp_dir);
            Err("Vault was locked while opening the file.".to_string())
        }
    }

    pub fn touch(&self, vault_id: &str) {
        if let Ok(mut guard) = self.sessions.lock() {
            if let Some(s) = guard.get_mut(vault_id) {
                s.last_activity = Instant::now();
            }
        }
    }

    /// Removes and zeroizes a specific vault's DEK from RAM and deletes all session temp files.
    pub fn lock_vault(&self, vault_id: &str) -> bool {
        if let Ok(mut guard) = self.sessions.lock() {
            return guard.remove(vault_id).is_some();
        }
        false
    }

    /// Zeroizes and drops all unlocked vault DEKs in RAM and cleans up all session temp files.
    pub fn lock_all(&self) {
        if let Ok(mut guard) = self.sessions.lock() {
            guard.clear();
        }
    }

    /// Locks any sessions inactive for `>= timeout`, returning the locked vault IDs (and cleaning up their temp files).
    pub fn sweep_expired(&self, timeout: Duration) -> Vec<String> {
        let mut expired = Vec::new();
        if let Ok(mut guard) = self.sessions.lock() {
            let now = Instant::now();
            guard.retain(|id, session| {
                if now.duration_since(session.last_activity) >= timeout {
                    expired.push(id.clone());
                    false
                } else {
                    true
                }
            });
        }
        expired
    }
}

fn derive_kek_argon2id(
    secret: &[u8],
    salt: &[u8],
    params_cfg: &KdfParams,
) -> Result<Zeroizing<[u8; 32]>, String> {
    let params = Params::new(
        params_cfg.m_cost_kib,
        params_cfg.t_cost,
        params_cfg.p_cost,
        Some(32),
    )
    .map_err(|e| format!("Invalid key derivation parameters: {}", e))?;

    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut out = Zeroizing::new([0u8; 32]);
    argon2
        .hash_password_into(secret, salt, out.as_mut())
        .map_err(|e| format!("Key derivation failed: {}", e))?;
    Ok(out)
}

fn wrap_dek(
    dek: &[u8; 32],
    secret: &[u8],
    kdf: &KdfParams,
    aad: &[u8],
) -> Result<WrappedKeySlot, String> {
    let mut salt = [0u8; 16];
    let mut nonce_bytes = [0u8; 12];
    OsRng.fill_bytes(&mut salt);
    OsRng.fill_bytes(&mut nonce_bytes);

    let kek = derive_kek_argon2id(secret, &salt, kdf)?;
    let cipher = Aes256Gcm::new_from_slice(kek.as_ref())
        .map_err(|_| "Failed to initialize key wrapping cipher.".to_string())?;

    let ciphertext = cipher
        .encrypt(
            Nonce::from_slice(&nonce_bytes),
            Payload { msg: dek, aad },
        )
        .map_err(|_| "Failed to wrap vault encryption key.".to_string())?;

    Ok(WrappedKeySlot {
        salt_b64: B64.encode(salt),
        nonce_b64: B64.encode(nonce_bytes),
        ciphertext_b64: B64.encode(ciphertext),
    })
}

fn unwrap_dek(
    slot: &WrappedKeySlot,
    secret: &[u8],
    kdf: &KdfParams,
    aad: &[u8],
) -> Result<Zeroizing<[u8; 32]>, String> {
    let salt = B64
        .decode(&slot.salt_b64)
        .map_err(|_| "Corrupted vault key salt.".to_string())?;
    let nonce_bytes = B64
        .decode(&slot.nonce_b64)
        .map_err(|_| "Corrupted vault key nonce.".to_string())?;
    if nonce_bytes.len() != 12 {
        return Err("Invalid vault key nonce length.".to_string());
    }
    let ciphertext = B64
        .decode(&slot.ciphertext_b64)
        .map_err(|_| "Corrupted vault wrapped key.".to_string())?;

    let kek = derive_kek_argon2id(secret, &salt, kdf)?;
    let cipher = Aes256Gcm::new_from_slice(kek.as_ref())
        .map_err(|_| "Failed to initialize key unwrapping cipher.".to_string())?;

    let mut decrypted = Zeroizing::new(
        cipher
            .decrypt(
                Nonce::from_slice(&nonce_bytes),
                Payload {
                    msg: &ciphertext,
                    aad,
                },
            )
            .map_err(|_| "ERR_AUTH_FAILED: Incorrect password or Recovery Key.".to_string())?,
    );

    if decrypted.len() != 32 {
        return Err("Invalid unwrapped vault key length.".to_string());
    }

    let mut dek = Zeroizing::new([0u8; 32]);
    dek.copy_from_slice(&decrypted);
    decrypted.zeroize();
    Ok(dek)
}

/// Generates a 160-bit CSPRNG human-readable Recovery Key formatted in 8 groups of 4 characters.
fn generate_recovery_key() -> Zeroizing<String> {
    let mut raw = Zeroizing::new([0u8; 32]);
    OsRng.fill_bytes(raw.as_mut());

    let mut formatted = String::with_capacity(39);
    for (i, byte) in raw.iter().enumerate() {
        if i > 0 && i % 4 == 0 {
            formatted.push('-');
        }
        // `256` is evenly divisible by `32` (8 * 32 = 256), so `byte & 0x1F` has zero modulo bias!
        let idx = (byte & 0x1F) as usize;
        formatted.push(RECOVERY_ALPHABET[idx] as char);
    }
    Zeroizing::new(formatted)
}

fn normalize_recovery_key(input: &str) -> Zeroizing<Vec<u8>> {
    let cleaned: String = input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    Zeroizing::new(cleaned.into_bytes())
}

fn password_slot_aad(vault_id: &str) -> Vec<u8> {
    format!("filenest-vault-v1:password:{}", vault_id).into_bytes()
}

fn recovery_slot_aad(vault_id: &str) -> Vec<u8> {
    format!("filenest-vault-v1:recovery:{}", vault_id).into_bytes()
}

fn index_aad(vault_id: &str) -> Vec<u8> {
    format!("filenest-index-v1:{}", vault_id).into_bytes()
}

fn read_vault_header(vault_dir: &Path) -> Result<VaultHeaderFile, String> {
    let header_path = vault_dir.join(VAULT_MARKER_FILE);
    if !header_path.exists() {
        return Err("Selected folder does not contain a valid FileNest vault.".to_string());
    }
    let bytes = fs::read(&header_path)
        .map_err(|e| format!("Failed to read vault configuration: {}", e))?;
    let header: VaultHeaderFile = serde_json::from_slice(&bytes)
        .map_err(|_| "Vault configuration file is invalid or corrupted.".to_string())?;
    if header.format != "filenest-vault" || header.version != 1 {
        return Err("Unsupported FileNest vault version.".to_string());
    }
    Ok(header)
}

fn write_encrypted_index(
    vault_dir: &Path,
    dek: &[u8; 32],
    index: &VaultIndex,
) -> Result<(), String> {
    let plaintext = Zeroizing::new(
        serde_json::to_vec(index)
            .map_err(|e| format!("Failed to serialize vault manifest: {}", e))?,
    );

    let mut nonce_bytes = [0u8; 12];
    OsRng.fill_bytes(&mut nonce_bytes);

    let cipher = Aes256Gcm::new_from_slice(dek)
        .map_err(|_| "Failed to initialize manifest cipher.".to_string())?;

    let aad = index_aad(&index.vault_id);
    let ciphertext = cipher
        .encrypt(
            Nonce::from_slice(&nonce_bytes),
            Payload {
                msg: plaintext.as_slice(),
                aad: &aad,
            },
        )
        .map_err(|_| "Failed to encrypt vault manifest.".to_string())?;

    let mut envelope = Vec::with_capacity(8 + 12 + ciphertext.len());
    envelope.extend_from_slice(INDEX_MAGIC);
    envelope.extend_from_slice(&nonce_bytes);
    envelope.extend_from_slice(&ciphertext);

    atomic_write_bytes(&vault_dir.join(VAULT_INDEX_FILE), &envelope)
}

fn read_encrypted_index(
    vault_dir: &Path,
    vault_id: &str,
    dek: &[u8; 32],
) -> Result<VaultIndex, String> {
    let index_path = vault_dir.join(VAULT_INDEX_FILE);
    let bytes = fs::read(&index_path)
        .map_err(|e| format!("Failed to read encrypted vault manifest: {}", e))?;

    if bytes.len() < 8 + 12 + 16 || &bytes[0..8] != INDEX_MAGIC {
        return Err("Vault manifest is corrupted or unrecognized.".to_string());
    }

    let nonce_bytes = &bytes[8..20];
    let ciphertext = &bytes[20..];

    let cipher = Aes256Gcm::new_from_slice(dek)
        .map_err(|_| "Failed to initialize manifest cipher.".to_string())?;

    let aad = index_aad(vault_id);
    let plaintext = Zeroizing::new(
        cipher
            .decrypt(
                Nonce::from_slice(nonce_bytes),
                Payload {
                    msg: ciphertext,
                    aad: &aad,
                },
            )
            .map_err(|_| {
                "Vault manifest integrity check failed (tampered or mismatched key).".to_string()
            })?,
    );

    let parsed: VaultIndex = serde_json::from_slice(&plaintext)
        .map_err(|_| "Decrypted vault manifest structure is invalid.".to_string())?;

    if parsed.vault_id != vault_id {
        return Err("Vault manifest ID mismatch.".to_string());
    }

    Ok(parsed)
}

fn derive_chunk_nonce(base_nonce: &[u8; 12], chunk_index: u64) -> [u8; 12] {
    let mut out = *base_nonce;
    let tail = u64::from_be_bytes([
        base_nonce[4],
        base_nonce[5],
        base_nonce[6],
        base_nonce[7],
        base_nonce[8],
        base_nonce[9],
        base_nonce[10],
        base_nonce[11],
    ]);
    let mixed = (tail ^ chunk_index).to_be_bytes();
    out[4..12].copy_from_slice(&mixed);
    out
}

fn build_chunk_aad(
    vault_id: &str,
    blob_uuid: &[u8; 16],
    base_nonce: &[u8; 12],
    chunk_index: u64,
    is_final: u8,
) -> Vec<u8> {
    let mut aad = Vec::with_capacity(8 + vault_id.len() + 16 + 12 + 8 + 1);
    aad.extend_from_slice(BLOB_MAGIC);
    aad.extend_from_slice(vault_id.as_bytes());
    aad.extend_from_slice(blob_uuid);
    aad.extend_from_slice(base_nonce);
    aad.extend_from_slice(&chunk_index.to_le_bytes());
    aad.push(is_final);
    aad
}

/// Streaming 1 MiB chunked AES-256-GCM file encryption.
/// Writes atomically via a temporary `.tmp` sibling and syncs to disk before finalizing.
fn encrypt_file_streaming(
    src_path: &Path,
    dest_blob_path: &Path,
    vault_id: &str,
    blob_uuid: Uuid,
    dek: &[u8; 32],
) -> Result<u64, String> {
    let parent = dest_blob_path
        .parent()
        .ok_or_else(|| "Invalid vault blob path.".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("Failed to prepare vault storage folder: {}", e))?;

    let tmp_path = parent.join(format!(
        ".{}.{}.tmp",
        blob_uuid.simple(),
        Uuid::new_v4().simple()
    ));

    let cipher = Aes256Gcm::new_from_slice(dek)
        .map_err(|_| "Failed to initialize file encryption cipher.".to_string())?;

    let mut base_nonce = [0u8; 12];
    OsRng.fill_bytes(&mut base_nonce);
    let uuid_bytes = *blob_uuid.as_bytes();

    let res = (|| -> Result<u64, String> {
        let input = File::open(src_path)
            .map_err(|e| format!("Cannot open source file '{}': {}", src_path.display(), e))?;
        let mut reader = BufReader::with_capacity(CHUNK_SIZE, input);

        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let out_file = opts
            .open(&tmp_path)
            .map_err(|e| format!("Failed to create encrypted blob: {}", e))?;
        let mut writer = BufWriter::with_capacity(CHUNK_SIZE + 64, out_file);

        // Write 36-byte header
        writer
            .write_all(BLOB_MAGIC)
            .and_then(|_| writer.write_all(&uuid_bytes))
            .and_then(|_| writer.write_all(&base_nonce))
            .map_err(|e| format!("Failed writing encrypted header: {}", e))?;

        let mut current_buf = Zeroizing::new(vec![0u8; CHUNK_SIZE]);
        let mut next_buf = Zeroizing::new(vec![0u8; CHUNK_SIZE]);

        let mut current_len = read_up_to_chunk(&mut reader, &mut current_buf)?;
        let mut total_bytes = 0u64;
        let mut chunk_index = 0u64;

        loop {
            let next_len = if current_len == CHUNK_SIZE {
                read_up_to_chunk(&mut reader, &mut next_buf)?
            } else {
                0
            };

            let is_final: u8 = if next_len == 0 { 1 } else { 0 };
            let nonce = derive_chunk_nonce(&base_nonce, chunk_index);
            let aad = build_chunk_aad(vault_id, &uuid_bytes, &base_nonce, chunk_index, is_final);

            let ciphertext = cipher
                .encrypt(
                    Nonce::from_slice(&nonce),
                    Payload {
                        msg: &current_buf[..current_len],
                        aad: &aad,
                    },
                )
                .map_err(|_| "Chunk encryption failed.".to_string())?;

            writer
                .write_all(&[is_final])
                .and_then(|_| writer.write_all(&(current_len as u32).to_le_bytes()))
                .and_then(|_| writer.write_all(&ciphertext))
                .map_err(|e| format!("Failed writing encrypted chunk: {}", e))?;

            total_bytes += current_len as u64;

            if is_final == 1 {
                break;
            }

            std::mem::swap(&mut current_buf, &mut next_buf);
            current_len = next_len;
            chunk_index = chunk_index
                .checked_add(1)
                .ok_or_else(|| "File exceeds maximum chunk count.".to_string())?;
        }

        writer
            .flush()
            .map_err(|e| format!("Failed flushing encrypted file: {}", e))?;
        let inner_file = writer
            .into_inner()
            .map_err(|_| "Failed finalizing encrypted file buffer.".to_string())?;
        inner_file
            .sync_all()
            .map_err(|e| format!("Failed syncing encrypted file to disk: {}", e))?;
        drop(inner_file);

        fs::rename(&tmp_path, dest_blob_path)
            .map_err(|e| format!("Failed finalizing encrypted vault blob: {}", e))?;

        Ok(total_bytes)
    })();

    if res.is_err() && tmp_path.exists() {
        let _ = fs::remove_file(&tmp_path);
    }

    res
}

fn read_up_to_chunk<R: Read>(reader: &mut R, buf: &mut [u8]) -> Result<usize, String> {
    let mut filled = 0usize;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("Failed reading file stream: {}", e)),
        }
    }
    Ok(filled)
}

/// Streaming chunked AES-256-GCM decryption into any `Write` sink.
/// Enforces chunk ordering, final-chunk authentication marker, and zero trailing data.
fn decrypt_blob_to_writer<W: Write>(
    blob_path: &Path,
    vault_id: &str,
    expected_uuid: Uuid,
    dek: &[u8; 32],
    writer: &mut W,
) -> Result<u64, String> {
    let file = File::open(blob_path)
        .map_err(|e| format!("Encrypted vault file is missing or unreadable: {}", e))?;
    let mut reader = BufReader::with_capacity(CHUNK_SIZE + 64, file);

    let mut header = [0u8; 36];
    reader
        .read_exact(&mut header)
        .map_err(|_| "Encrypted file header is truncated or corrupted.".to_string())?;

    if &header[0..8] != BLOB_MAGIC {
        return Err("Unrecognized encrypted vault file header.".to_string());
    }

    let mut blob_uuid = [0u8; 16];
    blob_uuid.copy_from_slice(&header[8..24]);
    if &blob_uuid != expected_uuid.as_bytes() {
        return Err("Vault blob identifier mismatch (possible file tampering).".to_string());
    }

    let mut base_nonce = [0u8; 12];
    base_nonce.copy_from_slice(&header[24..36]);

    let cipher = Aes256Gcm::new_from_slice(dek)
        .map_err(|_| "Failed to initialize file decryption cipher.".to_string())?;

    let mut chunk_index = 0u64;
    let mut total_plain = 0u64;

    loop {
        let mut frame_hdr = [0u8; 5];
        match reader.read_exact(&mut frame_hdr) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                return Err(
                    "Encrypted file appears truncated (missing authenticated final chunk)."
                        .to_string(),
                );
            }
            Err(e) => return Err(format!("Failed reading encrypted chunk frame: {}", e)),
        }

        let is_final = frame_hdr[0];
        if is_final != 0 && is_final != 1 {
            return Err("Corrupted chunk finality marker in encrypted file.".to_string());
        }

        let plain_len = u32::from_le_bytes([
            frame_hdr[1],
            frame_hdr[2],
            frame_hdr[3],
            frame_hdr[4],
        ]) as usize;

        if plain_len > CHUNK_SIZE {
            return Err("Encrypted chunk exceeds maximum allowed size.".to_string());
        }

        let cipher_len = plain_len + 16;
        let mut cipher_buf = vec![0u8; cipher_len];
        reader.read_exact(&mut cipher_buf).map_err(|_| {
            "Encrypted chunk payload is truncated or corrupted.".to_string()
        })?;

        let nonce = derive_chunk_nonce(&base_nonce, chunk_index);
        let aad = build_chunk_aad(vault_id, &blob_uuid, &base_nonce, chunk_index, is_final);

        let plaintext = Zeroizing::new(
            cipher
                .decrypt(
                    Nonce::from_slice(&nonce),
                    Payload {
                        msg: &cipher_buf,
                        aad: &aad,
                    },
                )
                .map_err(|_| {
                    "Integrity check failed: encrypted file data has been tampered with or corrupted."
                        .to_string()
                })?,
        );

        writer
            .write_all(&plaintext)
            .map_err(|e| format!("Failed writing decrypted output: {}", e))?;

        total_plain += plaintext.len() as u64;

        if is_final == 1 {
            break;
        }

        chunk_index = chunk_index
            .checked_add(1)
            .ok_or_else(|| "Chunk counter overflow.".to_string())?;
    }

    // Ensure zero unauthenticated trailing bytes were appended after the final chunk
    let mut trailing = [0u8; 1];
    match reader.read(&mut trailing) {
        Ok(0) => Ok(total_plain),
        Ok(_) => Err("Integrity check failed: unexpected trailing data appended to vault blob.".to_string()),
        Err(e) => Err(format!("Failed verifying end of encrypted file: {}", e)),
    }
}

fn guess_mime_type(file_name: &str) -> &'static str {
    let ext = Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "pdf" => "application/pdf",
        "txt" | "log" | "ini" | "cfg" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "json" => "application/json",
        "xml" => "text/xml",
        "yaml" | "yml" | "toml" => "text/plain",
        _ => "application/octet-stream",
    }
}

pub fn is_previewable_mime(mime: &str) -> bool {
    matches!(
        mime,
        "image/png"
            | "image/jpeg"
            | "image/webp"
            | "image/gif"
            | "application/pdf"
            | "text/plain"
            | "text/markdown"
            | "text/csv"
            | "application/json"
            | "text/xml"
    )
}

fn sanitize_folder_slug(name: &str) -> String {
    let filtered: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = filtered.trim().trim_matches('.');
    if trimmed.is_empty() {
        "Vault".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn list_known_vaults(
    state_store: &StateStore,
    sessions: &VaultSessionManager,
) -> Vec<VaultSummary> {
    let snap = state_store.snapshot();
    snap.known_vaults
        .into_iter()
        .map(|v| {
            let marker_exists = Path::new(&v.path).join(VAULT_MARKER_FILE).exists();
            VaultSummary {
                unlocked: marker_exists && sessions.is_unlocked(&v.id),
                missing_on_disk: !marker_exists,
                id: v.id,
                name: v.name,
                path: v.path,
                last_opened_at: v.last_opened_at,
            }
        })
        .collect()
}

pub fn create_vault(
    name: &str,
    parent_location: &Path,
    password: &str,
    state_store: &StateStore,
    sessions: &VaultSessionManager,
) -> Result<VaultCreateResponse, String> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err("Please enter a name for the vault.".to_string());
    }
    if password.chars().count() < 4 {
        return Err("Password or PIN must be at least 4 characters.".to_string());
    }

    fs::create_dir_all(parent_location).map_err(|e| {
        format!(
            "Cannot create vault location '{}': {}",
            parent_location.display(),
            e
        )
    })?;

    let folder_slug = sanitize_folder_slug(clean_name);
    let mut vault_dir = parent_location.join(&folder_slug);
    if vault_dir.exists() {
        // Disambiguate cleanly if a folder with the same name already exists
        let mut idx = 2u32;
        loop {
            let candidate = parent_location.join(format!("{} ({})", folder_slug, idx));
            if !candidate.exists() {
                vault_dir = candidate;
                break;
            }
            idx += 1;
        }
    }

    fs::create_dir_all(vault_dir.join("blobs"))
        .map_err(|e| format!("Failed creating vault folder: {}", e))?;

    let vault_id = Uuid::new_v4().to_string();
    let kdf = KdfParams::default();

    let mut dek = Zeroizing::new([0u8; 32]);
    OsRng.fill_bytes(dek.as_mut());

    let recovery_key = generate_recovery_key();
    let normalized_rk = normalize_recovery_key(&recovery_key);
    let pwd_bytes = Zeroizing::new(password.as_bytes().to_vec());

    let password_slot = wrap_dek(
        &dek,
        &pwd_bytes,
        &kdf,
        &password_slot_aad(&vault_id),
    )?;
    let recovery_slot = wrap_dek(
        &dek,
        &normalized_rk,
        &kdf,
        &recovery_slot_aad(&vault_id),
    )?;

    let now_iso = Utc::now().to_rfc3339();
    let header = VaultHeaderFile {
        format: "filenest-vault".to_string(),
        version: 1,
        vault_id: vault_id.clone(),
        name: clean_name.to_string(),
        created_at: now_iso.clone(),
        kdf,
        password_slot,
        recovery_slot,
    };

    atomic_write_json(&vault_dir.join(VAULT_MARKER_FILE), &header)?;

    let empty_index = VaultIndex {
        version: 1,
        vault_id: vault_id.clone(),
        entries: Vec::new(),
    };
    write_encrypted_index(&vault_dir, &dek, &empty_index)?;

    let canonical_dir = fs::canonicalize(&vault_dir).unwrap_or(vault_dir);
    let path_str = canonical_dir.to_string_lossy().to_string();

    state_store.upsert_known_vault(KnownVaultRef {
        id: vault_id.clone(),
        name: clean_name.to_string(),
        path: path_str.clone(),
        last_opened_at: Some(now_iso.clone()),
    })?;

    sessions.insert_session(vault_id.clone(), canonical_dir, dek);

    Ok(VaultCreateResponse {
        vault: VaultSummary {
            id: vault_id,
            name: clean_name.to_string(),
            path: path_str,
            unlocked: true,
            missing_on_disk: false,
            last_opened_at: Some(now_iso),
        },
        recovery_key: recovery_key.as_str().to_string(),
    })
}

pub fn open_existing_vault(
    folder_path: &Path,
    state_store: &StateStore,
    sessions: &VaultSessionManager,
) -> Result<VaultSummary, String> {
    if !folder_path.exists() || !folder_path.is_dir() {
        return Err("Selected vault folder does not exist.".to_string());
    }
    let canonical = fs::canonicalize(folder_path)
        .map_err(|e| format!("Cannot resolve vault folder path: {}", e))?;
    let header = read_vault_header(&canonical)?;
    let path_str = canonical.to_string_lossy().to_string();

    state_store.upsert_known_vault(KnownVaultRef {
        id: header.vault_id.clone(),
        name: header.name.clone(),
        path: path_str.clone(),
        last_opened_at: None,
    })?;

    Ok(VaultSummary {
        unlocked: sessions.is_unlocked(&header.vault_id),
        id: header.vault_id,
        name: header.name,
        path: path_str,
        missing_on_disk: false,
        last_opened_at: None,
    })
}

pub fn unlock_vault(
    vault_id: &str,
    password: &str,
    state_store: &StateStore,
    sessions: &VaultSessionManager,
) -> Result<VaultDetail, String> {
    let vault_ref = state_store
        .snapshot()
        .known_vaults
        .into_iter()
        .find(|v| v.id == vault_id)
        .ok_or_else(|| "Vault not found in your list.".to_string())?;

    let vault_dir = PathBuf::from(&vault_ref.path);
    let header = read_vault_header(&vault_dir)?;
    if header.vault_id != vault_id {
        return Err("Vault identifier does not match configuration.".to_string());
    }

    let pwd_bytes = Zeroizing::new(password.as_bytes().to_vec());
    let dek = unwrap_dek(
        &header.password_slot,
        &pwd_bytes,
        &header.kdf,
        &password_slot_aad(vault_id),
    )?;

    let index = read_encrypted_index(&vault_dir, vault_id, &dek)?;
    let now_iso = Utc::now().to_rfc3339();

    state_store.upsert_known_vault(KnownVaultRef {
        id: header.vault_id.clone(),
        name: header.name.clone(),
        path: vault_ref.path.clone(),
        last_opened_at: Some(now_iso.clone()),
    })?;

    sessions.insert_session(vault_id.to_string(), vault_dir, dek);

    Ok(VaultDetail {
        vault: VaultSummary {
            id: header.vault_id,
            name: header.name,
            path: vault_ref.path,
            unlocked: true,
            missing_on_disk: false,
            last_opened_at: Some(now_iso),
        },
        entries: index.entries,
    })
}

pub fn get_unlocked_vault_detail(
    vault_id: &str,
    state_store: &StateStore,
    sessions: &VaultSessionManager,
) -> Result<VaultDetail, String> {
    let (vault_dir, dek) = sessions.obtain_dek(vault_id)?;
    let header = read_vault_header(&vault_dir)?;
    let index = read_encrypted_index(&vault_dir, vault_id, &dek)?;

    let last_opened_at = state_store
        .snapshot()
        .known_vaults
        .into_iter()
        .find(|v| v.id == vault_id)
        .and_then(|v| v.last_opened_at);

    Ok(VaultDetail {
        vault: VaultSummary {
            id: header.vault_id,
            name: header.name,
            path: vault_dir.to_string_lossy().to_string(),
            unlocked: true,
            missing_on_disk: false,
            last_opened_at,
        },
        entries: index.entries,
    })
}

/// Instant password rotation: unwraps DEK with current password and re-wraps DEK with new password.
/// Zero file re-encryption required.
pub fn change_vault_password(
    vault_id: &str,
    current_password: &str,
    new_password: &str,
    state_store: &StateStore,
) -> Result<(), String> {
    if new_password.chars().count() < 4 {
        return Err("New password or PIN must be at least 4 characters.".to_string());
    }

    let vault_ref = state_store
        .snapshot()
        .known_vaults
        .into_iter()
        .find(|v| v.id == vault_id)
        .ok_or_else(|| "Vault not found.".to_string())?;

    let vault_dir = PathBuf::from(&vault_ref.path);
    let mut header = read_vault_header(&vault_dir)?;

    let current_bytes = Zeroizing::new(current_password.as_bytes().to_vec());
    let dek = unwrap_dek(
        &header.password_slot,
        &current_bytes,
        &header.kdf,
        &password_slot_aad(vault_id),
    )?;

    let new_bytes = Zeroizing::new(new_password.as_bytes().to_vec());
    header.password_slot = wrap_dek(
        &dek,
        &new_bytes,
        &header.kdf,
        &password_slot_aad(vault_id),
    )?;

    atomic_write_json(&vault_dir.join(VAULT_MARKER_FILE), &header)
}

/// Instant access recovery: unwraps DEK using Recovery Key, sets a new password slot,
/// saves `filenest-vault.json` atomically, and unlocks the vault without re-encrypting files.
pub fn recover_vault_with_key(
    vault_id: &str,
    recovery_key: &str,
    new_password: &str,
    state_store: &StateStore,
    sessions: &VaultSessionManager,
) -> Result<VaultDetail, String> {
    if new_password.chars().count() < 4 {
        return Err("New password or PIN must be at least 4 characters.".to_string());
    }

    let vault_ref = state_store
        .snapshot()
        .known_vaults
        .into_iter()
        .find(|v| v.id == vault_id)
        .ok_or_else(|| "Vault not found.".to_string())?;

    let vault_dir = PathBuf::from(&vault_ref.path);
    let mut header = read_vault_header(&vault_dir)?;

    let norm_rk = normalize_recovery_key(recovery_key);
    let dek = unwrap_dek(
        &header.recovery_slot,
        &norm_rk,
        &header.kdf,
        &recovery_slot_aad(vault_id),
    )?;

    // Verify manifest integrity with recovered DEK before writing updated header
    let index = read_encrypted_index(&vault_dir, vault_id, &dek)?;

    let new_pwd_bytes = Zeroizing::new(new_password.as_bytes().to_vec());
    header.password_slot = wrap_dek(
        &dek,
        &new_pwd_bytes,
        &header.kdf,
        &password_slot_aad(vault_id),
    )?;

    atomic_write_json(&vault_dir.join(VAULT_MARKER_FILE), &header)?;

    let now_iso = Utc::now().to_rfc3339();
    state_store.upsert_known_vault(KnownVaultRef {
        id: header.vault_id.clone(),
        name: header.name.clone(),
        path: vault_ref.path.clone(),
        last_opened_at: Some(now_iso.clone()),
    })?;

    sessions.insert_session(vault_id.to_string(), vault_dir, dek);

    Ok(VaultDetail {
        vault: VaultSummary {
            id: header.vault_id,
            name: header.name,
            path: vault_ref.path,
            unlocked: true,
            missing_on_disk: false,
            last_opened_at: Some(now_iso),
        },
        entries: index.entries,
    })
}

/// Verifies a vault's Password/PIN via Argon2id key-slot unwrapping without unlocking or modifying state.
pub fn verify_vault_password(
    vault_id: &str,
    password: &str,
    state_store: &StateStore,
) -> Result<(), String> {
    let vault_ref = state_store
        .snapshot()
        .known_vaults
        .into_iter()
        .find(|v| v.id == vault_id)
        .ok_or_else(|| "Vault not found in your list.".to_string())?;

    let vault_dir = PathBuf::from(&vault_ref.path);
    let header = read_vault_header(&vault_dir)?;
    if header.vault_id != vault_id {
        return Err("Vault identifier does not match configuration.".to_string());
    }

    let pwd_bytes = Zeroizing::new(password.as_bytes().to_vec());
    let _dek = unwrap_dek(
        &header.password_slot,
        &pwd_bytes,
        &header.kdf,
        &password_slot_aad(vault_id),
    )?;

    Ok(())
}

/// Removes a vault from FileNest's known list (keeping the encrypted folder intact on disk).
/// Strictly verifies the vault's Password/PIN via Argon2id whenever the vault exists on disk.
pub fn remove_known_vault_verified(
    vault_id: &str,
    password: &str,
    state_store: &StateStore,
    sessions: &VaultSessionManager,
) -> Result<Vec<VaultSummary>, String> {
    let vault_ref = state_store
        .snapshot()
        .known_vaults
        .into_iter()
        .find(|v| v.id == vault_id)
        .ok_or_else(|| "Vault not found in your list.".to_string())?;

    let vault_dir = PathBuf::from(&vault_ref.path);
    if vault_dir.join(VAULT_MARKER_FILE).exists() {
        verify_vault_password(vault_id, password, state_store)?;
    }

    sessions.lock_vault(vault_id);
    state_store.remove_known_vault(vault_id)?;
    Ok(list_known_vaults(state_store, sessions))
}

/// Permanently deletes an entire encrypted vault folder from disk after verifying Password/PIN via Argon2id.
pub fn delete_vault_permanently_verified(
    vault_id: &str,
    password: &str,
    state_store: &StateStore,
    sessions: &VaultSessionManager,
) -> Result<Vec<VaultSummary>, String> {
    let vault_ref = state_store
        .snapshot()
        .known_vaults
        .into_iter()
        .find(|v| v.id == vault_id)
        .ok_or_else(|| "Vault not found in your list.".to_string())?;

    let vault_dir = PathBuf::from(&vault_ref.path);
    if !vault_dir.exists() || !is_vault_dir(&vault_dir) {
        return Err("Selected folder is missing or is not a valid FileNest vault.".to_string());
    }

    let sym = fs::symlink_metadata(&vault_dir)
        .map_err(|e| format!("Cannot inspect vault folder: {}", e))?;
    if sym.file_type().is_symlink() {
        return Err("Refusing to delete a symbolic link directory.".to_string());
    }

    let canonical_dir = fs::canonicalize(&vault_dir)
        .map_err(|e| format!("Cannot resolve vault folder path: {}", e))?;
    let header = read_vault_header(&canonical_dir)?;
    if header.vault_id != vault_id {
        return Err("Vault identifier mismatch.".to_string());
    }

    let pwd_bytes = Zeroizing::new(password.as_bytes().to_vec());
    let dek = unwrap_dek(
        &header.password_slot,
        &pwd_bytes,
        &header.kdf,
        &password_slot_aad(vault_id),
    )?;

    // Also authenticate the encrypted manifest with the unwrapped DEK before permanent removal
    let _ = read_encrypted_index(&canonical_dir, vault_id, &dek)?;

    sessions.lock_vault(vault_id);

    fs::remove_dir_all(&canonical_dir)
        .map_err(|e| format!("Failed deleting vault folder from disk: {}", e))?;

    state_store.remove_known_vault(vault_id)?;
    Ok(list_known_vaults(state_store, sessions))
}

fn build_normalized_relative_name(folder_name: &str, rel_sub: &Path) -> Result<String, String> {
    validate_safe_filename(folder_name)?;
    let mut parts: Vec<String> = vec![folder_name.to_string()];
    for comp in rel_sub.components() {
        match comp {
            std::path::Component::Normal(os) => {
                let seg = os
                    .to_str()
                    .ok_or_else(|| "Unsupported file or folder name encoding.".to_string())?;
                validate_safe_filename(seg)?;
                parts.push(seg.to_string());
            }
            _ => {
                return Err("Unsupported relative path component inside folder.".to_string());
            }
        }
    }
    Ok(parts.join("/"))
}

fn resolve_safe_export_relative_path(original_name: &str) -> Result<PathBuf, String> {
    let mut rel = PathBuf::new();
    let mut count = 0usize;
    for seg in original_name.split(|c| c == '/' || c == '\\') {
        if seg.is_empty() {
            continue;
        }
        if seg == "." || seg == ".." {
            return Err("Blocked unsafe relative path traversal in vault entry.".to_string());
        }
        validate_safe_filename(seg)?;
        rel.push(seg);
        count += 1;
    }
    if count == 0 {
        return Err("Vault entry has an empty file name.".to_string());
    }
    Ok(rel)
}

/// Encrypts one or more files OR folders into the unlocked vault in 1 MiB streaming chunks,
/// preserving relative folder paths (e.g. `Project/Docs/report.docx`) for folder ingestion.
/// If `delete_source` is true, verifies full decrypted stream integrity on disk before removing originals.
pub fn add_files_to_vault(
    vault_id: &str,
    file_paths: &[String],
    delete_source: bool,
    sessions: &VaultSessionManager,
) -> Result<Vec<VaultEntry>, String> {
    let (vault_dir, dek) = sessions.obtain_dek(vault_id)?;
    let vault_canon = fs::canonicalize(&vault_dir).unwrap_or_else(|_| vault_dir.clone());
    let mut index = read_encrypted_index(&vault_dir, vault_id, &dek)?;
    let blobs_dir = vault_dir.join("blobs");
    fs::create_dir_all(&blobs_dir)
        .map_err(|e| format!("Failed preparing vault blobs directory: {}", e))?;

    let mut targets_to_ingest: Vec<(PathBuf, String)> = Vec::new();
    let mut dirs_to_cleanup: Vec<PathBuf> = Vec::new();

    for raw_path in file_paths {
        let trimmed = raw_path.trim();
        if trimmed.is_empty() {
            continue;
        }
        let src = PathBuf::from(trimmed);
        let meta = fs::symlink_metadata(&src)
            .map_err(|e| format!("Cannot read '{}': {}", src.display(), e))?;
        if meta.file_type().is_symlink() {
            continue;
        }

        let src_canon = fs::canonicalize(&src)
            .map_err(|e| format!("Cannot resolve '{}': {}", src.display(), e))?;

        // Never ingest a vault's own internal files, another vault, or a parent directory containing this vault
        if src_canon.starts_with(&vault_canon)
            || vault_canon.starts_with(&src_canon)
            || is_inside_vault(&src_canon)
        {
            return Err(
                "Cannot lock a FileNest vault folder (or a parent folder containing this vault) inside itself."
                    .to_string(),
            );
        }

        if meta.is_file() {
            let original_name = src_canon
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or_else(|| "Unsupported file name encoding.".to_string())?
                .to_string();
            validate_safe_filename(&original_name)?;
            targets_to_ingest.push((src_canon, original_name));
        } else if meta.is_dir() {
            let valid_folder = validate_target_directory(&src_canon.to_string_lossy())?;
            let folder_name = valid_folder
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or_else(|| "Unsupported folder name encoding.".to_string())?
                .to_string();
            validate_safe_filename(&folder_name)?;

            if delete_source {
                dirs_to_cleanup.push(valid_folder.clone());
            }

            let mut iter = WalkDir::new(&valid_folder).follow_links(false).into_iter();
            while let Some(entry_res) = iter.next() {
                let entry = match entry_res {
                    Ok(e) => e,
                    Err(_) => continue,
                };
                if entry.depth() == 0 {
                    continue;
                }
                let p = entry.path();
                if entry.file_type().is_symlink() {
                    if p.is_dir() {
                        iter.skip_current_dir();
                    }
                    continue;
                }
                if entry.file_type().is_dir() {
                    if should_exclude_dir(p) {
                        iter.skip_current_dir();
                        continue;
                    }
                    if delete_source {
                        dirs_to_cleanup.push(p.to_path_buf());
                    }
                    continue;
                }
                if should_exclude_file(p) {
                    continue;
                }
                let rel_sub = match p.strip_prefix(&valid_folder) {
                    Ok(r) => r,
                    Err(_) => continue,
                };
                let rel_vault_name = build_normalized_relative_name(&folder_name, rel_sub)?;
                targets_to_ingest.push((p.to_path_buf(), rel_vault_name));
            }
        }
    }

    let mut pending_source_deletions: Vec<PathBuf> = Vec::new();

    for (src_file, original_name) in targets_to_ingest {
        let meta = match fs::symlink_metadata(&src_file) {
            Ok(m) if m.is_file() && !m.file_type().is_symlink() => m,
            _ => continue,
        };

        let modified_iso = meta
            .modified()
            .ok()
            .map(|t| DateTime::<Utc>::from(t).to_rfc3339())
            .unwrap_or_else(|| Utc::now().to_rfc3339());

        let entry_uuid = Uuid::new_v4();
        let blob_path = blobs_dir.join(format!("{}.fnvault", entry_uuid));

        let encrypted_size =
            encrypt_file_streaming(&src_file, &blob_path, vault_id, entry_uuid, &dek)?;

        // Verify round-trip authenticated decryption to `io::sink()` before trusting blob
        let mut sink = std::io::sink();
        let verified_size =
            decrypt_blob_to_writer(&blob_path, vault_id, entry_uuid, &dek, &mut sink)?;
        if verified_size != encrypted_size {
            let _ = fs::remove_file(&blob_path);
            return Err("Encrypted file verification size mismatch.".to_string());
        }

        let mime_type = guess_mime_type(&original_name).to_string();
        index.entries.push(VaultEntry {
            id: entry_uuid.to_string(),
            original_name,
            size_bytes: verified_size,
            mime_type,
            added_at: Utc::now().to_rfc3339(),
            modified_at: modified_iso,
        });

        // Persist updated manifest atomically after each verified file
        write_encrypted_index(&vault_dir, &dek, &index)?;

        if delete_source {
            pending_source_deletions.push(src_file);
        }
    }

    // Delete original source files ONLY after both blob verification and atomic index save succeeded
    for src in pending_source_deletions {
        let _ = fs::remove_file(&src);
    }

    if delete_source && !dirs_to_cleanup.is_empty() {
        dirs_to_cleanup.sort_by(|a, b| b.components().count().cmp(&a.components().count()));
        for dir in dirs_to_cleanup {
            if dir.is_dir() {
                let _ = fs::remove_dir(&dir);
            }
        }
    }

    sessions.touch(vault_id);
    Ok(index.entries)
}

/// Decrypts any vault entry into a private per-session `0700` temporary directory (`0600` file on Unix)
/// and tracks it inside `VaultSessionManager` so it is automatically wiped when the vault locks or app exits.
pub fn prepare_vault_entry_temp_open(
    vault_id: &str,
    entry_id: &str,
    sessions: &VaultSessionManager,
) -> Result<PathBuf, String> {
    let (vault_dir, dek, session_temp_root) = sessions.obtain_dek_and_temp_dir(vault_id)?;
    let index = read_encrypted_index(&vault_dir, vault_id, &dek)?;

    let entry = index
        .entries
        .iter()
        .find(|e| e.id == entry_id)
        .ok_or_else(|| "File entry not found in vault.".to_string())?;

    let entry_uuid =
        Uuid::parse_str(&entry.id).map_err(|_| "Invalid vault entry identifier.".to_string())?;
    let blob_path = vault_dir
        .join("blobs")
        .join(format!("{}.fnvault", entry.id));

    let raw_leaf = entry
        .original_name
        .rsplit(|c| c == '/' || c == '\\')
        .next()
        .unwrap_or("vault_file");
    let leaf_name = if validate_safe_filename(raw_leaf).is_ok() {
        raw_leaf.to_string()
    } else {
        match Path::new(raw_leaf).extension().and_then(|e| e.to_str()) {
            Some(ext) if !ext.is_empty() => format!("vault_file.{}", ext),
            _ => "vault_file".to_string(),
        }
    };

    let entry_temp_dir = session_temp_root.join(&entry.id);
    create_private_temp_dir(&entry_temp_dir)?;

    let final_temp_file = entry_temp_dir.join(&leaf_name);
    let staging_tmp =
        entry_temp_dir.join(format!(".filenest_open_{}.tmp", Uuid::new_v4().simple()));

    let decrypt_res = (|| -> Result<(), String> {
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let out_file = opts
            .open(&staging_tmp)
            .map_err(|e| format!("Failed creating temporary preview file: {}", e))?;
        let mut writer = BufWriter::with_capacity(CHUNK_SIZE, out_file);

        decrypt_blob_to_writer(&blob_path, vault_id, entry_uuid, &dek, &mut writer)?;

        writer
            .flush()
            .map_err(|e| format!("Failed flushing temporary file: {}", e))?;
        let inner = writer
            .into_inner()
            .map_err(|_| "Failed finalizing temporary file.".to_string())?;
        inner
            .sync_all()
            .map_err(|e| format!("Failed syncing temporary file: {}", e))?;
        drop(inner);

        fs::rename(&staging_tmp, &final_temp_file)
            .map_err(|e| format!("Failed preparing temporary file for opening: {}", e))?;
        Ok(())
    })();

    if let Err(err) = decrypt_res {
        let _ = fs::remove_file(&staging_tmp);
        return Err(err);
    }

    sessions.register_temp_file(vault_id, final_temp_file.clone(), &entry_temp_dir)?;
    Ok(final_temp_file)
}

/// Decrypts an entry strictly into an in-memory buffer for zero-temp-file UI preview.
pub fn preview_vault_entry_in_memory(
    vault_id: &str,
    entry_id: &str,
    sessions: &VaultSessionManager,
) -> Result<Vec<u8>, String> {
    let (vault_dir, dek) = sessions.obtain_dek(vault_id)?;
    let index = read_encrypted_index(&vault_dir, vault_id, &dek)?;

    let entry = index
        .entries
        .iter()
        .find(|e| e.id == entry_id)
        .ok_or_else(|| "File entry not found in vault.".to_string())?;

    if !is_previewable_mime(&entry.mime_type) {
        return Err("In-app preview is only supported for images, plain text, and PDFs.".to_string());
    }

    if entry.size_bytes > MAX_PREVIEW_BYTES {
        return Err(
            "File is larger than 35 MB. Please export the file to view it externally.".to_string(),
        );
    }

    let entry_uuid =
        Uuid::parse_str(&entry.id).map_err(|_| "Invalid vault entry identifier.".to_string())?;
    let blob_path = vault_dir
        .join("blobs")
        .join(format!("{}.fnvault", entry.id));

    let mut memory_buf = Vec::with_capacity(entry.size_bytes as usize);
    decrypt_blob_to_writer(&blob_path, vault_id, entry_uuid, &dek, &mut memory_buf)?;

    sessions.touch(vault_id);
    Ok(memory_buf)
}

fn non_colliding_export_path(dest_dir: &Path, original_name: &str) -> PathBuf {
    let initial = dest_dir.join(original_name);
    if !initial.exists() {
        return initial;
    }

    let p = Path::new(original_name);
    let stem = p
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(original_name);
    let ext = p.extension().and_then(|e| e.to_str());

    let mut counter = 1u32;
    loop {
        let candidate_name = match ext {
            Some(e) if !e.is_empty() => format!("{} ({}).{}", stem, counter, e),
            _ => format!("{} ({})", stem, counter),
        };
        let candidate = dest_dir.join(candidate_name);
        if !candidate.exists() {
            return candidate;
        }
        counter += 1;
    }
}

/// Streaming export of selected entries (or all entries if `entry_ids` is empty) to `dest_dir`.
/// Stages to `.tmp` and deletes partial output if any GCM tag verification fails.
pub fn export_vault_entries(
    vault_id: &str,
    entry_ids: &[String],
    dest_dir: &Path,
    sessions: &VaultSessionManager,
) -> Result<usize, String> {
    if !dest_dir.exists() || !dest_dir.is_dir() {
        return Err("Selected export destination folder does not exist.".to_string());
    }

    let (vault_dir, dek) = sessions.obtain_dek(vault_id)?;
    if dest_dir.starts_with(&vault_dir) {
        return Err("Please export files outside of the encrypted vault folder.".to_string());
    }

    let index = read_encrypted_index(&vault_dir, vault_id, &dek)?;
    let selected: Vec<&VaultEntry> = if entry_ids.is_empty() {
        index.entries.iter().collect()
    } else {
        index
            .entries
            .iter()
            .filter(|e| entry_ids.contains(&e.id))
            .collect()
    };

    if selected.is_empty() {
        return Err("No matching files selected for export.".to_string());
    }

    let mut exported_count = 0usize;
    for entry in selected {
        let entry_uuid = Uuid::parse_str(&entry.id)
            .map_err(|_| "Invalid vault entry identifier.".to_string())?;
        let blob_path = vault_dir
            .join("blobs")
            .join(format!("{}.fnvault", entry.id));

        let rel_path = resolve_safe_export_relative_path(&entry.original_name)?;
        let target_parent = match rel_path.parent() {
            Some(p) if !p.as_os_str().is_empty() => dest_dir.join(p),
            _ => dest_dir.to_path_buf(),
        };
        fs::create_dir_all(&target_parent)
            .map_err(|e| format!("Failed creating export subfolder '{}': {}", target_parent.display(), e))?;
        let leaf_name = rel_path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| "Invalid exported file name.".to_string())?;

        let final_dest = non_colliding_export_path(&target_parent, leaf_name);
        let tmp_dest =
            target_parent.join(format!(".filenest_exp_{}.tmp", Uuid::new_v4().simple()));

        let export_res = (|| -> Result<(), String> {
            let out_file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp_dest)
                .map_err(|e| format!("Cannot write to destination folder: {}", e))?;
            let mut writer = BufWriter::with_capacity(CHUNK_SIZE, out_file);

            decrypt_blob_to_writer(&blob_path, vault_id, entry_uuid, &dek, &mut writer)?;

            writer
                .flush()
                .map_err(|e| format!("Failed flushing exported file: {}", e))?;
            let inner = writer
                .into_inner()
                .map_err(|_| "Failed finalizing exported file.".to_string())?;
            inner
                .sync_all()
                .map_err(|e| format!("Failed syncing exported file: {}", e))?;
            drop(inner);

            fs::rename(&tmp_dest, &final_dest)
                .map_err(|e| format!("Failed saving exported file: {}", e))?;
            Ok(())
        })();

        if let Err(err) = export_res {
            let _ = fs::remove_file(&tmp_dest);
            return Err(err);
        }

        exported_count += 1;
    }

    sessions.touch(vault_id);
    Ok(exported_count)
}

pub fn delete_vault_entry(
    vault_id: &str,
    entry_id: &str,
    sessions: &VaultSessionManager,
) -> Result<Vec<VaultEntry>, String> {
    let (vault_dir, dek) = sessions.obtain_dek(vault_id)?;
    let mut index = read_encrypted_index(&vault_dir, vault_id, &dek)?;

    let before_len = index.entries.len();
    index.entries.retain(|e| e.id != entry_id);
    if index.entries.len() == before_len {
        return Err("File entry not found in vault.".to_string());
    }

    // Atomically update index first, then remove encrypted blob file
    write_encrypted_index(&vault_dir, &dek, &index)?;
    let blob_path = vault_dir
        .join("blobs")
        .join(format!("{}.fnvault", entry_id));
    if blob_path.exists() {
        let _ = fs::remove_file(&blob_path);
    }

    sessions.touch(vault_id);
    Ok(index.entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn multi_chunk_streaming_encryption_recovery_key_rewrap_and_portable_open() {
        let app_dir_a = tempdir().unwrap();
        let store_a = StateStore::load_or_init(app_dir_a.path()).unwrap();
        let sessions_a = VaultSessionManager::new();

        let usb_drive = tempdir().unwrap();
        let created = create_vault(
            "Personal Portable",
            usb_drive.path(),
            "correct-horse-pin",
            &store_a,
            &sessions_a,
        )
        .expect("create vault");

        let vault_id = created.vault.id.clone();
        let vault_path = PathBuf::from(&created.vault.path);
        let recovery_key = created.recovery_key;
        assert_eq!(recovery_key.len(), 39); // 8 groups of 4 + 7 hyphens

        // Create a multi-chunk binary payload (2.4 MiB = 3 chunks) + a small text note
        let src_dir = tempdir().unwrap();
        let large_file = src_dir.path().join("Confidential Report.pdf");
        let mut large_payload = vec![0u8; 2 * CHUNK_SIZE + 409_600];
        for (i, b) in large_payload.iter_mut().enumerate() {
            *b = ((i * 31 + 17) & 0xFF) as u8;
        }
        fs::write(&large_file, &large_payload).unwrap();

        let note_file = src_dir.path().join("secret_codes.txt");
        fs::write(&note_file, b"top-secret-utf8-note").unwrap();

        let entries = add_files_to_vault(
            &vault_id,
            &[
                large_file.to_string_lossy().to_string(),
                note_file.to_string_lossy().to_string(),
            ],
            true, // Verify delete_source removes originals ONLY after verified encryption
            &sessions_a,
        )
        .expect("add files");

        assert_eq!(entries.len(), 2);
        assert!(!large_file.exists());
        assert!(!note_file.exists());

        // Verify zero plaintext filenames leak on disk inside blobs/
        for dir_entry in fs::read_dir(vault_path.join("blobs")).unwrap() {
            let fname = dir_entry.unwrap().file_name().to_string_lossy().to_string();
            assert!(fname.ends_with(".fnvault"));
            assert!(!fname.contains("Confidential"));
            assert!(!fname.contains("secret_codes"));
        }

        // Verify zero-temp in-memory preview returns exact decrypted bytes
        let preview_bytes =
            preview_vault_entry_in_memory(&vault_id, &entries[1].id, &sessions_a).unwrap();
        assert_eq!(preview_bytes, b"top-secret-utf8-note");

        // Lock vault and verify session DEK is wiped / locked
        assert!(sessions_a.lock_vault(&vault_id));
        assert!(!sessions_a.is_unlocked(&vault_id));
        assert!(preview_vault_entry_in_memory(&vault_id, &entries[1].id, &sessions_a).is_err());

        // Simulate opening the portable vault folder on a brand-new machine (`store_b`)
        let app_dir_b = tempdir().unwrap();
        let store_b = StateStore::load_or_init(app_dir_b.path()).unwrap();
        let sessions_b = VaultSessionManager::new();

        let imported =
            open_existing_vault(&vault_path, &store_b, &sessions_b).expect("open existing");
        assert_eq!(imported.id, vault_id);
        assert!(!imported.unlocked);

        // Wrong password must fail
        assert!(unlock_vault(&vault_id, "wrong-password", &store_b, &sessions_b).is_err());

        // Recover access using Recovery Key (lowercase without hyphens also works!) and set new password
        let messy_rk = recovery_key.replace('-', " ").to_ascii_lowercase();
        let recovered = recover_vault_with_key(
            &vault_id,
            &messy_rk,
            "brand-new-pin-9999",
            &store_b,
            &sessions_b,
        )
        .expect("recover with key");
        assert_eq!(recovered.entries.len(), 2);

        // Old password no longer works; new password works!
        sessions_b.lock_all();
        assert!(unlock_vault(&vault_id, "correct-horse-pin", &store_b, &sessions_b).is_err());
        unlock_vault(&vault_id, "brand-new-pin-9999", &store_b, &sessions_b)
            .expect("unlock with new password");

        // Export multi-chunk PDF and verify byte-for-byte equality
        let export_dir = tempdir().unwrap();
        let exported =
            export_vault_entries(&vault_id, &[entries[0].id.clone()], export_dir.path(), &sessions_b)
                .expect("export");
        assert_eq!(exported, 1);
        let exported_bytes = fs::read(export_dir.path().join("Confidential Report.pdf")).unwrap();
        assert_eq!(exported_bytes, large_payload);
    }

    #[test]
    fn detects_ciphertext_tampering_truncation_and_auto_lock_expiry() {
        let app_dir = tempdir().unwrap();
        let store = StateStore::load_or_init(app_dir.path()).unwrap();
        let sessions = VaultSessionManager::new();

        let vault_root = tempdir().unwrap();
        let created = create_vault(
            "TamperCheck",
            vault_root.path(),
            "vault-pass-123",
            &store,
            &sessions,
        )
        .unwrap();
        let vault_id = created.vault.id;
        let vault_dir = PathBuf::from(created.vault.path);

        let src_dir = tempdir().unwrap();
        let sample = src_dir.path().join("evidence.txt");
        fs::write(&sample, vec![0x42u8; CHUNK_SIZE + 500]).unwrap();

        let entries = add_files_to_vault(
            &vault_id,
            &[sample.to_string_lossy().to_string()],
            false,
            &sessions,
        )
        .unwrap();

        let blob_path = vault_dir
            .join("blobs")
            .join(format!("{}.fnvault", entries[0].id));
        let original_blob = fs::read(&blob_path).unwrap();

        // 1. Flip a single bit inside chunk ciphertext -> must reject and leave zero partial export file!
        let mut flipped = original_blob.clone();
        let mid = flipped.len() / 2;
        flipped[mid] ^= 0x01;
        fs::write(&blob_path, &flipped).unwrap();

        let export_dir = tempdir().unwrap();
        assert!(export_vault_entries(&vault_id, &[], export_dir.path(), &sessions).is_err());
        assert_eq!(fs::read_dir(export_dir.path()).unwrap().count(), 0);

        // 2. Truncate second chunk after first valid chunk -> anti-truncation finality flag must reject!
        let first_chunk_end = 36 + 1 + 4 + CHUNK_SIZE + 16;
        fs::write(&blob_path, &original_blob[..first_chunk_end]).unwrap();
        assert!(preview_vault_entry_in_memory(&vault_id, &entries[0].id, &sessions).is_err());

        // Restore valid blob and verify decryption succeeds again
        fs::write(&blob_path, &original_blob).unwrap();
        assert!(preview_vault_entry_in_memory(&vault_id, &entries[0].id, &sessions).is_ok());

        // 3. Verify password rotation re-wraps DEK cleanly without touching encrypted blobs
        change_vault_password(&vault_id, "vault-pass-123", "rotated-pass-456", &store)
            .expect("rotate password");
        sessions.lock_all();
        assert!(unlock_vault(&vault_id, "vault-pass-123", &store, &sessions).is_err());
        unlock_vault(&vault_id, "rotated-pass-456", &store, &sessions)
            .expect("unlock with rotated password");
        assert!(preview_vault_entry_in_memory(&vault_id, &entries[0].id, &sessions).is_ok());

        // 4. Verify inactivity auto-lock sweep wipes expired session
        let expired = sessions.sweep_expired(Duration::from_millis(0));
        assert_eq!(expired, vec![vault_id.clone()]);
        assert!(!sessions.is_unlocked(&vault_id));
    }

    #[test]
    fn folder_ingestion_temp_open_cleanup_and_password_gated_vault_deletion() {
        let app_dir = tempdir().unwrap();
        let store = StateStore::load_or_init(app_dir.path()).unwrap();
        let sessions = VaultSessionManager::new();

        let vault_root = tempdir().unwrap();
        let created = create_vault(
            "ProjectVault",
            vault_root.path(),
            "strong-pin-7788",
            &store,
            &sessions,
        )
        .expect("create vault");
        let vault_id = created.vault.id.clone();
        let vault_path = PathBuf::from(&created.vault.path);

        // 1. Ingest a whole nested folder (`ClientDeck/Q4/slides.pptx` + `ClientDeck/summary.docx`)
        let work_tmp = tempdir().unwrap();
        let client_folder = work_tmp.path().join("ClientDeck");
        fs::create_dir_all(client_folder.join("Q4")).unwrap();
        fs::write(
            client_folder.join("Q4").join("slides.pptx"),
            b"pptx-binary-slides",
        )
        .unwrap();
        fs::write(client_folder.join("summary.docx"), b"docx-binary-summary").unwrap();

        let entries = add_files_to_vault(
            &vault_id,
            &[client_folder.to_string_lossy().to_string()],
            false,
            &sessions,
        )
        .expect("add folder");
        assert_eq!(entries.len(), 2);

        let pptx_entry = entries
            .iter()
            .find(|e| e.original_name == "ClientDeck/Q4/slides.pptx")
            .expect("relative folder path preserved");

        // 2. Decrypt non-previewable `.pptx` to private session temp dir and verify auto-cleanup on lock
        let temp_open_path =
            prepare_vault_entry_temp_open(&vault_id, &pptx_entry.id, &sessions).expect("temp open");
        assert!(temp_open_path.exists());
        assert_eq!(
            temp_open_path.file_name().unwrap().to_string_lossy(),
            "slides.pptx"
        );
        assert_eq!(fs::read(&temp_open_path).unwrap(), b"pptx-binary-slides");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let parent_mode = fs::metadata(temp_open_path.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(parent_mode, 0o700);
        }

        // Export folder entries and verify relative folder hierarchy is recreated on disk
        let export_root = tempdir().unwrap();
        let exported_count =
            export_vault_entries(&vault_id, &[], export_root.path(), &sessions).expect("export");
        assert_eq!(exported_count, 2);
        assert_eq!(
            fs::read(
                export_root
                    .path()
                    .join("ClientDeck")
                    .join("Q4")
                    .join("slides.pptx")
            )
            .unwrap(),
            b"pptx-binary-slides"
        );
        assert_eq!(
            fs::read(export_root.path().join("ClientDeck").join("summary.docx")).unwrap(),
            b"docx-binary-summary"
        );

        // Locking vault must automatically wipe and delete the decrypted temp file & folder!
        assert!(sessions.lock_vault(&vault_id));
        assert!(!temp_open_path.exists());

        // 3. Password-protected vault removal & permanent deletion
        assert!(verify_vault_password(&vault_id, "wrong-pin", &store).is_err());
        assert!(remove_known_vault_verified(&vault_id, "wrong-pin", &store, &sessions).is_err());
        assert!(
            delete_vault_permanently_verified(&vault_id, "wrong-pin", &store, &sessions).is_err()
        );
        assert!(vault_path.exists());

        // Valid password allows permanent deletion from disk
        let remaining =
            delete_vault_permanently_verified(&vault_id, "strong-pin-7788", &store, &sessions)
                .expect("verified permanent delete");
        assert!(remaining.is_empty());
        assert!(!vault_path.exists());
    }
}
