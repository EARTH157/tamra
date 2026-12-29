import React from "react";
import { Search } from "lucide-react";
import type { Strings } from "../i18n";

export interface PaletteItem {
  id: string;
  label: string;
  category: string;
  action: () => void;
}

interface Props {
  open: boolean;
  strings: Strings;
  items: PaletteItem[];
  onClose: () => void;
}

export function CommandPalette({ open, strings, items, onClose }: Props) {
  const [query, setQuery] = React.useState("");
  const [activeIdx, setActiveIdx] = React.useState(0);
  const inputRef = React.useRef<HTMLInputElement>(null);

  React.useEffect(() => {
    if (open) {
      setQuery("");
      setActiveIdx(0);
      setTimeout(() => inputRef.current?.focus(), 0);
    }
  }, [open]);

  if (!open) return null;

  const q = query.trim().toLowerCase();
  const filtered = q
    ? items.filter(
        (it) => it.label.toLowerCase().includes(q) || it.category.toLowerCase().includes(q),
      )
    : items;

  const runSelected = (idx: number) => {
    const it = filtered[idx];
    if (it) {
      it.action();
      onClose();
    }
  };

  return (
    <div
      className="modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label={strings.paletteTitle}
      onClick={onClose}
    >
      <div
        className="modal-panel"
        style={{ maxWidth: 540, alignSelf: "flex-start", marginTop: "10vh" }}
        onClick={(e) => e.stopPropagation()}
      >
        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: 8,
            padding: "12px 14px",
            borderBottom: "1px solid var(--border-hairline)",
          }}
        >
          <Search size={16} style={{ color: "var(--ink-muted)" }} aria-hidden="true" />
          <input
            ref={inputRef}
            style={{
              flex: 1,
              border: "none",
              outline: "none",
              background: "transparent",
              fontSize: 14,
            }}
            placeholder={strings.palettePlaceholder}
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setActiveIdx(0);
            }}
            onKeyDown={(e) => {
              if (e.key === "Escape") onClose();
              else if (e.key === "ArrowDown") {
                e.preventDefault();
                setActiveIdx((i) => Math.min(filtered.length - 1, i + 1));
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setActiveIdx((i) => Math.max(0, i - 1));
              } else if (e.key === "Enter") {
                e.preventDefault();
                runSelected(activeIdx);
              }
            }}
          />
        </div>
        <div className="modal-body" style={{ padding: 8, maxHeight: 340, gap: 2 }}>
          {filtered.length === 0 ? (
            <div style={{ padding: 14, fontSize: 13, color: "var(--ink-muted)" }}>
              {strings.noPaletteResults}
            </div>
          ) : (
            filtered.map((it, idx) => (
              <button
                key={it.id}
                type="button"
                className={`palette-item ${idx === activeIdx ? "active" : ""}`}
                onClick={() => runSelected(idx)}
              >
                <span style={{ fontWeight: 500 }}>{it.label}</span>
                <span style={{ fontSize: 11, color: "var(--ink-muted)" }}>{it.category}</span>
              </button>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
