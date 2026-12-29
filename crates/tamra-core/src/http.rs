//! Local token-gated Axum HTTP/SSE API (`127.0.0.1`) for dev preview and read-only MCP bridge.

use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use futures_util::stream::Stream;
use serde::Deserialize;
use serde_json::json;
use subtle::ConstantTimeEq;
use tamra_export::{export_document, ExportDocument, ExportFormat};
use tamra_ingest::MAX_FILE_BYTES;
use tamra_llm::{bundled_catalog, cloud_presets, ChatMessage, GenerateOptions, LlmError, LlmProvider, StreamEvent, TokenStream};
use tamra_search::{fts_query, MAX_FTS_TERMS};
use tamra_store::WorkspaceMode;
use tower_http::services::{ServeDir, ServeFile};

use crate::core::TamraCore;
use crate::error::{ErrorCode, TamraError};
use crate::rag::resolve_cloud_provider;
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
            "embedder": state.core.embedder.model_id(),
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

#[derive(Deserialize)]
struct UpdateWorkspaceBody {
    name: Option<String>,
    notes: Option<String>,
}

async fn update_workspace(
    State(state): State<HttpState>,
    Path(id): Path<i64>,
    Json(body): Json<UpdateWorkspaceBody>,
) -> Response {
    match state
        .core
        .update_workspace(id, body.name.as_deref(), body.notes.as_deref())
    {
        Ok(col) => Json(col).into_response(),
        Err(e) => error_response(e),
    }
}

async fn delete_workspace(State(state): State<HttpState>, Path(id): Path<i64>) -> Response {
    match state.core.delete_workspace(id) {
        Ok(deleted_chats) => Json(json!({ "deleted_chats": deleted_chats })).into_response(),
        Err(e) => error_response(e),
    }
}

async fn reindex_workspace(State(state): State<HttpState>, Path(id): Path<i64>) -> Response {
    let core = Arc::clone(&state.core);
    match tokio::task::spawn_blocking(move || core.reindex_workspace(id)).await {
        Ok(Ok(report)) => Json(report).into_response(),
        Ok(Err(e)) => error_response(e),
        Err(e) => error_response(TamraError::with_detail(ErrorCode::Internal, e.to_string())),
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
    headers: axum::http::HeaderMap,
    body: Bytes,
) -> Response {
    let filename = headers
        .get("x-tamra-filename")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    match state.core.add_file_bytes(id, filename, &body) {
        Ok(added) => (StatusCode::CREATED, Json(added)).into_response(),
        Err(e) => error_response(e),
    }
}

async fn create_sample_workspace(State(state): State<HttpState>) -> Response {
    let core = Arc::clone(&state.core);
    match tokio::task::spawn_blocking(move || core.create_sample_workspace()).await {
        Ok(Ok((workspace, report))) => {
            (StatusCode::CREATED, Json(json!({ "workspace": workspace, "report": report })))
                .into_response()
        }
        Ok(Err(e)) => error_response(e),
        Err(e) => error_response(TamraError::with_detail(ErrorCode::Internal, e.to_string())),
    }
}

async fn get_file_content(
    State(state): State<HttpState>,
    Path((id, file_id)): Path<(i64, i64)>,
) -> Response {
    match state.core.read_workspace_file_preview(id, file_id) {
        Ok(preview) => Json(preview).into_response(),
        Err(e) => error_response(e),
    }
}

#[derive(Deserialize)]
struct ExportBody {
    format: ExportFormat,
    document: ExportDocument,
}

async fn export_doc(Json(body): Json<ExportBody>) -> Response {
    match export_document(body.format, &body.document) {
        Ok(artifact) => {
            let safe_disp = format!(
                "attachment; filename=\"{}\"",
                artifact.filename.replace(['"', '\r', '\n'], "_")
            );
            let mut resp = (StatusCode::OK, artifact.bytes).into_response();
            let headers = resp.headers_mut();
            if let Ok(ct) = HeaderValue::from_str(&artifact.mime) {
                headers.insert(header::CONTENT_TYPE, ct);
            }
            if let Ok(cd) = HeaderValue::from_str(&safe_disp) {
                headers.insert(header::CONTENT_DISPOSITION, cd);
            }
            resp
        }
        Err(e) => error_response(TamraError::with_detail(ErrorCode::Internal, e.to_string())),
    }
}

async fn get_diagnostics(State(state): State<HttpState>) -> Response {
    match state.core.diagnostics_bundle() {
        Ok(bundle) => Json(bundle).into_response(),
        Err(e) => error_response(e),
    }
}

struct NoopSearchProvider;

#[async_trait::async_trait]
impl LlmProvider for NoopSearchProvider {
    fn kind(&self) -> &'static str {
        "search"
    }
    fn model(&self) -> &str {
        "none"
    }
    fn context_window(&self) -> u32 {
        8192
    }
    fn supports_thinking(&self) -> bool {
        false
    }
    async fn generate(
        &self,
        _messages: &[ChatMessage],
        _options: &GenerateOptions,
    ) -> Result<TokenStream, LlmError> {
        Ok(Box::pin(futures_util::stream::iter(vec![Ok(StreamEvent::Done)])))
    }
}

async fn delete_file(
    State(state): State<HttpState>,
    Path((id, file_id)): Path<(i64, i64)>,
) -> Response {
    match state.core.delete_workspace_file(id, file_id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => error_response(e),
    }
}

async fn list_chats(State(state): State<HttpState>) -> Response {
    match state.core.store.list_chats() {
        Ok(chats) => Json(json!({ "chats": chats })).into_response(),
        Err(e) => error_response(e.into()),
    }
}

#[derive(Deserialize)]
struct CreateChatBody {
    #[serde(default)]
    title: String,
    collection_id: Option<i64>,
}

async fn create_chat(
    State(state): State<HttpState>,
    Json(body): Json<CreateChatBody>,
) -> Response {
    match state.core.store.create_chat(&body.title, body.collection_id) {
        Ok(chat) => (StatusCode::CREATED, Json(chat)).into_response(),
        Err(e) => error_response(e.into()),
    }
}

#[derive(Deserialize)]
struct ChatSearchQuery {
    q: String,
    #[serde(default = "default_limit")]
    limit: usize,
}

async fn search_chats(
    State(state): State<HttpState>,
    Query(query): Query<ChatSearchQuery>,
) -> Response {
    let fts = fts_query(&query.q, MAX_FTS_TERMS).unwrap_or_default();
    match state
        .core
        .store
        .search_chats_fts(&fts, &query.q, query.limit.clamp(1, 50))
    {
        Ok(rows) => {
            let results: Vec<_> = rows
                .into_iter()
                .map(|(chat, snippet)| json!({ "chat": chat, "snippet": snippet }))
                .collect();
            Json(json!({ "results": results })).into_response()
        }
        Err(e) => error_response(e.into()),
    }
}

async fn get_chat_messages(State(state): State<HttpState>, Path(id): Path<i64>) -> Response {
    match state.core.store.get_chat_messages(id) {
        Ok(messages) => Json(json!({ "messages": messages })).into_response(),
        Err(e) => error_response(e.into()),
    }
}

#[derive(Deserialize)]
struct ScopeBody {
    collection_ids: Vec<i64>,
}

async fn set_chat_scope(
    State(state): State<HttpState>,
    Path(id): Path<i64>,
    Json(body): Json<ScopeBody>,
) -> Response {
    match state.core.store.set_chat_scope(id, &body.collection_ids) {
        Ok(true) => Json(json!({ "ok": true })).into_response(),
        Ok(false) => error_response(TamraError::new(ErrorCode::WorkspaceNotFound)),
        Err(e) => error_response(e.into()),
    }
}

#[derive(Deserialize)]
struct FileScopeBody {
    file_ids: Vec<i64>,
}

async fn set_chat_file_scope(
    State(state): State<HttpState>,
    Path(id): Path<i64>,
    Json(body): Json<FileScopeBody>,
) -> Response {
    match state.core.store.set_chat_file_scope(id, &body.file_ids) {
        Ok(true) => Json(json!({ "ok": true })).into_response(),
        Ok(false) => error_response(TamraError::new(ErrorCode::WorkspaceNotFound)),
        Err(e) => error_response(e.into()),
    }
}

#[derive(Deserialize)]
struct AskBody {
    content: String,
    #[serde(default = "default_mode")]
    mode: String,
    #[serde(default)]
    think: bool,
}

fn default_mode() -> String {
    "answer".into()
}

async fn ask_chat(
    State(state): State<HttpState>,
    Path(id): Path<i64>,
    Json(body): Json<AskBody>,
) -> Response {
    let settings = match state.core.settings() {
        Ok(s) => s,
        Err(e) => return error_response(e),
    };
    let provider: Arc<dyn LlmProvider> = match resolve_cloud_provider(&settings, state.core.secrets.as_ref()) {
        Ok(p) => p,
        Err(_) if body.mode == "search" => Arc::new(NoopSearchProvider),
        Err(e) => return error_response(e),
    };

    let rx = match Arc::clone(&state.core.answer)
        .ask_stream(id, body.content, body.mode, body.think, provider)
        .await
    {
        Ok(r) => r,
        Err(e) => return error_response(e),
    };

    let stream = futures_util::stream::unfold(rx, |mut r| async move {
        let evt = r.recv().await?;
        let data = serde_json::to_string(&evt).unwrap_or_else(|_| "{}".into());
        Some((Ok::<Event, Infallible>(Event::default().data(data)), r))
    });
    Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response()
}

#[derive(Deserialize)]
struct AttributeBody {
    chat_id: i64,
    message_id: i64,
    selection: String,
    n: Option<i64>,
}

async fn verify_attribute(
    State(state): State<HttpState>,
    Json(body): Json<AttributeBody>,
) -> Response {
    match state
        .core
        .answer
        .attribute_span(body.chat_id, body.message_id, &body.selection, body.n)
    {
        Ok(matches) => Json(json!({ "matches": matches })).into_response(),
        Err(e) => error_response(e),
    }
}

#[derive(Deserialize)]
struct DraftBody {
    collection_ids: Vec<i64>,
    file_ids: Option<Vec<i64>>,
    draft: String,
}

async fn verify_draft(State(state): State<HttpState>, Json(body): Json<DraftBody>) -> Response {
    let settings = match state.core.settings() {
        Ok(s) => s,
        Err(e) => return error_response(e),
    };
    let provider = match resolve_cloud_provider(&settings, state.core.secrets.as_ref()) {
        Ok(p) => p,
        Err(e) => return error_response(e),
    };
    match state
        .core
        .answer
        .check_draft(
            &body.collection_ids,
            body.file_ids.as_deref(),
            &body.draft,
            provider,
        )
        .await
    {
        Ok(res) => Json(res).into_response(),
        Err(e) => error_response(e),
    }
}

#[derive(Deserialize)]
struct CompareBody {
    collection_ids: Vec<i64>,
    file_ids: Option<Vec<i64>>,
    topic: Option<String>,
}

async fn verify_compare(
    State(state): State<HttpState>,
    Json(body): Json<CompareBody>,
) -> Response {
    let settings = match state.core.settings() {
        Ok(s) => s,
        Err(e) => return error_response(e),
    };
    let provider = match resolve_cloud_provider(&settings, state.core.secrets.as_ref()) {
        Ok(p) => p,
        Err(e) => return error_response(e),
    };
    match state
        .core
        .answer
        .compare_documents(
            &body.collection_ids,
            body.file_ids.as_deref(),
            body.topic.as_deref(),
            provider,
        )
        .await
    {
        Ok(res) => Json(res).into_response(),
        Err(e) => error_response(e),
    }
}

async fn message_stale(State(state): State<HttpState>, Path(id): Path<i64>) -> Response {
    match state.core.store.check_stale_sources(id) {
        Ok(stale) => Json(json!({ "stale": stale })).into_response(),
        Err(e) => error_response(e.into()),
    }
}

async fn list_highlights(State(state): State<HttpState>) -> Response {
    match state.core.store.list_highlights() {
        Ok(highlights) => Json(json!({ "highlights": highlights })).into_response(),
        Err(e) => error_response(e.into()),
    }
}

#[derive(Deserialize)]
struct CreateHighlightBody {
    text: String,
    chat_id: i64,
    message_id: i64,
    start: i64,
    end: i64,
}

async fn create_highlight(
    State(state): State<HttpState>,
    Json(body): Json<CreateHighlightBody>,
) -> Response {
    match state
        .core
        .store
        .create_highlight(&body.text, body.chat_id, body.message_id, body.start, body.end)
    {
        Ok(h) => (StatusCode::CREATED, Json(h)).into_response(),
        Err(e) => error_response(e.into()),
    }
}

async fn delete_highlight(State(state): State<HttpState>, Path(id): Path<i64>) -> Response {
    match state.core.store.delete_highlight(id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => error_response(e.into()),
    }
}

/// Never return raw API keys — only `{ "provider": ..., "configured": bool }`.
async fn get_secret_status(
    State(state): State<HttpState>,
    Path(provider): Path<String>,
) -> Response {
    match state.core.secrets.has(&provider) {
        Ok(configured) => Json(json!({ "provider": provider, "configured": configured })).into_response(),
        Err(e) => error_response(e),
    }
}

#[derive(Deserialize)]
struct SecretBody {
    key: String,
}

async fn set_secret(
    State(state): State<HttpState>,
    Path(provider): Path<String>,
    Json(body): Json<SecretBody>,
) -> Response {
    if body.key.trim().is_empty() {
        return error_response(TamraError::with_detail(
            ErrorCode::InvalidSettings,
            "API key cannot be empty",
        ));
    }
    match state.core.secrets.set(&provider, body.key.trim()) {
        Ok(()) => Json(json!({ "provider": provider, "configured": true })).into_response(),
        Err(e) => error_response(e),
    }
}

async fn delete_secret(State(state): State<HttpState>, Path(provider): Path<String>) -> Response {
    match state.core.secrets.delete(&provider) {
        Ok(()) => Json(json!({ "provider": provider, "configured": false })).into_response(),
        Err(e) => error_response(e),
    }
}

async fn events_sse(
    State(state): State<HttpState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = state.core.subscribe();
    let stream = futures_util::stream::unfold(rx, |mut r| async move {
        loop {
            match r.recv().await {
                Ok(evt) => {
                    let data = serde_json::to_string(&evt).unwrap_or_else(|_| "{}".into());
                    return Some((Ok(Event::default().data(data)), r));
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
            }
        }
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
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

async fn get_catalog() -> Response {
    Json(bundled_catalog()).into_response()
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
    build_router_with_ui(state, None)
}

pub fn build_router_with_ui(state: HttpState, ui_dir: Option<PathBuf>) -> Router {
    let router = Router::new()
        .route("/api/health", get(health))
        .route("/api/events", get(events_sse))
        .route("/api/catalog", get(get_catalog))
        .route("/api/presets", get(get_presets))
        .route("/api/diagnostics", get(get_diagnostics))
        .route("/api/export", post(export_doc))
        .route("/api/settings", get(get_settings).patch(patch_settings))
        .route(
            "/api/secrets/{provider}",
            get(get_secret_status).put(set_secret).delete(delete_secret),
        )
        .route("/api/workspaces", get(list_workspaces).post(create_workspace))
        .route("/api/workspaces/sample", post(create_sample_workspace))
        .route(
            "/api/workspaces/{id}",
            patch(update_workspace).delete(delete_workspace),
        )
        .route("/api/workspaces/{id}/reindex", post(reindex_workspace))
        .route(
            "/api/workspaces/{id}/files",
            get(list_files).post(upload_file),
        )
        .route("/api/workspaces/{id}/files/{file_id}", delete(delete_file))
        .route(
            "/api/workspaces/{id}/files/{file_id}/content",
            get(get_file_content),
        )
        .route("/api/chats", get(list_chats).post(create_chat))
        .route("/api/chats/search", get(search_chats))
        .route("/api/chats/{id}/messages", get(get_chat_messages))
        .route("/api/chats/{id}/scope", put(set_chat_scope))
        .route("/api/chats/{id}/files", put(set_chat_file_scope))
        .route("/api/chats/{id}/ask", post(ask_chat))
        .route("/api/verify/attribute", post(verify_attribute))
        .route("/api/verify/draft", post(verify_draft))
        .route("/api/verify/compare", post(verify_compare))
        .route("/api/messages/{id}/stale", get(message_stale))
        .route("/api/highlights", get(list_highlights).post(create_highlight))
        .route("/api/highlights/{id}", delete(delete_highlight))
        .route("/api/mcp/projects", get(mcp_projects))
        .route("/api/mcp/search", post(mcp_search));

    let router = match ui_dir {
        Some(dir) if dir.is_dir() => {
            let index = dir.join("index.html");
            router.fallback_service(ServeDir::new(&dir).not_found_service(ServeFile::new(index)))
        }
        _ => router,
    };

    router
        .layer(DefaultBodyLimit::max(MAX_FILE_BYTES as usize))
        .layer(middleware::from_fn_with_state(state.clone(), token_gate))
        .layer(middleware::from_fn(security_headers))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::MemorySecretStore;
    use tamra_ai::HashEmbedder;
    use tempfile::tempdir;

    #[tokio::test]
    async fn token_gate_separates_ui_and_mcp_tokens_and_hides_raw_secrets() {
        let dir = tempdir().unwrap();
        let core = Arc::new(
            TamraCore::open_with_components(
                dir.path(),
                Arc::new(HashEmbedder::new()),
                None,
                Arc::new(MemorySecretStore::new()),
            )
            .unwrap(),
        );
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

        assert_eq!(
            client.get(format!("{base}/api/health")).send().await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            client
                .get(format!("{base}/api/health"))
                .header("x-tamra-token", "mcp-secret")
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );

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

        let put_secret = client
            .put(format!("{base}/api/secrets/anthropic"))
            .header("x-tamra-token", "ui-secret")
            .json(&json!({ "key": "sk-never-echoed" }))
            .send()
            .await
            .unwrap();
        let body_text = put_secret.text().await.unwrap();
        assert!(body_text.contains("\"configured\":true"));
        assert!(!body_text.contains("sk-never-echoed"));

        let mcp_with_ui = client
            .get(format!("{base}/api/mcp/projects"))
            .header("x-tamra-token", "ui-secret")
            .send()
            .await
            .unwrap();
        assert_eq!(mcp_with_ui.status(), StatusCode::UNAUTHORIZED);

        server.abort();
    }

    #[tokio::test]
    async fn sample_workspace_preview_export_diagnostics_and_keyless_search() {
        let dir = tempdir().unwrap();
        let ui_dir = dir.path().join("dist");
        std::fs::create_dir_all(&ui_dir).unwrap();
        std::fs::write(ui_dir.join("index.html"), "<!doctype html><title>Tamra</title>").unwrap();

        let core = Arc::new(
            TamraCore::open_with_components(
                dir.path().join("data"),
                Arc::new(HashEmbedder::new()),
                None,
                Arc::new(MemorySecretStore::new()),
            )
            .unwrap(),
        );
        let app = build_router_with_ui(
            HttpState {
                core,
                ui_token: "ui-secret".into(),
                mcp_token: None,
            },
            Some(ui_dir),
        );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::new();
        let base = format!("http://{addr}");

        // Static UI index is served without requiring API token.
        let index_resp = client.get(format!("{base}/")).send().await.unwrap();
        assert_eq!(index_resp.status(), StatusCode::OK);
        assert!(index_resp.text().await.unwrap().contains("Tamra"));

        // Store a secret and ensure diagnostics never leak it.
        client
            .put(format!("{base}/api/secrets/anthropic"))
            .header("x-tamra-token", "ui-secret")
            .json(&json!({ "key": "sk-super-secret-value" }))
            .send()
            .await
            .unwrap();

        let diag = client
            .get(format!("{base}/api/diagnostics"))
            .header("x-tamra-token", "ui-secret")
            .send()
            .await
            .unwrap();
        assert_eq!(diag.status(), StatusCode::OK);
        let diag_text = diag.text().await.unwrap();
        assert!(!diag_text.contains("sk-super-secret-value"));
        assert!(diag_text.contains("\"api_key_configured\":true"));

        // Create sample workspace and preview its first file.
        let sample = client
            .post(format!("{base}/api/workspaces/sample"))
            .header("x-tamra-token", "ui-secret")
            .send()
            .await
            .unwrap();
        assert_eq!(sample.status(), StatusCode::CREATED);
        let sample_json: serde_json::Value = sample.json().await.unwrap();
        let ws_id = sample_json["workspace"]["id"].as_i64().unwrap();
        assert_eq!(sample_json["report"]["indexed"].as_u64().unwrap(), 3);

        let files_json: serde_json::Value = client
            .get(format!("{base}/api/workspaces/{ws_id}/files"))
            .header("x-tamra-token", "ui-secret")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let file_id = files_json["files"][0]["id"].as_i64().unwrap();

        let preview: serde_json::Value = client
            .get(format!("{base}/api/workspaces/{ws_id}/files/{file_id}/content"))
            .header("x-tamra-token", "ui-secret")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(!preview["content"].as_str().unwrap_or("").is_empty());

        // Export DOCX and PDF artifacts.
        let doc_payload = json!({
            "language": "th",
            "title": "สรุปสัญญาเช่า",
            "question": "ค่าเช่าเดือนละเท่าไร",
            "answer": "ค่าเช่าเดือนละ 18,500 บาท [1]",
            "sources": [{ "n": 1, "file": "lease_agreement_v4.md", "label": "line 4", "text": "เดือนละ 18,500 บาท" }]
        });
        let docx_resp = client
            .post(format!("{base}/api/export"))
            .header("x-tamra-token", "ui-secret")
            .json(&json!({ "format": "docx", "document": doc_payload }))
            .send()
            .await
            .unwrap();
        assert_eq!(docx_resp.status(), StatusCode::OK);
        assert!(docx_resp.bytes().await.unwrap().starts_with(b"PK"));

        let pdf_resp = client
            .post(format!("{base}/api/export"))
            .header("x-tamra-token", "ui-secret")
            .json(&json!({ "format": "pdf", "document": doc_payload }))
            .send()
            .await
            .unwrap();
        assert_eq!(pdf_resp.status(), StatusCode::OK);
        assert!(pdf_resp.bytes().await.unwrap().starts_with(b"%PDF-"));

        server.abort();
    }
}
