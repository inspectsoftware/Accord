import { createSignal, Match, onCleanup, Show, Switch } from "solid-js";
import { commands, type MediaAction, type PlayingTrack } from "../bindings";
import { account, apple, appleNowPlaying, formatDuration, livePosition, nowPlaying, playbackSource } from "../store";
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

function logFailure(what: string) {
  return (e: unknown) => console.error(`${what} failed`, e);
}

type RemoteProps = {
  track: PlayingTrack | null;
  where: string;
  badge: string;
  onAction: (action: MediaAction) => void;
  emptyTitle: string;
  emptyHint: string;
  onEmptyPlay?: () => void;
};

function RemotePlayer(props: RemoteProps) {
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
              <span class="track-title">{props.emptyTitle}</span>
              <span class="track-artist">{props.emptyHint}</span>
            </div>
          }
        >
          {(t) => (
            <div class="track-main">
              <span class="track-title ellipsis">{t().title || props.badge}</span>
              <span class="track-artist ellipsis">{t().artist ? `${t().artist} · ${props.where}` : props.where}</span>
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
            onClick={() => props.onAction("Previous")}
          >
            <Icon name="previous" size={20} />
          </button>
          <Show
            when={props.track}
            fallback={
              <button type="button" class="play-button" aria-label={props.emptyTitle} disabled={!props.onEmptyPlay} onClick={() => props.onEmptyPlay?.()}>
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
                onClick={() => props.onAction("TogglePlayPause")}
              >
                <Icon name={t().playing ? "pause" : "play"} size={20} />
              </button>
            )}
          </Show>
          <button
            type="button"
            class="icon-button"
            aria-label="Next"
            disabled={!props.track?.can_next}
            onClick={() => props.onAction("Next")}
          >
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
        <span class="mode-badge">{props.badge}</span>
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
  const appleTrack = () => (apple()?.connected ? appleNowPlaying() : null);
  const source = () => playbackSource(appleTrack(), nowPlaying(), Boolean(account()?.free_mode));
  return (
    <footer class="player" aria-label="Player">
      <Switch fallback={<IdlePlayer />}>
        <Match when={source() === "apple"}>
          <RemotePlayer
            track={appleTrack()}
            where="Apple Music"
            badge="Apple Music"
            onAction={(a) => commands.appleControl(a).catch(logFailure("Apple Music control"))}
            emptyTitle="Nothing playing"
            emptyHint="Pick a song to start"
          />
        </Match>
        <Match when={source() === "spotify-app"}>
          <RemotePlayer
            track={nowPlaying()}
            where="in the Spotify app"
            badge="Free mode"
            onAction={(a) => commands.desktopMediaControl(a).catch(logFailure("media control"))}
            emptyTitle="Spotify app isn't playing"
            emptyHint="Open Spotify and press play. Accord follows along here."
            onEmptyPlay={() => commands.openSpotifyApp().catch(logFailure("opening Spotify"))}
          />
        </Match>
      </Switch>
    </footer>
  );
}
