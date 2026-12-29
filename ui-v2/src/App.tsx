import React from "react";
import { getStrings, formatError, resolveLanguage } from "./i18n";
import { transport } from "./transport";
import type {
  AppLanguage,
  AttributionMatch,
  CenterMode,
  Chat,
  CompareResult,
  DraftCheckResult,
  FilePreview,
  FileRecord,
  Highlight,
  MessageRecord,
  ProviderPreset,
  Settings,
  SettingsPatch,
  SourceRecord,
  StaleSource,
  WorkspaceMode,
  WorkspaceSummary,
} from "./types";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { Onboarding } from "./components/Onboarding";
import { Sidebar } from "./components/Sidebar";
import { CenterCanvas } from "./components/CenterCanvas";
import { SourceInspector } from "./components/SourceInspector";
import { CommandPalette, type PaletteItem } from "./components/CommandPalette";
import { SettingsModal } from "./components/SettingsModal";
import { ExportModal } from "./components/ExportModal";

const DEFAULT_SETTINGS: Settings = {
  mode: "local",
  local_model_id: null,
  local_context: "auto",
  api_preset: "anthropic",
  api_provider: "anthropic",
  api_model: "claude-sonnet-4-6",
  api_base_url: "https://api.anthropic.com",
  language: "auto",
  theme: "studio_light",
  accent: "indigo",
  text_size: "default",
  spacing: "comfortable",
  ask_before_delete: true,
  mcp_enabled: false,
  auto_update: true,
  memory_evict_secs: 300,
  export_paper: "a4",
  export_orientation: "portrait",
  export_margin_mm: 20,
  export_font_pt: 11,
  export_org: "",
  export_note: "",
  export_logo: false,
};

function Workbench() {
  const [loading, setLoading] = React.useState(true);
  const [settings, setSettings] = React.useState<Settings>(DEFAULT_SETTINGS);
  const [presets, setPresets] = React.useState<ProviderPreset[]>([]);
  const [workspaces, setWorkspaces] = React.useState<WorkspaceSummary[]>([]);
  const [activeWorkspaceId, setActiveWorkspaceId] = React.useState<number | null>(null);
  const [files, setFiles] = React.useState<FileRecord[]>([]);
  const [checkedFileIds, setCheckedFileIds] = React.useState<number[]>([]);
  const [chats, setChats] = React.useState<Chat[]>([]);
  const [activeChatId, setActiveChatId] = React.useState<number | null>(null);
  const [messages, setMessages] = React.useState<MessageRecord[]>([]);
  const [highlights, setHighlights] = React.useState<Highlight[]>([]);
  const [staleSources, setStaleSources] = React.useState<StaleSource[]>([]);

  const [showOnboarding, setShowOnboarding] = React.useState(false);
  const [centerMode, setCenterMode] = React.useState<CenterMode>("synthesis");
  const [sidebarOpen, setSidebarOpen] = React.useState(true);
  const [inspectorOpen, setInspectorOpen] = React.useState(true);
  const [settingsOpen, setSettingsOpen] = React.useState(false);
  const [paletteOpen, setPaletteOpen] = React.useState(false);
  const [exportMsg, setExportMsg] = React.useState<MessageRecord | null>(null);

  const [activeSource, setActiveSource] = React.useState<SourceRecord | null>(null);
  const [filePreview, setFilePreview] = React.useState<FilePreview | null>(null);
  const [attributionMatches, setAttributionMatches] = React.useState<AttributionMatch[]>([]);
  const [compareResult, setCompareResult] = React.useState<CompareResult | null>(null);
  const [draftResult, setDraftResult] = React.useState<DraftCheckResult | null>(null);

  const [streamingText, setStreamingText] = React.useState("");
  const [streamingThinking, setStreamingThinking] = React.useState("");
  const [streamingSources, setStreamingSources] = React.useState<SourceRecord[]>([]);
  const [isStreaming, setIsStreaming] = React.useState(false);
  const [busySetup, setBusySetup] = React.useState(false);
  const [busyVerify, setBusyVerify] = React.useState(false);
  const [globalDrag, setGlobalDrag] = React.useState(false);
  const [toast, setToast] = React.useState<string | null>(null);

  const lang = resolveLanguage(settings.language);
  const strings = getStrings(lang);

  const showToast = React.useCallback((msg: string) => {
    setToast(msg);
    setTimeout(() => setToast((cur) => (cur === msg ? null : cur)), 3200);
  }, []);

  const handleError = React.useCallback(
    (err: unknown) => {
      showToast(formatError(err, lang));
    },
    [lang, showToast],
  );

  // Sync theme, accent, text size, and html lang attribute
  React.useEffect(() => {
    const root = document.documentElement;
    root.setAttribute("data-theme", settings.theme);
    root.setAttribute("data-accent", settings.accent);
    root.setAttribute("data-text-size", settings.text_size);
    root.setAttribute("lang", lang);
  }, [settings.theme, settings.accent, settings.text_size, lang]);

  const refreshWorkspacesAndFiles = React.useCallback(async (wsId?: number | null) => {
    const ws = await transport.listWorkspaces();
    setWorkspaces(ws);
    const target = wsId ?? (ws[0]?.id ?? null);
    setActiveWorkspaceId(target);
    if (target !== null) {
      const f = await transport.listFiles(target);
      setFiles(f);
    } else {
      setFiles([]);
    }
  }, []);

  const refreshChatMessages = React.useCallback(async (chatId: number) => {
    const msgs = await transport.getMessages(chatId);
    setMessages(msgs);
    const lastAssistant = [...msgs].reverse().find((m) => m.role === "assistant");
    if (lastAssistant) {
      try {
        const stale = await transport.checkStale(lastAssistant.id);
        setStaleSources(stale);
      } catch {
        setStaleSources([]);
      }
    } else {
      setStaleSources([]);
    }
  }, []);

  // Bootstrap initial data + subscribe to push events (zero polling)
  React.useEffect(() => {
    let mounted = true;
    void (async () => {
      try {
        const data = await transport.bootstrap();
        if (!mounted) return;
        setSettings(data.settings);
        setPresets(data.presets);
        setWorkspaces(data.workspaces);
        const firstWs = data.workspaces[0]?.id ?? null;
        setActiveWorkspaceId(firstWs);
        setShowOnboarding(data.workspaces.length === 0);

        const [ch, hl] = await Promise.all([
          transport.listChats().catch(() => []),
          transport.listHighlights().catch(() => []),
        ]);
        if (!mounted) return;
        setChats(ch);
        setHighlights(hl);
        if (firstWs !== null) {
          const f = await transport.listFiles(firstWs).catch(() => []);
          if (mounted) setFiles(f);
        }
        if (ch[0]) {
          setActiveChatId(ch[0].id);
          await refreshChatMessages(ch[0].id).catch(() => {});
        }
      } catch {
        if (mounted) setShowOnboarding(true);
      } finally {
        if (mounted) setLoading(false);
      }
    })();

    const unsub = transport.subscribeEvents((evt) => {
      if (evt.type === "workspace_updated" || evt.type === "file_indexed") {
        void refreshWorkspacesAndFiles(activeWorkspaceId ?? undefined).catch(() => {});
      }
    });

    return () => {
      mounted = false;
      unsub();
    };
  }, []);

  // Keyboard shortcuts: ⌘K palette, ⌘B sidebar, ⌘\ inspector, ⌘, settings
  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey;
      if (!mod) return;
      if (e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPaletteOpen((v) => !v);
      } else if (e.key.toLowerCase() === "b") {
        e.preventDefault();
        setSidebarOpen((v) => !v);
      } else if (e.key === "\\") {
        e.preventDefault();
        setInspectorOpen((v) => !v);
      } else if (e.key === ",") {
        e.preventDefault();
        setSettingsOpen((v) => !v);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const handleSaveSettings = async (patch: SettingsPatch) => {
    try {
      const updated = await transport.updateSettings(patch);
      setSettings(updated);
    } catch (err) {
      handleError(err);
    }
  };

  const handleTrySample = async () => {
    setBusySetup(true);
    try {
      const { workspace } = await transport.createSampleWorkspace();
      await refreshWorkspacesAndFiles(workspace.id);
      const chat = await transport.createChat(workspace.name, workspace.id);
      setChats((prev) => [chat, ...prev]);
      setActiveChatId(chat.id);
      setMessages([]);
      setCheckedFileIds([]);
      setShowOnboarding(false);
    } catch (err) {
      handleError(err);
    } finally {
      setBusySetup(false);
    }
  };

  const handleUploadFiles = async (list: FileList | File[]) => {
    const filesArr = Array.from(list);
    if (filesArr.length === 0) return;
    setBusySetup(true);
    try {
      let targetWs = activeWorkspaceId;
      if (targetWs === null) {
        const ws = await transport.createWorkspace("My Research Vault", "managed");
        targetWs = ws.id;
      }
      for (const f of filesArr) {
        await transport.uploadFile(targetWs, f);
      }
      await transport.reindexWorkspace(targetWs);
      await refreshWorkspacesAndFiles(targetWs);
      setShowOnboarding(false);
    } catch (err) {
      handleError(err);
    } finally {
      setBusySetup(false);
    }
  };

  const handleSelectWorkspace = async (id: number) => {
    setActiveWorkspaceId(id);
    setCheckedFileIds([]);
    setFilePreview(null);
    setActiveSource(null);
    try {
      const f = await transport.listFiles(id);
      setFiles(f);
    } catch (err) {
      handleError(err);
    }
  };

  const handleCreateWorkspace = async (name: string, mode: WorkspaceMode, folderPath?: string) => {
    try {
      const ws = await transport.createWorkspace(name, mode, folderPath);
      await refreshWorkspacesAndFiles(ws.id);
      setCheckedFileIds([]);
      setShowOnboarding(false);
    } catch (err) {
      handleError(err);
    }
  };

  const handleReindex = async () => {
    if (activeWorkspaceId === null) return;
    try {
      await transport.reindexWorkspace(activeWorkspaceId);
      const f = await transport.listFiles(activeWorkspaceId);
      setFiles(f);
      setStaleSources([]);
      showToast(strings.reindex);
    } catch (err) {
      handleError(err);
    }
  };

  const handleToggleFileCheck = async (fileId: number) => {
    const allIds = files.map((f) => f.id);
    let next: number[];
    if (checkedFileIds.length === 0) {
      next = allIds.filter((id) => id !== fileId);
    } else if (checkedFileIds.includes(fileId)) {
      next = checkedFileIds.filter((id) => id !== fileId);
    } else {
      next = [...checkedFileIds, fileId];
    }
    if (next.length === allIds.length) next = [];
    setCheckedFileIds(next);
    if (activeChatId !== null) {
      await transport.setChatFileScope(activeChatId, next).catch(() => {});
    }
  };

  const handlePreviewFile = async (file: FileRecord) => {
    if (activeWorkspaceId === null) return;
    setInspectorOpen(true);
    setAttributionMatches([]);
    try {
      const preview = await transport.readFilePreview(activeWorkspaceId, file.id);
      setFilePreview(preview);
      setActiveSource(null);
    } catch (err) {
      handleError(err);
    }
  };

  const handleDeleteFile = async (fileId: number) => {
    if (activeWorkspaceId === null) return;
    try {
      await transport.deleteFile(activeWorkspaceId, fileId);
      setFiles((prev) => prev.filter((f) => f.id !== fileId));
      setCheckedFileIds((prev) => prev.filter((id) => id !== fileId));
    } catch (err) {
      handleError(err);
    }
  };

  const handleNewChat = async () => {
    try {
      const chat = await transport.createChat("", activeWorkspaceId);
      setChats((prev) => [chat, ...prev]);
      setActiveChatId(chat.id);
      setMessages([]);
      setStaleSources([]);
      setCenterMode("synthesis");
    } catch (err) {
      handleError(err);
    }
  };

  const handleSelectChat = async (chatId: number) => {
    setActiveChatId(chatId);
    setCenterMode("synthesis");
    try {
      await refreshChatMessages(chatId);
    } catch (err) {
      handleError(err);
    }
  };

  const handleSearchChats = async (q: string) => {
    try {
      if (!q.trim()) {
        setChats(await transport.listChats());
      } else {
        const res = await transport.searchChats(q);
        setChats(res.map((r) => r.chat));
      }
    } catch {
      // ignore transient typing errors
    }
  };

  const handleSendQuestion = async (
    question: string,
    askMode: "answer" | "search",
    think: boolean,
  ) => {
    try {
      let chatId = activeChatId;
      if (chatId === null) {
        const created = await transport.createChat(question.slice(0, 48), activeWorkspaceId);
        chatId = created.id;
        setActiveChatId(chatId);
        setChats((prev) => [created, ...prev]);
      }
      if (activeWorkspaceId !== null) {
        await transport.setChatScope(chatId, [activeWorkspaceId]).catch(() => {});
      }
      if (checkedFileIds.length > 0) {
        await transport.setChatFileScope(chatId, checkedFileIds).catch(() => {});
      }

      setMessages((prev) => [
        ...prev,
        {
          id: -Date.now(),
          role: "user",
          content: question,
          provider: null,
          model: null,
          created_at: new Date().toISOString(),
          thinking: null,
          usage: null,
          sources: [],
        },
      ]);
      setIsStreaming(true);
      setStreamingText("");
      setStreamingThinking("");
      setStreamingSources([]);

      await transport.askStream(chatId, question, askMode, think, (evt) => {
        if (evt.type === "sources") {
          setStreamingSources(evt.sources);
        } else if (evt.type === "thinking") {
          setStreamingThinking((t) => t + evt.text);
        } else if (evt.type === "delta") {
          setStreamingText((t) => t + evt.text);
        } else if (evt.type === "error") {
          handleError({ code: evt.code, detail: evt.detail });
        }
      });

      await refreshChatMessages(chatId);
    } catch (err) {
      handleError(err);
    } finally {
      setIsStreaming(false);
      setStreamingText("");
      setStreamingThinking("");
      setStreamingSources([]);
    }
  };

  const handleSelectSource = (src: SourceRecord) => {
    setActiveSource(src);
    setInspectorOpen(true);
    setAttributionMatches([]);
    if (activeWorkspaceId !== null && src.file_id !== null) {
      void transport
        .readFilePreview(activeWorkspaceId, src.file_id)
        .then((p) => setFilePreview(p))
        .catch(() => {});
    }
  };

  const handleVerifySelection = async (messageId: number, selection: string) => {
    if (activeChatId === null) return;
    setInspectorOpen(true);
    try {
      const matches = await transport.attributeSpan(activeChatId, messageId, selection);
      setAttributionMatches(matches);
    } catch (err) {
      handleError(err);
    }
  };

  const handleSaveHighlight = async (messageId: number, text: string) => {
    if (activeChatId === null) return;
    try {
      const h = await transport.createHighlight(text, activeChatId, messageId, 0, text.length);
      setHighlights((prev) => [h, ...prev]);
      showToast(strings.saveHighlight);
    } catch (err) {
      handleError(err);
    }
  };

  const handleRunCompare = async (topic: string) => {
    if (activeWorkspaceId === null) return;
    setBusyVerify(true);
    try {
      const res = await transport.compareDocuments(
        [activeWorkspaceId],
        checkedFileIds.length > 0 ? checkedFileIds : null,
        topic,
      );
      setCompareResult(res);
    } catch (err) {
      handleError(err);
    } finally {
      setBusyVerify(false);
    }
  };

  const handleRunDraftCheck = async (draft: string) => {
    if (activeWorkspaceId === null) return;
    setBusyVerify(true);
    try {
      const res = await transport.verifyDraft(
        [activeWorkspaceId],
        checkedFileIds.length > 0 ? checkedFileIds : null,
        draft,
      );
      setDraftResult(res);
    } catch (err) {
      handleError(err);
    } finally {
      setBusyVerify(false);
    }
  };

  const paletteItems: PaletteItem[] = [
    { id: "mode-syn", label: strings.modeSynthesis, category: "Mode", action: () => setCenterMode("synthesis") },
    { id: "mode-cmp", label: strings.modeCompare, category: "Mode", action: () => setCenterMode("compare") },
    { id: "mode-drf", label: strings.modeDraft, category: "Mode", action: () => setCenterMode("draft") },
    { id: "mode-map", label: strings.modeMap, category: "Mode", action: () => setCenterMode("map") },
    { id: "cmd-new-chat", label: strings.newChat, category: "Action", action: () => void handleNewChat() },
    { id: "cmd-settings", label: strings.settingsTitle, category: "Action", action: () => setSettingsOpen(true) },
    { id: "cmd-sample", label: strings.trySample, category: "Action", action: () => void handleTrySample() },
    ...workspaces.map((w) => ({
      id: `ws-${w.id}`,
      label: w.name,
      category: strings.workspace,
      action: () => void handleSelectWorkspace(w.id),
    })),
    ...files.map((f) => ({
      id: `file-${f.id}`,
      label: f.rel_path,
      category: strings.documents,
      action: () => void handlePreviewFile(f),
    })),
    ...chats.map((c) => ({
      id: `chat-${c.id}`,
      label: c.title || strings.newChat,
      category: strings.threads,
      action: () => void handleSelectChat(c.id),
    })),
  ];

  const lastUserQuestion =
    [...messages].reverse().find((m) => m.role === "user")?.content ?? "";

  if (loading) {
    return (
      <div className="onboarding-page">
        <div style={{ color: "var(--ink-muted)" }}>{strings.appName}…</div>
      </div>
    );
  }

  return (
    <div
      style={{ height: "100%", width: "100%" }}
      onDragOver={(e) => {
        if (e.dataTransfer.types.includes("Files")) {
          e.preventDefault();
          setGlobalDrag(true);
        }
      }}
      onDragLeave={(e) => {
        if (e.currentTarget === e.target) setGlobalDrag(false);
      }}
      onDrop={(e) => {
        if (e.dataTransfer.files.length > 0) {
          e.preventDefault();
          setGlobalDrag(false);
          void handleUploadFiles(e.dataTransfer.files);
        }
      }}
    >
      {showOnboarding ? (
        <Onboarding
          strings={strings}
          settings={settings}
          presets={presets}
          busy={busySetup}
          onChangeLanguage={(language: AppLanguage) => void handleSaveSettings({ language })}
          onSelectAiMode={(mode, presetId) => {
            const p = presets.find((x) => x.id === presetId);
            const rec = p?.models.find((m) => m.recommended) ?? p?.models[0];
            void handleSaveSettings({
              mode,
              ...(p
                ? {
                    api_preset: p.id,
                    api_provider: p.kind,
                    api_base_url: p.base_url,
                    ...(rec ? { api_model: rec.id } : {}),
                  }
                : {}),
            });
          }}
          onTrySample={() => void handleTrySample()}
          onDropFiles={(fl) => void handleUploadFiles(fl)}
          onSkipToWorkbench={workspaces.length > 0 ? () => setShowOnboarding(false) : undefined}
        />
      ) : (
        <div
          className={`app-shell ${!sidebarOpen ? "no-sidebar" : ""} ${!inspectorOpen ? "no-inspector" : ""}`}
        >
          {sidebarOpen && (
            <Sidebar
              strings={strings}
              workspaces={workspaces}
              activeWorkspaceId={activeWorkspaceId}
              files={files}
              checkedFileIds={checkedFileIds}
              selectedFileId={filePreview?.file_id ?? activeSource?.file_id ?? null}
              chats={chats}
              activeChatId={activeChatId}
              highlights={highlights}
              aiMode={settings.mode}
              onSelectWorkspace={(id) => void handleSelectWorkspace(id)}
              onCreateWorkspace={handleCreateWorkspace}
              onReindex={() => void handleReindex()}
              onUploadFiles={(fl) => void handleUploadFiles(fl)}
              onToggleFileCheck={(id) => void handleToggleFileCheck(id)}
              onPreviewFile={(f) => void handlePreviewFile(f)}
              onDeleteFile={(id) => void handleDeleteFile(id)}
              onSelectChat={(id) => void handleSelectChat(id)}
              onNewChat={() => void handleNewChat()}
              onSearchChats={(q) => void handleSearchChats(q)}
              onSelectHighlight={(h) => {
                if (h.chat_id !== null) void handleSelectChat(h.chat_id);
              }}
              onDeleteHighlight={(id) =>
                void transport
                  .deleteHighlight(id)
                  .then(() => setHighlights((p) => p.filter((x) => x.id !== id)))
                  .catch(handleError)
              }
              onOpenSettings={() => setSettingsOpen(true)}
            />
          )}

          <CenterCanvas
            strings={strings}
            lang={lang}
            mode={centerMode}
            onChangeMode={setCenterMode}
            messages={messages}
            streamingText={streamingText}
            streamingThinking={streamingThinking}
            streamingSources={streamingSources}
            isStreaming={isStreaming}
            staleSources={staleSources}
            activeSourceN={activeSource?.n ?? null}
            files={files}
            checkedFileIds={checkedFileIds}
            compareResult={compareResult}
            draftResult={draftResult}
            busyVerify={busyVerify}
            onSendQuestion={(q, m, t) => void handleSendQuestion(q, m, t)}
            onSelectSource={handleSelectSource}
            onVerifySelection={(mid, sel) => void handleVerifySelection(mid, sel)}
            onSaveHighlight={(mid, txt) => void handleSaveHighlight(mid, txt)}
            onOpenExport={(msg) => setExportMsg(msg)}
            onReindex={() => void handleReindex()}
            onRunCompare={(t) => void handleRunCompare(t)}
            onRunDraftCheck={(d) => void handleRunDraftCheck(d)}
            onPreviewFile={(f) => void handlePreviewFile(f)}
            onOpenCommandPalette={() => setPaletteOpen(true)}
            onToggleSidebar={() => setSidebarOpen((v) => !v)}
            onToggleInspector={() => setInspectorOpen((v) => !v)}
          />

          {inspectorOpen && (
            <SourceInspector
              strings={strings}
              lang={lang}
              activeSource={activeSource}
              filePreview={filePreview}
              attributionMatches={attributionMatches}
              onClose={() => setInspectorOpen(false)}
              onExportCurrent={() => {
                const target = [...messages].reverse().find((m) => m.role === "assistant") ?? null;
                if (target) setExportMsg(target);
              }}
            />
          )}
        </div>
      )}

      {globalDrag && (
        <div className="global-drop-overlay">
          <div className="global-drop-box">{strings.dropOverlay}</div>
        </div>
      )}

      <CommandPalette
        open={paletteOpen}
        strings={strings}
        items={paletteItems}
        onClose={() => setPaletteOpen(false)}
      />

      <SettingsModal
        open={settingsOpen}
        strings={strings}
        settings={settings}
        presets={presets}
        onClose={() => setSettingsOpen(false)}
        onSaveSettings={handleSaveSettings}
      />

      <ExportModal
        open={exportMsg !== null}
        strings={strings}
        lang={lang}
        settings={settings}
        message={exportMsg}
        question={lastUserQuestion}
        onClose={() => setExportMsg(null)}
        onSuccess={showToast}
        onError={handleError}
      />

      {toast && (
        <div className="toast-bar" role="status" aria-live="polite">
          {toast}
        </div>
      )}
    </div>
  );
}

export function App() {
  const strings = getStrings(resolveLanguage("auto"));
  return (
    <ErrorBoundary strings={strings}>
      <Workbench />
    </ErrorBoundary>
  );
}
