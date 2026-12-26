//! Core orchestrator enforcing Hybrid Storage rules (Managed Vault vs. Read-Only Linked Folders),
//! parallel indexing, secrets management, RAG answering, and Stage-1/2 verification.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use serde_json::json;
use tamra_ai::{Embedder, HashEmbedder, Reranker};
use tamra_ingest::{FileKind, MAX_FILE_BYTES};
use tamra_llm::{MemoryBudget, MemoryManager};
use tamra_store::{Collection, FileRecord, Store, WorkspaceMode};
use tokio::sync::broadcast;

use crate::error::{ErrorCode, TamraError};
use crate::events::CoreEvent;
use crate::indexer::{IndexerService, ReindexReport};
use crate::rag::AnswerService;
use crate::secrets::{OsKeyringStore, SecretStore};
use crate::settings::{Settings, SettingsPatch};

pub const DEFAULT_EMBEDDING_MODEL_ID: &str = "bge-m3-int8@Xenova/bge-m3:4de13258";
const MAX_WORKSPACE_NAME: usize = 80;
const RESERVED_WIN_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceSummary {
    pub id: i64,
    pub name: String,
    pub folder_path: String,
    pub workspace_mode: WorkspaceMode,
    pub notes: String,
    pub embedding_model_id: String,
    pub stale_index: bool,
    pub counts: BTreeMap<String, i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddedFile {
    pub file_id: i64,
    pub rel_path: String,
    pub file_kind: String,
    pub size: u64,
}

pub struct TamraCore {
    pub data_dir: PathBuf,
    pub store: Arc<Store>,
    pub embedder: Arc<dyn Embedder>,
    pub secrets: Arc<dyn SecretStore>,
    pub indexer: Arc<IndexerService>,
    pub answer: Arc<AnswerService>,
    pub memory: Mutex<MemoryManager>,
    events: broadcast::Sender<CoreEvent>,
}

impl TamraCore {
    /// Production constructor using `OsKeyringStore` and `HashEmbedder` fallback until
    /// ONNX Runtime + `bge-m3` model weights are installed and explicitly loaded.
    pub fn open(data_dir: impl AsRef<Path>) -> Result<Self, TamraError> {
        Self::open_with_components(
            data_dir,
            Arc::new(HashEmbedder::new()),
            None,
            Arc::new(OsKeyringStore::new()),
        )
    }

    /// Dependency-injected constructor used by tests and custom runtime configurations.
    pub fn open_with_components(
        data_dir: impl AsRef<Path>,
        embedder: Arc<dyn Embedder>,
        reranker: Option<Arc<dyn Reranker>>,
        secrets: Arc<dyn SecretStore>,
    ) -> Result<Self, TamraError> {
        let data_dir = data_dir.as_ref().to_path_buf();
        std::fs::create_dir_all(data_dir.join("vault"))?;
        let store = Arc::new(Store::open(data_dir.join("tamra.db"))?);
        let (events, _) = broadcast::channel(256);
        let indexer = Arc::new(IndexerService::new(
            Arc::clone(&store),
            Arc::clone(&embedder),
            events.clone(),
        ));
        let answer = Arc::new(AnswerService::new(
            Arc::clone(&store),
            Arc::clone(&embedder),
            reranker,
        ));
        Ok(Self {
            data_dir,
            store,
            embedder,
            secrets,
            indexer,
            answer,
            memory: Mutex::new(MemoryManager::new(MemoryBudget::default())),
            events,
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<CoreEvent> {
        self.events.subscribe()
    }

    fn emit(&self, event: CoreEvent) {
        let _ = self.events.send(event);
    }

    pub fn vault_dir(&self, collection_id: i64) -> PathBuf {
        self.data_dir.join("vault").join(collection_id.to_string())
    }

    pub fn settings(&self) -> Result<Settings, TamraError> {
        let raw = self.store.all_settings()?;
        Ok(Settings::from_raw_map(&raw))
    }

    pub fn update_settings(&self, patch: &SettingsPatch) -> Result<Settings, TamraError> {
        let current = self.settings()?;
        let changes = current.validate_and_diff(patch)?;
        if !changes.is_empty() {
            self.store.set_settings(&changes)?;
        }
        self.settings()
    }

    pub fn list_workspaces(&self) -> Result<Vec<WorkspaceSummary>, TamraError> {
        let active_model = self.embedder.model_id();
        let collections = self.store.list_collections()?;
        let mut out = Vec::with_capacity(collections.len());
        for col in collections {
            let counts = self.store.status_counts(col.id)?;
            let stale_index = col.embedding_model_id != active_model
                && col.embedding_model_id != DEFAULT_EMBEDDING_MODEL_ID;
            out.push(WorkspaceSummary {
                id: col.id,
                name: col.name,
                folder_path: col.folder_path,
                workspace_mode: col.workspace_mode,
                notes: col.notes,
                embedding_model_id: col.embedding_model_id,
                stale_index,
                counts,
            });
        }
        Ok(out)
    }

    /// Create a Managed Workspace (stores dropped files inside Tamra's vault) or a
    /// Read-Only Linked Folder (watches an external folder without modifying it).
    pub fn create_workspace(
        &self,
        name: &str,
        workspace_mode: WorkspaceMode,
        linked_folder: Option<&Path>,
    ) -> Result<Collection, TamraError> {
        let cleaned_name = clean_workspace_name(name)?;
        let initial_folder = match workspace_mode {
            WorkspaceMode::Managed => self.data_dir.join("vault").join("pending"),
            WorkspaceMode::Linked => {
                let raw = linked_folder.ok_or_else(|| {
                    TamraError::with_detail(ErrorCode::FolderMissing, "linked_folder required")
                })?;
                let canonical = std::fs::canonicalize(raw).map_err(|_| {
                    TamraError::with_detail(ErrorCode::FolderMissing, raw.display().to_string())
                })?;
                if !canonical.is_dir() {
                    return Err(TamraError::with_detail(
                        ErrorCode::FolderMissing,
                        canonical.display().to_string(),
                    ));
                }
                self.validate_linked_folder(&canonical)?;
                canonical
            }
        };
        let mut col = self.store.create_collection(
            &cleaned_name,
            &initial_folder.to_string_lossy(),
            self.embedder.model_id(),
            workspace_mode,
        )?;
        if workspace_mode == WorkspaceMode::Managed {
            let vault = self.vault_dir(col.id);
            std::fs::create_dir_all(&vault)?;
            let vault_str = vault.to_string_lossy().to_string();
            if let Some(updated) = self
                .store
                .update_collection(col.id, None, None, Some(&vault_str))?
            {
                col = updated;
            }
        }
        self.emit(CoreEvent::WorkspaceUpdated {
            collection_id: col.id,
        });
        Ok(col)
    }

    pub fn update_workspace(
        &self,
        collection_id: i64,
        name: Option<&str>,
        notes: Option<&str>,
    ) -> Result<Collection, TamraError> {
        let clean_name = match name {
            Some(n) => Some(clean_workspace_name(n)?),
            None => None,
        };
        let updated = self
            .store
            .update_collection(collection_id, clean_name.as_deref(), notes, None)?
            .ok_or_else(|| TamraError::new(ErrorCode::WorkspaceNotFound))?;
        self.emit(CoreEvent::WorkspaceUpdated { collection_id });
        Ok(updated)
    }

    pub fn delete_workspace(&self, collection_id: i64) -> Result<usize, TamraError> {
        let deleted = self
            .store
            .delete_collection(collection_id)?
            .ok_or_else(|| TamraError::new(ErrorCode::WorkspaceNotFound))?;
        self.emit(CoreEvent::WorkspaceUpdated { collection_id });
        Ok(deleted)
    }

    pub fn reindex_workspace(&self, collection_id: i64) -> Result<ReindexReport, TamraError> {
        self.indexer.reindex_collection(collection_id)
    }

    pub fn list_workspace_files(&self, collection_id: i64) -> Result<Vec<FileRecord>, TamraError> {
        if self.store.get_collection(collection_id)?.is_none() {
            return Err(TamraError::new(ErrorCode::WorkspaceNotFound));
        }
        Ok(self.store.list_files(collection_id)?)
    }

    /// Delete a file record from the index; for Managed Workspaces also removes the vault copy.
    /// Linked Folder user files on disk are NEVER deleted.
    pub fn delete_workspace_file(
        &self,
        collection_id: i64,
        file_id: i64,
    ) -> Result<(), TamraError> {
        let col = self
            .store
            .get_collection(collection_id)?
            .ok_or_else(|| TamraError::new(ErrorCode::WorkspaceNotFound))?;
        let file = self
            .store
            .get_file(file_id)?
            .ok_or_else(|| TamraError::new(ErrorCode::WorkspaceNotFound))?;
        if file.collection_id != collection_id {
            return Err(TamraError::new(ErrorCode::WorkspaceNotFound));
        }
        self.store.delete_file(file_id)?;
        if col.workspace_mode == WorkspaceMode::Managed {
            let vault_file = self.vault_dir(collection_id).join(&file.rel_path);
            let _ = std::fs::remove_file(vault_file);
        }
        self.emit(CoreEvent::WorkspaceUpdated { collection_id });
        Ok(())
    }

    /// Add a dropped/uploaded file into a **Managed Workspace Vault**.
    /// Refuses mutation of **Linked Folders** with `LINKED_FOLDER_READ_ONLY` so Tamra
    /// strictly honors its read-only promise for user folders.
    pub fn add_file_bytes(
        &self,
        collection_id: i64,
        file_name: &str,
        bytes: &[u8],
    ) -> Result<AddedFile, TamraError> {
        let col = self
            .store
            .get_collection(collection_id)?
            .ok_or_else(|| TamraError::new(ErrorCode::WorkspaceNotFound))?;
        if col.workspace_mode == WorkspaceMode::Linked {
            return Err(TamraError::with_params(
                ErrorCode::LinkedFolderReadOnly,
                json!({ "workspace": col.name }),
            ));
        }
        let clean_name = validate_file_name(file_name)?;
        let kind = FileKind::from_path(Path::new(&clean_name)).ok_or_else(|| {
            TamraError::with_params(ErrorCode::FileUnsupported, json!({ "file": clean_name }))
        })?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(TamraError::with_params(
                ErrorCode::FileTooLarge,
                json!({ "max_bytes": MAX_FILE_BYTES }),
            ));
        }
        let vault = self.vault_dir(collection_id);
        std::fs::create_dir_all(&vault)?;
        let dest = vault.join(&clean_name);
        if dest.exists() {
            return Err(TamraError::with_params(
                ErrorCode::FileAlreadyExists,
                json!({ "file": clean_name }),
            ));
        }
        std::fs::write(&dest, bytes)?;
        let mtime = std::fs::metadata(&dest)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        let file_id = self.store.upsert_file(
            collection_id,
            &clean_name,
            bytes.len() as i64,
            mtime,
            kind.as_str(),
            None,
        )?;
        self.emit(CoreEvent::WorkspaceUpdated { collection_id });
        Ok(AddedFile {
            file_id,
            rel_path: clean_name,
            file_kind: kind.as_str().to_string(),
            size: bytes.len() as u64,
        })
    }

    /// Copy an external file path into a Managed Workspace Vault without modifying the source file.
    pub fn add_file_from_path(
        &self,
        collection_id: i64,
        source_path: &Path,
    ) -> Result<AddedFile, TamraError> {
        let meta = std::fs::metadata(source_path).map_err(|_| {
            TamraError::with_detail(ErrorCode::FolderMissing, source_path.display().to_string())
        })?;
        if meta.len() > MAX_FILE_BYTES {
            return Err(TamraError::with_params(
                ErrorCode::FileTooLarge,
                json!({ "max_bytes": MAX_FILE_BYTES }),
            ));
        }
        let name = source_path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| TamraError::new(ErrorCode::FileNameNotAllowed))?;
        let bytes = std::fs::read(source_path)?;
        self.add_file_bytes(collection_id, name, &bytes)
    }

    fn validate_linked_folder(&self, candidate: &Path) -> Result<(), TamraError> {
        if let Ok(data_canon) = std::fs::canonicalize(&self.data_dir) {
            if paths_overlap(candidate, &data_canon) {
                return Err(TamraError::with_detail(
                    ErrorCode::FolderNotAllowed,
                    "cannot link Tamra data folder",
                ));
            }
        }
        if candidate.parent().is_none() {
            return Err(TamraError::with_detail(
                ErrorCode::FolderNotAllowed,
                "cannot link an entire filesystem root or drive",
            ));
        }
        for existing in self.store.list_collections()? {
            if existing.workspace_mode == WorkspaceMode::Linked {
                if let Ok(other) = std::fs::canonicalize(&existing.folder_path) {
                    if paths_overlap(candidate, &other) {
                        return Err(TamraError::with_params(
                            ErrorCode::FolderOverlap,
                            json!({ "existing": existing.name }),
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}

fn paths_overlap(a: &Path, b: &Path) -> bool {
    a == b || a.starts_with(b) || b.starts_with(a)
}

fn clean_workspace_name(raw: &str) -> Result<String, TamraError> {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let len = collapsed.chars().count();
    if !(1..=MAX_WORKSPACE_NAME).contains(&len) {
        return Err(TamraError::new(ErrorCode::BadWorkspaceName));
    }
    if collapsed.chars().any(|c| c.is_control()) {
        return Err(TamraError::new(ErrorCode::BadWorkspaceName));
    }
    Ok(collapsed)
}

fn validate_file_name(name: &str) -> Result<String, TamraError> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed != name.trim_matches(|c: char| c == ' ' || c == '.')
        || trimmed.starts_with('.')
        || trimmed.starts_with("~$")
        || trimmed
            .chars()
            .any(|c| matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control())
    {
        return Err(TamraError::new(ErrorCode::FileNameNotAllowed));
    }
    let stem = trimmed
        .split('.')
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    if RESERVED_WIN_NAMES.contains(&stem.as_str()) {
        return Err(TamraError::new(ErrorCode::FileNameNotAllowed));
    }
    if FileKind::from_path(Path::new(trimmed)).is_none() {
        return Err(TamraError::with_params(
            ErrorCode::FileUnsupported,
            json!({ "file": trimmed }),
        ));
    }
    Ok(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::MemorySecretStore;
    use tempfile::tempdir;

    #[test]
    fn managed_vault_accepts_dropped_files_while_linked_folder_is_read_only() {
        let dir = tempdir().unwrap();
        let data_dir = dir.path().join("data");
        let external_dir = dir.path().join("user_docs");
        std::fs::create_dir_all(&external_dir).unwrap();

        let core = TamraCore::open_with_components(
            &data_dir,
            Arc::new(HashEmbedder::new()),
            None,
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();
        let mut rx = core.subscribe();

        let managed = core
            .create_workspace("My Briefs", WorkspaceMode::Managed, None)
            .unwrap();
        let linked = core
            .create_workspace("Client Folder", WorkspaceMode::Linked, Some(&external_dir))
            .unwrap();

        let added = core
            .add_file_bytes(managed.id, "memo.md", b"# Key Clause\nNet 30 days")
            .unwrap();
        assert_eq!(added.rel_path, "memo.md");
        assert!(core.vault_dir(managed.id).join("memo.md").is_file());
        assert!(rx.try_recv().is_ok());

        let err = core
            .add_file_bytes(linked.id, "memo.md", b"should fail")
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::LinkedFolderReadOnly);
        assert!(!external_dir.join("memo.md").exists());
    }
}
