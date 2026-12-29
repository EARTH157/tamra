use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once};

use chrono::Utc;
use rusqlite::types::Value as SqlValue;
use rusqlite::{params, params_from_iter, Connection, OpenFlags, OptionalExtension, Row};
use serde_json::Value;
use thiserror::Error;

use crate::models::{
    Capabilities, Chat, ChunkInput, ChunkRecord, Collection, FileRecord, Highlight, MessageRecord,
    OcrPage, SourceRecord, StaleSource, WorkspaceMode, EMBEDDING_DIM, FILE_STATUSES,
};
use crate::schema::migrate;

static INIT_VEC: Once = Once::new();

const COLLECTION_COLS: &str =
    "id, name, folder_path, embedding_model_id, created_at, notes, workspace_mode";
const FILE_COLS: &str = "id, collection_id, rel_path, size, mtime, content_hash, status, error, indexed_at, needs_ocr, file_kind, page_count";

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("workspace name is already taken")]
    NameTaken,
    #[error("database schema {found} is newer than supported schema {supported}")]
    SchemaTooNew { found: i64, supported: i64 },
    #[error("invalid argument: {0}")]
    Invalid(String),
    #[error("not found: {0}")]
    NotFound(String),
}

fn ensure_sqlite_vec_registered() {
    INIT_VEC.call_once(|| {
        // Safety: sqlite3_vec_init is the standard C entrypoint exported by sqlite-vec.
        // Registering it via sqlite3_auto_extension makes `vec0` available to every new
        // connection opened in this process (both writer and WAL reader connections).
        #[allow(clippy::missing_transmute_annotations)]
        unsafe {
            rusqlite::ffi::sqlite3_auto_extension(Some(std::mem::transmute(
                sqlite_vec::sqlite3_vec_init as *const (),
            )));
        }
    });
}

fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn vector_to_bytes(vector: &[f32]) -> Result<Vec<u8>, StoreError> {
    if vector.len() != EMBEDDING_DIM {
        return Err(StoreError::Invalid(format!(
            "expected embedding of dim {EMBEDDING_DIM}, got {}",
            vector.len()
        )));
    }
    let mut bytes = Vec::with_capacity(EMBEDDING_DIM * 4);
    for v in vector {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    Ok(bytes)
}

fn configure_writer(conn: &Connection) -> Result<(), StoreError> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;",
    )?;
    Ok(())
}

fn configure_reader(conn: &Connection) -> Result<(), StoreError> {
    conn.execute_batch(
        "PRAGMA query_only = ON;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;",
    )?;
    Ok(())
}

/// Thread-safe SQLite store separating serialized writes from concurrent WAL readers.
pub struct Store {
    path: Option<PathBuf>,
    writer: Mutex<Connection>,
}

impl Store {
    /// Open or create a persistent SQLite database at `path` and migrate it to schema v8.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        ensure_sqlite_vec_registered();
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| StoreError::Invalid(format!("cannot create db dir: {e}")))?;
            }
        }
        let conn = Connection::open(&path)?;
        configure_writer(&conn)?;
        migrate(&conn)?;
        Ok(Self {
            path: Some(path),
            writer: Mutex::new(conn),
        })
    }

    /// Open an isolated in-memory database migrated to schema v8 (for tests).
    pub fn open_in_memory() -> Result<Self, StoreError> {
        ensure_sqlite_vec_registered();
        let conn = Connection::open_in_memory()?;
        configure_writer(&conn)?;
        migrate(&conn)?;
        Ok(Self {
            path: None,
            writer: Mutex::new(conn),
        })
    }

    /// Open a read-only WAL connection for concurrent reads when backed by a file.
    /// For in-memory databases, execute the closure directly against the writer connection.
    fn with_reader<T>(
        &self,
        f: impl FnOnce(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        if let Some(path) = &self.path {
            let conn = Connection::open_with_flags(
                path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            configure_reader(&conn)?;
            f(&conn)
        } else {
            let conn = self
                .writer
                .lock()
                .map_err(|_| StoreError::Invalid("writer lock poisoned".into()))?;
            f(&conn)
        }
    }

    fn with_writer<T>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let mut conn = self
            .writer
            .lock()
            .map_err(|_| StoreError::Invalid("writer lock poisoned".into()))?;
        f(&mut conn)
    }

    pub fn capabilities(&self) -> Result<Capabilities, StoreError> {
        self.with_reader(|conn| {
            let sqlite_version: String =
                conn.query_row("SELECT sqlite_version()", [], |r| r.get(0))?;
            let vec_version: String = conn.query_row("SELECT vec_version()", [], |r| r.get(0))?;
            let fts5_trigram = {
                let probe = Connection::open_in_memory()?;
                probe
                    .execute(
                        "CREATE VIRTUAL TABLE t USING fts5(x, tokenize='trigram')",
                        [],
                    )
                    .is_ok()
            };
            Ok(Capabilities {
                sqlite_version,
                vec_version,
                fts5_trigram,
            })
        })
    }

    pub fn schema_version(&self) -> Result<i64, StoreError> {
        self.with_reader(|conn| Ok(conn.query_row("PRAGMA user_version", [], |r| r.get(0))?))
    }

    // -------------------------------------------------------------------------
    // Collections / Workspaces
    // -------------------------------------------------------------------------

    fn row_to_collection(row: &Row<'_>) -> rusqlite::Result<Collection> {
        let mode_str: String = row.get(6)?;
        let workspace_mode = mode_str.parse().unwrap_or(WorkspaceMode::Linked);
        Ok(Collection {
            id: row.get(0)?,
            name: row.get(1)?,
            folder_path: row.get(2)?,
            embedding_model_id: row.get(3)?,
            created_at: row.get(4)?,
            notes: row.get(5)?,
            workspace_mode,
        })
    }

    fn name_taken(
        conn: &Connection,
        name: &str,
        excluding: Option<i64>,
    ) -> Result<bool, StoreError> {
        let found: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM collections WHERE name = ?1 COLLATE NOCASE AND id IS NOT ?2",
                params![name, excluding],
                |r| r.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }

    pub fn create_collection(
        &self,
        name: &str,
        folder_path: &str,
        embedding_model_id: &str,
        workspace_mode: WorkspaceMode,
    ) -> Result<Collection, StoreError> {
        let created_at = now_iso();
        self.with_writer(|conn| {
            let tx = conn.transaction()?;
            if Self::name_taken(&tx, name, None)? {
                return Err(StoreError::NameTaken);
            }
            tx.execute(
                "INSERT INTO collections (name, folder_path, embedding_model_id, created_at, notes, workspace_mode)
                 VALUES (?1, ?2, ?3, ?4, '', ?5)",
                params![
                    name,
                    folder_path,
                    embedding_model_id,
                    created_at,
                    workspace_mode.as_str()
                ],
            )?;
            let id = tx.last_insert_rowid();
            tx.commit()?;
            Ok(Collection {
                id,
                name: name.to_string(),
                folder_path: folder_path.to_string(),
                embedding_model_id: embedding_model_id.to_string(),
                created_at,
                notes: String::new(),
                workspace_mode,
            })
        })
    }

    pub fn list_collections(&self) -> Result<Vec<Collection>, StoreError> {
        self.with_reader(|conn| {
            let sql = format!(
                "SELECT {COLLECTION_COLS} FROM collections ORDER BY name COLLATE NOCASE, id"
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map([], Self::row_to_collection)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    pub fn get_collection(&self, collection_id: i64) -> Result<Option<Collection>, StoreError> {
        self.with_reader(|conn| {
            let sql = format!("SELECT {COLLECTION_COLS} FROM collections WHERE id = ?1");
            Ok(conn
                .query_row(&sql, [collection_id], Self::row_to_collection)
                .optional()?)
        })
    }

    pub fn update_collection(
        &self,
        collection_id: i64,
        name: Option<&str>,
        notes: Option<&str>,
        folder_path: Option<&str>,
    ) -> Result<Option<Collection>, StoreError> {
        self.with_writer(|conn| {
            let tx = conn.transaction()?;
            if let Some(new_name) = name {
                if Self::name_taken(&tx, new_name, Some(collection_id))? {
                    return Err(StoreError::NameTaken);
                }
                tx.execute(
                    "UPDATE collections SET name = ?1 WHERE id = ?2",
                    params![new_name, collection_id],
                )?;
            }
            if let Some(new_notes) = notes {
                tx.execute(
                    "UPDATE collections SET notes = ?1 WHERE id = ?2",
                    params![new_notes, collection_id],
                )?;
            }
            if let Some(new_folder) = folder_path {
                Self::drop_index(&tx, collection_id)?;
                tx.execute(
                    "UPDATE collections SET folder_path = ?1 WHERE id = ?2",
                    params![new_folder, collection_id],
                )?;
            }
            let sql = format!("SELECT {COLLECTION_COLS} FROM collections WHERE id = ?1");
            let updated = tx
                .query_row(&sql, [collection_id], Self::row_to_collection)
                .optional()?;
            tx.commit()?;
            Ok(updated)
        })
    }

    fn drop_index(conn: &Connection, collection_id: i64) -> Result<(), StoreError> {
        conn.execute(
            "DELETE FROM chunks WHERE file_id IN (SELECT id FROM files WHERE collection_id = ?1)",
            [collection_id],
        )?;
        conn.execute(
            "DELETE FROM chunk_vectors WHERE collection_id = ?1",
            [collection_id],
        )?;
        conn.execute(
            "DELETE FROM files WHERE collection_id = ?1",
            [collection_id],
        )?;
        Ok(())
    }

    pub fn delete_collection(&self, collection_id: i64) -> Result<Option<usize>, StoreError> {
        self.with_writer(|conn| {
            let tx = conn.transaction()?;
            let exists: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM collections WHERE id = ?1",
                    [collection_id],
                    |r| r.get(0),
                )
                .optional()?;
            if exists.is_none() {
                return Ok(None);
            }
            let deleted_chats = tx.execute(
                "DELETE FROM chats WHERE collection_id = ?1",
                [collection_id],
            )?;
            Self::drop_index(&tx, collection_id)?;
            tx.execute("DELETE FROM collections WHERE id = ?1", [collection_id])?;
            tx.execute(
                "INSERT INTO chat_collections (chat_id, collection_id)
                 SELECT id, collection_id FROM chats
                 WHERE collection_id IS NOT NULL
                   AND id NOT IN (SELECT chat_id FROM chat_collections)",
                [],
            )?;
            tx.commit()?;
            Ok(Some(deleted_chats))
        })
    }

    // -------------------------------------------------------------------------
    // Files & Chunks
    // -------------------------------------------------------------------------

    fn row_to_file(row: &Row<'_>) -> rusqlite::Result<FileRecord> {
        Ok(FileRecord {
            id: row.get(0)?,
            collection_id: row.get(1)?,
            rel_path: row.get(2)?,
            size: row.get(3)?,
            mtime: row.get(4)?,
            content_hash: row.get(5)?,
            status: row.get(6)?,
            error: row.get(7)?,
            indexed_at: row.get(8)?,
            needs_ocr: row.get::<_, i64>(9)? != 0,
            file_kind: row.get(10)?,
            page_count: row.get(11)?,
        })
    }

    pub fn upsert_file(
        &self,
        collection_id: i64,
        rel_path: &str,
        size: i64,
        mtime: f64,
        file_kind: &str,
        page_count: Option<i64>,
    ) -> Result<i64, StoreError> {
        self.with_writer(|conn| {
            conn.execute(
                "INSERT INTO files (collection_id, rel_path, size, mtime, status, file_kind, page_count)
                 VALUES (?1, ?2, ?3, ?4, 'pending', ?5, ?6)
                 ON CONFLICT(collection_id, rel_path) DO UPDATE SET
                     size = excluded.size,
                     mtime = excluded.mtime,
                     file_kind = excluded.file_kind,
                     page_count = COALESCE(excluded.page_count, files.page_count),
                     status = 'pending',
                     error = NULL",
                params![collection_id, rel_path, size, mtime, file_kind, page_count],
            )?;
            let id: i64 = conn.query_row(
                "SELECT id FROM files WHERE collection_id = ?1 AND rel_path = ?2",
                params![collection_id, rel_path],
                |r| r.get(0),
            )?;
            Ok(id)
        })
    }

    pub fn list_files(&self, collection_id: i64) -> Result<Vec<FileRecord>, StoreError> {
        self.with_reader(|conn| {
            let sql = format!(
                "SELECT {FILE_COLS} FROM files WHERE collection_id = ?1 ORDER BY rel_path"
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map([collection_id], Self::row_to_file)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    pub fn get_file(&self, file_id: i64) -> Result<Option<FileRecord>, StoreError> {
        self.with_reader(|conn| {
            let sql = format!("SELECT {FILE_COLS} FROM files WHERE id = ?1");
            Ok(conn
                .query_row(&sql, [file_id], Self::row_to_file)
                .optional()?)
        })
    }

    pub fn delete_file(&self, file_id: i64) -> Result<(), StoreError> {
        self.with_writer(|conn| {
            conn.execute("DELETE FROM files WHERE id = ?1", [file_id])?;
            Ok(())
        })
    }

    pub fn status_counts(&self, collection_id: i64) -> Result<BTreeMap<String, i64>, StoreError> {
        self.with_reader(|conn| {
            let mut counts: BTreeMap<String, i64> = FILE_STATUSES
                .iter()
                .map(|s| ((*s).to_string(), 0))
                .collect();
            let mut stmt = conn.prepare(
                "SELECT status, COUNT(*) FROM files WHERE collection_id = ?1 GROUP BY status",
            )?;
            let rows = stmt.query_map([collection_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })?;
            for row in rows {
                let (status, n) = row?;
                counts.insert(status, n);
            }
            Ok(counts)
        })
    }

    /// Atomically replace a file's chunks, vectors, and OCR pages and mark it `indexed`.
    #[allow(clippy::too_many_arguments)]
    pub fn replace_file_chunks(
        &self,
        file_id: i64,
        collection_id: i64,
        chunks_with_vectors: &[(ChunkInput, Vec<f32>)],
        content_hash: &str,
        note: Option<&str>,
        ocr_pages: &[OcrPage],
        needs_ocr: bool,
        page_count: Option<i64>,
    ) -> Result<(), StoreError> {
        let mut encoded_vectors = Vec::with_capacity(chunks_with_vectors.len());
        for (_, vec) in chunks_with_vectors {
            encoded_vectors.push(vector_to_bytes(vec)?);
        }
        for page in ocr_pages {
            if page.boxes.len() != 16 * page.text.chars().count() {
                return Err(StoreError::Invalid(format!(
                    "page {}: OCR box bytes do not match text length",
                    page.page
                )));
            }
        }
        let indexed_at = now_iso();
        self.with_writer(|conn| {
            let tx = conn.transaction()?;
            let actual_col: Option<i64> = tx
                .query_row(
                    "SELECT collection_id FROM files WHERE id = ?1",
                    [file_id],
                    |r| r.get(0),
                )
                .optional()?;
            match actual_col {
                None => return Err(StoreError::NotFound(format!("file {file_id}"))),
                Some(c) if c != collection_id => {
                    return Err(StoreError::Invalid(format!(
                        "file {file_id} belongs to collection {c}, not {collection_id}"
                    )))
                }
                Some(_) => {}
            }
            tx.execute("DELETE FROM chunks WHERE file_id = ?1", [file_id])?;
            {
                let mut insert_chunk = tx.prepare(
                    "INSERT INTO chunks (file_id, ord, text, location_json) VALUES (?1, ?2, ?3, ?4)",
                )?;
                let mut insert_vec = tx.prepare(
                    "INSERT INTO chunk_vectors (rowid, collection_id, embedding) VALUES (?1, ?2, ?3)",
                )?;
                for (ord, ((chunk, _), blob)) in chunks_with_vectors
                    .iter()
                    .zip(encoded_vectors.iter())
                    .enumerate()
                {
                    let loc_json = serde_json::to_string(&chunk.location)?;
                    insert_chunk.execute(params![file_id, ord as i64, chunk.text, loc_json])?;
                    let chunk_id = tx.last_insert_rowid();
                    insert_vec.execute(params![chunk_id, collection_id, blob])?;
                }
            }
            tx.execute("DELETE FROM ocr_pages WHERE file_id = ?1", [file_id])?;
            {
                let mut insert_ocr = tx.prepare(
                    "INSERT INTO ocr_pages (file_id, page, text, boxes) VALUES (?1, ?2, ?3, ?4)",
                )?;
                for page in ocr_pages {
                    insert_ocr.execute(params![file_id, page.page, page.text, page.boxes])?;
                }
            }
            tx.execute(
                "UPDATE files
                 SET status = 'indexed',
                     error = ?1,
                     content_hash = ?2,
                     indexed_at = ?3,
                     needs_ocr = ?4,
                     page_count = COALESCE(?5, page_count)
                 WHERE id = ?6",
                params![
                    note,
                    content_hash,
                    indexed_at,
                    i64::from(needs_ocr),
                    page_count,
                    file_id
                ],
            )?;
            tx.commit()?;
            Ok(())
        })
    }

    pub fn get_chunks(&self, ids: &[i64]) -> Result<Vec<ChunkRecord>, StoreError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        self.with_reader(|conn| {
            let marks = vec!["?"; ids.len()].join(",");
            let sql = format!(
                "SELECT c.id, c.file_id, f.collection_id, f.rel_path, c.ord, c.text, c.location_json, f.content_hash
                 FROM chunks c
                 JOIN files f ON f.id = c.file_id
                 WHERE c.id IN ({marks})"
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(params_from_iter(ids.iter()), |row| {
                let loc_str: String = row.get(6)?;
                let location: Value = serde_json::from_str(&loc_str).unwrap_or(Value::Null);
                Ok(ChunkRecord {
                    id: row.get(0)?,
                    file_id: row.get(1)?,
                    collection_id: row.get(2)?,
                    rel_path: row.get(3)?,
                    ord: row.get(4)?,
                    text: row.get(5)?,
                    location,
                    file_hash: row.get(7)?,
                })
            })?;
            let mut by_id: HashMap<i64, ChunkRecord> = HashMap::new();
            for row in rows {
                let chunk = row?;
                by_id.insert(chunk.id, chunk);
            }
            Ok(ids.iter().filter_map(|id| by_id.remove(id)).collect())
        })
    }

    /// Nearest chunks by cosine similarity `(chunk_id, similarity)`, optionally restricted to
    /// specific checked files (`file_ids_opt`).
    pub fn search_dense(
        &self,
        collection_ids: &[i64],
        file_ids_opt: Option<&[i64]>,
        query_vec: &[f32],
        k: usize,
    ) -> Result<Vec<(i64, f64)>, StoreError> {
        if collection_ids.is_empty() || k == 0 {
            return Ok(Vec::new());
        }
        if let Some(files) = file_ids_opt {
            if files.is_empty() {
                return Ok(Vec::new());
            }
        }
        let blob = vector_to_bytes(query_vec)?;
        let allowed_files: Option<HashSet<i64>> =
            file_ids_opt.map(|fs| fs.iter().copied().collect());
        // Over-fetch inside vec0 when filtering by file checkboxes so relevant chunks aren't
        // crowded out by unchecked files in the same collection partition.
        let fetch_k = if allowed_files.is_some() {
            (k.saturating_mul(8)).max(64)
        } else {
            k
        };
        let mut seen_cols = HashSet::new();
        self.with_reader(|conn| {
            let mut hits: Vec<(i64, f64)> = Vec::new();
            for &collection_id in collection_ids {
                if !seen_cols.insert(collection_id) {
                    continue;
                }
                let mut stmt = conn.prepare(
                    "SELECT v.rowid, v.distance, c.file_id
                     FROM chunk_vectors v
                     JOIN chunks c ON c.id = v.rowid
                     WHERE v.embedding MATCH ?1 AND v.k = ?2 AND v.collection_id = ?3
                     ORDER BY v.distance",
                )?;
                let rows = stmt.query_map(params![blob, fetch_k as i64, collection_id], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?, r.get::<_, i64>(2)?))
                })?;
                for row in rows {
                    let (chunk_id, distance, file_id) = row?;
                    if let Some(allowed) = &allowed_files {
                        if !allowed.contains(&file_id) {
                            continue;
                        }
                    }
                    hits.push((chunk_id, 1.0 - distance));
                }
            }
            hits.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            hits.truncate(k);
            Ok(hits)
        })
    }

    /// Keyword search via FTS5 trigram index, best BM25 first, with optional per-file filter.
    pub fn search_keyword(
        &self,
        collection_ids: &[i64],
        file_ids_opt: Option<&[i64]>,
        fts_query: &str,
        k: usize,
    ) -> Result<Vec<i64>, StoreError> {
        if collection_ids.is_empty() || fts_query.trim().is_empty() || k == 0 {
            return Ok(Vec::new());
        }
        if let Some(files) = file_ids_opt {
            if files.is_empty() {
                return Ok(Vec::new());
            }
        }
        let mut unique_cols = Vec::new();
        let mut seen = HashSet::new();
        for &cid in collection_ids {
            if seen.insert(cid) {
                unique_cols.push(cid);
            }
        }
        self.with_reader(|conn| {
            let col_marks = vec!["?"; unique_cols.len()].join(",");
            let mut sql = format!(
                "SELECT c.id FROM chunks_fts
                 JOIN chunks c ON c.id = chunks_fts.rowid
                 JOIN files f ON f.id = c.file_id
                 WHERE chunks_fts MATCH ? AND f.collection_id IN ({col_marks})"
            );
            let mut bind: Vec<SqlValue> = Vec::new();
            bind.push(SqlValue::Text(fts_query.to_string()));
            for cid in &unique_cols {
                bind.push(SqlValue::Integer(*cid));
            }
            if let Some(file_ids) = file_ids_opt {
                let file_marks = vec!["?"; file_ids.len()].join(",");
                sql.push_str(&format!(" AND f.id IN ({file_marks})"));
                for fid in file_ids {
                    bind.push(SqlValue::Integer(*fid));
                }
            }
            sql.push_str(" ORDER BY bm25(chunks_fts), c.id LIMIT ?");
            bind.push(SqlValue::Integer(k as i64));

            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(params_from_iter(bind), |r| r.get::<_, i64>(0))?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    // -------------------------------------------------------------------------
    // Chats, Scope, Messages & Stale Detection
    // -------------------------------------------------------------------------

    fn load_chats(
        conn: &Connection,
        where_clause: &str,
        bind: &[SqlValue],
    ) -> Result<Vec<Chat>, StoreError> {
        let sql = format!(
            "SELECT id, title, created_at, updated_at, collection_id FROM chats{where_clause} ORDER BY activity DESC"
        );
        let mut stmt = conn.prepare(&sql)?;
        let base_rows = stmt
            .query_map(params_from_iter(bind.iter().cloned()), |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<i64>>(4)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if base_rows.is_empty() {
            return Ok(Vec::new());
        }
        let mut scopes: HashMap<i64, Vec<i64>> = HashMap::new();
        {
            let scope_sql = format!(
                "SELECT chat_id, collection_id FROM chat_collections
                 WHERE chat_id IN (SELECT id FROM chats{where_clause}) ORDER BY collection_id"
            );
            let mut s = conn.prepare(&scope_sql)?;
            let rows = s.query_map(params_from_iter(bind.iter().cloned()), |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
            })?;
            for row in rows {
                let (chat_id, cid) = row?;
                scopes.entry(chat_id).or_default().push(cid);
            }
        }
        let mut file_scopes: HashMap<i64, Vec<i64>> = HashMap::new();
        {
            let fsql = format!(
                "SELECT chat_id, file_id FROM chat_files
                 WHERE chat_id IN (SELECT id FROM chats{where_clause}) ORDER BY file_id"
            );
            let mut s = conn.prepare(&fsql)?;
            let rows = s.query_map(params_from_iter(bind.iter().cloned()), |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
            })?;
            for row in rows {
                let (chat_id, fid) = row?;
                file_scopes.entry(chat_id).or_default().push(fid);
            }
        }
        Ok(base_rows
            .into_iter()
            .map(|(id, title, created_at, updated_at, collection_id)| Chat {
                scope: scopes.remove(&id).unwrap_or_default(),
                file_scope: file_scopes.remove(&id).unwrap_or_default(),
                id,
                title,
                created_at,
                updated_at,
                collection_id,
            })
            .collect())
    }

    pub fn create_chat(
        &self,
        title: &str,
        collection_id: Option<i64>,
    ) -> Result<Chat, StoreError> {
        let created_at = now_iso();
        self.with_writer(|conn| {
            let tx = conn.transaction()?;
            if let Some(cid) = collection_id {
                let exists: Option<i64> = tx
                    .query_row("SELECT 1 FROM collections WHERE id = ?1", [cid], |r| r.get(0))
                    .optional()?;
                if exists.is_none() {
                    return Err(StoreError::NotFound(format!("collection {cid}")));
                }
            }
            tx.execute(
                "INSERT INTO chats (title, created_at, updated_at, activity, collection_id)
                 VALUES (?1, ?2, ?2, (SELECT COALESCE(MAX(activity), 0) + 1 FROM chats), ?3)",
                params![title, created_at, collection_id],
            )?;
            let chat_id = tx.last_insert_rowid();
            let scope = if let Some(cid) = collection_id {
                tx.execute(
                    "INSERT INTO chat_collections (chat_id, collection_id) VALUES (?1, ?2)",
                    params![chat_id, cid],
                )?;
                vec![cid]
            } else {
                Vec::new()
            };
            tx.commit()?;
            Ok(Chat {
                id: chat_id,
                title: title.to_string(),
                created_at: created_at.clone(),
                updated_at: created_at,
                collection_id,
                scope,
                file_scope: Vec::new(),
            })
        })
    }

    pub fn list_chats(&self) -> Result<Vec<Chat>, StoreError> {
        self.with_reader(|conn| Self::load_chats(conn, "", &[]))
    }

    pub fn set_chat_scope(
        &self,
        chat_id: i64,
        collection_ids: &[i64],
    ) -> Result<bool, StoreError> {
        if collection_ids.is_empty() {
            return Err(StoreError::Invalid(
                "a chat must search at least one workspace".into(),
            ));
        }
        let mut unique = Vec::new();
        let mut seen = HashSet::new();
        for &id in collection_ids {
            if seen.insert(id) {
                unique.push(id);
            }
        }
        self.with_writer(|conn| {
            let tx = conn.transaction()?;
            let exists: Option<i64> = tx
                .query_row("SELECT 1 FROM chats WHERE id = ?1", [chat_id], |r| r.get(0))
                .optional()?;
            if exists.is_none() {
                return Ok(false);
            }
            for &cid in &unique {
                let c_exists: Option<i64> = tx
                    .query_row("SELECT 1 FROM collections WHERE id = ?1", [cid], |r| r.get(0))
                    .optional()?;
                if c_exists.is_none() {
                    return Err(StoreError::NotFound(format!("collection {cid}")));
                }
            }
            tx.execute("DELETE FROM chat_collections WHERE chat_id = ?1", [chat_id])?;
            for cid in unique {
                tx.execute(
                    "INSERT INTO chat_collections (chat_id, collection_id) VALUES (?1, ?2)",
                    params![chat_id, cid],
                )?;
            }
            tx.commit()?;
            Ok(true)
        })
    }

    /// Persist the exact set of checked files in the Document Library for a chat.
    /// An empty slice clears the restriction (search all files in the chat's collections).
    pub fn set_chat_file_scope(
        &self,
        chat_id: i64,
        file_ids: &[i64],
    ) -> Result<bool, StoreError> {
        let mut unique = Vec::new();
        let mut seen = HashSet::new();
        for &fid in file_ids {
            if seen.insert(fid) {
                unique.push(fid);
            }
        }
        self.with_writer(|conn| {
            let tx = conn.transaction()?;
            let exists: Option<i64> = tx
                .query_row("SELECT 1 FROM chats WHERE id = ?1", [chat_id], |r| r.get(0))
                .optional()?;
            if exists.is_none() {
                return Ok(false);
            }
            for &fid in &unique {
                let f_exists: Option<i64> = tx
                    .query_row("SELECT 1 FROM files WHERE id = ?1", [fid], |r| r.get(0))
                    .optional()?;
                if f_exists.is_none() {
                    return Err(StoreError::NotFound(format!("file {fid}")));
                }
            }
            tx.execute("DELETE FROM chat_files WHERE chat_id = ?1", [chat_id])?;
            for fid in unique {
                tx.execute(
                    "INSERT INTO chat_files (chat_id, file_id) VALUES (?1, ?2)",
                    params![chat_id, fid],
                )?;
            }
            tx.commit()?;
            Ok(true)
        })
    }

    pub fn get_chat_file_scope(&self, chat_id: i64) -> Result<Vec<i64>, StoreError> {
        self.with_reader(|conn| {
            let mut stmt = conn.prepare(
                "SELECT file_id FROM chat_files WHERE chat_id = ?1 ORDER BY file_id",
            )?;
            let rows = stmt.query_map([chat_id], |r| r.get::<_, i64>(0))?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_message(
        &self,
        chat_id: i64,
        role: &str,
        content: &str,
        provider: Option<&str>,
        model: Option<&str>,
        thinking: Option<&str>,
        usage: Option<&Value>,
        sources: &[SourceRecord],
    ) -> Result<MessageRecord, StoreError> {
        if role != "user" && role != "assistant" {
            return Err(StoreError::Invalid(format!("invalid role: {role}")));
        }
        let created_at = now_iso();
        let usage_json = usage.map(serde_json::to_string).transpose()?;
        self.with_writer(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT INTO messages (chat_id, role, content, provider, model, created_at, thinking, usage_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    chat_id,
                    role,
                    content,
                    provider,
                    model,
                    created_at,
                    thinking,
                    usage_json
                ],
            )?;
            let message_id = tx.last_insert_rowid();
            {
                let mut insert_src = tx.prepare(
                    "INSERT INTO message_sources
                     (message_id, n, chunk_id, file_id, rel_path, text_snapshot, location_json, file_hash_at_answer)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                )?;
                for src in sources {
                    let loc_json = serde_json::to_string(&src.location)?;
                    insert_src.execute(params![
                        message_id,
                        src.n,
                        src.chunk_id,
                        src.file_id,
                        src.rel_path,
                        src.text,
                        loc_json,
                        src.file_hash
                    ])?;
                }
            }
            tx.execute(
                "UPDATE chats
                 SET updated_at = ?1, activity = (SELECT COALESCE(MAX(activity), 0) + 1 FROM chats)
                 WHERE id = ?2",
                params![created_at, chat_id],
            )?;
            tx.commit()?;
            Ok(MessageRecord {
                id: message_id,
                role: role.to_string(),
                content: content.to_string(),
                provider: provider.map(str::to_string),
                model: model.map(str::to_string),
                created_at,
                thinking: thinking.map(str::to_string),
                usage: usage.cloned(),
                sources: sources.to_vec(),
            })
        })
    }

    pub fn get_chat_messages(&self, chat_id: i64) -> Result<Vec<MessageRecord>, StoreError> {
        self.with_reader(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, role, content, provider, model, created_at, thinking, usage_json
                 FROM messages WHERE chat_id = ?1 ORDER BY id",
            )?;
            let mut messages = stmt
                .query_map([chat_id], |row| {
                    let usage_str: Option<String> = row.get(7)?;
                    let usage = usage_str.and_then(|s| serde_json::from_str(&s).ok());
                    Ok(MessageRecord {
                        id: row.get(0)?,
                        role: row.get(1)?,
                        content: row.get(2)?,
                        provider: row.get(3)?,
                        model: row.get(4)?,
                        created_at: row.get(5)?,
                        thinking: row.get(6)?,
                        usage,
                        sources: Vec::new(),
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            if messages.is_empty() {
                return Ok(messages);
            }
            let mut src_stmt = conn.prepare(
                "SELECT ms.message_id, ms.n, ms.chunk_id, ms.file_id, ms.rel_path, ms.text_snapshot, ms.location_json, ms.file_hash_at_answer
                 FROM message_sources ms
                 JOIN messages m ON m.id = ms.message_id
                 WHERE m.chat_id = ?1
                 ORDER BY ms.message_id, ms.n",
            )?;
            let mut by_msg: HashMap<i64, Vec<SourceRecord>> = HashMap::new();
            let src_rows = src_stmt.query_map([chat_id], |r| {
                let loc_str: String = r.get(6)?;
                let location = serde_json::from_str(&loc_str).unwrap_or(Value::Null);
                Ok((
                    r.get::<_, i64>(0)?,
                    SourceRecord {
                        n: r.get(1)?,
                        chunk_id: r.get(2)?,
                        file_id: r.get(3)?,
                        rel_path: r.get(4)?,
                        text: r.get(5)?,
                        location,
                        file_hash: r.get(7)?,
                    },
                ))
            })?;
            for row in src_rows {
                let (mid, src) = row?;
                by_msg.entry(mid).or_default().push(src);
            }
            for msg in &mut messages {
                msg.sources = by_msg.remove(&msg.id).unwrap_or_default();
            }
            Ok(messages)
        })
    }

    /// Search chats using the v8 `messages_fts` trigram index (plus title substring match).
    pub fn search_chats_fts(
        &self,
        fts_query: &str,
        title_query: &str,
        limit: usize,
    ) -> Result<Vec<(Chat, Option<String>)>, StoreError> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        self.with_reader(|conn| {
            let mut hits: HashMap<i64, Option<String>> = HashMap::new();
            if !fts_query.trim().is_empty() {
                let mut stmt = conn.prepare(
                    "SELECT m.chat_id, m.content
                     FROM messages_fts
                     JOIN messages m ON m.id = messages_fts.rowid
                     WHERE messages_fts MATCH ?1
                     ORDER BY bm25(messages_fts), m.id DESC
                     LIMIT ?2",
                )?;
                let rows = stmt.query_map(params![fts_query, limit as i64], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                })?;
                for row in rows {
                    let (chat_id, content) = row?;
                    hits.entry(chat_id).or_insert(Some(content));
                }
            }
            if !title_query.trim().is_empty() {
                let pattern = format!("%{}%", title_query.trim());
                let mut stmt = conn.prepare(
                    "SELECT id FROM chats WHERE title LIKE ?1 ORDER BY activity DESC LIMIT ?2",
                )?;
                let rows = stmt.query_map(params![pattern, limit as i64], |r| r.get::<_, i64>(0))?;
                for row in rows {
                    let cid = row?;
                    hits.entry(cid).or_insert(None);
                }
            }
            if hits.is_empty() {
                return Ok(Vec::new());
            }
            let ids: Vec<i64> = hits.keys().copied().collect();
            let marks = vec!["?"; ids.len()].join(",");
            let bind: Vec<SqlValue> = ids.iter().map(|id| SqlValue::Integer(*id)).collect();
            let mut chats = Self::load_chats(conn, &format!(" WHERE id IN ({marks})"), &bind)?;
            chats.truncate(limit);
            Ok(chats
                .into_iter()
                .map(|c| {
                    let snippet = hits.remove(&c.id).flatten();
                    (c, snippet)
                })
                .collect())
        })
    }

    /// Detect sources of an answer whose underlying file was modified or removed since answering.
    pub fn check_stale_sources(&self, message_id: i64) -> Result<Vec<StaleSource>, StoreError> {
        self.with_reader(|conn| {
            let mut stmt = conn.prepare(
                "SELECT ms.n, ms.file_id, ms.rel_path, ms.file_hash_at_answer, f.id, f.content_hash
                 FROM message_sources ms
                 LEFT JOIN files f ON f.id = ms.file_id
                 WHERE ms.message_id = ?1
                 ORDER BY ms.n",
            )?;
            let rows = stmt.query_map([message_id], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, Option<i64>>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<i64>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                ))
            })?;
            let mut stale = Vec::new();
            for row in rows {
                let (n, file_id, rel_path, hash_at_answer, current_file_id, current_hash) = row?;
                if current_file_id.is_none() {
                    stale.push(StaleSource {
                        n,
                        file_id,
                        rel_path,
                        reason: "file_removed".into(),
                        hash_at_answer,
                        current_hash: None,
                    });
                } else if hash_at_answer.is_some() && hash_at_answer != current_hash {
                    stale.push(StaleSource {
                        n,
                        file_id,
                        rel_path,
                        reason: "file_modified".into(),
                        hash_at_answer,
                        current_hash,
                    });
                }
            }
            Ok(stale)
        })
    }

    // -------------------------------------------------------------------------
    // Highlights & Settings
    // -------------------------------------------------------------------------

    pub fn list_highlights(&self) -> Result<Vec<Highlight>, StoreError> {
        self.with_reader(|conn| {
            let mut stmt = conn.prepare(
                "SELECT h.id, h.text, h.chat_id, h.message_id, h.span_start, h.span_end,
                        COALESCE(c.title, h.chat_title), h.created_at
                 FROM highlights h
                 LEFT JOIN chats c ON c.id = h.chat_id
                 ORDER BY h.id DESC",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(Highlight {
                    id: r.get(0)?,
                    text: r.get(1)?,
                    chat_id: r.get(2)?,
                    message_id: r.get(3)?,
                    start: r.get(4)?,
                    end: r.get(5)?,
                    chat_title: r.get(6)?,
                    created_at: r.get(7)?,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    pub fn create_highlight(
        &self,
        text: &str,
        chat_id: i64,
        message_id: i64,
        start: i64,
        end: i64,
    ) -> Result<Highlight, StoreError> {
        let created_at = now_iso();
        self.with_writer(|conn| {
            let chat_title: String = conn.query_row(
                "SELECT title FROM chats WHERE id = ?1",
                [chat_id],
                |r| r.get(0),
            )?;
            conn.execute(
                "INSERT INTO highlights (text, chat_id, message_id, span_start, span_end, chat_title, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![text, chat_id, message_id, start, end, chat_title, created_at],
            )?;
            let id = conn.last_insert_rowid();
            Ok(Highlight {
                id,
                text: text.to_string(),
                chat_id: Some(chat_id),
                message_id: Some(message_id),
                start,
                end,
                chat_title,
                created_at,
            })
        })
    }

    pub fn delete_highlight(&self, highlight_id: i64) -> Result<(), StoreError> {
        self.with_writer(|conn| {
            conn.execute("DELETE FROM highlights WHERE id = ?1", [highlight_id])?;
            Ok(())
        })
    }

    pub fn all_settings(&self) -> Result<BTreeMap<String, Value>, StoreError> {
        self.with_reader(|conn| {
            let mut stmt = conn.prepare("SELECT key, value_json FROM settings")?;
            let rows = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?;
            let mut map = BTreeMap::new();
            for row in rows {
                let (k, raw) = row?;
                if let Ok(val) = serde_json::from_str(&raw) {
                    map.insert(k, val);
                }
            }
            Ok(map)
        })
    }

    pub fn set_settings(&self, values: &BTreeMap<String, Value>) -> Result<(), StoreError> {
        self.with_writer(|conn| {
            let tx = conn.transaction()?;
            {
                let mut stmt = tx.prepare(
                    "INSERT INTO settings (key, value_json) VALUES (?1, ?2)
                     ON CONFLICT (key) DO UPDATE SET value_json = excluded.value_json",
                )?;
                for (key, val) in values {
                    let json = serde_json::to_string(val)?;
                    stmt.execute(params![key, json])?;
                }
            }
            tx.commit()?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{SCHEMA_VERSION, V1, V2, V3, V4, V5, V6, V7};
    use serde_json::json;
    use tempfile::tempdir;

    fn unit_vec(axis: usize) -> Vec<f32> {
        let mut v = vec![0.0f32; EMBEDDING_DIM];
        v[axis] = 1.0;
        v
    }

    #[test]
    fn fresh_db_opens_at_v8_with_vec_and_trigram() {
        let dir = tempdir().unwrap();
        let store = Store::open(dir.path().join("tamra.db")).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        let caps = store.capabilities().unwrap();
        assert!(!caps.vec_version.is_empty());
        assert!(caps.fts5_trigram);
    }

    #[test]
    fn upgrades_python_v7_db_to_v8_preserving_data_and_fts() {
        ensure_sqlite_vec_registered();
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("legacy_v7.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            configure_writer(&conn).unwrap();
            let v7_ddl = format!("BEGIN;\n{V1}\n{V2}\n{V3}\n{V4}\n{V5}\n{V6}\n{V7}\nPRAGMA user_version = 7;\nCOMMIT;");
            conn.execute_batch(&v7_ddl).unwrap();
            conn.execute(
                "INSERT INTO collections (name, folder_path, embedding_model_id, created_at, notes)
                 VALUES ('Contracts', '/docs/contracts', 'bge-m3', '2026-10-01T00:00:00Z', 'Legal notes')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO files (collection_id, rel_path, size, mtime, content_hash, status, needs_ocr)
                 VALUES (1, 'lease.pdf', 1024, 1.0, 'hash1', 'indexed', 0)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO chats (title, created_at, updated_at, activity, collection_id)
                 VALUES ('Lease Review', '2026-10-01T00:00:00Z', '2026-10-01T00:00:00Z', 1, 1)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO messages (chat_id, role, content, created_at)
                 VALUES (1, 'assistant', 'ค่าปรับล่าช้าร้อยละ 0.5 ต่อวันตามสัญญาข้อ 8', '2026-10-01T00:00:01Z')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO highlights (text, chat_id, message_id, span_start, span_end, chat_title, created_at)
                 VALUES ('ค่าปรับล่าช้า', 1, 1, 0, 12, 'Lease Review', '2026-10-01T00:00:02Z')",
                [],
            )
            .unwrap();
        }

        let store = Store::open(&db_path).unwrap();
        assert_eq!(store.schema_version().unwrap(), 8);

        let cols = store.list_collections().unwrap();
        assert_eq!(cols.len(), 1);
        assert_eq!(cols[0].workspace_mode, WorkspaceMode::Linked);
        assert_eq!(cols[0].notes, "Legal notes");

        let files = store.list_files(cols[0].id).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].file_kind, "unknown");

        let highlights = store.list_highlights().unwrap();
        assert_eq!(highlights.len(), 1);
        assert_eq!(highlights[0].text, "ค่าปรับล่าช้า");

        let hits = store.search_chats_fts("\"ค่าป\"", "", 5).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0.title, "Lease Review");
    }

    #[test]
    fn dense_and_keyword_search_respect_file_checkbox_scope() {
        let dir = tempdir().unwrap();
        let store = Store::open(dir.path().join("scope.db")).unwrap();
        let col = store
            .create_collection("Vault", "/vault", "bge-m3", WorkspaceMode::Managed)
            .unwrap();
        let f1 = store
            .upsert_file(col.id, "alpha.pdf", 100, 1.0, "pdf", Some(2))
            .unwrap();
        let f2 = store
            .upsert_file(col.id, "beta.docx", 200, 1.0, "docx", Some(1))
            .unwrap();

        store
            .replace_file_chunks(
                f1,
                col.id,
                &[(
                    ChunkInput {
                        text: "alpha indemnity clause limits liability to 15 million".into(),
                        location: json!({"kind": "pdf", "page_start": 1, "page_end": 1}),
                    },
                    unit_vec(0),
                )],
                "hash_a",
                None,
                &[],
                false,
                Some(2),
            )
            .unwrap();
        store
            .replace_file_chunks(
                f2,
                col.id,
                &[(
                    ChunkInput {
                        text: "beta indemnity clause sets exposure at 20 million".into(),
                        location: json!({"kind": "docx", "paragraph_start": 0, "paragraph_end": 0}),
                    },
                    unit_vec(1),
                )],
                "hash_b",
                None,
                &[],
                false,
                Some(1),
            )
            .unwrap();

        // Full collection finds both; restricting to [f2] returns only beta even though query matches alpha's vector.
        let dense_all = store
            .search_dense(&[col.id], None, &unit_vec(0), 5)
            .unwrap();
        assert_eq!(dense_all.len(), 2);

        let dense_f2 = store
            .search_dense(&[col.id], Some(&[f2]), &unit_vec(0), 5)
            .unwrap();
        assert_eq!(dense_f2.len(), 1);
        let chunk = store.get_chunks(&[dense_f2[0].0]).unwrap();
        assert_eq!(chunk[0].rel_path, "beta.docx");

        let kw_f1 = store
            .search_keyword(&[col.id], Some(&[f1]), "\"indemnity\"", 5)
            .unwrap();
        assert_eq!(kw_f1.len(), 1);
        let kw_chunk = store.get_chunks(&kw_f1).unwrap();
        assert_eq!(kw_chunk[0].rel_path, "alpha.pdf");

        let chat = store.create_chat("Scope test", Some(col.id)).unwrap();
        assert!(store.set_chat_file_scope(chat.id, &[f2]).unwrap());
        assert_eq!(store.get_chat_file_scope(chat.id).unwrap(), vec![f2]);
    }

    #[test]
    fn check_stale_sources_detects_modified_and_removed_files() {
        let store = Store::open_in_memory().unwrap();
        let col = store
            .create_collection("Case", "/case", "bge-m3", WorkspaceMode::Linked)
            .unwrap();
        let f1 = store
            .upsert_file(col.id, "agreement.pdf", 500, 1.0, "pdf", Some(5))
            .unwrap();
        let f2 = store
            .upsert_file(col.id, "addendum.pdf", 250, 1.0, "pdf", Some(1))
            .unwrap();
        store
            .replace_file_chunks(f1, col.id, &[], "old_hash", None, &[], false, Some(5))
            .unwrap();
        store
            .replace_file_chunks(f2, col.id, &[], "hash_2", None, &[], false, Some(1))
            .unwrap();

        let chat = store.create_chat("Audit", Some(col.id)).unwrap();
        let msg = store
            .add_message(
                chat.id,
                "assistant",
                "Checked [1] and [2].",
                Some("anthropic"),
                Some("claude-sonnet-4-6"),
                Some("Checking clauses..."),
                Some(&json!({"prompt_tokens": 100, "completion_tokens": 20})),
                &[
                    SourceRecord {
                        n: 1,
                        chunk_id: None,
                        file_id: Some(f1),
                        rel_path: "agreement.pdf".into(),
                        text: "v1".into(),
                        location: json!({"kind": "pdf", "page_start": 1, "page_end": 1}),
                        file_hash: Some("old_hash".into()),
                    },
                    SourceRecord {
                        n: 2,
                        chunk_id: None,
                        file_id: Some(f2),
                        rel_path: "addendum.pdf".into(),
                        text: "a1".into(),
                        location: json!({"kind": "pdf", "page_start": 1, "page_end": 1}),
                        file_hash: Some("hash_2".into()),
                    },
                ],
            )
            .unwrap();
        assert!(store.check_stale_sources(msg.id).unwrap().is_empty());

        // Modify f1 and delete f2
        store
            .replace_file_chunks(f1, col.id, &[], "new_hash", None, &[], false, Some(6))
            .unwrap();
        store.delete_file(f2).unwrap();

        let stale = store.check_stale_sources(msg.id).unwrap();
        assert_eq!(stale.len(), 2);
        assert_eq!(stale[0].reason, "file_modified");
        assert_eq!(stale[1].reason, "file_removed");

        // Verify persisted thinking & usage survived reload
        let loaded = store.get_chat_messages(chat.id).unwrap();
        assert_eq!(loaded[0].thinking.as_deref(), Some("Checking clauses..."));
        assert_eq!(loaded[0].usage.as_ref().unwrap()["prompt_tokens"], 100);
    }

    #[test]
    fn managed_vs_linked_mode_and_name_uniqueness() {
        let store = Store::open_in_memory().unwrap();
        let c1 = store
            .create_collection("Medical", "/m", "bge-m3", WorkspaceMode::Managed)
            .unwrap();
        assert_eq!(c1.workspace_mode, WorkspaceMode::Managed);
        let err = store
            .create_collection("medical", "/m2", "bge-m3", WorkspaceMode::Linked)
            .unwrap_err();
        assert!(matches!(err, StoreError::NameTaken));
    }
}
