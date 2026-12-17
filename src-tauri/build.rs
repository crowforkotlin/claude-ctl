fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "inspect_config",
            "native_view_transitions",
            "choose_project",
            "reveal_config",
            "save_config",
            "provider_address",
            "change_provider",
            "preview_provider_target",
            "update_provider_target",
            "discover_models",
        ]),
    ))
    .expect("build Tauri application");
}
