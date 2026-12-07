/** How much of a passage the preview shows. */
export const PREVIEW_CHARS = 280;
const WIDTH = 340; // matches .cite-preview in styles.css
const ROOM_BELOW = 200; // about the tallest preview

/** A passage on one line, cut at `max` characters with an ellipsis. */
export function excerpt(text: string, max = PREVIEW_CHARS): string {
  const chars = Array.from(text.replace(/\s+/g, " ").trim()); // by code point: no split surrogate pair
  return chars.length <= max ? chars.join("") : `${chars.slice(0, max - 1).join("").trimEnd()}…`;
}

type Props = {
  file: string;
  label: string;
  text: string;
  /** The chip it belongs to: the preview opens below it, or above when there is no room. */
  anchor: HTMLElement;
  onEnter: () => void;
  onLeave: () => void;
};

/** A citation's source at a glance: shown while the pointer or focus is on its chip. */
export default function CitePreview({ file, label, text, anchor, onEnter, onLeave }: Props) {
  const rect = anchor.getBoundingClientRect();
  const below = rect.bottom + ROOM_BELOW < window.innerHeight;
  const style = {
    left: Math.max(8, Math.min(rect.left, window.innerWidth - WIDTH - 8)),
    ...(below ? { top: rect.bottom + 8 } : { bottom: window.innerHeight - rect.top + 8 }),
  };
  return (
    <div id="cite-preview" className="cite-preview" role="tooltip" style={style} onMouseEnter={onEnter} onMouseLeave={onLeave}>
      <div className="cite-preview-head">
        <span className="cite-preview-file">{file}</span>
        {label && <span className="cite-preview-label">{label}</span>}
      </div>
      <p className="cite-preview-text">{excerpt(text)}</p>
    </div>
  );
}
