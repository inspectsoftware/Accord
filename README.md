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

## Apple Music

Users only need an Apple Music subscription: Settings → Apple Music → Connect Apple Music, then sign in with their Apple Account in Apple's own window. Accord syncs the library; double-click a song, or press its Apple tag, to play it.

### For maintainers: Apple Music access in builds

Apple Music needs a developer token that belongs to the app, signed with a MusicKit key from a paid [Apple Developer Program](https://developer.apple.com/programs/enroll/) membership (USD 99/year, one per project, not per user). A token lasts at most 182 days, so publish a build at least that often.

1. Note your Team ID (Account → Membership).
2. Certificates, Identifiers & Profiles → Identifiers → + → Media IDs: description `Accord`, enable MusicKit.
3. Keys → +: enable Media Services, link it to that Media ID, download the `.p8` (only once) and note the Key ID. Keep it outside the repository.
4. Before each release build, mint a token and build with it:

```powershell
$env:ACCORD_APPLE_DEVELOPER_TOKEN = cargo run --quiet --manifest-path src-tauri/Cargo.toml --example mint_apple_token -- <TEAM_ID> <KEY_ID> <path-to-AuthKey.p8>
if (-not $env:ACCORD_APPLE_DEVELOPER_TOKEN) { throw 'minting the Apple Music token failed' }
pnpm tauri build --no-bundle
```

Builds without a token show Apple Music as unavailable. Never commit the `.p8`. Known Apple issue: MusicKit sign-in in Chrome and Edge on Windows can fail with `AUTHORIZATION_ERROR` after Allow (Apple feedback FB25267497); if it happens, Accord shows the error in Settings.
