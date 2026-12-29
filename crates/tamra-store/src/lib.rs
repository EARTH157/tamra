//! Single-file SQLite storage for Tamra 2.0.
//!
//! Keeps exact migration compatibility with Python v0.1.x databases (schema v1..v7),
//! upgrades in place to schema v8 (`workspace_mode`, `file_kind`, `page_count`,
//! `messages.thinking`, `messages.usage_json`, `chat_files`, and `messages_fts`),
//! and separates serialized writes from concurrent WAL read connections.

pub mod models;
pub mod repo;
pub mod schema;

pub use models::{
    Capabilities, Chat, ChunkInput, ChunkRecord, Collection, FileRecord, Highlight, MessageRecord,
    OcrPage, SourceRecord, StaleSource, WorkspaceMode, EMBEDDING_DIM, FILE_STATUSES,
};
pub use repo::{Store, StoreError};
pub use schema::SCHEMA_VERSION;
