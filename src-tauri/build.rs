fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "ui_ready",
            "library_snapshot",
            "view_ids",
            "search",
            "account_status",
            "spotify_login",
            "spotify_logout",
            "dev_probe",
            "set_free_mode",
            "open_in_spotify",
            "open_spotify_app",
            "desktop_now_playing",
            "desktop_media_control",
            "player_token",
            "player_report",
        ]),
    ))
    .expect("failed to run tauri-build");
}
