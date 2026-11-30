use serde::{Deserialize, Serialize};
use specta::Type;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;
use tauri::AppHandle;
use tauri_specta::Event;

const POLL: Duration = Duration::from_millis(750);

#[derive(Serialize, Deserialize, Type, Clone, Debug, PartialEq)]
pub struct DesktopTrack {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub position_ms: u32,
    pub duration_ms: u32,
    pub updated_at_ms: f64,
    pub can_previous: bool,
    pub can_next: bool,
    pub can_play_pause: bool,
}

#[derive(Serialize, Deserialize, Type, Clone, Debug, PartialEq, Event)]
pub struct DesktopNowPlaying(pub Option<DesktopTrack>);

#[derive(Serialize, Deserialize, Type, Clone, Copy, Debug)]
pub enum MediaAction {
    TogglePlayPause,
    Next,
    Previous,
}

pub struct DesktopMedia {
    actions: Sender<MediaAction>,
    active: Arc<AtomicBool>,
    latest: Arc<std::sync::Mutex<Option<DesktopTrack>>>,
}

impl DesktopMedia {
    pub fn start(app: AppHandle, active: bool) -> Self {
        let (actions, inbox) = mpsc::channel();
        let active = Arc::new(AtomicBool::new(active));
        let latest = Arc::new(std::sync::Mutex::new(None));
        let (flag, store) = (active.clone(), latest.clone());
        std::thread::Builder::new()
            .name("desktop-media".into())
            .spawn(move || {
                let mut source = platform::Source::new();
                let mut last = None;
                loop {
                    match inbox.recv_timeout(POLL) {
                        Ok(action) if flag.load(Ordering::Relaxed) => source.act(action),
                        Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                    let now = if flag.load(Ordering::Relaxed) { source.spotify_now_playing() } else { None };
                    if now != last {
                        *store.lock().unwrap_or_else(|e| e.into_inner()) = now.clone();
                        if let Err(e) = DesktopNowPlaying(now.clone()).emit_to(&app, "main") {
                            log::warn!("now-playing event failed: {e}");
                        }
                        last = now;
                    }
                }
            })
            .expect("spawn desktop-media thread");
        Self { actions, active, latest }
    }

    pub fn set_active(&self, active: bool) {
        self.active.store(active, Ordering::Relaxed);
    }

    pub fn send(&self, action: MediaAction) {
        let _ = self.actions.send(action);
    }

    pub fn latest(&self) -> Option<DesktopTrack> {
        self.latest.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

pub fn is_spotify_app(app_user_model_id: &str) -> bool {
    app_user_model_id.to_ascii_lowercase().contains("spotify")
}

pub fn windows_time_to_unix_ms(universal_time: i64) -> f64 {
    const TICKS_PER_MS: i64 = 10_000;
    const UNIX_EPOCH_IN_TICKS: i64 = 116_444_736_000_000_000;
    ((universal_time - UNIX_EPOCH_IN_TICKS) / TICKS_PER_MS) as f64
}

#[cfg(windows)]
mod platform {
    use super::{DesktopTrack, MediaAction, is_spotify_app, windows_time_to_unix_ms};
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

    pub struct Source {
        manager: Option<Manager>,
    }

    impl Source {
        pub fn new() -> Self {
            let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
            Self { manager: None }
        }

        fn session(&mut self) -> Option<Session> {
            if self.manager.is_none() {
                self.manager = Manager::RequestAsync().and_then(|op| op.join()).ok();
            }
            let sessions = match self.manager.as_ref()?.GetSessions() {
                Ok(sessions) => sessions,
                Err(_) => {
                    self.manager = None;
                    return None;
                }
            };
            sessions.into_iter().find(|s| s.SourceAppUserModelId().is_ok_and(|id| is_spotify_app(&id.to_string())))
        }

        pub fn act(&mut self, action: MediaAction) {
            let Some(session) = self.session() else { return };
            let result = match action {
                MediaAction::TogglePlayPause => session.TryTogglePlayPauseAsync(),
                MediaAction::Next => session.TrySkipNextAsync(),
                MediaAction::Previous => session.TrySkipPreviousAsync(),
            }
            .and_then(|op| op.join());
            if !matches!(result, Ok(true)) {
                log::info!("Spotify app ignored {action:?}: {result:?}");
            }
        }

        pub fn spotify_now_playing(&mut self) -> Option<DesktopTrack> {
            let session = self.session()?;
            let props = session.TryGetMediaPropertiesAsync().and_then(|op| op.join()).ok()?;
            let info = session.GetPlaybackInfo().ok()?;
            let controls = info.Controls().ok()?;
            let timeline = session.GetTimelineProperties().ok()?;
            let ms = |ticks: i64| u32::try_from(ticks / 10_000).unwrap_or(u32::MAX);
            Some(DesktopTrack {
                title: props.Title().map(|t| t.to_string()).unwrap_or_default(),
                artist: props.Artist().map(|t| t.to_string()).unwrap_or_default(),
                album: props.AlbumTitle().map(|t| t.to_string()).unwrap_or_default(),
                playing: info.PlaybackStatus().is_ok_and(|s| s == Status::Playing),
                position_ms: timeline.Position().map_or(0, |t| ms(t.Duration)),
                duration_ms: timeline.EndTime().map_or(0, |t| ms(t.Duration)),
                updated_at_ms: timeline.LastUpdatedTime().map_or(0.0, |t| windows_time_to_unix_ms(t.UniversalTime)),
                can_previous: controls.IsPreviousEnabled().unwrap_or(false),
                can_next: controls.IsNextEnabled().unwrap_or(false),
                can_play_pause: controls.IsPlayPauseToggleEnabled().unwrap_or(false),
            })
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::{DesktopTrack, MediaAction};

    pub struct Source;

    impl Source {
        pub fn new() -> Self {
            Self
        }

        pub fn act(&mut self, _: MediaAction) {}

        pub fn spotify_now_playing(&mut self) -> Option<DesktopTrack> {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_spotify_app_ids() {
        assert!(is_spotify_app("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"));
        assert!(is_spotify_app("Spotify.exe"));
        assert!(!is_spotify_app("app.accord.desktop"));
        assert!(!is_spotify_app("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"));
    }

    #[test]
    fn converts_windows_time() {
        assert_eq!(windows_time_to_unix_ms(116_444_736_000_000_000), 0.0);
        assert_eq!(windows_time_to_unix_ms(116_444_736_000_000_000 + 15_000_000), 1_500.0);
    }
}

