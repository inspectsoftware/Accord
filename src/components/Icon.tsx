import type { JSX } from "solid-js";

const STROKE: Record<string, () => JSX.Element> = {
  search: () => (
    <>
      <circle cx="11" cy="11" r="7" />
      <path d="m20 20-3.5-3.5" />
    </>
  ),
  heart: () => <path d="M20.8 4.6a5.5 5.5 0 0 0-7.8 0L12 5.7l-1-1.1a5.5 5.5 0 0 0-7.8 7.8l1 1.1L12 21l7.8-7.5 1-1.1a5.5 5.5 0 0 0 0-7.8z" />,
  gear: () => (
    <>
      <circle cx="12" cy="12" r="3" />
      <path d="M12 2v3M12 19v3M4.2 4.2l2.1 2.1M17.7 17.7l2.1 2.1M2 12h3M19 12h3M4.2 19.8l2.1-2.1M17.7 6.3l2.1-2.1" />
    </>
  ),
  shuffle: () => <path d="M16 3h5v5M4 20 21 3M21 16v5h-5M15 15l6 6M4 4l5 5" />,
  repeat: () => <path d="M17 2l4 4-4 4M3 11V9a3 3 0 0 1 3-3h15M7 22l-4-4 4-4M21 13v2a3 3 0 0 1-3 3H3" />,
  queue: () => <path d="M4 6h16M4 12h16M4 18h10" />,
  mini: () => (
    <>
      <rect x="3" y="4" width="18" height="16" rx="2" />
      <rect x="12" y="12" width="7" height="6" rx="1" />
    </>
  ),
  external: () => <path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5" />,
  volume: () => <path d="M11 5 6 9H3v6h3l5 4zM15.5 8.5a5 5 0 0 1 0 7" />,
};

const FILL: Record<string, () => JSX.Element> = {
  play: () => <path d="M8 5v14l11-7z" />,
  pause: () => <path d="M7 5h4v14H7zM13 5h4v14h-4z" />,
  previous: () => <path d="M6 5h2v14H6zM20 5v14L9 12z" />,
  next: () => <path d="M16 5h2v14h-2zM4 5v14l11-7z" />,
};

export type IconName = "search" | "heart" | "gear" | "shuffle" | "repeat" | "queue" | "mini" | "volume" | "play" | "pause" | "external" | "previous" | "next";

export function Icon(props: { name: IconName; size?: number }) {
  const filled = () => props.name in FILL;
  return (
    <svg
      width={props.size ?? 16}
      height={props.size ?? 16}
      viewBox="0 0 24 24"
      fill={filled() ? "currentColor" : "none"}
      stroke={filled() ? "none" : "currentColor"}
      stroke-width="2"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
    >
      {filled() ? FILL[props.name]() : STROKE[props.name]()}
    </svg>
  );
}

export function Rings(props: { size: number }) {
  return (
    <svg width={props.size} height={props.size} viewBox="0 0 28 28" fill="none" aria-hidden="true">
      <circle cx="14" cy="14" r="13" stroke="var(--signal)" stroke-opacity="0.35" />
      <circle cx="14" cy="14" r="9" stroke="var(--signal)" stroke-opacity="0.65" />
      <circle cx="14" cy="14" r="5" fill="var(--signal)" />
    </svg>
  );
}
