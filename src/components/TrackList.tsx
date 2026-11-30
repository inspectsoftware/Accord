import { For, Index } from "solid-js";
import { createVirtualizer } from "@tanstack/solid-virtual";
import { commands } from "../bindings";
import { account, apple, doubleClickAction, formatDuration, serviceTags, snapshot } from "../store";
import { Icon } from "./Icon";

function openInSpotify(trackId: number) {
  commands.openInSpotify(trackId).catch((e) => console.error("opening in Spotify failed", e));
}

function playWithApple(rows: number[], from: number) {
  const ids = rows.slice(from, from + 400).map((row) => snapshot().ids[row]);
  commands.applePlay(ids).catch((e) => console.error("Apple Music playback failed", e));
}

const ROW_HEIGHT = 44;

export function TrackList(props: { rows: number[]; label: string }) {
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
    <div class="tracklist" role="grid" aria-label={props.label} aria-rowcount={props.rows.length}>
      <div class="track-columns tracklist-head" role="row">
        <span role="columnheader">#</span>
        <span role="columnheader">Title</span>
        <span role="columnheader">Album</span>
        <span role="columnheader">Source</span>
        <span role="columnheader" class="duration">
          Time
        </span>
      </div>
      <div ref={scroller} class="tracklist-scroll">
        <div class="tracklist-body" style={{ height: `${virtualizer.getTotalSize()}px` }}>
          <Index each={virtualizer.getVirtualItems()}>
            {(item) => {
              const row = () => props.rows[item().index];
              return (
                <div
                  class="track track-columns"
                  role="row"
                  style={{ transform: `translateY(${item().start}px)` }}
                  onDblClick={() => {
                    const action = doubleClickAction(snapshot().services[row()] ?? 0, Boolean(apple()?.connected), Boolean(account()?.free_mode));
                    if (action === "apple") playWithApple(props.rows, item().index);
                    else if (action === "spotify") openInSpotify(snapshot().ids[row()]);
                  }}
                >
                  <span class="track-index" role="gridcell">
                    {item().index + 1}
                  </span>
                  <span class="track-main" role="gridcell">
                    <span class="track-title ellipsis">{snapshot().titles[row()]}</span>
                    <span class="track-artist ellipsis">{snapshot().artists[row()]}</span>
                  </span>
                  <span class="album ellipsis" role="gridcell">
                    {snapshot().albums[row()]}
                  </span>
                  <span class="tags" role="gridcell">
                    <For each={serviceTags(snapshot().services[row()] ?? 0)}>
                      {(tag) =>
                        tag === "Spotify" ? (
                          <button
                            type="button"
                            class="tag tag-button"
                            aria-label={`Open ${snapshot().titles[row()]} in Spotify`}
                            title="Open in Spotify"
                            onClick={() => openInSpotify(snapshot().ids[row()])}
                            onDblClick={(e) => e.stopPropagation()}
                          >
                            Spotify
                            <Icon name="external" size={11} />
                          </button>
                        ) : apple()?.connected ? (
                          <button
                            type="button"
                            class="tag tag-button"
                            aria-label={`Play ${snapshot().titles[row()]} with Apple Music`}
                            title="Play with Apple Music"
                            onClick={() => playWithApple(props.rows, item().index)}
                            onDblClick={(e) => e.stopPropagation()}
                          >
                            Apple
                            <Icon name="play" size={10} />
                          </button>
                        ) : (
                          <span class="tag">{tag}</span>
                        )
                      }
                    </For>
                  </span>
                  <span class="duration" role="gridcell">
                    {formatDuration(snapshot().durations[row()] ?? 0)}
                  </span>
                </div>
              );
            }}
          </Index>
        </div>
      </div>
    </div>
  );
}
