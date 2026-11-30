use crate::db::{self, Db, Snapshot};
use crate::{START, search, windows};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::sync::Arc;
use tauri::{AppHandle, State};

type Res<T> = Result<T, String>;

async fn read<T: Send + 'static>(
    db: &State<'_, Arc<Db>>,
    f: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<T> + Send + 'static,
) -> Res<T> {
    let db = Arc::clone(db);
    tauri::async_runtime::spawn_blocking(move || db.read(f))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[derive(Serialize, Deserialize, Type)]
pub enum ViewKey {
    Liked,
}

#[derive(Serialize, Type)]
pub struct SearchResult {
    pub seq: u32,
    pub ids: Vec<u32>,
}

#[derive(Serialize, Deserialize, Type, Debug)]
pub enum PlayerReport {
    Booted { secure_context: bool, widevine: bool, playready: bool, musickit_drm: bool },
}

#[tauri::command]
#[specta::specta]
pub async fn ui_ready(app: AppHandle) -> Res<()> {
    if let Some(start) = START.get() {
        log::info!("cold start to ui_ready: {} ms", start.elapsed().as_millis());
    }
    windows::ensure_player(&app).map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub async fn library_snapshot(db: State<'_, Arc<Db>>) -> Res<Snapshot> {
    read(&db, db::snapshot).await
}

#[tauri::command]
#[specta::specta]
pub async fn view_ids(db: State<'_, Arc<Db>>, view: ViewKey) -> Res<Vec<u32>> {
    match view {
        ViewKey::Liked => read(&db, db::liked_ids).await,
    }
}

#[tauri::command]
#[specta::specta]
pub async fn search(db: State<'_, Arc<Db>>, q: String, seq: u32) -> Res<SearchResult> {
    let ids = read(&db, move |c| search::search(c, &q, 200)).await?;
    Ok(SearchResult { seq, ids })
}

#[tauri::command]
#[specta::specta]
pub async fn player_token() -> Res<String> {
    Err("not_logged_in".into())
}

#[tauri::command]
#[specta::specta]
pub async fn player_report(report: PlayerReport) {
    log::info!("player: {report:?}");
}
