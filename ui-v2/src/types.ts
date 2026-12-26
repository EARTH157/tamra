export type AppTheme = "studio_light" | "studio_dark" | "warm_paper";
export type AppLanguage = "auto" | "en" | "th";
export type ResolvedLang = "en" | "th";
export type WorkspaceMode = "managed" | "linked";
export type CenterMode = "synthesis" | "compare" | "draft" | "map";
export type ExportFormat = "docx" | "pdf" | "typst" | "markdown";

export type ErrorCode =
  | "WORKSPACE_NAME_TAKEN"
  | "WORKSPACE_NOT_FOUND"
  | "BAD_WORKSPACE_NAME"
  | "FOLDER_MISSING"
  | "FOLDER_OVERLAP"
  | "FOLDER_NOT_ALLOWED"
  | "LINKED_FOLDER_READ_ONLY"
  | "FILE_UNSUPPORTED"
  | "FILE_NAME_NOT_ALLOWED"
  | "FILE_TOO_LARGE"
  | "FILE_ALREADY_EXISTS"
  | "MODEL_MISSING"
  | "API_KEY_MISSING"
  | "STREAM_BUSY"
  | "INVALID_SETTINGS"
  | "UNAUTHORIZED"
  | "INTERNAL";

export interface ErrorPayload {
  code: ErrorCode;
  params?: Record<string, unknown>;
  detail?: string;
}

export interface Capabilities {
  sqlite_version: string;
  vec_version: string;
  fts5_trigram: boolean;
}

export interface Settings {
  mode: "local" | "api";
  local_model_id: string | null;
  local_context: string;
  api_preset: string;
  api_provider: string;
  api_model: string;
  api_base_url: string;
  language: AppLanguage;
  theme: AppTheme;
  accent: string;
  text_size: "small" | "default" | "large" | string;
  spacing: "comfortable" | "compact" | string;
  ask_before_delete: boolean;
  mcp_enabled: boolean;
  auto_update: boolean;
  memory_evict_secs: number;
  export_paper: "a4" | "letter" | string;
  export_orientation: "portrait" | "landscape" | string;
  export_margin_mm: number;
  export_font_pt: number;
  export_org: string;
  export_note: string;
  export_logo: boolean;
}

export type SettingsPatch = Partial<Settings>;

export interface Collection {
  id: number;
  name: string;
  folder_path: string;
  embedding_model_id: string;
  created_at: string;
  notes: string;
  workspace_mode: WorkspaceMode;
}

export interface WorkspaceSummary extends Collection {
  counts: Record<string, number>;
}

export interface FileRecord {
  id: number;
  collection_id: number;
  rel_path: string;
  size: number;
  mtime: number;
  content_hash: string | null;
  status: "pending" | "indexing" | "indexed" | "failed" | "skipped" | string;
  error: string | null;
  indexed_at: string | null;
  needs_ocr: boolean;
  file_kind: string;
  page_count: number | null;
}

export interface FilePreview {
  file_id: number;
  collection_id: number;
  rel_path: string;
  file_kind: string;
  size: number;
  status: string;
  page_count: number | null;
  content: string;
  truncated: boolean;
}

export interface AddedFile {
  file_id: number;
  rel_path: string;
  file_kind: string;
  size: number;
}

export interface ReindexReport {
  scanned: number;
  indexed: number;
  skipped: number;
  failed: number;
}

export interface Chat {
  id: number;
  title: string;
  created_at: string;
  updated_at: string;
  collection_id: number | null;
  scope: number[];
  file_scope: number[];
}

export interface SourceRecord {
  n: number;
  chunk_id: number | null;
  file_id: number | null;
  rel_path: string;
  text: string;
  location: Record<string, unknown>;
  file_hash: string | null;
}

export interface MessageRecord {
  id: number;
  role: "user" | "assistant" | string;
  content: string;
  provider: string | null;
  model: string | null;
  created_at: string;
  thinking: string | null;
  usage: {
    prompt_tokens?: number | null;
    completion_tokens?: number | null;
    tokens_per_sec?: number | null;
  } | null;
  sources: SourceRecord[];
}

export interface Highlight {
  id: number;
  text: string;
  chat_id: number | null;
  message_id: number | null;
  start: number;
  end: number;
  chat_title: string;
  created_at: string;
}

export interface StaleSource {
  n: number;
  file_id: number | null;
  rel_path: string;
  reason: string;
  hash_at_answer: string | null;
  current_hash: string | null;
}

export interface AttributionMatch {
  n: number;
  file: string;
  label: string;
  status: "exact" | "strong" | "partial" | "weak" | "none" | string;
  score: number;
  quote: string;
  number_warnings: string[];
}

export interface DraftVerdict {
  sentence: string;
  verdict: "supported" | "partial" | "contradicted" | "not_in_sources" | string;
  explanation: string;
  cited_sources: number[];
  number_warnings: string[];
}

export interface DraftCheckResult {
  verdicts: DraftVerdict[];
  sources: SourceRecord[];
}

export interface ContradictionReport {
  topic: string;
  claim_a: string;
  source_a: number;
  claim_b: string;
  source_b: number;
  severity: "high" | "medium" | "low" | string;
  explanation: string;
}

export interface CompareResult {
  contradictions: ContradictionReport[];
  sources: SourceRecord[];
}

export interface PresetModel {
  id: string;
  label: string;
  context_window: number;
  supports_thinking: boolean;
  recommended: boolean;
}

export interface ProviderPreset {
  id: string;
  label: string;
  kind: "anthropic" | "openai_compat" | "gemini";
  base_url: string;
  requires_api_key: boolean;
  is_local_server: boolean;
  key_help_url: string | null;
  models: PresetModel[];
}

export interface ModelCatalogEntry {
  id: string;
  role: "llm" | "embedding" | "reranker" | "ocr";
  name: string;
  tier: string | null;
  license: string;
  languages: string[];
  context_length: number;
  thinking: boolean;
  min_vram_gb: number;
}

export interface ModelCatalog {
  version: number;
  models: ModelCatalogEntry[];
}

export type CoreEvent =
  | { type: "workspace_updated"; collection_id: number }
  | {
      type: "indexing_progress";
      collection_id: number;
      file: string;
      done: number;
      total: number;
      ocr_page: [number, number] | null;
    }
  | {
      type: "file_indexed";
      collection_id: number;
      file_id: number;
      status: string;
      error_code: ErrorCode | null;
    }
  | {
      type: "download_progress";
      model_id: string;
      bytes_done: number;
      bytes_total: number;
      speed_bps: number;
      eta_secs: number | null;
    }
  | { type: "model_state_changed"; slot: string; state: string; detail: string | null }
  | { type: "stale_sources_detected"; message_id: number; file_ids: number[] };

export type AnswerStreamEvent =
  | { type: "sources"; sources: SourceRecord[] }
  | { type: "thinking"; text: string }
  | { type: "delta"; text: string }
  | {
      type: "usage";
      prompt_tokens?: number | null;
      completion_tokens?: number | null;
      tokens_per_sec?: number | null;
    }
  | { type: "done"; message_id: number; content: string; sources: SourceRecord[] }
  | { type: "error"; code: ErrorCode; detail: string };

export interface ExportDocument {
  language: ResolvedLang;
  title: string;
  question: string;
  answer: string;
  page: {
    paper: string;
    orientation: string;
    margin_mm: number;
    font_pt: number;
  };
  header: {
    org: string;
    note: string;
  };
  sources: { n: number; file: string; label: string; text: string }[];
  draft_verdicts: {
    sentence: string;
    verdict: string;
    explanation: string;
    cited_sources: number[];
    number_warnings: string[];
  }[];
}
