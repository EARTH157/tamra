//! Parallel document indexer (`rayon` parse/chunk + batched embeddings + atomic SQLite writes)
//! and debounced read-only filesystem watcher for Linked Folders.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use notify_debouncer_mini::notify::RecursiveMode;
use notify_debouncer_mini::{new_debouncer, DebounceEventResult, DebouncedEventBatch, Debouncer};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tamra_ai::Embedder;
use tamra_ingest::{
    chunk_document, parse_file_with_backends, scan_folder, whitespace_token_spans, OcrBackend,
    PdfBackend, ScannedFile, CHUNK_TOKENS, OVERLAP_TOKENS,
};
use tamra_store::{ChunkInput, Store, WorkspaceMode};
use tokio::sync::{broadcast, mpsc};

use crate::error::{ErrorCode, TamraError};
use crate::events::CoreEvent;

const EMBED_BATCH_SIZE: usize = 16;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReindexReport {
    pub collection_id: i64,
    pub scanned: usize,
    pub indexed: usize,
    pub skipped_unchanged: usize,
    pub removed: usize,
    pub failed: usize,
}

fn sha256_path(path: &Path) -> Result<String, std::io::Error> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub struct IndexerService {
    store: Arc<Store>,
    embedder: Arc<dyn Embedder>,
    pdf_backend: Option<Arc<dyn PdfBackend>>,
    ocr_backend: Option<Arc<dyn OcrBackend>>,
    events: broadcast::Sender<CoreEvent>,
}

impl IndexerService {
    pub fn new(
        store: Arc<Store>,
        embedder: Arc<dyn Embedder>,
        events: broadcast::Sender<CoreEvent>,
    ) -> Self {
        Self {
            store,
            embedder,
            pdf_backend: None,
            ocr_backend: None,
            events,
        }
    }

    pub fn with_backends(
        mut self,
        pdf_backend: Option<Arc<dyn PdfBackend>>,
        ocr_backend: Option<Arc<dyn OcrBackend>>,
    ) -> Self {
        self.pdf_backend = pdf_backend;
        self.ocr_backend = ocr_backend;
        self
    }

    fn emit(&self, evt: CoreEvent) {
        let _ = self.events.send(evt);
    }

    /// Reconcile a collection's folder/vault against SQLite, parse/chunk modified files in parallel
    /// via `rayon`, embed in batches, write atomically, and broadcast progress events.
    pub fn reindex_collection(&self, collection_id: i64) -> Result<ReindexReport, TamraError> {
        let col = self
            .store
            .get_collection(collection_id)?
            .ok_or_else(|| TamraError::new(ErrorCode::WorkspaceNotFound))?;
        let folder = PathBuf::from(&col.folder_path);
        if !folder.is_dir() {
            return Err(TamraError::with_detail(
                ErrorCode::FolderMissing,
                col.folder_path,
            ));
        }

        let scan = scan_folder(&folder);
        let existing_files = self.store.list_files(collection_id)?;
        let existing_by_path: HashMap<String, _> = existing_files
            .into_iter()
            .map(|f| (f.rel_path.clone(), f))
            .collect();

        let found_paths: HashSet<String> = scan.files.iter().map(|f| f.rel_path.clone()).collect();
        let mut removed = 0usize;
        for (rel_path, record) in &existing_by_path {
            if !found_paths.contains(rel_path) {
                self.store.delete_file(record.id)?;
                removed += 1;
            }
        }

        let mut to_index: Vec<(i64, ScannedFile)> = Vec::new();
        let mut skipped_unchanged = 0usize;
        for sf in &scan.files {
            if let Some(prev) = existing_by_path.get(&sf.rel_path) {
                let same_size = prev.size == sf.size as i64;
                let same_mtime = (prev.mtime - sf.mtime).abs() < 0.01;
                if prev.status == "indexed" && same_size && same_mtime {
                    skipped_unchanged += 1;
                    continue;
                }
            }
            let file_id = self.store.upsert_file(
                collection_id,
                &sf.rel_path,
                sf.size as i64,
                sf.mtime,
                sf.kind.as_str(),
                None,
            )?;
            to_index.push((file_id, sf.clone()));
        }

        let total = to_index.len();
        if total == 0 {
            if removed > 0 {
                self.emit(CoreEvent::WorkspaceUpdated { collection_id });
            }
            return Ok(ReindexReport {
                collection_id,
                scanned: scan.files.len(),
                indexed: 0,
                skipped_unchanged,
                removed,
                failed: 0,
            });
        }

        // Phase 1: parse, hash, and chunk files concurrently across CPU cores via rayon.
        let pdf_ref = self.pdf_backend.clone();
        let ocr_ref = self.ocr_backend.clone();
        let parsed_items: Vec<_> = to_index
            .into_par_iter()
            .map(|(file_id, sf)| {
                let hash = sha256_path(&sf.abs_path);
                let parsed = parse_file_with_backends(
                    &sf.abs_path,
                    pdf_ref.as_deref(),
                    ocr_ref.as_deref(),
                );
                let chunks = parsed.as_ref().ok().map(|doc| {
                    chunk_document(doc, whitespace_token_spans, CHUNK_TOKENS, OVERLAP_TOKENS)
                });
                (file_id, sf, hash, parsed, chunks)
            })
            .collect();

        // Phase 2: embed in bounded batches and commit each file inside one SQLite transaction.
        let mut indexed = 0usize;
        let mut failed = 0usize;
        for (idx, (file_id, sf, hash_res, parsed_res, chunks_opt)) in
            parsed_items.into_iter().enumerate()
        {
            self.emit(CoreEvent::IndexingProgress {
                collection_id,
                file: sf.rel_path.clone(),
                done: idx,
                total,
                ocr_page: None,
            });

            let (Ok(content_hash), Ok(doc), Some(chunks)) = (hash_res, parsed_res, chunks_opt)
            else {
                failed += 1;
                self.emit(CoreEvent::FileIndexed {
                    collection_id,
                    file_id,
                    status: "failed".into(),
                    error_code: Some(ErrorCode::FileUnsupported),
                });
                continue;
            };

            let mut all_vectors: Vec<Vec<f32>> = Vec::with_capacity(chunks.len());
            let mut embed_failed = false;
            for batch in chunks.chunks(EMBED_BATCH_SIZE) {
                let texts: Vec<String> = batch.iter().map(|c| c.text.clone()).collect();
                match self.embedder.embed(&texts) {
                    Ok(vecs) => all_vectors.extend(vecs),
                    Err(e) => {
                        tracing::warn!(file = %sf.rel_path, error = %e, "embedding failed");
                        embed_failed = true;
                        break;
                    }
                }
            }
            if embed_failed || all_vectors.len() != chunks.len() {
                failed += 1;
                self.emit(CoreEvent::FileIndexed {
                    collection_id,
                    file_id,
                    status: "failed".into(),
                    error_code: Some(ErrorCode::ModelMissing),
                });
                continue;
            }

            let pairs: Vec<(ChunkInput, Vec<f32>)> = chunks
                .into_iter()
                .zip(all_vectors)
                .filter_map(|(c, v)| {
                    serde_json::to_value(&c.location)
                        .ok()
                        .map(|loc| (ChunkInput { text: c.text, location: loc }, v))
                })
                .collect();
            let needs_ocr = !doc.ocr_pages.is_empty();
            if self
                .store
                .replace_file_chunks(
                    file_id,
                    collection_id,
                    &pairs,
                    &content_hash,
                    doc.note.as_deref(),
                    &[],
                    needs_ocr,
                    doc.page_count,
                )
                .is_ok()
            {
                indexed += 1;
                self.emit(CoreEvent::FileIndexed {
                    collection_id,
                    file_id,
                    status: "indexed".into(),
                    error_code: None,
                });
            } else {
                failed += 1;
                self.emit(CoreEvent::FileIndexed {
                    collection_id,
                    file_id,
                    status: "failed".into(),
                    error_code: Some(ErrorCode::Internal),
                });
            }
        }

        self.emit(CoreEvent::IndexingProgress {
            collection_id,
            file: String::new(),
            done: total,
            total,
            ocr_page: None,
        });
        self.emit(CoreEvent::WorkspaceUpdated { collection_id });

        Ok(ReindexReport {
            collection_id,
            scanned: scan.files.len(),
            indexed,
            skipped_unchanged,
            removed,
            failed,
        })
    }
}

/// Strictly read-only debounced filesystem watcher for `WorkspaceMode::Linked` folders.
pub struct FolderWatcher {
    debouncer: Debouncer<notify_debouncer_mini::notify::RecommendedWatcher>,
}

impl FolderWatcher {
    /// Start watching `collection_id`'s folder with a 2-second debounce, sending `collection_id`
    /// over `tx` whenever files change.
    pub fn watch_collection(
        collection_id: i64,
        mode: WorkspaceMode,
        folder: &Path,
        tx: mpsc::Sender<i64>,
    ) -> Result<Self, TamraError> {
        // Both Managed Vault and Linked Folders can trigger read-only reconcile on disk changes.
        let _ = mode;
        let mut debouncer = new_debouncer(
            Duration::from_secs(2),
            move |res: DebounceEventResult| match res {
                Ok(DebouncedEventBatch::Events(events)) if !events.is_empty() => {
                    let _ = tx.try_send(collection_id);
                }
                Ok(DebouncedEventBatch::Rescan) => {
                    let _ = tx.try_send(collection_id);
                }
                _ => {}
            },
        )
        .map_err(|e| TamraError::with_detail(ErrorCode::Internal, format!("watcher init: {e}")))?;

        debouncer
            .watcher()
            .watch(folder, RecursiveMode::Recursive)
            .map_err(|e| TamraError::with_detail(ErrorCode::Internal, format!("watcher add: {e}")))?;
        Ok(Self { debouncer })
    }

    pub fn unwatch(&mut self, folder: &Path) {
        let _ = self.debouncer.watcher().unwatch(folder);
    }
}
