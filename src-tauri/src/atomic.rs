use serde::Serialize;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Write};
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

fn is_cross_device_error(err: &io::Error) -> bool {
    #[cfg(unix)]
    {
        // EXDEV = 18 on Linux/macOS/BSD
        if err.raw_os_error() == Some(18) {
            return true;
        }
    }
    #[cfg(windows)]
    {
        // ERROR_NOT_SAME_DEVICE = 17 on Windows
        if err.raw_os_error() == Some(17) {
            return true;
        }
    }
    // Also match ErrorKind::CrossesDevices via Debug/string representation across Rust versions
    format!("{:?}", err.kind()) == "CrossesDevices"
}

/// Crash-safe cross-partition file move fallback:
/// Streams `src` to a sibling `.tmp` file in `dst`'s directory, calls `flush()` + `sync_all()`,
/// atomically renames `.tmp` -> `dst` on the destination filesystem, and only then removes `src`.
pub fn copy_sync_and_remove(src: &Path, dst: &Path) -> Result<(), String> {
    let dst_parent = dst
        .parent()
        .ok_or_else(|| "Invalid destination path without parent directory.".to_string())?;
    fs::create_dir_all(dst_parent).map_err(|e| {
        format!(
            "Failed to prepare destination directory '{}': {}",
            dst_parent.display(),
            e
        )
    })?;

    if dst.exists() {
        return Err(format!(
            "Refusing to overwrite existing file '{}'.",
            dst.display()
        ));
    }

    let src_meta = fs::symlink_metadata(src)
        .map_err(|e| format!("Failed inspecting source file '{}': {}", src.display(), e))?;
    if src_meta.file_type().is_symlink() || !src_meta.is_file() {
        return Err("Only regular files can be moved across partitions.".to_string());
    }
    let expected_len = src_meta.len();

    let tmp_dst = dst_parent.join(format!(".filenest_xdev_{}.tmp", Uuid::new_v4().simple()));

    let stage_res = (|| -> Result<(), String> {
        let in_file = File::open(src)
            .map_err(|e| format!("Failed opening source file '{}': {}", src.display(), e))?;
        let mut reader = BufReader::with_capacity(256 * 1024, in_file);

        let out_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_dst)
            .map_err(|e| {
                format!(
                    "Failed creating temporary file on destination drive '{}': {}",
                    dst_parent.display(),
                    e
                )
            })?;
        let mut writer = BufWriter::with_capacity(256 * 1024, out_file);

        let copied = io::copy(&mut reader, &mut writer)
            .map_err(|e| format!("Failed copying data across drives: {}", e))?;
        if copied != expected_len {
            return Err("Cross-drive copy size mismatch; aborting move.".to_string());
        }

        writer
            .flush()
            .map_err(|e| format!("Failed flushing destination file buffer: {}", e))?;
        let inner = writer
            .into_inner()
            .map_err(|_| "Failed finalizing destination file buffer.".to_string())?;
        inner
            .sync_all()
            .map_err(|e| format!("Failed syncing destination file to disk: {}", e))?;

        let _ = inner.set_permissions(src_meta.permissions());
        drop(inner);

        if dst.exists() {
            return Err(format!(
                "Aborted move because '{}' appeared concurrently.",
                dst.display()
            ));
        }

        fs::rename(&tmp_dst, dst)
            .map_err(|e| format!("Failed finalizing destination file '{}': {}", dst.display(), e))?;

        #[cfg(unix)]
        {
            if let Ok(dir) = File::open(dst_parent) {
                let _ = dir.sync_all();
            }
        }

        Ok(())
    })();

    if let Err(err) = stage_res {
        if tmp_dst.exists() {
            let _ = fs::remove_file(&tmp_dst);
        }
        return Err(err);
    }

    fs::remove_file(src).map_err(|e| {
        format!(
            "File copied safely to '{}', but failed removing original '{}': {}",
            dst.display(),
            src.display(),
            e
        )
    })?;

    Ok(())
}

/// Moves a file from `src` to `dst`, falling back cleanly to `copy_sync_and_remove` on `EXDEV`.
pub fn move_file_safe(src: &Path, dst: &Path) -> Result<(), String> {
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(err) if is_cross_device_error(&err) => copy_sync_and_remove(src, dst),
        Err(err) => Err(format!(
            "Failed moving '{}' to '{}': {}",
            src.display(),
            dst.display(),
            err
        )),
    }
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

    #[test]
    fn copy_sync_and_remove_transfers_cleanly_without_leftover_tmp() {
        let src_dir = tempdir().expect("src_dir");
        let dst_dir = tempdir().expect("dst_dir");

        let src_file = src_dir.path().join("archive.zip");
        let dst_file = dst_dir.path().join("Sub").join("archive.zip");
        let payload = b"cross-partition-verified-payload-bytes";
        fs::write(&src_file, payload).unwrap();

        copy_sync_and_remove(&src_file, &dst_file).expect("cross-device fallback move");
        assert!(!src_file.exists());
        assert_eq!(fs::read(&dst_file).unwrap(), payload);

        // Zero leftover .tmp files in destination folder
        let dst_entries: Vec<_> = fs::read_dir(dst_file.parent().unwrap())
            .unwrap()
            .filter_map(Result::ok)
            .collect();
        assert_eq!(dst_entries.len(), 1);
    }
}
