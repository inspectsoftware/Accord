import { resolve } from "node:path";

export const TRACK_COUNT = 50_000;
export const SEEDED_DB = resolve("test-results-cache", `seed-${TRACK_COUNT}.db`);
export const APP_EXE = process.env.ACCORD_EXE ?? resolve("src-tauri/target/release/accord.exe");
