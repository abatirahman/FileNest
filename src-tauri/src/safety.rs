use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub const VAULT_MARKER_FILE: &str = "filenest-vault.json";
pub const VAULT_INDEX_FILE: &str = "index.fnvault";
pub const VAULT_BLOB_EXT: &str = "fnvault";

const PROTECTED_DIR_NAMES: &[&str] = &[
    ".git",
    ".svn",
    ".hg",
    "node_modules",
    "__pycache__",
    "$recycle.bin",
    "system volume information",
];

const PROTECTED_FILE_NAMES: &[&str] = &[
    "filenest-vault.json",
    "index.fnvault",
    "desktop.ini",
    "thumbs.db",
    ".ds_store",
];

/// Returns true if `dir` directly contains `filenest-vault.json`.
pub fn is_vault_dir(dir: &Path) -> bool {
    dir.is_dir() && dir.join(VAULT_MARKER_FILE).exists()
}

/// Returns true if `path` is a vault folder or lies anywhere inside a vault folder.
pub fn is_inside_vault(path: &Path) -> bool {
    let mut current = Some(path);
    while let Some(p) = current {
        if p.join(VAULT_MARKER_FILE).exists() {
            return true;
        }
        current = p.parent();
    }
    false
}

#[cfg(windows)]
fn has_windows_hidden_or_system_attr(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
    if let Ok(meta) = fs::symlink_metadata(path) {
        let attrs = meta.file_attributes();
        return (attrs & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM)) != 0;
    }
    false
}

#[cfg(not(windows))]
fn has_windows_hidden_or_system_attr(_path: &Path) -> bool {
    false
}

/// Returns true if a subfolder should be skipped during scanning/organizing.
pub fn should_exclude_dir(dir: &Path) -> bool {
    if let Ok(meta) = fs::symlink_metadata(dir) {
        if meta.file_type().is_symlink() {
            return true;
        }
    }

    if is_vault_dir(dir) || has_windows_hidden_or_system_attr(dir) {
        return true;
    }

    if let Some(name) = dir.file_name().and_then(|n| n.to_str()) {
        if name.starts_with('.') {
            return true;
        }
        let lower = name.to_ascii_lowercase();
        if PROTECTED_DIR_NAMES.contains(&lower.as_str()) {
            return true;
        }
    }

    false
}

/// Returns true if a file should be skipped during scanning/organizing/renaming.
pub fn should_exclude_file(file: &Path) -> bool {
    let meta = match fs::symlink_metadata(file) {
        Ok(m) => m,
        Err(_) => return true,
    };

    if meta.file_type().is_symlink() || !meta.is_file() {
        return true;
    }

    if has_windows_hidden_or_system_attr(file) || is_inside_vault(file) {
        return true;
    }

    if let Some(name) = file.file_name().and_then(|n| n.to_str()) {
        if name.starts_with('.') {
            return true;
        }
        let lower = name.to_ascii_lowercase();
        if PROTECTED_FILE_NAMES.contains(&lower.as_str()) {
            return true;
        }
    }

    if let Some(ext) = file.extension().and_then(|e| e.to_str()) {
        if ext.eq_ignore_ascii_case(VAULT_BLOB_EXT) {
            return true;
        }
    }

    false
}

fn user_home_dir() -> Option<PathBuf> {
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .and_then(|p| fs::canonicalize(p).ok())
}

fn is_dangerous_system_path(canonical: &Path) -> bool {
    // Reject filesystem root (`/` on Unix, `C:\` on Windows)
    if canonical.parent().is_none() {
        return true;
    }

    // Reject naked user home directory itself (subfolders like ~/Downloads are allowed)
    if let Some(home) = user_home_dir() {
        if canonical == home {
            return true;
        }
    }

    let normalized = canonical
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();

    // Strip Windows extended-length prefix `//?/` if present after canonicalize
    let stripped = normalized.strip_prefix("//?/").unwrap_or(&normalized);

    // Check Windows drive root like `c:` or `c:/`
    let trimmed = stripped.trim_end_matches('/');
    if trimmed.len() == 2 && trimmed.as_bytes()[1] == b':' {
        return true;
    }

    // Reject Unix system hierarchies
    const UNIX_FORBIDDEN_EXACT: &[&str] = &[
        "", "/home", "/Users", "/root", "/etc", "/usr", "/bin", "/sbin", "/lib", "/lib32",
        "/lib64", "/var", "/proc", "/sys", "/dev", "/boot", "/run", "/opt", "/snap",
    ];
    if UNIX_FORBIDDEN_EXACT
        .iter()
        .any(|p| trimmed.eq_ignore_ascii_case(p))
    {
        return true;
    }

    const UNIX_FORBIDDEN_PREFIXES: &[&str] = &[
        "/etc/", "/usr/", "/bin/", "/sbin/", "/lib/", "/lib64/", "/proc/", "/sys/", "/dev/",
        "/boot/", "/run/", "/snap/",
    ];
    if UNIX_FORBIDDEN_PREFIXES
        .iter()
        .any(|prefix| stripped.starts_with(prefix))
    {
        return true;
    }

    // Reject Windows system hierarchies (e.g. c:/windows, c:/program files)
    if trimmed.len() >= 3 && trimmed.as_bytes()[1] == b':' && trimmed.as_bytes()[2] == b'/' {
        let after_drive = &trimmed[2..]; // starts with `/`
        const WIN_FORBIDDEN_EXACT: &[&str] = &[
            "/windows",
            "/program files",
            "/program files (x86)",
            "/programdata",
            "/users",
            "/$recycle.bin",
            "/system volume information",
            "/recovery",
        ];
        if WIN_FORBIDDEN_EXACT.contains(&after_drive) {
            return true;
        }
        const WIN_FORBIDDEN_PREFIXES: &[&str] = &[
            "/windows/",
            "/program files/",
            "/program files (x86)/",
            "/programdata/",
            "/$recycle.bin/",
            "/system volume information/",
            "/recovery/",
        ];
        if WIN_FORBIDDEN_PREFIXES
            .iter()
            .any(|p| after_drive.starts_with(p))
        {
            return true;
        }
    }

    false
}

/// Validates and canonicalizes a user-chosen target folder for Organize or Rename.
pub fn validate_target_directory(raw_path: &str) -> Result<PathBuf, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err("Please select a target folder first.".to_string());
    }

    let candidate = PathBuf::from(trimmed);
    if !candidate.exists() {
        return Err("The selected folder does not exist.".to_string());
    }

    let symlink_meta = fs::symlink_metadata(&candidate)
        .map_err(|e| format!("Cannot inspect selected folder: {}", e))?;
    if symlink_meta.file_type().is_symlink() {
        return Err("Symbolic link folders are skipped for safety.".to_string());
    }

    let canonical = fs::canonicalize(&candidate)
        .map_err(|e| format!("Cannot resolve selected folder path: {}", e))?;

    if !canonical.is_dir() {
        return Err("The selected path is not a folder.".to_string());
    }

    if is_dangerous_system_path(&canonical) {
        return Err(
            "Refusing to modify a protected root or operating system directory. Please choose a specific user subfolder."
                .to_string(),
        );
    }

    if is_inside_vault(&canonical) {
        return Err(
            "This folder belongs to a protected FileNest Vault and cannot be organized or batch-renamed."
                .to_string(),
        );
    }

    if should_exclude_dir(&canonical) {
        return Err(
            "Hidden system folders, .git folders, and node_modules folders are protected from modification."
                .to_string(),
        );
    }

    Ok(canonical)
}

/// Validates whether a proposed single filename (no directory components) is safe across Windows & Linux.
pub fn validate_safe_filename(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("File name cannot be empty.".to_string());
    }
    if name == "." || name == ".." {
        return Err("Reserved relative path name.".to_string());
    }
    if name.len() > 255 {
        return Err("File name is too long (maximum 255 bytes).".to_string());
    }
    if name.ends_with(' ') || name.ends_with('.') {
        return Err("File name cannot end with a space or period.".to_string());
    }

    const FORBIDDEN_CHARS: &[char] = &['/', '\\', '<', '>', ':', '"', '|', '?', '*', '\0'];
    if name.chars().any(|c| FORBIDDEN_CHARS.contains(&c) || c.is_control()) {
        return Err("File name contains unsupported characters.".to_string());
    }

    let stem_upper = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name)
        .to_ascii_uppercase();

    const RESERVED_WIN_NAMES: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
        "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED_WIN_NAMES.contains(&stem_upper.as_str()) {
        return Err("Reserved operating system device name.".to_string());
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn detects_vault_and_protected_directories() {
        let root = tempdir().unwrap();
        let vault_dir = root.path().join("PersonalVault");
        fs::create_dir_all(vault_dir.join("blobs")).unwrap();
        fs::write(vault_dir.join(VAULT_MARKER_FILE), b"{}").unwrap();

        assert!(is_vault_dir(&vault_dir));
        assert!(is_inside_vault(&vault_dir.join("blobs")));
        assert!(should_exclude_dir(&vault_dir));
        assert!(validate_target_directory(&vault_dir.to_string_lossy()).is_err());

        let git_dir = root.path().join(".git");
        fs::create_dir_all(&git_dir).unwrap();
        assert!(should_exclude_dir(&git_dir));

        let nm_dir = root.path().join("node_modules");
        fs::create_dir_all(&nm_dir).unwrap();
        assert!(should_exclude_dir(&nm_dir));
    }

    #[test]
    fn refuses_system_roots_and_validates_filenames() {
        assert!(validate_target_directory("/").is_err());
        assert!(validate_target_directory("/etc").is_err());

        assert!(validate_safe_filename("report_2026.pdf").is_ok());
        assert!(validate_safe_filename("bad/name.txt").is_err());
        assert!(validate_safe_filename("CON.txt").is_err());
        assert!(validate_safe_filename("trailing.").is_err());
    }
}
