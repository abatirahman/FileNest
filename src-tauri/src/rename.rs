use crate::history::{BatchKind, HistoryStore, RecordedMove};
use crate::safety::{
    is_inside_vault, should_exclude_dir, should_exclude_file, validate_safe_filename,
    validate_target_directory,
};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;
use walkdir::WalkDir;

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
    #[serde(default)]
    pub include_subfolders: bool,
    pub rules: RenameRules,
    #[serde(default)]
    pub selected_paths: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RenameItemStatus {
    Unchanged,
    Ready,
    Skipped,
    Conflict,
    Invalid,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamePreviewItem {
    pub source_path: String,
    pub relative_path: String,
    pub original_name: String,
    pub new_name: String,
    pub status: RenameItemStatus,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamePreview {
    pub is_folder_source: bool,
    pub has_directory_inputs: bool,
    pub source_folder: Option<String>,
    pub items: Vec<RenamePreviewItem>,
    pub changed_count: usize,
    pub skipped_count: usize,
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

struct CollectedRenameSources {
    base_dir: PathBuf,
    is_folder_source: bool,
    has_directory_inputs: bool,
    source_folder: Option<String>,
    files: Vec<PathBuf>,
}

fn scan_rename_directory(
    dir: &Path,
    include_subfolders: bool,
    seen: &mut HashSet<PathBuf>,
    files: &mut Vec<PathBuf>,
) -> Result<(), String> {
    if include_subfolders {
        let mut iter = WalkDir::new(dir).follow_links(false).into_iter();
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
                }
                continue;
            }
            if should_exclude_file(p) {
                continue;
            }
            let canon = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
            if seen.insert(canon.clone()) {
                files.push(canon);
            }
        }
    } else {
        let entries = fs::read_dir(dir)
            .map_err(|e| format!("Failed to read folder '{}': {}", dir.display(), e))?;
        for entry in entries.flatten() {
            let p = entry.path();
            if !should_exclude_file(&p) {
                let canon = fs::canonicalize(&p).unwrap_or(p);
                if seen.insert(canon.clone()) {
                    files.push(canon);
                }
            }
        }
    }
    Ok(())
}

fn sort_rename_files(files: &mut [PathBuf]) {
    files.sort_by(|a, b| {
        let parent_a = a
            .parent()
            .map(|p| p.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let parent_b = b
            .parent()
            .map(|p| p.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        parent_a.cmp(&parent_b).then_with(|| {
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
        })
    });
}

fn collect_source_files(
    source: &RenameSource,
    include_subfolders: bool,
) -> Result<CollectedRenameSources, String> {
    match source {
        RenameSource::Folder { folder_path } => {
            let dir = validate_target_directory(folder_path)?;
            let mut files: Vec<PathBuf> = Vec::new();
            let mut seen: HashSet<PathBuf> = HashSet::new();
            scan_rename_directory(&dir, include_subfolders, &mut seen, &mut files)?;
            sort_rename_files(&mut files);
            let folder_str = dir.to_string_lossy().to_string();
            Ok(CollectedRenameSources {
                base_dir: dir,
                is_folder_source: true,
                has_directory_inputs: true,
                source_folder: Some(folder_str),
                files,
            })
        }
        RenameSource::Files { file_paths } => {
            let non_empty: Vec<&str> = file_paths
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();

            if non_empty.len() == 1 {
                let single = PathBuf::from(non_empty[0]);
                if single.exists() && single.is_dir() {
                    return collect_source_files(
                        &RenameSource::Folder {
                            folder_path: non_empty[0].to_string(),
                        },
                        include_subfolders,
                    );
                }
            }

            let mut files: Vec<PathBuf> = Vec::new();
            let mut seen: HashSet<PathBuf> = HashSet::new();
            let mut common_dir: Option<PathBuf> = None;
            let mut multiple_dirs = false;
            let mut has_directory_inputs = false;

            for trimmed in non_empty {
                let p = PathBuf::from(trimmed);
                if !p.exists() {
                    continue;
                }
                let sym = fs::symlink_metadata(&p)
                    .map_err(|e| format!("Cannot inspect '{}': {}", p.display(), e))?;
                if sym.file_type().is_symlink() {
                    continue;
                }

                let canonical = fs::canonicalize(&p)
                    .map_err(|e| format!("Cannot access '{}': {}", p.display(), e))?;

                if canonical.is_dir() {
                    has_directory_inputs = true;
                    if should_exclude_dir(&canonical) {
                        continue;
                    }
                    let dir = validate_target_directory(&canonical.to_string_lossy())?;
                    if let Some(ref first) = common_dir {
                        if first != &dir {
                            multiple_dirs = true;
                        }
                    } else {
                        common_dir = Some(dir.clone());
                    }
                    let mut dir_files: Vec<PathBuf> = Vec::new();
                    scan_rename_directory(&dir, include_subfolders, &mut seen, &mut dir_files)?;
                    sort_rename_files(&mut dir_files);
                    files.extend(dir_files);
                } else {
                    if is_inside_vault(&canonical) {
                        return Err(
                            "Protected FileNest Vault files cannot be renamed directly."
                                .to_string(),
                        );
                    }
                    if let Some(parent) = canonical.parent() {
                        let valid_parent = validate_target_directory(&parent.to_string_lossy())?;
                        if let Some(ref first) = common_dir {
                            if first != &valid_parent {
                                multiple_dirs = true;
                            }
                        } else {
                            common_dir = Some(valid_parent);
                        }
                    }
                    if !should_exclude_file(&canonical) && seen.insert(canonical.clone()) {
                        files.push(canonical);
                    }
                }
            }

            let base_dir = match common_dir {
                Some(d) if !multiple_dirs => d,
                Some(d) => d.parent().map(Path::to_path_buf).unwrap_or(d),
                None => PathBuf::from("."),
            };

            Ok(CollectedRenameSources {
                base_dir,
                is_folder_source: false,
                has_directory_inputs,
                source_folder: None,
                files,
            })
        }
    }
}

fn replace_literal(
    haystack: &str,
    needle: &str,
    replacement: &str,
    case_sensitive: bool,
) -> String {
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
            let sep = if mode == SpaceMode::Underscore {
                '_'
            } else {
                '-'
            };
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

/// Splits `file_name` into `(stem, Some(extension_without_leading_dot))` when `preserve_extension` is enabled.
/// Preserves standard extensions (`.jpg`), handles extensionless files (`Makefile`),
/// preserves compound archive extensions (`.tar.gz`, `.tar.xz`, `.tar.bz2`, `.tar.zst`),
/// and preserves repeated identical trailing extensions (e.g., `slides.pptx.pptx` -> `("slides", Some("pptx.pptx"))`)
/// so transformations never corrupt or split multi-part extensions down the middle.
pub fn split_name_and_extension(
    file_name: &str,
    preserve_extension: bool,
) -> (String, Option<String>) {
    if !preserve_extension {
        return (file_name.to_string(), None);
    }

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
            if split_idx > 0 && !file_name[..split_idx].ends_with('.') {
                return (
                    file_name[..split_idx].to_string(),
                    Some(file_name[split_idx + 1..].to_string()),
                );
            }
        }
    }

    let last_dot = match file_name.rfind('.') {
        Some(idx) if idx > 0 && idx < file_name.len() - 1 => idx,
        _ => return (file_name.to_string(), None),
    };

    let unit_ext = &file_name[last_dot + 1..];
    let mut split_dot = last_dot;

    // Detect repeated identical trailing extensions (e.g. `deck.pptx.pptx`)
    if !unit_ext.is_empty()
        && unit_ext.len() <= 12
        && unit_ext.chars().all(|c| c.is_ascii_alphanumeric())
    {
        let dot_unit = format!(".{}", unit_ext);
        while split_dot > dot_unit.len() {
            let candidate_slice = &file_name[split_dot - dot_unit.len()..split_dot];
            if candidate_slice.eq_ignore_ascii_case(&dot_unit)
                && !file_name[..split_dot - dot_unit.len()].ends_with('.')
            {
                split_dot -= dot_unit.len();
            } else {
                break;
            }
        }
    }

    (
        file_name[..split_dot].to_string(),
        Some(file_name[split_dot + 1..].to_string()),
    )
}

fn strip_redundant_typed_extension(stem: &mut String, ext_opt: &Option<String>) {
    if let Some(ref ext) = ext_opt {
        let dot_ext = format!(".{}", ext);
        if stem.len() > dot_ext.len()
            && stem[stem.len() - dot_ext.len()..].eq_ignore_ascii_case(&dot_ext)
        {
            stem.truncate(stem.len() - dot_ext.len());
        }
    }
}

enum TransformOutcome {
    Candidate(String),
    SkippedEmptyStem,
}

fn compute_stackable_transformed_name(
    file_path: &Path,
    original_name: &str,
    active_index: usize,
    rules: &RenameRules,
) -> TransformOutcome {
    let (orig_stem, ext_opt) = split_name_and_extension(original_name, rules.preserve_extension);
    let mut working = orig_stem.clone();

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

    // Prevent accidental `.ext.ext` if user typed `.ext` in Replace or Suffix while Protect Extensions is on
    if working != orig_stem {
        strip_redundant_typed_extension(&mut working, &ext_opt);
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

    // Empty-stem guard: never produce `.ext` or whitespace-only stem when deleting matched text
    if working.trim().is_empty() {
        return TransformOutcome::SkippedEmptyStem;
    }

    let final_name = match ext_opt {
        Some(ext) => format!("{}.{}", working, ext),
        None => working,
    };
    TransformOutcome::Candidate(final_name)
}

fn compute_new_base_name_collision_safe(
    file_path: &Path,
    original_name: &str,
    active_total: usize,
    rules: &RenameRules,
    active_sources_keys: &HashSet<String>,
    next_seq_by_dir: &mut HashMap<PathBuf, u32>,
    assigned_keys: &mut HashSet<String>,
) -> TransformOutcome {
    let trimmed = rules.new_base_name.trim();
    if trimmed.is_empty() {
        return TransformOutcome::Candidate(original_name.to_string());
    }

    let (_orig_stem, ext_opt) = split_name_and_extension(original_name, rules.preserve_extension);
    let date_str = file_date_token(file_path);
    let mut base = trimmed.replace("{date}", &date_str);
    strip_redundant_typed_extension(&mut base, &ext_opt);

    if base.trim().is_empty() {
        return TransformOutcome::SkippedEmptyStem;
    }

    let parent = file_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let src_key = normalize_fs_key(file_path);
    let pad = rules.number_padding.clamp(1, 6);

    let build_with_ext = |stem_part: String| -> String {
        match &ext_opt {
            Some(ext) => format!("{}.{}", stem_part, ext),
            None => stem_part,
        }
    };

    // Single checked file: use clean `Base.ext` unless an unselected file with that exact name already exists
    if active_total == 1 && !rules.numbering_enabled {
        let single_candidate = build_with_ext(base.clone());
        let cand_path = parent.join(&single_candidate);
        let cand_key = normalize_fs_key(&cand_path);
        let collides_unselected = cand_path.exists()
            && cand_key != src_key
            && !active_sources_keys.contains(&cand_key);

        if !collides_unselected && !assigned_keys.contains(&cand_key) {
            assigned_keys.insert(cand_key);
            return TransformOutcome::Candidate(single_candidate);
        }
    }

    // Multi-file (or single-file fallback when `Base.ext` is occupied by an unselected file):
    // sequentially number per directory, automatically stepping over any existing unselected files!
    let seq_cursor = next_seq_by_dir
        .entry(parent.clone())
        .or_insert(rules.number_start);

    loop {
        let seq = *seq_cursor;
        *seq_cursor = seq_cursor.saturating_add(1);

        let formatted_num = format!("{:0width$}", seq, width = pad);
        let numbered_stem = match rules.number_placement {
            NumberPlacement::Prefix => {
                format!("{}{}{}", formatted_num, rules.number_separator, base)
            }
            NumberPlacement::Suffix => {
                format!("{}{}{}", base, rules.number_separator, formatted_num)
            }
        };
        let candidate_name = build_with_ext(numbered_stem);
        let cand_path = parent.join(&candidate_name);
        let cand_key = normalize_fs_key(&cand_path);

        let collides_unselected = cand_path.exists()
            && cand_key != src_key
            && !active_sources_keys.contains(&cand_key);

        if !collides_unselected && !assigned_keys.contains(&cand_key) {
            assigned_keys.insert(cand_key);
            return TransformOutcome::Candidate(candidate_name);
        }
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

enum ProposalState {
    Inactive,
    SkippedEmpty,
    Active(String),
}

pub fn preview_rename(req: &RenameRequest) -> Result<RenamePreview, String> {
    let collected = collect_source_files(&req.source, req.include_subfolders)?;
    let base_dir = collected.base_dir;
    let files = collected.files;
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

    let mut raw_proposals: Vec<(PathBuf, String, ProposalState)> = Vec::with_capacity(files.len());
    let mut active_idx = 0usize;
    let mut next_seq_by_dir: HashMap<PathBuf, u32> = HashMap::new();
    let mut assigned_new_name_keys: HashSet<String> = HashSet::with_capacity(active_total);

    for (file_path, is_active) in files.into_iter().zip(active_flags.into_iter()) {
        let orig_name = match file_path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };

        let state = if !is_active {
            ProposalState::Inactive
        } else {
            let outcome = if req.rules.replace_entire_name {
                compute_new_base_name_collision_safe(
                    &file_path,
                    &orig_name,
                    active_total,
                    &req.rules,
                    &active_sources_keys,
                    &mut next_seq_by_dir,
                    &mut assigned_new_name_keys,
                )
            } else {
                compute_stackable_transformed_name(
                    &file_path,
                    &orig_name,
                    active_idx,
                    &req.rules,
                )
            };
            active_idx += 1;
            match outcome {
                TransformOutcome::Candidate(name) => ProposalState::Active(name),
                TransformOutcome::SkippedEmptyStem => ProposalState::SkippedEmpty,
            }
        };

        raw_proposals.push((file_path, orig_name, state));
    }

    // Optional conflict auto-numbering pass (only for active non-skipped items)
    if req.rules.auto_resolve_conflicts {
        let mut used_keys: HashSet<String> = HashSet::with_capacity(active_total);
        for (src_path, _orig_name, state) in raw_proposals.iter_mut() {
            let proposed = match state {
                ProposalState::Active(ref mut p) => p,
                _ => continue,
            };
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
    for (src_path, _orig, state) in &raw_proposals {
        if let ProposalState::Active(ref proposed) = state {
            if let Some(parent) = src_path.parent() {
                let key = normalize_fs_key(&parent.join(proposed));
                *target_counts.entry(key).or_insert(0) += 1;
            }
        }
    }

    let mut items: Vec<RenamePreviewItem> = Vec::with_capacity(raw_proposals.len());
    let mut changed_count = 0usize;
    let mut skipped_count = 0usize;
    let mut conflict_count = 0usize;
    let mut invalid_count = 0usize;

    for (src_path, orig_name, state) in raw_proposals {
        let relative_path = src_path
            .strip_prefix(&base_dir)
            .unwrap_or(&src_path)
            .to_string_lossy()
            .to_string();

        let new_name = match state {
            ProposalState::Inactive => {
                items.push(RenamePreviewItem {
                    source_path: src_path.to_string_lossy().to_string(),
                    relative_path,
                    original_name: orig_name.clone(),
                    new_name: orig_name,
                    status: RenameItemStatus::Unchanged,
                    error: None,
                });
                continue;
            }
            ProposalState::SkippedEmpty => {
                skipped_count += 1;
                items.push(RenamePreviewItem {
                    source_path: src_path.to_string_lossy().to_string(),
                    relative_path,
                    original_name: orig_name.clone(),
                    new_name: orig_name,
                    status: RenameItemStatus::Skipped,
                    error: Some("Resulting file name would be empty — skipped.".to_string()),
                });
                continue;
            }
            ProposalState::Active(name) => name,
        };

        if new_name.starts_with('.') && !orig_name.starts_with('.') {
            skipped_count += 1;
            items.push(RenamePreviewItem {
                source_path: src_path.to_string_lossy().to_string(),
                relative_path,
                original_name: orig_name.clone(),
                new_name: orig_name,
                status: RenameItemStatus::Skipped,
                error: Some("Resulting file name stem cannot start with a dot — skipped.".to_string()),
            });
            continue;
        }

        if let Err(err_msg) = validate_safe_filename(&new_name) {
            invalid_count += 1;
            items.push(RenamePreviewItem {
                source_path: src_path.to_string_lossy().to_string(),
                relative_path,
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
                relative_path,
                original_name: orig_name,
                new_name,
                status: RenameItemStatus::Conflict,
                error: Some("Duplicate destination file name.".to_string()),
            });
        } else if orig_name == new_name {
            items.push(RenamePreviewItem {
                source_path: src_path.to_string_lossy().to_string(),
                relative_path,
                original_name: orig_name,
                new_name,
                status: RenameItemStatus::Unchanged,
                error: None,
            });
        } else {
            changed_count += 1;
            items.push(RenamePreviewItem {
                source_path: src_path.to_string_lossy().to_string(),
                relative_path,
                original_name: orig_name,
                new_name,
                status: RenameItemStatus::Ready,
                error: None,
            });
        }
    }

    let can_apply = changed_count > 0 && conflict_count == 0 && invalid_count == 0;

    Ok(RenamePreview {
        is_folder_source: collected.is_folder_source,
        has_directory_inputs: collected.has_directory_inputs,
        source_folder: collected.source_folder,
        items,
        changed_count,
        skipped_count,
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
    let collected = collect_source_files(&req.source, req.include_subfolders)?;
    let base_dir = collected.base_dir;
    let preview = preview_rename(req)?;

    if preview.invalid_count > 0 || preview.conflict_count > 0 {
        return Err("Please resolve duplicate or invalid file names before applying.".to_string());
    }
    if preview.changed_count == 0 {
        return Err("No file names changed.".to_string());
    }

    // Collect planned changes (strictly `Ready` files; `Skipped` / `Unchanged` files stay untouched)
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
    use crate::safety::VAULT_MARKER_FILE;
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
            include_subfolders: false,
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
            include_subfolders: false,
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
            include_subfolders: false,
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
    fn new_base_name_mode_handles_single_vs_multiple_files_and_unselected_collisions() {
        let app_dir = tempdir().unwrap();
        let history = HistoryStore::load_or_init(app_dir.path()).unwrap();

        let tmp = tempdir().unwrap();
        let work_dir = tmp.path().join("VacationPics");
        fs::create_dir_all(&work_dir).unwrap();
        let f1 = work_dir.join("DSC_1001.jpg");
        let f2 = work_dir.join("DSC_1002.jpg");
        let f_existing_001 = work_dir.join("Vacation_001.jpg");
        fs::write(&f1, b"p1").unwrap();
        fs::write(&f2, b"p2").unwrap();
        fs::write(&f_existing_001, b"existing001").unwrap();

        // Only `DSC_1001.jpg` and `DSC_1002.jpg` are checked; `Vacation_001.jpg` is unselected on disk!
        // Sequential numbering must step cleanly past `Vacation_001.jpg` -> `Vacation_002.jpg`, `Vacation_003.jpg`!
        let checked_subset_req = RenameRequest {
            source: RenameSource::Folder {
                folder_path: work_dir.to_string_lossy().to_string(),
            },
            include_subfolders: false,
            rules: RenameRules {
                replace_entire_name: true,
                new_base_name: "Vacation".to_string(),
                ..RenameRules::default()
            },
            selected_paths: Some(vec![
                f1.to_string_lossy().to_string(),
                f2.to_string_lossy().to_string(),
            ]),
        };

        let subset_preview = preview_rename(&checked_subset_req).unwrap();
        assert!(subset_preview.can_apply);
        assert_eq!(subset_preview.conflict_count, 0);
        assert_eq!(subset_preview.changed_count, 2);
        assert_eq!(subset_preview.items[0].new_name, "Vacation_002.jpg");
        assert_eq!(subset_preview.items[1].new_name, "Vacation_003.jpg");
        assert_eq!(subset_preview.items[2].new_name, "Vacation_001.jpg");

        let applied = apply_rename(&checked_subset_req, &history).unwrap();
        assert_eq!(applied.renamed_count, 2);
        assert_eq!(fs::read(&f_existing_001).unwrap(), b"existing001");
        assert_eq!(fs::read(work_dir.join("Vacation_002.jpg")).unwrap(), b"p1");
        assert_eq!(fs::read(work_dir.join("Vacation_003.jpg")).unwrap(), b"p2");

        history.undo_latest(BatchKind::Rename).unwrap();
        assert!(f1.exists());
        assert!(f2.exists());

        // Single checked file -> Sanim.jpg (no _001 suffix!)
        let single_checked_req = RenameRequest {
            source: RenameSource::Folder {
                folder_path: work_dir.to_string_lossy().to_string(),
            },
            include_subfolders: false,
            rules: RenameRules {
                replace_entire_name: true,
                new_base_name: "Sanim.jpg".to_string(),
                ..RenameRules::default()
            },
            selected_paths: Some(vec![f2.to_string_lossy().to_string()]),
        };
        let single_preview = preview_rename(&single_checked_req).unwrap();
        assert!(single_preview.can_apply);
        assert_eq!(single_preview.changed_count, 1);
        assert_eq!(single_preview.items[1].new_name, "Sanim.jpg");
    }

    #[test]
    fn recursive_subfolders_folder_drop_empty_stem_guard_and_compound_repeated_extensions() {
        let app_dir = tempdir().unwrap();
        let history = HistoryStore::load_or_init(app_dir.path()).unwrap();

        let tmp = tempdir().unwrap();
        let root = tmp.path().join("ProjectRoot");
        let sub = root.join("NestedDocs");
        let hidden_sub = root.join(".hidden_dir");
        let vault_sub = root.join("InnerVault");
        fs::create_dir_all(&sub).unwrap();
        fs::create_dir_all(&hidden_sub).unwrap();
        fs::create_dir_all(&vault_sub).unwrap();
        fs::write(vault_sub.join(VAULT_MARKER_FILE), b"{}").unwrap();

        fs::write(hidden_sub.join("secret.txt"), b"h").unwrap();
        fs::write(vault_sub.join("locked.txt"), b"v").unwrap();

        // Files testing empty-stem deletion, extensionless, `.tar.gz`, and `.pptx.pptx`
        let f_exact_match = root.join("DRAFT.pdf");
        let f_partial_match = sub.join("DRAFT_report.pdf");
        let f_tar_gz = sub.join("DRAFT_backup.tar.gz");
        let f_repeated_pptx = sub.join("DRAFT_slides.pptx.pptx");
        let f_extensionless = sub.join("DRAFT_README");

        fs::write(&f_exact_match, b"1").unwrap();
        fs::write(&f_partial_match, b"2").unwrap();
        fs::write(&f_tar_gz, b"3").unwrap();
        fs::write(&f_repeated_pptx, b"4").unwrap();
        fs::write(&f_extensionless, b"5").unwrap();

        // 1. Without `include_subfolders`, dropping `root` via `RenameSource::Files` scans only root (1 file)
        // and deleting `"DRAFT"` on `DRAFT.pdf` flags it `Skipped` instead of renaming to `.pdf`!
        let flat_req = RenameRequest {
            source: RenameSource::Files {
                file_paths: vec![root.to_string_lossy().to_string()],
            },
            include_subfolders: false,
            rules: RenameRules {
                find_text: "DRAFT".to_string(),
                replace_text: "".to_string(),
                case_sensitive: false,
                ..RenameRules::default()
            },
            selected_paths: None,
        };
        let flat_preview = preview_rename(&flat_req).unwrap();
        assert!(flat_preview.is_folder_source);
        assert_eq!(flat_preview.items.len(), 1);
        assert_eq!(flat_preview.items[0].status, RenameItemStatus::Skipped);
        assert_eq!(flat_preview.skipped_count, 1);
        assert!(!flat_preview.can_apply);

        // 2. With `include_subfolders = true`, scans `NestedDocs` (skipping `.hidden_dir` & `InnerVault`),
        // skips `DRAFT.pdf` (empty stem), and cleanly renames `.pdf`, `.tar.gz`, `.pptx.pptx`, and extensionless!
        let rec_req = RenameRequest {
            include_subfolders: true,
            rules: RenameRules {
                find_text: "DRAFT_".to_string(),
                replace_text: "".to_string(),
                suffix: "_v2".to_string(),
                ..RenameRules::default()
            },
            ..flat_req
        };
        let rec_preview = preview_rename(&rec_req).unwrap();
        assert!(rec_preview.can_apply);
        assert_eq!(rec_preview.items.len(), 5);

        let applied = apply_rename(&rec_req, &history).unwrap();
        assert_eq!(applied.renamed_count, 5); // DRAFT.pdf got `_v2` -> `DRAFT_v2.pdf`, 4 nested stripped `DRAFT_` + `_v2`
        assert!(root.join("DRAFT_v2.pdf").exists());
        assert!(sub.join("report_v2.pdf").exists());
        assert!(sub.join("backup_v2.tar.gz").exists());
        assert!(sub.join("slides_v2.pptx.pptx").exists());
        assert!(sub.join("README_v2").exists());

        // Undo restores all 5 files across root and NestedDocs!
        let undone = history.undo_latest(BatchKind::Rename).unwrap();
        assert_eq!(undone.restored_files, 5);
        assert!(f_exact_match.exists());
        assert!(f_tar_gz.exists());
        assert!(f_repeated_pptx.exists());
        assert!(f_extensionless.exists());

        // 3. Also verify Find `"DRAFT"` -> Replace `""` (no suffix) skips `DRAFT.pdf` WITHOUT failing the batch!
        let skip_one_req = RenameRequest {
            source: RenameSource::Folder {
                folder_path: root.to_string_lossy().to_string(),
            },
            include_subfolders: true,
            rules: RenameRules {
                find_text: "DRAFT".to_string(),
                replace_text: "".to_string(),
                ..RenameRules::default()
            },
            selected_paths: None,
        };
        let skip_preview = preview_rename(&skip_one_req).unwrap();
        assert!(skip_preview.can_apply);
        assert_eq!(skip_preview.skipped_count, 1);
        assert_eq!(skip_preview.changed_count, 4);

        let skip_applied = apply_rename(&skip_one_req, &history).unwrap();
        assert_eq!(skip_applied.renamed_count, 4);
        // `DRAFT.pdf` was safely skipped (never turned into `.pdf`!)
        assert!(f_exact_match.exists());
        assert!(!root.join(".pdf").exists());
    }
}
