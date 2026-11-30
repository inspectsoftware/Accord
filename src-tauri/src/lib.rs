pub mod apple;
pub mod commands;
pub mod db;
pub mod desktop_media;
mod open_uri;
pub mod search;
pub mod spotify;
pub mod synthetic;
mod windows;

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Instant;
use tauri::{Manager, WindowEvent};

pub static START: OnceLock<Instant> = OnceLock::new();

fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new()
        .events(tauri_specta::collect_events![
            desktop_media::DesktopNowPlaying,
            commands::AccountChanged,
            apple::commands::PlayerCmd,
            apple::commands::AppleNowPlaying,
            apple::commands::LibraryChanged
        ])
        .commands(tauri_specta::collect_commands![
        commands::ui_ready,
        commands::library_snapshot,
        commands::view_ids,
        commands::search,
        commands::account_status,
        commands::spotify_login,
        commands::spotify_logout,
        commands::set_free_mode,
        commands::open_in_spotify,
        commands::open_spotify_app,
        commands::desktop_now_playing,
        commands::desktop_media_control,
        apple::commands::apple_status,
        apple::commands::apple_save_key,
        apple::commands::apple_disconnect,
        apple::commands::apple_forget_key,
        apple::commands::apple_connect,
        apple::commands::apple_sync_now,
        apple::commands::apple_play,
        apple::commands::apple_control,
        apple::commands::player_apple_boot,
        commands::dev_probe,
        commands::player_report,
    ])
}

fn db_path(app: &tauri::App) -> Result<PathBuf, db::BoxError> {
    if let Some(path) = std::env::var_os("ACCORD_DB") {
        return Ok(path.into());
    }
    let dir = app.path().app_data_dir()?;
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("accord.db"))
}

pub fn run() {
    START.get_or_init(Instant::now);
    let builder = specta_builder();
    #[cfg(debug_assertions)]
    export_bindings(&builder);

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_log::Builder::new().level(log::LevelFilter::Info).build())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            builder.mount_events(app);
            let db = db::Db::open(&db_path(app)?)?;
            app.manage(Arc::new(db));
            let http = spotify::http_client()?;
            app.manage(commands::SpotifyState(spotify::connect(http.clone()).map_err(|e| e.to_string())?));
            app.manage(apple::commands::AppleState::new(apple::AppleMusic::connect(http).map_err(|e| e.to_string())?));
            app.manage(desktop_media::DesktopMedia::start(app.handle().clone(), false));
            windows::build_main(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| match (window.label(), event) {
            ("main", WindowEvent::Destroyed) => window.app_handle().exit(0),
            ("player", WindowEvent::CloseRequested { api, .. }) => {
                api.prevent_close();
                apple::commands::sign_in_closed(window.app_handle());
            }
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("error while running Accord");
}

#[cfg(debug_assertions)]
fn export_bindings(builder: &tauri_specta::Builder<tauri::Wry>) {
    builder
        .export(specta_typescript::Typescript::default(), concat!(env!("CARGO_MANIFEST_DIR"), "/../src/bindings.ts"))
        .expect("failed to export TypeScript bindings");
}

#[cfg(all(test, debug_assertions))]
mod tests {
    #[test]
    fn export_bindings() {
        super::export_bindings(&super::specta_builder());
    }
}
