import { For, type ParentProps } from "solid-js";
import { A, HashRouter, Route, useLocation } from "@solidjs/router";
import { Library } from "./views/Library";
import { Search } from "./views/Search";

const VIEWS = [
  { path: "/", label: "Library", view: Library },
  { path: "/search", label: "Search", view: Search },
];

function Layout(_: ParentProps) {
  const location = useLocation();
  return (
    <div class="app">
      <nav class="sidebar" aria-label="Views">
        <div class="brand">Accord</div>
        <For each={VIEWS}>
          {(v) => (
            <A href={v.path} end>
              {v.label}
            </A>
          )}
        </For>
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
