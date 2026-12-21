use serde::Serialize;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// Crash-safe atomic file write:
/// 1. Writes complete payload to a unique sibling `.tmp` file in the same directory.
/// 2. Calls `flush()` and `sync_all()` to force data to physical storage.
/// 3. Closes handle and atomically renames over `target`.
/// 4. On Unix, fsyncs parent directory entry. Cleans up `.tmp` on any intermediate failure.
pub fn atomic_write_bytes(target: &Path, data: &[u8]) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| "Invalid target file path without parent directory.".to_string())?;

    fs::create_dir_all(parent)
        .map_err(|e| format!("Failed to prepare directory '{}': {}", parent.display(), e))?;

    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("filenest");

    let tmp_name = format!(".{}.{}.tmp", file_name, Uuid::new_v4().simple());
    let tmp_path: PathBuf = parent.join(tmp_name);

    let write_res = (|| -> Result<(), String> {
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);

        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }

        let mut file = opts
            .open(&tmp_path)
            .map_err(|e| format!("Failed to create temporary file: {}", e))?;

        file.write_all(data)
            .map_err(|e| format!("Failed to write file data: {}", e))?;

        file.flush()
            .map_err(|e| format!("Failed to flush file buffer: {}", e))?;

        file.sync_all()
            .map_err(|e| format!("Failed to sync file to disk: {}", e))?;

        // Explicitly close handle before rename (required for reliable replacement on Windows)
        drop(file);

        fs::rename(&tmp_path, target)
            .map_err(|e| format!("Failed to finalize atomic file save: {}", e))?;

        #[cfg(unix)]
        {
            if let Ok(dir) = fs::File::open(parent) {
                let _ = dir.sync_all();
            }
        }

        Ok(())
    })();

    if write_res.is_err() && tmp_path.exists() {
        let _ = fs::remove_file(&tmp_path);
    }

    write_res
}

pub fn atomic_write_json<T: Serialize>(target: &Path, value: &T) -> Result<(), String> {
    let serialized = serde_json::to_vec_pretty(value)
        .map_err(|e| format!("Failed to serialize JSON data: {}", e))?;
    atomic_write_bytes(target, &serialized)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use tempfile::tempdir;

    #[derive(Debug, Serialize, Deserialize, PartialEq)]
    struct SampleConfig {
        name: String,
        count: u32,
    }

    #[test]
    fn atomic_write_creates_and_overwrites_cleanly() {
        let dir = tempdir().expect("tempdir");
        let file_path = dir.path().join("state.json");

        let first = SampleConfig {
            name: "initial".into(),
            count: 1,
        };
        atomic_write_json(&file_path, &first).expect("first write");
        let loaded_first: SampleConfig =
            serde_json::from_slice(&fs::read(&file_path).unwrap()).unwrap();
        assert_eq!(loaded_first, first);

        let second = SampleConfig {
            name: "updated".into(),
            count: 42,
        };
        atomic_write_json(&file_path, &second).expect("second write");
        let loaded_second: SampleConfig =
            serde_json::from_slice(&fs::read(&file_path).unwrap()).unwrap();
        assert_eq!(loaded_second, second);

        // Verify zero leftover .tmp files in directory
        let entries: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .collect();
        assert_eq!(entries.len(), 1);
    }
}
