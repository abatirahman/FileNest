import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  AlertTriangle,
  ArrowRight,
  CheckCircle2,
  FilePlus2,
  FolderInput,
  FolderOpen,
  Info,
  RotateCcw,
  Sparkles,
} from "lucide-react";
import {
  applyOrganize,
  isTauriRuntime,
  pickMultipleFiles,
  pickSingleFolder,
  previewOrganize,
  undoLatest,
} from "../lib/api";
import type {
  BatchSummary,
  ConflictStrategy,
  OrganizeMode,
  OrganizePreview,
  OrganizeSource,
} from "../lib/types";
import type { TranslationSchema } from "../i18n/translations";

interface OrganizeViewProps {
  t: TranslationSchema;
  lastUndo: BatchSummary | null;
  onRefreshUndo: () => Promise<void>;
}

const CANONICAL_TYPE_ORDER = [
  "Documents",
  "Images",
  "Videos",
  "Audio",
  "Archives",
  "Installers",
  "Others",
];

export function OrganizeView({
  t,
  lastUndo,
  onRefreshUndo,
}: OrganizeViewProps) {
  const [source, setSource] = useState<OrganizeSource | null>(null);
  const [destinationFolder, setDestinationFolder] = useState<string>("");
  const [mode, setMode] = useState<OrganizeMode>("by_type");
  const [includeSubfolders, setIncludeSubfolders] = useState<boolean>(false);
  const [conflictStrategy, setConflictStrategy] =
    useState<ConflictStrategy>("rename");

  const [preview, setPreview] = useState<OrganizePreview | null>(null);
  const [selectedPaths, setSelectedPaths] = useState<Set<string>>(new Set());
  const [activeCategory, setActiveCategory] = useState<string>("all");
  const [busy, setBusy] = useState<boolean>(false);
  const [dragActive, setDragActive] = useState<boolean>(false);
  const [banner, setBanner] = useState<{
    kind: "success" | "error";
    text: string;
  } | null>(null);

  const resetSelectionOnNextLoadRef = useRef<boolean>(true);
  const knownMovableRef = useRef<Set<string>>(new Set());
  const headerCheckboxRef = useRef<HTMLInputElement | null>(null);

  const selectNewSource = useCallback((nextSource: OrganizeSource | null) => {
    resetSelectionOnNextLoadRef.current = true;
    knownMovableRef.current = new Set();
    setActiveCategory("all");
    setSource(nextSource);
    if (!nextSource) {
      setPreview(null);
      setSelectedPaths(new Set());
    }
  }, []);

  const loadPreview = useCallback(
    async (
      activeSource: OrganizeSource,
      nextDest: string,
      nextMode: OrganizeMode,
      nextSub: boolean,
      nextConflict: ConflictStrategy
    ) => {
      setBusy(true);
      try {
        const res = await previewOrganize({
          source: activeSource,
          destinationFolder: nextDest.trim() || undefined,
          mode: nextMode,
          includeSubfolders: nextSub,
          conflictStrategy: nextConflict,
        });
        setPreview(res);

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

        const movableInRes = res.items
          .filter((item) => item.destinationPath !== null)
          .map((item) => item.sourcePath);

        if (resetSelectionOnNextLoadRef.current) {
          setSelectedPaths(new Set(movableInRes));
          resetSelectionOnNextLoadRef.current = false;
        } else {
          const prevKnown = knownMovableRef.current;
          setSelectedPaths((prev) => {
            const movableSet = new Set(movableInRes);
            const next = new Set<string>();
            for (const p of prev) {
              if (movableSet.has(p)) {
                next.add(p);
              }
            }
            for (const p of movableInRes) {
              if (!prevKnown.has(p)) {
                next.add(p);
              }
            }
            return next;
          });
        }
        knownMovableRef.current = new Set(movableInRes);
        setBanner((prev) => (prev?.kind === "error" ? null : prev));
      } catch (err) {
        setPreview(null);
        setSelectedPaths(new Set());
        setBanner({ kind: "error", text: String(err) });
      } finally {
        setBusy(false);
      }
    },
    []
  );

  useEffect(() => {
    if (source) {
      void loadPreview(
        source,
        destinationFolder,
        mode,
        includeSubfolders,
        conflictStrategy
      );
    }
  }, [
    source,
    destinationFolder,
    mode,
    includeSubfolders,
    conflictStrategy,
    loadPreview,
  ]);

  // Support native drag-and-drop for both files AND folders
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
          const droppedPaths = event.payload.paths;
          if (droppedPaths && droppedPaths.length > 0) {
            setBanner(null);
            selectNewSource({ kind: "files", filePaths: droppedPaths });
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

  const categoryCounts = useMemo(() => {
    if (!preview) return [];
    const map = new Map<string, number>();
    for (const item of preview.items) {
      map.set(item.category, (map.get(item.category) ?? 0) + 1);
    }
    const entries = Array.from(map.entries());
    entries.sort(([a], [b]) => {
      const idxA = CANONICAL_TYPE_ORDER.indexOf(a);
      const idxB = CANONICAL_TYPE_ORDER.indexOf(b);
      if (idxA !== -1 && idxB !== -1) return idxA - idxB;
      if (idxA !== -1) return -1;
      if (idxB !== -1) return 1;
      return b.localeCompare(a); // Reverse chronological for YYYY-MM date folders
    });
    return entries;
  }, [preview]);

  useEffect(() => {
    if (activeCategory === "all") return;
    const stillExists = categoryCounts.some(
      ([cat, count]) => cat === activeCategory && count > 0
    );
    if (!stillExists) {
      setActiveCategory("all");
    }
  }, [activeCategory, categoryCounts]);

  const filteredItems = useMemo(() => {
    if (!preview) return [];
    if (activeCategory === "all") return preview.items;
    return preview.items.filter((item) => item.category === activeCategory);
  }, [preview, activeCategory]);

  const totalMovableCount = useMemo(() => {
    if (!preview) return 0;
    return preview.items.filter((item) => item.destinationPath !== null).length;
  }, [preview]);

  // Derived strictly from active preview movable items so button count & payload never drift
  const checkedMovablePaths = useMemo(() => {
    if (!preview) return [];
    return preview.items
      .filter(
        (item) =>
          item.destinationPath !== null && selectedPaths.has(item.sourcePath)
      )
      .map((item) => item.sourcePath);
  }, [preview, selectedPaths]);

  const selectedCount = checkedMovablePaths.length;

  const visibleMovablePaths = useMemo(
    () =>
      filteredItems
        .filter((item) => item.destinationPath !== null)
        .map((item) => item.sourcePath),
    [filteredItems]
  );

  const visibleSelectedCount = useMemo(
    () => visibleMovablePaths.filter((p) => selectedPaths.has(p)).length,
    [visibleMovablePaths, selectedPaths]
  );

  const allVisibleSelected =
    visibleMovablePaths.length > 0 &&
    visibleSelectedCount === visibleMovablePaths.length;
  const someVisibleSelected =
    visibleSelectedCount > 0 && !allVisibleSelected;

  useEffect(() => {
    if (headerCheckboxRef.current) {
      headerCheckboxRef.current.indeterminate = someVisibleSelected;
    }
  }, [someVisibleSelected]);

  const handleChooseFiles = async () => {
    const picked = await pickMultipleFiles();
    if (picked && picked.length > 0) {
      setBanner(null);
      selectNewSource({ kind: "files", filePaths: picked });
    }
  };

  const handleChooseFolder = async () => {
    const picked = await pickSingleFolder();
    if (picked) {
      setBanner(null);
      selectNewSource({ kind: "folder", folderPath: picked });
    }
  };

  const handleChooseDestination = async () => {
    const picked = await pickSingleFolder();
    if (picked) {
      setBanner(null);
      setDestinationFolder(picked);
    }
  };

  const toggleRow = (sourcePath: string) => {
    setSelectedPaths((prev) => {
      const next = new Set(prev);
      if (next.has(sourcePath)) {
        next.delete(sourcePath);
      } else {
        next.add(sourcePath);
      }
      return next;
    });
  };

  const handleToggleVisibleHeader = () => {
    setSelectedPaths((prev) => {
      const next = new Set(prev);
      if (allVisibleSelected) {
        for (const p of visibleMovablePaths) {
          next.delete(p);
        }
      } else {
        for (const p of visibleMovablePaths) {
          next.add(p);
        }
      }
      return next;
    });
  };

  const handleSelectAllVisible = () => {
    setSelectedPaths((prev) => {
      const next = new Set(prev);
      for (const p of visibleMovablePaths) {
        next.add(p);
      }
      return next;
    });
  };

  const handleClearSelection = () => {
    setSelectedPaths(new Set());
  };

  const handleApply = async () => {
    if (!source || !preview || selectedCount === 0) return;
    setBusy(true);
    setBanner(null);
    try {
      const res = await applyOrganize({
        source,
        destinationFolder: destinationFolder.trim() || undefined,
        mode,
        includeSubfolders,
        conflictStrategy,
        selectedPaths: checkedMovablePaths,
      });
      setBanner({
        kind: "success",
        text: t.organize.appliedSuccess(res.movedCount),
      });
      await onRefreshUndo();
      resetSelectionOnNextLoadRef.current = true;
      await loadPreview(
        source,
        destinationFolder,
        mode,
        includeSubfolders,
        conflictStrategy
      );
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
      const res = await undoLatest("organize");
      setBanner({
        kind: "success",
        text: t.organize.undoSuccess(res.restoredFiles),
      });
      await onRefreshUndo();
      resetSelectionOnNextLoadRef.current = true;
      if (source) {
        await loadPreview(
          source,
          destinationFolder,
          mode,
          includeSubfolders,
          conflictStrategy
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

  const isFolderOrDirInputActive =
    source?.kind === "folder" ||
    Boolean(preview?.isFolderSource) ||
    Boolean(preview?.hasDirectoryInputs);

  const sourceDisplayText = useMemo(() => {
    if (!source) return "";
    if (source.kind === "folder") return source.folderPath;
    if (preview?.isFolderSource && preview.sourceFolder) {
      return preview.sourceFolder;
    }
    if (preview?.hasDirectoryInputs) {
      return t.organize.expandedDropSummary(
        preview.scannedFileCount,
        source.filePaths.length
      );
    }
    return t.organize.selectedFilesSummary(
      source.filePaths.length,
      !destinationFolder.trim() ? preview?.targetFolder : undefined
    );
  }, [source, preview, destinationFolder, t.organize]);

  const showDirectModeDestinationHint =
    mode === "direct" && !destinationFolder.trim() && !includeSubfolders;

  const formatCategoryChipLabel = (category: string): string =>
    t.organize.categoryLabels[category] ?? category;

  return (
    <div className="fn-view-enter max-w-5xl mx-auto py-6 px-6 flex flex-col gap-5">
      <header className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h2 className="text-xl font-semibold m-0">{t.organize.title}</h2>
          <p
            className="mt-1 mb-0 text-[14.5px]"
            style={{ color: "var(--text-muted)" }}
          >
            {t.organize.subtitle}
          </p>
        </div>

        <div className="flex items-center gap-2.5">
          <button
            type="button"
            onClick={handleUndo}
            disabled={!lastUndo || busy}
            className="fn-btn fn-btn-secondary"
            title={lastUndo ? lastUndo.targetDir : undefined}
          >
            <RotateCcw className="w-4 h-4" />
            <span>{t.organize.undoButton}</span>
          </button>

          <button
            type="button"
            onClick={handleApply}
            disabled={!preview || selectedCount === 0 || busy}
            className="fn-btn fn-btn-primary tabular-nums"
          >
            <Sparkles className="w-4 h-4" />
            <span>{t.organize.applyButtonCount(selectedCount)}</span>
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

      {/* Source Selection, Optional Destination Folder & Grouping Options Surface */}
      <section
        className="p-5 rounded-xl flex flex-col gap-4"
        style={{
          backgroundColor: dragActive
            ? "var(--accent-soft)"
            : "var(--bg-surface)",
        }}
      >
        {/* Row 1: Source Files or Folder */}
        <div className="flex flex-col gap-1.5">
          <div
            className="text-[13px] font-medium"
            style={{ color: "var(--text-muted)" }}
          >
            {t.organize.sourceLabel}
          </div>

          <div className="flex flex-wrap items-center gap-2.5">
            <button
              type="button"
              onClick={handleChooseFiles}
              disabled={busy}
              className="fn-btn fn-btn-secondary"
            >
              <FilePlus2 className="w-4 h-4" />
              <span>{t.organize.selectFiles}</span>
            </button>

            <button
              type="button"
              onClick={handleChooseFolder}
              disabled={busy}
              className="fn-btn fn-btn-secondary"
            >
              <FolderOpen className="w-4 h-4" />
              <span>{t.organize.selectFolder}</span>
            </button>

            <div
              className="flex-1 min-w-[200px] min-h-[40px] px-3.5 rounded-lg flex items-center text-[14px] truncate"
              style={{
                backgroundColor: "var(--bg-input)",
                color: source ? "var(--text-primary)" : "var(--text-muted)",
                border: "1px solid var(--border-color)",
              }}
              title={sourceDisplayText || undefined}
            >
              <span className="truncate">
                {source ? sourceDisplayText : t.organize.noFolderSelected}
              </span>
            </div>

            {source && (
              <button
                type="button"
                onClick={() => {
                  selectNewSource(null);
                  setBanner(null);
                }}
                disabled={busy}
                className="fn-btn fn-btn-ghost"
              >
                {t.common.clear}
              </button>
            )}
          </div>
        </div>

        {/* Row 2: Optional Destination Folder */}
        <div className="flex flex-col gap-1.5">
          <div
            className="text-[13px] font-medium"
            style={{ color: "var(--text-muted)" }}
          >
            {t.organize.destinationLabel}
          </div>

          <div className="flex flex-wrap items-center gap-2.5">
            <button
              type="button"
              onClick={handleChooseDestination}
              disabled={busy}
              className="fn-btn fn-btn-secondary"
            >
              <FolderInput className="w-4 h-4" />
              <span>{t.organize.chooseDestination}</span>
            </button>

            <div
              className="flex-1 min-w-[200px] min-h-[40px] px-3.5 rounded-lg flex items-center text-[14px] truncate"
              style={{
                backgroundColor: "var(--bg-input)",
                color: destinationFolder
                  ? "var(--text-primary)"
                  : "var(--text-muted)",
                border: "1px solid var(--border-color)",
              }}
              title={
                destinationFolder || t.organize.destinationSameAsSource
              }
            >
              <span className="truncate">
                {destinationFolder || t.organize.destinationSameAsSource}
              </span>
            </div>

            {destinationFolder && (
              <button
                type="button"
                onClick={() => {
                  setDestinationFolder("");
                  setBanner(null);
                }}
                disabled={busy}
                className="fn-btn fn-btn-ghost"
              >
                {t.organize.resetDestination}
              </button>
            )}
          </div>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          <div>
            <label
              htmlFor="organize-mode"
              className="block text-[13.5px] font-medium mb-1.5"
              style={{ color: "var(--text-secondary)" }}
            >
              {t.organize.modeLabel}
            </label>
            <select
              id="organize-mode"
              className="fn-select"
              value={mode}
              onChange={(e) => setMode(e.target.value as OrganizeMode)}
            >
              <option value="by_type">{t.organize.modeByType}</option>
              <option value="by_date">{t.organize.modeByDate}</option>
              <option value="direct">{t.organize.modeDirect}</option>
            </select>
          </div>

          <div>
            <label
              htmlFor="organize-conflict"
              className="block text-[13.5px] font-medium mb-1.5"
              style={{ color: "var(--text-secondary)" }}
            >
              {t.organize.conflictLabel}
            </label>
            <select
              id="organize-conflict"
              className="fn-select"
              value={conflictStrategy}
              onChange={(e) =>
                setConflictStrategy(e.target.value as ConflictStrategy)
              }
            >
              <option value="rename">{t.organize.conflictRename}</option>
              <option value="skip">{t.organize.conflictSkip}</option>
            </select>
          </div>
        </div>

        {showDirectModeDestinationHint && (
          <div
            role="note"
            className="px-3.5 py-2.5 rounded-lg flex items-start gap-2.5 text-[13.5px]"
            style={{
              backgroundColor: "var(--status-warning-bg)",
              color: "var(--status-warning)",
              border: "1px solid var(--border-color)",
            }}
          >
            <Info className="w-4 h-4 mt-0.5 shrink-0" />
            <span>{t.organize.directModeNeedsDestHint}</span>
          </div>
        )}

        {(!source || isFolderOrDirInputActive) && (
          <label className="inline-flex items-center gap-2.5 cursor-pointer min-h-[38px] w-fit">
            <input
              type="checkbox"
              checked={includeSubfolders}
              onChange={(e) => setIncludeSubfolders(e.target.checked)}
              className="w-4 h-4 rounded accent-[var(--accent)]"
            />
            <span
              className="text-[14px]"
              style={{ color: "var(--text-secondary)" }}
            >
              {t.organize.includeSubfolders}
            </span>
          </label>
        )}
      </section>

      {/* Live Preview Table */}
      <section
        className="rounded-xl overflow-hidden flex flex-col"
        style={{ backgroundColor: "var(--bg-surface)" }}
      >
        <div
          className="px-5 py-3.5 flex flex-wrap items-center justify-between gap-2 border-b"
          style={{ borderColor: "var(--border-color)" }}
        >
          <h3 className="text-[15px] font-semibold m-0">
            {t.organize.previewHeading}
          </h3>

          {preview && preview.items.length > 0 && (
            <div className="flex flex-wrap items-center gap-3 text-[13.5px] tabular-nums">
              <span
                className="font-medium"
                style={{ color: "var(--text-primary)" }}
              >
                {t.common.selectedOfTotal(selectedCount, totalMovableCount)}
              </span>

              {preview.conflictCount > 0 && (
                <span
                  className="px-2.5 py-0.5 rounded-md font-medium"
                  style={{
                    backgroundColor: "var(--status-warning-bg)",
                    color: "var(--status-warning)",
                  }}
                >
                  {t.organize.conflictsFound(preview.conflictCount)}
                </span>
              )}

              {preview.skippedProtectedCount > 0 && (
                <span style={{ color: "var(--text-muted)" }}>
                  {t.organize.skippedProtected(preview.skippedProtectedCount)}
                </span>
              )}
            </div>
          )}
        </div>

        {/* Category Filter Chips & Quick Select All / Clear Selection Bar */}
        {preview && preview.items.length > 0 && (
          <div
            className="px-5 py-3 flex flex-wrap items-center justify-between gap-3 border-b"
            style={{ borderColor: "var(--border-color)" }}
          >
            <div
              className="flex flex-wrap items-center gap-1.5"
              role="tablist"
              aria-label="Category filter"
            >
              <button
                type="button"
                role="tab"
                aria-selected={activeCategory === "all"}
                onClick={() => setActiveCategory("all")}
                className="min-h-[34px] px-3 rounded-lg text-[13.5px] font-medium cursor-pointer inline-flex items-center gap-1.5 tabular-nums transition-opacity"
                style={{
                  backgroundColor:
                    activeCategory === "all"
                      ? "var(--accent)"
                      : "var(--bg-elevated)",
                  color:
                    activeCategory === "all"
                      ? "var(--accent-fg)"
                      : "var(--text-secondary)",
                  border:
                    activeCategory === "all"
                      ? "1px solid transparent"
                      : "1px solid var(--border-color)",
                }}
              >
                <span>{t.organize.filterAll}</span>
                <span className="opacity-85">({preview.items.length})</span>
              </button>

              {categoryCounts.map(([category, count]) => {
                const isSelected = activeCategory === category;
                return (
                  <button
                    key={category}
                    type="button"
                    role="tab"
                    aria-selected={isSelected}
                    onClick={() => setActiveCategory(category)}
                    className="min-h-[34px] px-3 rounded-lg text-[13.5px] font-medium cursor-pointer inline-flex items-center gap-1.5 tabular-nums transition-opacity"
                    style={{
                      backgroundColor: isSelected
                        ? "var(--accent)"
                        : "var(--bg-elevated)",
                      color: isSelected
                        ? "var(--accent-fg)"
                        : "var(--text-secondary)",
                      border: isSelected
                        ? "1px solid transparent"
                        : "1px solid var(--border-color)",
                    }}
                  >
                    <span>{formatCategoryChipLabel(category)}</span>
                    <span className="opacity-85">({count})</span>
                  </button>
                );
              })}
            </div>

            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={handleSelectAllVisible}
                disabled={allVisibleSelected || visibleMovablePaths.length === 0}
                className="fn-btn fn-btn-secondary min-h-[34px] px-3 text-[13px]"
              >
                {t.common.selectAll}
              </button>
              <button
                type="button"
                onClick={handleClearSelection}
                disabled={selectedCount === 0}
                className="fn-btn fn-btn-ghost min-h-[34px] px-3 text-[13px]"
              >
                {t.common.clearSelection}
              </button>
            </div>
          </div>
        )}

        {!preview ? (
          <div
            className="py-14 px-6 text-center text-[14.5px]"
            style={{ color: "var(--text-muted)" }}
          >
            <div>{t.organize.emptyPreview}</div>
            <div className="mt-1 text-[13px]">{t.organize.dropHint}</div>
          </div>
        ) : preview.items.length === 0 ? (
          <div
            className="py-14 px-6 text-center text-[14.5px]"
            style={{ color: "var(--text-secondary)" }}
          >
            {showDirectModeDestinationHint
              ? t.organize.directModeNeedsDestHint
              : t.organize.alreadyClean}
          </div>
        ) : (
          <div className="overflow-x-auto max-h-[360px] overflow-y-auto">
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
                      checked={allVisibleSelected}
                      disabled={visibleMovablePaths.length === 0}
                      onChange={handleToggleVisibleHeader}
                      className="w-4 h-4 rounded accent-[var(--accent)] cursor-pointer"
                    />
                  </th>
                  <th className="py-2.5 px-4 font-medium">
                    {t.organize.colFile}
                  </th>
                  <th className="py-2.5 px-2 w-8" aria-hidden="true" />
                  <th className="py-2.5 px-4 font-medium">
                    {t.organize.colDestination}
                  </th>
                  <th className="py-2.5 px-4 font-medium">
                    {t.organize.colNote}
                  </th>
                </tr>
              </thead>
              <tbody>
                {filteredItems.map((item) => {
                  const isMovable = item.destinationPath !== null;
                  const isChecked =
                    isMovable && selectedPaths.has(item.sourcePath);
                  return (
                    <tr
                      key={item.sourcePath}
                      onClick={() => {
                        if (isMovable) toggleRow(item.sourcePath);
                      }}
                      className={`border-b last:border-b-0 ${
                        isMovable ? "cursor-pointer" : ""
                      } ${!isChecked ? "opacity-55" : ""}`}
                      style={{ borderColor: "var(--border-color)" }}
                    >
                      <td
                        className="py-2.5 px-4"
                        onClick={(e) => e.stopPropagation()}
                      >
                        <input
                          type="checkbox"
                          checked={isChecked}
                          disabled={!isMovable}
                          onChange={() => toggleRow(item.sourcePath)}
                          aria-label={item.relativeBefore}
                          className="w-4 h-4 rounded accent-[var(--accent)] cursor-pointer disabled:cursor-not-allowed"
                        />
                      </td>
                      <td
                        className="py-2.5 px-4 truncate max-w-[240px]"
                        title={item.relativeBefore}
                      >
                        {item.relativeBefore}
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
                          color:
                            item.status === "skipped_conflict" || !isChecked
                              ? "var(--text-muted)"
                              : "var(--text-primary)",
                        }}
                        title={item.destinationPath ?? item.relativeAfter}
                      >
                        {item.relativeAfter}
                      </td>
                      <td className="py-2.5 px-4 whitespace-nowrap text-[13px]">
                        {item.status === "ready" && (
                          <span
                            style={{
                              color: isChecked
                                ? "var(--status-success)"
                                : "var(--text-muted)",
                            }}
                          >
                            {t.organize.noteReady}
                          </span>
                        )}
                        {item.status === "auto_renamed" && (
                          <span
                            style={{
                              color: isChecked
                                ? "var(--status-warning)"
                                : "var(--text-muted)",
                            }}
                          >
                            {t.organize.noteAutoRenamed}
                          </span>
                        )}
                        {item.status === "skipped_conflict" && (
                          <span style={{ color: "var(--text-muted)" }}>
                            {t.organize.noteSkippedConflict}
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
