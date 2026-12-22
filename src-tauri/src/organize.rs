use crate::atomic::move_file_safe;
use crate::history::{BatchKind, HistoryStore, RecordedMove};
use crate::safety::{
    is_inside_vault, should_exclude_dir, should_exclude_file, validate_target_directory,
};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizeMode {
    ByType,
    ByDate,
    Direct,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictStrategy {
    #[serde(alias = "keep_both")]
    Rename,
    Skip,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OrganizeSource {
    Folder {
        #[serde(rename = "folderPath")]
        folder_path: String,
    },
    Files {
        #[serde(rename = "filePaths")]
        file_paths: Vec<String>,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrganizeRequest {
    #[serde(default)]
    pub source: Option<OrganizeSource>,
    #[serde(default)]
    pub folder_path: String,
    #[serde(default)]
    pub destination_folder: Option<String>,
    pub mode: OrganizeMode,
    #[serde(default)]
    pub include_subfolders: bool,
    #[serde(default = "default_conflict_strategy")]
    pub conflict_strategy: ConflictStrategy,
    #[serde(default)]
    pub selected_paths: Option<Vec<String>>,
}

fn default_conflict_strategy() -> ConflictStrategy {
    ConflictStrategy::Rename
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizeItemStatus {
    Ready,
    AutoRenamed,
    SkippedConflict,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrganizePreviewItem {
    pub source_path: String,
    pub relative_before: String,
    pub destination_path: Option<String>,
    pub relative_after: String,
    pub category: String,
    pub conflict: bool,
    pub status: OrganizeItemStatus,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrganizePreview {
    pub target_folder: String,
    pub source_folder: Option<String>,
    pub is_folder_source: bool,
    pub has_directory_inputs: bool,
    pub scanned_file_count: usize,
    pub items: Vec<OrganizePreviewItem>,
    pub planned_move_count: usize,
    pub conflict_count: usize,
    pub skipped_protected_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrganizeApplyResult {
    pub batch_id: String,
    pub moved_count: usize,
    pub created_folder_count: usize,
}

const TYPE_CATEGORY_FOLDERS: &[&str] = &[
    "images",
    "documents",
    "videos",
    "audio",
    "archives",
    "installers",
    "others",
];

fn is_type_category_folder_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    TYPE_CATEGORY_FOLDERS.contains(&lower.as_str())
}

fn is_yyyy_mm_folder_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.len() != 7 || bytes[4] != b'-' {
        return false;
    }
    if !bytes[0..4].iter().all(|b| b.is_ascii_digit())
        || !bytes[5..7].iter().all(|b| b.is_ascii_digit())
    {
        return false;
    }
    if let Ok(month) = name[5..7].parse::<u32>() {
        (1..=12).contains(&month)
    } else {
        false
    }
}

pub fn classify_file_type(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "svg" | "bmp" | "ico" | "tiff" | "tif"
        | "heic" | "heif" | "avif" | "raw" | "cr2" | "nef" | "psd" => "Images",

        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "rtf" | "odt"
        | "ods" | "odp" | "csv" | "md" | "epub" | "tex" => "Documents",

        "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "flv" | "m4v" | "mpeg" | "mpg"
        | "3gp" => "Videos",

        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" | "aiff" => "Audio",

        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "tgz" | "zst" | "cab" | "iso" => {
            "Archives"
        }

        "exe" | "msi" | "deb" | "rpm" | "appimage" | "dmg" | "pkg" | "apk" | "flatpak"
        | "snap" => "Installers",

        _ => "Others",
    }
}

fn classify_file_date(path: &Path) -> String {
    if let Ok(meta) = fs::metadata(path) {
        if let Ok(modified) = meta.modified() {
            let dt: DateTime<Local> = DateTime::from(modified);
            return dt.format("%Y-%m").to_string();
        }
    }
    Local::now().format("%Y-%m").to_string()
}

fn normalize_collision_key(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_ascii_lowercase()
}

fn split_collision_stem_and_ext(file_name: &str) -> (&str, Option<&str>) {
    const COMPOUND_EXTS: &[&str] = &[
        ".tar.gz",
        ".tar.bz2",
        ".tar.xz",
        ".tar.zst",
        ".tar.lz",
        ".tar.lz4",
        ".tar.lzma",
        ".tar.br",
    ];
    let lower = file_name.to_ascii_lowercase();
    for comp in COMPOUND_EXTS {
        if lower.len() > comp.len() && lower.ends_with(comp) {
            let split_idx = file_name.len() - comp.len();
            return (&file_name[..split_idx], Some(&file_name[split_idx + 1..]));
        }
    }
    match file_name.rfind('.') {
        Some(idx) if idx > 0 && idx < file_name.len() - 1 => {
            (&file_name[..idx], Some(&file_name[idx + 1..]))
        }
        _ => (file_name, None),
    }
}

fn next_available_destination(
    dest_dir: &Path,
    file_name: &str,
    reserved: &HashSet<String>,
) -> PathBuf {
    let (stem, ext) = split_collision_stem_and_ext(file_name);

    let mut counter = 1u32;
    loop {
        let candidate_name = match ext {
            Some(e) if !e.is_empty() => format!("{} ({}).{}", stem, counter, e),
            _ => format!("{} ({})", stem, counter),
        };
        let candidate_path = dest_dir.join(candidate_name);
        let key = normalize_collision_key(&candidate_path);
        if !candidate_path.exists() && !reserved.contains(&key) {
            return candidate_path;
        }
        counter += 1;
    }
}

struct CollectedCandidates {
    source_display_root: PathBuf,
    single_source_folder: Option<PathBuf>,
    is_folder_source: bool,
    has_directory_inputs: bool,
    candidates: Vec<(PathBuf, PathBuf)>,
    skipped_protected_count: usize,
}

fn scan_directory_candidates(
    root: &Path,
    custom_dest_root: Option<&Path>,
    mode: OrganizeMode,
    include_subfolders: bool,
    seen: &mut HashSet<PathBuf>,
    candidates: &mut Vec<(PathBuf, PathBuf)>,
    skipped_protected_count: &mut usize,
) -> Result<(), String> {
    let effective_dest = custom_dest_root.unwrap_or(root);
    let in_place = effective_dest == root;

    if include_subfolders {
        let mut iter = WalkDir::new(root).follow_links(false).into_iter();
        while let Some(entry_res) = iter.next() {
            let entry = match entry_res {
                Ok(e) => e,
                Err(_) => continue,
            };
            if entry.depth() == 0 {
                continue;
            }
            let path = entry.path();
            if entry.file_type().is_symlink() {
                *skipped_protected_count += 1;
                if path.is_dir() {
                    iter.skip_current_dir();
                }
                continue;
            }
            if entry.file_type().is_dir() {
                if should_exclude_dir(path) {
                    *skipped_protected_count += 1;
                    iter.skip_current_dir();
                    continue;
                }

                // Always guard against infinite loops when destination_dir is nested inside source_dir
                if !in_place {
                    if path == effective_dest || path.starts_with(effective_dest) {
                        iter.skip_current_dir();
                        continue;
                    }
                    if let Ok(canon_sub) = fs::canonicalize(path) {
                        if canon_sub == effective_dest || canon_sub.starts_with(effective_dest) {
                            iter.skip_current_dir();
                            continue;
                        }
                    }
                }

                // Anti-loop category/date subfolder skipping applies STRICTLY when destination_dir == source_dir
                if in_place && entry.depth() == 1 {
                    if let Some(dir_name) = path.file_name().and_then(|n| n.to_str()) {
                        let skip_in_place_cat = match mode {
                            OrganizeMode::ByType => is_type_category_folder_name(dir_name),
                            OrganizeMode::ByDate => is_yyyy_mm_folder_name(dir_name),
                            OrganizeMode::Direct => false,
                        };
                        if skip_in_place_cat {
                            iter.skip_current_dir();
                            continue;
                        }
                    }
                }

                continue;
            }
            if should_exclude_file(path) {
                *skipped_protected_count += 1;
                continue;
            }
            let pb = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
            if seen.insert(pb.clone()) {
                candidates.push((pb, root.to_path_buf()));
            }
        }
    } else {
        let read_dir = fs::read_dir(root)
            .map_err(|e| format!("Failed to read directory '{}': {}", root.display(), e))?;
        for entry_res in read_dir {
            let entry = match entry_res {
                Ok(e) => e,
                Err(_) => continue,
            };
            let path = entry.path();
            let ft = match entry.file_type() {
                Ok(ft) => ft,
                Err(_) => continue,
            };
            if ft.is_symlink() {
                *skipped_protected_count += 1;
                continue;
            }
            if ft.is_dir() {
                if should_exclude_dir(&path) {
                    *skipped_protected_count += 1;
                }
                continue;
            }
            if should_exclude_file(&path) {
                *skipped_protected_count += 1;
                continue;
            }
            let pb = fs::canonicalize(&path).unwrap_or(path);
            if seen.insert(pb.clone()) {
                candidates.push((pb, root.to_path_buf()));
            }
        }
    }
    Ok(())
}

fn collect_organize_candidates(
    req: &OrganizeRequest,
    custom_dest_root: Option<&Path>,
) -> Result<CollectedCandidates, String> {
    let mut skipped_protected_count = 0usize;
    let mut candidates: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();

    match &req.source {
        Some(OrganizeSource::Folder { folder_path }) => {
            let root = validate_target_directory(folder_path)?;
            scan_directory_candidates(
                &root,
                custom_dest_root,
                req.mode,
                req.include_subfolders,
                &mut seen,
                &mut candidates,
                &mut skipped_protected_count,
            )?;
            Ok(CollectedCandidates {
                single_source_folder: Some(root.clone()),
                source_display_root: root,
                is_folder_source: true,
                has_directory_inputs: true,
                candidates,
                skipped_protected_count,
            })
        }
        None => {
            let root = validate_target_directory(&req.folder_path)?;
            scan_directory_candidates(
                &root,
                custom_dest_root,
                req.mode,
                req.include_subfolders,
                &mut seen,
                &mut candidates,
                &mut skipped_protected_count,
            )?;
            Ok(CollectedCandidates {
                single_source_folder: Some(root.clone()),
                source_display_root: root,
                is_folder_source: true,
                has_directory_inputs: true,
                candidates,
                skipped_protected_count,
            })
        }
        Some(OrganizeSource::Files { file_paths }) => {
            let non_empty: Vec<&str> = file_paths
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();

            if non_empty.is_empty() {
                return Err("Please select files or a folder first.".to_string());
            }

            // Single dropped/picked folder behaves identically to `Select Folder`
            if non_empty.len() == 1 {
                let single = PathBuf::from(non_empty[0]);
                if single.exists() && single.is_dir() {
                    let root = validate_target_directory(non_empty[0])?;
                    scan_directory_candidates(
                        &root,
                        custom_dest_root,
                        req.mode,
                        req.include_subfolders,
                        &mut seen,
                        &mut candidates,
                        &mut skipped_protected_count,
                    )?;
                    return Ok(CollectedCandidates {
                        single_source_folder: Some(root.clone()),
                        source_display_root: root,
                        is_folder_source: true,
                        has_directory_inputs: true,
                        candidates,
                        skipped_protected_count,
                    });
                }
            }

            let mut primary_root: Option<PathBuf> = None;
            let mut multiple_roots = false;
            let mut has_directory_inputs = false;

            for trimmed in non_empty {
                let p = PathBuf::from(trimmed);
                if !p.exists() {
                    if primary_root.is_none() {
                        if let Some(parent) = p.parent() {
                            if let Ok(valid_parent) =
                                validate_target_directory(&parent.to_string_lossy())
                            {
                                primary_root = Some(valid_parent);
                            }
                        }
                    }
                    continue;
                }

                let sym_meta = fs::symlink_metadata(&p)
                    .map_err(|e| format!("Cannot inspect '{}': {}", p.display(), e))?;
                if sym_meta.file_type().is_symlink() {
                    skipped_protected_count += 1;
                    continue;
                }

                let canonical = fs::canonicalize(&p)
                    .map_err(|e| format!("Cannot access '{}': {}", p.display(), e))?;

                if canonical.is_dir() {
                    has_directory_inputs = true;
                    if should_exclude_dir(&canonical) {
                        skipped_protected_count += 1;
                        continue;
                    }
                    let dir_root = validate_target_directory(&canonical.to_string_lossy())?;
                    if let Some(dest) = custom_dest_root {
                        if dir_root != dest && dir_root.starts_with(dest) {
                            continue;
                        }
                    }
                    if let Some(ref first) = primary_root {
                        if first != &dir_root {
                            multiple_roots = true;
                        }
                    } else {
                        primary_root = Some(dir_root.clone());
                    }
                    scan_directory_candidates(
                        &dir_root,
                        custom_dest_root,
                        req.mode,
                        req.include_subfolders,
                        &mut seen,
                        &mut candidates,
                        &mut skipped_protected_count,
                    )?;
                } else {
                    if is_inside_vault(&canonical) {
                        return Err(
                            "Protected FileNest Vault files cannot be organized directly."
                                .to_string(),
                        );
                    }
                    let parent = canonical
                        .parent()
                        .ok_or_else(|| "Selected file has no valid parent folder.".to_string())?;
                    let valid_parent = validate_target_directory(&parent.to_string_lossy())?;

                    if let Some(dest) = custom_dest_root {
                        if canonical.starts_with(dest) && valid_parent != dest {
                            continue;
                        }
                    }

                    if let Some(ref first) = primary_root {
                        if first != &valid_parent {
                            multiple_roots = true;
                        }
                    } else {
                        primary_root = Some(valid_parent.clone());
                    }

                    if should_exclude_file(&canonical) {
                        skipped_protected_count += 1;
                        continue;
                    }

                    if seen.insert(canonical.clone()) {
                        candidates.push((canonical, valid_parent));
                    }
                }
            }

            let display_root = match primary_root {
                Some(r) if !multiple_roots => r,
                Some(r) => r,
                None => PathBuf::from("."),
            };

            Ok(CollectedCandidates {
                source_display_root: display_root,
                single_source_folder: None,
                is_folder_source: false,
                has_directory_inputs,
                candidates,
                skipped_protected_count,
            })
        }
    }
}

fn build_selected_filter(selected_paths: &Option<Vec<String>>) -> Option<HashSet<String>> {
    selected_paths.as_ref().map(|paths| {
        let mut set = HashSet::with_capacity(paths.len() * 2);
        for raw in paths {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let p = Path::new(trimmed);
            set.insert(normalize_collision_key(p));
            if let Ok(canon) = fs::canonicalize(p) {
                set.insert(normalize_collision_key(&canon));
            }
        }
        set
    })
}

pub fn preview_organize(req: &OrganizeRequest) -> Result<OrganizePreview, String> {
    let custom_dest_root: Option<PathBuf> = match &req.destination_folder {
        Some(raw) if !raw.trim().is_empty() => Some(validate_target_directory(raw)?),
        _ => None,
    };

    let collected = collect_organize_candidates(req, custom_dest_root.as_deref())?;
    let scanned_file_count = collected.candidates.len();
    let mut candidate_files = collected.candidates;

    if let Some(selected_set) = build_selected_filter(&req.selected_paths) {
        candidate_files.retain(|(file_path, _)| {
            selected_set.contains(&normalize_collision_key(file_path))
        });
    }

    candidate_files.sort_by(|(a, _), (b, _)| {
        a.to_string_lossy()
            .to_ascii_lowercase()
            .cmp(&b.to_string_lossy().to_ascii_lowercase())
    });

    let distinct_roots: HashSet<&Path> = candidate_files
        .iter()
        .map(|(_, root)| root.as_path())
        .collect();
    let single_common_root = distinct_roots.len() <= 1;

    let mut reserved_targets: HashSet<String> = HashSet::new();
    let mut items: Vec<OrganizePreviewItem> = Vec::new();
    let mut planned_move_count = 0usize;
    let mut conflict_count = 0usize;

    for (file_path, file_root) in candidate_files {
        let file_name = match file_path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };

        let category = match req.mode {
            OrganizeMode::ByType | OrganizeMode::Direct => {
                classify_file_type(&file_path).to_string()
            }
            OrganizeMode::ByDate => classify_file_date(&file_path),
        };

        let target_base = custom_dest_root.as_ref().unwrap_or(&file_root);
        let in_place_for_file = target_base == &file_root;

        let dest_dir = match req.mode {
            OrganizeMode::ByType | OrganizeMode::ByDate => target_base.join(&category),
            OrganizeMode::Direct => target_base.to_path_buf(),
        };

        // Skip files already sitting directly at their target directory
        if file_path.parent() == Some(dest_dir.as_path()) {
            continue;
        }

        // Anti-double-nesting guard ONLY when organizing specific files in-place (`destination == source`)
        if in_place_for_file
            && !collected.has_directory_inputs
            && req.mode != OrganizeMode::Direct
            && file_root
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.eq_ignore_ascii_case(&category))
                .unwrap_or(false)
        {
            continue;
        }

        let format_rel_before = |p: &Path| -> String {
            if single_common_root {
                p.strip_prefix(&file_root)
                    .unwrap_or(p)
                    .to_string_lossy()
                    .to_string()
            } else if let Some(root_name) = file_root.file_name().and_then(|n| n.to_str()) {
                let inner = p.strip_prefix(&file_root).unwrap_or(p).to_string_lossy();
                format!("{}/{}", root_name, inner)
            } else {
                p.to_string_lossy().to_string()
            }
        };

        let format_rel_after = |p: &Path| -> String {
            if custom_dest_root.is_some() || single_common_root {
                p.strip_prefix(target_base)
                    .unwrap_or(p)
                    .to_string_lossy()
                    .to_string()
            } else if let Some(root_name) = target_base.file_name().and_then(|n| n.to_str()) {
                let inner = p.strip_prefix(target_base).unwrap_or(p).to_string_lossy();
                format!("{}/{}", root_name, inner)
            } else {
                p.to_string_lossy().to_string()
            }
        };

        let rel_before = format_rel_before(&file_path);

        let ideal_dest = dest_dir.join(&file_name);
        let ideal_key = normalize_collision_key(&ideal_dest);

        if ideal_dest.exists() || reserved_targets.contains(&ideal_key) {
            conflict_count += 1;
            match req.conflict_strategy {
                ConflictStrategy::Skip => {
                    let rel_after = format_rel_after(&ideal_dest);
                    items.push(OrganizePreviewItem {
                        source_path: file_path.to_string_lossy().to_string(),
                        relative_before: rel_before,
                        destination_path: None,
                        relative_after: rel_after,
                        category,
                        conflict: true,
                        status: OrganizeItemStatus::SkippedConflict,
                    });
                }
                ConflictStrategy::Rename => {
                    let resolved =
                        next_available_destination(&dest_dir, &file_name, &reserved_targets);
                    reserved_targets.insert(normalize_collision_key(&resolved));
                    let rel_after = format_rel_after(&resolved);
                    planned_move_count += 1;
                    items.push(OrganizePreviewItem {
                        source_path: file_path.to_string_lossy().to_string(),
                        relative_before: rel_before,
                        destination_path: Some(resolved.to_string_lossy().to_string()),
                        relative_after: rel_after,
                        category,
                        conflict: true,
                        status: OrganizeItemStatus::AutoRenamed,
                    });
                }
            }
        } else {
            reserved_targets.insert(ideal_key);
            let rel_after = format_rel_after(&ideal_dest);
            planned_move_count += 1;
            items.push(OrganizePreviewItem {
                source_path: file_path.to_string_lossy().to_string(),
                relative_before: rel_before,
                destination_path: Some(ideal_dest.to_string_lossy().to_string()),
                relative_after: rel_after,
                category,
                conflict: false,
                status: OrganizeItemStatus::Ready,
            });
        }
    }

    let effective_target_folder = custom_dest_root.unwrap_or(collected.source_display_root);

    Ok(OrganizePreview {
        target_folder: effective_target_folder.to_string_lossy().to_string(),
        source_folder: collected
            .single_source_folder
            .map(|p| p.to_string_lossy().to_string()),
        is_folder_source: collected.is_folder_source,
        has_directory_inputs: collected.has_directory_inputs,
        scanned_file_count,
        items,
        planned_move_count,
        conflict_count,
        skipped_protected_count: collected.skipped_protected_count,
    })
}

pub fn apply_organize(
    req: &OrganizeRequest,
    history: &HistoryStore,
) -> Result<OrganizeApplyResult, String> {
    if let Some(ref sel) = req.selected_paths {
        if sel.is_empty() {
            return Err("Please select at least one file to organize.".to_string());
        }
    }

    let preview = preview_organize(req)?;
    let root = PathBuf::from(&preview.target_folder);

    if preview.planned_move_count == 0 {
        return Err("No files need to be moved.".to_string());
    }

    let mut created_dirs: Vec<PathBuf> = Vec::new();
    let mut created_set: HashSet<PathBuf> = HashSet::new();
    let mut completed_moves: Vec<RecordedMove> = Vec::with_capacity(preview.planned_move_count);

    for item in &preview.items {
        let dest_str = match &item.destination_path {
            Some(d) => d,
            None => continue, // Skipped conflict
        };

        let src = PathBuf::from(&item.source_path);
        let dst = PathBuf::from(dest_str);

        if !src.exists() {
            continue;
        }

        if let Some(parent) = dst.parent() {
            if !parent.exists() {
                fs::create_dir_all(parent).map_err(|e| {
                    format!(
                        "Failed to create destination folder '{}': {}",
                        parent.display(),
                        e
                    )
                })?;
                if created_set.insert(parent.to_path_buf()) {
                    created_dirs.push(parent.to_path_buf());
                }
            }
        }

        if dst.exists() {
            return Err(format!(
                "Aborted before overwriting unexpected existing file '{}'. Please refresh preview.",
                dst.display()
            ));
        }

        move_file_safe(&src, &dst)?;

        completed_moves.push(RecordedMove {
            from: src.to_string_lossy().to_string(),
            to: dst.to_string_lossy().to_string(),
        });
    }

    let created_folder_count = created_dirs.len();
    let moved_count = completed_moves.len();

    let batch = history.record_batch(BatchKind::Organize, &root, completed_moves, created_dirs)?;

    Ok(OrganizeApplyResult {
        batch_id: batch.id,
        moved_count,
        created_folder_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::safety::VAULT_MARKER_FILE;
    use tempfile::tempdir;

    #[test]
    fn organizes_by_type_handles_conflicts_skips_vaults_and_undoes_cleanly() {
        let app_dir = tempdir().unwrap();
        let history = HistoryStore::load_or_init(app_dir.path()).unwrap();

        let target = tempdir().unwrap();
        let root_buf = target.path().join("Downloads");
        fs::create_dir_all(&root_buf).unwrap();
        let root = root_buf.as_path();

        // Regular files
        fs::write(root.join("vacation.jpg"), b"img1").unwrap();
        fs::write(root.join("invoice.pdf"), b"doc1").unwrap();
        fs::write(root.join("installer.msi"), b"msi1").unwrap();

        // Pre-existing Images/vacation.jpg to trigger conflict handling
        fs::create_dir_all(root.join("Images")).unwrap();
        fs::write(root.join("Images").join("vacation.jpg"), b"existing").unwrap();

        // Protected FileNest vault subfolder + .git + dotfile
        let vault_sub = root.join("MySecretVault");
        fs::create_dir_all(&vault_sub).unwrap();
        fs::write(vault_sub.join(VAULT_MARKER_FILE), b"{}").unwrap();
        fs::write(vault_sub.join("secret_blob.pdf"), b"inside_vault").unwrap();

        let git_sub = root.join(".git");
        fs::create_dir_all(&git_sub).unwrap();
        fs::write(git_sub.join("config"), b"gitcfg").unwrap();

        fs::write(root.join(".hidden_note.txt"), b"dotfile").unwrap();

        let req = OrganizeRequest {
            source: None,
            folder_path: root.to_string_lossy().to_string(),
            destination_folder: None,
            mode: OrganizeMode::ByType,
            include_subfolders: true,
            conflict_strategy: ConflictStrategy::Rename,
            selected_paths: None,
        };

        let preview = preview_organize(&req).expect("preview");
        assert!(preview.is_folder_source);
        assert_eq!(preview.planned_move_count, 3);
        assert_eq!(preview.conflict_count, 1);
        assert!(preview.skipped_protected_count >= 3);

        let applied = apply_organize(&req, &history).expect("apply");
        assert_eq!(applied.moved_count, 3);

        // Verify files moved and existing file preserved with "(1)" rename
        assert_eq!(
            fs::read(root.join("Images").join("vacation.jpg")).unwrap(),
            b"existing"
        );
        assert_eq!(
            fs::read(root.join("Images").join("vacation (1).jpg")).unwrap(),
            b"img1"
        );
        assert!(root.join("Documents").join("invoice.pdf").exists());
        assert!(root.join("Installers").join("installer.msi").exists());

        // Verify vault and .git and dotfile were completely untouched
        assert!(vault_sub.join("secret_blob.pdf").exists());
        assert!(git_sub.join("config").exists());
        assert!(root.join(".hidden_note.txt").exists());

        // Undo batch and verify restoration + newly created empty folders removed
        let undone = history.undo_latest(BatchKind::Organize).expect("undo");
        assert_eq!(undone.restored_files, 3);
        assert!(root.join("vacation.jpg").exists());
        assert!(root.join("invoice.pdf").exists());
        assert!(root.join("installer.msi").exists());
        assert!(!root.join("Documents").exists());
        assert!(!root.join("Installers").exists());
        // Pre-existing Images folder with existing vacation.jpg remains intact!
        assert!(root.join("Images").join("vacation.jpg").exists());
    }

    #[test]
    fn organizes_by_date_yyyy_mm_and_restores_on_undo() {
        let app_dir = tempdir().unwrap();
        let history = HistoryStore::load_or_init(app_dir.path()).unwrap();

        let target = tempdir().unwrap();
        let root = target.path().join("CameraRoll");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("clip.mp4"), b"video_bytes").unwrap();

        let req = OrganizeRequest {
            source: Some(OrganizeSource::Folder {
                folder_path: root.to_string_lossy().to_string(),
            }),
            folder_path: String::new(),
            destination_folder: None,
            mode: OrganizeMode::ByDate,
            include_subfolders: false,
            conflict_strategy: ConflictStrategy::Skip,
            selected_paths: None,
        };

        let preview = preview_organize(&req).expect("date preview");
        assert_eq!(preview.planned_move_count, 1);
        assert_eq!(preview.items[0].category.len(), 7); // YYYY-MM

        apply_organize(&req, &history).expect("date apply");
        assert!(!root.join("clip.mp4").exists());

        history.undo_latest(BatchKind::Organize).expect("date undo");
        assert!(root.join("clip.mp4").exists());
    }

    #[test]
    fn organizes_specific_picked_files_and_respects_checked_selection() {
        let app_dir = tempdir().unwrap();
        let history = HistoryStore::load_or_init(app_dir.path()).unwrap();

        let target = tempdir().unwrap();
        let root = target.path().join("Desktop");
        fs::create_dir_all(&root).unwrap();

        let f_doc = root.join("contract.pdf");
        let f_img = root.join("photo.png");
        let f_zip = root.join("backup.zip");
        let f_unpicked = root.join("keep_here.txt");
        fs::write(&f_doc, b"pdf").unwrap();
        fs::write(&f_img, b"png").unwrap();
        fs::write(&f_zip, b"zip").unwrap();
        fs::write(&f_unpicked, b"txt").unwrap();

        let preview_req = OrganizeRequest {
            source: Some(OrganizeSource::Files {
                file_paths: vec![
                    f_doc.to_string_lossy().to_string(),
                    f_img.to_string_lossy().to_string(),
                    f_zip.to_string_lossy().to_string(),
                ],
            }),
            folder_path: String::new(),
            destination_folder: None,
            mode: OrganizeMode::ByType,
            include_subfolders: false,
            conflict_strategy: ConflictStrategy::Rename,
            selected_paths: None,
        };

        let preview = preview_organize(&preview_req).expect("files preview");
        assert!(!preview.is_folder_source);
        assert_eq!(preview.planned_move_count, 3);

        // User unchecks `backup.zip` in Live Preview, keeping only `contract.pdf` and `photo.png`
        let apply_req = OrganizeRequest {
            selected_paths: Some(vec![
                f_doc.to_string_lossy().to_string(),
                f_img.to_string_lossy().to_string(),
            ]),
            ..preview_req
        };

        let applied = apply_organize(&apply_req, &history).expect("selective apply");
        assert_eq!(applied.moved_count, 2);
        assert!(root.join("Documents").join("contract.pdf").exists());
        assert!(root.join("Images").join("photo.png").exists());
        // Unchecked `backup.zip` and unpicked `keep_here.txt` stayed right in root!
        assert!(f_zip.exists());
        assert!(f_unpicked.exists());
        assert!(!root.join("Archives").exists());

        // Undo restores the 2 moved files and removes created folders
        let undone = history.undo_latest(BatchKind::Organize).expect("undo");
        assert_eq!(undone.restored_files, 2);
        assert!(f_doc.exists());
        assert!(f_img.exists());
    }

    #[test]
    fn organizes_into_custom_destination_rejects_vault_target_and_undoes_to_original_source() {
        let app_dir = tempdir().unwrap();
        let history = HistoryStore::load_or_init(app_dir.path()).unwrap();

        let src_tmp = tempdir().unwrap();
        let dst_tmp = tempdir().unwrap();
        let src_dir = src_tmp.path().join("MessyDownloads");
        let dst_dir = dst_tmp.path().join("SortedArchive");
        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(&dst_dir).unwrap();

        let src_pdf = src_dir.join("tax_2026.pdf");
        let src_jpg = src_dir.join("family.jpg");
        fs::write(&src_pdf, b"pdf-content").unwrap();
        fs::write(&src_jpg, b"jpg-content").unwrap();

        // Targeting a vault directory as destination must be rejected by safety validation
        let vault_dest = dst_tmp.path().join("LockedVault");
        fs::create_dir_all(&vault_dest).unwrap();
        fs::write(vault_dest.join(VAULT_MARKER_FILE), b"{}").unwrap();
        let unsafe_req = OrganizeRequest {
            source: Some(OrganizeSource::Folder {
                folder_path: src_dir.to_string_lossy().to_string(),
            }),
            folder_path: String::new(),
            destination_folder: Some(vault_dest.to_string_lossy().to_string()),
            mode: OrganizeMode::ByType,
            include_subfolders: false,
            conflict_strategy: ConflictStrategy::Rename,
            selected_paths: None,
        };
        assert!(preview_organize(&unsafe_req).is_err());

        // Valid custom destination organizes into SortedArchive/{Documents,Images}
        let valid_req = OrganizeRequest {
            destination_folder: Some(dst_dir.to_string_lossy().to_string()),
            ..unsafe_req
        };
        let preview = preview_organize(&valid_req).expect("custom dest preview");
        assert_eq!(preview.planned_move_count, 2);

        let applied = apply_organize(&valid_req, &history).expect("custom dest apply");
        assert_eq!(applied.moved_count, 2);
        assert!(!src_pdf.exists());
        assert!(!src_jpg.exists());
        assert_eq!(
            fs::read(dst_dir.join("Documents").join("tax_2026.pdf")).unwrap(),
            b"pdf-content"
        );
        assert_eq!(
            fs::read(dst_dir.join("Images").join("family.jpg")).unwrap(),
            b"jpg-content"
        );

        // Undo restores files back across folders to their original `MessyDownloads` source paths
        // and cleans up newly created empty category directories in `SortedArchive`!
        let undone = history.undo_latest(BatchKind::Organize).expect("custom dest undo");
        assert_eq!(undone.restored_files, 2);
        assert_eq!(fs::read(&src_pdf).unwrap(), b"pdf-content");
        assert_eq!(fs::read(&src_jpg).unwrap(), b"jpg-content");
        assert!(!dst_dir.join("Documents").exists());
        assert!(!dst_dir.join("Images").exists());
    }

    #[test]
    fn direct_mode_moves_without_category_subfolders_and_undoes_to_exact_subfolders() {
        let app_dir = tempdir().unwrap();
        let history = HistoryStore::load_or_init(app_dir.path()).unwrap();

        let tmp = tempdir().unwrap();
        let src_dir = tmp.path().join("Source");
        let nested_sub = src_dir.join("SubA").join("DeepB");
        let dst_dir = tmp.path().join("FlatDest");
        fs::create_dir_all(&nested_sub).unwrap();
        fs::create_dir_all(&dst_dir).unwrap();

        let f_root = src_dir.join("photo.jpg");
        let f_nested = nested_sub.join("notes.pdf");
        fs::write(&f_root, b"jpg-bytes").unwrap();
        fs::write(&f_nested, b"pdf-bytes").unwrap();
        // Pre-existing conflict in FlatDest
        fs::write(dst_dir.join("photo.jpg"), b"existing-dest").unwrap();

        let req = OrganizeRequest {
            source: Some(OrganizeSource::Folder {
                folder_path: src_dir.to_string_lossy().to_string(),
            }),
            folder_path: String::new(),
            destination_folder: Some(dst_dir.to_string_lossy().to_string()),
            mode: OrganizeMode::Direct,
            include_subfolders: true,
            conflict_strategy: ConflictStrategy::Rename,
            selected_paths: None,
        };

        let preview = preview_organize(&req).expect("direct preview");
        assert_eq!(preview.planned_move_count, 2);
        assert_eq!(preview.conflict_count, 1);

        let applied = apply_organize(&req, &history).expect("direct apply");
        assert_eq!(applied.moved_count, 2);
        assert_eq!(applied.created_folder_count, 0);

        // Zero Documents/ or Images/ folders created inside FlatDest
        assert!(!dst_dir.join("Documents").exists());
        assert!(!dst_dir.join("Images").exists());
        assert_eq!(
            fs::read(dst_dir.join("photo (1).jpg")).unwrap(),
            b"jpg-bytes"
        );
        assert_eq!(fs::read(dst_dir.join("notes.pdf")).unwrap(), b"pdf-bytes");

        // Undo restores `notes.pdf` back to its EXACT nested `Source/SubA/DeepB/notes.pdf` path
        let undone = history.undo_latest(BatchKind::Organize).expect("direct undo");
        assert_eq!(undone.restored_files, 2);
        assert_eq!(fs::read(&f_root).unwrap(), b"jpg-bytes");
        assert_eq!(fs::read(&f_nested).unwrap(), b"pdf-bytes");
        assert_eq!(
            fs::read(dst_dir.join("photo.jpg")).unwrap(),
            b"existing-dest"
        );
    }

    #[test]
    fn scans_category_subfolders_only_when_destination_differs_and_guards_nested_dest_loop() {
        let app_dir = tempdir().unwrap();
        let history = HistoryStore::load_or_init(app_dir.path()).unwrap();

        let tmp = tempdir().unwrap();
        let akun_dir = tmp.path().join("akun");
        let akun_docs_sub = akun_dir.join("Documents").join("2025");
        let external_dest = tmp.path().join("Downloads");
        fs::create_dir_all(&akun_docs_sub).unwrap();
        fs::create_dir_all(&external_dest).unwrap();

        let nested_doc = akun_docs_sub.join("statement.pdf");
        fs::write(&nested_doc, b"bank-pdf").unwrap();

        // 1. In-place (`destination == source`): `akun/Documents/...` is skipped to avoid re-sorting organized folders
        let in_place_req = OrganizeRequest {
            source: Some(OrganizeSource::Folder {
                folder_path: akun_dir.to_string_lossy().to_string(),
            }),
            folder_path: String::new(),
            destination_folder: None,
            mode: OrganizeMode::ByType,
            include_subfolders: true,
            conflict_strategy: ConflictStrategy::Rename,
            selected_paths: None,
        };
        let in_place_preview = preview_organize(&in_place_req).unwrap();
        assert_eq!(in_place_preview.planned_move_count, 0);

        // 2. External destination (`destination != source`): `akun/Documents/2025/statement.pdf` IS scanned & moved!
        let cross_dest_req = OrganizeRequest {
            destination_folder: Some(external_dest.to_string_lossy().to_string()),
            ..in_place_req.clone()
        };
        let cross_preview = preview_organize(&cross_dest_req).unwrap();
        assert_eq!(cross_preview.planned_move_count, 1);

        apply_organize(&cross_dest_req, &history).unwrap();
        assert!(external_dest
            .join("Documents")
            .join("statement.pdf")
            .exists());
        assert!(!nested_doc.exists());

        // Undo restores back to `akun/Documents/2025/statement.pdf`
        history.undo_latest(BatchKind::Organize).unwrap();
        assert_eq!(fs::read(&nested_doc).unwrap(), b"bank-pdf");

        // 3. Nested destination inside source (`akun/SortedOut`) is skipped to prevent infinite loops
        let nested_dest = akun_dir.join("SortedOut");
        fs::create_dir_all(&nested_dest).unwrap();
        fs::write(nested_dest.join("already_in_dest.pdf"), b"skip-me").unwrap();

        let nested_dest_req = OrganizeRequest {
            destination_folder: Some(nested_dest.to_string_lossy().to_string()),
            ..in_place_req
        };
        let nested_dest_preview = preview_organize(&nested_dest_req).unwrap();
        // Only `akun/Documents/2025/statement.pdf` is planned; `already_in_dest.pdf` inside `SortedOut` is skipped!
        assert_eq!(nested_dest_preview.planned_move_count, 1);
        assert_eq!(
            PathBuf::from(&nested_dest_preview.items[0].source_path),
            fs::canonicalize(&nested_doc).unwrap()
        );
    }

    #[test]
    fn expands_single_and_mixed_folder_drops_cleanly() {
        let tmp = tempdir().unwrap();
        let workspace = tmp.path().join("DropWorkspace");
        let folder_a = workspace.join("DroppedFolderA");
        let folder_b = workspace.join("DroppedFolderB");
        fs::create_dir_all(&folder_a).unwrap();
        fs::create_dir_all(&folder_b).unwrap();
        let loose_file = workspace.join("loose.png");

        fs::write(folder_a.join("a1.pdf"), b"a1").unwrap();
        fs::write(folder_a.join("a2.jpg"), b"a2").unwrap();
        fs::write(folder_b.join("b1.zip"), b"b1").unwrap();
        fs::write(&loose_file, b"loose").unwrap();

        // Single dropped folder via `OrganizeSource::Files` behaves identically to `Select Folder`
        let single_drop_req = OrganizeRequest {
            source: Some(OrganizeSource::Files {
                file_paths: vec![folder_a.to_string_lossy().to_string()],
            }),
            folder_path: String::new(),
            destination_folder: Some(folder_b.to_string_lossy().to_string()),
            mode: OrganizeMode::ByType,
            include_subfolders: false,
            conflict_strategy: ConflictStrategy::Rename,
            selected_paths: None,
        };
        let single_preview = preview_organize(&single_drop_req).unwrap();
        assert!(single_preview.is_folder_source);
        assert_eq!(
            PathBuf::from(single_preview.source_folder.unwrap()),
            fs::canonicalize(&folder_a).unwrap()
        );
        assert_eq!(single_preview.scanned_file_count, 2);
        assert_eq!(single_preview.planned_move_count, 2);

        // Mixed multi-drop (2 folders + 1 loose file) expands directories into 4 total candidate files
        let mixed_drop_req = OrganizeRequest {
            source: Some(OrganizeSource::Files {
                file_paths: vec![
                    folder_a.to_string_lossy().to_string(),
                    folder_b.to_string_lossy().to_string(),
                    loose_file.to_string_lossy().to_string(),
                ],
            }),
            folder_path: String::new(),
            destination_folder: None,
            mode: OrganizeMode::ByType,
            include_subfolders: false,
            conflict_strategy: ConflictStrategy::Rename,
            selected_paths: None,
        };
        let mixed_preview = preview_organize(&mixed_drop_req).unwrap();
        assert!(mixed_preview.has_directory_inputs);
        assert_eq!(mixed_preview.scanned_file_count, 4);
        assert_eq!(mixed_preview.planned_move_count, 4);
    }
}
