//! Push event bus replacing v1's 1-2s frontend polling loops.

use serde::{Deserialize, Serialize};

use crate::error::ErrorCode;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CoreEvent {
    WorkspaceUpdated {
        collection_id: i64,
    },
    IndexingProgress {
        collection_id: i64,
        file: String,
        done: usize,
        total: usize,
        ocr_page: Option<(usize, usize)>,
    },
    FileIndexed {
        collection_id: i64,
        file_id: i64,
        status: String,
        error_code: Option<ErrorCode>,
    },
    DownloadProgress {
        model_id: String,
        bytes_done: u64,
        bytes_total: u64,
        speed_bps: u64,
        eta_secs: Option<u64>,
    },
    ModelStateChanged {
        slot: String,
        state: String,
        detail: Option<String>,
    },
    StaleSourcesDetected {
        message_id: i64,
        file_ids: Vec<i64>,
    },
}
