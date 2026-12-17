#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod gateway;

use claude_ctl_core::{
    Change, Error, Result, Snapshot, SourceModels, Store,
    providers::{Address, AddressInput, ProbeInput, ProfileChange, TargetAction, TargetPreview},
};
use std::sync::Mutex;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

struct Console(Mutex<Result<Store>>);

impl Console {
    fn with<T>(&self, f: impl FnOnce(&mut Store) -> Result<T>) -> Result<T> {
        let mut state = self
            .0
            .lock()
            .map_err(|_| Error::new("unreadable", "Configuration state is unavailable."))?;
        f(state.as_mut().map_err(|e| e.clone())?)
    }
}

#[tauri::command]
async fn inspect_config(state: State<'_, Console>) -> Result<Snapshot> {
    state.with(Store::inspect)
}

#[tauri::command]
fn native_view_transitions() -> bool {
    #[cfg(target_os = "linux")]
    {
        // WebKitGTK 2.54 hangs inside document.startViewTransition when the
        // DMA-BUF renderer is disabled (the X11 software fallback); use the
        // CSS fallback there instead.
        let disabled = |name: &str| {
            std::env::var(name)
                .map(|value| {
                    !value.is_empty()
                        && value != "0"
                        && !value.eq_ignore_ascii_case("false")
                })
                .unwrap_or(false)
        };
        !(disabled("WEBKIT_DISABLE_DMABUF_RENDERER") || disabled("WEBKIT_DISABLE_COMPOSITING_MODE"))
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

#[tauri::command]
async fn choose_project(app: AppHandle, state: State<'_, Console>) -> Result<Option<Snapshot>> {
    let start = state.with(|store| Ok(store.project().to_path_buf()))?;
    let Some(path) = app
        .dialog()
        .file()
        .set_directory(start)
        .blocking_pick_folder()
    else {
        return Ok(None);
    };
    let path = path
        .into_path()
        .map_err(|_| Error::new("invalidValue", "Choose a local directory."))?;
    state.with(|store| store.select(path)).map(Some)
}

#[tauri::command]
async fn reveal_config(
    state: State<'_, Console>,
    generation: u64,
    source_id: String,
    path: Vec<String>,
) -> Result<Option<String>> {
    state.with(|store| store.reveal(generation, &source_id, &path))
}

#[tauri::command]
async fn save_config(
    state: State<'_, Console>,
    generation: u64,
    source_id: String,
    change: Change,
) -> Result<Snapshot> {
    state.with(|store| store.save(generation, &source_id, &change))
}

#[tauri::command]
async fn provider_address(state: State<'_, Console>, generation: u64, input: AddressInput) -> Result<Address> {
    state.with(|store| store.provider_address(generation, input))
}

#[tauri::command]
async fn change_provider(state: State<'_, Console>, generation: u64, change: ProfileChange) -> Result<Snapshot> {
    state.with(|store| store.change_provider(generation, change))
}

#[tauri::command]
async fn preview_provider_target(
    state: State<'_, Console>, generation: u64, source_id: String, action: TargetAction,
) -> Result<TargetPreview> {
    state.with(|store| store.preview_provider_target(generation, &source_id, &action))
}

#[tauri::command]
async fn update_provider_target(
    state: State<'_, Console>, generation: u64, source_id: String, action: TargetAction,
) -> Result<Snapshot> {
    state.with(|store| store.update_provider_target(generation, &source_id, &action))
}

#[tauri::command]
async fn discover_models(state: State<'_, Console>, generation: u64, input: ProbeInput) -> Result<gateway::ModelList> {
    let probe = state.with(|store| store.prepare_provider_probe(generation, input))?;
    gateway::discover(probe).await
}

#[tauri::command]
async fn source_models(state: State<'_, Console>, generation: u64, source_id: String) -> Result<SourceModels> {
    state.with(|store| store.source_models(generation, &source_id))
}

#[tauri::command]
async fn discover_source_models(state: State<'_, Console>, generation: u64, source_id: String) -> Result<gateway::ModelList> {
    let probe = state.with(|store| store.prepare_source_model_probe(generation, &source_id))?;
    gateway::discover(probe).await
}

fn main() {
    let launch = std::env::current_dir()
        .map_err(|_| Error::new("unreadable", "Cannot resolve the launch directory."))
        .and_then(Store::system);
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Console(Mutex::new(launch)))
        .invoke_handler(tauri::generate_handler![
            inspect_config,
            native_view_transitions,
            choose_project,
            reveal_config,
            save_config,
            provider_address,
            change_provider,
            preview_provider_target,
            update_provider_target,
            discover_models,
            source_models,
            discover_source_models
        ])
        .run(tauri::generate_context!())
        .expect("could not start claude-ctl");
}
