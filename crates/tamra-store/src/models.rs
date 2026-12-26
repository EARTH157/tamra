use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const EMBEDDING_DIM: usize = 1024;
pub const FILE_STATUSES: [&str; 5] = ["pending", "indexing", "indexed", "failed", "skipped"];

/// Storage ownership model for a workspace/collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceMode {
    /// Files dropped by the user are stored in Tamra's managed vault directory.
    Managed,
    /// Points to an external user folder watched strictly read-only.
    #[default]
    Linked,
}

impl WorkspaceMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Managed => "managed",
            Self::Linked => "linked",
        }
    }
}

impl fmt::Display for WorkspaceMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for WorkspaceMode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "managed" => Ok(Self::Managed),
            "linked" => Ok(Self::Linked),
            other => Err(format!("invalid workspace_mode: {other}")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    pub sqlite_version: String,
    pub vec_version: String,
    pub fts5_trigram: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collection {
    pub id: i64,
    pub name: String,
    pub folder_path: String,
    pub embedding_model_id: String,
    pub created_at: String,
    pub notes: String,
    pub workspace_mode: WorkspaceMode,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileRecord {
    pub id: i64,
    pub collection_id: i64,
    pub rel_path: String,
    pub size: i64,
    pub mtime: f64,
    pub content_hash: Option<String>,
    pub status: String,
    pub error: Option<String>,
    pub indexed_at: Option<String>,
    pub needs_ocr: bool,
    pub file_kind: String,
    pub page_count: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OcrPage {
    pub page: i64,
    pub text: String,
    pub boxes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChunkInput {
    pub text: String,
    pub location: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChunkRecord {
    pub id: i64,
    pub file_id: i64,
    pub collection_id: i64,
    pub rel_path: String,
    pub ord: i64,
    pub text: String,
    pub location: Value,
    pub file_hash: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chat {
    pub id: i64,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
    pub collection_id: Option<i64>,
    pub scope: Vec<i64>,
    pub file_scope: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceRecord {
    pub n: i64,
    pub chunk_id: Option<i64>,
    pub file_id: Option<i64>,
    pub rel_path: String,
    pub text: String,
    pub location: Value,
    pub file_hash: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MessageRecord {
    pub id: i64,
    pub role: String,
    pub content: String,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub created_at: String,
    pub thinking: Option<String>,
    pub usage: Option<Value>,
    pub sources: Vec<SourceRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Highlight {
    pub id: i64,
    pub text: String,
    pub chat_id: Option<i64>,
    pub message_id: Option<i64>,
    pub start: i64,
    pub end: i64,
    pub chat_title: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaleSource {
    pub n: i64,
    pub file_id: Option<i64>,
    pub rel_path: String,
    pub reason: String,
    pub hash_at_answer: Option<String>,
    pub current_hash: Option<String>,
}
