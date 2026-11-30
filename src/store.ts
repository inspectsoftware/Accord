import { createMemo, createSignal } from "solid-js";
import { commands, type Snapshot } from "./bindings";

const EMPTY: Snapshot = { ids: [], titles: [], artists: [], albums: [], durations: [], liked: [] };

export const [snapshot, setSnapshot] = createSignal<Snapshot>(EMPTY);
export const [likedIds, setLikedIds] = createSignal<number[]>([]);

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

const rowIndex = createMemo(() => indexById(snapshot().ids));
export const rowsFor = (ids: number[]) => toRows(ids, rowIndex());

export async function loadLibrary() {
  const [snap, liked] = await Promise.all([commands.librarySnapshot(), commands.viewIds("Liked")]);
  setSnapshot(snap);
  setLikedIds(liked);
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
