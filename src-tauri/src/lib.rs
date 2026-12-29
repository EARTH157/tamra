use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;
use tamra_core::{
    AddedFile, AttributionMatch, ErrorPayload, ReindexReport, Settings, SettingsPatch, TamraCore,
    TamraError, WorkspaceSummary,
};
use tamra_llm::{bundled_catalog, cloud_presets, ModelCatalog, ProviderPreset};
use tamra_store::{Capabilities, Chat, FileRecord, Highlight, MessageRecord, StaleSource, WorkspaceMode};
use tauri::{AppHandle, Emitter, Manager, State};

struct AppState {
    core: Arc<TamraCore>,
}

#[derive(Serialize)]
struct BootstrapPayload {
    version: &'static str,
    engine: &'static str,
    data_dir: String,
    capabilities: Capabilities,
    settings: Settings,
    workspaces: Vec<WorkspaceSummary>,
    presets: Vec<ProviderPreset>,
}

#[derive(Serialize)]
struct ChatSearchHit {
    chat: Chat,
    snippet: Option<String>,
}

fn default_data_dir(app: &AppHandle) -> PathBuf {
    if let Ok(override_dir) = std::env::var("TAMRA_DATA_DIR") {
        if !override_dir.trim().is_empty() {
            return PathBuf::from(override_dir);
        }
    }
    app.path()
        .app_local_data_dir()
        .unwrap_or_else(|_| PathBuf::from(".tamra-data"))
}

#[tauri::command]
fn get_bootstrap(state: State<'_, AppState>) -> Result<BootstrapPayload, ErrorPayload> {
    let capabilities = state
        .core
        .store
        .capabilities()
        .map_err(|e| TamraError::from(e).to_payload())?;
    let settings = state.core.settings().map_err(|e| e.to_payload())?;
    let workspaces = state.core.list_workspaces().map_err(|e| e.to_payload())?;
    Ok(BootstrapPayload {
        version: env!("CARGO_PKG_VERSION"),
        engine: "rust-tauri",
        data_dir: state.core.data_dir.to_string_lossy().to_string(),
        capabilities,
        settings,
        workspaces,
        presets: cloud_presets(),
    })
}

#[tauri::command]
fn list_workspaces(state: State<'_, AppState>) -> Result<Vec<WorkspaceSummary>, ErrorPayload> {
    state.core.list_workspaces().map_err(|e| e.to_payload())
}

#[tauri::command]
fn create_workspace(
    state: State<'_, AppState>,
    name: String,
    workspace_mode: WorkspaceMode,
    folder_path: Option<String>,
) -> Result<tamra_store::Collection, ErrorPayload> {
    let path = folder_path.as_deref().map(std::path::Path::new);
    state
        .core
        .create_workspace(&name, workspace_mode, path)
        .map_err(|e| e.to_payload())
}

#[tauri::command]
fn update_workspace(
    state: State<'_, AppState>,
    collection_id: i64,
    name: Option<String>,
    notes: Option<String>,
) -> Result<tamra_store::Collection, ErrorPayload> {
    state
        .core
        .update_workspace(collection_id, name.as_deref(), notes.as_deref())
        .map_err(|e| e.to_payload())
}

#[tauri::command]
fn delete_workspace(state: State<'_, AppState>, collection_id: i64) -> Result<usize, ErrorPayload> {
    state
        .core
        .delete_workspace(collection_id)
        .map_err(|e| e.to_payload())
}

#[tauri::command]
async fn reindex_workspace(
    state: State<'_, AppState>,
    collection_id: i64,
) -> Result<ReindexReport, ErrorPayload> {
    let core = Arc::clone(&state.core);
    tokio::task::spawn_blocking(move || core.reindex_workspace(collection_id))
        .await
        .map_err(|e| TamraError::with_detail(tamra_core::ErrorCode::Internal, e.to_string()).to_payload())?
        .map_err(|e| e.to_payload())
}

#[tauri::command]
fn list_workspace_files(
    state: State<'_, AppState>,
    collection_id: i64,
) -> Result<Vec<FileRecord>, ErrorPayload> {
    state
        .core
        .list_workspace_files(collection_id)
        .map_err(|e| e.to_payload())
}

#[tauri::command]
fn add_files_to_workspace(
    state: State<'_, AppState>,
    collection_id: i64,
    paths: Vec<String>,
) -> Result<Vec<AddedFile>, ErrorPayload> {
    let mut added = Vec::with_capacity(paths.len());
    for raw in paths {
        let item = state
            .core
            .add_file_from_path(collection_id, std::path::Path::new(&raw))
            .map_err(|e| e.to_payload())?;
        added.push(item);
    }
    Ok(added)
}

#[tauri::command]
fn delete_workspace_file(
    state: State<'_, AppState>,
    collection_id: i64,
    file_id: i64,
) -> Result<(), ErrorPayload> {
    state
        .core
        .delete_workspace_file(collection_id, file_id)
        .map_err(|e| e.to_payload())
}

#[tauri::command]
fn list_chats(state: State<'_, AppState>) -> Result<Vec<Chat>, ErrorPayload> {
    state
        .core
        .store
        .list_chats()
        .map_err(|e| TamraError::from(e).to_payload())
}

#[tauri::command]
fn create_chat(
    state: State<'_, AppState>,
    title: String,
    collection_id: Option<i64>,
) -> Result<Chat, ErrorPayload> {
    state
        .core
        .store
        .create_chat(&title, collection_id)
        .map_err(|e| TamraError::from(e).to_payload())
}

#[tauri::command]
fn get_chat_messages(
    state: State<'_, AppState>,
    chat_id: i64,
) -> Result<Vec<MessageRecord>, ErrorPayload> {
    state
        .core
        .store
        .get_chat_messages(chat_id)
        .map_err(|e| TamraError::from(e).to_payload())
}

#[tauri::command]
fn set_chat_scope(
    state: State<'_, AppState>,
    chat_id: i64,
    collection_ids: Vec<i64>,
) -> Result<bool, ErrorPayload> {
    state
        .core
        .store
        .set_chat_scope(chat_id, &collection_ids)
        .map_err(|e| TamraError::from(e).to_payload())
}

#[tauri::command]
fn set_chat_file_scope(
    state: State<'_, AppState>,
    chat_id: i64,
    file_ids: Vec<i64>,
) -> Result<bool, ErrorPayload> {
    state
        .core
        .store
        .set_chat_file_scope(chat_id, &file_ids)
        .map_err(|e| TamraError::from(e).to_payload())
}

#[tauri::command]
fn search_chats(
    state: State<'_, AppState>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<ChatSearchHit>, ErrorPayload> {
    let fts = tamra_core::fts_query(&query, tamra_core::MAX_FTS_TERMS).unwrap_or_default();
    let lim = limit.unwrap_or(20).clamp(1, 50);
    state
        .core
        .store
        .search_chats_fts(&fts, &query, lim)
        .map(|rows| {
            rows.into_iter()
                .map(|(chat, snippet)| ChatSearchHit { chat, snippet })
                .collect()
        })
        .map_err(|e| TamraError::from(e).to_payload())
}

#[tauri::command]
fn attribute_span(
    state: State<'_, AppState>,
    chat_id: i64,
    message_id: i64,
    selection: String,
    n_filter: Option<i64>,
) -> Result<Vec<AttributionMatch>, ErrorPayload> {
    state
        .core
        .answer
        .attribute_span(chat_id, message_id, &selection, n_filter)
        .map_err(|e| e.to_payload())
}

#[tauri::command]
fn check_stale_sources(
    state: State<'_, AppState>,
    message_id: i64,
) -> Result<Vec<StaleSource>, ErrorPayload> {
    state
        .core
        .store
        .check_stale_sources(message_id)
        .map_err(|e| TamraError::from(e).to_payload())
}

#[tauri::command]
fn list_highlights(state: State<'_, AppState>) -> Result<Vec<Highlight>, ErrorPayload> {
    state
        .core
        .store
        .list_highlights()
        .map_err(|e| TamraError::from(e).to_payload())
}

#[tauri::command]
fn create_highlight(
    state: State<'_, AppState>,
    text: String,
    chat_id: i64,
    message_id: i64,
    start: i64,
    end: i64,
) -> Result<Highlight, ErrorPayload> {
    state
        .core
        .store
        .create_highlight(&text, chat_id, message_id, start, end)
        .map_err(|e| TamraError::from(e).to_payload())
}

#[tauri::command]
fn delete_highlight(state: State<'_, AppState>, highlight_id: i64) -> Result<(), ErrorPayload> {
    state
        .core
        .store
        .delete_highlight(highlight_id)
        .map_err(|e| TamraError::from(e).to_payload())
}

#[tauri::command]
fn has_api_key(state: State<'_, AppState>, provider: String) -> Result<bool, ErrorPayload> {
    state.core.secrets.has(&provider).map_err(|e| e.to_payload())
}

#[tauri::command]
fn set_api_key(
    state: State<'_, AppState>,
    provider: String,
    key: String,
) -> Result<(), ErrorPayload> {
    state
        .core
        .secrets
        .set(&provider, key.trim())
        .map_err(|e| e.to_payload())
}

#[tauri::command]
fn delete_api_key(state: State<'_, AppState>, provider: String) -> Result<(), ErrorPayload> {
    state
        .core
        .secrets
        .delete(&provider)
        .map_err(|e| e.to_payload())
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Result<Settings, ErrorPayload> {
    state.core.settings().map_err(|e| e.to_payload())
}

#[tauri::command]
fn update_settings(
    state: State<'_, AppState>,
    patch: SettingsPatch,
) -> Result<Settings, ErrorPayload> {
    state
        .core
        .update_settings(&patch)
        .map_err(|e| e.to_payload())
}

#[tauri::command]
fn list_cloud_presets() -> Vec<ProviderPreset> {
    cloud_presets()
}

#[tauri::command]
fn get_catalog() -> ModelCatalog {
    bundled_catalog()
}

#[derive(Serialize)]
struct SampleWorkspacePayload {
    workspace: tamra_store::Collection,
    report: ReindexReport,
}

#[tauri::command]
async fn create_sample_workspace(
    state: State<'_, AppState>,
) -> Result<SampleWorkspacePayload, ErrorPayload> {
    let core = Arc::clone(&state.core);
    let (workspace, report) = tokio::task::spawn_blocking(move || core.create_sample_workspace())
        .await
        .map_err(|e| {
            TamraError::with_detail(tamra_core::ErrorCode::Internal, e.to_string()).to_payload()
        })?
        .map_err(|e| e.to_payload())?;
    Ok(SampleWorkspacePayload { workspace, report })
}

#[tauri::command]
fn read_workspace_file_preview(
    state: State<'_, AppState>,
    collection_id: i64,
    file_id: i64,
) -> Result<tamra_core::FilePreview, ErrorPayload> {
    state
        .core
        .read_workspace_file_preview(collection_id, file_id)
        .map_err(|e| e.to_payload())
}

#[derive(Serialize)]
struct ExportPayload {
    filename: String,
    mime: String,
    bytes: Vec<u8>,
}

#[tauri::command]
fn export_document(
    format: tamra_export::ExportFormat,
    document: tamra_export::ExportDocument,
) -> Result<ExportPayload, ErrorPayload> {
    let artifact = tamra_export::export_document(format, &document).map_err(|e| {
        TamraError::with_detail(tamra_core::ErrorCode::Internal, e.to_string()).to_payload()
    })?;
    Ok(ExportPayload {
        filename: artifact.filename,
        mime: artifact.mime,
        bytes: artifact.bytes,
    })
}

#[tauri::command]
fn get_diagnostics(state: State<'_, AppState>) -> Result<serde_json::Value, ErrorPayload> {
    state.core.diagnostics_bundle().map_err(|e| e.to_payload())
}

fn spawn_event_bridge(app: AppHandle, core: Arc<TamraCore>) {
    let mut rx = core.subscribe();
    tauri::async_runtime::spawn(async move {
        while let Ok(evt) = rx.recv().await {
            let _ = app.emit("tamra://event", &evt);
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "tamra=info,info".into()),
        )
        .init();

    tauri::Builder::default()
        // Focus & unminimize the existing window instead of popping an error dialog.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = default_data_dir(app.handle());
            let core = Arc::new(TamraCore::open(data_dir)?);
            spawn_event_bridge(app.handle().clone(), Arc::clone(&core));
            app.manage(AppState { core });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_bootstrap,
            list_workspaces,
            create_workspace,
            create_sample_workspace,
            update_workspace,
            delete_workspace,
            reindex_workspace,
            list_workspace_files,
            read_workspace_file_preview,
            add_files_to_workspace,
            delete_workspace_file,
            list_chats,
            create_chat,
            get_chat_messages,
            set_chat_scope,
            set_chat_file_scope,
            search_chats,
            attribute_span,
            check_stale_sources,
            list_highlights,
            create_highlight,
            delete_highlight,
            has_api_key,
            set_api_key,
            delete_api_key,
            get_settings,
            update_settings,
            list_cloud_presets,
            get_catalog,
            export_document,
            get_diagnostics,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Tamra 2.0");
}
