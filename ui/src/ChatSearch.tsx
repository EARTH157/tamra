import { Folder, MessageSquare, Search, SlidersHorizontal, Zap } from "lucide-react";
import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { api } from "./api";
import { useT } from "./i18n";
import Modal from "./Modal";
import { GROUPS, PER_GROUP, type PaletteItem, rankItems } from "./palette";
import type { Chat, ChatMatch, Project, SettingsTab } from "./types";

/** How long typing must pause before the core is asked, and how many recent chats show first. */
const DEBOUNCE_MS = 150;
const RECENT = 8;

type Props = {
  /** Every chat, newest activity first: the recent ones show before anything is typed. */
  chats: Chat[];
  projects: Project[];
  onOpen: (id: number) => void;
  onOpenProject: (id: number) => void;
  onOpenSettings: (tab: SettingsTab) => void;
  /** New chat, New project, Switch theme: built by the app, which can run them. */
  actions: PaletteItem[];
  onClose: () => void;
};

const optionId = (row: PaletteItem) => `palette-${row.id.replace(/[^\w-]/g, "-")}`;
const SETTINGS_TABS: SettingsTab[] = ["model", "general", "style"];
const ICONS = { chats: MessageSquare, projects: Folder, settings: SlidersHorizontal, actions: Zap };

/** The command palette (Ctrl+K): chats (by title or message), projects, settings and actions. */
export default function ChatSearch({ chats, projects, onOpen, onOpenProject, onOpenSettings, actions, onClose }: Props) {
  const t = useT();
  const [query, setQuery] = useState("");
  const [found, setFound] = useState<ChatMatch[] | null>(null); // null: nothing typed yet
  const [failed, setFailed] = useState(false);
  const [active, setActive] = useState(0);
  const seq = useRef(0); // only the newest search shows when it answers

  const wanted = query.trim();
  useEffect(() => {
    const mine = ++seq.current;
    if (!wanted) {
      setFound(null);
      setFailed(false);
      return;
    }
    const timer = window.setTimeout(() => {
      api<{ chats: ChatMatch[] }>("GET", `/api/chats/search?q=${encodeURIComponent(wanted)}`)
        .then((result) => {
          if (mine !== seq.current) return;
          setFound(result.chats);
          setFailed(false);
        })
        .catch(() => {
          if (mine === seq.current) setFailed(true);
        });
    }, DEBOUNCE_MS);
    return () => window.clearTimeout(timer);
  }, [wanted]);

  const chatRows: ChatMatch[] = found ?? chats.slice(0, RECENT).map((chat) => ({ ...chat, match: null }));
  const chatItems: PaletteItem[] = chatRows.slice(0, PER_GROUP).map((chat) => ({
    id: `chat:${chat.id}`,
    group: "chats",
    label: chat.title || t("chatList.untitled"),
    detail: chat.match ?? projects.find((p) => p.id === chat.project_id)?.name,
    run: () => onOpen(chat.id),
  }));
  const others: PaletteItem[] = [
    ...projects.map((project): PaletteItem => ({
      id: `project:${project.id}`,
      group: "projects",
      label: project.name,
      detail: project.folder_path,
      run: () => onOpenProject(project.id),
    })),
    ...SETTINGS_TABS.map((tab): PaletteItem => ({
      id: `settings:${tab}`,
      group: "settings",
      label: t(`settings.tab.${tab}`),
      keys: tab === "model" ? "Ctrl+," : undefined,
      run: () => onOpenSettings(tab),
    })),
    ...actions,
  ];
  // The core already searched the chats (titles and messages); the rest is matched here.
  const rows = [...chatItems, ...rankItems(wanted, others)];
  useEffect(() => setActive(0), [found, wanted]);
  const activeId = rows[active] ? optionId(rows[active]) : undefined;
  useEffect(() => {
    // jsdom has no scrollIntoView
    if (activeId) document.getElementById(activeId)?.scrollIntoView?.({ block: "nearest" });
  }, [activeId]);

  function run(row: PaletteItem | undefined) {
    if (!row) return;
    onClose();
    row.run();
  }

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      setActive((i) => (rows.length ? (i + step + rows.length) % rows.length : 0));
    } else if (event.key === "Enter" && !event.nativeEvent.isComposing) {
      event.preventDefault();
      run(rows[active]);
    }
  }

  return (
    <Modal labelledBy="chat-search-title" onClose={onClose}>
      <h2 id="chat-search-title" className="chat-search-title">
        {t("search.title")}
      </h2>
      <div className="chat-search-field">
        <Search size={16} aria-hidden="true" />
        <input
          data-autofocus
          type="search"
          role="combobox"
          aria-expanded="true"
          aria-controls="chat-search-results"
          aria-activedescendant={activeId}
          aria-label={t("search.title")}
          placeholder={t("search.placeholder")}
          value={query}
          maxLength={200}
          onChange={(event) => setQuery(event.target.value)}
          onKeyDown={onKeyDown}
        />
      </div>
      {failed && <p className="chat-search-label">{t("search.failed")}</p>}
      {rows.length === 0 ? (
        <p className="chat-search-empty">{t("search.none", { query: wanted })}</p>
      ) : (
        <ul id="chat-search-results" className="chat-search-results" role="listbox" aria-label={t("search.title")}>
          {GROUPS.filter((group) => rows.some((row) => row.group === group)).map((group) => (
            <li key={group} role="group" aria-labelledby={`palette-group-${group}`}>
              <p id={`palette-group-${group}`} className="palette-group">
                {group === "chats" && found === null ? t("search.recent") : t(`palette.${group}`)}
              </p>
              <ul role="presentation">
                {rows.map((row, i) => {
                  if (row.group !== group) return null;
                  const Icon = ICONS[row.group];
                  return (
                    <li
                      key={row.id}
                      id={optionId(row)}
                      role="option"
                      aria-selected={i === active}
                      className={i === active ? "active" : undefined}
                      onMouseMove={() => setActive(i)}
                      onClick={() => run(row)}
                    >
                      <Icon size={15} aria-hidden="true" />
                      <span className="chat-search-text">
                        <span className="chat-search-row-head">
                          <span className="chat-search-name">{row.label}</span>
                        </span>
                        {row.detail && <span className="chat-search-match">{row.detail}</span>}
                      </span>
                      {row.keys && <kbd>{row.keys}</kbd>}
                    </li>
                  );
                })}
              </ul>
            </li>
          ))}
        </ul>
      )}
      <p className="chat-search-foot">{t("search.keys")}</p>
    </Modal>
  );
}
