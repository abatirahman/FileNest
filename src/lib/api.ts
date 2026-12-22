import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import type {
  AppStateConfig,
  BatchKind,
  OrganizeApplyResult,
  OrganizePreview,
  OrganizeRequest,
  PreferencesUpdate,
  RenameApplyResult,
  RenamePreview,
  RenameRequest,
  UndoAvailability,
  UndoOutcome,
  VaultCreateResponse,
  VaultDetail,
  VaultEntry,
  VaultSummary,
} from "./types";

const DEFAULT_FALLBACK_STATE: AppStateConfig = {
  language: "en",
  theme: "dark",
  accentColor: "#3b82f6",
  autoLockMinutes: 5,
  knownVaults: [],
};

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function pickSingleFolder(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const res = await open({
    directory: true,
    multiple: false,
  });
  return typeof res === "string" ? res : null;
}

export async function pickMultipleFiles(): Promise<string[] | null> {
  if (!isTauriRuntime()) return null;
  const res = await open({
    directory: false,
    multiple: true,
  });
  if (!res) return null;
  return Array.isArray(res) ? res : [res];
}

export async function getAppState(): Promise<AppStateConfig> {
  if (!isTauriRuntime()) {
    return DEFAULT_FALLBACK_STATE;
  }
  return invoke<AppStateConfig>("get_app_state");
}

export async function updatePreferences(
  patch: PreferencesUpdate
): Promise<AppStateConfig> {
  if (!isTauriRuntime()) {
    return { ...DEFAULT_FALLBACK_STATE, ...patch };
  }
  return invoke<AppStateConfig>("update_preferences", { patch });
}

export async function getDefaultVaultsDir(): Promise<string> {
  if (!isTauriRuntime()) {
    return "";
  }
  return invoke<string>("get_default_vaults_dir");
}

export async function previewOrganize(
  req: OrganizeRequest
): Promise<OrganizePreview> {
  return invoke<OrganizePreview>("organize_preview_cmd", { req });
}

export async function applyOrganize(
  req: OrganizeRequest
): Promise<OrganizeApplyResult> {
  return invoke<OrganizeApplyResult>("organize_apply_cmd", { req });
}

export async function previewRename(
  req: RenameRequest
): Promise<RenamePreview> {
  return invoke<RenamePreview>("rename_preview_cmd", { req });
}

export async function applyRename(
  req: RenameRequest
): Promise<RenameApplyResult> {
  return invoke<RenameApplyResult>("rename_apply_cmd", { req });
}

export async function getUndoAvailability(): Promise<UndoAvailability> {
  if (!isTauriRuntime()) {
    return { lastOrganize: null, lastRename: null };
  }
  return invoke<UndoAvailability>("get_undo_availability");
}

export async function undoLatest(kind: BatchKind): Promise<UndoOutcome> {
  return invoke<UndoOutcome>("undo_latest_cmd", { kind });
}

/* Vaults API */
export async function vaultList(): Promise<VaultSummary[]> {
  if (!isTauriRuntime()) return [];
  return invoke<VaultSummary[]>("vault_list_cmd");
}

export async function vaultCreate(
  name: string,
  parentLocation: string,
  password: string
): Promise<VaultCreateResponse> {
  return invoke<VaultCreateResponse>("vault_create_cmd", {
    name,
    parentLocation,
    password,
  });
}

export async function vaultOpenExisting(
  folderPath: string
): Promise<VaultSummary> {
  return invoke<VaultSummary>("vault_open_existing_cmd", { folderPath });
}

export async function vaultUnlock(
  vaultId: string,
  password: string
): Promise<VaultDetail> {
  return invoke<VaultDetail>("vault_unlock_cmd", { vaultId, password });
}

export async function vaultGetDetail(vaultId: string): Promise<VaultDetail> {
  return invoke<VaultDetail>("vault_get_detail_cmd", { vaultId });
}

export async function vaultLock(vaultId: string): Promise<boolean> {
  return invoke<boolean>("vault_lock_cmd", { vaultId });
}

export async function vaultVerifyPassword(
  vaultId: string,
  password: string
): Promise<void> {
  return invoke<void>("vault_verify_password_cmd", { vaultId, password });
}

export async function vaultRemoveKnown(
  vaultId: string,
  password: string
): Promise<VaultSummary[]> {
  return invoke<VaultSummary[]>("vault_remove_known_cmd", {
    vaultId,
    password,
  });
}

export async function vaultDeletePermanently(
  vaultId: string,
  password: string
): Promise<VaultSummary[]> {
  return invoke<VaultSummary[]>("vault_delete_permanently_cmd", {
    vaultId,
    password,
  });
}

export async function vaultChangePassword(
  vaultId: string,
  currentPassword: string,
  newPassword: string
): Promise<void> {
  return invoke<void>("vault_change_password_cmd", {
    vaultId,
    currentPassword,
    newPassword,
  });
}

export async function vaultRecover(
  vaultId: string,
  recoveryKey: string,
  newPassword: string
): Promise<VaultDetail> {
  return invoke<VaultDetail>("vault_recover_cmd", {
    vaultId,
    recoveryKey,
    newPassword,
  });
}

export async function vaultAddFiles(
  vaultId: string,
  filePaths: string[],
  deleteSource: boolean
): Promise<VaultEntry[]> {
  return invoke<VaultEntry[]>("vault_add_files_cmd", {
    vaultId,
    filePaths,
    deleteSource,
  });
}

export async function vaultPreviewBytes(
  vaultId: string,
  entryId: string
): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("vault_preview_bytes_cmd", { vaultId, entryId });
}

export async function vaultOpenExternal(
  vaultId: string,
  entryId: string
): Promise<void> {
  return invoke<void>("vault_open_external_cmd", { vaultId, entryId });
}

export async function vaultExport(
  vaultId: string,
  entryIds: string[],
  destDir: string
): Promise<number> {
  return invoke<number>("vault_export_cmd", { vaultId, entryIds, destDir });
}

export async function vaultDeleteEntry(
  vaultId: string,
  entryId: string
): Promise<VaultEntry[]> {
  return invoke<VaultEntry[]>("vault_delete_entry_cmd", { vaultId, entryId });
}

export async function vaultTouchActivity(vaultId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>("vault_touch_activity_cmd", { vaultId });
}

export async function saveRecoveryKeyTxt(
  defaultFileName: string,
  content: string
): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  const destPath = await save({
    defaultPath: defaultFileName,
    filters: [
      {
        name: "Text File (.txt)",
        extensions: ["txt"],
      },
    ],
  });
  if (!destPath) return false;
  await invoke<void>("vault_save_recovery_txt_cmd", {
    filePath: destPath,
    content,
  });
  return true;
}
