//! Resumable multi-mirror model downloader with exponential backoff, cancellation, and SHA-256 verification.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use reqwest::header::RANGE;
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt, SeekFrom};
use tokio_util::sync::CancellationToken;

use crate::catalog::ModelFile;

const MAX_RETRIES_PER_MIRROR: u32 = 3;
const BASE_BACKOFF_MS: u64 = 100;

#[derive(Debug, Error)]
pub enum DownloadError {
    #[error("download cancelled")]
    Cancelled,
    #[error("no mirror URLs configured")]
    NoMirrors,
    #[error("all mirrors failed: {0}")]
    AllMirrorsFailed(String),
    #[error("SHA-256 mismatch: expected {expected}, got {actual}")]
    HashMismatch { expected: String, actual: String },
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadProgress {
    pub model_id: String,
    pub file_path: String,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub speed_bps: u64,
    pub eta_secs: Option<u64>,
}

fn part_path(dest: &Path) -> PathBuf {
    let mut os = dest.as_os_str().to_os_string();
    os.push(".part");
    PathBuf::from(os)
}

async fn sha256_file(path: &Path) -> Result<String, DownloadError> {
    let mut file = tokio::fs::File::open(path).await?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Download a single `ModelFile` to `dest_path` using `<dest_path>.part` for resumable HTTP `Range`
/// transfers, retrying transient errors with exponential backoff and failing over across mirrors.
pub async fn download_model_file<F>(
    client: &reqwest::Client,
    model_id: &str,
    file: &ModelFile,
    dest_path: &Path,
    cancel: CancellationToken,
    mut on_progress: F,
) -> Result<(), DownloadError>
where
    F: FnMut(DownloadProgress) + Send,
{
    if file.mirrors.is_empty() {
        return Err(DownloadError::NoMirrors);
    }
    if let Some(parent) = dest_path.parent() {
        if !parent.as_os_str().is_empty() {
            tokio::fs::create_dir_all(parent).await?;
        }
    }
    let tmp = part_path(dest_path);
    let mut last_err = String::new();

    'mirrors: for url in &file.mirrors {
        for attempt in 0..MAX_RETRIES_PER_MIRROR {
            if cancel.is_cancelled() {
                return Err(DownloadError::Cancelled);
            }
            if attempt > 0 {
                let delay = Duration::from_millis(BASE_BACKOFF_MS * (1u64 << (attempt - 1)));
                tokio::select! {
                    _ = cancel.cancelled() => return Err(DownloadError::Cancelled),
                    _ = tokio::time::sleep(delay) => {}
                }
            }

            let existing_len = tokio::fs::metadata(&tmp).await.map(|m| m.len()).unwrap_or(0);
            let mut req = client.get(url);
            if existing_len > 0 {
                req = req.header(RANGE, format!("bytes={existing_len}-"));
            }

            let resp = match req.send().await {
                Ok(r) => r,
                Err(e) => {
                    last_err = format!("{url}: {e}");
                    continue;
                }
            };

            let status = resp.status();
            if status == StatusCode::NOT_FOUND || status == StatusCode::FORBIDDEN {
                last_err = format!("{url}: HTTP {status}");
                continue 'mirrors;
            }
            if status == StatusCode::RANGE_NOT_SATISFIABLE {
                // Assume .part may already be complete or mismatched; verify below.
                break 'mirrors;
            }
            if !status.is_success() {
                last_err = format!("{url}: HTTP {status}");
                continue;
            }

            let resumed = status == StatusCode::PARTIAL_CONTENT && existing_len > 0;
            let mut out_file = if resumed {
                let mut f = tokio::fs::OpenOptions::new()
                    .create(true)
                    .truncate(false)
                    .write(true)
                    .open(&tmp)
                    .await?;
                f.seek(SeekFrom::End(0)).await?;
                f
            } else {
                tokio::fs::File::create(&tmp).await?
            };

            let mut bytes_done = if resumed { existing_len } else { 0 };
            let bytes_total = if file.size > 0 {
                file.size
            } else {
                bytes_done + resp.content_length().unwrap_or(0)
            };
            let start_bytes = bytes_done;
            let started = Instant::now();
            let mut stream = resp.bytes_stream();
            let mut failed = false;

            loop {
                tokio::select! {
                    _ = cancel.cancelled() => {
                        let _ = out_file.flush().await;
                        return Err(DownloadError::Cancelled);
                    }
                    next_chunk = stream.next() => {
                        match next_chunk {
                            Some(Ok(chunk)) => {
                                out_file.write_all(&chunk).await?;
                                bytes_done += chunk.len() as u64;
                                let elapsed = started.elapsed().as_secs_f64().max(0.001);
                                let delta = bytes_done.saturating_sub(start_bytes) as f64;
                                let speed_bps = (delta / elapsed) as u64;
                                let eta_secs = if speed_bps > 0 && bytes_total > bytes_done {
                                    Some((bytes_total - bytes_done) / speed_bps)
                                } else {
                                    None
                                };
                                on_progress(DownloadProgress {
                                    model_id: model_id.to_string(),
                                    file_path: file.path.clone(),
                                    bytes_done,
                                    bytes_total,
                                    speed_bps,
                                    eta_secs,
                                });
                            }
                            Some(Err(e)) => {
                                last_err = format!("{url}: stream error: {e}");
                                failed = true;
                                break;
                            }
                            None => break,
                        }
                    }
                }
            }

            out_file.flush().await?;
            drop(out_file);

            if !failed {
                let actual = sha256_file(&tmp).await?;
                if !actual.eq_ignore_ascii_case(&file.sha256) {
                    let _ = tokio::fs::remove_file(&tmp).await;
                    return Err(DownloadError::HashMismatch {
                        expected: file.sha256.clone(),
                        actual,
                    });
                }
                tokio::fs::rename(&tmp, dest_path).await?;
                return Ok(());
            }
        }
    }

    if tmp.exists() && file.size > 0 {
        let len = tokio::fs::metadata(&tmp).await.map(|m| m.len()).unwrap_or(0);
        if len == file.size {
            let actual = sha256_file(&tmp).await?;
            if actual.eq_ignore_ascii_case(&file.sha256) {
                tokio::fs::rename(&tmp, dest_path).await?;
                return Ok(());
            }
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(DownloadError::HashMismatch {
                expected: file.sha256.clone(),
                actual,
            });
        }
    }

    Err(DownloadError::AllMirrorsFailed(last_err))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{header, HeaderMap, StatusCode};
    use axum::response::IntoResponse;
    use axum::routing::get;
    use axum::Router;
    use tempfile::tempdir;

    fn sha_hex(bytes: &[u8]) -> String {
        let mut h = Sha256::new();
        h.update(bytes);
        hex::encode(h.finalize())
    }

    #[tokio::test]
    async fn fails_over_mirrors_resumes_range_and_verifies_sha256() {
        let payload = b"tamra-model-weights-0123456789abcdef".to_vec();
        let expected_sha = sha_hex(&payload);
        let payload_range = payload.clone();

        let app = Router::new()
            .route(
                "/broken",
                get(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "down") }),
            )
            .route(
                "/ok",
                get(move |headers: HeaderMap| {
                    let data = payload_range.clone();
                    async move {
                        if let Some(range) = headers.get(RANGE).and_then(|v| v.to_str().ok()) {
                            if let Some(start_str) =
                                range.strip_prefix("bytes=").and_then(|s| s.strip_suffix('-'))
                            {
                                if let Ok(start) = start_str.parse::<usize>() {
                                    if start < data.len() {
                                        let slice = data[start..].to_vec();
                                        return (
                                            StatusCode::PARTIAL_CONTENT,
                                            [(header::CONTENT_RANGE, format!("bytes {start}-{}/{}", data.len() - 1, data.len()))],
                                            slice,
                                        )
                                            .into_response();
                                    }
                                }
                            }
                        }
                        (StatusCode::OK, data).into_response()
                    }
                }),
            );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let dir = tempdir().unwrap();
        let dest = dir.path().join("model.bin");
        // Seed partial download to test HTTP Range resume.
        tokio::fs::write(part_path(&dest), &payload[..10]).await.unwrap();

        let client = reqwest::Client::new();
        let model_file = ModelFile {
            path: "model.bin".into(),
            size: payload.len() as u64,
            sha256: expected_sha.clone(),
            mirrors: vec![
                format!("http://{addr}/broken"),
                format!("http://{addr}/ok"),
            ],
        };
        let mut ticks = 0usize;
        download_model_file(
            &client,
            "test-model",
            &model_file,
            &dest,
            CancellationToken::new(),
            |_| ticks += 1,
        )
        .await
        .unwrap();
        assert_eq!(tokio::fs::read(&dest).await.unwrap(), payload);
        assert!(ticks >= 1);

        // Bad SHA-256 deletes .part and returns HashMismatch.
        let bad_dest = dir.path().join("bad.bin");
        let bad_file = ModelFile {
            path: "bad.bin".into(),
            size: payload.len() as u64,
            sha256: "00".repeat(32),
            mirrors: vec![format!("http://{addr}/ok")],
        };
        let err = download_model_file(
            &client,
            "bad-model",
            &bad_file,
            &bad_dest,
            CancellationToken::new(),
            |_| {},
        )
        .await
        .unwrap_err();
        assert!(matches!(err, DownloadError::HashMismatch { .. }));
        assert!(!part_path(&bad_dest).exists());

        // Pre-cancelled token exits immediately with Cancelled.
        let cancel = CancellationToken::new();
        cancel.cancel();
        let cancelled = download_model_file(&client, "c", &model_file, &bad_dest, cancel, |_| {})
            .await
            .unwrap_err();
        assert!(matches!(cancelled, DownloadError::Cancelled));

        server.abort();
    }
}
