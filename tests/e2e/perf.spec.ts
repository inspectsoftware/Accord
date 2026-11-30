import { expect, test } from "./fixtures";

const FRAME_MS = 1000 / 60;

async function withGlass(page: import("@playwright/test").Page) {
  await page.evaluate(() => localStorage.setItem("accord.glass", "on"));
  await page.reload();
  await page.locator(".track").first().waitFor();
}

function percentile(values: number[], p: number) {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * p))];
}

test("cold start shows the library in under a second", async ({ app }) => {
  await app.page.locator(".track").first().waitFor();
  const paintedAt = await app.page.evaluate(async () => {
    while (!performance.getEntriesByName("library-painted").length) await new Promise(requestAnimationFrame);
    return performance.timeOrigin + performance.getEntriesByName("library-painted")[0].startTime;
  });
  const coldStartMs = paintedAt - app.launchedAt;
  console.log(`cold start: ${Math.round(coldStartMs)} ms`);
  expect(coldStartMs).toBeLessThan(1000);
});

test("search answers within a frame on 50k tracks with glass on", async ({ app }) => {
  const { page } = app;
  await page.locator(".track").first().waitFor();
  await withGlass(page);
  await app.playerBooted();
  await page.goto(page.url().replace(/#.*$/, "") + "#/search");
  const input = page.getByLabel("Search your library");
  await input.waitFor();
  await page.waitForTimeout(300);
  const typeQueries = () =>
    input.evaluate(async (el: HTMLInputElement) => {
      const queries = ["b", "s", "l", "m", "be", "si", "lo", "mo", "bey", "sig", "lov", "mot", "beyo", "sigur", "love", "motley", "love n", "dawn", "beyonce", "zzzz"];
      const body = el.closest(".view")!.querySelector(".tracklist-body")!;
      const out: number[] = [];
      for (const q of queries) {
        const changed = new Promise<void>((resolve) => {
          const obs = new MutationObserver(() => {
            obs.disconnect();
            resolve();
          });
          obs.observe(body, { childList: true, subtree: true, characterData: true, attributes: true });
          setTimeout(() => {
            obs.disconnect();
            resolve();
          }, 500);
        });
        const start = performance.now();
        el.value = q;
        el.dispatchEvent(new InputEvent("input", { bubbles: true }));
        await changed;
        await new Promise(requestAnimationFrame);
        out.push(performance.now() - start);
      }
      return out;
    });
  const cold = await typeQueries();
  const warm = await typeQueries();
  const coldWorst = Math.max(...cold);
  const median = percentile(warm, 0.5);
  const p95 = percentile(warm, 0.95);
  console.log(`search: first pass worst ${coldWorst.toFixed(1)} ms; warm median ${median.toFixed(1)} ms, p95 ${p95.toFixed(1)} ms`);
  expect(coldWorst).toBeLessThan(50);
  expect(percentile(cold, 0.5)).toBeLessThan(16);
  expect(median).toBeLessThan(16);
  expect(p95).toBeLessThan(16);
});

test("library scrolls at 60 fps with glass on", async ({ app }) => {
  const { page } = app;
  await page.locator(".track").first().waitFor();
  await withGlass(page);
  const deltas = await page.locator(".view:not([hidden]) .tracklist-scroll").evaluate(async (el) => {
    const out: number[] = [];
    let last = performance.now();
    const end = last + 5000;
    while (last < end) {
      el.scrollTop += 96;
      const now = await new Promise<number>(requestAnimationFrame);
      out.push(now - last);
      last = now;
    }
    return out;
  });
  const slow = deltas.filter((d) => d > FRAME_MS * 1.5).length / deltas.length;
  console.log(`scroll: ${deltas.length} frames, ${(slow * 100).toFixed(1)}% over 1.5 frames`);
  expect(slow).toBeLessThan(0.05);
});
