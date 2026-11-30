import { createSignal, Show } from "solid-js";
import { commands } from "../bindings";
import { apple, refreshApple, setApple } from "../store";

export function AppleMusicSettings() {
  const [teamId, setTeamId] = createSignal("");
  const [keyId, setKeyId] = createSignal("");
  const [privateKey, setPrivateKey] = createSignal("");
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

  async function saveKey(e: SubmitEvent) {
    e.preventDefault();
    await run(async () => {
      setApple(await commands.appleSaveKey(teamId(), keyId(), privateKey()));
      setPrivateKey("");
    });
  }

  const lastSync = () => {
    const at = apple()?.last_sync;
    return at ? new Date(at).toLocaleString() : "never";
  };

  return (
    <section class="panel" aria-labelledby="apple-heading">
      <h2 id="apple-heading">Apple Music</h2>
      <Show when={apple()} fallback={<p class="muted">Checking…</p>}>
        {(a) => (
          <Show
            when={a().key_saved}
            fallback={
              <form class="form" onSubmit={saveKey}>
                <p class="muted">
                  Apple only lets apps use Apple Music with a MusicKit key from a paid Apple Developer account. Create one by
                  following "Apple Music setup" in Accord's README on GitHub, then add it here. The key is stored in Windows
                  Credential Manager.
                </p>
                <label class="field">
                  <span>Team ID</span>
                  <input value={teamId()} onInput={(e) => setTeamId(e.currentTarget.value)} maxLength={10} autocomplete="off" spellcheck={false} required />
                </label>
                <label class="field">
                  <span>Key ID</span>
                  <input value={keyId()} onInput={(e) => setKeyId(e.currentTarget.value)} maxLength={10} autocomplete="off" spellcheck={false} required />
                </label>
                <label class="field">
                  <span>Contents of your .p8 key file</span>
                  <textarea
                    rows={5}
                    value={privateKey()}
                    onInput={(e) => setPrivateKey(e.currentTarget.value)}
                    placeholder={"-----BEGIN PRIVATE KEY-----\n…\n-----END PRIVATE KEY-----"}
                    spellcheck={false}
                    required
                  />
                </label>
                <div class="actions">
                  <button class="button primary" type="submit" disabled={busy()}>
                    Save key
                  </button>
                </div>
              </form>
            }
          >
            <p>
              MusicKit key saved <span class="muted">· Team {a().team_id} · Key {a().key_id}</span>
            </p>
            <Show
              when={a().connected}
              fallback={
                <>
                  <p class="muted">Sign in with the Apple Account that has your Apple Music subscription.</p>
                  <div class="actions">
                    <button class="button primary" disabled={busy()} onClick={() => run(commands.appleConnect)}>
                      Connect Apple Music
                    </button>
                    <button class="button" disabled={busy()} onClick={() => run(commands.appleForgetKey)}>
                      Remove key
                    </button>
                  </div>
                </>
              }
            >
              <p>
                Connected <span class="muted">· {a().track_count.toLocaleString()} songs · last sync {a().syncing ? "running now" : lastSync()}</span>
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
