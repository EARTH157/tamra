//! Local token-gated Axum HTTP API (`127.0.0.1`) for dev preview and read-only MCP bridge.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;
use subtle::ConstantTimeEq;
use tamra_ingest::MAX_FILE_BYTES;
use tamra_llm::cloud_presets;
use tamra_search::{fts_query, MAX_FTS_TERMS};
use tamra_store::WorkspaceMode;

use crate::core::TamraCore;
use crate::error::{ErrorCode, TamraError};
use crate::settings::SettingsPatch;

pub const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'";

#[derive(Clone)]
pub struct HttpState {
    pub core: Arc<TamraCore>,
    pub ui_token: String,
    pub mcp_token: Option<String>,
}

fn error_response(err: TamraError) -> Response {
    let status = StatusCode::from_u16(err.status_code()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (status, Json(err.to_payload())).into_response()
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && bool::from(a.ct_eq(b))
}

async fn token_gate(State(state): State<HttpState>, req: Request, next: Next) -> Response {
    let path = req.uri().path();
    let is_api = path == "/api" || path.starts_with("/api/");
    if !is_api {
        return next.run(req).await;
    }
    let is_mcp = path == "/api/mcp" || path.starts_with("/api/mcp/");
    let expected = if is_mcp {
        state.mcp_token.as_deref()
    } else {
        Some(state.ui_token.as_str())
    };
    let supplied = req
        .headers()
        .get("x-tamra-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let ok = match expected {
        Some(exp) if !exp.is_empty() => constant_time_eq(supplied.as_bytes(), exp.as_bytes()),
        _ => false,
    };
    if !ok {
        return error_response(TamraError::new(ErrorCode::Unauthorized));
    }
    next.run(req).await
}

async fn security_headers(req: Request, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CONTENT_SECURITY_POLICY),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    resp
}

async fn health(State(state): State<HttpState>) -> Response {
    match state.core.store.capabilities() {
        Ok(caps) => Json(json!({
            "ok": true,
            "version": env!("CARGO_PKG_VERSION"),
            "engine": "rust-core",
            "capabilities": caps,
        }))
        .into_response(),
        Err(e) => error_response(e.into()),
    }
}

async fn list_workspaces(State(state): State<HttpState>) -> Response {
    match state.core.list_workspaces() {
        Ok(workspaces) => Json(json!({ "workspaces": workspaces })).into_response(),
        Err(e) => error_response(e),
    }
}

#[derive(Deserialize)]
struct CreateWorkspaceBody {
    name: String,
    #[serde(default)]
    workspace_mode: WorkspaceMode,
    folder_path: Option<String>,
}

async fn create_workspace(
    State(state): State<HttpState>,
    Json(body): Json<CreateWorkspaceBody>,
) -> Response {
    let linked = body.folder_path.as_deref().map(std::path::Path::new);
    match state
        .core
        .create_workspace(&body.name, body.workspace_mode, linked)
    {
        Ok(col) => (StatusCode::CREATED, Json(col)).into_response(),
        Err(e) => error_response(e),
    }
}

async fn list_files(State(state): State<HttpState>, Path(id): Path<i64>) -> Response {
    match state.core.list_workspace_files(id) {
        Ok(files) => Json(json!({ "files": files })).into_response(),
        Err(e) => error_response(e),
    }
}

async fn upload_file(
    State(state): State<HttpState>,
    Path(id): Path<i64>,
    req: axum::http::HeaderMap,
    body: Bytes,
) -> Response {
    let filename = req
        .get("x-tamra-filename")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    match state.core.add_file_bytes(id, filename, &body) {
        Ok(added) => (StatusCode::CREATED, Json(added)).into_response(),
        Err(e) => error_response(e),
    }
}

async fn get_settings(State(state): State<HttpState>) -> Response {
    match state.core.settings() {
        Ok(s) => Json(s).into_response(),
        Err(e) => error_response(e),
    }
}

async fn patch_settings(
    State(state): State<HttpState>,
    Json(patch): Json<SettingsPatch>,
) -> Response {
    match state.core.update_settings(&patch) {
        Ok(s) => Json(s).into_response(),
        Err(e) => error_response(e),
    }
}

async fn get_presets() -> Response {
    Json(json!({ "presets": cloud_presets() })).into_response()
}

async fn mcp_projects(State(state): State<HttpState>) -> Response {
    match state.core.settings() {
        Ok(s) if !s.mcp_enabled => return error_response(TamraError::new(ErrorCode::Unauthorized)),
        Ok(_) => {}
        Err(e) => return error_response(e),
    }
    list_workspaces(State(state)).await
}

#[derive(Deserialize)]
struct McpSearchBody {
    query: String,
    collection_ids: Option<Vec<i64>>,
    #[serde(default = "default_limit")]
    limit: usize,
}

fn default_limit() -> usize {
    8
}

async fn mcp_search(State(state): State<HttpState>, Json(body): Json<McpSearchBody>) -> Response {
    match state.core.settings() {
        Ok(s) if !s.mcp_enabled => return error_response(TamraError::new(ErrorCode::Unauthorized)),
        Ok(_) => {}
        Err(e) => return error_response(e),
    }
    let col_ids = match body.collection_ids {
        Some(ids) => ids,
        None => match state.core.store.list_collections() {
            Ok(cols) => cols.into_iter().map(|c| c.id).collect(),
            Err(e) => return error_response(e.into()),
        },
    };
    let Some(expr) = fts_query(&body.query, MAX_FTS_TERMS) else {
        return Json(json!({ "hits": [] })).into_response();
    };
    match state
        .core
        .store
        .search_keyword(&col_ids, None, &expr, body.limit.min(30))
    {
        Ok(ids) => match state.core.store.get_chunks(&ids) {
            Ok(chunks) => Json(json!({ "hits": chunks })).into_response(),
            Err(e) => error_response(e.into()),
        },
        Err(e) => error_response(e.into()),
    }
}

pub fn build_router(state: HttpState) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/workspaces", get(list_workspaces).post(create_workspace))
        .route(
            "/api/workspaces/{id}/files",
            get(list_files).post(upload_file),
        )
        .route("/api/settings", get(get_settings).patch(patch_settings))
        .route("/api/presets", get(get_presets))
        .route("/api/mcp/projects", get(mcp_projects))
        .route("/api/mcp/search", post(mcp_search))
        .layer(DefaultBodyLimit::max(MAX_FILE_BYTES as usize))
        .layer(middleware::from_fn_with_state(state.clone(), token_gate))
        .layer(middleware::from_fn(security_headers))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn token_gate_separates_ui_and_mcp_tokens() {
        let dir = tempdir().unwrap();
        let core = Arc::new(TamraCore::open(dir.path()).unwrap());
        let app = build_router(HttpState {
            core,
            ui_token: "ui-secret".into(),
            mcp_token: Some("mcp-secret".into()),
        });

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::new();
        let base = format!("http://{addr}");

        let no_token = client.get(format!("{base}/api/health")).send().await.unwrap();
        assert_eq!(no_token.status(), StatusCode::UNAUTHORIZED);

        let wrong_token = client
            .get(format!("{base}/api/health"))
            .header("x-tamra-token", "mcp-secret")
            .send()
            .await
            .unwrap();
        assert_eq!(wrong_token.status(), StatusCode::UNAUTHORIZED);

        let valid_ui = client
            .get(format!("{base}/api/health"))
            .header("x-tamra-token", "ui-secret")
            .send()
            .await
            .unwrap();
        assert_eq!(valid_ui.status(), StatusCode::OK);
        assert_eq!(
            valid_ui.headers().get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
            "nosniff"
        );

        let mcp_with_ui = client
            .get(format!("{base}/api/mcp/projects"))
            .header("x-tamra-token", "ui-secret")
            .send()
            .await
            .unwrap();
        assert_eq!(mcp_with_ui.status(), StatusCode::UNAUTHORIZED);

        let mcp_disabled = client
            .get(format!("{base}/api/mcp/projects"))
            .header("x-tamra-token", "mcp-secret")
            .send()
            .await
            .unwrap();
        assert_eq!(mcp_disabled.status(), StatusCode::UNAUTHORIZED);

        server.abort();
    }
}
