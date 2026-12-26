//! Tamra 2.0 core orchestrator: typed i18n errors, v2 settings migration, broadcast event bus,
//! Managed Workspace Vault vs. Read-Only Linked Folder rules, OS keyring secrets, parallel
//! indexer & watcher, RAG + Stage-1/2 verification, stdio MCP server, and local Axum HTTP/SSE API.

pub mod core;
pub mod error;
pub mod events;
pub mod http;
pub mod indexer;
pub mod mcp;
pub mod rag;
pub mod secrets;
pub mod settings;

pub use core::{AddedFile, FilePreview, TamraCore, WorkspaceSummary, DEFAULT_EMBEDDING_MODEL_ID};
pub use error::{ErrorCode, ErrorPayload, TamraError};
pub use events::CoreEvent;
pub use http::{build_router, build_router_with_ui, HttpState, CONTENT_SECURITY_POLICY};
pub use indexer::{FolderWatcher, IndexerService, ReindexReport};
pub use mcp::{handle_mcp_request, run_stdio_mcp};
pub use rag::{
    detect_language, format_location_label, resolve_cloud_provider, split_sentences, AnswerService,
    AnswerStreamEvent, CompareResult, DraftCheckResult, DraftVerdictWithWarnings,
    DEFAULT_MIN_SIMILARITY,
};
pub use secrets::{MemorySecretStore, OsKeyringStore, SecretStore};
pub use settings::{AppLanguage, AppTheme, Settings, SettingsPatch};
pub use tamra_search::{fts_query, AttributionMatch, MAX_FTS_TERMS};
