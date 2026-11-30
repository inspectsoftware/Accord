import { createSignal, Show } from "solid-js";
import { commands } from "../bindings";
import { apple, refreshApple } from "../store";

export function AppleMusicSettings() {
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
      await refreshApple().catch(() => {});
      setBusy(false);
    }
  }

  const lastSync = () => {
    const at = apple()?.last_sync;
    return at ? new Date(at).toLocaleString() : "never";
  };

  const accessExpired = () => {
    const at = apple()?.access_expires_at;
    return at !== null && at !== undefined && at <= Date.now();
  };

  return (
    <section class="panel" aria-labelledby="apple-heading">
      <h2 id="apple-heading">Apple Music</h2>
      <Show when={apple()} fallback={<p class="muted">Checking…</p>}>
        {(a) => (
          <Show
            when={a().available}
            fallback={
              <>
                <p class="muted">
                  {accessExpired()
                    ? "This version of Accord can no longer reach Apple Music. Update Accord to keep using it."
                    : "This build of Accord doesn't include Apple Music. Official releases do."}
                </p>
                <Show when={a().track_count > 0}>
                  <div class="actions">
                    <button class="button" disabled={busy()} onClick={() => run(commands.appleDisconnect)}>
                      Disconnect and remove Apple songs
                    </button>
                  </div>
                </Show>
              </>
            }
          >
            <Show
              when={a().connected}
              fallback={
                <>
                  <p class="muted">
                    Sign in with the Apple Account that has your Apple Music subscription. Apple opens its own sign-in window;
                    Accord never sees your password.
                  </p>
                  <div class="actions">
                    <button class="button primary" disabled={busy()} onClick={() => run(commands.appleConnect)}>
                      Connect Apple Music
                    </button>
                  </div>
                </>
              }
            >
              <p>
                Connected{" "}
                <span class="muted">
                  · {a().track_count.toLocaleString()} songs · last sync {a().syncing ? "running now" : lastSync()}
                </span>
              </p>
              <div class="actions">
                <button class="button" disabled={busy() || a().syncing} onClick={() => run(commands.appleSyncNow)}>
                  {a().syncing ? "Syncing…" : "Sync now"}
                </button>
                <button class="button" disabled={busy()} onClick={() => run(commands.appleDisconnect)}>
                  Disconnect
                </button>
              </div>
            </Show>
          </Show>
        )}
      </Show>
      <Show when={apple()?.problem}>
        {(problem) => (
          <p class="warning" role="status">
            {problem()}
          </p>
        )}
      </Show>
      <Show when={error()}>
        <p class="error" role="alert">
          {error()}
        </p>
      </Show>
    </section>
  );
}
