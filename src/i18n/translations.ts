import type { Language } from "../lib/types";

export interface TranslationSchema {
  nav: {
    organize: string;
    rename: string;
    vaults: string;
    settings: string;
  };
  common: {
    apply: string;
    undo: string;
    cancel: string;
    close: string;
    copy: string;
    copied: string;
    reset: string;
    verify: string;
    deletePermanently: string;
    browseFolder: string;
    browseFiles: string;
    selectAll: string;
    clearSelection: string;
    selectedOfTotal: (selected: number, total: number) => string;
    clear: string;
    refresh: string;
    loading: string;
    before: string;
    after: string;
    status: string;
    filesCount: (count: number) => string;
  };
  organize: {
    title: string;
    subtitle: string;
    sourceLabel: string;
    selectFiles: string;
    selectFolder: string;
    noFolderSelected: string;
    dropHint: string;
    selectedFilesSummary: (count: number, folderName?: string) => string;
    expandedDropSummary: (scannedCount: number, inputCount: number) => string;
    destinationLabel: string;
    destinationSameAsSource: string;
    chooseDestination: string;
    resetDestination: string;
    modeLabel: string;
    modeByType: string;
    modeByDate: string;
    modeDirect: string;
    directModeNeedsDestHint: string;
    includeSubfolders: string;
    conflictLabel: string;
    conflictRename: string;
    conflictSkip: string;
    previewHeading: string;
    filterAll: string;
    categoryLabels: Record<string, string>;
    emptyPreview: string;
    alreadyClean: string;
    plannedMoves: (count: number) => string;
    conflictsFound: (count: number) => string;
    skippedProtected: (count: number) => string;
    colFile: string;
    colDestination: string;
    colNote: string;
    noteReady: string;
    noteAutoRenamed: string;
    noteSkippedConflict: string;
    applyButton: string;
    applyButtonCount: (count: number) => string;
    undoButton: string;
    appliedSuccess: (count: number) => string;
    undoSuccess: (count: number) => string;
  };
  rename: {
    title: string;
    subtitle: string;
    pickFolder: string;
    pickFiles: string;
    dropHint: string;
    includeSubfolders: string;
    expandedDropSummary: (scannedCount: number, inputCount: number) => string;
    noFilesSelected: string;
    emptyFolderNoDirectFiles: string;
    emptyFolderEvenWithSubfolders: string;
    preserveExtension: string;
    autoResolveConflicts: string;
    rulesHeading: string;
    resetRules: string;
    tabNewName: string;
    tabFindReplace: string;
    tabAddClean: string;
    tabNewNameDesc: string;
    tabFindReplaceDesc: string;
    tabAddCleanDesc: string;
    newBaseNameLabel: string;
    newBaseNamePlaceholder: string;
    newNameAutoNumberHint: string;
    findReplaceTitle: string;
    findLabel: string;
    replaceLabel: string;
    findPlaceholder: string;
    replacePlaceholder: string;
    caseSensitive: string;
    prefixSuffixTitle: string;
    prefixLabel: string;
    suffixLabel: string;
    prefixPlaceholder: string;
    suffixPlaceholder: string;
    insertDateButton: string;
    dateTokenHint: string;
    numberingTitle: string;
    enableNumbering: string;
    startAt: string;
    digitsWidth: string;
    digits1: string;
    digits2: string;
    digits3: string;
    digits4: string;
    placementLabel: string;
    placeAtStart: string;
    placeAtEnd: string;
    separator: string;
    sepUnderscore: string;
    sepHyphen: string;
    sepSpace: string;
    sepNone: string;
    caseCleanupTitle: string;
    caseLabel: string;
    spaceLabel: string;
    caseKeep: string;
    caseLower: string;
    caseUpper: string;
    caseTitle: string;
    spacesKeep: string;
    spacesUnderscore: string;
    spacesHyphen: string;
    previewHeading: string;
    colOriginal: string;
    colNewName: string;
    changedCount: (count: number) => string;
    skippedCountBadge: (count: number) => string;
    conflictWarning: (count: number) => string;
    statusUnchanged: string;
    statusReady: string;
    statusSkippedEmpty: string;
    statusConflict: string;
    statusInvalid: string;
    applyButton: string;
    applyButtonCount: (count: number) => string;
    undoButton: string;
    appliedSuccess: (count: number) => string;
    undoSuccess: (count: number) => string;
  };
  vaults: {
    title: string;
    subtitle: string;
    createVault: string;
    openExistingVault: string;
    noVaultsTitle: string;
    noVaultsBody: string;
    lockedBadge: string;
    unlockedBadge: string;
    unlock: string;
    lock: string;
    recoverAccess: string;
    changePassword: string;
    removeFromList: string;
    manageRemoveTitle: string;
    manageRemoveVerifyBody: string;
    verifyPasswordButton: string;
    manageRemoveChooseBody: string;
    removeFromListChoice: string;
    removeFromListDesc: string;
    deleteVaultDiskChoice: string;
    deleteVaultDiskDesc: string;
    missingVaultRemoveBody: string;
    vaultRemovedFromListSuccess: string;
    vaultDeletedFromDiskSuccess: string;
    vaultNameLabel: string;
    vaultNamePlaceholder: string;
    vaultLocationLabel: string;
    chooseLocation: string;
    passwordLabel: string;
    passwordPlaceholder: string;
    confirmPasswordLabel: string;
    newPasswordLabel: string;
    currentPasswordLabel: string;
    recoveryKeyTitle: string;
    recoveryKeySubtitle: string;
    recoveryDailyTitle: string;
    recoveryDailyBody: string;
    recoverySpareTitle: string;
    recoverySpareBody: string;
    saveRecoveryTxt: string;
    savedRecoveryTxt: string;
    recoveryTxtContent: (
      vaultName: string,
      recoveryKey: string,
      createdDate: string
    ) => string;
    recoveryKeyConfirm: string;
    recoveryKeyContinue: string;
    recoveryKeyInputLabel: string;
    recoveryKeyPlaceholder: string;
    addFiles: string;
    addFolder: string;
    dropFilesHint: string;
    doubleClickHint: string;
    deleteOriginalAfterLock: string;
    openFile: string;
    exportSelected: string;
    exportSelectedCount: (count: number) => string;
    exportFile: string;
    rowExportShort: string;
    previewFile: string;
    deleteFile: string;
    confirmDeleteFileTitle: string;
    confirmDeleteFileBody: (fileName: string) => string;
    emptyVault: string;
    colName: string;
    colSize: string;
    colAdded: string;
    colActions: string;
    previewModalTitle: string;
    previewUnsupported: string;
    autoLockedNotice: string;
    filesAddedSuccess: (count: number) => string;
    filesExportedSuccess: (count: number) => string;
    fileDeletedSuccess: string;
    passwordChangedSuccess: string;
    passwordMismatch: string;
    passwordTooShort: string;
    errInvalidCredentials: string;
    errVaultLocked: string;
    errNotAVault: string;
    errSaveKeyOutsideVault: string;
  };
  settings: {
    title: string;
    subtitle: string;
    languageSection: string;
    languageDesc: string;
    langEnglish: string;
    langIndonesian: string;
    appearanceSection: string;
    appearanceDesc: string;
    themeDark: string;
    themeLight: string;
    accentLabel: string;
    customColor: string;
    accentNames: Record<string, string>;
    securitySection: string;
    autoLockLabel: string;
    autoLockDesc: string;
    minutesOption: (mins: number) => string;
    privacySection: string;
    privacyBody: string;
  };
}

export const translations: Record<Language, TranslationSchema> = {
  en: {
    nav: {
      organize: "Organize",
      rename: "Rename",
      vaults: "Vaults",
      settings: "Settings",
    },
    common: {
      apply: "Apply",
      undo: "Undo",
      cancel: "Cancel",
      close: "Close",
      copy: "Copy",
      copied: "Copied",
      reset: "Reset",
      verify: "Verify",
      deletePermanently: "Delete Permanently",
      browseFolder: "Select Folder",
      browseFiles: "Select Files",
      selectAll: "Select All",
      clearSelection: "Clear Selection",
      selectedOfTotal: (selected, total) => `${selected} of ${total} selected`,
      clear: "Clear",
      refresh: "Refresh",
      loading: "Working...",
      before: "Before",
      after: "After",
      status: "Status",
      filesCount: (count) => `${count} ${count === 1 ? "file" : "files"}`,
    },
    organize: {
      title: "Smart Folder Organizer",
      subtitle:
        "Group cluttered files into tidy folders with a full preview before anything moves.",
      sourceLabel: "Source Files or Folder",
      selectFiles: "Select Files",
      selectFolder: "Select Folder",
      noFolderSelected:
        "Select specific files or a folder, or drag and drop them here.",
      dropHint: "Drop files or a folder anywhere in this panel",
      selectedFilesSummary: (count, folderName) =>
        folderName
          ? `${count} ${count === 1 ? "file" : "files"} selected in ${folderName}`
          : `${count} ${count === 1 ? "file" : "files"} selected`,
      expandedDropSummary: (scannedCount, inputCount) =>
        `${scannedCount} ${scannedCount === 1 ? "file" : "files"} found across ${inputCount} selected items`,
      destinationLabel: "Destination Folder",
      destinationSameAsSource: "Same as source folder",
      chooseDestination: "Choose Destination",
      resetDestination: "Reset",
      modeLabel: "Group Files By",
      modeByType: "File Type (Images, Documents, Videos...)",
      modeByDate: "Modified Date (YYYY-MM)",
      modeDirect: "Direct to Destination Folder (No Subfolders)",
      directModeNeedsDestHint:
        "Pick a Destination Folder above to move files directly without creating subfolders, or check \"Include files inside subfolders\" to flatten nested files into this folder.",
      includeSubfolders: "Include files inside subfolders",
      conflictLabel: "If a file name already exists",
      conflictRename: "Keep both by adding (1)",
      conflictSkip: "Skip conflicting file",
      previewHeading: "Live Preview (Before → After)",
      filterAll: "All",
      categoryLabels: {
        Documents: "Documents",
        Images: "Images",
        Videos: "Videos",
        Audio: "Audio",
        Archives: "Archives",
        Installers: "Installers",
        Others: "Others",
      },
      emptyPreview:
        "Select files or a folder to preview how they will be organized.",
      alreadyClean:
        "Everything selected is already tidy. No files need to move.",
      plannedMoves: (count) =>
        `${count} planned ${count === 1 ? "move" : "moves"}`,
      conflictsFound: (count) =>
        `${count} name ${count === 1 ? "conflict" : "conflicts"}`,
      skippedProtected: (count) =>
        `${count} protected ${count === 1 ? "item" : "items"} skipped`,
      colFile: "Before (Current File)",
      colDestination: "After (New Folder & Name)",
      colNote: "Status",
      noteReady: "Ready",
      noteAutoRenamed: "Renamed to avoid overwrite",
      noteSkippedConflict: "Skipped (already exists)",
      applyButton: "Organize Files",
      applyButtonCount: (count) =>
        count > 0
          ? `Organize ${count} ${count === 1 ? "File" : "Files"}`
          : "Organize Files",
      undoButton: "Undo Last Organize",
      appliedSuccess: (count) =>
        `Organized ${count} ${count === 1 ? "file" : "files"} cleanly.`,
      undoSuccess: (count) =>
        `Restored ${count} ${count === 1 ? "file" : "files"} to original locations.`,
    },
    rename: {
      title: "Batch File Renamer",
      subtitle:
        "Pick a simple mode below to rename one or many files safely while keeping file extensions intact.",
      pickFolder: "Select Folder",
      pickFiles: "Select Files",
      dropHint: "Or drag and drop files or a folder here",
      includeSubfolders: "Include files in subfolders",
      expandedDropSummary: (scannedCount, inputCount) =>
        `${scannedCount} ${scannedCount === 1 ? "file" : "files"} found across ${inputCount} selected items`,
      noFilesSelected:
        "Select specific files or a folder to preview new names.",
      emptyFolderNoDirectFiles:
        "No files found directly in this folder. Enable \"Include files in subfolders\" or choose another folder.",
      emptyFolderEvenWithSubfolders:
        "No renameable files found in this folder or its subfolders.",
      preserveExtension: "Protect file extensions (.pdf, .jpg, .docx)",
      autoResolveConflicts: "Number duplicate names automatically",
      rulesHeading: "Rename Mode",
      resetRules: "Reset",
      tabNewName: "New Name",
      tabFindReplace: "Find & Replace",
      tabAddClean: "Add Text & Clean Up",
      tabNewNameDesc:
        "Replaces the entire file name with a brand-new name (automatically numbered when multiple files are selected).",
      tabFindReplaceDesc:
        "Finds specific words or characters inside existing file names and replaces or removes them.",
      tabAddCleanDesc:
        "Keeps original file names intact while adding a prefix/suffix or cleaning up letter case and spaces.",
      newBaseNameLabel: "New File Name",
      newBaseNamePlaceholder: "e.g. Vacation or Sanim",
      newNameAutoNumberHint:
        "1 selected file becomes Name.ext • Multiple files automatically become Name_001.ext, Name_002.ext",
      findReplaceTitle: "Find & Replace",
      findLabel: "Find text",
      replaceLabel: "Replace with",
      findPlaceholder: "Text to find...",
      replacePlaceholder: "Replacement text (leave blank to remove)...",
      caseSensitive: "Match exact letter case",
      prefixSuffixTitle: "Add Prefix or Suffix",
      prefixLabel: "Prefix (at start)",
      suffixLabel: "Suffix (at end)",
      prefixPlaceholder: "e.g. {date}_",
      suffixPlaceholder: "e.g. _final",
      insertDateButton: "+ Date",
      dateTokenHint:
        "Click + Date to insert each file's modified date (YYYY-MM-DD) automatically.",
      numberingTitle: "Auto Numbering",
      enableNumbering: "Add sequence numbers",
      startAt: "Start number",
      digitsWidth: "Number format",
      digits1: "1 digit (1, 2)",
      digits2: "2 digits (01, 02)",
      digits3: "3 digits (001, 002)",
      digits4: "4 digits (0001, 0002)",
      placementLabel: "Position",
      placeAtStart: "At start",
      placeAtEnd: "At end",
      separator: "Separator",
      sepUnderscore: "Underscore (_)",
      sepHyphen: "Hyphen (-)",
      sepSpace: "Space",
      sepNone: "None",
      caseCleanupTitle: "Letter Case & Space Cleanup",
      caseLabel: "Letter Case",
      spaceLabel: "Space Cleanup",
      caseKeep: "Keep original case",
      caseLower: "lowercase",
      caseUpper: "UPPERCASE",
      caseTitle: "Title Case",
      spacesKeep: "Keep spaces",
      spacesUnderscore: "Replace spaces with _",
      spacesHyphen: "Replace spaces with -",
      previewHeading: "Live Preview (Original Name → New Name)",
      colOriginal: "Original Name",
      colNewName: "New Name",
      changedCount: (count) =>
        `${count} ${count === 1 ? "file" : "files"} will be renamed`,
      skippedCountBadge: (count) =>
        `${count} skipped (empty name)`,
      conflictWarning: (count) =>
        `${count} duplicate or invalid ${count === 1 ? "name" : "names"} — resolve before applying`,
      statusUnchanged: "Unchanged",
      statusReady: "Ready",
      statusSkippedEmpty: "Skipped (empty name)",
      statusConflict: "Duplicate name",
      statusInvalid: "Invalid name",
      applyButton: "Rename Files",
      applyButtonCount: (count) =>
        count > 0
          ? `Rename ${count} ${count === 1 ? "File" : "Files"}`
          : "Rename Files",
      undoButton: "Undo Last Rename",
      appliedSuccess: (count) =>
        `Renamed ${count} ${count === 1 ? "file" : "files"} safely.`,
      undoSuccess: (count) =>
        `Restored ${count} original file ${count === 1 ? "name" : "names"}.`,
    },
    vaults: {
      title: "Vaults",
      subtitle:
        "Lock sensitive files inside portable protected vaults stored anywhere on your computer or USB drive.",
      createVault: "Create Vault",
      openExistingVault: "Open Existing Vault",
      noVaultsTitle: "No vaults yet",
      noVaultsBody:
        "Create a new vault or open an existing vault folder from your computer or external drive.",
      lockedBadge: "Locked",
      unlockedBadge: "Unlocked",
      unlock: "Unlock",
      lock: "Lock",
      recoverAccess: "Use Recovery Key",
      changePassword: "Change Password",
      removeFromList: "Unlink or Delete Vault",
      manageRemoveTitle: "Unlink or Delete Vault",
      manageRemoveVerifyBody:
        "Enter this vault's Password or PIN to verify ownership before continuing.",
      verifyPasswordButton: "Verify Password",
      manageRemoveChooseBody:
        "Password verified. Choose what you would like to do with this vault:",
      removeFromListChoice: "Unlink from List (Keep Files Safe)",
      removeFromListDesc:
        "Removes this shortcut from FileNest only. Your encrypted vault folder stays untouched on disk and can be re-opened anytime.",
      deleteVaultDiskChoice: "Delete Vault & All Files Permanently",
      deleteVaultDiskDesc:
        "Permanently erases the vault folder and every encrypted file inside it from disk. This cannot be undone.",
      missingVaultRemoveBody:
        "This vault folder is no longer present at its recorded path on disk. Remove this shortcut from your FileNest list?",
      vaultRemovedFromListSuccess:
        "Vault unlinked from list (your encrypted vault folder remains safe on disk).",
      vaultDeletedFromDiskSuccess:
        "Vault and all encrypted files inside it were permanently deleted from disk.",
      vaultNameLabel: "Vault Name",
      vaultNamePlaceholder: "e.g. Personal, Taxes, Work",
      vaultLocationLabel: "Vault Folder Location",
      chooseLocation: "Choose Folder",
      passwordLabel: "Password or PIN",
      passwordPlaceholder: "Enter password or PIN",
      confirmPasswordLabel: "Confirm Password or PIN",
      newPasswordLabel: "New Password or PIN",
      currentPasswordLabel: "Current Password or PIN",
      recoveryKeyTitle: "Save Your Offline Recovery Key",
      recoveryKeySubtitle:
        "Your vault is ready! Before continuing, please save this one-time offline spare key.",
      recoveryDailyTitle: "Daily Unlocking: Use Your Password or PIN",
      recoveryDailyBody:
        "For everyday unlocking, you simply use the Password or PIN you just created—not this long code.",
      recoverySpareTitle: "Emergency Spare Key (100% Offline)",
      recoverySpareBody:
        "FileNest works 100% offline with no cloud account or email password reset. Keep this Recovery Key as your emergency spare key in case you ever forget your Password or PIN. It is shown only once.",
      saveRecoveryTxt: "Save as .txt",
      savedRecoveryTxt: "Saved as .txt",
      recoveryTxtContent: (vaultName, recoveryKey, createdDate) =>
        [
          "FileNest — Vault Recovery Key (Offline Spare Key)",
          "=================================================",
          `Vault Name   : ${vaultName}`,
          `Created Date : ${createdDate}`,
          "",
          "RECOVERY KEY :",
          recoveryKey,
          "",
          "IMPORTANT — HOW THIS WORKS:",
          "1. Daily Unlocking: Use your normal Password or PIN to open your vault every day.",
          "2. Offline Spare Key: FileNest runs 100% offline with no email password reset.",
          "   If you ever forget your Password or PIN, click 'Use Recovery Key' in FileNest",
          "   and paste the Recovery Key above to set a new password.",
          "3. Keep this file somewhere safe (such as a USB drive or safe backup folder).",
          "",
        ].join("\n"),
      recoveryKeyConfirm:
        "I have copied or saved this Recovery Key in a safe place.",
      recoveryKeyContinue: "Done, Open Vault",
      recoveryKeyInputLabel: "Recovery Key",
      recoveryKeyPlaceholder: "Enter your Recovery Key",
      addFiles: "Add Files",
      addFolder: "Add Folder",
      dropFilesHint:
        "Drop files or folders here to lock them inside this vault",
      doubleClickHint:
        "Tip: Click Open or double-click any row to view or open a file.",
      deleteOriginalAfterLock:
        "Delete original source file after locking completes",
      openFile: "Open",
      exportSelected: "Download / Export",
      exportSelectedCount: (count) =>
        count > 0 ? `Download / Export (${count})` : "Download / Export",
      exportFile: "Download / Export",
      rowExportShort: "Export",
      previewFile: "Preview",
      deleteFile: "Delete",
      confirmDeleteFileTitle: "Delete File Permanently?",
      confirmDeleteFileBody: (fileName) =>
        `Permanently delete "${fileName}" from this encrypted vault? This action cannot be undone.`,
      emptyVault:
        "This vault is empty. Click Add Files, Add Folder, or drop items here.",
      colName: "File Name",
      colSize: "Size",
      colAdded: "Date Added",
      colActions: "Actions",
      previewModalTitle: "In-App File Preview",
      previewUnsupported:
        "Preview is available for images, text documents, and PDFs. Use Open to launch in your default app.",
      autoLockedNotice: "Vaults were automatically locked due to inactivity.",
      filesAddedSuccess: (count) =>
        `Locked ${count} ${count === 1 ? "file" : "files"} into vault.`,
      filesExportedSuccess: (count) =>
        `Exported ${count} ${count === 1 ? "file" : "files"} to folder.`,
      fileDeletedSuccess: "File permanently deleted from vault.",
      passwordChangedSuccess: "Vault password updated.",
      passwordMismatch: "Passwords do not match.",
      passwordTooShort: "Please enter at least 4 characters.",
      errInvalidCredentials: "Incorrect password or Recovery Key.",
      errVaultLocked: "Vault is locked. Please unlock it first.",
      errNotAVault: "Selected folder does not contain a valid FileNest vault.",
      errSaveKeyOutsideVault:
        "Please save your Recovery Key outside the vault folder (for example in Documents or on a USB drive).",
    },
    settings: {
      title: "Settings",
      subtitle: "Customize language, appearance, and vault auto-lock behavior.",
      languageSection: "Language",
      languageDesc: "Switch interface labels immediately without restarting.",
      langEnglish: "English",
      langIndonesian: "Bahasa Indonesia",
      appearanceSection: "Appearance",
      appearanceDesc: "Choose light or dark surfaces and an accent color.",
      themeDark: "Dark",
      themeLight: "Light",
      accentLabel: "Accent Color",
      customColor: "Custom Color",
      accentNames: {
        blue: "Blue",
        emerald: "Emerald",
        amber: "Amber",
        rose: "Rose",
        violet: "Violet",
        slate: "Slate",
      },
      securitySection: "Vault Protection",
      autoLockLabel: "Auto-Lock Inactive Vaults",
      autoLockDesc:
        "Automatically lock open vaults after FileNest stays idle for this duration.",
      minutesOption: (mins) => `${mins} ${mins === 1 ? "minute" : "minutes"}`,
      privacySection: "100% Local Operation",
      privacyBody:
        "FileNest runs entirely on your device with zero cloud accounts, zero background connections, and zero tracking.",
    },
  },
  id: {
    nav: {
      organize: "Rapikan",
      rename: "Ganti Nama",
      vaults: "Brankas",
      settings: "Pengaturan",
    },
    common: {
      apply: "Terapkan",
      undo: "Urungkan",
      cancel: "Batal",
      close: "Tutup",
      copy: "Salin",
      copied: "Tersalin",
      reset: "Atur Ulang",
      verify: "Verifikasi",
      deletePermanently: "Hapus Permanen",
      browseFolder: "Pilih Folder",
      browseFiles: "Pilih File Tertentu",
      selectAll: "Pilih Semua",
      clearSelection: "Hapus Pilihan",
      selectedOfTotal: (selected, total) => `${selected} dari ${total} dipilih`,
      clear: "Bersihkan",
      refresh: "Muat Ulang",
      loading: "Memproses...",
      before: "Sebelum",
      after: "Sesudah",
      status: "Status",
      filesCount: (count) => `${count} file`,
    },
    organize: {
      title: "Perapi Folder Pintar",
      subtitle:
        "Kelompokkan file yang berantakan ke folder rapi dengan pratinjau lengkap sebelum dipindahkan.",
      sourceLabel: "Sumber File atau Folder",
      selectFiles: "Pilih File Tertentu",
      selectFolder: "Pilih Folder",
      noFolderSelected:
        "Pilih file tertentu atau folder, atau tarik dan lepas ke area ini.",
      dropHint: "Tarik dan lepas file atau folder di area ini",
      selectedFilesSummary: (count, folderName) =>
        folderName
          ? `${count} file dipilih di ${folderName}`
          : `${count} file dipilih`,
      expandedDropSummary: (scannedCount, inputCount) =>
        `${scannedCount} file ditemukan dari ${inputCount} item terpilih`,
      destinationLabel: "Folder Tujuan",
      destinationSameAsSource: "Sama dengan folder asal",
      chooseDestination: "Pilih Tujuan",
      resetDestination: "Atur Ulang",
      modeLabel: "Kelompokkan Berdasarkan",
      modeByType: "Jenis File (Gambar, Dokumen, Video...)",
      modeByDate: "Tanggal Diubah (YYYY-MM)",
      modeDirect: "Langsung ke Folder Tujuan (Tanpa Subfolder)",
      directModeNeedsDestHint:
        "Pilih Folder Tujuan di atas untuk memindahkan file langsung tanpa membuat subfolder, atau centang \"Sertakan file di dalam subfolder\" untuk meratakan file dari dalam subfolder.",
      includeSubfolders: "Sertakan file di dalam subfolder",
      conflictLabel: "Jika nama file sudah ada",
      conflictRename: "Simpan keduanya dengan tambahan (1)",
      conflictSkip: "Lewati file yang bentrok",
      previewHeading: "Pratinjau Langsung (Sebelum → Sesudah)",
      filterAll: "Semua",
      categoryLabels: {
        Documents: "Dokumen",
        Images: "Gambar",
        Videos: "Video",
        Audio: "Audio",
        Archives: "Arsip",
        Installers: "Aplikasi",
        Others: "Lainnya",
      },
      emptyPreview:
        "Pilih file atau folder untuk melihat rencana perapian file.",
      alreadyClean:
        "Semua file terpilih sudah rapi. Tidak ada yang perlu dipindahkan.",
      plannedMoves: (count) => `${count} rencana pemindahan`,
      conflictsFound: (count) => `${count} nama bentrok`,
      skippedProtected: (count) => `${count} item terlindungi dilewati`,
      colFile: "Sebelum (File Saat Ini)",
      colDestination: "Sesudah (Folder & Nama Baru)",
      colNote: "Status",
      noteReady: "Siap",
      noteAutoRenamed: "Diberi nomor agar tidak menimpa",
      noteSkippedConflict: "Dilewati (sudah ada)",
      applyButton: "Rapikan File",
      applyButtonCount: (count) =>
        count > 0 ? `Rapikan ${count} File` : "Rapikan File",
      undoButton: "Urungkan Perapian Terakhir",
      appliedSuccess: (count) => `Berhasil merapikan ${count} file.`,
      undoSuccess: (count) =>
        `Berhasil mengembalikan ${count} file ke posisi semula.`,
    },
    rename: {
      title: "Ganti Nama Massal",
      subtitle:
        "Pilih mode sederhana di bawah untuk mengganti satu atau banyak nama file sekaligus tanpa merusak ekstensi.",
      pickFolder: "Pilih Folder",
      pickFiles: "Pilih File Tertentu",
      dropHint: "Atau tarik dan lepas file atau folder ke sini",
      includeSubfolders: "Sertakan file di dalam subfolder",
      expandedDropSummary: (scannedCount, inputCount) =>
        `${scannedCount} file ditemukan dari ${inputCount} item terpilih`,
      noFilesSelected:
        "Pilih file tertentu atau folder untuk melihat pratinjau nama baru.",
      emptyFolderNoDirectFiles:
        "Tidak ada file langsung di dalam folder ini. Aktifkan \"Sertakan file di dalam subfolder\" atau pilih folder lain.",
      emptyFolderEvenWithSubfolders:
        "Tidak ditemukan file yang dapat diganti namanya di folder ini maupun subfoldernya.",
      preserveExtension: "Lindungi ekstensi file (.pdf, .jpg, .docx)",
      autoResolveConflicts: "Beri nomor otomatis jika nama ganda",
      rulesHeading: "Mode Ganti Nama",
      resetRules: "Atur Ulang",
      tabNewName: "Nama Baru",
      tabFindReplace: "Cari & Ganti",
      tabAddClean: "Tambah Teks & Rapikan",
      tabNewNameDesc:
        "Mengganti seluruh nama file dengan nama dasar baru (otomatis diberi nomor urut jika memilih lebih dari 1 file).",
      tabFindReplaceDesc:
        "Mencari kata atau karakter tertentu pada nama file lama lalu mengganti atau menghapusnya.",
      tabAddCleanDesc:
        "Mempertahankan nama asli file sambil menambah teks di awal/akhir atau merapikan huruf dan spasi.",
      newBaseNameLabel: "Nama File Baru",
      newBaseNamePlaceholder: "masukkan nama baru",
      newNameAutoNumberHint:
        "1 file terpilih menjadi Nama.ext • Lebih dari 1 file otomatis diberi nomor Nama_001.ext, Nama_002.ext",
      findReplaceTitle: "Cari & Ganti",
      findLabel: "Cari teks",
      replaceLabel: "Ganti dengan",
      findPlaceholder: "Teks yang dicari...",
      replacePlaceholder: "Teks pengganti (kosongkan untuk menghapus)...",
      caseSensitive: "Cocokkan huruf besar/kecil",
      prefixSuffixTitle: "Tambah Awalan atau Akhiran",
      prefixLabel: "Awalan (di awal)",
      suffixLabel: "Akhiran (di akhir)",
      prefixPlaceholder: "mis. {date}_",
      suffixPlaceholder: "mis. _final",
      insertDateButton: "+ Tanggal",
      dateTokenHint:
        "Klik + Tanggal untuk menyisipkan tanggal file (YYYY-MM-DD) secara otomatis.",
      numberingTitle: "Penomoran Otomatis",
      enableNumbering: "Tambahkan nomor urut",
      startAt: "Mulai nomor",
      digitsWidth: "Format nomor",
      digits1: "1 digit (1, 2)",
      digits2: "2 digit (01, 02)",
      digits3: "3 digit (001, 002)",
      digits4: "4 digit (0001, 0002)",
      placementLabel: "Posisi",
      placeAtStart: "Di awal",
      placeAtEnd: "Di akhir",
      separator: "Pemisah",
      sepUnderscore: "Garis bawah (_)",
      sepHyphen: "Tanda hubung (-)",
      sepSpace: "Spasi",
      sepNone: "Tanpa pemisah",
      caseCleanupTitle: "Huruf & Pembersih Spasi",
      caseLabel: "Huruf Besar / Kecil",
      spaceLabel: "Pembersih Spasi",
      caseKeep: "Pertahankan huruf asli",
      caseLower: "huruf kecil",
      caseUpper: "HURUF BESAR",
      caseTitle: "Huruf Judul",
      spacesKeep: "Biarkan spasi",
      spacesUnderscore: "Ubah spasi menjadi _",
      spacesHyphen: "Ubah spasi menjadi -",
      previewHeading: "Pratinjau Langsung (Nama Asli → Nama Baru)",
      colOriginal: "Nama Asli",
      colNewName: "Nama Baru",
      changedCount: (count) => `${count} file akan diganti namanya`,
      skippedCountBadge: (count) =>
        `${count} dilewati (nama kosong)`,
      conflictWarning: (count) =>
        `${count} nama ganda atau tidak valid — selesaikan sebelum menerapkan`,
      statusUnchanged: "Tetap",
      statusReady: "Siap",
      statusSkippedEmpty: "Dilewati (nama kosong)",
      statusConflict: "Nama ganda",
      statusInvalid: "Nama tidak valid",
      applyButton: "Ganti Nama File",
      applyButtonCount: (count) =>
        count > 0 ? `Ganti Nama ${count} File` : "Ganti Nama File",
      undoButton: "Urungkan Ganti Nama",
      appliedSuccess: (count) => `Berhasil mengganti nama ${count} file.`,
      undoSuccess: (count) => `Berhasil mengembalikan ${count} nama file asli.`,
    },
    vaults: {
      title: "Brankas",
      subtitle:
        "Simpan file penting di dalam brankas portabel terkunci di komputer atau flashdisk Anda.",
      createVault: "Buat Brankas",
      openExistingVault: "Buka Brankas yang Ada",
      noVaultsTitle: "Belum ada brankas",
      noVaultsBody:
        "Buat brankas baru atau buka folder brankas yang sudah ada dari komputer maupun drive eksternal.",
      lockedBadge: "Terkunci",
      unlockedBadge: "Terbuka",
      unlock: "Buka Kunci",
      lock: "Kunci",
      recoverAccess: "Gunakan Kunci Pemulihan",
      changePassword: "Ubah Kata Sandi",
      removeFromList: "Lepas atau Hapus Brankas",
      manageRemoveTitle: "Lepas atau Hapus Brankas",
      manageRemoveVerifyBody:
        "Masukkan Kata Sandi atau PIN brankas ini untuk verifikasi kepemilikan sebelum melanjutkan.",
      verifyPasswordButton: "Verifikasi Kata Sandi",
      manageRemoveChooseBody:
        "Kata sandi terverifikasi. Pilih tindakan yang ingin Anda lakukan:",
      removeFromListChoice: "Lepas dari Daftar (File Tetap Aman)",
      removeFromListDesc:
        "Hanya melepas pintasan dari tampilan FileNest. Folder brankas terenkripsi di komputer/flashdisk tetap utuh dan bisa dibuka lagi kapan saja.",
      deleteVaultDiskChoice: "Hapus Permanen Beserta Semua File",
      deleteVaultDiskDesc:
        "Menghapus permanen folder brankas beserta seluruh file terenkripsi di dalamnya dari penyimpanan. Tidak dapat dibatalkan.",
      missingVaultRemoveBody:
        "Folder brankas ini sudah tidak ditemukan di lokasi penyimpanan. Lepas pintasan ini dari daftar FileNest?",
      vaultRemovedFromListSuccess:
        "Pintasan brankas dilepas dari daftar (folder brankas terenkripsi tetap utuh dan aman di penyimpanan).",
      vaultDeletedFromDiskSuccess:
        "Brankas beserta seluruh file di dalamnya berhasil dihapus permanen dari penyimpanan.",
      vaultNameLabel: "Nama Brankas",
      vaultNamePlaceholder: "mis. Pribadi, Dokumen Kerja",
      vaultLocationLabel: "Lokasi Folder Brankas",
      chooseLocation: "Pilih Folder",
      passwordLabel: "Kata Sandi atau PIN",
      passwordPlaceholder: "Masukkan kata sandi atau PIN",
      confirmPasswordLabel: "Konfirmasi Kata Sandi atau PIN",
      newPasswordLabel: "Kata Sandi atau PIN Baru",
      currentPasswordLabel: "Kata Sandi atau PIN Saat Ini",
      recoveryKeyTitle: "Simpan Kunci Pemulihan Offline Anda",
      recoveryKeySubtitle:
        "Brankas Anda siap digunakan! Sebelum lanjut, simpan kunci cadangan offline satu kali ini.",
      recoveryDailyTitle: "Buka Kunci Sehari-hari: Gunakan Kata Sandi atau PIN",
      recoveryDailyBody:
        "Untuk penggunaan sehari-hari, Anda cukup memakai Kata Sandi atau PIN yang baru dibuat—bukan kode panjang ini.",
      recoverySpareTitle: "Kunci Cadangan Darurat (100% Offline)",
      recoverySpareBody:
        "FileNest bekerja 100% offline tanpa akun cloud atau fitur lupa kata sandi lewat email. Simpan Kunci Pemulihan ini sebagai kunci cadangan darurat jika suatu saat Anda lupa Kata Sandi atau PIN. Kode ini hanya ditampilkan satu kali.",
      saveRecoveryTxt: "Simpan ke .txt",
      savedRecoveryTxt: "Tersimpan (.txt)",
      recoveryTxtContent: (vaultName, recoveryKey, createdDate) =>
        [
          "FileNest — Kunci Pemulihan Brankas (Kunci Cadangan Offline)",
          "===========================================================",
          `Nama Brankas   : ${vaultName}`,
          `Tanggal Dibuat : ${createdDate}`,
          "",
          "KUNCI PEMULIHAN (RECOVERY KEY) :",
          recoveryKey,
          "",
          "PENTING — CARA MENGGUNAKAN KUNCI INI:",
          "1. Pemakaian Sehari-hari: Gunakan Kata Sandi atau PIN Anda seperti biasa.",
          "2. Kunci Cadangan Offline: FileNest berjalan 100% offline tanpa reset email.",
          "   Jika Anda lupa Kata Sandi atau PIN, klik 'Gunakan Kunci Pemulihan' di FileNest",
          "   lalu masukkan kode di atas untuk membuat kata sandi baru.",
          "3. Simpan file .txt ini di tempat aman (misalnya di flashdisk atau folder cadangan).",
          "",
        ].join("\n"),
      recoveryKeyConfirm:
        "Saya sudah menyalin atau menyimpan Kunci Pemulihan ini di tempat aman.",
      recoveryKeyContinue: "Selesai, Buka Brankas",
      recoveryKeyInputLabel: "Kunci Pemulihan",
      recoveryKeyPlaceholder: "Masukkan Kunci Pemulihan Anda",
      addFiles: "Tambah File",
      addFolder: "Tambah Folder",
      dropFilesHint:
        "Tarik file atau folder ke sini untuk menguncinya ke dalam brankas",
      doubleClickHint:
        "Tips: Klik Buka atau klik dua kali baris mana saja untuk membuka file.",
      deleteOriginalAfterLock:
        "Hapus file asli setelah berhasil dikunci ke brankas",
      openFile: "Buka",
      exportSelected: "Unduh / Keluarkan",
      exportSelectedCount: (count) =>
        count > 0 ? `Unduh / Keluarkan (${count})` : "Unduh / Keluarkan",
      exportFile: "Unduh / Keluarkan",
      rowExportShort: "Unduh",
      previewFile: "Pratinjau",
      deleteFile: "Hapus",
      confirmDeleteFileTitle: "Hapus File Secara Permanen?",
      confirmDeleteFileBody: (fileName) =>
        `Hapus permanen "${fileName}" dari brankas terenkripsi ini? Tindakan ini tidak dapat dibatalkan.`,
      emptyVault:
        "Brankas ini masih kosong. Klik Tambah File, Tambah Folder, atau tarik item ke sini.",
      colName: "Nama File",
      colSize: "Ukuran",
      colAdded: "Tanggal Masuk",
      colActions: "Tindakan",
      previewModalTitle: "Pratinjau File",
      previewUnsupported:
        "Pratinjau tersedia untuk gambar, dokumen teks, dan PDF. Klik Buka untuk membuka di aplikasi bawaan.",
      autoLockedNotice: "Brankas dikunci otomatis karena tidak ada aktivitas.",
      filesAddedSuccess: (count) =>
        `Berhasil mengunci ${count} file ke dalam brankas.`,
      filesExportedSuccess: (count) =>
        `Berhasil mengeluarkan ${count} file ke folder tujuan.`,
      fileDeletedSuccess: "File berhasil dihapus permanen dari brankas.",
      passwordChangedSuccess: "Kata sandi brankas berhasil diperbarui.",
      passwordMismatch: "Konfirmasi kata sandi tidak cocok.",
      passwordTooShort: "Masukkan minimal 4 karakter.",
      errInvalidCredentials: "Kata sandi atau Kunci Pemulihan salah.",
      errVaultLocked: "Brankas terkunci. Silakan buka kunci terlebih dahulu.",
      errNotAVault: "Folder yang dipilih bukan brankas FileNest yang valid.",
      errSaveKeyOutsideVault:
        "Simpan Kunci Pemulihan di luar folder brankas (misalnya di folder Dokumen atau flashdisk).",
    },
    settings: {
      title: "Pengaturan",
      subtitle:
        "Sesuaikan bahasa tampilan, tema warna, dan penguncian otomatis brankas.",
      languageSection: "Bahasa",
      languageDesc:
        "Ubah bahasa antarmuka secara langsung tanpa memulai ulang aplikasi.",
      langEnglish: "English",
      langIndonesian: "Bahasa Indonesia",
      appearanceSection: "Tampilan",
      appearanceDesc: "Pilih mode gelap atau terang serta warna aksen.",
      themeDark: "Gelap",
      themeLight: "Terang",
      accentLabel: "Warna Aksen",
      customColor: "Warna Kustom",
      accentNames: {
        blue: "Biru",
        emerald: "Zamrud",
        amber: "Kuning Tua",
        rose: "Merah Muda",
        violet: "Ungu",
        slate: "Abu-abu",
      },
      securitySection: "Perlindungan Brankas",
      autoLockLabel: "Kunci Otomatis Saat Tidak Aktif",
      autoLockDesc:
        "Kunci brankas yang terbuka secara otomatis setelah aplikasi tidak digunakan selama waktu ini.",
      minutesOption: (mins) => `${mins} menit`,
      privacySection: "100% Lokal di Perangkat Anda",
      privacyBody:
        "FileNest berjalan sepenuhnya secara lokal tanpa akun cloud, tanpa koneksi latar belakang, dan tanpa pelacakan.",
    },
  },
};
