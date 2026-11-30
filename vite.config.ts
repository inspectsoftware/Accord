import { defineConfig } from "vitest/config";
import solid from "vite-plugin-solid";

const MAIN_CSP = [
  "default-src 'self'",
  "script-src 'self'",
  "style-src 'self' 'unsafe-inline'",
  "img-src 'self' data: https://cover.localhost",
  "connect-src ipc: http://ipc.localhost https://ipc.localhost",
  "frame-src 'none'",
  "object-src 'none'",
].join("; ");

export default defineConfig({
  plugins: [
    solid(),
    {
      name: "main-window-csp",
      apply: "build",
      transformIndexHtml: {
        order: "pre",
        handler: (html, ctx) =>
          ctx.path.endsWith("/index.html")
            ? html.replace("<head>", `<head>\n    <meta http-equiv="Content-Security-Policy" content="${MAIN_CSP}" />`)
            : html,
      },
    },
  ],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: {
    target: "chrome120",
    rolldownOptions: { input: { main: "index.html", player: "player.html" } },
  },
  test: { environment: "jsdom", include: ["src/**/*.test.ts"] },
});
