use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;
use tamra_core::{
    AddedFile, ErrorPayload, Settings, SettingsPatch, TamraCore, WorkspaceSummary,
};
use tamra_llm::{cloud_presets, ProviderPreset};
use tamra_store::{Capabilities, FileRecord, WorkspaceMode};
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
        .map_err(|e| tamra_core::TamraError::from(e).to_payload())?;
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
            list_workspace_files,
            add_files_to_workspace,
            get_settings,
            update_settings,
            list_cloud_presets,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Tamra 2.0");
}
