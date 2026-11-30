import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync } from "node:fs";
import { dirname } from "node:path";
import { SEEDED_DB, TRACK_COUNT } from "./paths";

export default function globalSetup() {
  if (existsSync(SEEDED_DB)) return;
  mkdirSync(dirname(SEEDED_DB), { recursive: true });
  execFileSync("cargo", ["run", "--release", "--example", "seed", "--", SEEDED_DB, String(TRACK_COUNT)], {
    cwd: "src-tauri",
    stdio: "inherit",
  });
}
