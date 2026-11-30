import { commands, events, type PlayerCmd, type PlayingTrack } from "../bindings";
import { createMusicKitBridge, type MusicKitInstance } from "./musickit";

const AAC = 'audio/mp4; codecs="mp4a.40.2"';
const BASIC: MediaKeySystemConfiguration[] = [{ audioCapabilities: [{ contentType: AAC }] }];
const MUSICKIT: MediaKeySystemConfiguration[] = [
  {
    initDataTypes: ["keyids", "cenc"],
    distinctiveIdentifier: "optional",
    persistentState: "required",
    audioCapabilities: [{ contentType: AAC, robustness: "SW_SECURE_CRYPTO" }],
  },
];
const STATE_REFRESH_MS = 15_000;

async function supports(keySystem: string, config: MediaKeySystemConfiguration[]) {
  try {
    await navigator.requestMediaKeySystemAccess(keySystem, config);
    return true;
  } catch {
    return false;
  }
}

function errorText(e: unknown) {
  if (e && typeof e === "object") {
    const err = e as { errorCode?: string; message?: string; description?: string };
    return [err.errorCode, err.message ?? err.description].filter(Boolean).join(": ") || String(e);
  }
  return String(e);
}

function reportError(context: string, e: unknown) {
  commands.playerReport({ AppleError: { message: `${context}: ${errorText(e)}` } }).catch(() => {});
}

const signIn = document.getElementById("sign-in") as HTMLElement;
const signInButton = document.getElementById("sign-in-button") as HTMLButtonElement;
const cancelButton = document.getElementById("cancel-button") as HTMLButtonElement;
const status = document.getElementById("status") as HTMLElement;

let music: MusicKitInstance | null = null;

function trackState(): PlayingTrack | null {
  const item = music?.nowPlayingItem;
  if (!music || !item) return null;
  const queue = music.queue;
  return {
    title: item.title ?? item.attributes?.name ?? "",
    artist: item.artistName ?? item.attributes?.artistName ?? "",
    album: item.albumName ?? item.attributes?.albumName ?? "",
    playing: music.isPlaying,
    position_ms: Math.round((music.currentPlaybackTime ?? 0) * 1000),
    duration_ms: Math.round((music.currentPlaybackDuration ?? 0) * 1000),
    updated_at_ms: Date.now(),
    can_previous: true,
    can_next: queue ? queue.position < queue.length - 1 : false,
    can_play_pause: true,
  };
}

function reportState() {
  commands.playerReport({ AppleState: { track: trackState() } }).catch(() => {});
}

function appleFailed(e: unknown) {
  reportError("Apple Music setup", e);
  status.textContent = `Apple Music couldn't start (${errorText(e)}).`;
}

function showSignIn() {
  status.textContent = music ? "" : "Apple Music is still loading…";
  signInButton.disabled = !music;
  signIn.hidden = false;
  signInButton.focus();
}

async function authorize() {
  if (!music) return;
  signInButton.disabled = true;
  status.textContent = "Waiting for Apple's sign-in window…";
  try {
    if (music.isAuthorized) await music.unauthorize();
    const token = await music.authorize();
    if (!token) throw new Error("Apple returned no sign-in token");
    await commands.playerReport({ AppleAuthorized: { music_user_token: token } });
    signIn.hidden = true;
    status.textContent = "";
  } catch (e) {
    status.textContent = `Sign-in didn't finish (${errorText(e)}). You can try again.`;
    reportError("Apple Music sign-in", e);
  } finally {
    signInButton.disabled = false;
  }
}

async function handle(cmd: PlayerCmd) {
  if (cmd === "AppleSignIn") return showSignIn();
  if (!music) return;
  try {
    if (cmd === "AppleSignOut") await music.unauthorize();
    else if (cmd === "AppleToggle") await (music.isPlaying ? music.pause() : music.play());
    else if (cmd === "AppleNext") await music.skipToNextItem();
    else if (cmd === "ApplePrevious") await music.skipToPreviousItem();
    else if ("AppleQueue" in cmd) await music.setQueue({ songs: cmd.AppleQueue.ids, startPlaying: true });
  } catch (e) {
    reportError("Apple Music playback", e);
  }
  reportState();
}

async function startAppleMusic(developerToken: string, connected: boolean, signInRequested: boolean) {
  music = await createMusicKitBridge(developerToken);
  for (const name of ["playbackStateDidChange", "nowPlayingItemDidChange", "queueItemsDidChange"]) {
    music.addEventListener(name, reportState);
  }
  music.addEventListener("mediaPlaybackError", (e: unknown) => reportError("Apple Music playback", e));
  setInterval(() => music?.isPlaying && reportState(), STATE_REFRESH_MS);
  if (music.isAuthorized && !connected && !signInRequested) {
    await music.unauthorize();
  }
  await commands.playerReport({ AppleReady: { authorized: music.isAuthorized } });
  if (music.isAuthorized && connected && music.musicUserToken) {
    await commands.playerReport({ AppleAuthorized: { music_user_token: music.musicUserToken } });
  }
  signInButton.disabled = false;
  if (!signIn.hidden) status.textContent = "";
}

async function boot() {
  signInButton.addEventListener("click", authorize);
  cancelButton.addEventListener("click", () => {
    signIn.hidden = true;
    commands.playerReport("AppleSignInClosed").catch(() => {});
  });
  await events.playerCmd.listen((e) => handle(e.payload));
  reportState();

  const [widevine, playready, musickit_drm] = await Promise.all([
    supports("com.widevine.alpha", BASIC),
    supports("com.microsoft.playready.recommendation", BASIC),
    supports("com.widevine.alpha", MUSICKIT),
  ]);
  await commands.playerReport({ Booted: { secure_context: isSecureContext, widevine, playready, musickit_drm } });

  const apple = await commands.playerAppleBoot().catch((e) => {
    appleFailed(e);
    return null;
  });
  if (apple?.sign_in_requested) showSignIn();
  if (apple?.developer_token) {
    await startAppleMusic(apple.developer_token, apple.connected, apple.sign_in_requested).catch(appleFailed);
  }
}

boot();
