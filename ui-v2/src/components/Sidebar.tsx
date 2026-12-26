import React from "react";
import {
  Plus,
  RefreshCw,
  FolderOpen,
  Lock,
  MessageSquare,
  Highlighter,
  Settings as SettingsIcon,
  ShieldCheck,
  Cloud,
  Trash2,
  Search,
  Upload,
} from "lucide-react";
import type { Strings } from "../i18n";
import type {
  Chat,
  FileRecord,
  Highlight,
  WorkspaceMode,
  WorkspaceSummary,
} from "../types";

interface Props {
  strings: Strings;
  workspaces: WorkspaceSummary[];
  activeWorkspaceId: number | null;
  files: FileRecord[];
  checkedFileIds: number[];
  selectedFileId: number | null;
  chats: Chat[];
  activeChatId: number | null;
  highlights: Highlight[];
  aiMode: "local" | "api";
  onSelectWorkspace: (id: number) => void;
  onCreateWorkspace: (name: string, mode: WorkspaceMode, folderPath?: string) => Promise<void>;
  onReindex: () => void;
  onUploadFiles: (files: FileList | File[]) => void;
  onToggleFileCheck: (fileId: number) => void;
  onPreviewFile: (file: FileRecord) => void;
  onDeleteFile: (fileId: number) => void;
  onSelectChat: (chatId: number) => void;
  onNewChat: () => void;
  onSearchChats: (q: string) => void;
  onSelectHighlight: (h: Highlight) => void;
  onDeleteHighlight: (id: number) => void;
  onOpenSettings: () => void;
}

export function Sidebar({
  strings,
  workspaces,
  activeWorkspaceId,
  files,
  checkedFileIds,
  selectedFileId,
  chats,
  activeChatId,
  highlights,
  aiMode,
  onSelectWorkspace,
  onCreateWorkspace,
  onReindex,
  onUploadFiles,
  onToggleFileCheck,
  onPreviewFile,
  onDeleteFile,
  onSelectChat,
  onNewChat,
  onSearchChats,
  onSelectHighlight,
  onDeleteHighlight,
  onOpenSettings,
}: Props) {
  const [fileFilter, setFileFilter] = React.useState("");
  const [chatQuery, setChatQuery] = React.useState("");
  const [showNewWs, setShowNewWs] = React.useState(false);
  const [wsName, setWsName] = React.useState("");
  const [wsMode, setWsMode] = React.useState<WorkspaceMode>("managed");
  const [wsFolder, setWsFolder] = React.useState("");
  const fileInputRef = React.useRef<HTMLInputElement>(null);

  const activeWs = workspaces.find((w) => w.id === activeWorkspaceId) ?? null;
  const filteredFiles = React.useMemo(() => {
    const q = fileFilter.trim().toLowerCase();
    if (!q) return files;
    return files.filter((f) => f.rel_path.toLowerCase().includes(q));
  }, [files, fileFilter]);

  const handleSubmitWs = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!wsName.trim()) return;
    await onCreateWorkspace(wsName.trim(), wsMode, wsMode === "linked" ? wsFolder.trim() : undefined);
    setWsName("");
    setWsFolder("");
    setShowNewWs(false);
  };

  const activeCountLabel =
    checkedFileIds.length === 0
      ? strings.allFilesChecked
      : strings.filesSelected(checkedFileIds.length, files.length);

  return (
    <aside className="sidebar" aria-label={strings.workspace}>
      <div className="sidebar-brand">
        <div className="brand-mark">
          <span className="brand-dot">T</span>
          <span>{strings.appName}</span>
        </div>
        <button
          type="button"
          className="btn btn-ghost btn-sm"
          title={strings.settingsTitle}
          aria-label={strings.settingsTitle}
          onClick={onOpenSettings}
        >
          <SettingsIcon size={16} aria-hidden="true" />
        </button>
      </div>

      <div className="sidebar-scroll">
        {/* Workspace Switcher */}
        <section className="sidebar-section">
          <div className="sidebar-section-head">
            <span>{strings.workspace}</span>
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              style={{ padding: "2px 5px", fontSize: 11, textTransform: "none" }}
              onClick={() => setShowNewWs(true)}
            >
              <Plus size={13} aria-hidden="true" />
              {strings.newWorkspace}
            </button>
          </div>
          <div className="workspace-switcher">
            <select
              aria-label={strings.workspace}
              className="workspace-select"
              value={activeWorkspaceId ?? ""}
              onChange={(e) => {
                const v = Number(e.target.value);
                if (!Number.isNaN(v)) onSelectWorkspace(v);
              }}
            >
              {workspaces.map((w) => (
                <option key={w.id} value={w.id}>
                  {w.name}
                </option>
              ))}
            </select>
            {activeWs && (
              <button
                type="button"
                className="btn btn-ghost btn-sm"
                title={strings.reindex}
                aria-label={strings.reindex}
                onClick={onReindex}
              >
                <RefreshCw size={14} aria-hidden="true" />
              </button>
            )}
          </div>
          {activeWs && (
            <div style={{ display: "flex", alignItems: "center", gap: 6, padding: "0 4px", fontSize: 11, color: "var(--ink-muted)" }}>
              {activeWs.workspace_mode === "linked" ? (
                <>
                  <Lock size={11} aria-hidden="true" />
                  <span>{strings.linkedReadOnly}</span>
                </>
              ) : (
                <>
                  <FolderOpen size={11} aria-hidden="true" />
                  <span>{strings.managedBadge}</span>
                </>
              )}
              <span>·</span>
              <span>{activeCountLabel}</span>
            </div>
          )}
        </section>

        {/* Document Library with per-file checkboxes */}
        <section className="sidebar-section">
          <div className="sidebar-section-head">
            <span>{strings.documents} ({files.length})</span>
            {activeWs && activeWs.workspace_mode === "managed" && (
              <>
                <input
                  ref={fileInputRef}
                  type="file"
                  multiple
                  style={{ display: "none" }}
                  onChange={(e) => {
                    if (e.target.files && e.target.files.length > 0) {
                      onUploadFiles(e.target.files);
                      e.target.value = "";
                    }
                  }}
                />
                <button
                  type="button"
                  className="btn btn-ghost btn-sm"
                  style={{ padding: "2px 5px", fontSize: 11, textTransform: "none" }}
                  onClick={() => fileInputRef.current?.click()}
                >
                  <Upload size={12} aria-hidden="true" />
                  {strings.addFiles}
                </button>
              </>
            )}
          </div>
          {files.length > 4 && (
            <input
              type="search"
              className="inspector-find"
              placeholder={strings.searchDocsShort}
              value={fileFilter}
              onChange={(e) => setFileFilter(e.target.value)}
            />
          )}
          {filteredFiles.length === 0 ? (
            <div style={{ fontSize: 12, color: "var(--ink-muted)", padding: "6px 6px" }}>
              {strings.noDocuments}
            </div>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: 3 }}>
              {filteredFiles.map((f) => {
                const isChecked = checkedFileIds.length === 0 || checkedFileIds.includes(f.id);
                const statusColor =
                  f.status === "indexed"
                    ? "var(--ok-ink)"
                    : f.status === "failed"
                      ? "var(--danger-ink)"
                      : "var(--warn-ink)";
                return (
                  <div
                    key={f.id}
                    className={`doc-item ${selectedFileId === f.id ? "selected" : ""}`}
                  >
                    <input
                      type="checkbox"
                      aria-label={`Include ${f.rel_path}`}
                      checked={isChecked}
                      onChange={() => onToggleFileCheck(f.id)}
                    />
                    <button
                      type="button"
                      className="doc-item-btn"
                      onClick={() => onPreviewFile(f)}
                    >
                      <span className="doc-name" title={f.rel_path}>{f.rel_path}</span>
                      <span className="doc-meta">
                        <span className="kind-badge">{f.file_kind}</span>
                        <span style={{ color: statusColor }}>●</span>
                        <span>{f.status}</span>
                      </span>
                    </button>
                    {activeWs?.workspace_mode === "managed" && (
                      <button
                        type="button"
                        className="btn btn-ghost btn-sm"
                        style={{ padding: 3 }}
                        aria-label={`Delete ${f.rel_path}`}
                        onClick={() => onDeleteFile(f.id)}
                      >
                        <Trash2 size={12} aria-hidden="true" />
                      </button>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </section>

        {/* Research Threads */}
        <section className="sidebar-section">
          <div className="sidebar-section-head">
            <span>{strings.threads}</span>
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              style={{ padding: "2px 5px", fontSize: 11, textTransform: "none" }}
              onClick={onNewChat}
            >
              <Plus size={13} aria-hidden="true" />
              {strings.newChat}
            </button>
          </div>
          <div style={{ position: "relative", display: "flex", alignItems: "center" }}>
            <Search
              size={13}
              aria-hidden="true"
              style={{ position: "absolute", left: 8, color: "var(--ink-muted)" }}
            />
            <input
              type="search"
              className="inspector-find"
              style={{ paddingLeft: 26, width: "100%" }}
              placeholder={strings.searchChats}
              value={chatQuery}
              onChange={(e) => {
                setChatQuery(e.target.value);
                onSearchChats(e.target.value);
              }}
            />
          </div>
          {chats.length === 0 ? (
            <div style={{ fontSize: 12, color: "var(--ink-muted)", padding: "4px 6px" }}>
              {strings.noThreads}
            </div>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
              {chats.map((c) => (
                <button
                  key={c.id}
                  type="button"
                  className={`thread-item ${activeChatId === c.id ? "active" : ""}`}
                  onClick={() => onSelectChat(c.id)}
                >
                  <span style={{ display: "inline-flex", alignItems: "center", gap: 6, minWidth: 0 }}>
                    <MessageSquare size={13} aria-hidden="true" style={{ flexShrink: 0 }} />
                    <span className="thread-title">{c.title || strings.newChat}</span>
                  </span>
                </button>
              ))}
            </div>
          )}
        </section>

        {/* Saved Highlights */}
        <section className="sidebar-section">
          <div className="sidebar-section-head">
            <span>{strings.highlights} ({highlights.length})</span>
          </div>
          {highlights.length === 0 ? (
            <div style={{ fontSize: 12, color: "var(--ink-muted)", padding: "4px 6px" }}>
              {strings.noHighlights}
            </div>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
              {highlights.slice(0, 8).map((h) => (
                <div
                  key={h.id}
                  style={{
                    display: "flex",
                    alignItems: "flex-start",
                    justifyContent: "space-between",
                    gap: 4,
                    padding: "6px 8px",
                    borderRadius: 7,
                    background: "var(--hl-bg)",
                    color: "var(--hl-ink)",
                    borderLeft: "3px solid var(--hl-edge)",
                    fontSize: 12,
                  }}
                >
                  <button
                    type="button"
                    style={{
                      background: "none",
                      border: "none",
                      padding: 0,
                      textAlign: "left",
                      color: "inherit",
                      cursor: "pointer",
                      minWidth: 0,
                      flex: 1,
                    }}
                    onClick={() => onSelectHighlight(h)}
                  >
                    <Highlighter size={11} style={{ marginRight: 4, verticalAlign: "middle" }} aria-hidden="true" />
                    {h.text.slice(0, 90)}
                  </button>
                  <button
                    type="button"
                    className="btn btn-ghost btn-sm"
                    style={{ padding: 2, color: "inherit" }}
                    aria-label="Delete highlight"
                    onClick={() => onDeleteHighlight(h.id)}
                  >
                    <Trash2 size={11} aria-hidden="true" />
                  </button>
                </div>
              ))}
            </div>
          )}
        </section>
      </div>

      {/* Trust Pill Footer */}
      <div className="sidebar-footer">
        <span className={`trust-pill ${aiMode === "api" ? "cloud" : ""}`}>
          {aiMode === "local" ? (
            <ShieldCheck size={13} aria-hidden="true" />
          ) : (
            <Cloud size={13} aria-hidden="true" />
          )}
          {aiMode === "local" ? strings.trustOffline : strings.trustCloud}
        </span>
      </div>

      {/* New Workspace Modal */}
      {showNewWs && (
        <div className="modal-backdrop" role="dialog" aria-modal="true" aria-label={strings.wsModalTitle}>
          <form className="modal-panel" style={{ maxWidth: 480 }} onSubmit={(e) => void handleSubmitWs(e)}>
            <div className="modal-head">
              <span>{strings.wsModalTitle}</span>
              <button type="button" className="btn btn-ghost btn-sm" onClick={() => setShowNewWs(false)}>
                ×
              </button>
            </div>
            <div className="modal-body">
              <div className="field">
                <label htmlFor="ws-name-input">{strings.wsNameLabel}</label>
                <input
                  id="ws-name-input"
                  className="input"
                  required
                  placeholder={strings.wsNamePlaceholder}
                  value={wsName}
                  onChange={(e) => setWsName(e.target.value)}
                />
              </div>
              <div className="field">
                <label>{strings.wsModeManaged}</label>
                <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                  <label
                    style={{
                      display: "flex",
                      gap: 8,
                      padding: 10,
                      borderRadius: 8,
                      border: `1px solid ${wsMode === "managed" ? "var(--accent)" : "var(--border-hairline)"}`,
                      cursor: "pointer",
                    }}
                  >
                    <input
                      type="radio"
                      name="ws-mode"
                      checked={wsMode === "managed"}
                      onChange={() => setWsMode("managed")}
                    />
                    <span>
                      <strong>{strings.wsModeManaged}</strong>
                      <br />
                      <span style={{ fontSize: 12, color: "var(--ink-muted)" }}>{strings.wsModeManagedDesc}</span>
                    </span>
                  </label>
                  <label
                    style={{
                      display: "flex",
                      gap: 8,
                      padding: 10,
                      borderRadius: 8,
                      border: `1px solid ${wsMode === "linked" ? "var(--accent)" : "var(--border-hairline)"}`,
                      cursor: "pointer",
                    }}
                  >
                    <input
                      type="radio"
                      name="ws-mode"
                      checked={wsMode === "linked"}
                      onChange={() => setWsMode("linked")}
                    />
                    <span>
                      <strong>{strings.wsModeLinked}</strong>
                      <br />
                      <span style={{ fontSize: 12, color: "var(--ink-muted)" }}>{strings.wsModeLinkedDesc}</span>
                    </span>
                  </label>
                </div>
              </div>
              {wsMode === "linked" && (
                <div className="field">
                  <label htmlFor="ws-folder-input">{strings.wsFolderLabel}</label>
                  <input
                    id="ws-folder-input"
                    className="input mono"
                    required
                    placeholder="/path/to/your/folder"
                    value={wsFolder}
                    onChange={(e) => setWsFolder(e.target.value)}
                  />
                </div>
              )}
            </div>
            <div className="modal-foot">
              <button type="button" className="btn" onClick={() => setShowNewWs(false)}>
                {strings.cancelBtn}
              </button>
              <button type="submit" className="btn btn-primary">
                {strings.createBtn}
              </button>
            </div>
          </form>
        </div>
      )}
    </aside>
  );
}
