import { createMemo } from "solid-js";
import { TrackList } from "../components/TrackList";
import { likedIds, rowsFor } from "../store";

export function Library() {
  const rows = createMemo(() => rowsFor(likedIds()));
  return (
    <>
      <header class="view-header">
        <h1>Liked songs</h1>
        <span class="count">{rows().length.toLocaleString()} tracks</span>
      </header>
      <TrackList rows={rows()} />
    </>
  );
}
