import React from "react";
import { ZoomIn, ZoomOut, Download, X, AlertTriangle, FileText } from "lucide-react";
import { formatLocation, type Strings } from "../i18n";
import type {
  AttributionMatch,
  FilePreview,
  ResolvedLang,
  SourceRecord,
} from "../types";

interface Props {
  strings: Strings;
  lang: ResolvedLang;
  activeSource: SourceRecord | null;
  filePreview: FilePreview | null;
  attributionMatches: AttributionMatch[];
  onClose: () => void;
  onExportCurrent: () => void;
}

function highlightMatches(text: string, query: string): React.ReactNode {
  const q = query.trim();
  if (!q) return text;
  const escaped = q.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const parts = text.split(new RegExp(`(${escaped})`, "gi"));
  return parts.map((part, i) =>
    part.toLowerCase() === q.toLowerCase() ? (
      <mark key={i} className="find-mark">{part}</mark>
    ) : (
      part
    ),
  );
}

export function SourceInspector({
  strings,
  lang,
  activeSource,
  filePreview,
  attributionMatches,
  onClose,
  onExportCurrent,
}: Props) {
  const [zoom, setZoom] = React.useState(100);
  const [findText, setFindText] = React.useState("");

  const title = activeSource?.rel_path ?? filePreview?.rel_path ?? strings.inspectorTitle;
  const subtitle = activeSource
    ? `[${activeSource.n}] · ${formatLocation(activeSource.location, lang) || strings.sourceQuote}`
    : filePreview
      ? `${filePreview.file_kind.toUpperCase()} · ${strings.openFilePreview}`
      : "";

  const statusLabel = (s: string) => {
    if (s === "exact") return strings.verdictExact;
    if (s === "strong") return strings.verdictStrong;
    if (s === "partial") return strings.verdictPartial;
    if (s === "weak") return strings.verdictWeak;
    return strings.verdictNone;
  };

  return (
    <aside className="inspector" aria-label={strings.inspectorTitle}>
      <div className="inspector-head">
        <div className="inspector-title-group">
          <span className="inspector-file" title={title}>{title}</span>
          {subtitle && <span className="inspector-sub">{subtitle}</span>}
        </div>
        <button
          type="button"
          className="btn btn-ghost btn-sm"
          aria-label={strings.closeBtn}
          onClick={onClose}
        >
          <X size={16} aria-hidden="true" />
        </button>
      </div>

      <div className="inspector-controls">
        <input
          type="search"
          className="inspector-find"
          placeholder={strings.findInDoc}
          value={findText}
          onChange={(e) => setFindText(e.target.value)}
        />
        <button
          type="button"
          className="btn btn-ghost btn-sm"
          aria-label="Zoom out"
          onClick={() => setZoom((z) => Math.max(80, z - 10))}
        >
          <ZoomOut size={14} aria-hidden="true" />
        </button>
        <span className="mono" style={{ fontSize: 11.5, color: "var(--ink-secondary)" }}>
          {zoom}%
        </span>
        <button
          type="button"
          className="btn btn-ghost btn-sm"
          aria-label="Zoom in"
          onClick={() => setZoom((z) => Math.min(140, z + 10))}
        >
          <ZoomIn size={14} aria-hidden="true" />
        </button>
      </div>

      <div className="inspector-scroll">
        {attributionMatches.length > 0 && (
          <div style={{ display: "flex", flexDirection: "column", gap: 8, marginBottom: 14 }}>
            {attributionMatches.map((m, idx) => (
              <div
                key={idx}
                className="paper-sheet"
                style={{ padding: 12, fontSize: 12.5 }}
              >
                <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 6, marginBottom: 6 }}>
                  <strong>[{m.n}] {m.file}</strong>
                  <span className={`verdict-pill ${m.status}`}>
                    {statusLabel(m.status)} · {Math.round(m.score * 100)}%
                  </span>
                </div>
                <span className="source-highlight">{m.quote}</span>
                {m.number_warnings.length > 0 && (
                  <div className="num-warning">
                    <AlertTriangle size={12} style={{ marginRight: 5, verticalAlign: "middle" }} aria-hidden="true" />
                    {strings.numberMismatchLabel}: {m.number_warnings.join(", ")}
                  </div>
                )}
              </div>
            ))}
          </div>
        )}

        {activeSource || filePreview ? (
          <div
            className="paper-sheet"
            style={{ fontSize: `${(13.5 * zoom) / 100}px` }}
          >
            {activeSource && (
              <div style={{ marginBottom: filePreview ? 16 : 0 }}>
                <div style={{ fontSize: 11, fontWeight: 700, textTransform: "uppercase", color: "var(--ink-muted)", marginBottom: 6 }}>
                  {strings.sourceQuote} [{activeSource.n}]
                </div>
                <span className="source-highlight">
                  {highlightMatches(activeSource.text, findText)}
                </span>
              </div>
            )}
            {filePreview && (
              <div>
                <div style={{ fontSize: 11, fontWeight: 700, textTransform: "uppercase", color: "var(--ink-muted)", marginBottom: 6 }}>
                  {strings.openFilePreview}
                </div>
                <div>{highlightMatches(filePreview.content, findText)}</div>
                {filePreview.truncated && (
                  <div style={{ marginTop: 10, fontSize: 12, color: "var(--ink-muted)" }}>
                    {strings.truncatedPreview}
                  </div>
                )}
              </div>
            )}
          </div>
        ) : (
          <div
            style={{
              height: "100%",
              minHeight: 220,
              display: "flex",
              flexDirection: "column",
              alignItems: "center",
              justifyContent: "center",
              textAlign: "center",
              gap: 8,
              color: "var(--ink-muted)",
              padding: 20,
            }}
          >
            <FileText size={28} aria-hidden="true" />
            <div style={{ fontSize: 13 }}>{strings.inspectorEmpty}</div>
          </div>
        )}
      </div>

      <div className="inspector-foot">
        <span style={{ fontSize: 11.5, color: "var(--ink-muted)" }}>
          {strings.matchBadge}: Stage 1 + 2
        </span>
        <button type="button" className="btn btn-primary btn-sm" onClick={onExportCurrent}>
          <Download size={13} aria-hidden="true" />
          {strings.exportWithCitations}
        </button>
      </div>
    </aside>
  );
}
