import { createSignal, Show } from "solid-js";
import { commands } from "../bindings";
import { account, glassMode, refreshAccount, setAccount, setGlassMode, type GlassMode } from "../store";
import { AppleMusicSettings } from "./AppleMusicSettings";

const PRODUCT_LABEL: Record<string, string> = { premium: "Premium", free: "Free", open: "Free" };

export function Settings() {
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal("");

  async function run(action: () => Promise<unknown>) {
    setBusy(true);
    setError("");
    try {
      await action();
    } catch (e) {
      setError(String(e));
    } finally {
      await refreshAccount().catch(() => {});
      setBusy(false);
    }
  }

  async function setFreeMode(enabled: boolean | null, input?: HTMLInputElement) {
    setError("");
    try {
      setAccount(await commands.setFreeMode(enabled));
    } catch (e) {
      setError(String(e));
      await refreshAccount().catch(() => {});
    }
    if (input) input.checked = account()?.free_mode ?? false;
  }

  return (
    <>
      <header class="view-header">
        <div class="view-title">
          <span class="eyebrow">Accord</span>
          <h1>Settings</h1>
        </div>
      </header>
      <section class="panel" aria-labelledby="spotify-heading">
        <h2 id="spotify-heading">Spotify</h2>
        <Show when={account()} fallback={<p class="muted">Checking…</p>}>
          {(s) => (
            <Show
              when={s().configured}
              fallback={
                <p class="muted">
                  No Spotify Client ID found. Set <code>ACCORD_SPOTIFY_CLIENT_ID</code> and restart Accord.
                </p>
              }
            >
              <Show
                when={s().logged_in}
                fallback={
                  <>
                    <p class="muted">Log in with your Spotify account. Your browser opens to finish.</p>
                    <button class="button primary" disabled={busy()} onClick={() => run(commands.spotifyLogin)}>
                      {busy() ? "Waiting for the browser…" : "Log in to Spotify"}
                    </button>
                  </>
                }
              >
                <p>
                  Logged in as <strong>{s().display_name ?? "your account"}</strong>
                  <span class="muted"> · {PRODUCT_LABEL[s().product ?? ""] ?? "plan not reported by Spotify"}</span>
                </p>
                <Show when={s().api_problem}>
                  {(problem) => (
                    <p class="warning" role="status">
                      Spotify is refusing Accord's requests: {problem()}
                    </p>
                  )}
                </Show>
                <Show when={s().relogin_due}>
                  <p class="warning">Spotify ends logins after six months. Log out and in again to keep playing.</p>
                </Show>
                <button class="button" disabled={busy()} onClick={() => run(commands.spotifyLogout)}>
                  Log out
                </button>
              </Show>
            </Show>
          )}
        </Show>
        <Show when={error()}>
          <p class="error" role="alert">
            {error()}
          </p>
        </Show>
      </section>
      <section class="panel" aria-labelledby="appearance-heading">
        <h2 id="appearance-heading">Appearance</h2>
        <fieldset class="choices">
          <legend class="muted">Glass effects</legend>
          {(
            [
              ["auto", "Follow Windows (Transparency effects)"],
              ["on", "On"],
              ["off", "Off: solid panels"],
            ] as [GlassMode, string][]
          ).map(([mode, label]) => (
            <label>
              <input type="radio" name="glass" checked={glassMode() === mode} onChange={() => setGlassMode(mode)} />
              {label}
            </label>
          ))}
        </fieldset>
      </section>
      <AppleMusicSettings />
      <section class="panel" aria-labelledby="free-heading">
        <h2 id="free-heading">Spotify Free</h2>
        <p class="muted">
          Spotify only lets apps like Accord play music for Premium accounts. In Free mode, Play opens the song in the Spotify
          app, and Accord shows and controls what that app is playing. Ads and skip limits are Spotify's own.
        </p>
        <Show when={account()}>
          {(s) => (
            <>
              <label class="switch">
                <input type="checkbox" checked={s().free_mode} onChange={(e) => setFreeMode(e.currentTarget.checked, e.currentTarget)} />
                <span>
                  Use Free mode
                  <span class="muted">
                    {" "}
                    · {s().free_mode_manual === null ? "set automatically from your Spotify plan" : "set by you"}
                  </span>
                </span>
              </label>
              <Show when={s().free_mode_manual !== null}>
                <button type="button" class="link-button" onClick={() => setFreeMode(null)}>
                  Decide from my Spotify plan instead
                </button>
              </Show>
            </>
          )}
        </Show>
      </section>
    </>
  );
}
