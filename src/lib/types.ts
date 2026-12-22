export type Language = "en" | "id";
export type ThemeMode = "dark" | "light";
export type NavSection = "organize" | "rename" | "vaults" | "settings";

export interface KnownVaultRef {
  id: string;
  name: string;
  path: string;
  lastOpenedAt: string | null;
}

export interface AppStateConfig {
  language: Language;
  theme: ThemeMode;
  accentColor: string;
  autoLockMinutes: number;
  knownVaults: KnownVaultRef[];
}

export interface PreferencesUpdate {
  language?: Language;
  theme?: ThemeMode;
  accentColor?: string;
  autoLockMinutes?: number;
}

/* Milestone 2 — Organize, Rename & Persistent Undo */
export type BatchKind = "organize" | "rename";

export interface BatchSummary {
  id: string;
  kind: BatchKind;
  createdAt: string;
  targetDir: string;
  moveCount: number;
}

export interface UndoAvailability {
  lastOrganize: BatchSummary | null;
  lastRename: BatchSummary | null;
}

export interface UndoOutcome {
  batchId: string;
  kind: BatchKind;
  restoredFiles: number;
  cleanedFolders: number;
}

export type OrganizeMode = "by_type" | "by_date" | "direct";
export type ConflictStrategy = "rename" | "skip";
export type OrganizeItemStatus = "ready" | "auto_renamed" | "skipped_conflict";

export type OrganizeSource =
  | { kind: "folder"; folderPath: string }
  | { kind: "files"; filePaths: string[] };

export interface OrganizeRequest {
  source?: OrganizeSource;
  folderPath?: string;
  destinationFolder?: string;
  mode: OrganizeMode;
  includeSubfolders: boolean;
  conflictStrategy: ConflictStrategy;
  selectedPaths?: string[];
}

export interface OrganizePreviewItem {
  sourcePath: string;
  relativeBefore: string;
  destinationPath: string | null;
  relativeAfter: string;
  category: string;
  conflict: boolean;
  status: OrganizeItemStatus;
}

export interface OrganizePreview {
  targetFolder: string;
  sourceFolder: string | null;
  isFolderSource: boolean;
  hasDirectoryInputs: boolean;
  scannedFileCount: number;
  items: OrganizePreviewItem[];
  plannedMoveCount: number;
  conflictCount: number;
  skippedProtectedCount: number;
}

export interface OrganizeApplyResult {
  batchId: string;
  movedCount: number;
  createdFolderCount: number;
}

export type RenameSource =
  | { kind: "folder"; folderPath: string }
  | { kind: "files"; filePaths: string[] };

export type RenameMode = "new_name" | "find_replace" | "add_clean";
export type CaseMode = "keep" | "lower" | "upper" | "title";
export type SpaceMode = "keep" | "underscore" | "hyphen";
export type NumberPlacement = "prefix" | "suffix";
export type RenameItemStatus =
  | "unchanged"
  | "ready"
  | "skipped"
  | "conflict"
  | "invalid";

export interface RenameRules {
  replaceEntireName: boolean;
  newBaseName: string;
  findText: string;
  replaceText: string;
  caseSensitive: boolean;
  prefix: string;
  suffix: string;
  numberingEnabled: boolean;
  numberStart: number;
  numberPadding: number;
  numberPlacement: NumberPlacement;
  numberSeparator: string;
  caseMode: CaseMode;
  spaceMode: SpaceMode;
  preserveExtension: boolean;
  autoResolveConflicts: boolean;
}

export interface RenameRequest {
  source: RenameSource;
  includeSubfolders?: boolean;
  rules: RenameRules;
  selectedPaths?: string[];
}

export interface RenamePreviewItem {
  sourcePath: string;
  relativePath: string;
  originalName: string;
  newName: string;
  status: RenameItemStatus;
  error: string | null;
}

export interface RenamePreview {
  isFolderSource: boolean;
  hasDirectoryInputs: boolean;
  sourceFolder: string | null;
  items: RenamePreviewItem[];
  changedCount: number;
  skippedCount: number;
  conflictCount: number;
  invalidCount: number;
  canApply: boolean;
}

export interface RenameApplyResult {
  batchId: string;
  renamedCount: number;
}

/* Milestone 3 — Portable Multi-Vault Locker */
export interface VaultSummary {
  id: string;
  name: string;
  path: string;
  unlocked: boolean;
  missingOnDisk: boolean;
  lastOpenedAt: string | null;
}

export interface VaultEntry {
  id: string;
  originalName: string;
  sizeBytes: number;
  mimeType: string;
  addedAt: string;
  modifiedAt: string;
}

export interface VaultCreateResponse {
  vault: VaultSummary;
  recoveryKey: string;
}

export interface VaultDetail {
  vault: VaultSummary;
  entries: VaultEntry[];
}
