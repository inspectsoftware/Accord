import { createMemo, createSignal, Show } from "solid-js";
import { commands, type SearchResult } from "../bindings";
import { TrackList } from "../components/TrackList";
import { latestOnly, rowsFor } from "../store";

export function Search() {
  const [ids, setIds] = createSignal<number[]>([]);
  const [query, setQuery] = createSignal("");
  const seq = latestOnly<SearchResult>();
  const rows = createMemo(() => rowsFor(ids()));

  async function onInput(q: string) {
    setQuery(q);
    const result = await commands.search(q, seq.next());
    if (seq.isLatest(result)) setIds(result.ids);
  }

  return (
    <>
      <header class="view-header">
        <input
          class="search-input"
          type="search"
          placeholder="Search your library"
          aria-label="Search your library"
          autofocus
          value={query()}
          onInput={(e) => onInput(e.currentTarget.value)}
        />
      </header>
      <Show when={query() && ids().length === 0}>
        <p class="empty">No matches in your library.</p>
      </Show>
      <TrackList rows={rows()} />
    </>
  );
}
