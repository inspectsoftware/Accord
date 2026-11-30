import { Index } from "solid-js";
import { createVirtualizer } from "@tanstack/solid-virtual";
import { formatDuration, snapshot } from "../store";

const ROW_HEIGHT = 32;

export function TrackList(props: { rows: number[] }) {
  let scroller!: HTMLDivElement;
  const virtualizer = createVirtualizer({
    get count() {
      return props.rows.length;
    },
    getScrollElement: () => scroller,
    estimateSize: () => ROW_HEIGHT,
    overscan: 10,
  });

  return (
    <div ref={scroller} class="tracklist" role="grid" aria-rowcount={props.rows.length}>
      <div class="tracklist-body" style={{ height: `${virtualizer.getTotalSize()}px` }}>
        <Index each={virtualizer.getVirtualItems()}>
          {(item) => {
            const row = () => props.rows[item().index];
            return (
              <div class="track" role="row" style={{ transform: `translateY(${item().start}px)` }}>
                <span class="title">{snapshot().titles[row()]}</span>
                <span class="artist">{snapshot().artists[row()]}</span>
                <span class="album">{snapshot().albums[row()]}</span>
                <span class="duration">{formatDuration(snapshot().durations[row()] ?? 0)}</span>
              </div>
            );
          }}
        </Index>
      </div>
    </div>
  );
}
