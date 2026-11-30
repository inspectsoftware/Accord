import { test as base, chromium, type Browser, type Page } from "@playwright/test";
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { APP_EXE, SEEDED_DB } from "./paths";

const CDP_PORT = 9222;

async function connect(deadline: number): Promise<Browser> {
  for (;;) {
    try {
      return await chromium.connectOverCDP(`http://127.0.0.1:${CDP_PORT}`);
    } catch (e) {
      if (Date.now() > deadline) throw e;
      await new Promise((r) => setTimeout(r, 100));
    }
  }
}

async function mainPage(browser: Browser, deadline: number): Promise<Page> {
  for (;;) {
    const page = browser
      .contexts()
      .flatMap((c) => c.pages())
      .find((p) => p.url().includes("tauri.localhost") && !p.url().includes("player.html"));
    if (page) return page;
    if (Date.now() > deadline) throw new Error("main window never appeared");
    await new Promise((r) => setTimeout(r, 100));
  }
}

async function playerBooted(browser: Browser, deadline: number) {
  for (;;) {
    const player = browser
      .contexts()
      .flatMap((c) => c.pages())
      .find((p) => p.url().includes("player.html"));
    if (player) {
      await player.waitForLoadState("load");
      return;
    }
    if (Date.now() > deadline) throw new Error("player window never appeared");
    await new Promise((r) => setTimeout(r, 100));
  }
}

export const test = base.extend<{ app: { page: Page; launchedAt: number; playerBooted: () => Promise<void> } }>({
  app: async ({}, use) => {
    const userData = mkdtempSync(join(tmpdir(), "accord-webview2-"));
    const launchedAt = Date.now();
    const proc = spawn(APP_EXE, [], {
      env: {
        ...process.env,
        ACCORD_DB: SEEDED_DB,
        WEBVIEW2_USER_DATA_FOLDER: userData,
        WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${CDP_PORT}`,
      },
      stdio: "ignore",
    });
    const deadline = Date.now() + 20_000;
    const browser = await connect(deadline);
    try {
      await use({
        page: await mainPage(browser, deadline),
        launchedAt,
        playerBooted: () => playerBooted(browser, deadline),
      });
    } finally {
      await browser.close().catch(() => {});
      execFileSync("taskkill", ["/T", "/F", "/PID", String(proc.pid)], { stdio: "ignore" });
      rmSync(userData, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    }
  },
});

export { expect } from "@playwright/test";
