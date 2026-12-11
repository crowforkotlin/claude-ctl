fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "inspect_config",
            "choose_project",
            "reveal_config",
            "save_config",
            "provider_address",
            "change_provider",
            "apply_provider",
            "discover_models",
        ]),
    ))
    .expect("build Tauri application");
}
