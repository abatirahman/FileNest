import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { ChevronLeft, ChevronRight, X } from "lucide-react";
import type { PDFDocumentProxy } from "pdfjs-dist";
import { vaultPreviewBytes, vaultTouchActivity } from "../lib/api";
import type { VaultEntry } from "../lib/types";
import type { TranslationSchema } from "../i18n/translations";

interface VaultPreviewModalProps {
  vaultId: string;
  entry: VaultEntry;
  onClose: () => void;
  t: TranslationSchema;
}

export function isEntryPreviewable(mimeType: string): boolean {
  return (
    mimeType === "image/png" ||
    mimeType === "image/jpeg" ||
    mimeType === "image/webp" ||
    mimeType === "image/gif" ||
    mimeType === "application/pdf" ||
    mimeType.startsWith("text/") ||
    mimeType === "application/json"
  );
}

export function VaultPreviewModal({
  vaultId,
  entry,
  onClose,
  t,
}: VaultPreviewModalProps) {
  const [loading, setLoading] = useState<boolean>(true);
  const [error, setError] = useState<string | null>(null);
  const [imageUrl, setImageUrl] = useState<string | null>(null);
  const [textContent, setTextContent] = useState<string | null>(null);

  const [pdfDoc, setPdfDoc] = useState<PDFDocumentProxy | null>(null);
  const [pageNumber, setPageNumber] = useState<number>(1);
  const [totalPages, setTotalPages] = useState<number>(0);

  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const rawBufferRef = useRef<Uint8Array | null>(null);

  // Close on Escape key
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose]);

  // Load decrypted bytes strictly into memory — zero temp files written to disk
  useEffect(() => {
    let cancelled = false;
    let createdObjectUrl: string | null = null;
    let activePdf: PDFDocumentProxy | null = null;

    setLoading(true);
    setError(null);
    setImageUrl(null);
    setTextContent(null);
    setPdfDoc(null);

    vaultPreviewBytes(vaultId, entry.id)
      .then(async (arrayBuf) => {
        const bytes = new Uint8Array(arrayBuf);
        rawBufferRef.current = bytes;

        if (cancelled) {
          bytes.fill(0);
          return;
        }

        if (entry.mimeType.startsWith("image/")) {
          const blob = new Blob([bytes], { type: entry.mimeType });
          createdObjectUrl = URL.createObjectURL(blob);
          setImageUrl(createdObjectUrl);
        } else if (entry.mimeType === "application/pdf") {
          const pdfjsLib = await import("pdfjs-dist");
          pdfjsLib.GlobalWorkerOptions.workerSrc = new URL(
            "pdfjs-dist/build/pdf.worker.min.mjs",
            import.meta.url
          ).toString();
          const pdfCopy = bytes.slice();
          const loadingTask = pdfjsLib.getDocument({ data: pdfCopy });
          activePdf = await loadingTask.promise;
          if (cancelled) {
            await activePdf.destroy();
            return;
          }
          setPdfDoc(activePdf);
          setTotalPages(activePdf.numPages);
          setPageNumber(1);
        } else {
          const decoded = new TextDecoder("utf-8", { fatal: false }).decode(
            bytes
          );
          setTextContent(decoded);
        }
      })
      .catch((err) => {
        if (!cancelled) {
          setError(String(err));
        }
      })
      .finally(() => {
        if (!cancelled) {
          setLoading(false);
        }
      });

    return () => {
      cancelled = true;
      if (createdObjectUrl) {
        URL.revokeObjectURL(createdObjectUrl);
      }
      if (activePdf) {
        void activePdf.destroy();
      }
      if (rawBufferRef.current) {
        rawBufferRef.current.fill(0);
        rawBufferRef.current = null;
      }
    };
  }, [vaultId, entry]);

  // Render active PDF page onto canvas in memory
  useEffect(() => {
    if (!pdfDoc || !canvasRef.current) return;
    let cancelled = false;

    pdfDoc.getPage(pageNumber).then((page) => {
      if (cancelled || !canvasRef.current) return;
      const dpr = window.devicePixelRatio || 1;
      const baseViewport = page.getViewport({ scale: 1.25 });
      const renderViewport = page.getViewport({ scale: 1.25 * dpr });

      const canvas = canvasRef.current;
      const ctx = canvas.getContext("2d");
      if (!ctx) return;

      canvas.width = Math.floor(renderViewport.width);
      canvas.height = Math.floor(renderViewport.height);
      canvas.style.width = `${Math.floor(baseViewport.width)}px`;
      canvas.style.height = `${Math.floor(baseViewport.height)}px`;

      void page.render({
        canvasContext: ctx,
        viewport: renderViewport,
      }).promise;
    });

    return () => {
      cancelled = true;
    };
  }, [pdfDoc, pageNumber]);

  const changePdfPage = (delta: number) => {
    void vaultTouchActivity(vaultId);
    setPageNumber((prev) => Math.min(totalPages, Math.max(1, prev + delta)));
  };

  return createPortal(
    <div
      role="dialog"
      aria-modal="true"
      aria-label={entry.originalName}
      className="fn-modal-overlay"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        className="fn-modal-card rounded-xl flex flex-col overflow-hidden shadow-2xl"
        style={{ maxWidth: "896px" }}
      >
        <header
          className="px-5 py-3.5 flex items-center justify-between gap-3 border-b"
          style={{ borderColor: "var(--border-color)" }}
        >
          <div className="min-w-0">
            <h3 className="text-[15px] font-semibold m-0 truncate">
              {entry.originalName}
            </h3>
            <div
              className="text-[12.5px]"
              style={{ color: "var(--text-muted)" }}
            >
              {t.vaults.previewModalTitle}
            </div>
          </div>

          <div className="flex items-center gap-2">
            {pdfDoc && totalPages > 1 && (
              <div className="flex items-center gap-1.5 mr-2 tabular-nums text-[13.5px]">
                <button
                  type="button"
                  onClick={() => changePdfPage(-1)}
                  disabled={pageNumber <= 1}
                  className="fn-btn fn-btn-secondary px-2.5"
                  aria-label="Previous page"
                >
                  <ChevronLeft className="w-4 h-4" />
                </button>
                <span className="px-2">
                  {pageNumber} / {totalPages}
                </span>
                <button
                  type="button"
                  onClick={() => changePdfPage(1)}
                  disabled={pageNumber >= totalPages}
                  className="fn-btn fn-btn-secondary px-2.5"
                  aria-label="Next page"
                >
                  <ChevronRight className="w-4 h-4" />
                </button>
              </div>
            )}

            <button
              type="button"
              onClick={onClose}
              className="fn-btn fn-btn-secondary px-3"
              aria-label={t.common.close}
            >
              <X className="w-4 h-4" />
              <span>{t.common.close}</span>
            </button>
          </div>
        </header>

        <div
          className="flex-1 overflow-auto p-5 flex items-center justify-center"
          style={{ backgroundColor: "var(--bg-surface)" }}
        >
          {loading && (
            <div
              className="py-16 text-[14.5px]"
              style={{ color: "var(--text-muted)" }}
            >
              {t.common.loading}
            </div>
          )}

          {error && (
            <div
              className="py-12 px-6 text-center text-[14.5px]"
              style={{ color: "var(--status-danger)" }}
            >
              {error}
            </div>
          )}

          {!loading && !error && imageUrl && (
            <img
              src={imageUrl}
              alt={entry.originalName}
              className="max-w-full max-h-[70vh] object-contain rounded-lg"
            />
          )}

          {!loading && !error && textContent !== null && (
            <pre
              className="w-full max-h-[70vh] overflow-auto p-4 rounded-lg text-[13.5px] leading-relaxed whitespace-pre-wrap break-words select-text m-0"
              style={{
                backgroundColor: "var(--bg-input)",
                color: "var(--text-primary)",
              }}
            >
              {textContent}
            </pre>
          )}

          {!loading && !error && pdfDoc && (
            <div className="overflow-auto max-h-[72vh] flex justify-center w-full">
              <canvas
                ref={canvasRef}
                className="rounded shadow-md bg-white"
              />
            </div>
          )}
        </div>
      </div>
    </div>,
    document.body
  );
}
