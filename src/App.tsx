import { For, Show, type Component, type ParentProps } from "solid-js";
import { A, HashRouter, Route, useLocation } from "@solidjs/router";
import { Icon, Rings, type IconName } from "./components/Icon";
import { PlayerBar } from "./components/PlayerBar";
import { account, apple, glassMode } from "./store";
import { Library } from "./views/Library";
import { Search } from "./views/Search";
import { Settings } from "./views/Settings";

const VIEWS: { path: string; label: string; icon: IconName; view: Component; inNav: boolean }[] = [
  { path: "/", label: "Liked songs", icon: "heart", view: Library, inNav: true },
  { path: "/search", label: "Search", icon: "search", view: Search, inNav: false },
  { path: "/settings", label: "Settings", icon: "gear", view: Settings, inNav: true },
];

function SpotifyState() {
  return (
    <Show when={account()} fallback={<span class="source-state">…</span>}>
      {(a) => (
        <Show
          when={a().configured && a().logged_in}
          fallback={
            <A href="/settings" class="source-state">
              {a().configured ? "Log in" : "Set up"}
            </A>
          }
        >
          <span class="source-state">connected</span>
        </Show>
      )}
    </Show>
  );
}

function Layout(_: ParentProps) {
  const location = useLocation();
  const spotifyOn = () => Boolean(account()?.logged_in);
  return (
    <div class="app" data-glass={glassMode()}>
      <div class="backdrop" aria-hidden="true" />
      <nav class="sidebar" aria-label="Accord">
        <div class="brand">
          <Rings size={28} />
          Accord
        </div>
        <A href="/search" class="search-button">
          <Icon name="search" size={14} />
          Search
        </A>
        <div class="nav">
          <For each={VIEWS.filter((v) => v.inNav)}>
            {(v) => (
              <A href={v.path} end>
                <Icon name={v.icon} />
                {v.label}
              </A>
            )}
          </For>
        </div>
        <div class="sources">
          <span class="eyebrow">Sources</span>
          <div class="source" data-on={spotifyOn() || undefined}>
            <span class="source-dot" />
            Spotify
            <SpotifyState />
          </div>
          <div class="source" data-on={apple()?.connected || undefined}>
            <span class="source-dot" />
            Apple Music
            <Show
              when={apple()?.connected}
              fallback={
                <Show when={apple()?.available} fallback={<span class="source-state">unavailable</span>}>
                  <A href="/settings" class="source-state">
                    Connect
                  </A>
                </Show>
              }
            >
              <span class="source-state">{apple()?.syncing ? "syncing" : "connected"}</span>
            </Show>
          </div>
        </div>
      </nav>
      <main>
        <For each={VIEWS}>
          {(v) => (
            <section class="view" hidden={location.pathname !== v.path}>
              <v.view />
            </section>
          )}
        </For>
      </main>
      <PlayerBar />
    </div>
  );
}

export default function App() {
  return (
    <HashRouter root={Layout}>
      <For each={VIEWS}>{(v) => <Route path={v.path} component={() => null} />}</For>
    </HashRouter>
  );
}
