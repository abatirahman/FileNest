pub mod atomic;
pub mod history;
pub mod organize;
pub mod rename;
pub mod safety;
pub mod state;
pub mod vault;

use history::{BatchKind, HistoryStore, UndoAvailability, UndoOutcome};
use organize::{
    apply_organize, preview_organize, OrganizeApplyResult, OrganizePreview, OrganizeRequest,
};
use rename::{apply_rename, preview_rename, RenameApplyResult, RenamePreview, RenameRequest};
use state::{AppStateConfig, PreferencesUpdate, StateStore};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};
use tauri_plugin_opener::OpenerExt;
use vault::{
    add_files_to_vault, change_vault_password, create_vault, delete_vault_entry,
    delete_vault_permanently_verified, export_vault_entries, get_unlocked_vault_detail,
    list_known_vaults, open_existing_vault, prepare_vault_entry_temp_open,
    preview_vault_entry_in_memory, recover_vault_with_key, remove_known_vault_verified,
    unlock_vault, verify_vault_password, VaultCreateResponse, VaultDetail, VaultEntry,
    VaultSessionManager, VaultSummary,
};
use zeroize::Zeroizing;

pub struct AppContext {
    pub app_data_dir: PathBuf,
    pub state_store: Arc<StateStore>,
    pub history_store: Arc<HistoryStore>,
    pub vault_sessions: Arc<VaultSessionManager>,
}

#[tauri::command]
fn get_app_state(ctx: State<'_, AppContext>) -> Result<AppStateConfig, String> {
    Ok(ctx.state_store.snapshot())
}

#[tauri::command]
fn update_preferences(
    ctx: State<'_, AppContext>,
    patch: PreferencesUpdate,
) -> Result<AppStateConfig, String> {
    ctx.state_store.update_preferences(patch)
}

#[tauri::command]
fn get_default_vaults_dir(ctx: State<'_, AppContext>) -> Result<String, String> {
    let dir = ctx.app_data_dir.join("vaults");
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to prepare default vaults directory: {}", e))?;
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
async fn organize_preview_cmd(req: OrganizeRequest) -> Result<OrganizePreview, String> {
    tokio::task::spawn_blocking(move || preview_organize(&req))
        .await
        .map_err(|e| format!("Organize preview worker failed: {}", e))?
}

#[tauri::command]
async fn organize_apply_cmd(
    ctx: State<'_, AppContext>,
    req: OrganizeRequest,
) -> Result<OrganizeApplyResult, String> {
    let history = Arc::clone(&ctx.history_store);
    tokio::task::spawn_blocking(move || apply_organize(&req, &history))
        .await
        .map_err(|e| format!("Organize worker failed: {}", e))?
}

#[tauri::command]
async fn rename_preview_cmd(req: RenameRequest) -> Result<RenamePreview, String> {
    tokio::task::spawn_blocking(move || preview_rename(&req))
        .await
        .map_err(|e| format!("Rename preview worker failed: {}", e))?
}

#[tauri::command]
async fn rename_apply_cmd(
    ctx: State<'_, AppContext>,
    req: RenameRequest,
) -> Result<RenameApplyResult, String> {
    let history = Arc::clone(&ctx.history_store);
    tokio::task::spawn_blocking(move || apply_rename(&req, &history))
        .await
        .map_err(|e| format!("Rename worker failed: {}", e))?
}

#[tauri::command]
fn get_undo_availability(ctx: State<'_, AppContext>) -> Result<UndoAvailability, String> {
    Ok(ctx.history_store.availability())
}

#[tauri::command]
async fn undo_latest_cmd(
    ctx: State<'_, AppContext>,
    kind: BatchKind,
) -> Result<UndoOutcome, String> {
    let history = Arc::clone(&ctx.history_store);
    tokio::task::spawn_blocking(move || history.undo_latest(kind))
        .await
        .map_err(|e| format!("Undo worker failed: {}", e))?
}

/* Milestone 3 — Portable Multi-Vault Commands */

#[tauri::command]
fn vault_list_cmd(ctx: State<'_, AppContext>) -> Result<Vec<VaultSummary>, String> {
    Ok(list_known_vaults(&ctx.state_store, &ctx.vault_sessions))
}

#[tauri::command]
async fn vault_create_cmd(
    ctx: State<'_, AppContext>,
    name: String,
    parent_location: String,
    password: String,
) -> Result<VaultCreateResponse, String> {
    let store = Arc::clone(&ctx.state_store);
    let sessions = Arc::clone(&ctx.vault_sessions);
    tokio::task::spawn_blocking(move || {
        create_vault(&name, Path::new(&parent_location), &password, &store, &sessions)
    })
    .await
    .map_err(|e| format!("Vault creation worker failed: {}", e))?
}

#[tauri::command]
async fn vault_open_existing_cmd(
    ctx: State<'_, AppContext>,
    folder_path: String,
) -> Result<VaultSummary, String> {
    let store = Arc::clone(&ctx.state_store);
    let sessions = Arc::clone(&ctx.vault_sessions);
    tokio::task::spawn_blocking(move || {
        open_existing_vault(Path::new(&folder_path), &store, &sessions)
    })
    .await
    .map_err(|e| format!("Vault import worker failed: {}", e))?
}

#[tauri::command]
async fn vault_unlock_cmd(
    ctx: State<'_, AppContext>,
    vault_id: String,
    password: String,
) -> Result<VaultDetail, String> {
    let store = Arc::clone(&ctx.state_store);
    let sessions = Arc::clone(&ctx.vault_sessions);
    tokio::task::spawn_blocking(move || unlock_vault(&vault_id, &password, &store, &sessions))
        .await
        .map_err(|e| format!("Vault unlock worker failed: {}", e))?
}

#[tauri::command]
async fn vault_get_detail_cmd(
    ctx: State<'_, AppContext>,
    vault_id: String,
) -> Result<VaultDetail, String> {
    let store = Arc::clone(&ctx.state_store);
    let sessions = Arc::clone(&ctx.vault_sessions);
    tokio::task::spawn_blocking(move || get_unlocked_vault_detail(&vault_id, &store, &sessions))
        .await
        .map_err(|e| format!("Vault detail worker failed: {}", e))?
}

#[tauri::command]
fn vault_lock_cmd(ctx: State<'_, AppContext>, vault_id: String) -> Result<bool, String> {
    Ok(ctx.vault_sessions.lock_vault(&vault_id))
}

#[tauri::command]
async fn vault_verify_password_cmd(
    ctx: State<'_, AppContext>,
    vault_id: String,
    password: String,
) -> Result<(), String> {
    let store = Arc::clone(&ctx.state_store);
    tokio::task::spawn_blocking(move || verify_vault_password(&vault_id, &password, &store))
        .await
        .map_err(|e| format!("Vault verification worker failed: {}", e))?
}

#[tauri::command]
async fn vault_remove_known_cmd(
    ctx: State<'_, AppContext>,
    vault_id: String,
    password: String,
) -> Result<Vec<VaultSummary>, String> {
    let store = Arc::clone(&ctx.state_store);
    let sessions = Arc::clone(&ctx.vault_sessions);
    tokio::task::spawn_blocking(move || {
        remove_known_vault_verified(&vault_id, &password, &store, &sessions)
    })
    .await
    .map_err(|e| format!("Vault remove worker failed: {}", e))?
}

#[tauri::command]
async fn vault_delete_permanently_cmd(
    ctx: State<'_, AppContext>,
    vault_id: String,
    password: String,
) -> Result<Vec<VaultSummary>, String> {
    let store = Arc::clone(&ctx.state_store);
    let sessions = Arc::clone(&ctx.vault_sessions);
    tokio::task::spawn_blocking(move || {
        delete_vault_permanently_verified(&vault_id, &password, &store, &sessions)
    })
    .await
    .map_err(|e| format!("Vault delete worker failed: {}", e))?
}

#[tauri::command]
async fn vault_change_password_cmd(
    ctx: State<'_, AppContext>,
    vault_id: String,
    current_password: String,
    new_password: String,
) -> Result<(), String> {
    let store = Arc::clone(&ctx.state_store);
    tokio::task::spawn_blocking(move || {
        change_vault_password(&vault_id, &current_password, &new_password, &store)
    })
    .await
    .map_err(|e| format!("Password update worker failed: {}", e))?
}

#[tauri::command]
async fn vault_recover_cmd(
    ctx: State<'_, AppContext>,
    vault_id: String,
    recovery_key: String,
    new_password: String,
) -> Result<VaultDetail, String> {
    let store = Arc::clone(&ctx.state_store);
    let sessions = Arc::clone(&ctx.vault_sessions);
    tokio::task::spawn_blocking(move || {
        recover_vault_with_key(&vault_id, &recovery_key, &new_password, &store, &sessions)
    })
    .await
    .map_err(|e| format!("Recovery worker failed: {}", e))?
}

#[tauri::command]
async fn vault_add_files_cmd(
    ctx: State<'_, AppContext>,
    vault_id: String,
    file_paths: Vec<String>,
    delete_source: bool,
) -> Result<Vec<VaultEntry>, String> {
    let sessions = Arc::clone(&ctx.vault_sessions);
    tokio::task::spawn_blocking(move || {
        add_files_to_vault(&vault_id, &file_paths, delete_source, &sessions)
    })
    .await
    .map_err(|e| format!("Add files worker failed: {}", e))?
}

#[tauri::command]
async fn vault_preview_bytes_cmd(
    ctx: State<'_, AppContext>,
    vault_id: String,
    entry_id: String,
) -> Result<Response, String> {
    let sessions = Arc::clone(&ctx.vault_sessions);
    let bytes = tokio::task::spawn_blocking(move || {
        preview_vault_entry_in_memory(&vault_id, &entry_id, &sessions)
    })
    .await
    .map_err(|e| format!("Preview worker failed: {}", e))??;

    Ok(Response::new(bytes))
}

#[tauri::command]
async fn vault_open_external_cmd(
    app: AppHandle,
    ctx: State<'_, AppContext>,
    vault_id: String,
    entry_id: String,
) -> Result<(), String> {
    let sessions = Arc::clone(&ctx.vault_sessions);
    let temp_path = tokio::task::spawn_blocking(move || {
        prepare_vault_entry_temp_open(&vault_id, &entry_id, &sessions)
    })
    .await
    .map_err(|e| format!("External open worker failed: {}", e))??;

    app.opener()
        .open_path(temp_path.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| format!("Failed opening file with default application: {}", e))
}

#[tauri::command]
async fn vault_export_cmd(
    ctx: State<'_, AppContext>,
    vault_id: String,
    entry_ids: Vec<String>,
    dest_dir: String,
) -> Result<usize, String> {
    let sessions = Arc::clone(&ctx.vault_sessions);
    tokio::task::spawn_blocking(move || {
        export_vault_entries(&vault_id, &entry_ids, Path::new(&dest_dir), &sessions)
    })
    .await
    .map_err(|e| format!("Export worker failed: {}", e))?
}

#[tauri::command]
async fn vault_delete_entry_cmd(
    ctx: State<'_, AppContext>,
    vault_id: String,
    entry_id: String,
) -> Result<Vec<VaultEntry>, String> {
    let sessions = Arc::clone(&ctx.vault_sessions);
    tokio::task::spawn_blocking(move || delete_vault_entry(&vault_id, &entry_id, &sessions))
        .await
        .map_err(|e| format!("Delete entry worker failed: {}", e))?
}

#[tauri::command]
fn vault_touch_activity_cmd(ctx: State<'_, AppContext>, vault_id: String) {
    ctx.vault_sessions.touch(&vault_id);
}

fn write_recovery_key_txt(file_path: &str, content: Zeroizing<String>) -> Result<(), String> {
    let trimmed = file_path.trim();
    if trimmed.is_empty() {
        return Err("Please choose a destination file path.".to_string());
    }

    let mut dest = PathBuf::from(trimmed);
    if dest.extension().is_none() {
        dest.set_extension("txt");
    }

    if dest.exists() {
        let sym = std::fs::symlink_metadata(&dest)
            .map_err(|e| format!("Cannot inspect destination file: {}", e))?;
        if sym.file_type().is_symlink() {
            return Err("Refusing to overwrite a symbolic link.".to_string());
        }
        if dest.is_dir() {
            return Err("Destination path is a folder, not a text file.".to_string());
        }
    }

    let parent = dest
        .parent()
        .ok_or_else(|| "Destination path has no valid parent folder.".to_string())?;
    if !parent.exists() || !parent.is_dir() {
        return Err("Destination folder does not exist.".to_string());
    }

    let canonical_parent = std::fs::canonicalize(parent)
        .map_err(|e| format!("Cannot resolve destination folder: {}", e))?;
    if safety::is_inside_vault(&canonical_parent) {
        return Err(
            "Please save your Recovery Key outside the vault folder (for example in Documents or on a USB drive)."
                .to_string(),
        );
    }

    atomic::atomic_write_bytes(&dest, content.as_bytes())
}

#[tauri::command]
async fn vault_save_recovery_txt_cmd(file_path: String, content: String) -> Result<(), String> {
    let zeroizing_content = Zeroizing::new(content);
    tokio::task::spawn_blocking(move || write_recovery_key_txt(&file_path, zeroizing_content))
        .await
        .map_err(|e| format!("Save recovery key worker failed: {}", e))?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("Unable to resolve application data folder: {}", e))?;

            let state_store = Arc::new(StateStore::load_or_init(&app_data_dir)?);
            let history_store = Arc::new(HistoryStore::load_or_init(&app_data_dir)?);
            let vault_sessions = Arc::new(VaultSessionManager::new());

            // Spawn background inactivity auto-lock watchdog (sweeps every 5 seconds)
            let watchdog_store = Arc::clone(&state_store);
            let watchdog_sessions = Arc::clone(&vault_sessions);
            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut ticker = tokio::time::interval(Duration::from_secs(5));
                loop {
                    ticker.tick().await;
                    let mins = watchdog_store.snapshot().auto_lock_minutes.max(1);
                    let timeout = Duration::from_secs(u64::from(mins) * 60);
                    let expired_ids = watchdog_sessions.sweep_expired(timeout);
                    if !expired_ids.is_empty() {
                        let _ = app_handle.emit("vaults-auto-locked", expired_ids);
                    }
                }
            });

            app.manage(AppContext {
                app_data_dir,
                state_store,
                history_store,
                vault_sessions,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_state,
            update_preferences,
            get_default_vaults_dir,
            organize_preview_cmd,
            organize_apply_cmd,
            rename_preview_cmd,
            rename_apply_cmd,
            get_undo_availability,
            undo_latest_cmd,
            vault_list_cmd,
            vault_create_cmd,
            vault_open_existing_cmd,
            vault_unlock_cmd,
            vault_get_detail_cmd,
            vault_lock_cmd,
            vault_verify_password_cmd,
            vault_remove_known_cmd,
            vault_delete_permanently_cmd,
            vault_change_password_cmd,
            vault_recover_cmd,
            vault_add_files_cmd,
            vault_preview_bytes_cmd,
            vault_open_external_cmd,
            vault_export_cmd,
            vault_delete_entry_cmd,
            vault_touch_activity_cmd,
            vault_save_recovery_txt_cmd,
        ])
        .build(tauri::generate_context!())
        .expect("error while building FileNest");

    app.run(|app_handle, event| {
        if matches!(event, RunEvent::Exit) {
            if let Some(ctx) = app_handle.try_state::<AppContext>() {
                // Zeroize all unlocked DEKs in RAM before process exit
                ctx.vault_sessions.lock_all();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::safety::VAULT_MARKER_FILE;
    use tempfile::tempdir;

    #[test]
    fn saves_recovery_key_txt_atomically_and_blocks_vault_directory() {
        let dir = tempdir().unwrap();
        let backup_path = dir.path().join("My-Recovery-Key"); // without .txt extension
        write_recovery_key_txt(
            &backup_path.to_string_lossy(),
            Zeroizing::new("ABCD-EFGH-JKLM-NPQR".to_string()),
        )
        .expect("write recovery txt");

        let expected_txt = dir.path().join("My-Recovery-Key.txt");
        assert!(expected_txt.exists());
        assert_eq!(
            std::fs::read_to_string(&expected_txt).unwrap(),
            "ABCD-EFGH-JKLM-NPQR"
        );

        // Saving inside an active vault folder must be rejected
        let vault_dir = dir.path().join("SecretVault");
        std::fs::create_dir_all(&vault_dir).unwrap();
        std::fs::write(vault_dir.join(VAULT_MARKER_FILE), b"{}").unwrap();
        let unsafe_dest = vault_dir.join("key.txt");
        assert!(write_recovery_key_txt(
            &unsafe_dest.to_string_lossy(),
            Zeroizing::new("KEY".to_string()),
        )
        .is_err());
    }
}
