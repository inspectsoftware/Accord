import { createMemo, createSignal } from "solid-js";
import {
  commands,
  events,
  type AccountStatus_Serialize as AccountStatus,
  type AppleStatus_Serialize as AppleStatus,
  type PlayingTrack,
  type Snapshot,
} from "./bindings";

const EMPTY: Snapshot = { ids: [], titles: [], artists: [], albums: [], durations: [], liked: [], services: [] };

export const SERVICE_SPOTIFY = 1;
export const SERVICE_APPLE_MUSIC = 2;

export type GlassMode = "auto" | "on" | "off";
const GLASS_KEY = "accord.glass";

export function parseGlassMode(value: string | null): GlassMode {
  return value === "on" || value === "off" ? value : "auto";
}

export const [glassMode, setGlassModeSignal] = createSignal<GlassMode>(parseGlassMode(localStorage.getItem(GLASS_KEY)));

export function setGlassMode(mode: GlassMode) {
  localStorage.setItem(GLASS_KEY, mode);
  setGlassModeSignal(mode);
}

export const [snapshot, setSnapshot] = createSignal<Snapshot>(EMPTY);
export const [likedIds, setLikedIds] = createSignal<number[]>([]);
export const [account, setAccount] = createSignal<AccountStatus>();
export const [nowPlaying, setNowPlaying] = createSignal<PlayingTrack | null>(null);
export const [apple, setApple] = createSignal<AppleStatus>();
export const [appleNowPlaying, setAppleNowPlaying] = createSignal<PlayingTrack | null>(null);

export function indexById(ids: number[]) {
  const index = new Map<number, number>();
  ids.forEach((id, i) => index.set(id, i));
  return index;
}

export function toRows(ids: number[], index: Map<number, number>) {
  const rows: number[] = [];
  for (const id of ids) {
    const row = index.get(id);
    if (row !== undefined) rows.push(row);
  }
  return rows;
}

export function filterByService(rows: number[], services: number[], service: number) {
  return service === 0 ? rows : rows.filter((row) => (services[row] & service) !== 0);
}

export function serviceTags(mask: number) {
  const tags: string[] = [];
  if (mask & SERVICE_SPOTIFY) tags.push("Spotify");
  if (mask & SERVICE_APPLE_MUSIC) tags.push("Apple");
  return tags;
}

const rowIndex = createMemo(() => indexById(snapshot().ids));
export const rowsFor = (ids: number[]) => toRows(ids, rowIndex());

export async function loadLibrary() {
  const [snap, liked] = await Promise.all([commands.librarySnapshot(), commands.viewIds("Liked")]);
  setSnapshot(snap);
  setLikedIds(liked);
}

export async function refreshAccount() {
  setAccount(await commands.accountStatus());
}

export async function refreshApple() {
  setApple(await commands.appleStatus());
}

export async function watchAccount() {
  await events.accountChanged.listen(() => {
    refreshAccount().catch((e) => console.error("account status failed", e));
    refreshApple().catch((e) => console.error("Apple Music status failed", e));
  });
  await events.libraryChanged.listen(() => {
    loadLibrary().catch((e) => console.error("library load failed", e));
  });
  await events.appleNowPlaying.listen((e) => setAppleNowPlaying(e.payload));
}

export async function watchDesktopMedia() {
  await events.desktopNowPlaying.listen((e) => setNowPlaying(e.payload));
  setNowPlaying(await commands.desktopNowPlaying());
}

export function livePosition(track: PlayingTrack, nowMs: number) {
  const updatedAt = track.updated_at_ms ?? 0;
  if (!track.playing || updatedAt <= 0) return track.position_ms;
  return Math.min(track.duration_ms, track.position_ms + Math.max(0, nowMs - updatedAt));
}

export function doubleClickAction(services: number, appleConnected: boolean, freeMode: boolean) {
  if (appleConnected && services & SERVICE_APPLE_MUSIC) return "apple";
  if (freeMode && services & SERVICE_SPOTIFY) return "spotify";
  return null;
}

export function playbackSource(appleTrack: PlayingTrack | null, spotifyTrack: PlayingTrack | null, freeMode: boolean) {
  if (appleTrack && (appleTrack.playing || !freeMode || !spotifyTrack?.playing)) return "apple";
  return freeMode ? "spotify-app" : "idle";
}

export function latestOnly<T extends { seq: number }>() {
  let issued = 0;
  return {
    next: () => ++issued,
    isLatest: (result: T) => result.seq === issued,
  };
}

export function formatDuration(ms: number) {
  const s = Math.round(ms / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}
