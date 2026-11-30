# Accord

A unified desktop music client: Tauri 2, a Rust core, a SolidJS UI and the official service SDKs in a hidden player window. Windows first. Personal, non-commercial use only while Spotify is integrated (Spotify Developer Policy III.05, dev-mode cap of 5 users).

## Develop

```powershell
pnpm install
pnpm tauri dev
```

Phase 0 gates are judged on built apps, not the dev server:

```powershell
pnpm tauri build --debug --no-bundle
```

## Test

```powershell
pnpm typecheck
pnpm test
cd src-tauri; cargo test
```

Search benchmark on 50,000 synthetic tracks:

```powershell
cd src-tauri; cargo test --release bench -- --ignored --nocapture
```

Performance budgets (cold start, search, scroll) against the release build. The first run seeds `test-results-cache/seed-50000.db`:

```powershell
pnpm tauri build --no-bundle
pnpm e2e
```

Use a synthetic library in the app: `cargo run --release --example seed -- <path.db> 50000`, then start Accord with `ACCORD_DB=<path.db>`.

## Windows installer

Needs [Inno Setup](https://jrsoftware.org/isinfo.php) 6.3 or newer. Build the app with your Client ID set, then compile the script; the installer lands in `dist-installer/`:

```powershell
pnpm tauri build --no-bundle
& "$env:LOCALAPPDATA\Programs\Inno Setup 7\ISCC.exe" installer\accord.iss
```

The installer is per-user (no admin prompt), adds Start menu and optional desktop shortcuts, and points to Microsoft's WebView2 download if the runtime is missing.

## Spotify setup (once)

1. At https://developer.spotify.com/dashboard, signed in with a Premium account, create an app named `Accord`.
2. Redirect URI: exactly `http://127.0.0.1/callback` (no port; `localhost` is rejected). Tick Web API and Web Playback SDK.
3. Under User Management, add your Spotify account email (up to 5 users in total).
4. Run `setx ACCORD_SPOTIFY_CLIENT_ID <client id>`, open a new terminal and rebuild.

## Apple Music setup (later)

Needs a paid Apple Developer Program membership: create a Media ID with MusicKit and a Media Services key, and keep the `.p8` outside the repository, for example in `%APPDATA%\app.accord.desktop\keys\`.
