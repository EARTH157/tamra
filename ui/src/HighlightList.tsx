import { Bookmark, ChevronDown, ChevronRight, Copy, MoreHorizontal, Trash2 } from "lucide-react";
import { useRef, useState } from "react";
import { withoutMarkers } from "./citations";
import ConfirmDialog from "./ConfirmDialog";
import { getLanguage, useT } from "./i18n";
import RowMenu from "./RowMenu";
import type { SavedHighlight } from "./types";

type Props = {
  highlights: SavedHighlight[];
  /** Open the highlight's chat at the highlight; only offered while the chat exists. */
  onOpen: (highlight: SavedHighlight) => void;
  /** Delete it in the core; reject with an Error to show its message in the dialog. */
  onDelete: (highlight: SavedHighlight) => Promise<void>;
};

type MenuState = { id: number; above: number; below: number; left: number };

const MENU_GAP = 3; // the menu starts this far right of the button's left edge

/** The sidebar's highlights, newest first: open one at its chat, copy it, or delete it. */
export default function HighlightList({ highlights, onOpen, onDelete }: Props) {
  const t = useT();
  const [open, setOpen] = useState(true); // shortcut: not saved; save it if people want it to stay
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [deleting, setDeleting] = useState<SavedHighlight | null>(null);
  const trigger = useRef<HTMLElement | null>(null);
  const menuHighlight = highlights.find((highlight) => highlight.id === menu?.id);

  function openMenu(id: number, button: HTMLElement) {
    if (menu?.id === id) {
      setMenu(null);
      return;
    }
    trigger.current = button;
    const rect = button.getBoundingClientRect();
    setMenu({ id, above: rect.top, below: rect.bottom, left: rect.left + MENU_GAP });
  }

  function closeMenu(refocus: boolean) {
    setMenu(null);
    if (refocus) trigger.current?.focus();
  }

  return (
    <section className="highlights">
      <button
        type="button"
        className="highlights-head"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        {open ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
        <Bookmark size={16} />
        <span className="highlights-title">{t("highlights.title")}</span>
        <span className="project-count">{highlights.length}</span>
      </button>
      {open &&
        (highlights.length === 0 ? (
          <p className="project-empty">{t("highlights.empty")}</p>
        ) : (
          <ul className="highlights-list">
            {highlights.map((highlight) => {
              const gone = highlight.chat_id === null || highlight.message_id === null;
              const body = (
                <>
                  <span className="highlight-text">{withoutMarkers(highlight.text)}</span>
                  <span className="highlight-meta">
                    {gone ? t("highlights.chatDeleted") : highlight.chat_title || t("chatList.untitled")}
                    {" · "}
                    {new Date(highlight.created_at).toLocaleDateString(getLanguage())}
                  </span>
                </>
              );
              return (
                <li key={highlight.id} className="highlight">
                  {gone ? (
                    <div className="highlight-body">{body}</div>
                  ) : (
                    <button type="button" className="highlight-body" onClick={() => onOpen(highlight)}>
                      {body}
                    </button>
                  )}
                  <button
                    type="button"
                    className="icon-button row-more"
                    aria-label={t("highlights.options")}
                    aria-haspopup="menu"
                    aria-expanded={menu?.id === highlight.id}
                    onClick={(event) => openMenu(highlight.id, event.currentTarget)}
                  >
                    <MoreHorizontal size={16} />
                  </button>
                </li>
              );
            })}
          </ul>
        ))}
      {menu && menuHighlight && (
        <RowMenu
          above={menu.above}
          below={menu.below}
          left={menu.left}
          label={t("highlights.options")}
          onClose={closeMenu}
        >
          <button
            type="button"
            role="menuitem"
            className="menu-item"
            onClick={() => {
              setMenu(null);
              // Some web views refuse clipboard writes; there is nothing else to do then.
              navigator.clipboard?.writeText(withoutMarkers(menuHighlight.text)).catch(() => undefined);
            }}
          >
            <Copy size={16} />
            {t("chat.copy")}
          </button>
          <button
            type="button"
            role="menuitem"
            className="menu-item danger"
            onClick={() => {
              setMenu(null);
              setDeleting(menuHighlight);
            }}
          >
            <Trash2 size={16} />
            {t("highlights.delete")}
          </button>
        </RowMenu>
      )}
      {deleting && (
        <ConfirmDialog
          title={t("highlights.deleteTitle")}
          text={t("highlights.deleteText")}
          confirmLabel={t("highlights.deleteConfirm")}
          danger
          onConfirm={async () => {
            await onDelete(deleting);
            setDeleting(null);
          }}
          onCancel={() => setDeleting(null)}
        />
      )}
    </section>
  );
}
