pub mod commands;
pub mod db;
pub mod search;
pub mod synthetic;
mod windows;

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Instant;
use tauri::{Manager, WindowEvent};

pub static START: OnceLock<Instant> = OnceLock::new();

fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new().commands(tauri_specta::collect_commands![
        commands::ui_ready,
        commands::library_snapshot,
        commands::view_ids,
        commands::search,
        commands::player_token,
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
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            builder.mount_events(app);
            let db = db::Db::open(&db_path(app)?)?;
            app.manage(Arc::new(db));
            windows::build_main(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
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
