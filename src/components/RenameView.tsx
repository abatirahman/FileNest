import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  AlertTriangle,
  ArrowRight,
  CalendarPlus,
  CheckCircle2,
  FilePenLine,
  FilePlus2,
  FolderOpen,
  RotateCcw,
} from "lucide-react";
import {
  applyRename,
  isTauriRuntime,
  pickMultipleFiles,
  pickSingleFolder,
  previewRename,
  undoLatest,
} from "../lib/api";
import type {
  BatchSummary,
  CaseMode,
  RenameMode,
  RenamePreview,
  RenameRules,
  RenameSource,
  SpaceMode,
} from "../lib/types";
import type { TranslationSchema } from "../i18n/translations";

interface RenameViewProps {
  t: TranslationSchema;
  lastUndo: BatchSummary | null;
  onRefreshUndo: () => Promise<void>;
}

function createDefaultRules(): RenameRules {
  return {
    replaceEntireName: true,
    newBaseName: "",
    findText: "",
    replaceText: "",
    caseSensitive: false,
    prefix: "",
    suffix: "",
    numberingEnabled: false,
    numberStart: 1,
    numberPadding: 3,
    numberPlacement: "suffix",
    numberSeparator: "_",
    caseMode: "keep",
    spaceMode: "keep",
    preserveExtension: true,
    autoResolveConflicts: false,
  };
}

/**
 * Clears active rule text/transform inputs after a successful rename batch
 * so the Live Preview never double-stacks prefixes/suffixes or stays falsely active.
 */
function clearPostApplyInputs(prev: RenameRules): RenameRules {
  return {
    ...prev,
    newBaseName: "",
    findText: "",
    replaceText: "",
    prefix: "",
    suffix: "",
    caseMode: "keep",
    spaceMode: "keep",
  };
}

function buildEffectiveRules(
  activeTab: RenameMode,
  draft: RenameRules
): RenameRules {
  const shared = {
    preserveExtension: draft.preserveExtension,
    autoResolveConflicts: draft.autoResolveConflicts,
  };

  if (activeTab === "new_name") {
    return {
      ...createDefaultRules(),
      ...shared,
      replaceEntireName: true,
      newBaseName: draft.newBaseName,
      numberStart: draft.numberStart,
      numberPadding: draft.numberPadding,
      numberPlacement: "suffix",
      numberSeparator: draft.numberSeparator,
      numberingEnabled: false,
    };
  }

  if (activeTab === "find_replace") {
    return {
      ...createDefaultRules(),
      ...shared,
      replaceEntireName: false,
      findText: draft.findText,
      replaceText: draft.replaceText,
      caseSensitive: draft.caseSensitive,
    };
  }

  // activeTab === "add_clean"
  return {
    ...createDefaultRules(),
    ...shared,
    replaceEntireName: false,
    prefix: draft.prefix,
    suffix: draft.suffix,
    caseMode: draft.caseMode,
    spaceMode: draft.spaceMode,
  };
}

export function RenameView({ t, lastUndo, onRefreshUndo }: RenameViewProps) {
  const [source, setSource] = useState<RenameSource | null>(null);
  const [includeSubfolders, setIncludeSubfolders] = useState<boolean>(false);
  const [activeTab, setActiveTab] = useState<RenameMode>("new_name");
  const [rules, setRules] = useState<RenameRules>(createDefaultRules);
  const [excludedPaths, setExcludedPaths] = useState<Set<string>>(new Set());
  const [preview, setPreview] = useState<RenamePreview | null>(null);
  const [busy, setBusy] = useState<boolean>(false);
  const [dragActive, setDragActive] = useState<boolean>(false);
  const [banner, setBanner] = useState<{
    kind: "success" | "error";
    text: string;
  } | null>(null);

  const allSourcePathsRef = useRef<string[]>([]);
  const headerCheckboxRef = useRef<HTMLInputElement | null>(null);
  const prefixInputRef = useRef<HTMLInputElement | null>(null);
  const suffixInputRef = useRef<HTMLInputElement | null>(null);

  const effectiveRules = useMemo(
    () => buildEffectiveRules(activeTab, rules),
    [activeTab, rules]
  );

  const selectNewSource = useCallback((nextSource: RenameSource | null) => {
    allSourcePathsRef.current = [];
    setExcludedPaths(new Set());
    setSource(nextSource);
    if (!nextSource) {
      setPreview(null);
    }
  }, []);

  const runPreview = useCallback(
    async (
      activeSource: RenameSource,
      nextSubfolders: boolean,
      activeRules: RenameRules,
      currentExcluded: Set<string>
    ) => {
      try {
        const selectedPaths =
          currentExcluded.size === 0
            ? undefined
            : allSourcePathsRef.current.filter((p) => !currentExcluded.has(p));

        const res = await previewRename({
          source: activeSource,
          includeSubfolders: nextSubfolders,
          rules: activeRules,
          selectedPaths,
        });

        // If a single dropped path turned out to be a directory on disk, normalize source state to folder
        if (
          activeSource.kind === "files" &&
          res.isFolderSource &&
          res.sourceFolder
        ) {
          setSource((curr) =>
            curr &&
            curr.kind === "files" &&
            curr.filePaths.length === 1
              ? { kind: "folder", folderPath: res.sourceFolder! }
              : curr
          );
        }

        allSourcePathsRef.current = res.items.map((i) => i.sourcePath);
        setPreview(res);
        setBanner((prev) => (prev?.kind === "error" ? null : prev));
      } catch (err) {
        setPreview(null);
        setBanner({ kind: "error", text: String(err) });
      }
    },
    []
  );

  useEffect(() => {
    if (!source) {
      setPreview(null);
      return;
    }
    const timer = window.setTimeout(() => {
      void runPreview(source, includeSubfolders, effectiveRules, excludedPaths);
    }, 80);
    return () => window.clearTimeout(timer);
  }, [source, includeSubfolders, effectiveRules, excludedPaths, runPreview]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;

    getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type === "enter" || event.payload.type === "over") {
          setDragActive(true);
        } else if (event.payload.type === "leave") {
          setDragActive(false);
        } else if (event.payload.type === "drop") {
          setDragActive(false);
          const paths = event.payload.paths;
          if (paths && paths.length > 0) {
            setBanner(null);
            selectNewSource({ kind: "files", filePaths: paths });
          }
        }
      })
      .then((fn) => {
        unlisten = fn;
      });

    return () => {
      if (unlisten) unlisten();
    };
  }, [selectNewSource]);

  const totalRowCount = preview?.items.length ?? 0;
  const selectedCount = useMemo(() => {
    if (!preview) return 0;
    return preview.items.filter((i) => !excludedPaths.has(i.sourcePath)).length;
  }, [preview, excludedPaths]);

  const allSelected = totalRowCount > 0 && selectedCount === totalRowCount;
  const someSelected = selectedCount > 0 && !allSelected;

  useEffect(() => {
    if (headerCheckboxRef.current) {
      headerCheckboxRef.current.indeterminate = someSelected;
    }
  }, [someSelected]);

  const handlePickFiles = async () => {
    const files = await pickMultipleFiles();
    if (files && files.length > 0) {
      setBanner(null);
      selectNewSource({ kind: "files", filePaths: files });
    }
  };

  const handlePickFolder = async () => {
    const folder = await pickSingleFolder();
    if (folder) {
      setBanner(null);
      selectNewSource({ kind: "folder", folderPath: folder });
    }
  };

  const toggleRow = (sourcePath: string) => {
    setExcludedPaths((prev) => {
      const next = new Set(prev);
      if (next.has(sourcePath)) {
        next.delete(sourcePath);
      } else {
        next.add(sourcePath);
      }
      return next;
    });
  };

  const handleToggleAllHeader = () => {
    if (!preview) return;
    if (allSelected) {
      setExcludedPaths(new Set(preview.items.map((i) => i.sourcePath)));
    } else {
      setExcludedPaths(new Set());
    }
  };

  const handleSelectAll = () => {
    setExcludedPaths(new Set());
  };

  const handleClearSelection = () => {
    if (!preview) return;
    setExcludedPaths(new Set(preview.items.map((i) => i.sourcePath)));
  };

  const insertDateToken = (field: "prefix" | "suffix") => {
    const token = "{date}";
    const inputEl =
      field === "prefix" ? prefixInputRef.current : suffixInputRef.current;
    const currentVal = rules[field];

    if (
      inputEl &&
      typeof inputEl.selectionStart === "number" &&
      typeof inputEl.selectionEnd === "number"
    ) {
      const start = inputEl.selectionStart;
      const end = inputEl.selectionEnd;
      const nextVal =
        currentVal.slice(0, start) + token + currentVal.slice(end);
      setRules((prev) => ({ ...prev, [field]: nextVal }));
      const nextCursor = start + token.length;
      window.requestAnimationFrame(() => {
        inputEl.focus();
        inputEl.setSelectionRange(nextCursor, nextCursor);
      });
    } else {
      setRules((prev) => ({ ...prev, [field]: `${prev[field]}${token}` }));
      inputEl?.focus();
    }
  };

  const handleApply = async () => {
    if (!source || !preview || !preview.canApply) return;
    setBusy(true);
    setBanner(null);
    try {
      const selectedPaths =
        excludedPaths.size === 0
          ? undefined
          : preview.items
              .filter((i) => !excludedPaths.has(i.sourcePath))
              .map((i) => i.sourcePath);

      const res = await applyRename({
        source,
        includeSubfolders,
        rules: effectiveRules,
        selectedPaths,
      });

      const clearedDraft = clearPostApplyInputs(rules);
      const clearedEffective = buildEffectiveRules(activeTab, clearedDraft);
      setRules(clearedDraft);

      setBanner({
        kind: "success",
        text: t.rename.appliedSuccess(res.renamedCount),
      });
      await onRefreshUndo();

      if (preview.isFolderSource && preview.sourceFolder) {
        const folderSource: RenameSource = {
          kind: "folder",
          folderPath: preview.sourceFolder,
        };
        setSource(folderSource);
        await runPreview(
          folderSource,
          includeSubfolders,
          clearedEffective,
          excludedPaths
        );
      } else if (source.kind === "files") {
        // Rewrite any direct file paths that were renamed while keeping dropped directory paths intact
        const renamedMap = new Map<string, string>();
        for (const item of preview.items) {
          if (item.status === "ready") {
            const lastSlash = Math.max(
              item.sourcePath.lastIndexOf("/"),
              item.sourcePath.lastIndexOf("\\")
            );
            const dir =
              lastSlash >= 0 ? item.sourcePath.slice(0, lastSlash + 1) : "";
            renamedMap.set(item.sourcePath, `${dir}${item.newName}`);
          }
        }
        const updatedInputPaths = source.filePaths.map(
          (p) => renamedMap.get(p) ?? p
        );
        const nextSource: RenameSource = {
          kind: "files",
          filePaths: updatedInputPaths,
        };
        setSource(nextSource);
        await runPreview(
          nextSource,
          includeSubfolders,
          clearedEffective,
          excludedPaths
        );
      } else {
        await runPreview(
          source,
          includeSubfolders,
          clearedEffective,
          excludedPaths
        );
      }
    } catch (err) {
      setBanner({ kind: "error", text: String(err) });
    } finally {
      setBusy(false);
    }
  };

  const handleUndo = async () => {
    if (!lastUndo) return;
    setBusy(true);
    setBanner(null);
    try {
      const res = await undoLatest("rename");
      setBanner({
        kind: "success",
        text: t.rename.undoSuccess(res.restoredFiles),
      });
      await onRefreshUndo();
      if (source && source.kind === "folder") {
        await runPreview(
          source,
          includeSubfolders,
          effectiveRules,
          excludedPaths
        );
      } else {
        selectNewSource({ kind: "folder", folderPath: lastUndo.targetDir });
      }
    } catch (err) {
      setBanner({ kind: "error", text: String(err) });
    } finally {
      setBusy(false);
    }
  };

  const updateRule = <K extends keyof RenameRules>(
    key: K,
    value: RenameRules[K]
  ) => {
    setRules((prev) => ({ ...prev, [key]: value }));
  };

  const issuesCount =
    (preview?.conflictCount ?? 0) + (preview?.invalidCount ?? 0);
  const readyCount = preview?.changedCount ?? 0;

  const sourceDisplayText = useMemo(() => {
    if (!source) return t.rename.dropHint;
    if (source.kind === "folder") return source.folderPath;
    if (preview?.isFolderSource && preview.sourceFolder) {
      return preview.sourceFolder;
    }
    if (preview?.hasDirectoryInputs) {
      return t.rename.expandedDropSummary(
        preview.items.length,
        source.filePaths.length
      );
    }
    return t.common.filesCount(source.filePaths.length);
  }, [source, preview, t.rename, t.common]);

  const modeTabs: Array<{ id: RenameMode; label: string; desc: string }> = [
    {
      id: "new_name",
      label: t.rename.tabNewName,
      desc: t.rename.tabNewNameDesc,
    },
    {
      id: "find_replace",
      label: t.rename.tabFindReplace,
      desc: t.rename.tabFindReplaceDesc,
    },
    {
      id: "add_clean",
      label: t.rename.tabAddClean,
      desc: t.rename.tabAddCleanDesc,
    },
  ];

  const activeModeMeta =
    modeTabs.find((m) => m.id === activeTab) ?? modeTabs[0];

  return (
    <div className="fn-view-enter max-w-5xl mx-auto py-6 px-6 flex flex-col gap-5">
      <header className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h2 className="text-xl font-semibold m-0">{t.rename.title}</h2>
          <p
            className="mt-1 mb-0 text-[14.5px]"
            style={{ color: "var(--text-muted)" }}
          >
            {t.rename.subtitle}
          </p>
        </div>

        <div className="flex items-center gap-2.5">
          <button
            type="button"
            onClick={handleUndo}
            disabled={!lastUndo || busy}
            className="fn-btn fn-btn-secondary"
          >
            <RotateCcw className="w-4 h-4" />
            <span>{t.rename.undoButton}</span>
          </button>

          <button
            type="button"
            onClick={handleApply}
            disabled={!preview || !preview.canApply || busy}
            className="fn-btn fn-btn-primary tabular-nums"
          >
            <FilePenLine className="w-4 h-4" />
            <span>{t.rename.applyButtonCount(readyCount)}</span>
          </button>
        </div>
      </header>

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

      {/* Source Selection Bar + Recursive Subfolder Scanning Toggle */}
      <section
        className="p-4 rounded-xl flex flex-col gap-3"
        style={{
          backgroundColor: dragActive
            ? "var(--accent-soft)"
            : "var(--bg-surface)",
        }}
      >
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex flex-wrap items-center gap-2.5 min-w-0 flex-1">
            <button
              type="button"
              onClick={handlePickFiles}
              disabled={busy}
              className="fn-btn fn-btn-secondary"
            >
              <FilePlus2 className="w-4 h-4" />
              <span>{t.rename.pickFiles}</span>
            </button>
            <button
              type="button"
              onClick={handlePickFolder}
              disabled={busy}
              className="fn-btn fn-btn-secondary"
            >
              <FolderOpen className="w-4 h-4" />
              <span>{t.rename.pickFolder}</span>
            </button>
            <span
              className="text-[13.5px] ml-1 truncate"
              style={{
                color: source ? "var(--text-primary)" : "var(--text-muted)",
              }}
              title={source ? sourceDisplayText : undefined}
            >
              {sourceDisplayText}
            </span>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => setRules(createDefaultRules())}
              className="fn-btn fn-btn-ghost"
            >
              {t.rename.resetRules}
            </button>
            {source && (
              <button
                type="button"
                onClick={() => {
                  selectNewSource(null);
                  setBanner(null);
                }}
                className="fn-btn fn-btn-ghost"
              >
                {t.common.clear}
              </button>
            )}
          </div>
        </div>

        <label className="inline-flex items-center gap-2.5 cursor-pointer text-[14px] w-fit">
          <input
            type="checkbox"
            checked={includeSubfolders}
            onChange={(e) => setIncludeSubfolders(e.target.checked)}
            className="w-4 h-4 rounded accent-[var(--accent)]"
          />
          <span style={{ color: "var(--text-secondary)" }}>
            {t.rename.includeSubfolders}
          </span>
        </label>
      </section>

      {/* Focused 3-Mode Tabbed Rename Rules Surface */}
      <section
        className="p-5 rounded-xl flex flex-col gap-4"
        style={{ backgroundColor: "var(--bg-surface)" }}
      >
        {/* Mode Tabs + 1-Line Active Mode Description */}
        <div className="flex flex-col gap-2">
          <div
            role="tablist"
            aria-label={t.rename.rulesHeading}
            className="grid grid-cols-1 sm:grid-cols-3 gap-2 p-1 rounded-xl"
            style={{
              backgroundColor: "var(--bg-input)",
              border: "1px solid var(--border-color)",
            }}
          >
            {modeTabs.map((tab) => {
              const isActive = activeTab === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  role="tab"
                  aria-selected={isActive}
                  onClick={() => setActiveTab(tab.id)}
                  className={`min-h-[40px] px-4 rounded-lg text-[14px] cursor-pointer transition-opacity ${
                    isActive ? "font-semibold" : "font-medium"
                  }`}
                  style={{
                    backgroundColor: isActive ? "var(--accent)" : "transparent",
                    color: isActive
                      ? "var(--accent-fg)"
                      : "var(--text-secondary)",
                  }}
                >
                  {tab.label}
                </button>
              );
            })}
          </div>

          <p
            className="m-0 text-[13.5px]"
            style={{ color: "var(--text-secondary)" }}
          >
            {activeModeMeta.desc}
          </p>
        </div>

        {/* Mode 1: New Name (Default) */}
        {activeTab === "new_name" && (
          <div className="flex flex-col gap-3">
            <div className="grid grid-cols-1 md:grid-cols-12 gap-3.5 items-end">
              <div className="md:col-span-6">
                <label
                  htmlFor="rename-new-base"
                  className="block text-[13.5px] font-medium mb-1.5"
                  style={{ color: "var(--text-secondary)" }}
                >
                  {t.rename.newBaseNameLabel}
                </label>
                <input
                  id="rename-new-base"
                  type="text"
                  className="fn-input"
                  placeholder={t.rename.newBaseNamePlaceholder}
                  value={rules.newBaseName}
                  onChange={(e) => updateRule("newBaseName", e.target.value)}
                />
              </div>

              <div className="md:col-span-2">
                <label
                  htmlFor="rename-num-start"
                  className="block text-[13.5px] font-medium mb-1.5"
                  style={{ color: "var(--text-secondary)" }}
                >
                  {t.rename.startAt}
                </label>
                <input
                  id="rename-num-start"
                  type="number"
                  min={0}
                  max={99999}
                  className="fn-input tabular-nums"
                  value={rules.numberStart}
                  onChange={(e) =>
                    updateRule(
                      "numberStart",
                      Math.max(0, Number(e.target.value) || 0)
                    )
                  }
                />
              </div>

              <div className="md:col-span-4">
                <label
                  htmlFor="rename-num-digits"
                  className="block text-[13.5px] font-medium mb-1.5"
                  style={{ color: "var(--text-secondary)" }}
                >
                  {t.rename.digitsWidth}
                </label>
                <select
                  id="rename-num-digits"
                  className="fn-select tabular-nums"
                  value={rules.numberPadding}
                  onChange={(e) =>
                    updateRule("numberPadding", Number(e.target.value))
                  }
                >
                  <option value={3}>{t.rename.digits3}</option>
                  <option value={2}>{t.rename.digits2}</option>
                  <option value={1}>{t.rename.digits1}</option>
                  <option value={4}>{t.rename.digits4}</option>
                </select>
              </div>
            </div>

            <p
              className="m-0 text-[13px]"
              style={{ color: "var(--text-muted)" }}
            >
              {t.rename.newNameAutoNumberHint}
            </p>
          </div>
        )}

        {/* Mode 2: Find & Replace */}
        {activeTab === "find_replace" && (
          <div className="flex flex-col gap-3">
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3.5">
              <div>
                <label
                  htmlFor="rename-find-input"
                  className="block text-[13.5px] font-medium mb-1.5"
                  style={{ color: "var(--text-secondary)" }}
                >
                  {t.rename.findLabel}
                </label>
                <input
                  id="rename-find-input"
                  type="text"
                  className="fn-input"
                  placeholder={t.rename.findPlaceholder}
                  value={rules.findText}
                  onChange={(e) => updateRule("findText", e.target.value)}
                />
              </div>

              <div>
                <label
                  htmlFor="rename-replace-input"
                  className="block text-[13.5px] font-medium mb-1.5"
                  style={{ color: "var(--text-secondary)" }}
                >
                  {t.rename.replaceLabel}
                </label>
                <input
                  id="rename-replace-input"
                  type="text"
                  className="fn-input"
                  placeholder={t.rename.replacePlaceholder}
                  value={rules.replaceText}
                  onChange={(e) => updateRule("replaceText", e.target.value)}
                />
              </div>
            </div>

            <label className="inline-flex items-center gap-2.5 cursor-pointer text-[14px] w-fit">
              <input
                type="checkbox"
                checked={rules.caseSensitive}
                onChange={(e) => updateRule("caseSensitive", e.target.checked)}
                className="w-4 h-4 rounded accent-[var(--accent)]"
              />
              <span style={{ color: "var(--text-secondary)" }}>
                {t.rename.caseSensitive}
              </span>
            </label>
          </div>
        )}

        {/* Mode 3: Add Text & Clean Up */}
        {activeTab === "add_clean" && (
          <div className="flex flex-col gap-3.5">
            <div className="grid grid-cols-1 md:grid-cols-2 gap-3.5">
              <div>
                <label
                  htmlFor="rename-prefix-input"
                  className="block text-[13.5px] font-medium mb-1.5"
                  style={{ color: "var(--text-secondary)" }}
                >
                  {t.rename.prefixLabel}
                </label>
                <div className="flex items-center gap-2">
                  <input
                    ref={prefixInputRef}
                    id="rename-prefix-input"
                    type="text"
                    className="fn-input flex-1 min-w-0"
                    placeholder={t.rename.prefixPlaceholder}
                    value={rules.prefix}
                    onChange={(e) => updateRule("prefix", e.target.value)}
                  />
                  <button
                    type="button"
                    onClick={() => insertDateToken("prefix")}
                    className="fn-btn fn-btn-secondary shrink-0 px-3 text-[13px]"
                    title={t.rename.dateTokenHint}
                  >
                    <CalendarPlus className="w-3.5 h-3.5" />
                    <span>{t.rename.insertDateButton}</span>
                  </button>
                </div>
              </div>

              <div>
                <label
                  htmlFor="rename-suffix-input"
                  className="block text-[13.5px] font-medium mb-1.5"
                  style={{ color: "var(--text-secondary)" }}
                >
                  {t.rename.suffixLabel}
                </label>
                <div className="flex items-center gap-2">
                  <input
                    ref={suffixInputRef}
                    id="rename-suffix-input"
                    type="text"
                    className="fn-input flex-1 min-w-0"
                    placeholder={t.rename.suffixPlaceholder}
                    value={rules.suffix}
                    onChange={(e) => updateRule("suffix", e.target.value)}
                  />
                  <button
                    type="button"
                    onClick={() => insertDateToken("suffix")}
                    className="fn-btn fn-btn-secondary shrink-0 px-3 text-[13px]"
                    title={t.rename.dateTokenHint}
                  >
                    <CalendarPlus className="w-3.5 h-3.5" />
                    <span>{t.rename.insertDateButton}</span>
                  </button>
                </div>
              </div>
            </div>

            <div
              className="text-[13px]"
              style={{ color: "var(--text-muted)" }}
            >
              {t.rename.dateTokenHint}
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3.5">
              <div>
                <label
                  htmlFor="rename-case-select"
                  className="block text-[13.5px] font-medium mb-1.5"
                  style={{ color: "var(--text-secondary)" }}
                >
                  {t.rename.caseLabel}
                </label>
                <select
                  id="rename-case-select"
                  className="fn-select"
                  value={rules.caseMode}
                  onChange={(e) =>
                    updateRule("caseMode", e.target.value as CaseMode)
                  }
                >
                  <option value="keep">{t.rename.caseKeep}</option>
                  <option value="lower">{t.rename.caseLower}</option>
                  <option value="upper">{t.rename.caseUpper}</option>
                  <option value="title">{t.rename.caseTitle}</option>
                </select>
              </div>

              <div>
                <label
                  htmlFor="rename-space-select"
                  className="block text-[13.5px] font-medium mb-1.5"
                  style={{ color: "var(--text-secondary)" }}
                >
                  {t.rename.spaceLabel}
                </label>
                <select
                  id="rename-space-select"
                  className="fn-select"
                  value={rules.spaceMode}
                  onChange={(e) =>
                    updateRule("spaceMode", e.target.value as SpaceMode)
                  }
                >
                  <option value="keep">{t.rename.spacesKeep}</option>
                  <option value="underscore">
                    {t.rename.spacesUnderscore}
                  </option>
                  <option value="hyphen">{t.rename.spacesHyphen}</option>
                </select>
              </div>
            </div>
          </div>
        )}

        {/* Shared Safety Options Footer */}
        <div
          className="pt-3 border-t flex flex-wrap items-center gap-5"
          style={{ borderColor: "var(--border-color)" }}
        >
          <label className="inline-flex items-center gap-2.5 cursor-pointer text-[14px]">
            <input
              type="checkbox"
              checked={rules.preserveExtension}
              onChange={(e) =>
                updateRule("preserveExtension", e.target.checked)
              }
              className="w-4 h-4 rounded accent-[var(--accent)]"
            />
            <span style={{ color: "var(--text-secondary)" }}>
              {t.rename.preserveExtension}
            </span>
          </label>

          <label className="inline-flex items-center gap-2.5 cursor-pointer text-[14px]">
            <input
              type="checkbox"
              checked={rules.autoResolveConflicts}
              onChange={(e) =>
                updateRule("autoResolveConflicts", e.target.checked)
              }
              className="w-4 h-4 rounded accent-[var(--accent)]"
            />
            <span style={{ color: "var(--text-secondary)" }}>
              {t.rename.autoResolveConflicts}
            </span>
          </label>
        </div>
      </section>

      {/* Live Preview Table with Per-Row Checkboxes */}
      <section
        className="rounded-xl overflow-hidden flex flex-col"
        style={{ backgroundColor: "var(--bg-surface)" }}
      >
        <div
          className="px-5 py-3.5 flex flex-wrap items-center justify-between gap-2 border-b"
          style={{ borderColor: "var(--border-color)" }}
        >
          <h3 className="text-[15px] font-semibold m-0">
            {t.rename.previewHeading}
          </h3>

          {preview && preview.items.length > 0 && (
            <div className="flex flex-wrap items-center gap-2.5 text-[13.5px] tabular-nums">
              <span
                className="font-medium"
                style={{ color: "var(--text-primary)" }}
              >
                {t.rename.changedCount(preview.changedCount)}
              </span>

              <span style={{ color: "var(--text-muted)" }}>
                ({t.common.selectedOfTotal(selectedCount, totalRowCount)})
              </span>

              {preview.skippedCount > 0 && (
                <span
                  className="px-2.5 py-0.5 rounded-md font-medium"
                  style={{
                    backgroundColor: "var(--status-warning-bg)",
                    color: "var(--status-warning)",
                  }}
                >
                  {t.rename.skippedCountBadge(preview.skippedCount)}
                </span>
              )}

              {issuesCount > 0 && (
                <span
                  className="px-2.5 py-0.5 rounded-md font-medium"
                  style={{
                    backgroundColor: "var(--status-danger-bg)",
                    color: "var(--status-danger)",
                  }}
                >
                  {t.rename.conflictWarning(issuesCount)}
                </span>
              )}

              <div className="flex items-center gap-1.5 ml-1">
                <button
                  type="button"
                  onClick={handleSelectAll}
                  disabled={allSelected}
                  className="fn-btn fn-btn-secondary min-h-[32px] px-2.5 text-[13px]"
                >
                  {t.common.selectAll}
                </button>
                <button
                  type="button"
                  onClick={handleClearSelection}
                  disabled={selectedCount === 0}
                  className="fn-btn fn-btn-ghost min-h-[32px] px-2.5 text-[13px]"
                >
                  {t.common.clearSelection}
                </button>
              </div>
            </div>
          )}
        </div>

        {!source || !preview ? (
          <div
            className="py-12 px-6 text-center text-[14.5px]"
            style={{ color: "var(--text-muted)" }}
          >
            {t.rename.noFilesSelected}
          </div>
        ) : preview.items.length === 0 ? (
          <div
            className="py-12 px-6 text-center text-[14.5px]"
            style={{ color: "var(--text-secondary)" }}
          >
            {!includeSubfolders
              ? t.rename.emptyFolderNoDirectFiles
              : t.rename.emptyFolderEvenWithSubfolders}
          </div>
        ) : (
          <div className="overflow-x-auto max-h-[340px] overflow-y-auto">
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
                  <th className="py-2.5 px-4 w-10">
                    <input
                      ref={headerCheckboxRef}
                      type="checkbox"
                      aria-label={t.common.selectAll}
                      checked={allSelected}
                      onChange={handleToggleAllHeader}
                      className="w-4 h-4 rounded accent-[var(--accent)] cursor-pointer"
                    />
                  </th>
                  <th className="py-2.5 px-4 font-medium">
                    {t.rename.colOriginal}
                  </th>
                  <th className="py-2.5 px-2 w-8" aria-hidden="true" />
                  <th className="py-2.5 px-4 font-medium">
                    {t.rename.colNewName}
                  </th>
                  <th className="py-2.5 px-4 font-medium">
                    {t.common.status}
                  </th>
                </tr>
              </thead>
              <tbody>
                {preview.items.map((item) => {
                  const isChecked = !excludedPaths.has(item.sourcePath);
                  const isError =
                    isChecked &&
                    (item.status === "conflict" || item.status === "invalid");
                  const displayOrig =
                    item.relativePath || item.originalName;
                  return (
                    <tr
                      key={item.sourcePath}
                      onClick={() => toggleRow(item.sourcePath)}
                      className={`border-b last:border-b-0 cursor-pointer ${
                        !isChecked ? "opacity-55" : ""
                      }`}
                      style={{
                        borderColor: "var(--border-color)",
                        backgroundColor: isError
                          ? "var(--status-danger-bg)"
                          : "transparent",
                      }}
                    >
                      <td
                        className="py-2.5 px-4"
                        onClick={(e) => e.stopPropagation()}
                      >
                        <input
                          type="checkbox"
                          checked={isChecked}
                          onChange={() => toggleRow(item.sourcePath)}
                          aria-label={displayOrig}
                          className="w-4 h-4 rounded accent-[var(--accent)] cursor-pointer"
                        />
                      </td>
                      <td
                        className="py-2.5 px-4 truncate max-w-[240px]"
                        title={displayOrig}
                      >
                        {displayOrig}
                      </td>
                      <td className="py-2.5 px-2 text-center">
                        <ArrowRight
                          className="w-4 h-4 inline-block"
                          style={{ color: "var(--text-muted)" }}
                        />
                      </td>
                      <td
                        className="py-2.5 px-4 font-medium truncate max-w-[260px]"
                        style={{
                          color: isError
                            ? "var(--status-danger)"
                            : item.status === "skipped"
                            ? "var(--status-warning)"
                            : item.status === "unchanged" || !isChecked
                            ? "var(--text-muted)"
                            : "var(--text-primary)",
                        }}
                        title={item.newName}
                      >
                        {item.newName}
                      </td>
                      <td className="py-2.5 px-4 whitespace-nowrap text-[13px]">
                        {item.status === "ready" && (
                          <span style={{ color: "var(--status-success)" }}>
                            {t.rename.statusReady}
                          </span>
                        )}
                        {item.status === "unchanged" && (
                          <span style={{ color: "var(--text-muted)" }}>
                            {t.rename.statusUnchanged}
                          </span>
                        )}
                        {item.status === "skipped" && (
                          <span
                            className="font-medium"
                            style={{ color: "var(--status-warning)" }}
                            title={item.error ?? undefined}
                          >
                            {t.rename.statusSkippedEmpty}
                          </span>
                        )}
                        {item.status === "conflict" && (
                          <span
                            className="font-medium"
                            style={{ color: "var(--status-danger)" }}
                          >
                            {t.rename.statusConflict}
                          </span>
                        )}
                        {item.status === "invalid" && (
                          <span
                            className="font-medium"
                            style={{ color: "var(--status-danger)" }}
                            title={item.error ?? undefined}
                          >
                            {t.rename.statusInvalid}
                          </span>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </section>
    </div>
  );
}
