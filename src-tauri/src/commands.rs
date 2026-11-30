use crate::apple::commands::AppleState;
use crate::db::{self, Db, Snapshot};
use crate::desktop_media::{DesktopMedia, PlayingTrack, MediaAction};
use crate::spotify::{self, http::Spotify, model::Me, probe::ProbeRow};
use crate::{START, open_uri, search, windows};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tauri_specta::Event;

type Res<T> = Result<T, String>;

const RELOGIN_AFTER: Duration = Duration::from_secs(170 * 24 * 60 * 60);
const KEY_DISPLAY_NAME: &str = "spotify.display_name";
const KEY_GRANTED_AT: &str = "spotify.granted_at";
const KEY_PRODUCT: &str = "spotify.product";
const KEY_FREE_MODE: &str = "settings.spotify_free_mode";
const KEY_API_PROBLEM: &str = "spotify.api_problem";

pub struct SpotifyState(pub Option<Arc<Spotify>>);

impl SpotifyState {
    fn get(&self) -> Res<Arc<Spotify>> {
        self.0.clone().ok_or_else(|| "Spotify is not configured: set ACCORD_SPOTIFY_CLIENT_ID".into())
    }
}

pub(crate) async fn blocking<T: Send + 'static>(db: &Arc<Db>, f: impl FnOnce(&Db) -> rusqlite::Result<T> + Send + 'static) -> Res<T> {
    let db = Arc::clone(db);
    tauri::async_runtime::spawn_blocking(move || f(&db))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

pub(crate) async fn read<T: Send + 'static>(
    db: &Arc<Db>,
    f: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<T> + Send + 'static,
) -> Res<T> {
    blocking(db, move |db| db.read(f)).await
}

pub(crate) fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn free_mode(product: Option<&str>, manual: Option<bool>) -> bool {
    manual.unwrap_or(matches!(product, Some("free" | "open")))
}

fn manual_free_mode(value: Option<String>) -> Option<bool> {
    match value.as_deref() {
        Some("on") => Some(true),
        Some("off") => Some(false),
        _ => None,
    }
}

pub(crate) async fn is_free_mode(db: &Arc<Db>) -> Res<bool> {
    let (product, manual) = read(db, |c| Ok((db::kv_get(c, KEY_PRODUCT)?, db::kv_get(c, KEY_FREE_MODE)?))).await?;
    Ok(free_mode(product.as_deref(), manual_free_mode(manual)))
}

pub(crate) fn apply_mode(app: &AppHandle, free: bool) -> Res<()> {
    app.state::<DesktopMedia>().set_active(free);
    let apple_needs_player = app.state::<AppleState>().available();
    if free && !apple_needs_player {
        windows::close_player(app);
        Ok(())
    } else {
        windows::ensure_player(app).map_err(|e| e.to_string())
    }
}

async fn remember_profile(db: &Arc<Db>, me: Me) -> Res<()> {
    let name = me.display_name.unwrap_or(me.id);
    blocking(db, move |db| {
        db.write(|tx| {
            db::kv_set(tx, KEY_DISPLAY_NAME, &name)?;
            match me.product.as_deref() {
                Some(product) => db::kv_set(tx, KEY_PRODUCT, product),
                None => Ok(()),
            }
        })
    })
    .await
}

#[derive(Serialize, Deserialize, Type, Clone, Debug, Event)]
pub struct AccountChanged;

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
    AppleReady { authorized: bool },
    AppleAuthorized { music_user_token: String },
    AppleSignInClosed,
    AppleState { track: Option<PlayingTrack> },
    AppleError { message: String },
}

#[derive(Serialize, Type)]
pub struct AccountStatus {
    pub configured: bool,
    pub logged_in: bool,
    pub display_name: Option<String>,
    pub relogin_due: bool,
    pub product: Option<String>,
    pub free_mode: bool,
    pub free_mode_manual: Option<bool>,
    pub api_problem: Option<String>,
}

#[tauri::command]
#[specta::specta]
pub async fn ui_ready(app: AppHandle, db: State<'_, Arc<Db>>, spotify: State<'_, SpotifyState>) -> Res<()> {
    if let Some(start) = START.get() {
        log::info!("cold start to ui_ready: {} ms", start.elapsed().as_millis());
    }
    apply_mode(&app, is_free_mode(&db).await?)?;
    crate::apple::commands::sync_if_stale(&app, &db).await;
    if let Some(client) = spotify.0.clone().filter(|c| c.tokens.has_login().unwrap_or(false)) {
        let (db, app) = (Arc::clone(&db), app.clone());
        tauri::async_runtime::spawn(async move {
            let problem = match client.get::<Me>("/me").await {
                Ok(_) if !client.tokens.has_login().unwrap_or(false) => return,
                Ok(me) => {
                    if let Err(e) = remember_profile(&db, me).await {
                        log::warn!("saving Spotify profile failed: {e}");
                    }
                    None
                }
                Err(e) => {
                    log::warn!("refreshing Spotify profile failed: {e}");
                    Some(e.to_string())
                }
            };
            let saved = blocking(&db, move |db| {
                db.write(|tx| match &problem {
                    Some(p) => db::kv_set(tx, KEY_API_PROBLEM, p),
                    None => tx.execute("DELETE FROM kv WHERE key = ?1", [KEY_API_PROBLEM]).map(|_| ()),
                })
            })
            .await;
            if saved.is_ok()
                && let Ok(free) = is_free_mode(&db).await
            {
                let _ = apply_mode(&app, free);
                let _ = AccountChanged.emit_to(&app, "main");
            }
        });
    }
    Ok(())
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
pub async fn account_status(db: State<'_, Arc<Db>>, spotify: State<'_, SpotifyState>) -> Res<AccountStatus> {
    let (display_name, granted_at, product, manual, api_problem) = read(&db, |c| {
        Ok((
            db::kv_get(c, KEY_DISPLAY_NAME)?,
            db::kv_get(c, KEY_GRANTED_AT)?,
            db::kv_get(c, KEY_PRODUCT)?,
            db::kv_get(c, KEY_FREE_MODE)?,
            db::kv_get(c, KEY_API_PROBLEM)?,
        ))
    })
    .await?;
    let free_mode_manual = manual_free_mode(manual);
    let free = free_mode(product.as_deref(), free_mode_manual);
    let Some(spotify) = spotify.0.clone() else {
        return Ok(AccountStatus {
            configured: false,
            logged_in: false,
            display_name: None,
            relogin_due: false,
            product: None,
            free_mode: free,
            free_mode_manual,
            api_problem: None,
        });
    };
    let logged_in = spotify.tokens.has_login().map_err(|e| e.to_string())?;
    let granted_at = granted_at.and_then(|v| v.parse::<u64>().ok());
    let relogin_due = logged_in && granted_at.is_some_and(|t| unix_now().saturating_sub(t) > RELOGIN_AFTER.as_secs());
    Ok(AccountStatus {
        configured: true,
        logged_in,
        display_name: display_name.filter(|_| logged_in),
        relogin_due,
        product: product.filter(|_| logged_in),
        free_mode: free,
        free_mode_manual,
        api_problem: api_problem.filter(|_| logged_in),
    })
}

#[tauri::command]
#[specta::specta]
pub async fn spotify_login(app: AppHandle, db: State<'_, Arc<Db>>, spotify: State<'_, SpotifyState>) -> Res<AccountStatus> {
    let client = spotify.get()?;
    let me = spotify::login(&client, |url| app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?;
    log::info!("Spotify login ok, product {}", me.product.as_deref().unwrap_or("not reported"));
    remember_profile(&db, me).await?;
    blocking(&db, |db| {
        db.write(|tx| {
            db::kv_set(tx, KEY_GRANTED_AT, &unix_now().to_string())?;
            tx.execute("DELETE FROM kv WHERE key = ?1", [KEY_API_PROBLEM]).map(|_| ())
        })
    })
    .await?;
    let free = is_free_mode(&db).await?;
    if !free && !app.state::<AppleState>().signing_in() {
        windows::reload_player(&app);
    }
    apply_mode(&app, free)?;
    account_status(db, spotify).await
}

#[tauri::command]
#[specta::specta]
pub async fn spotify_logout(app: AppHandle, db: State<'_, Arc<Db>>, spotify: State<'_, SpotifyState>) -> Res<()> {
    spotify.get()?.tokens.logout().await.map_err(|e| e.to_string())?;
    blocking(&db, |db| db.write(|tx| db::kv_delete_prefix(tx, "spotify."))).await?;
    if !app.state::<AppleState>().signing_in() {
        windows::reload_player(&app);
    }
    apply_mode(&app, is_free_mode(&db).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn set_free_mode(
    app: AppHandle,
    db: State<'_, Arc<Db>>,
    spotify: State<'_, SpotifyState>,
    enabled: Option<bool>,
) -> Res<AccountStatus> {
    blocking(&db, move |db| {
        db.write(|tx| match enabled {
            Some(on) => db::kv_set(tx, KEY_FREE_MODE, if on { "on" } else { "off" }),
            None => tx.execute("DELETE FROM kv WHERE key = ?1", [KEY_FREE_MODE]).map(|_| ()),
        })
    })
    .await?;
    apply_mode(&app, is_free_mode(&db).await?)?;
    account_status(db, spotify).await
}

async fn open_spotify(app: &AppHandle, uri: String, web_url: String) -> Res<()> {
    let app_installed = tauri::async_runtime::spawn_blocking(|| open_uri::has_working_handler("spotify"))
        .await
        .map_err(|e| e.to_string())?;
    let target = if app_installed { uri } else { web_url };
    app.opener().open_url(target, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub async fn open_in_spotify(app: AppHandle, db: State<'_, Arc<Db>>, track_id: u32) -> Res<()> {
    let service_id = read(&db, move |c| db::service_id(c, track_id, "spotify"))
        .await?
        .ok_or("this track is not on Spotify")?;
    if service_id.is_empty() || !service_id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("this track has an invalid Spotify id".into());
    }
    open_spotify(&app, format!("spotify:track:{service_id}"), format!("https://open.spotify.com/track/{service_id}")).await
}

#[tauri::command]
#[specta::specta]
pub async fn open_spotify_app(app: AppHandle) -> Res<()> {
    open_spotify(&app, "spotify:".into(), "https://open.spotify.com".into()).await
}

#[tauri::command]
#[specta::specta]
pub async fn desktop_now_playing(media: State<'_, DesktopMedia>) -> Res<Option<PlayingTrack>> {
    Ok(media.latest())
}

#[tauri::command]
#[specta::specta]
pub async fn desktop_media_control(media: State<'_, DesktopMedia>, action: MediaAction) -> Res<()> {
    media.send(action);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn dev_probe(spotify: State<'_, SpotifyState>) -> Res<Vec<ProbeRow>> {
    if !cfg!(debug_assertions) {
        return Err("the dev probe only runs in debug builds".into());
    }
    let client = spotify.get()?;
    spotify::probe::run(&client).await.map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub async fn player_report(app: AppHandle, db: State<'_, Arc<Db>>, report: PlayerReport) -> Res<()> {
    match report {
        PlayerReport::Booted { .. } => {
            log::info!("player: {report:?}");
            Ok(())
        }
        PlayerReport::AppleAuthorized { music_user_token } => {
            crate::apple::commands::signed_in(&app, &db, &music_user_token).await
        }
        PlayerReport::AppleReady { authorized } => crate::apple::commands::musickit_ready(&app, &db, authorized).await,
        PlayerReport::AppleSignInClosed => {
            crate::apple::commands::sign_in_closed(&app);
            Ok(())
        }
        PlayerReport::AppleState { track } => crate::apple::commands::forward_now_playing(&app, track),
        PlayerReport::AppleError { message } => crate::apple::commands::report_problem(&app, &db, message).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_mode_follows_the_account_unless_overridden() {
        assert!(!free_mode(None, None));
        assert!(!free_mode(Some("premium"), None));
        assert!(free_mode(Some("free"), None));
        assert!(free_mode(Some("open"), None));
        assert!(free_mode(Some("premium"), Some(true)));
        assert!(!free_mode(Some("free"), Some(false)));
        assert!(free_mode(None, Some(true)));
        assert_eq!(manual_free_mode(Some("on".into())), Some(true));
        assert_eq!(manual_free_mode(Some("off".into())), Some(false));
        assert_eq!(manual_free_mode(Some("junk".into())), None);
        assert_eq!(manual_free_mode(None), None);
    }
}
