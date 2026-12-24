# FileNest Architecture

FileNest (`com.filenest.desktop`) is a 100% local desktop application built with **React 19 + TypeScript + Tailwind CSS v4** on the frontend and **Rust + Tauri v2** on the backend. Zero cloud services, zero telemetry, and strict local filesystem & cryptographic guarantees.

---

## 1. System Overview

```mermaid
flowchart LR
    subgraph Frontend["React 19 + TypeScript UI"]
        UI["OrganizeView / RenameView / VaultsView / SettingsView"]
        Modal["VaultPreviewModal (In-Memory Image / Text / PDF)"]
    end

    subgraph IPC["Tauri v2 IPC (src-tauri/src/lib.rs)"]
        Cmds["Typed #[tauri::command] Handlers"]
    end

    subgraph Core["Rust Core Modules (src-tauri/src/)"]
        Organize["organize.rs\n(Preview & Sort by Type/Date)"]
        Rename["rename.rs\n(Rule Stack & Conflict Guard)"]
        Vault["vault.rs\n(Multi-Vault Crypto & Sessions)"]
        Safety["safety.rs\n(Exclusion & Path Guards)"]
        Atomic["atomic.rs\n(Atomic Writes & EXDEV Fallback)"]
        History["history.rs\n(Persistent Batch Undo)"]
        State["state.rs\n(Settings & Known Vaults)"]
    end

    UI <-->|invoke| Cmds
    Modal <-->|invoke| Cmds
    Cmds --> Organize
    Cmds --> Rename
    Cmds --> Vault
    Cmds --> State
    Organize --> Safety
    Organize --> Atomic
    Organize --> History
    Rename --> Safety
    Rename --> History
    Vault --> Safety
    Vault --> Atomic
    Vault --> State
    History --> Atomic
    State --> Atomic
```

### Module Responsibilities
- **`lib.rs`**: Tauri v2 builder, managed `AppState` (`StateStore`, `HistoryStore`, `VaultSessionManager`), background auto-lock sweep, and window-close zeroization hook.
- **`organize.rs`**: Scans folders (respecting `safety.rs` exclusions), computes `Before → After` move plans by file type or `YYYY-MM`, resolves collisions, and records undo batches.
- **`rename.rs`**: Evaluates stackable plain-language rules (Find/Replace, Prefix/Suffix with `{date}`, Auto Numbering, Case/Space cleanup), flags conflicts, and executes 2-phase UUID renames.
- **`vault.rs`**: Manages portable encrypted vaults, Argon2id key wrapping, 1 MiB chunked AES-256-GCM streaming I/O, in-memory preview (`<= 35 MiB`), and per-session `0700` temp-open tracking.
- **`atomic.rs`**: Crash-safe `atomic_write_bytes` / `atomic_write_json` (`.tmp` → `flush()` → `sync_all()` → `rename()`) and cross-partition move (`copy_sync_and_remove`).
- **`safety.rs`**: Blocks OS/root directories, symlinks, dotfiles, `.git`, `node_modules`, and existing FileNest vaults (`filenest-vault.json` / `*.fnvault`).
- **`history.rs` & `state.rs`**: Persistent JSON stores (`history.json` and `state.json`) under the OS app data directory.

---

## 2. Vault Envelope Encryption & Memory / Temp Cleanup

Each vault is a self-contained portable directory containing `filenest-vault.json` (header), `index.fnvault` (encrypted manifest), and `blobs/<uuid>.fnvault` (encrypted file payloads).

```mermaid
flowchart TD
    Pass["User Password or 160-bit Recovery Key"] -->|"Argon2id (64 MiB, t=3, p=1) + 128-bit salt"| KEK["256-bit Key Encryption Key (Zeroizing)"]
    KEK -->|"AES-256-GCM unwrap (AAD: vault_id)"| DEK["256-bit Data Encryption Key (Zeroizing)"]
    DEK -->|"AES-256-GCM (AAD: FNIDX001 || vault_id)"| Index["index.fnvault (Original Names, Sizes, MIME, Timestamps)"]
    DEK -->|"1 MiB Chunked AES-256-GCM\n(AAD: FNVLT001 || vault_id || uuid || base_nonce || chunk_idx || is_final)"| Blobs["blobs/<uuid>.fnvault"]
```

### Key Security Properties
- **Instant Password Rotation & Recovery:** Changing a password or unlocking with the 160-bit Recovery Key only re-wraps the random 256-bit `DEK` in `filenest-vault.json`; encrypted blobs never need re-encryption.
- **Chunked Authenticated Streaming (`1 MiB`):** Each chunk derives a unique 96-bit nonce (`base_nonce` XOR `chunk_index`) and binds `vault_id`, `blob_uuid`, `chunk_index`, and `is_final` in AAD—preventing bit-flips, chunk reordering, cross-vault splicing, and silent truncation.
- **Memory & Temp Hygiene:**
  - Unlocked DEKs are held in `zeroize::Zeroizing<[u8; 32]>` inside `VaultSessionManager` and wiped on manual **Lock**, inactivity timeout (default 5 min), or app exit.
  - **In-App Preview** (`VaultPreviewModal`) decrypts images, text, and PDFs directly into RAM (`MAX_PREVIEW_BYTES = 35 MiB`) over Tauri IPC without touching disk.
  - **Open Externally** (`prepare_vault_entry_temp_open`) decrypts into a per-session `0700` temp directory (`0600` file permissions on Unix) and deletes all temp artifacts when the vault locks or the app exits.

---

## 3. Crash-Safe File Operations

1. **Atomic Metadata & Manifest Persistence (`atomic.rs`):**
   Every write to `state.json`, `history.json`, `filenest-vault.json`, and `index.fnvault` writes to a unique sibling `.tmp` file (`0600` on Unix), calls `flush()` + `sync_all()`, closes the handle, atomically `rename()`s over the target, and fsyncs the parent directory on Unix.
2. **Cross-Partition Move Fallback (`EXDEV`):**
   When `fs::rename` fails with `EXDEV` (Unix `18`) or `ERROR_NOT_SAME_DEVICE` (Windows `17`), `copy_sync_and_remove` streams the source to a sibling `.tmp` file on the destination filesystem, flushes and `sync_all()`s, atomically renames `.tmp` to the destination, and removes the source only after the destination is durable.
3. **2-Phase UUID Batch Rename (`rename.rs`):**
   To prevent data loss on swap collisions (`a.txt` ↔ `b.txt`) or Windows case-only renames (`photo.jpg` → `PHOTO.jpg`), renames first move every active file to a unique temporary staging name in the same directory, then rename from staging to the final target.
4. **Persistent 1-Click Undo (`history.rs`):**
   Applied Organize and Rename batches are persisted in `history.json` with exact `(from, to)` pairs and `created_dirs`, allowing one-click rollback across sessions (including deepest-first cleanup of empty folders created by Organize).
