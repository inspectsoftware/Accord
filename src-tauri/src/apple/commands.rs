use super::sync::{self, SERVICE};
use super::{AppleError, AppleMusic};
use crate::commands::{AccountChanged, apply_mode, blocking, is_free_mode, read, unix_now};
use crate::db::{self, Db};
use crate::desktop_media::{MediaAction, PlayingTrack};
use crate::windows;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use tauri::{AppHandle, Manager, State};
use tauri_specta::Event;

type Res<T> = Result<T, String>;

const KEY_LAST_SYNC: &str = "apple.last_sync";
const KEY_PROBLEM: &str = "apple.problem";
const RESYNC_AFTER_SECS: u64 = 6 * 60 * 60;
const QUEUE_LIMIT: usize = 100;
const PROGRESS_EVERY: usize = 1_000;

pub struct AppleState {
    pub client: Arc<AppleMusic>,
    syncing: AtomicBool,
    sign_in_requested: AtomicBool,
    epoch: Arc<AtomicU64>,
}

impl AppleState {
    pub fn new(client: AppleMusic) -> Self {
        Self {
            client: Arc::new(client),
            syncing: AtomicBool::new(false),
            sign_in_requested: AtomicBool::new(false),
            epoch: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn has_key(&self) -> bool {
        matches!(self.client.key_config(), Ok(Some(_)))
    }

    pub fn signing_in(&self) -> bool {
        self.sign_in_requested.load(Ordering::SeqCst)
    }

    fn connected(&self) -> bool {
        matches!(self.client.user_token(), Ok(Some(_)))
    }
}

#[derive(Serialize, Deserialize, Type, Clone, Debug, Event)]
pub enum PlayerCmd {
    AppleSignIn,
    AppleSignOut,
    AppleQueue { ids: Vec<String> },
    AppleToggle,
    AppleNext,
    ApplePrevious,
}

#[derive(Serialize, Deserialize, Type, Clone, Debug, Event)]
pub struct AppleNowPlaying(pub Option<PlayingTrack>);

#[derive(Serialize, Deserialize, Type, Clone, Debug, Event)]
pub struct LibraryChanged;

#[derive(Serialize, Type)]
pub struct AppleStatus {
    pub key_saved: bool,
    pub team_id: Option<String>,
    pub key_id: Option<String>,
    pub connected: bool,
    pub syncing: bool,
    pub track_count: u32,
    pub last_sync: Option<f64>,
    pub problem: Option<String>,
}

#[derive(Serialize, Type)]
pub struct AppleBoot {
    pub developer_token: Option<String>,
    pub sign_in_requested: bool,
    pub connected: bool,
}

fn err(e: AppleError) -> String {
    e.to_string()
}

fn notify(app: &AppHandle) {
    if let Err(e) = AccountChanged.emit_to(app, "main") {
        log::warn!("account event failed: {e}");
    }
}

fn send(app: &AppHandle, cmd: PlayerCmd) -> Res<()> {
    cmd.emit_to(app, "player").map_err(|e| e.to_string())
}

async fn set_problem(db: &Arc<Db>, problem: Option<String>) -> Res<()> {
    blocking(db, move |db| {
        db.write(|tx| match &problem {
            Some(p) => db::kv_set(tx, KEY_PROBLEM, p),
            None => tx.execute("DELETE FROM kv WHERE key = ?1", [KEY_PROBLEM]).map(|_| ()),
        })
    })
    .await
}

pub fn spawn_sync(app: &AppHandle) {
    let state = app.state::<AppleState>();
    if state.syncing.swap(true, Ordering::SeqCst) {
        return;
    }
    let (app, client, db) = (app.clone(), Arc::clone(&state.client), Arc::clone(&app.state::<Arc<Db>>()));
    let epoch = Arc::clone(&state.epoch);
    let started_in = epoch.load(Ordering::SeqCst);
    let alive: sync::Alive = Arc::new(move || epoch.load(Ordering::SeqCst) == started_in);
    notify(&app);
    tauri::async_runtime::spawn(async move {
        let now = i64::try_from(unix_now()).unwrap_or(i64::MAX);
        let progress_app = app.clone();
        let result = sync::run(&client, &db, now, Arc::clone(&alive), move |songs| {
            if songs % PROGRESS_EVERY < 100 {
                let _ = LibraryChanged.emit_to(&progress_app, "main");
            }
        })
        .await;
        if alive() {
            let problem = match &result {
                Ok(report) => {
                    log::info!("Apple Music sync: {report:?}");
                    let now = unix_now().to_string();
                    let _ = blocking(&db, move |db| db.write(|tx| db::kv_set(tx, KEY_LAST_SYNC, &now))).await;
                    None
                }
                Err(e) => {
                    log::warn!("Apple Music sync failed: {e}");
                    if matches!(e, AppleError::SignInExpired) {
                        let _ = send(&app, PlayerCmd::AppleSignOut);
                    }
                    Some(e.to_string())
                }
            };
            let _ = set_problem(&db, problem).await;
        }
        app.state::<AppleState>().syncing.store(false, Ordering::SeqCst);
        let _ = LibraryChanged.emit_to(&app, "main");
        notify(&app);
    });
}

pub async fn sync_if_stale(app: &AppHandle, db: &Arc<Db>) {
    let state = app.state::<AppleState>();
    if !state.has_key() || !state.connected() {
        return;
    }
    let last = read(db, |c| db::kv_get(c, KEY_LAST_SYNC)).await.ok().flatten().and_then(|v| v.parse::<u64>().ok());
    if last.is_none_or(|t| unix_now().saturating_sub(t) > RESYNC_AFTER_SECS) {
        spawn_sync(app);
    }
}

pub async fn signed_in(app: &AppHandle, db: &Arc<Db>, music_user_token: &str) -> Res<()> {
    let state = app.state::<AppleState>();
    let requested = state.sign_in_requested.swap(false, Ordering::SeqCst);
    if !requested && !state.connected() {
        return send(app, PlayerCmd::AppleSignOut);
    }
    state.client.set_user_token(music_user_token).map_err(err)?;
    if requested {
        windows::hide_player(app);
        set_problem(db, None).await?;
        spawn_sync(app);
    }
    notify(app);
    Ok(())
}

pub async fn musickit_ready(app: &AppHandle, db: &Arc<Db>, authorized: bool) -> Res<()> {
    let state = app.state::<AppleState>();
    if authorized || !state.connected() || state.signing_in() {
        return Ok(());
    }
    state.client.disconnect().map_err(err)?;
    set_problem(db, Some("Apple Music signed out; connect again in Settings".into())).await?;
    notify(app);
    Ok(())
}

fn stop_sign_in_and_sync(app: &AppHandle, state: &AppleState) {
    state.epoch.fetch_add(1, Ordering::SeqCst);
    state.sign_in_requested.store(false, Ordering::SeqCst);
    windows::hide_player(app);
}

pub fn sign_in_closed(app: &AppHandle) {
    app.state::<AppleState>().sign_in_requested.store(false, Ordering::SeqCst);
    windows::hide_player(app);
}

pub fn forward_now_playing(app: &AppHandle, track: Option<PlayingTrack>) -> Res<()> {
    AppleNowPlaying(track).emit_to(app, "main").map_err(|e| e.to_string())
}

pub async fn report_problem(app: &AppHandle, db: &Arc<Db>, message: String) -> Res<()> {
    log::warn!("MusicKit: {message}");
    set_problem(db, Some(message)).await?;
    notify(app);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn apple_status(db: State<'_, Arc<Db>>, apple: State<'_, AppleState>) -> Res<AppleStatus> {
    let config = apple.client.key_config().map_err(err)?;
    let connected = config.is_some() && apple.client.user_token().map_err(err)?.is_some();
    let (count, last_sync, problem) = read(&db, |c| {
        Ok((
            c.query_row("SELECT count(*) FROM library WHERE service = ?1", [SERVICE], |r| r.get::<_, u32>(0))?,
            db::kv_get(c, KEY_LAST_SYNC)?,
            db::kv_get(c, KEY_PROBLEM)?,
        ))
    })
    .await?;
    Ok(AppleStatus {
        key_saved: config.is_some(),
        team_id: config.as_ref().map(|c| c.team_id.clone()),
        key_id: config.map(|c| c.key_id),
        connected,
        syncing: apple.syncing.load(Ordering::SeqCst),
        track_count: count,
        last_sync: last_sync.and_then(|v| v.parse::<f64>().ok()).map(|secs| secs * 1000.0),
        problem,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn apple_save_key(
    app: AppHandle,
    db: State<'_, Arc<Db>>,
    apple: State<'_, AppleState>,
    team_id: String,
    key_id: String,
    private_key: String,
) -> Res<AppleStatus> {
    apple.client.save_key(&team_id, &key_id, &private_key).await.map_err(err)?;
    set_problem(&db, None).await?;
    apply_mode(&app, is_free_mode(&db).await?)?;
    windows::reload_player(&app);
    notify(&app);
    apple_status(db, apple).await
}

async fn purge(db: &Arc<Db>) -> Res<()> {
    blocking(db, |db| {
        db.write(|tx| {
            sync::purge_service(tx)?;
            tx.execute("DELETE FROM kv WHERE key IN (?1, ?2)", [KEY_LAST_SYNC, KEY_PROBLEM]).map(|_| ())
        })
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn apple_disconnect(app: AppHandle, db: State<'_, Arc<Db>>, apple: State<'_, AppleState>) -> Res<AppleStatus> {
    stop_sign_in_and_sync(&app, &apple);
    apple.client.disconnect().map_err(err)?;
    let _ = send(&app, PlayerCmd::AppleSignOut);
    purge(&db).await?;
    let _ = LibraryChanged.emit_to(&app, "main");
    notify(&app);
    apple_status(db, apple).await
}

#[tauri::command]
#[specta::specta]
pub async fn apple_forget_key(app: AppHandle, db: State<'_, Arc<Db>>, apple: State<'_, AppleState>) -> Res<AppleStatus> {
    stop_sign_in_and_sync(&app, &apple);
    let _ = send(&app, PlayerCmd::AppleSignOut);
    apple.client.forget().await.map_err(err)?;
    purge(&db).await?;
    apply_mode(&app, is_free_mode(&db).await?)?;
    windows::reload_player(&app);
    let _ = LibraryChanged.emit_to(&app, "main");
    notify(&app);
    apple_status(db, apple).await
}

#[tauri::command]
#[specta::specta]
pub async fn apple_connect(app: AppHandle, apple: State<'_, AppleState>) -> Res<()> {
    if !apple.has_key() {
        return Err(err(AppleError::NoKey));
    }
    apple.sign_in_requested.store(true, Ordering::SeqCst);
    windows::show_player_for_sign_in(&app).map_err(|e| e.to_string())?;
    let _ = send(&app, PlayerCmd::AppleSignIn);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn apple_sync_now(app: AppHandle, apple: State<'_, AppleState>) -> Res<()> {
    if !apple.connected() {
        return Err(err(AppleError::NotConnected));
    }
    spawn_sync(&app);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn apple_play(app: AppHandle, db: State<'_, Arc<Db>>, apple: State<'_, AppleState>, track_ids: Vec<u32>) -> Res<()> {
    if !apple.connected() {
        return Err(err(AppleError::NotConnected));
    }
    let ids = read(&db, move |c| {
        let mut ids = Vec::new();
        for id in track_ids.into_iter().take(QUEUE_LIMIT * 4) {
            if let Some(service_id) = db::service_id(c, id, SERVICE)? {
                ids.push(service_id);
            }
            if ids.len() == QUEUE_LIMIT {
                break;
            }
        }
        Ok(ids)
    })
    .await?;
    if ids.is_empty() {
        return Err("these tracks aren't in your Apple Music library".into());
    }
    send(&app, PlayerCmd::AppleQueue { ids })
}

#[tauri::command]
#[specta::specta]
pub async fn apple_control(app: AppHandle, action: MediaAction) -> Res<()> {
    send(
        &app,
        match action {
            MediaAction::TogglePlayPause => PlayerCmd::AppleToggle,
            MediaAction::Next => PlayerCmd::AppleNext,
            MediaAction::Previous => PlayerCmd::ApplePrevious,
        },
    )
}

#[tauri::command]
#[specta::specta]
pub async fn player_apple_boot(apple: State<'_, AppleState>) -> Res<AppleBoot> {
    let developer_token = match apple.client.developer_token().await {
        Ok(token) => Some(token),
        Err(AppleError::NoKey) => None,
        Err(e) => return Err(err(e)),
    };
    Ok(AppleBoot { developer_token, sign_in_requested: apple.signing_in(), connected: apple.connected() })
}
