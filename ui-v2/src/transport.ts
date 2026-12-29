import type {
  AddedFile,
  AnswerStreamEvent,
  AttributionMatch,
  Capabilities,
  Chat,
  Collection,
  CompareResult,
  CoreEvent,
  DraftCheckResult,
  ErrorPayload,
  ExportDocument,
  ExportFormat,
  FilePreview,
  FileRecord,
  Highlight,
  MessageRecord,
  ModelCatalog,
  ProviderPreset,
  ReindexReport,
  Settings,
  SettingsPatch,
  StaleSource,
  WorkspaceMode,
  WorkspaceSummary,
} from "./types";

interface TauriInternals {
  invoke: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
}

interface TauriEventGlobal {
  listen: <T>(event: string, cb: (evt: { payload: T }) => void) => Promise<() => void>;
}

declare global {
  interface Window {
    __TAURI_INTERNALS__?: TauriInternals;
    __TAURI__?: { event?: TauriEventGlobal };
    __TAMRA_TOKEN__?: string;
  }
}

export function isTauri(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__?.invoke);
}

function getToken(): string {
  if (typeof window === "undefined") return "dev";
  if (window.__TAMRA_TOKEN__) return window.__TAMRA_TOKEN__;
  const params = new URLSearchParams(window.location.search);
  const urlToken = params.get("token");
  if (urlToken) return urlToken;
  return "dev";
}

function apiHeaders(extra?: Record<string, string>): Record<string, string> {
  return {
    "x-tamra-token": getToken(),
    ...extra,
  };
}

async function httpJson<T>(path: string, init?: RequestInit): Promise<T> {
  const resp = await fetch(path, {
    ...init,
    headers: apiHeaders({
      ...(init?.body && typeof init.body === "string" ? { "content-type": "application/json" } : {}),
      ...(init?.headers as Record<string, string> | undefined),
    }),
  });
  if (!resp.ok) {
    let payload: ErrorPayload = { code: "INTERNAL" };
    try {
      const parsed = (await resp.json()) as ErrorPayload;
      if (parsed && parsed.code) payload = parsed;
    } catch {
      payload = { code: resp.status === 401 ? "UNAUTHORIZED" : "INTERNAL" };
    }
    throw payload;
  }
  if (resp.status === 204) return undefined as T;
  return (await resp.json()) as T;
}

async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return window.__TAURI_INTERNALS__!.invoke<T>(cmd, args);
}

export interface BootstrapData {
  version: string;
  engine: string;
  capabilities: Capabilities;
  settings: Settings;
  workspaces: WorkspaceSummary[];
  presets: ProviderPreset[];
}

export const transport = {
  async bootstrap(): Promise<BootstrapData> {
    if (isTauri()) {
      return tauriInvoke<BootstrapData>("get_bootstrap");
    }
    const [health, settings, ws, presets] = await Promise.all([
      httpJson<{ version: string; engine: string; capabilities: Capabilities }>("/api/health"),
      httpJson<Settings>("/api/settings"),
      httpJson<{ workspaces: WorkspaceSummary[] }>("/api/workspaces"),
      httpJson<{ presets: ProviderPreset[] }>("/api/presets"),
    ]);
    return {
      version: health.version,
      engine: health.engine,
      capabilities: health.capabilities,
      settings,
      workspaces: ws.workspaces,
      presets: presets.presets,
    };
  },

  async listWorkspaces(): Promise<WorkspaceSummary[]> {
    if (isTauri()) return tauriInvoke<WorkspaceSummary[]>("list_workspaces");
    const data = await httpJson<{ workspaces: WorkspaceSummary[] }>("/api/workspaces");
    return data.workspaces;
  },

  async createWorkspace(
    name: string,
    workspaceMode: WorkspaceMode,
    folderPath?: string,
  ): Promise<Collection> {
    if (isTauri()) {
      return tauriInvoke<Collection>("create_workspace", {
        name,
        workspaceMode,
        folderPath: folderPath ?? null,
      });
    }
    return httpJson<Collection>("/api/workspaces", {
      method: "POST",
      body: JSON.stringify({
        name,
        workspace_mode: workspaceMode,
        folder_path: folderPath || null,
      }),
    });
  },

  async createSampleWorkspace(): Promise<{ workspace: Collection; report: ReindexReport }> {
    if (isTauri()) {
      return tauriInvoke<{ workspace: Collection; report: ReindexReport }>(
        "create_sample_workspace",
      );
    }
    return httpJson<{ workspace: Collection; report: ReindexReport }>("/api/workspaces/sample", {
      method: "POST",
    });
  },

  async deleteWorkspace(collectionId: number): Promise<void> {
    if (isTauri()) {
      await tauriInvoke("delete_workspace", { collectionId });
      return;
    }
    await httpJson(`/api/workspaces/${collectionId}`, { method: "DELETE" });
  },

  async reindexWorkspace(collectionId: number): Promise<ReindexReport> {
    if (isTauri()) return tauriInvoke<ReindexReport>("reindex_workspace", { collectionId });
    return httpJson<ReindexReport>(`/api/workspaces/${collectionId}/reindex`, { method: "POST" });
  },

  async listFiles(collectionId: number): Promise<FileRecord[]> {
    if (isTauri()) return tauriInvoke<FileRecord[]>("list_workspace_files", { collectionId });
    const data = await httpJson<{ files: FileRecord[] }>(`/api/workspaces/${collectionId}/files`);
    return data.files;
  },

  async readFilePreview(collectionId: number, fileId: number): Promise<FilePreview> {
    if (isTauri()) {
      return tauriInvoke<FilePreview>("read_workspace_file_preview", { collectionId, fileId });
    }
    return httpJson<FilePreview>(`/api/workspaces/${collectionId}/files/${fileId}/content`);
  },

  async uploadFile(collectionId: number, file: File): Promise<AddedFile> {
    const buf = await file.arrayBuffer();
    const resp = await fetch(`/api/workspaces/${collectionId}/files`, {
      method: "POST",
      headers: apiHeaders({ "x-tamra-filename": file.name }),
      body: buf,
    });
    if (!resp.ok) {
      const payload = (await resp.json().catch(() => ({ code: "INTERNAL" }))) as ErrorPayload;
      throw payload;
    }
    return (await resp.json()) as AddedFile;
  },

  async deleteFile(collectionId: number, fileId: number): Promise<void> {
    if (isTauri()) {
      await tauriInvoke("delete_workspace_file", { collectionId, fileId });
      return;
    }
    await httpJson(`/api/workspaces/${collectionId}/files/${fileId}`, { method: "DELETE" });
  },

  async listChats(): Promise<Chat[]> {
    if (isTauri()) return tauriInvoke<Chat[]>("list_chats");
    const data = await httpJson<{ chats: Chat[] }>("/api/chats");
    return data.chats;
  },

  async createChat(title: string, collectionId: number | null): Promise<Chat> {
    if (isTauri()) return tauriInvoke<Chat>("create_chat", { title, collectionId });
    return httpJson<Chat>("/api/chats", {
      method: "POST",
      body: JSON.stringify({ title, collection_id: collectionId }),
    });
  },

  async searchChats(query: string): Promise<{ chat: Chat; snippet: string | null }[]> {
    if (isTauri()) {
      return tauriInvoke<{ chat: Chat; snippet: string | null }[]>("search_chats", {
        query,
        limit: 20,
      });
    }
    const data = await httpJson<{ results: { chat: Chat; snippet: string | null }[] }>(
      `/api/chats/search?q=${encodeURIComponent(query)}&limit=20`,
    );
    return data.results;
  },

  async getMessages(chatId: number): Promise<MessageRecord[]> {
    if (isTauri()) return tauriInvoke<MessageRecord[]>("get_chat_messages", { chatId });
    const data = await httpJson<{ messages: MessageRecord[] }>(`/api/chats/${chatId}/messages`);
    return data.messages;
  },

  async setChatScope(chatId: number, collectionIds: number[]): Promise<void> {
    if (isTauri()) {
      await tauriInvoke("set_chat_scope", { chatId, collectionIds });
      return;
    }
    await httpJson(`/api/chats/${chatId}/scope`, {
      method: "PUT",
      body: JSON.stringify({ collection_ids: collectionIds }),
    });
  },

  async setChatFileScope(chatId: number, fileIds: number[]): Promise<void> {
    if (isTauri()) {
      await tauriInvoke("set_chat_file_scope", { chatId, fileIds });
      return;
    }
    await httpJson(`/api/chats/${chatId}/files`, {
      method: "PUT",
      body: JSON.stringify({ file_ids: fileIds }),
    });
  },

  async askStream(
    chatId: number,
    content: string,
    mode: "answer" | "search",
    think: boolean,
    onEvent: (evt: AnswerStreamEvent) => void,
    signal?: AbortSignal,
  ): Promise<void> {
    const resp = await fetch(`/api/chats/${chatId}/ask`, {
      method: "POST",
      headers: apiHeaders({ "content-type": "application/json" }),
      body: JSON.stringify({ content, mode, think }),
      signal,
    });
    if (!resp.ok) {
      const payload = (await resp.json().catch(() => ({ code: "INTERNAL" }))) as ErrorPayload;
      throw payload;
    }
    if (!resp.body) return;
    const reader = resp.body.getReader();
    const decoder = new TextDecoder();
    let buffer = "";
    while (true) {
      const { value, done } = await reader.read();
      if (done) break;
      buffer += decoder.decode(value, { stream: true });
      const blocks = buffer.split("\n\n");
      buffer = blocks.pop() ?? "";
      for (const block of blocks) {
        for (const line of block.split("\n")) {
          if (line.startsWith("data:")) {
            const json = line.slice(5).trim();
            if (!json) continue;
            try {
              onEvent(JSON.parse(json) as AnswerStreamEvent);
            } catch {
              // ignore malformed SSE chunk
            }
          }
        }
      }
    }
  },

  async attributeSpan(
    chatId: number,
    messageId: number,
    selection: string,
    n?: number,
  ): Promise<AttributionMatch[]> {
    if (isTauri()) {
      return tauriInvoke<AttributionMatch[]>("attribute_span", {
        chatId,
        messageId,
        selection,
        nFilter: n ?? null,
      });
    }
    const data = await httpJson<{ matches: AttributionMatch[] }>("/api/verify/attribute", {
      method: "POST",
      body: JSON.stringify({ chat_id: chatId, message_id: messageId, selection, n: n ?? null }),
    });
    return data.matches;
  },

  async verifyDraft(
    collectionIds: number[],
    fileIds: number[] | null,
    draft: string,
  ): Promise<DraftCheckResult> {
    return httpJson<DraftCheckResult>("/api/verify/draft", {
      method: "POST",
      body: JSON.stringify({ collection_ids: collectionIds, file_ids: fileIds, draft }),
    });
  },

  async compareDocuments(
    collectionIds: number[],
    fileIds: number[] | null,
    topic?: string,
  ): Promise<CompareResult> {
    return httpJson<CompareResult>("/api/verify/compare", {
      method: "POST",
      body: JSON.stringify({
        collection_ids: collectionIds,
        file_ids: fileIds,
        topic: topic || null,
      }),
    });
  },

  async checkStale(messageId: number): Promise<StaleSource[]> {
    if (isTauri()) return tauriInvoke<StaleSource[]>("check_stale_sources", { messageId });
    const data = await httpJson<{ stale: StaleSource[] }>(`/api/messages/${messageId}/stale`);
    return data.stale;
  },

  async listHighlights(): Promise<Highlight[]> {
    if (isTauri()) return tauriInvoke<Highlight[]>("list_highlights");
    const data = await httpJson<{ highlights: Highlight[] }>("/api/highlights");
    return data.highlights;
  },

  async createHighlight(
    text: string,
    chatId: number,
    messageId: number,
    start: number,
    end: number,
  ): Promise<Highlight> {
    if (isTauri()) {
      return tauriInvoke<Highlight>("create_highlight", { text, chatId, messageId, start, end });
    }
    return httpJson<Highlight>("/api/highlights", {
      method: "POST",
      body: JSON.stringify({ text, chat_id: chatId, message_id: messageId, start, end }),
    });
  },

  async deleteHighlight(id: number): Promise<void> {
    if (isTauri()) {
      await tauriInvoke("delete_highlight", { highlightId: id });
      return;
    }
    await httpJson(`/api/highlights/${id}`, { method: "DELETE" });
  },

  async getSecretStatus(provider: string): Promise<boolean> {
    if (isTauri()) return tauriInvoke<boolean>("has_api_key", { provider });
    const data = await httpJson<{ configured: boolean }>(
      `/api/secrets/${encodeURIComponent(provider)}`,
    );
    return data.configured;
  },

  async setSecret(provider: string, key: string): Promise<void> {
    if (isTauri()) {
      await tauriInvoke("set_api_key", { provider, key });
      return;
    }
    await httpJson(`/api/secrets/${encodeURIComponent(provider)}`, {
      method: "PUT",
      body: JSON.stringify({ key }),
    });
  },

  async deleteSecret(provider: string): Promise<void> {
    if (isTauri()) {
      await tauriInvoke("delete_api_key", { provider });
      return;
    }
    await httpJson(`/api/secrets/${encodeURIComponent(provider)}`, { method: "DELETE" });
  },

  async updateSettings(patch: SettingsPatch): Promise<Settings> {
    if (isTauri()) return tauriInvoke<Settings>("update_settings", { patch });
    return httpJson<Settings>("/api/settings", {
      method: "PATCH",
      body: JSON.stringify(patch),
    });
  },

  async getCatalog(): Promise<ModelCatalog> {
    if (isTauri()) return tauriInvoke<ModelCatalog>("get_catalog");
    return httpJson<ModelCatalog>("/api/catalog");
  },

  async getDiagnostics(): Promise<Record<string, unknown>> {
    if (isTauri()) return tauriInvoke<Record<string, unknown>>("get_diagnostics");
    return httpJson<Record<string, unknown>>("/api/diagnostics");
  },

  async exportFile(
    format: ExportFormat,
    doc: ExportDocument,
  ): Promise<{ filename: string; mime: string; blob: Blob }> {
    if (isTauri()) {
      const payload = await tauriInvoke<{ filename: string; mime: string; bytes: number[] }>(
        "export_document",
        { format, document: doc },
      );
      return {
        filename: payload.filename,
        mime: payload.mime,
        blob: new Blob([new Uint8Array(payload.bytes)], { type: payload.mime }),
      };
    }
    const resp = await fetch("/api/export", {
      method: "POST",
      headers: apiHeaders({ "content-type": "application/json" }),
      body: JSON.stringify({ format, document: doc }),
    });
    if (!resp.ok) {
      const payload = (await resp.json().catch(() => ({ code: "INTERNAL" }))) as ErrorPayload;
      throw payload;
    }
    const disp = resp.headers.get("content-disposition") ?? "";
    const match = disp.match(/filename="([^"]+)"/);
    const ext = format === "markdown" ? "md" : format === "typst" ? "typ" : format;
    const filename = match?.[1] ?? `tamra-export.${ext}`;
    const mime = resp.headers.get("content-type") ?? "application/octet-stream";
    const blob = await resp.blob();
    return { filename, mime, blob };
  },

  subscribeEvents(onEvent: (evt: CoreEvent) => void): () => void {
    if (isTauri() && window.__TAURI__?.event?.listen) {
      let unlisten: (() => void) | null = null;
      let cancelled = false;
      void window.__TAURI__.event.listen<CoreEvent>("tamra://event", (e) => {
        if (!cancelled) onEvent(e.payload);
      }).then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      });
      return () => {
        cancelled = true;
        unlisten?.();
      };
    }

    // Push SSE stream (zero polling). Falls back quietly when disconnected (e.g., jsdom tests).
    if (typeof AbortController === "undefined" || typeof fetch === "undefined") {
      return () => {};
    }
    const controller = new AbortController();
    void (async () => {
      try {
        const resp = await fetch("/api/events", {
          headers: apiHeaders(),
          signal: controller.signal,
        });
        if (!resp.ok || !resp.body) return;
        const reader = resp.body.getReader();
        const decoder = new TextDecoder();
        let buffer = "";
        while (!controller.signal.aborted) {
          const { value, done } = await reader.read();
          if (done) break;
          buffer += decoder.decode(value, { stream: true });
          const blocks = buffer.split("\n\n");
          buffer = blocks.pop() ?? "";
          for (const block of blocks) {
            for (const line of block.split("\n")) {
              if (line.startsWith("data:")) {
                const raw = line.slice(5).trim();
                if (!raw) continue;
                try {
                  onEvent(JSON.parse(raw) as CoreEvent);
                } catch {
                  // ignore malformed event
                }
              }
            }
          }
        }
      } catch {
        // stream closed or running in offline test mode
      }
    })();
    return () => controller.abort();
  },
};
