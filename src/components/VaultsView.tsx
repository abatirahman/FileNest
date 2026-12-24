import { useCallback, useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  AlertTriangle,
  ArrowLeft,
  Check,
  CheckCircle2,
  Copy,
  Download,
  ExternalLink,
  Eye,
  FilePlus2,
  FolderOpen,
  FolderPlus,
  KeyRound,
  Lock,
  LockOpen,
  Plus,
  Trash2,
  Unlink,
} from "lucide-react";
import {
  getDefaultVaultsDir,
  isTauriRuntime,
  pickMultipleFiles,
  pickSingleFolder,
  saveRecoveryKeyTxt,
  vaultAddFiles,
  vaultChangePassword,
  vaultCreate,
  vaultDeleteEntry,
  vaultDeletePermanently,
  vaultExport,
  vaultGetDetail,
  vaultList,
  vaultLock,
  vaultOpenExisting,
  vaultOpenExternal,
  vaultRecover,
  vaultRemoveKnown,
  vaultUnlock,
  vaultVerifyPassword,
} from "../lib/api";
import {
  isEntryPreviewable,
  VaultPreviewModal,
} from "./VaultPreviewModal";
import type { VaultDetail, VaultEntry, VaultSummary } from "../lib/types";
import type { TranslationSchema } from "../i18n/translations";

interface VaultsViewProps {
  t: TranslationSchema;
}

const MAX_IN_MEMORY_PREVIEW_BYTES = 35 * 1024 * 1024;

type ModalState =
  | { kind: "none" }
  | { kind: "create" }
  | {
      kind: "recovery_display";
      recoveryKey: string;
      vaultId: string;
      vaultName: string;
    }
  | { kind: "unlock"; vault: VaultSummary }
  | { kind: "recover"; vault: VaultSummary }
  | { kind: "change_password"; vault: VaultSummary }
  | {
      kind: "manage_remove";
      vault: VaultSummary;
      verifiedPassword: string | null;
    }
  | { kind: "confirm_delete_entry"; entry: VaultEntry };

function localizeVaultError(err: unknown, t: TranslationSchema): string {
  const raw = String(err ?? "");
  if (
    raw.includes("ERR_AUTH_FAILED") ||
    raw.includes("Incorrect password or Recovery Key")
  ) {
    return t.vaults.errInvalidCredentials;
  }
  if (raw.includes("Vault is locked")) {
    return t.vaults.errVaultLocked;
  }
  if (raw.includes("does not contain a valid FileNest vault")) {
    return t.vaults.errNotAVault;
  }
  if (raw.includes("save your Recovery Key outside the vault folder")) {
    return t.vaults.errSaveKeyOutsideVault;
  }
  if (raw.includes("at least 4 characters")) {
    return t.vaults.passwordTooShort;
  }
  return raw.replace(/^ERR_[A-Z0-9_]+:\s*/, "");
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(1)} KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb.toFixed(2)} MB`;
  const gb = mb / 1024;
  return `${gb.toFixed(2)} GB`;
}

function formatDateShort(iso: string): string {
  try {
    return new Date(iso).toLocaleDateString(undefined, {
      year: "numeric",
      month: "short",
      day: "2-digit",
    });
  } catch {
    return iso;
  }
}

export function VaultsView({ t }: VaultsViewProps) {
  const [vaults, setVaults] = useState<VaultSummary[]>([]);
  const [activeDetail, setActiveDetail] = useState<VaultDetail | null>(null);
  const [selectedEntryIds, setSelectedEntryIds] = useState<Set<string>>(
    new Set()
  );
  const [deleteSourceAfterLock, setDeleteSourceAfterLock] =
    useState<boolean>(false);
  const [previewEntry, setPreviewEntry] = useState<VaultEntry | null>(null);

  const [modal, setModal] = useState<ModalState>({ kind: "none" });
  const [busy, setBusy] = useState<boolean>(false);
  const [dragActive, setDragActive] = useState<boolean>(false);
  const [banner, setBanner] = useState<{
    kind: "success" | "error";
    text: string;
  } | null>(null);

  // Create vault form state
  const [createName, setCreateName] = useState<string>("");
  const [createLocation, setCreateLocation] = useState<string>("");
  const [createPassword, setCreatePassword] = useState<string>("");
  const [createConfirm, setCreateConfirm] = useState<string>("");
  const [modalError, setModalError] = useState<string | null>(null);

  // Recovery display state
  const [copiedKey, setCopiedKey] = useState<boolean>(false);
  const [savedTxtKey, setSavedTxtKey] = useState<boolean>(false);
  const [savedKeyConfirmed, setSavedKeyConfirmed] = useState<boolean>(false);

  // Unlock / Recover / Change Password / Verify Removal form fields
  const [inputPassword, setInputPassword] = useState<string>("");
  const [inputNewPassword, setInputNewPassword] = useState<string>("");
  const [inputConfirmPassword, setInputConfirmPassword] = useState<string>("");
  const [inputRecoveryKey, setInputRecoveryKey] = useState<string>("");

  const refreshVaults = useCallback(async () => {
    const list = await vaultList();
    setVaults(list);
  }, []);

  useEffect(() => {
    void refreshVaults();
    getDefaultVaultsDir().then((dir) => {
      if (dir) setCreateLocation(dir);
    });
  }, [refreshVaults]);

  // Allow Escape key to dismiss non-critical dialogs (never dismisses one-time Recovery Key modal)
  useEffect(() => {
    if (modal.kind === "none" || modal.kind === "recovery_display") return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !busy) {
        setModal({ kind: "none" });
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [modal.kind, busy]);

  // Auto-lock listener from Rust inactivity watchdog
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;

    listen<string[]>("vaults-auto-locked", (event) => {
      const lockedIds = event.payload ?? [];
      setPreviewEntry(null);
      setActiveDetail((curr) => {
        if (curr && lockedIds.includes(curr.vault.id)) {
          return null;
        }
        return curr;
      });
      setSelectedEntryIds(new Set());
      setBanner({
        kind: "error",
        text: t.vaults.autoLockedNotice,
      });
      void refreshVaults();
    }).then((fn) => {
      unlisten = fn;
    });

    return () => {
      if (unlisten) unlisten();
    };
  }, [refreshVaults, t.vaults.autoLockedNotice]);

  // Native drag & drop files OR folders directly into an open unlocked vault
  useEffect(() => {
    if (!isTauriRuntime() || !activeDetail) return;
    let unlisten: (() => void) | undefined;
    const vaultId = activeDetail.vault.id;

    getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type === "enter" || event.payload.type === "over") {
          setDragActive(true);
        } else if (event.payload.type === "leave") {
          setDragActive(false);
        } else if (event.payload.type === "drop") {
          setDragActive(false);
          const droppedPaths = event.payload.paths;
          if (droppedPaths && droppedPaths.length > 0) {
            void handleIngestFiles(vaultId, droppedPaths);
          }
        }
      })
      .then((fn) => {
        unlisten = fn;
      });

    return () => {
      if (unlisten) unlisten();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeDetail, deleteSourceAfterLock]);

  const resetModalInputs = () => {
    setModalError(null);
    setInputPassword("");
    setInputNewPassword("");
    setInputConfirmPassword("");
    setInputRecoveryKey("");
    setCopiedKey(false);
    setSavedTxtKey(false);
    setSavedKeyConfirmed(false);
  };

  const openCreateModal = async () => {
    resetModalInputs();
    setCreateName("");
    setCreatePassword("");
    setCreateConfirm("");
    if (!createLocation) {
      const def = await getDefaultVaultsDir();
      setCreateLocation(def);
    }
    setModal({ kind: "create" });
  };

  const handleCreateSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setModalError(null);
    if (createPassword.length < 4) {
      setModalError(t.vaults.passwordTooShort);
      return;
    }
    if (createPassword !== createConfirm) {
      setModalError(t.vaults.passwordMismatch);
      return;
    }
    setBusy(true);
    try {
      const res = await vaultCreate(
        createName,
        createLocation,
        createPassword
      );
      setCreatePassword("");
      setCreateConfirm("");
      await refreshVaults();
      setModal({
        kind: "recovery_display",
        recoveryKey: res.recoveryKey,
        vaultId: res.vault.id,
        vaultName: res.vault.name,
      });
    } catch (err) {
      setModalError(localizeVaultError(err, t));
    } finally {
      setBusy(false);
    }
  };

  const handleOpenExistingFolder = async () => {
    const folder = await pickSingleFolder();
    if (!folder) return;
    setBusy(true);
    setBanner(null);
    try {
      const summary = await vaultOpenExisting(folder);
      await refreshVaults();
      resetModalInputs();
      setModal({ kind: "unlock", vault: summary });
    } catch (err) {
      setBanner({ kind: "error", text: localizeVaultError(err, t) });
    } finally {
      setBusy(false);
    }
  };

  const handleUnlockSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (modal.kind !== "unlock") return;
    setModalError(null);
    setBusy(true);
    try {
      const detail = await vaultUnlock(modal.vault.id, inputPassword);
      setInputPassword("");
      setModal({ kind: "none" });
      setActiveDetail(detail);
      setSelectedEntryIds(new Set());
      await refreshVaults();
    } catch (err) {
      setModalError(localizeVaultError(err, t));
    } finally {
      setBusy(false);
    }
  };

  const handleRecoverSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (modal.kind !== "recover") return;
    setModalError(null);
    if (inputNewPassword.length < 4) {
      setModalError(t.vaults.passwordTooShort);
      return;
    }
    if (inputNewPassword !== inputConfirmPassword) {
      setModalError(t.vaults.passwordMismatch);
      return;
    }
    setBusy(true);
    try {
      const detail = await vaultRecover(
        modal.vault.id,
        inputRecoveryKey,
        inputNewPassword
      );
      resetModalInputs();
      setModal({ kind: "none" });
      setActiveDetail(detail);
      setSelectedEntryIds(new Set());
      await refreshVaults();
      setBanner({
        kind: "success",
        text: t.vaults.passwordChangedSuccess,
      });
    } catch (err) {
      setModalError(localizeVaultError(err, t));
    } finally {
      setBusy(false);
    }
  };

  const handleChangePasswordSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (modal.kind !== "change_password") return;
    setModalError(null);
    if (inputNewPassword.length < 4) {
      setModalError(t.vaults.passwordTooShort);
      return;
    }
    if (inputNewPassword !== inputConfirmPassword) {
      setModalError(t.vaults.passwordMismatch);
      return;
    }
    setBusy(true);
    try {
      await vaultChangePassword(
        modal.vault.id,
        inputPassword,
        inputNewPassword
      );
      resetModalInputs();
      setModal({ kind: "none" });
      setBanner({
        kind: "success",
        text: t.vaults.passwordChangedSuccess,
      });
    } catch (err) {
      setModalError(localizeVaultError(err, t));
    } finally {
      setBusy(false);
    }
  };

  const handleVerifyRemovePassword = async (e: React.FormEvent) => {
    e.preventDefault();
    if (modal.kind !== "manage_remove") return;
    setModalError(null);
    setBusy(true);
    try {
      await vaultVerifyPassword(modal.vault.id, inputPassword);
      const verified = inputPassword;
      setInputPassword("");
      setModal({
        kind: "manage_remove",
        vault: modal.vault,
        verifiedPassword: verified,
      });
    } catch (err) {
      setModalError(localizeVaultError(err, t));
    } finally {
      setBusy(false);
    }
  };

  const handleRemoveVaultFromList = async () => {
    if (modal.kind !== "manage_remove") return;
    const pwd = modal.verifiedPassword ?? "";
    setModalError(null);
    setBusy(true);
    try {
      const updated = await vaultRemoveKnown(modal.vault.id, pwd);
      setVaults(updated);
      if (activeDetail?.vault.id === modal.vault.id) {
        setActiveDetail(null);
        setSelectedEntryIds(new Set());
      }
      resetModalInputs();
      setModal({ kind: "none" });
      setBanner({
        kind: "success",
        text: t.vaults.vaultRemovedFromListSuccess,
      });
    } catch (err) {
      setModalError(localizeVaultError(err, t));
    } finally {
      setBusy(false);
    }
  };

  const handleDeleteVaultFromDisk = async () => {
    if (modal.kind !== "manage_remove" || !modal.verifiedPassword) return;
    setModalError(null);
    setBusy(true);
    try {
      const updated = await vaultDeletePermanently(
        modal.vault.id,
        modal.verifiedPassword
      );
      setVaults(updated);
      if (activeDetail?.vault.id === modal.vault.id) {
        setActiveDetail(null);
        setSelectedEntryIds(new Set());
      }
      resetModalInputs();
      setModal({ kind: "none" });
      setBanner({
        kind: "success",
        text: t.vaults.vaultDeletedFromDiskSuccess,
      });
    } catch (err) {
      setModalError(localizeVaultError(err, t));
    } finally {
      setBusy(false);
    }
  };

  const handleLockVault = async (vaultId: string) => {
    setPreviewEntry(null);
    await vaultLock(vaultId);
    if (activeDetail?.vault.id === vaultId) {
      setActiveDetail(null);
      setSelectedEntryIds(new Set());
    }
    await refreshVaults();
  };

  const handleEnterUnlockedVault = async (vault: VaultSummary) => {
    setBusy(true);
    setBanner(null);
    try {
      const detail = await vaultGetDetail(vault.id);
      setActiveDetail(detail);
      setSelectedEntryIds(new Set());
    } catch {
      await refreshVaults();
      resetModalInputs();
      setModal({ kind: "unlock", vault });
    } finally {
      setBusy(false);
    }
  };

  const handleIngestFiles = async (vaultId: string, paths: string[]) => {
    setBusy(true);
    setBanner(null);
    try {
      const beforeCount = activeDetail?.entries.length ?? 0;
      const updatedEntries = await vaultAddFiles(
        vaultId,
        paths,
        deleteSourceAfterLock
      );
      setActiveDetail((curr) =>
        curr ? { ...curr, entries: updatedEntries } : curr
      );
      const added = Math.max(0, updatedEntries.length - beforeCount);
      if (added > 0) {
        setBanner({
          kind: "success",
          text: t.vaults.filesAddedSuccess(added),
        });
      }
    } catch (err) {
      setBanner({ kind: "error", text: localizeVaultError(err, t) });
    } finally {
      setBusy(false);
    }
  };

  const handleAddFilesClick = async () => {
    if (!activeDetail) return;
    const picked = await pickMultipleFiles();
    if (picked && picked.length > 0) {
      await handleIngestFiles(activeDetail.vault.id, picked);
    }
  };

  const handleAddFolderClick = async () => {
    if (!activeDetail) return;
    const pickedFolder = await pickSingleFolder();
    if (pickedFolder) {
      await handleIngestFiles(activeDetail.vault.id, [pickedFolder]);
    }
  };

  const canUseZeroTempInAppPreview = (entry: VaultEntry): boolean =>
    isEntryPreviewable(entry.mimeType) &&
    entry.sizeBytes <= MAX_IN_MEMORY_PREVIEW_BYTES;

  const handleOpenEntry = async (entry: VaultEntry) => {
    if (!activeDetail) return;
    if (canUseZeroTempInAppPreview(entry)) {
      setPreviewEntry(entry);
      return;
    }
    setBusy(true);
    setBanner(null);
    try {
      await vaultOpenExternal(activeDetail.vault.id, entry.id);
    } catch (err) {
      setBanner({ kind: "error", text: localizeVaultError(err, t) });
    } finally {
      setBusy(false);
    }
  };

  const handleExportEntries = async (entryIds: string[]) => {
    if (!activeDetail) return;
    const dest = await pickSingleFolder();
    if (!dest) return;
    setBusy(true);
    setBanner(null);
    try {
      const count = await vaultExport(activeDetail.vault.id, entryIds, dest);
      setBanner({
        kind: "success",
        text: t.vaults.filesExportedSuccess(count),
      });
    } catch (err) {
      setBanner({ kind: "error", text: localizeVaultError(err, t) });
    } finally {
      setBusy(false);
    }
  };

  const handleConfirmDeleteEntry = async () => {
    if (!activeDetail || modal.kind !== "confirm_delete_entry") return;
    const entryId = modal.entry.id;
    setBusy(true);
    setModalError(null);
    setBanner(null);
    try {
      const updated = await vaultDeleteEntry(activeDetail.vault.id, entryId);
      setActiveDetail((curr) => (curr ? { ...curr, entries: updated } : curr));
      setSelectedEntryIds((prev) => {
        const next = new Set(prev);
        next.delete(entryId);
        return next;
      });
      setModal({ kind: "none" });
      setBanner({
        kind: "success",
        text: t.vaults.fileDeletedSuccess,
      });
    } catch (err) {
      setModalError(localizeVaultError(err, t));
    } finally {
      setBusy(false);
    }
  };

  const toggleSelectEntry = (id: string) => {
    setSelectedEntryIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const renderModalPortal = () => {
    if (typeof document === "undefined" || modal.kind === "none") return null;

    if (modal.kind === "create") {
      return createPortal(
        <div role="dialog" aria-modal="true" className="fn-modal-overlay">
          <form
            onSubmit={handleCreateSubmit}
            className="fn-modal-card rounded-xl p-6 flex flex-col gap-4 shadow-2xl"
          >
            <h3 className="text-[17px] font-semibold m-0">
              {t.vaults.createVault}
            </h3>

            {modalError && (
              <div
                className="px-3.5 py-2.5 rounded-lg text-[13.5px]"
                style={{
                  backgroundColor: "var(--status-danger-bg)",
                  color: "var(--status-danger)",
                }}
              >
                {modalError}
              </div>
            )}

            <div>
              <label className="block text-[13.5px] font-medium mb-1">
                {t.vaults.vaultNameLabel}
              </label>
              <input
                type="text"
                required
                autoFocus
                className="fn-input"
                placeholder={t.vaults.vaultNamePlaceholder}
                value={createName}
                onChange={(e) => setCreateName(e.target.value)}
              />
            </div>

            <div>
              <label className="block text-[13.5px] font-medium mb-1">
                {t.vaults.vaultLocationLabel}
              </label>
              <div className="flex items-center gap-2">
                <input
                  type="text"
                  required
                  readOnly
                  className="fn-input flex-1 min-w-0"
                  value={createLocation}
                />
                <button
                  type="button"
                  onClick={async () => {
                    const folder = await pickSingleFolder();
                    if (folder) setCreateLocation(folder);
                  }}
                  className="fn-btn fn-btn-secondary shrink-0"
                >
                  {t.vaults.chooseLocation}
                </button>
              </div>
            </div>

            <div>
              <label className="block text-[13.5px] font-medium mb-1">
                {t.vaults.passwordLabel}
              </label>
              <input
                type="password"
                required
                className="fn-input"
                placeholder={t.vaults.passwordPlaceholder}
                value={createPassword}
                onChange={(e) => setCreatePassword(e.target.value)}
              />
            </div>

            <div>
              <label className="block text-[13.5px] font-medium mb-1">
                {t.vaults.confirmPasswordLabel}
              </label>
              <input
                type="password"
                required
                className="fn-input"
                placeholder={t.vaults.passwordPlaceholder}
                value={createConfirm}
                onChange={(e) => setCreateConfirm(e.target.value)}
              />
            </div>

            <div className="flex flex-wrap items-center justify-end gap-2.5 pt-2">
              <button
                type="button"
                onClick={() => setModal({ kind: "none" })}
                className="fn-btn fn-btn-secondary"
              >
                {t.common.cancel}
              </button>
              <button
                type="submit"
                disabled={busy}
                className="fn-btn fn-btn-primary"
              >
                {t.vaults.createVault}
              </button>
            </div>
          </form>
        </div>,
        document.body
      );
    }

    if (modal.kind === "recovery_display") {
      return createPortal(
        <div role="dialog" aria-modal="true" className="fn-modal-overlay">
          <div className="fn-modal-card rounded-xl p-5 flex flex-col gap-3.5 shadow-2xl">
            <div>
              <h3 className="text-[17px] font-semibold m-0">
                {t.vaults.recoveryKeyTitle}
              </h3>
              <p
                className="mt-1 mb-0 text-[13.5px]"
                style={{ color: "var(--text-secondary)" }}
              >
                {t.vaults.recoveryKeySubtitle}
              </p>
            </div>

            <div className="flex flex-col gap-2">
              <div
                className="p-3 rounded-lg flex items-start gap-2.5"
                style={{
                  backgroundColor: "var(--status-success-bg)",
                  border: "1px solid var(--border-color)",
                }}
              >
                <LockOpen
                  className="w-4 h-4 mt-0.5 shrink-0"
                  style={{ color: "var(--status-success)" }}
                />
                <div className="text-[13px] leading-snug">
                  <div
                    className="font-semibold"
                    style={{ color: "var(--text-primary)" }}
                  >
                    {t.vaults.recoveryDailyTitle}
                  </div>
                  <div
                    className="mt-0.5"
                    style={{ color: "var(--text-secondary)" }}
                  >
                    {t.vaults.recoveryDailyBody}
                  </div>
                </div>
              </div>

              <div
                className="p-3 rounded-lg flex items-start gap-2.5"
                style={{
                  backgroundColor: "var(--status-warning-bg)",
                  border: "1px solid var(--border-color)",
                }}
              >
                <KeyRound
                  className="w-4 h-4 mt-0.5 shrink-0"
                  style={{ color: "var(--status-warning)" }}
                />
                <div className="text-[13px] leading-snug">
                  <div
                    className="font-semibold"
                    style={{ color: "var(--text-primary)" }}
                  >
                    {t.vaults.recoverySpareTitle}
                  </div>
                  <div
                    className="mt-0.5"
                    style={{ color: "var(--text-secondary)" }}
                  >
                    {t.vaults.recoverySpareBody}
                  </div>
                </div>
              </div>
            </div>

            {modalError && (
              <div
                className="px-3.5 py-2.5 rounded-lg text-[13.5px]"
                style={{
                  backgroundColor: "var(--status-danger-bg)",
                  color: "var(--status-danger)",
                }}
              >
                {modalError}
              </div>
            )}

            <div
              className="p-3.5 rounded-lg font-mono text-[14.5px] tracking-wider select-all break-all text-center"
              style={{
                backgroundColor: "var(--bg-input)",
                color: "var(--text-primary)",
                border: "1px solid var(--border-color)",
              }}
            >
              {modal.recoveryKey}
            </div>

            <div className="flex flex-wrap items-center justify-center gap-2.5">
              <button
                type="button"
                onClick={async () => {
                  setModalError(null);
                  await navigator.clipboard.writeText(modal.recoveryKey);
                  setCopiedKey(true);
                }}
                className="fn-btn fn-btn-secondary"
              >
                {copiedKey ? (
                  <>
                    <Check className="w-4 h-4" />
                    <span>{t.common.copied}</span>
                  </>
                ) : (
                  <>
                    <Copy className="w-4 h-4" />
                    <span>{t.common.copy}</span>
                  </>
                )}
              </button>

              <button
                type="button"
                disabled={busy}
                onClick={async () => {
                  setModalError(null);
                  setBusy(true);
                  try {
                    const safeSlug =
                      modal.vaultName
                        .trim()
                        .replace(/[^a-zA-Z0-9_-]+/g, "-")
                        .replace(/^-+|-+$/g, "") || "Vault";
                    const defaultFileName = `FileNest-Recovery-Key-${safeSlug}.txt`;
                    const today = new Date().toISOString().slice(0, 10);
                    const content = t.vaults.recoveryTxtContent(
                      modal.vaultName,
                      modal.recoveryKey,
                      today
                    );
                    const saved = await saveRecoveryKeyTxt(
                      defaultFileName,
                      content
                    );
                    if (saved) {
                      setSavedTxtKey(true);
                    }
                  } catch (err) {
                    setModalError(localizeVaultError(err, t));
                  } finally {
                    setBusy(false);
                  }
                }}
                className="fn-btn fn-btn-secondary"
              >
                {savedTxtKey ? (
                  <>
                    <Check className="w-4 h-4" />
                    <span>{t.vaults.savedRecoveryTxt}</span>
                  </>
                ) : (
                  <>
                    <Download className="w-4 h-4" />
                    <span>{t.vaults.saveRecoveryTxt}</span>
                  </>
                )}
              </button>
            </div>

            <label className="inline-flex items-start gap-2.5 cursor-pointer pt-0.5">
              <input
                type="checkbox"
                checked={savedKeyConfirmed}
                onChange={(e) => setSavedKeyConfirmed(e.target.checked)}
                className="w-4 h-4 mt-1 rounded accent-[var(--accent)] shrink-0"
              />
              <span
                className="text-[13.5px]"
                style={{ color: "var(--text-primary)" }}
              >
                {t.vaults.recoveryKeyConfirm}
              </span>
            </label>

            <div className="flex justify-end pt-1">
              <button
                type="button"
                disabled={!savedKeyConfirmed || busy}
                onClick={async () => {
                  const targetVaultId = modal.vaultId;
                  setModal({ kind: "none" });
                  setModalError(null);
                  setSavedKeyConfirmed(false);
                  setCopiedKey(false);
                  setSavedTxtKey(false);
                  const detail = await vaultGetDetail(targetVaultId);
                  setActiveDetail(detail);
                }}
                className="fn-btn fn-btn-primary"
              >
                {t.vaults.recoveryKeyContinue}
              </button>
            </div>
          </div>
        </div>,
        document.body
      );
    }

    if (modal.kind === "unlock") {
      return createPortal(
        <div role="dialog" aria-modal="true" className="fn-modal-overlay">
          <form
            onSubmit={handleUnlockSubmit}
            className="fn-modal-card rounded-xl p-6 flex flex-col gap-4 shadow-2xl"
          >
            <h3 className="text-[17px] font-semibold m-0 break-words">
              {t.vaults.unlock} — {modal.vault.name}
            </h3>

            {modalError && (
              <div
                className="px-3.5 py-2.5 rounded-lg text-[13.5px]"
                style={{
                  backgroundColor: "var(--status-danger-bg)",
                  color: "var(--status-danger)",
                }}
              >
                {modalError}
              </div>
            )}

            <div>
              <label className="block text-[13.5px] font-medium mb-1">
                {t.vaults.passwordLabel}
              </label>
              <input
                type="password"
                required
                autoFocus
                className="fn-input"
                placeholder={t.vaults.passwordPlaceholder}
                value={inputPassword}
                onChange={(e) => setInputPassword(e.target.value)}
              />
            </div>

            <div className="flex flex-wrap items-center justify-between gap-2 pt-2">
              <button
                type="button"
                onClick={() => {
                  const v = modal.vault;
                  resetModalInputs();
                  setModal({ kind: "recover", vault: v });
                }}
                className="fn-btn fn-btn-ghost px-2"
              >
                {t.vaults.recoverAccess}
              </button>

              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => setModal({ kind: "none" })}
                  className="fn-btn fn-btn-secondary"
                >
                  {t.common.cancel}
                </button>
                <button
                  type="submit"
                  disabled={busy}
                  className="fn-btn fn-btn-primary"
                >
                  {t.vaults.unlock}
                </button>
              </div>
            </div>
          </form>
        </div>,
        document.body
      );
    }

    if (modal.kind === "recover") {
      return createPortal(
        <div role="dialog" aria-modal="true" className="fn-modal-overlay">
          <form
            onSubmit={handleRecoverSubmit}
            className="fn-modal-card rounded-xl p-6 flex flex-col gap-4 shadow-2xl"
          >
            <h3 className="text-[17px] font-semibold m-0 break-words">
              {t.vaults.recoverAccess} — {modal.vault.name}
            </h3>

            {modalError && (
              <div
                className="px-3.5 py-2.5 rounded-lg text-[13.5px]"
                style={{
                  backgroundColor: "var(--status-danger-bg)",
                  color: "var(--status-danger)",
                }}
              >
                {modalError}
              </div>
            )}

            <div>
              <label className="block text-[13.5px] font-medium mb-1">
                {t.vaults.recoveryKeyInputLabel}
              </label>
              <input
                type="text"
                required
                autoFocus
                className="fn-input font-mono"
                placeholder={t.vaults.recoveryKeyPlaceholder}
                value={inputRecoveryKey}
                onChange={(e) => setInputRecoveryKey(e.target.value)}
              />
            </div>

            <div>
              <label className="block text-[13.5px] font-medium mb-1">
                {t.vaults.newPasswordLabel}
              </label>
              <input
                type="password"
                required
                className="fn-input"
                placeholder={t.vaults.passwordPlaceholder}
                value={inputNewPassword}
                onChange={(e) => setInputNewPassword(e.target.value)}
              />
            </div>

            <div>
              <label className="block text-[13.5px] font-medium mb-1">
                {t.vaults.confirmPasswordLabel}
              </label>
              <input
                type="password"
                required
                className="fn-input"
                placeholder={t.vaults.passwordPlaceholder}
                value={inputConfirmPassword}
                onChange={(e) => setInputConfirmPassword(e.target.value)}
              />
            </div>

            <div className="flex flex-wrap items-center justify-end gap-2.5 pt-2">
              <button
                type="button"
                onClick={() => setModal({ kind: "none" })}
                className="fn-btn fn-btn-secondary"
              >
                {t.common.cancel}
              </button>
              <button
                type="submit"
                disabled={busy}
                className="fn-btn fn-btn-primary"
              >
                {t.vaults.unlock}
              </button>
            </div>
          </form>
        </div>,
        document.body
      );
    }

    if (modal.kind === "change_password") {
      return createPortal(
        <div role="dialog" aria-modal="true" className="fn-modal-overlay">
          <form
            onSubmit={handleChangePasswordSubmit}
            className="fn-modal-card rounded-xl p-6 flex flex-col gap-4 shadow-2xl"
          >
            <h3 className="text-[17px] font-semibold m-0 break-words">
              {t.vaults.changePassword} — {modal.vault.name}
            </h3>

            {modalError && (
              <div
                className="px-3.5 py-2.5 rounded-lg text-[13.5px]"
                style={{
                  backgroundColor: "var(--status-danger-bg)",
                  color: "var(--status-danger)",
                }}
              >
                {modalError}
              </div>
            )}

            <div>
              <label className="block text-[13.5px] font-medium mb-1">
                {t.vaults.currentPasswordLabel}
              </label>
              <input
                type="password"
                required
                autoFocus
                className="fn-input"
                value={inputPassword}
                onChange={(e) => setInputPassword(e.target.value)}
              />
            </div>

            <div>
              <label className="block text-[13.5px] font-medium mb-1">
                {t.vaults.newPasswordLabel}
              </label>
              <input
                type="password"
                required
                className="fn-input"
                value={inputNewPassword}
                onChange={(e) => setInputNewPassword(e.target.value)}
              />
            </div>

            <div>
              <label className="block text-[13.5px] font-medium mb-1">
                {t.vaults.confirmPasswordLabel}
              </label>
              <input
                type="password"
                required
                className="fn-input"
                value={inputConfirmPassword}
                onChange={(e) => setInputConfirmPassword(e.target.value)}
              />
            </div>

            <div className="flex flex-wrap items-center justify-end gap-2.5 pt-2">
              <button
                type="button"
                onClick={() => setModal({ kind: "none" })}
                className="fn-btn fn-btn-secondary"
              >
                {t.common.cancel}
              </button>
              <button
                type="submit"
                disabled={busy}
                className="fn-btn fn-btn-primary"
              >
                {t.common.apply}
              </button>
            </div>
          </form>
        </div>,
        document.body
      );
    }

    if (modal.kind === "manage_remove") {
      return createPortal(
        <div role="dialog" aria-modal="true" className="fn-modal-overlay">
          {modal.vault.missingOnDisk ? (
            <div className="fn-modal-card rounded-xl p-6 flex flex-col gap-4 shadow-2xl">
              <h3 className="text-[17px] font-semibold m-0 break-words">
                {t.vaults.manageRemoveTitle} — {modal.vault.name}
              </h3>
              <p
                className="m-0 text-[14px]"
                style={{ color: "var(--text-secondary)" }}
              >
                {t.vaults.missingVaultRemoveBody}
              </p>
              {modalError && (
                <div
                  className="px-3.5 py-2.5 rounded-lg text-[13.5px]"
                  style={{
                    backgroundColor: "var(--status-danger-bg)",
                    color: "var(--status-danger)",
                  }}
                >
                  {modalError}
                </div>
              )}
              <div className="flex flex-wrap items-center justify-end gap-2.5 pt-2">
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => setModal({ kind: "none" })}
                  className="fn-btn fn-btn-secondary"
                >
                  {t.common.cancel}
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void handleRemoveVaultFromList()}
                  className="fn-btn fn-btn-primary"
                >
                  <Unlink className="w-4 h-4" />
                  <span>{t.vaults.removeFromListChoice}</span>
                </button>
              </div>
            </div>
          ) : modal.verifiedPassword === null ? (
            <form
              onSubmit={handleVerifyRemovePassword}
              className="fn-modal-card rounded-xl p-6 flex flex-col gap-4 shadow-2xl"
            >
              <h3 className="text-[17px] font-semibold m-0 break-words">
                {t.vaults.manageRemoveTitle} — {modal.vault.name}
              </h3>

              <p
                className="m-0 text-[14px]"
                style={{ color: "var(--text-secondary)" }}
              >
                {t.vaults.manageRemoveVerifyBody}
              </p>

              {modalError && (
                <div
                  className="px-3.5 py-2.5 rounded-lg text-[13.5px]"
                  style={{
                    backgroundColor: "var(--status-danger-bg)",
                    color: "var(--status-danger)",
                  }}
                >
                  {modalError}
                </div>
              )}

              <div>
                <label className="block text-[13.5px] font-medium mb-1">
                  {t.vaults.passwordLabel}
                </label>
                <input
                  type="password"
                  required
                  autoFocus
                  className="fn-input"
                  placeholder={t.vaults.passwordPlaceholder}
                  value={inputPassword}
                  onChange={(e) => setInputPassword(e.target.value)}
                />
              </div>

              <div className="flex flex-wrap items-center justify-end gap-2.5 pt-2">
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => setModal({ kind: "none" })}
                  className="fn-btn fn-btn-secondary"
                >
                  {t.common.cancel}
                </button>
                <button
                  type="submit"
                  disabled={busy}
                  className="fn-btn fn-btn-primary"
                >
                  {t.vaults.verifyPasswordButton}
                </button>
              </div>
            </form>
          ) : (
            <div className="fn-modal-card rounded-xl p-5 flex flex-col gap-4 shadow-2xl">
              <h3 className="text-[17px] font-semibold m-0 break-words">
                {t.vaults.manageRemoveTitle} — {modal.vault.name}
              </h3>

              <p
                className="m-0 text-[13.5px]"
                style={{ color: "var(--text-secondary)" }}
              >
                {t.vaults.manageRemoveChooseBody}
              </p>

              {modalError && (
                <div
                  className="px-3.5 py-2.5 rounded-lg text-[13.5px]"
                  style={{
                    backgroundColor: "var(--status-danger-bg)",
                    color: "var(--status-danger)",
                  }}
                >
                  {modalError}
                </div>
              )}

              <div className="flex flex-col gap-3">
                {/* Safe Option: Unlink from List (Keep Files Safe) */}
                <div
                  className="p-3.5 rounded-lg flex flex-col gap-2.5"
                  style={{
                    backgroundColor: "var(--bg-surface)",
                    border: "1px solid var(--border-color)",
                  }}
                >
                  <div className="text-[13.5px] leading-snug">
                    <div className="font-semibold">
                      {t.vaults.removeFromListChoice}
                    </div>
                    <div
                      className="mt-0.5"
                      style={{ color: "var(--text-secondary)" }}
                    >
                      {t.vaults.removeFromListDesc}
                    </div>
                  </div>
                  <div>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void handleRemoveVaultFromList()}
                      className="fn-btn fn-btn-secondary w-full sm:w-auto whitespace-normal text-left py-2"
                    >
                      <Unlink className="w-4 h-4 shrink-0" />
                      <span>{t.vaults.removeFromListChoice}</span>
                    </button>
                  </div>
                </div>

                {/* Destructive Option: Delete Vault & All Files Permanently */}
                <div
                  className="p-3.5 rounded-lg flex flex-col gap-2.5"
                  style={{
                    backgroundColor: "var(--status-danger-bg)",
                    border: "1px solid var(--status-danger)",
                  }}
                >
                  <div className="text-[13.5px] leading-snug">
                    <div
                      className="font-semibold"
                      style={{ color: "var(--status-danger)" }}
                    >
                      {t.vaults.deleteVaultDiskChoice}
                    </div>
                    <div
                      className="mt-0.5"
                      style={{ color: "var(--text-primary)" }}
                    >
                      {t.vaults.deleteVaultDiskDesc}
                    </div>
                  </div>
                  <div>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void handleDeleteVaultFromDisk()}
                      className="fn-btn fn-btn-danger w-full sm:w-auto whitespace-normal text-left py-2"
                    >
                      <Trash2 className="w-4 h-4 shrink-0" />
                      <span>{t.vaults.deleteVaultDiskChoice}</span>
                    </button>
                  </div>
                </div>
              </div>

              <div className="flex justify-end pt-1">
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => setModal({ kind: "none" })}
                  className="fn-btn fn-btn-secondary"
                >
                  {t.common.cancel}
                </button>
              </div>
            </div>
          )}
        </div>,
        document.body
      );
    }

    if (modal.kind === "confirm_delete_entry") {
      return createPortal(
        <div role="dialog" aria-modal="true" className="fn-modal-overlay">
          <div className="fn-modal-card rounded-xl p-6 flex flex-col gap-4 shadow-2xl">
            <h3 className="text-[17px] font-semibold m-0">
              {t.vaults.confirmDeleteFileTitle}
            </h3>

            <p
              className="m-0 text-[14px] break-words"
              style={{ color: "var(--text-secondary)" }}
            >
              {t.vaults.confirmDeleteFileBody(modal.entry.originalName)}
            </p>

            {modalError && (
              <div
                className="px-3.5 py-2.5 rounded-lg text-[13.5px]"
                style={{
                  backgroundColor: "var(--status-danger-bg)",
                  color: "var(--status-danger)",
                }}
              >
                {modalError}
              </div>
            )}

            <div className="flex flex-wrap items-center justify-end gap-2.5 pt-2">
              <button
                type="button"
                disabled={busy}
                onClick={() => setModal({ kind: "none" })}
                className="fn-btn fn-btn-secondary"
              >
                {t.common.cancel}
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={() => void handleConfirmDeleteEntry()}
                className="fn-btn fn-btn-danger"
              >
                <Trash2 className="w-4 h-4" />
                <span>{t.common.deletePermanently}</span>
              </button>
            </div>
          </div>
        </div>,
        document.body
      );
    }

    return null;
  };

  return (
    <div className="fn-view-enter max-w-5xl mx-auto py-6 px-6 flex flex-col gap-5">
      {/* View Header */}
      {!activeDetail ? (
        <header className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <h2 className="text-xl font-semibold m-0">{t.vaults.title}</h2>
            <p
              className="mt-1 mb-0 text-[14.5px]"
              style={{ color: "var(--text-muted)" }}
            >
              {t.vaults.subtitle}
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-2.5">
            <button
              type="button"
              onClick={handleOpenExistingFolder}
              disabled={busy}
              className="fn-btn fn-btn-secondary"
            >
              <FolderOpen className="w-4 h-4" />
              <span>{t.vaults.openExistingVault}</span>
            </button>
            <button
              type="button"
              onClick={openCreateModal}
              disabled={busy}
              className="fn-btn fn-btn-primary"
            >
              <Plus className="w-4 h-4" />
              <span>{t.vaults.createVault}</span>
            </button>
          </div>
        </header>
      ) : (
        <header className="flex flex-wrap items-start justify-between gap-3">
          <div className="flex items-start gap-3 min-w-0 flex-1">
            <button
              type="button"
              onClick={() => {
                setActiveDetail(null);
                setSelectedEntryIds(new Set());
              }}
              className="fn-btn fn-btn-secondary px-3 shrink-0"
              aria-label="Back"
            >
              <ArrowLeft className="w-4 h-4" />
            </button>
            <div className="min-w-0">
              <div className="flex items-center gap-2.5">
                <h2 className="text-xl font-semibold m-0 truncate">
                  {activeDetail.vault.name}
                </h2>
                <span
                  className="px-2.5 py-0.5 rounded-md text-[12.5px] font-medium shrink-0"
                  style={{
                    backgroundColor: "var(--status-success-bg)",
                    color: "var(--status-success)",
                  }}
                >
                  {t.vaults.unlockedBadge}
                </span>
              </div>
              <p
                className="mt-0.5 mb-0 text-[13px] truncate max-w-xl"
                style={{ color: "var(--text-muted)" }}
                title={activeDetail.vault.path}
              >
                {activeDetail.vault.path}
              </p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2.5">
            <button
              type="button"
              onClick={() => {
                resetModalInputs();
                setModal({
                  kind: "change_password",
                  vault: activeDetail.vault,
                });
              }}
              className="fn-btn fn-btn-secondary"
            >
              <KeyRound className="w-4 h-4" />
              <span>{t.vaults.changePassword}</span>
            </button>

            <button
              type="button"
              onClick={() => handleLockVault(activeDetail.vault.id)}
              className="fn-btn fn-btn-primary"
            >
              <Lock className="w-4 h-4" />
              <span>{t.vaults.lock}</span>
            </button>
          </div>
        </header>
      )}

      {banner && (
        <div
          role="status"
          className="px-4 py-3 rounded-lg flex items-center gap-2.5 text-[14px] font-medium"
          style={{
            backgroundColor:
              banner.kind === "success"
                ? "var(--status-success-bg)"
                : "var(--status-danger-bg)",
            color:
              banner.kind === "success"
                ? "var(--status-success)"
                : "var(--status-danger)",
          }}
        >
          {banner.kind === "success" ? (
            <CheckCircle2 className="w-4 h-4 shrink-0" />
          ) : (
            <AlertTriangle className="w-4 h-4 shrink-0" />
          )}
          <span>{banner.text}</span>
        </div>
      )}

      {/* Vault List View */}
      {!activeDetail ? (
        vaults.length === 0 ? (
          <section
            className="py-16 px-6 rounded-xl text-center flex flex-col items-center gap-3"
            style={{ backgroundColor: "var(--bg-surface)" }}
          >
            <Lock
              className="w-9 h-9"
              style={{ color: "var(--text-muted)" }}
              strokeWidth={1.75}
            />
            <h3 className="text-[16px] font-semibold m-0">
              {t.vaults.noVaultsTitle}
            </h3>
            <p
              className="max-w-md m-0 text-[14px]"
              style={{ color: "var(--text-muted)" }}
            >
              {t.vaults.noVaultsBody}
            </p>
          </section>
        ) : (
          <section className="fn-vault-grid">
            {vaults.map((vault) => (
              <div
                key={vault.id}
                className="p-5 rounded-xl flex flex-col justify-between gap-4 min-w-0 overflow-hidden"
                style={{ backgroundColor: "var(--bg-surface)" }}
              >
                <div className="flex items-start justify-between gap-3 min-w-0">
                  <div className="min-w-0 flex-1">
                    <h3 className="text-[16px] font-semibold m-0 truncate">
                      {vault.name}
                    </h3>
                    <div
                      className="mt-1 text-[13px] truncate"
                      style={{ color: "var(--text-muted)" }}
                      title={vault.path}
                    >
                      {vault.path}
                    </div>
                  </div>

                  <span
                    className="px-2.5 py-0.5 rounded-md text-[12.5px] font-medium shrink-0"
                    style={{
                      backgroundColor: vault.unlocked
                        ? "var(--status-success-bg)"
                        : "var(--bg-app)",
                      color: vault.unlocked
                        ? "var(--status-success)"
                        : "var(--text-secondary)",
                      border: vault.unlocked
                        ? "1px solid transparent"
                        : "1px solid var(--border-color)",
                    }}
                  >
                    {vault.unlocked
                      ? t.vaults.unlockedBadge
                      : t.vaults.lockedBadge}
                  </span>
                </div>

                <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
                  <div
                    style={{
                      display: "flex",
                      flexWrap: "wrap",
                      alignItems: "center",
                      gap: "8px",
                    }}
                  >
                    {vault.unlocked ? (
                      <>
                        <button
                          type="button"
                          onClick={() => handleEnterUnlockedVault(vault)}
                          className="fn-btn fn-btn-primary"
                        >
                          <LockOpen className="w-4 h-4" />
                          <span>{t.vaults.openFile}</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => handleLockVault(vault.id)}
                          className="fn-btn fn-btn-secondary"
                        >
                          <Lock className="w-4 h-4" />
                          <span>{t.vaults.lock}</span>
                        </button>
                      </>
                    ) : (
                      <>
                        <button
                          type="button"
                          disabled={vault.missingOnDisk}
                          onClick={() => {
                            resetModalInputs();
                            setModal({ kind: "unlock", vault });
                          }}
                          className="fn-btn fn-btn-primary"
                        >
                          <LockOpen className="w-4 h-4" />
                          <span>{t.vaults.unlock}</span>
                        </button>
                        <button
                          type="button"
                          disabled={vault.missingOnDisk}
                          onClick={() => {
                            resetModalInputs();
                            setModal({ kind: "recover", vault });
                          }}
                          className="fn-btn fn-btn-secondary"
                        >
                          <KeyRound className="w-4 h-4" />
                          <span>{t.vaults.recoverAccess}</span>
                        </button>
                      </>
                    )}
                  </div>

                  {/* Password-Protected Vault Unlink / Permanent Deletion Modal Trigger */}
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => {
                      resetModalInputs();
                      setModal({
                        kind: "manage_remove",
                        vault,
                        verifiedPassword: vault.missingOnDisk ? "" : null,
                      });
                    }}
                    className="fn-btn fn-btn-ghost px-2.5 shrink-0"
                    title={t.vaults.removeFromList}
                    aria-label={t.vaults.removeFromList}
                  >
                    <Trash2 className="w-4 h-4" />
                  </button>
                </div>
              </div>
            ))}
          </section>
        )
      ) : (
        /* Unlocked Vault Workspace */
        <>
          <section
            className="p-4 rounded-xl flex flex-wrap items-center justify-between gap-3"
            style={{
              backgroundColor: dragActive
                ? "var(--accent-soft)"
                : "var(--bg-surface)",
            }}
          >
            <div className="flex flex-wrap items-center gap-2.5">
              <button
                type="button"
                onClick={handleAddFilesClick}
                disabled={busy}
                className="fn-btn fn-btn-primary"
              >
                <FilePlus2 className="w-4 h-4" />
                <span>{t.vaults.addFiles}</span>
              </button>

              <button
                type="button"
                onClick={handleAddFolderClick}
                disabled={busy}
                className="fn-btn fn-btn-secondary"
              >
                <FolderPlus className="w-4 h-4" />
                <span>{t.vaults.addFolder}</span>
              </button>

              <button
                type="button"
                onClick={() =>
                  handleExportEntries(Array.from(selectedEntryIds))
                }
                disabled={busy || activeDetail.entries.length === 0}
                className="fn-btn fn-btn-secondary tabular-nums"
              >
                <Download className="w-4 h-4" />
                <span>
                  {t.vaults.exportSelectedCount(selectedEntryIds.size)}
                </span>
              </button>
            </div>

            <label className="inline-flex items-center gap-2 cursor-pointer text-[13.5px]">
              <input
                type="checkbox"
                checked={deleteSourceAfterLock}
                onChange={(e) => setDeleteSourceAfterLock(e.target.checked)}
                className="w-4 h-4 rounded accent-[var(--accent)]"
              />
              <span style={{ color: "var(--text-secondary)" }}>
                {t.vaults.deleteOriginalAfterLock}
              </span>
            </label>
          </section>

          <section
            className="rounded-xl overflow-hidden flex flex-col"
            style={{ backgroundColor: "var(--bg-surface)" }}
          >
            {activeDetail.entries.length === 0 ? (
              <div
                className="py-16 px-6 text-center text-[14.5px]"
                style={{ color: "var(--text-muted)" }}
              >
                <div>{t.vaults.emptyVault}</div>
                <div className="mt-1 text-[13px]">{t.vaults.dropFilesHint}</div>
              </div>
            ) : (
              <>
                <div
                  className="px-4 py-2.5 text-[12.5px] border-b"
                  style={{
                    borderColor: "var(--border-color)",
                    color: "var(--text-muted)",
                  }}
                >
                  {t.vaults.doubleClickHint}
                </div>
                <div className="overflow-x-auto max-h-[380px] overflow-y-auto">
                  <table className="w-full border-collapse text-left text-[14px]">
                    <thead>
                      <tr
                        className="border-b text-[13px]"
                        style={{
                          borderColor: "var(--border-color)",
                          color: "var(--text-muted)",
                          backgroundColor: "var(--bg-elevated)",
                        }}
                      >
                        <th className="py-2.5 px-3.5 w-10">
                          <input
                            type="checkbox"
                            aria-label={t.common.selectAll}
                            checked={
                              selectedEntryIds.size ===
                                activeDetail.entries.length &&
                              activeDetail.entries.length > 0
                            }
                            onChange={(e) => {
                              if (e.target.checked) {
                                setSelectedEntryIds(
                                  new Set(
                                    activeDetail.entries.map((x) => x.id)
                                  )
                                );
                              } else {
                                setSelectedEntryIds(new Set());
                              }
                            }}
                            className="w-4 h-4 rounded accent-[var(--accent)] cursor-pointer"
                          />
                        </th>
                        <th className="py-2.5 px-3 font-medium">
                          {t.vaults.colName}
                        </th>
                        <th className="py-2.5 px-3 font-medium whitespace-nowrap">
                          {t.vaults.colSize}
                        </th>
                        <th className="py-2.5 px-3 font-medium whitespace-nowrap hidden min-[900px]:table-cell">
                          {t.vaults.colAdded}
                        </th>
                        <th className="py-2.5 px-3.5 font-medium text-right whitespace-nowrap">
                          {t.vaults.colActions}
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {activeDetail.entries.map((entry) => {
                        const inAppPreview = canUseZeroTempInAppPreview(entry);
                        return (
                          <tr
                            key={entry.id}
                            onDoubleClick={() => void handleOpenEntry(entry)}
                            className="border-b last:border-b-0 cursor-pointer"
                            style={{ borderColor: "var(--border-color)" }}
                          >
                            <td
                              className="py-2.5 px-3.5"
                              onClick={(e) => e.stopPropagation()}
                              onDoubleClick={(e) => e.stopPropagation()}
                            >
                              <input
                                type="checkbox"
                                checked={selectedEntryIds.has(entry.id)}
                                onChange={() => toggleSelectEntry(entry.id)}
                                aria-label={entry.originalName}
                                className="w-4 h-4 rounded accent-[var(--accent)] cursor-pointer"
                              />
                            </td>
                            <td
                              className="py-2.5 px-3 font-medium min-w-0 max-w-[175px] sm:max-w-[230px] lg:max-w-[340px] truncate"
                              title={entry.originalName}
                            >
                              {entry.originalName}
                            </td>
                            <td
                              className="py-2.5 px-3 whitespace-nowrap tabular-nums"
                              style={{ color: "var(--text-secondary)" }}
                            >
                              {formatBytes(entry.sizeBytes)}
                            </td>
                            <td
                              className="py-2.5 px-3 whitespace-nowrap tabular-nums hidden min-[900px]:table-cell"
                              style={{ color: "var(--text-muted)" }}
                            >
                              {formatDateShort(entry.addedAt)}
                            </td>
                            <td
                              className="py-2 px-3.5 text-right whitespace-nowrap"
                              onDoubleClick={(e) => e.stopPropagation()}
                            >
                              <div className="inline-flex items-center gap-1.5">
                                <button
                                  type="button"
                                  disabled={busy}
                                  onClick={() => void handleOpenEntry(entry)}
                                  className="fn-btn fn-btn-secondary min-h-[34px] px-2.5 text-[13px] shrink-0 whitespace-nowrap"
                                >
                                  {inAppPreview ? (
                                    <Eye className="w-3.5 h-3.5 shrink-0" />
                                  ) : (
                                    <ExternalLink className="w-3.5 h-3.5 shrink-0" />
                                  )}
                                  <span>{t.vaults.openFile}</span>
                                </button>
                                <button
                                  type="button"
                                  disabled={busy}
                                  onClick={() =>
                                    void handleExportEntries([entry.id])
                                  }
                                  title={t.vaults.exportFile}
                                  className="fn-btn fn-btn-secondary min-h-[34px] px-2.5 text-[13px] shrink-0 whitespace-nowrap"
                                >
                                  <Download className="w-3.5 h-3.5 shrink-0" />
                                  <span>{t.vaults.rowExportShort}</span>
                                </button>
                                <button
                                  type="button"
                                  disabled={busy}
                                  onClick={() => {
                                    setModalError(null);
                                    setModal({
                                      kind: "confirm_delete_entry",
                                      entry,
                                    });
                                  }}
                                  className="fn-btn fn-btn-ghost min-h-[34px] px-2 shrink-0 whitespace-nowrap"
                                  title={t.vaults.deleteFile}
                                  aria-label={t.vaults.deleteFile}
                                >
                                  <Trash2 className="w-4 h-4 shrink-0" />
                                </button>
                              </div>
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              </>
            )}
          </section>
        </>
      )}

      {/* Viewport-Portaled Modals (never clipped by .fn-view-enter transform) */}
      {renderModalPortal()}

      {/* Zero-Temp In-App Preview Modal */}
      {previewEntry && activeDetail && (
        <VaultPreviewModal
          vaultId={activeDetail.vault.id}
          entry={previewEntry}
          onClose={() => setPreviewEntry(null)}
          t={t}
        />
      )}
    </div>
  );
}
