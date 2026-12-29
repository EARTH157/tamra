use rusqlite::Connection;

use crate::repo::StoreError;

pub const SCHEMA_VERSION: i64 = 8;

/// Exact DDL copied from `src/tamra/store/schema.py` (v1..v7) so existing Python v0.1.x
/// databases upgrade in place without losing chats, chunks, OCR pages, or highlights.
pub const V1: &str = r#"
CREATE TABLE collections (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    folder_path TEXT NOT NULL,
    embedding_model_id TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE TABLE files (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    rel_path TEXT NOT NULL,
    size INTEGER NOT NULL,
    mtime REAL NOT NULL,
    content_hash TEXT,
    status TEXT NOT NULL
        CHECK (status IN ('pending', 'indexing', 'indexed', 'failed', 'skipped')),
    error TEXT,
    indexed_at TEXT,
    UNIQUE (collection_id, rel_path)
);
CREATE TABLE chunks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    ord INTEGER NOT NULL,
    text TEXT NOT NULL,
    location_json TEXT NOT NULL
);
CREATE INDEX chunks_by_file ON chunks(file_id);
CREATE VIRTUAL TABLE chunks_fts USING fts5(
    text, content='chunks', content_rowid='id', tokenize='trigram'
);
CREATE VIRTUAL TABLE chunk_vectors USING vec0(
    collection_id integer partition key,
    embedding float[1024] distance_metric=cosine
);
CREATE TRIGGER chunks_after_insert AFTER INSERT ON chunks BEGIN
    INSERT INTO chunks_fts (rowid, text) VALUES (new.id, new.text);
END;
CREATE TRIGGER chunks_after_delete AFTER DELETE ON chunks BEGIN
    INSERT INTO chunks_fts (chunks_fts, rowid, text) VALUES ('delete', old.id, old.text);
    DELETE FROM chunk_vectors WHERE rowid = old.id;
END;
CREATE TABLE chats (
    id INTEGER PRIMARY KEY,
    title TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    activity INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE messages (
    id INTEGER PRIMARY KEY,
    chat_id INTEGER NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
    role TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
    content TEXT NOT NULL,
    provider TEXT,
    model TEXT,
    created_at TEXT NOT NULL
);
CREATE INDEX messages_by_chat ON messages(chat_id, id);
CREATE TABLE message_sources (
    message_id INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    n INTEGER NOT NULL,
    chunk_id INTEGER,
    file_id INTEGER,
    rel_path TEXT NOT NULL,
    text_snapshot TEXT NOT NULL,
    location_json TEXT NOT NULL,
    file_hash_at_answer TEXT,
    PRIMARY KEY (message_id, n)
);
"#;

pub const V2: &str = r#"
CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL
);
"#;

pub const V3: &str = r#"
ALTER TABLE chats ADD COLUMN collection_id INTEGER REFERENCES collections(id) ON DELETE CASCADE;
CREATE INDEX chats_by_collection ON chats(collection_id);
CREATE TABLE chat_collections (
    chat_id INTEGER NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
    collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    PRIMARY KEY (chat_id, collection_id)
);
CREATE INDEX chat_collections_by_collection ON chat_collections(collection_id);
UPDATE collections SET name = name || ' (' || id || ')'
    WHERE id NOT IN (SELECT MIN(id) FROM collections GROUP BY name COLLATE NOCASE);
CREATE UNIQUE INDEX collections_name_nocase ON collections(name COLLATE NOCASE);
CREATE INDEX files_pending ON files(id) WHERE status = 'pending';
UPDATE chats SET collection_id = (SELECT id FROM collections ORDER BY id LIMIT 1);
INSERT INTO chat_collections (chat_id, collection_id)
    SELECT id, collection_id FROM chats WHERE collection_id IS NOT NULL;
"#;

pub const V4: &str = r#"
CREATE TABLE ocr_pages (
    file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    page INTEGER NOT NULL,
    text TEXT NOT NULL,
    boxes BLOB NOT NULL,
    PRIMARY KEY (file_id, page)
);
ALTER TABLE files ADD COLUMN needs_ocr INTEGER NOT NULL DEFAULT 0;
UPDATE files SET needs_ocr = 1 WHERE error LIKE '%(needs OCR)%';
"#;

pub const V5: &str = r#"
ALTER TABLE chats ADD COLUMN context_json TEXT;
"#;

pub const V6: &str = r#"
ALTER TABLE collections ADD COLUMN notes TEXT NOT NULL DEFAULT '';
"#;

pub const V7: &str = r#"
CREATE TABLE highlights (
    id INTEGER PRIMARY KEY,
    text TEXT NOT NULL,
    chat_id INTEGER REFERENCES chats(id) ON DELETE SET NULL,
    message_id INTEGER REFERENCES messages(id) ON DELETE SET NULL,
    span_start INTEGER NOT NULL,
    span_end INTEGER NOT NULL,
    chat_title TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX highlights_by_chat ON highlights(chat_id);
CREATE INDEX highlights_by_message ON highlights(message_id);
CREATE TRIGGER chats_before_delete BEFORE DELETE ON chats BEGIN
    UPDATE highlights SET chat_title = old.title WHERE chat_id = old.id;
END;
"#;

/// v8: Tamra 2.0 Research Workbench additions:
/// - Managed vs. read-only linked workspaces
/// - File kind & page/slide/row count for the Document Library
/// - Persisted thinking trace & token usage metrics on messages
/// - Per-file checkbox search scope (`chat_files`)
/// - FTS5 trigram index on `messages.content` replacing LIKE full scans
pub const V8: &str = r#"
ALTER TABLE collections ADD COLUMN workspace_mode TEXT NOT NULL DEFAULT 'linked'
    CHECK (workspace_mode IN ('managed', 'linked'));
ALTER TABLE files ADD COLUMN file_kind TEXT NOT NULL DEFAULT 'unknown';
ALTER TABLE files ADD COLUMN page_count INTEGER;
ALTER TABLE messages ADD COLUMN thinking TEXT;
ALTER TABLE messages ADD COLUMN usage_json TEXT;
CREATE TABLE chat_files (
    chat_id INTEGER NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
    file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    PRIMARY KEY (chat_id, file_id)
);
CREATE INDEX chat_files_by_file ON chat_files(file_id);
CREATE VIRTUAL TABLE messages_fts USING fts5(
    content, content='messages', content_rowid='id', tokenize='trigram'
);
CREATE TRIGGER messages_after_insert AFTER INSERT ON messages BEGIN
    INSERT INTO messages_fts (rowid, content) VALUES (new.id, new.content);
END;
CREATE TRIGGER messages_after_delete AFTER DELETE ON messages BEGIN
    INSERT INTO messages_fts (messages_fts, rowid, content) VALUES ('delete', old.id, old.content);
END;
CREATE TRIGGER messages_after_update AFTER UPDATE OF content ON messages BEGIN
    INSERT INTO messages_fts (messages_fts, rowid, content) VALUES ('delete', old.id, old.content);
    INSERT INTO messages_fts (rowid, content) VALUES (new.id, new.content);
END;
INSERT INTO messages_fts (rowid, content) SELECT id, content FROM messages;
"#;

const STEPS: [&str; 8] = [V1, V2, V3, V4, V5, V6, V7, V8];

/// Bring the database schema up to `SCHEMA_VERSION` inside a single transaction.
pub fn migrate(conn: &Connection) -> Result<(), StoreError> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version > SCHEMA_VERSION {
        return Err(StoreError::SchemaTooNew {
            found: version,
            supported: SCHEMA_VERSION,
        });
    }
    if version < 0 {
        return Err(StoreError::SchemaTooNew {
            found: version,
            supported: SCHEMA_VERSION,
        });
    }
    if version < SCHEMA_VERSION {
        let mut script = String::from("BEGIN;\n");
        for step in &STEPS[version as usize..] {
            script.push_str(step);
            script.push('\n');
        }
        script.push_str(&format!("PRAGMA user_version = {SCHEMA_VERSION};\nCOMMIT;"));
        if let Err(err) = conn.execute_batch(&script) {
            let _ = conn.execute_batch("ROLLBACK;");
            return Err(err.into());
        }
    }
    Ok(())
}
