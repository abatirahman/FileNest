use crate::atomic::{atomic_write_json, move_file_safe};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use uuid::Uuid;

const MAX_HISTORY_BATCHES: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BatchKind {
    Organize,
    Rename,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordedMove {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryBatch {
    pub id: String,
    pub kind: BatchKind,
    pub created_at: String,
    pub target_dir: String,
    pub moves: Vec<RecordedMove>,
    pub created_dirs: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryFile {
    batches: Vec<HistoryBatch>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchSummary {
    pub id: String,
    pub kind: BatchKind,
    pub created_at: String,
    pub target_dir: String,
    pub move_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoAvailability {
    pub last_organize: Option<BatchSummary>,
    pub last_rename: Option<BatchSummary>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoOutcome {
    pub batch_id: String,
    pub kind: BatchKind,
    pub restored_files: usize,
    pub cleaned_folders: usize,
}

pub struct HistoryStore {
    file_path: PathBuf,
    inner: Mutex<HistoryFile>,
}

impl HistoryStore {
    pub fn load_or_init(app_data_dir: &Path) -> Result<Self, String> {
        fs::create_dir_all(app_data_dir)
            .map_err(|e| format!("Failed to prepare app data directory: {}", e))?;

        let file_path = app_data_dir.join("history.json");
        let loaded = if file_path.exists() {
            match fs::read(&file_path) {
                Ok(bytes) => serde_json::from_slice::<HistoryFile>(&bytes).unwrap_or_default(),
                Err(_) => HistoryFile::default(),
            }
        } else {
            let empty = HistoryFile::default();
            atomic_write_json(&file_path, &empty)?;
            empty
        };

        Ok(Self {
            file_path,
            inner: Mutex::new(loaded),
        })
    }

    pub fn record_batch(
        &self,
        kind: BatchKind,
        target_dir: &Path,
        moves: Vec<RecordedMove>,
        created_dirs: Vec<PathBuf>,
    ) -> Result<HistoryBatch, String> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| "Undo history lock poisoned.".to_string())?;

        let batch = HistoryBatch {
            id: Uuid::new_v4().to_string(),
            kind,
            created_at: Utc::now().to_rfc3339(),
            target_dir: target_dir.to_string_lossy().to_string(),
            moves,
            created_dirs: created_dirs
                .into_iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect(),
        };

        guard.batches.push(batch.clone());
        if guard.batches.len() > MAX_HISTORY_BATCHES {
            let excess = guard.batches.len() - MAX_HISTORY_BATCHES;
            guard.batches.drain(0..excess);
        }

        atomic_write_json(&self.file_path, &*guard)?;
        Ok(batch)
    }

    pub fn availability(&self) -> UndoAvailability {
        let guard = match self.inner.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };

        let to_summary = |b: &HistoryBatch| BatchSummary {
            id: b.id.clone(),
            kind: b.kind,
            created_at: b.created_at.clone(),
            target_dir: b.target_dir.clone(),
            move_count: b.moves.len(),
        };

        let last_organize = guard
            .batches
            .iter()
            .rev()
            .find(|b| b.kind == BatchKind::Organize)
            .map(to_summary);

        let last_rename = guard
            .batches
            .iter()
            .rev()
            .find(|b| b.kind == BatchKind::Rename)
            .map(to_summary);

        UndoAvailability {
            last_organize,
            last_rename,
        }
    }

    /// Atomically undoes the most recent batch of `kind` using two-phase UUID staging
    /// so swap renames and case-only renames restore safely without overwriting user files.
    pub fn undo_latest(&self, kind: BatchKind) -> Result<UndoOutcome, String> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| "Undo history lock poisoned.".to_string())?;

        let pos = guard
            .batches
            .iter()
            .rposition(|b| b.kind == kind)
            .ok_or_else(|| "No recent action available to undo.".to_string())?;

        let batch = guard.batches[pos].clone();

        // Pre-validate: every recorded `to` file must currently exist, and every `from` target
        // must either not exist OR be one of the `to` paths being vacated in this batch.
        let mut vacated_set: HashSet<String> = HashSet::with_capacity(batch.moves.len());
        for mv in &batch.moves {
            let to_path = Path::new(&mv.to);
            if !to_path.exists() {
                return Err(format!(
                    "Cannot undo safely because '{}' was moved or deleted externally.",
                    to_path.display()
                ));
            }
            vacated_set.insert(normalize_path_key(to_path));
        }

        for mv in &batch.moves {
            let from_path = Path::new(&mv.from);
            if from_path.exists() && !vacated_set.contains(&normalize_path_key(from_path)) {
                return Err(format!(
                    "Cannot undo safely because a different file already exists at '{}'.",
                    from_path.display()
                ));
            }
        }

        // Phase 1: Move all `to` paths to temporary staging siblings
        let mut staged: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::with_capacity(batch.moves.len());
        for mv in batch.moves.iter().rev() {
            let current_to = PathBuf::from(&mv.to);
            let restore_from = PathBuf::from(&mv.from);
            let stage_parent = current_to
                .parent()
                .ok_or_else(|| "Invalid path during undo.".to_string())?;
            let tmp_path =
                stage_parent.join(format!(".filenest_undo_{}.tmp", Uuid::new_v4().simple()));

            if let Err(e) = fs::rename(&current_to, &tmp_path) {
                // Rollback already-staged files
                for (orig_to, tmp, _) in staged.into_iter().rev() {
                    let _ = fs::rename(&tmp, &orig_to);
                }
                return Err(format!("Undo failed during staging: {}", e));
            }

            staged.push((current_to, tmp_path, restore_from));
        }

        // Phase 2: Move staged files back to original `from` paths (supports cross-partition restore)
        let mut finalized: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::with_capacity(staged.len());
        for (orig_to, tmp_path, restore_from) in staged {
            if let Some(parent) = restore_from.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if restore_from.exists() {
                // Should never happen due to Phase 1 vacating all moved files
                for (done_orig_to, done_tmp, done_from) in finalized.into_iter().rev() {
                    let _ = move_file_safe(&done_from, &done_tmp);
                    let _ = move_file_safe(&done_tmp, &done_orig_to);
                }
                let _ = move_file_safe(&tmp_path, &orig_to);
                return Err(format!(
                    "Undo aborted to avoid overwriting '{}'.",
                    restore_from.display()
                ));
            }

            if let Err(e) = move_file_safe(&tmp_path, &restore_from) {
                for (done_orig_to, done_tmp, done_from) in finalized.into_iter().rev() {
                    let _ = move_file_safe(&done_from, &done_tmp);
                    let _ = move_file_safe(&done_tmp, &done_orig_to);
                }
                let _ = move_file_safe(&tmp_path, &orig_to);
                return Err(format!("Undo failed while restoring files: {}", e));
            }

            finalized.push((orig_to, tmp_path, restore_from));
        }

        // Clean up empty directories created by this batch (deepest path first)
        let mut dirs_to_clean: Vec<PathBuf> =
            batch.created_dirs.iter().map(PathBuf::from).collect();
        dirs_to_clean.sort_by(|a, b| b.components().count().cmp(&a.components().count()));

        let mut cleaned_folders = 0usize;
        for dir in dirs_to_clean {
            // `fs::remove_dir` strictly removes ONLY empty directories
            if dir.is_dir() && fs::remove_dir(&dir).is_ok() {
                cleaned_folders += 1;
            }
        }

        guard.batches.remove(pos);
        atomic_write_json(&self.file_path, &*guard)?;

        Ok(UndoOutcome {
            batch_id: batch.id,
            kind,
            restored_files: finalized.len(),
            cleaned_folders,
        })
    }
}

fn normalize_path_key(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    if cfg!(windows) {
        raw.to_ascii_lowercase()
    } else {
        raw
    }
}
