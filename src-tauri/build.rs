fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "ui_ready",
            "library_snapshot",
            "view_ids",
            "search",
            "player_token",
            "player_report",
        ]),
    ))
    .expect("failed to run tauri-build");
}
