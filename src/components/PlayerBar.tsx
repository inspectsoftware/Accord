import { createSignal, onCleanup, Show } from "solid-js";
import { commands, type DesktopTrack, type MediaAction } from "../bindings";
import { account, formatDuration, livePosition, nowPlaying } from "../store";
import { Icon } from "./Icon";

function Cover() {
  return (
    <div class="cover" aria-hidden="true">
      <svg width="28" height="28" viewBox="0 0 28 28" fill="none">
        <circle cx="14" cy="14" r="12" stroke="var(--line-strong)" />
        <circle cx="14" cy="14" r="7" stroke="var(--line-strong)" />
        <circle cx="14" cy="14" r="2" fill="var(--muted)" />
      </svg>
    </div>
  );
}

function control(action: MediaAction) {
  commands.desktopMediaControl(action).catch((e) => console.error("media control failed", e));
}

function openSpotify() {
  commands.openSpotifyApp().catch((e) => console.error("opening Spotify failed", e));
}

function SpotifyAppPlayer(props: { track: DesktopTrack | null }) {
  const [now, setNow] = createSignal(Date.now());
  const timer = setInterval(() => setNow(Date.now()), 500);
  onCleanup(() => clearInterval(timer));
  const position = () => (props.track ? livePosition(props.track, now()) : 0);
  const progress = () => (props.track?.duration_ms ? Math.min(100, (position() / props.track.duration_ms) * 100) : 0);

  return (
    <>
      <div class="player-track">
        <Cover />
        <Show
          when={props.track}
          fallback={
            <div class="track-main">
              <span class="track-title">Spotify app isn't playing</span>
              <span class="track-artist">Open Spotify and press play. Accord follows along here.</span>
            </div>
          }
        >
          {(t) => (
            <div class="track-main">
              <span class="track-title ellipsis">{t().title || "Spotify"}</span>
              <span class="track-artist ellipsis">{t().artist ? `${t().artist} · in the Spotify app` : "In the Spotify app"}</span>
            </div>
          )}
        </Show>
      </div>
      <div class="player-center">
        <div class="transport">
          <button
            type="button"
            class="icon-button"
            aria-label="Previous"
            disabled={!props.track?.can_previous}
            onClick={() => control("Previous")}
          >
            <Icon name="previous" size={20} />
          </button>
          <Show
            when={props.track}
            fallback={
              <button type="button" class="play-button" aria-label="Open the Spotify app" onClick={openSpotify}>
                <Icon name="external" size={20} />
              </button>
            }
          >
            {(t) => (
              <button
                type="button"
                class="play-button"
                aria-label={t().playing ? "Pause" : "Play"}
                disabled={!t().can_play_pause}
                onClick={() => control("TogglePlayPause")}
              >
                <Icon name={t().playing ? "pause" : "play"} size={20} />
              </button>
            )}
          </Show>
          <button type="button" class="icon-button" aria-label="Next" disabled={!props.track?.can_next} onClick={() => control("Next")}>
            <Icon name="next" size={20} />
          </button>
        </div>
        <div class="progress">
          <span>{formatDuration(position())}</span>
          <div class="bar">
            <div class="bar-fill" style={{ width: `${progress()}%` }} />
          </div>
          <span>{formatDuration(props.track?.duration_ms ?? 0)}</span>
        </div>
      </div>
      <div class="player-side">
        <span class="mode-badge">Free mode</span>
      </div>
    </>
  );
}

function IdlePlayer() {
  return (
    <>
      <div class="player-track">
        <Cover />
        <div class="track-main">
          <span class="track-title">Nothing playing</span>
          <span class="track-artist">Pick a song to start</span>
        </div>
      </div>
      <div class="player-center">
        <div class="transport">
          <button type="button" class="icon-button dim" aria-label="Shuffle" disabled>
            <Icon name="shuffle" size={18} />
          </button>
          <button type="button" class="icon-button" aria-label="Previous" disabled>
            <Icon name="previous" size={20} />
          </button>
          <button type="button" class="play-button" aria-label="Play" disabled>
            <Icon name="play" size={20} />
          </button>
          <button type="button" class="icon-button" aria-label="Next" disabled>
            <Icon name="next" size={20} />
          </button>
          <button type="button" class="icon-button dim" aria-label="Repeat" disabled>
            <Icon name="repeat" size={18} />
          </button>
        </div>
        <div class="progress">
          <span>0:00</span>
          <div class="bar" />
          <span>0:00</span>
        </div>
      </div>
      <div class="player-side">
        <button type="button" class="icon-button dim" aria-label="Queue" disabled>
          <Icon name="queue" size={18} />
        </button>
        <button type="button" class="icon-button dim" aria-label="Mini player" disabled>
          <Icon name="mini" size={18} />
        </button>
      </div>
    </>
  );
}

export function PlayerBar() {
  return (
    <footer class="player" aria-label="Player">
      <Show when={account()?.free_mode} fallback={<IdlePlayer />}>
        <SpotifyAppPlayer track={nowPlaying()} />
      </Show>
    </footer>
  );
}
