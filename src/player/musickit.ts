const MUSICKIT_URL = "https://js-cdn.music.apple.com/musickit/v3/musickit.js";
const LOAD_TIMEOUT_MS = 20_000;

export interface MusicKitItem {
  title?: string;
  artistName?: string;
  albumName?: string;
  attributes?: { name?: string; artistName?: string; albumName?: string };
}

export interface MusicKitInstance {
  isAuthorized: boolean;
  isPlaying: boolean;
  musicUserToken?: string;
  nowPlayingItem?: MusicKitItem;
  currentPlaybackTime?: number;
  currentPlaybackDuration?: number;
  queue?: { position: number; length: number };
  authorize(): Promise<string>;
  unauthorize(): Promise<void>;
  setQueue(options: { songs: string[]; startPlaying: boolean }): Promise<unknown>;
  play(): Promise<void>;
  pause(): Promise<void>;
  skipToNextItem(): Promise<void>;
  skipToPreviousItem(): Promise<void>;
  addEventListener(name: string, handler: (event: unknown) => void): void;
}

interface MusicKitGlobal {
  configure(options: { developerToken: string; app: { name: string; build: string } }): Promise<MusicKitInstance>;
  getInstance(): MusicKitInstance;
}

declare global {
  interface Window {
    MusicKit?: MusicKitGlobal;
  }
}

function loadScript(): Promise<MusicKitGlobal> {
  if (window.MusicKit) return Promise.resolve(window.MusicKit);
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error("MusicKit did not load in time")), LOAD_TIMEOUT_MS);
    document.addEventListener(
      "musickitloaded",
      () => {
        clearTimeout(timer);
        if (window.MusicKit) resolve(window.MusicKit);
        else reject(new Error("MusicKit loaded without its global"));
      },
      { once: true },
    );
    const script = document.createElement("script");
    script.src = MUSICKIT_URL;
    script.async = true;
    script.onerror = () => {
      clearTimeout(timer);
      reject(new Error("could not download MusicKit from Apple"));
    };
    document.head.appendChild(script);
  });
}

export async function createMusicKitBridge(developerToken: string): Promise<MusicKitInstance> {
  const MusicKit = await loadScript();
  await MusicKit.configure({ developerToken, app: { name: "Accord", build: "0.1.0" } });
  return MusicKit.getInstance();
}
