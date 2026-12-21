use crate::history::{BatchKind, HistoryStore, RecordedMove};
use crate::safety::{
    is_inside_vault, should_exclude_file, validate_safe_filename, validate_target_directory,
};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RenameSource {
    Folder {
        #[serde(rename = "folderPath")]
        folder_path: String,
    },
    Files {
        #[serde(rename = "filePaths")]
        file_paths: Vec<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaseMode {
    Keep,
    Lower,
    Upper,
    Title,
}

impl Default for CaseMode {
    fn default() -> Self {
        Self::Keep
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpaceMode {
    Keep,
    Underscore,
    Hyphen,
}

impl Default for SpaceMode {
    fn default() -> Self {
        Self::Keep
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NumberPlacement {
    Prefix,
    Suffix,
}

impl Default for NumberPlacement {
    fn default() -> Self {
        Self::Suffix
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameRules {
    #[serde(default)]
    pub replace_entire_name: bool,
    #[serde(default)]
    pub new_base_name: String,

    #[serde(default)]
    pub find_text: String,
    #[serde(default)]
    pub replace_text: String,
    #[serde(default)]
    pub case_sensitive: bool,

    #[serde(default)]
    pub prefix: String,
    #[serde(default)]
    pub suffix: String,

    #[serde(default)]
    pub numbering_enabled: bool,
    #[serde(default = "default_number_start")]
    pub number_start: u32,
    #[serde(default = "default_number_padding")]
    pub number_padding: usize,
    #[serde(default)]
    pub number_placement: NumberPlacement,
    #[serde(default = "default_number_separator")]
    pub number_separator: String,

    #[serde(default)]
    pub case_mode: CaseMode,
    #[serde(default)]
    pub space_mode: SpaceMode,

    #[serde(default = "default_true")]
    pub preserve_extension: bool,
    #[serde(default)]
    pub auto_resolve_conflicts: bool,
}

fn default_number_start() -> u32 {
    1
}
fn default_number_padding() -> usize {
    3
}
fn default_number_separator() -> String {
    "_".to_string()
}
fn default_true() -> bool {
    true
}

impl Default for RenameRules {
    fn default() -> Self {
        Self {
            replace_entire_name: false,
            new_base_name: String::new(),
            find_text: String::new(),
            replace_text: String::new(),
            case_sensitive: false,
            prefix: String::new(),
            suffix: String::new(),
            numbering_enabled: false,
            number_start: 1,
            number_padding: 3,
            number_placement: NumberPlacement::Suffix,
            number_separator: "_".to_string(),
            case_mode: CaseMode::Keep,
            space_mode: SpaceMode::Keep,
            preserve_extension: true,
            auto_resolve_conflicts: false,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameRequest {
    pub source: RenameSource,
    pub rules: RenameRules,
    #[serde(default)]
    pub selected_paths: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RenameItemStatus {
    Unchanged,
    Ready,
    Conflict,
    Invalid,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamePreviewItem {
    pub source_path: String,
    pub original_name: String,
    pub new_name: String,
    pub status: RenameItemStatus,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamePreview {
    pub items: Vec<RenamePreviewItem>,
    pub changed_count: usize,
    pub conflict_count: usize,
    pub invalid_count: usize,
    pub can_apply: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameApplyResult {
    pub batch_id: String,
    pub renamed_count: usize,
}

fn collect_source_files(source: &RenameSource) -> Result<(PathBuf, Vec<PathBuf>), String> {
    match source {
        RenameSource::Folder { folder_path } => {
            let dir = validate_target_directory(folder_path)?;
            let mut files: Vec<PathBuf> = Vec::new();
            let entries = fs::read_dir(&dir)
                .map_err(|e| format!("Failed to read folder '{}': {}", dir.display(), e))?;
            for entry in entries.flatten() {
                let p = entry.path();
                if !should_exclude_file(&p) {
                    files.push(p);
                }
            }
            files.sort_by(|a, b| {
                a.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .cmp(
                        &b.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_ascii_lowercase(),
                    )
            });
            Ok((dir, files))
        }
        RenameSource::Files { file_paths } => {
            if file_paths.len() == 1 {
                let single = PathBuf::from(file_paths[0].trim());
                if single.is_dir() {
                    return collect_source_files(&RenameSource::Folder {
                        folder_path: file_paths[0].clone(),
                    });
                }
            }
            let mut files: Vec<PathBuf> = Vec::new();
            let mut seen: HashSet<PathBuf> = HashSet::new();
            let mut common_dir: Option<PathBuf> = None;

            for raw in file_paths {
                let p = PathBuf::from(raw.trim());
                if !p.exists() {
                    continue;
                }
                let canonical = fs::canonicalize(&p)
                    .map_err(|e| format!("Cannot access '{}': {}", p.display(), e))?;
                if is_inside_vault(&canonical) {
                    return Err(
                        "Protected FileNest Vault files cannot be renamed directly.".to_string()
                    );
                }
                if let Some(parent) = canonical.parent() {
                    let _ = validate_target_directory(&parent.to_string_lossy())?;
                    if common_dir.is_none() {
                        common_dir = Some(parent.to_path_buf());
                    }
                }
                if !should_exclude_file(&canonical) && seen.insert(canonical.clone()) {
                    files.push(canonical);
                }
            }

            let base_dir = common_dir.unwrap_or_else(|| PathBuf::from("."));
            Ok((base_dir, files))
        }
    }
}

fn replace_literal(haystack: &str, needle: &str, replacement: &str, case_sensitive: bool) -> String {
    if needle.is_empty() {
        return haystack.to_string();
    }
    if case_sensitive {
        return haystack.replace(needle, replacement);
    }

    // Safe UTF-8 case-insensitive substring replacement without regex escaping pitfalls
    let lower_hay = haystack.to_lowercase();
    let lower_needle = needle.to_lowercase();
    if lower_needle.is_empty() || lower_hay.len() != haystack.len() {
        // Fallback character-by-character folded scan when Unicode lowercasing alters byte length
        let hay_chars: Vec<char> = haystack.chars().collect();
        let needle_chars: Vec<char> = needle.chars().collect();
        let mut out = String::with_capacity(haystack.len());
        let mut i = 0;
        while i < hay_chars.len() {
            if i + needle_chars.len() <= hay_chars.len()
                && hay_chars[i..i + needle_chars.len()]
                    .iter()
                    .zip(needle_chars.iter())
                    .all(|(a, b)| a.to_lowercase().eq(b.to_lowercase()))
            {
                out.push_str(replacement);
                i += needle_chars.len();
            } else {
                out.push(hay_chars[i]);
                i += 1;
            }
        }
        return out;
    }

    let mut result = String::with_capacity(haystack.len());
    let mut cursor = 0usize;
    while let Some(rel_idx) = lower_hay[cursor..].find(&lower_needle) {
        let match_start = cursor + rel_idx;
        let match_end = match_start + lower_needle.len();
        result.push_str(&haystack[cursor..match_start]);
        result.push_str(replacement);
        cursor = match_end;
    }
    result.push_str(&haystack[cursor..]);
    result
}

fn to_title_case(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut capitalize_next = true;

    for ch in input.chars() {
        if ch.is_whitespace() || ch == '_' || ch == '-' || ch == '.' {
            out.push(ch);
            capitalize_next = true;
        } else if capitalize_next {
            for up in ch.to_uppercase() {
                out.push(up);
            }
            capitalize_next = false;
        } else {
            for lo in ch.to_lowercase() {
                out.push(lo);
            }
        }
    }

    out
}

fn apply_spaces_cleanup(input: &str, mode: SpaceMode) -> String {
    match mode {
        SpaceMode::Keep => input.to_string(),
        SpaceMode::Underscore | SpaceMode::Hyphen => {
            let sep = if mode == SpaceMode::Underscore { '_' } else { '-' };
            let mut out = String::with_capacity(input.len());
            let mut prev_was_space = false;
            for ch in input.trim().chars() {
                if ch == ' ' || ch == '\t' {
                    if !prev_was_space {
                        out.push(sep);
                        prev_was_space = true;
                    }
                } else {
                    out.push(ch);
                    prev_was_space = false;
                }
            }
            out
        }
    }
}

fn file_date_token(path: &Path) -> String {
    if let Ok(meta) = fs::metadata(path) {
        if let Ok(modified) = meta.modified() {
            let dt: DateTime<Local> = DateTime::from(modified);
            return dt.format("%Y-%m-%d").to_string();
        }
    }
    Local::now().format("%Y-%m-%d").to_string()
}

fn split_name_and_extension(file_name: &str, preserve_extension: bool) -> (String, Option<String>) {
    if !preserve_extension {
        return (file_name.to_string(), None);
    }
    match file_name.rfind('.') {
        Some(idx) if idx > 0 && idx < file_name.len() - 1 => (
            file_name[..idx].to_string(),
            Some(file_name[idx + 1..].to_string()),
        ),
        _ => (file_name.to_string(), None),
    }
}

fn compute_transformed_name(
    file_path: &Path,
    original_name: &str,
    active_index: usize,
    active_total: usize,
    rules: &RenameRules,
) -> String {
    let (mut working, ext_opt) = split_name_and_extension(original_name, rules.preserve_extension);

    // Mode 1: Brand-new Base Name (auto-numbered when >1 active file is selected)
    if rules.replace_entire_name {
        let trimmed = rules.new_base_name.trim();
        if trimmed.is_empty() {
            return original_name.to_string();
        }

        let date_str = file_date_token(file_path);
        let mut base = trimmed.replace("{date}", &date_str);

        // Guard against duplicate `.ext.ext` if user typed matching extension while preserve_extension is on
        if let Some(ref ext) = ext_opt {
            let dot_ext = format!(".{}", ext);
            if base.len() > dot_ext.len()
                && base[base.len() - dot_ext.len()..].eq_ignore_ascii_case(&dot_ext)
            {
                base.truncate(base.len() - dot_ext.len());
            }
        }

        if active_total > 1 || rules.numbering_enabled {
            let pad = rules.number_padding.clamp(1, 6);
            let seq = rules.number_start.saturating_add(active_index as u32);
            let formatted_num = format!("{:0width$}", seq, width = pad);
            base = match rules.number_placement {
                NumberPlacement::Prefix => {
                    format!("{}{}{}", formatted_num, rules.number_separator, base)
                }
                NumberPlacement::Suffix => {
                    format!("{}{}{}", base, rules.number_separator, formatted_num)
                }
            };
        }

        return match ext_opt {
            Some(ext) => format!("{}.{}", base, ext),
            None => base,
        };
    }

    // 1. Find & Replace
    if !rules.find_text.is_empty() {
        working = replace_literal(
            &working,
            &rules.find_text,
            &rules.replace_text,
            rules.case_sensitive,
        );
    }

    // 2. Letter Case & Space Cleanup
    working = match rules.case_mode {
        CaseMode::Keep => working,
        CaseMode::Lower => working.to_lowercase(),
        CaseMode::Upper => working.to_uppercase(),
        CaseMode::Title => to_title_case(&working),
    };
    working = apply_spaces_cleanup(&working, rules.space_mode);

    // 3. Prefix / Suffix with {date} token support
    if !rules.prefix.is_empty() || !rules.suffix.is_empty() {
        let date_str = file_date_token(file_path);
        let expanded_prefix = rules.prefix.replace("{date}", &date_str);
        let expanded_suffix = rules.suffix.replace("{date}", &date_str);
        working = format!("{}{}{}", expanded_prefix, working, expanded_suffix);
    }

    // 4. Auto Numbering
    if rules.numbering_enabled {
        let pad = rules.number_padding.clamp(1, 6);
        let seq = rules.number_start.saturating_add(active_index as u32);
        let formatted_num = format!("{:0width$}", seq, width = pad);
        working = match rules.number_placement {
            NumberPlacement::Prefix => {
                if working.is_empty() {
                    formatted_num
                } else {
                    format!("{}{}{}", formatted_num, rules.number_separator, working)
                }
            }
            NumberPlacement::Suffix => {
                if working.is_empty() {
                    formatted_num
                } else {
                    format!("{}{}{}", working, rules.number_separator, formatted_num)
                }
            }
        };
    }

    match ext_opt {
        Some(ext) => format!("{}.{}", working, ext),
        None => working,
    }
}

fn normalize_fs_key(path: &Path) -> String {
    // Always check case-insensitive target uniqueness so cross-platform & Windows rules match safely
    path.to_string_lossy().replace('\\', "/").to_ascii_lowercase()
}

fn build_selected_set(selected_paths: &Option<Vec<String>>) -> Option<HashSet<String>> {
    selected_paths.as_ref().map(|paths| {
        let mut set = HashSet::with_capacity(paths.len() * 2);
        for raw in paths {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let p = Path::new(trimmed);
            set.insert(normalize_fs_key(p));
            if let Ok(canon) = fs::canonicalize(p) {
                set.insert(normalize_fs_key(&canon));
            }
        }
        set
    })
}

pub fn preview_rename(req: &RenameRequest) -> Result<RenamePreview, String> {
    let (_base_dir, files) = collect_source_files(&req.source)?;
    let selected_filter = build_selected_set(&req.selected_paths);

    let active_flags: Vec<bool> = files
        .iter()
        .map(|p| match &selected_filter {
            Some(set) => set.contains(&normalize_fs_key(p)),
            None => true,
        })
        .collect();

    let active_total = active_flags.iter().filter(|&&b| b).count();

    let active_sources_keys: HashSet<String> = files
        .iter()
        .zip(active_flags.iter())
        .filter(|(_, &is_active)| is_active)
        .map(|(p, _)| normalize_fs_key(p))
        .collect();

    let mut raw_proposals: Vec<(PathBuf, String, String, bool)> = Vec::with_capacity(files.len());
    let mut active_idx = 0usize;
    for (file_path, is_active) in files.into_iter().zip(active_flags.into_iter()) {
        let orig_name = match file_path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };
        let proposed = if is_active {
            let out = compute_transformed_name(
                &file_path,
                &orig_name,
                active_idx,
                active_total,
                &req.rules,
            );
            active_idx += 1;
            out
        } else {
            orig_name.clone()
        };
        raw_proposals.push((file_path, orig_name, proposed, is_active));
    }

    // Optional conflict auto-numbering pass (only for active selected items)
    if req.rules.auto_resolve_conflicts {
        let mut used_keys: HashSet<String> = HashSet::with_capacity(active_total);
        for (src_path, _orig_name, proposed, is_active) in raw_proposals.iter_mut() {
            if !*is_active {
                continue;
            }
            if validate_safe_filename(proposed).is_err() {
                continue;
            }
            let parent = match src_path.parent() {
                Some(p) => p,
                None => continue,
            };
            let src_key = normalize_fs_key(src_path);
            let candidate_path = parent.join(&*proposed);
            let candidate_key = normalize_fs_key(&candidate_path);

            let collides_with_disk = candidate_path.exists()
                && candidate_key != src_key
                && !active_sources_keys.contains(&candidate_key);
            let collides_in_batch = used_keys.contains(&candidate_key);

            if collides_with_disk || collides_in_batch {
                let (stem, ext) = split_name_and_extension(proposed, true);
                let mut n = 1u32;
                loop {
                    let next_name = match &ext {
                        Some(e) => format!("{} ({}).{}", stem, n, e),
                        None => format!("{} ({})", stem, n),
                    };
                    let next_path = parent.join(&next_name);
                    let next_key = normalize_fs_key(&next_path);
                    let disk_clash = next_path.exists()
                        && next_key != src_key
                        && !active_sources_keys.contains(&next_key);
                    if !disk_clash && !used_keys.contains(&next_key) {
                        *proposed = next_name;
                        used_keys.insert(next_key);
                        break;
                    }
                    n += 1;
                }
            } else {
                used_keys.insert(candidate_key);
            }
        }
    }

    // Count target occurrences across active items in the batch to highlight duplicates
    let mut target_counts: HashMap<String, usize> = HashMap::with_capacity(active_total);
    for (src_path, _orig, proposed, is_active) in &raw_proposals {
        if !*is_active {
            continue;
        }
        if let Some(parent) = src_path.parent() {
            let key = normalize_fs_key(&parent.join(proposed));
            *target_counts.entry(key).or_insert(0) += 1;
        }
    }

    let mut items: Vec<RenamePreviewItem> = Vec::with_capacity(raw_proposals.len());
    let mut changed_count = 0usize;
    let mut conflict_count = 0usize;
    let mut invalid_count = 0usize;

    for (src_path, orig_name, new_name, is_active) in raw_proposals {
        if !is_active {
            items.push(RenamePreviewItem {
                source_path: src_path.to_string_lossy().to_string(),
                original_name: orig_name.clone(),
                new_name: orig_name,
                status: RenameItemStatus::Unchanged,
                error: None,
            });
            continue;
        }

        if let Err(err_msg) = validate_safe_filename(&new_name) {
            invalid_count += 1;
            items.push(RenamePreviewItem {
                source_path: src_path.to_string_lossy().to_string(),
                original_name: orig_name,
                new_name,
                status: RenameItemStatus::Invalid,
                error: Some(err_msg),
            });
            continue;
        }

        let parent = src_path.parent().unwrap_or_else(|| Path::new("."));
        let target_path = parent.join(&new_name);
        let target_key = normalize_fs_key(&target_path);
        let src_key = normalize_fs_key(&src_path);

        let batch_dup = target_counts.get(&target_key).copied().unwrap_or(0) > 1;
        let disk_dup = target_path.exists()
            && target_key != src_key
            && !active_sources_keys.contains(&target_key);

        if batch_dup || disk_dup {
            conflict_count += 1;
            items.push(RenamePreviewItem {
                source_path: src_path.to_string_lossy().to_string(),
                original_name: orig_name,
                new_name,
                status: RenameItemStatus::Conflict,
                error: Some("Duplicate destination file name.".to_string()),
            });
        } else if orig_name == new_name {
            items.push(RenamePreviewItem {
                source_path: src_path.to_string_lossy().to_string(),
                original_name: orig_name,
                new_name,
                status: RenameItemStatus::Unchanged,
                error: None,
            });
        } else {
            changed_count += 1;
            items.push(RenamePreviewItem {
                source_path: src_path.to_string_lossy().to_string(),
                original_name: orig_name,
                new_name,
                status: RenameItemStatus::Ready,
                error: None,
            });
        }
    }

    let can_apply = changed_count > 0 && conflict_count == 0 && invalid_count == 0;

    Ok(RenamePreview {
        items,
        changed_count,
        conflict_count,
        invalid_count,
        can_apply,
    })
}

/// Executes batch renames using a crash-safe 2-phase UUID staging strategy:
/// Phase 1: `orig_path` -> `parent/.filenest_ren_<uuid>.tmp`
/// Phase 2: `parent/.filenest_ren_<uuid>.tmp` -> `final_path`
/// Safely handles Windows case-only renames (`photo.jpg` -> `PHOTO.jpg`) and cycle swaps (`a` <-> `b`).
pub fn apply_rename(
    req: &RenameRequest,
    history: &HistoryStore,
) -> Result<RenameApplyResult, String> {
    let (base_dir, _) = collect_source_files(&req.source)?;
    let preview = preview_rename(req)?;

    if preview.invalid_count > 0 || preview.conflict_count > 0 {
        return Err("Please resolve duplicate or invalid file names before applying.".to_string());
    }
    if preview.changed_count == 0 {
        return Err("No file names changed.".to_string());
    }

    // Collect planned changes
    let mut plan: Vec<(PathBuf, PathBuf)> = Vec::with_capacity(preview.changed_count);
    for item in &preview.items {
        if item.status == RenameItemStatus::Ready {
            let src = PathBuf::from(&item.source_path);
            let parent = src
                .parent()
                .ok_or_else(|| "Invalid file parent folder.".to_string())?;
            let dst = parent.join(&item.new_name);
            plan.push((src, dst));
        }
    }

    // Phase 1: Stage all source files to unique temporary UUID filenames in the same directory
    let mut staged: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::with_capacity(plan.len());
    for (src, dst) in plan {
        let parent = src
            .parent()
            .ok_or_else(|| "Invalid file parent folder.".to_string())?;
        let tmp = parent.join(format!(".filenest_ren_{}.tmp", Uuid::new_v4().simple()));

        if let Err(e) = fs::rename(&src, &tmp) {
            for (done_src, done_tmp, _) in staged.into_iter().rev() {
                let _ = fs::rename(&done_tmp, &done_src);
            }
            return Err(format!(
                "Rename staging failed on '{}': {}",
                src.display(),
                e
            ));
        }
        staged.push((src, tmp, dst));
    }

    // Phase 2: Move all staged temporary files to their final target names
    let mut completed: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::with_capacity(staged.len());
    for (src, tmp, dst) in staged {
        if dst.exists() {
            // Rollback everything cleanly so no data is ever overwritten or stranded
            for (done_src, done_tmp, done_dst) in completed.into_iter().rev() {
                let _ = fs::rename(&done_dst, &done_tmp);
                let _ = fs::rename(&done_tmp, &done_src);
            }
            let _ = fs::rename(&tmp, &src);
            return Err(format!(
                "Aborted rename because '{}' already exists on disk.",
                dst.display()
            ));
        }

        if let Err(e) = fs::rename(&tmp, &dst) {
            for (done_src, done_tmp, done_dst) in completed.into_iter().rev() {
                let _ = fs::rename(&done_dst, &done_tmp);
                let _ = fs::rename(&done_tmp, &done_src);
            }
            let _ = fs::rename(&tmp, &src);
            return Err(format!(
                "Rename finalization failed on '{}': {}",
                dst.display(),
                e
            ));
        }

        completed.push((src, tmp, dst));
    }

    let recorded_moves: Vec<RecordedMove> = completed
        .into_iter()
        .map(|(src, _tmp, dst)| RecordedMove {
            from: src.to_string_lossy().to_string(),
            to: dst.to_string_lossy().to_string(),
        })
        .collect();

    let renamed_count = recorded_moves.len();
    let batch = history.record_batch(BatchKind::Rename, &base_dir, recorded_moves, Vec::new())?;

    Ok(RenameApplyResult {
        batch_id: batch.id,
        renamed_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn stackable_rules_preserve_extension_and_execute_two_phase_rename_and_undo() {
        let app_dir = tempdir().unwrap();
        let history = HistoryStore::load_or_init(app_dir.path()).unwrap();

        let tmp = tempdir().unwrap();
        let work_dir = tmp.path().join("Photos");
        fs::create_dir_all(&work_dir).unwrap();
        fs::write(work_dir.join("IMG Draft One.JPG"), b"photo1").unwrap();
        fs::write(work_dir.join("IMG Draft Two.JPG"), b"photo2").unwrap();

        let req = RenameRequest {
            source: RenameSource::Folder {
                folder_path: work_dir.to_string_lossy().to_string(),
            },
            rules: RenameRules {
                find_text: "img ".to_string(),
                replace_text: "".to_string(),
                case_sensitive: false,
                prefix: "trip_".to_string(),
                suffix: "".to_string(),
                numbering_enabled: true,
                number_start: 1,
                number_padding: 3,
                number_placement: NumberPlacement::Suffix,
                number_separator: "_".to_string(),
                case_mode: CaseMode::Lower,
                space_mode: SpaceMode::Hyphen,
                preserve_extension: true,
                auto_resolve_conflicts: false,
                ..RenameRules::default()
            },
            selected_paths: None,
        };

        let preview = preview_rename(&req).expect("preview");
        assert!(preview.can_apply);
        assert_eq!(preview.changed_count, 2);
        assert_eq!(preview.items[0].new_name, "trip_draft-one_001.JPG");
        assert_eq!(preview.items[1].new_name, "trip_draft-two_002.JPG");

        let res = apply_rename(&req, &history).expect("apply");
        assert_eq!(res.renamed_count, 2);
        assert!(work_dir.join("trip_draft-one_001.JPG").exists());
        assert!(work_dir.join("trip_draft-two_002.JPG").exists());

        // Undo restores exact original names
        let undone = history.undo_latest(BatchKind::Rename).expect("undo");
        assert_eq!(undone.restored_files, 2);
        assert_eq!(
            fs::read(work_dir.join("IMG Draft One.JPG")).unwrap(),
            b"photo1"
        );
        assert_eq!(
            fs::read(work_dir.join("IMG Draft Two.JPG")).unwrap(),
            b"photo2"
        );
    }

    #[test]
    fn handles_case_only_and_chain_collision_renames_safely() {
        let app_dir = tempdir().unwrap();
        let history = HistoryStore::load_or_init(app_dir.path()).unwrap();

        let tmp = tempdir().unwrap();
        let work_dir = tmp.path().join("Docs");
        fs::create_dir_all(&work_dir).unwrap();
        let f1 = work_dir.join("file_02.txt");
        let f2 = work_dir.join("file_03.txt");
        fs::write(&f1, b"first_payload").unwrap();
        fs::write(&f2, b"second_payload").unwrap();

        // Test case-only rename (`file_03.txt` -> `FILE_03.txt`) and transformation
        let req = RenameRequest {
            source: RenameSource::Folder {
                folder_path: work_dir.to_string_lossy().to_string(),
            },
            rules: RenameRules {
                find_text: "_02".to_string(),
                replace_text: "".to_string(),
                case_sensitive: false,
                prefix: "".to_string(),
                suffix: "".to_string(),
                numbering_enabled: false,
                case_mode: CaseMode::Upper,
                ..RenameRules::default()
            },
            selected_paths: None,
        };

        let preview = preview_rename(&req).expect("preview");
        assert!(preview.can_apply);

        apply_rename(&req, &history).expect("apply case-only & shift");
        assert_eq!(
            fs::read(work_dir.join("FILE.txt")).unwrap(),
            b"first_payload"
        );
        assert_eq!(
            fs::read(work_dir.join("FILE_03.txt")).unwrap(),
            b"second_payload"
        );

        history.undo_latest(BatchKind::Rename).expect("undo");
        assert_eq!(fs::read(&f1).unwrap(), b"first_payload");
        assert_eq!(fs::read(&f2).unwrap(), b"second_payload");
    }

    #[test]
    fn detects_duplicate_conflicts_and_blocks_until_resolved() {
        let tmp = tempdir().unwrap();
        let work_dir = tmp.path().join("Notes");
        fs::create_dir_all(&work_dir).unwrap();
        fs::write(work_dir.join("note_a.txt"), b"a").unwrap();
        fs::write(work_dir.join("note_b.txt"), b"b").unwrap();

        let mut req = RenameRequest {
            source: RenameSource::Folder {
                folder_path: work_dir.to_string_lossy().to_string(),
            },
            rules: RenameRules {
                find_text: "_a".to_string(),
                replace_text: "_b".to_string(),
                ..RenameRules::default()
            },
            selected_paths: None,
        };

        let conflict_preview = preview_rename(&req).unwrap();
        assert!(!conflict_preview.can_apply);
        assert_eq!(conflict_preview.conflict_count, 2);

        // Enabling auto_resolve_conflicts resolves duplicate safely
        req.rules.auto_resolve_conflicts = true;
        let resolved_preview = preview_rename(&req).unwrap();
        assert!(resolved_preview.can_apply);
        assert_eq!(resolved_preview.conflict_count, 0);
    }

    #[test]
    fn new_base_name_mode_handles_single_vs_multiple_files_and_checked_subset() {
        let app_dir = tempdir().unwrap();
        let history = HistoryStore::load_or_init(app_dir.path()).unwrap();

        let tmp = tempdir().unwrap();
        let work_dir = tmp.path().join("VacationPics");
        fs::create_dir_all(&work_dir).unwrap();
        let f1 = work_dir.join("DSC_1001.jpg");
        let f2 = work_dir.join("DSC_1002.jpg");
        let f3 = work_dir.join("DSC_1003.jpg");
        fs::write(&f1, b"p1").unwrap();
        fs::write(&f2, b"p2").unwrap();
        fs::write(&f3, b"p3").unwrap();

        // 1. All 3 selected -> Vacation_001.jpg, Vacation_002.jpg, Vacation_003.jpg
        let multi_req = RenameRequest {
            source: RenameSource::Folder {
                folder_path: work_dir.to_string_lossy().to_string(),
            },
            rules: RenameRules {
                replace_entire_name: true,
                new_base_name: "Vacation".to_string(),
                ..RenameRules::default()
            },
            selected_paths: None,
        };
        let multi_preview = preview_rename(&multi_req).unwrap();
        assert!(multi_preview.can_apply);
        assert_eq!(multi_preview.changed_count, 3);
        assert_eq!(multi_preview.items[0].new_name, "Vacation_001.jpg");
        assert_eq!(multi_preview.items[1].new_name, "Vacation_002.jpg");
        assert_eq!(multi_preview.items[2].new_name, "Vacation_003.jpg");

        // 2. Single file checked via `selected_paths` -> Sanim.jpg (no _001 suffix!), others unchanged
        let single_checked_req = RenameRequest {
            source: RenameSource::Folder {
                folder_path: work_dir.to_string_lossy().to_string(),
            },
            rules: RenameRules {
                replace_entire_name: true,
                new_base_name: "Sanim.jpg".to_string(), // Also verifies redundant `.jpg` guard
                ..RenameRules::default()
            },
            selected_paths: Some(vec![f2.to_string_lossy().to_string()]),
        };
        let single_preview = preview_rename(&single_checked_req).unwrap();
        assert!(single_preview.can_apply);
        assert_eq!(single_preview.changed_count, 1);
        assert_eq!(single_preview.items[0].new_name, "DSC_1001.jpg");
        assert_eq!(single_preview.items[1].new_name, "Sanim.jpg");
        assert_eq!(single_preview.items[2].new_name, "DSC_1003.jpg");

        let applied = apply_rename(&single_checked_req, &history).unwrap();
        assert_eq!(applied.renamed_count, 1);
        assert!(f1.exists());
        assert!(work_dir.join("Sanim.jpg").exists());
        assert!(f3.exists());

        history.undo_latest(BatchKind::Rename).unwrap();
        assert!(f2.exists());
    }
}
