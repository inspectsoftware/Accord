import { createMemo, createSignal, For, Show } from "solid-js";
import { TrackList } from "../components/TrackList";
import { SERVICE_APPLE_MUSIC, SERVICE_SPOTIFY, filterByService, likedIds, rowsFor, snapshot } from "../store";

const FILTERS = [
  { label: "All", service: 0 },
  { label: "Spotify", service: SERVICE_SPOTIFY },
  { label: "Apple Music", service: SERVICE_APPLE_MUSIC },
];

export function Library() {
  const [service, setService] = createSignal(0);
  const liked = createMemo(() => rowsFor(likedIds()));
  const rows = createMemo(() => filterByService(liked(), snapshot().services, service()));
  return (
    <>
      <header class="view-header">
        <div class="view-title">
          <span class="eyebrow">Library</span>
          <h1>Liked songs</h1>
          <span class="subtitle">{liked().length.toLocaleString()} tracks</span>
        </div>
        <div class="chips" role="group" aria-label="Filter by source">
          <For each={FILTERS}>
            {(f) => (
              <button type="button" class="chip" aria-pressed={service() === f.service} onClick={() => setService(f.service)}>
                {f.label}
              </button>
            )}
          </For>
        </div>
      </header>
      <Show when={rows().length === 0}>
        <p class="empty">
          {liked().length === 0 ? "Your liked songs appear here once a service is connected." : "No liked songs from this source yet."}
        </p>
      </Show>
      <TrackList rows={rows()} label="Liked songs" />
    </>
  );
}
