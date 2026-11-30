use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, LogicalSize, Manager, Url, WebviewUrl, WebviewWindowBuilder};

pub const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,HardwareMediaKeyHandling,MediaSessionService --autoplay-policy=no-user-gesture-required --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows";

pub fn build_main(app: &AppHandle) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Accord")
        .inner_size(1200., 780.)
        .min_inner_size(360., 96.)
        .use_https_scheme(true)
        .additional_browser_args(BROWSER_ARGS)
        .build()?;
    Ok(())
}

pub fn ensure_player(app: &AppHandle) -> tauri::Result<()> {
    if app.get_webview_window("player").is_some() {
        return Ok(());
    }
    WebviewWindowBuilder::new(app, "player", WebviewUrl::App("player.html".into()))
        .title("Accord Player")
        .visible(false)
        .skip_taskbar(true)
        .focused(false)
        .use_https_scheme(true)
        .additional_browser_args(BROWSER_ARGS)
        .on_navigation(is_player_page)
        .on_new_window(|url, _| if is_apple_sign_in(&url) { NewWindowResponse::Allow } else { NewWindowResponse::Deny })
        .build()?;
    Ok(())
}

pub fn show_player_for_sign_in(app: &AppHandle) -> tauri::Result<()> {
    ensure_player(app)?;
    let Some(player) = app.get_webview_window("player") else { return Ok(()) };
    player.set_title("Connect Apple Music")?;
    player.set_size(LogicalSize::new(460.0, 380.0))?;
    player.center()?;
    player.set_skip_taskbar(false)?;
    player.show()?;
    player.set_focus()
}

pub fn hide_player(app: &AppHandle) {
    if let Some(player) = app.get_webview_window("player") {
        let _ = player.hide();
        let _ = player.set_skip_taskbar(true);
    }
}

pub fn close_player(app: &AppHandle) {
    if let Some(player) = app.get_webview_window("player")
        && let Err(e) = player.destroy()
    {
        log::warn!("closing the player window failed: {e}");
    }
}

pub fn reload_player(app: &AppHandle) {
    if let Some(player) = app.get_webview_window("player")
        && let Err(e) = player.reload()
    {
        log::warn!("player reload failed: {e}");
    }
}

fn is_player_page(url: &Url) -> bool {
    let origin_ok = (url.scheme() == "https" && url.host_str() == Some("tauri.localhost"))
        || (cfg!(debug_assertions) && url.scheme() == "http" && url.host_str() == Some("localhost") && url.port() == Some(1420));
    origin_ok && url.path() == "/player.html"
}

fn is_apple_sign_in(url: &Url) -> bool {
    const HOSTS: [&str; 3] = ["authorize.music.apple.com", "idmsa.apple.com", "appleid.apple.com"];
    url.scheme() == "https" && url.host_str().is_some_and(|h| HOSTS.contains(&h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_navigation_is_locked_to_its_page() {
        let ok = |s: &str| is_player_page(&Url::parse(s).unwrap());
        assert!(ok("https://tauri.localhost/player.html"));
        assert!(!ok("https://tauri.localhost/index.html"));
        assert!(!ok("http://tauri.localhost/player.html"));
        assert!(!ok("https://tauri.localhost.evil.com/player.html"));
        assert!(!ok("https://accounts.spotify.com/player.html"));
    }

    #[test]
    fn only_apple_sign_in_may_open_popups() {
        let ok = |s: &str| is_apple_sign_in(&Url::parse(s).unwrap());
        assert!(ok("https://authorize.music.apple.com/woa?a=1"));
        assert!(ok("https://idmsa.apple.com/appleauth/auth"));
        assert!(!ok("http://authorize.music.apple.com/"));
        assert!(!ok("https://authorize.music.apple.com.evil.com/"));
        assert!(!ok("https://music.apple.com/"));
    }
}
