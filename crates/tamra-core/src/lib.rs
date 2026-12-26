//! Tamra 2.0 core orchestrator: typed i18n errors, v2 settings migration, broadcast event bus,
//! Managed Workspace Vault vs. Read-Only Linked Folder rules, and token-gated local Axum HTTP/MCP API.

pub mod core;
pub mod error;
pub mod events;
pub mod http;
pub mod settings;

pub use core::{AddedFile, TamraCore, WorkspaceSummary, DEFAULT_EMBEDDING_MODEL_ID};
pub use error::{ErrorCode, ErrorPayload, TamraError};
pub use events::CoreEvent;
pub use http::{build_router, HttpState, CONTENT_SECURITY_POLICY};
pub use settings::{AppLanguage, AppTheme, Settings, SettingsPatch};
