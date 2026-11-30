import { describe, expect, it } from "vitest";
import {
  SERVICE_APPLE_MUSIC,
  SERVICE_SPOTIFY,
  filterByService,
  formatDuration,
  indexById,
  latestOnly,
  livePosition,
  serviceTags,
  toRows,
} from "./store";

describe("store", () => {
  it("maps ids to snapshot rows and drops unknown ids", () => {
    const index = indexById([10, 20, 30]);
    expect(toRows([30, 99, 10], index)).toEqual([2, 0]);
  });

  it("keeps only the latest search response", () => {
    const seq = latestOnly<{ seq: number }>();
    const first = seq.next();
    const second = seq.next();
    expect(seq.isLatest({ seq: first })).toBe(false);
    expect(seq.isLatest({ seq: second })).toBe(true);
  });

  it("filters rows by service and names their tags", () => {
    const services = [SERVICE_SPOTIFY, SERVICE_APPLE_MUSIC, SERVICE_SPOTIFY | SERVICE_APPLE_MUSIC];
    expect(filterByService([0, 1, 2], services, 0)).toEqual([0, 1, 2]);
    expect(filterByService([0, 1, 2], services, SERVICE_SPOTIFY)).toEqual([0, 2]);
    expect(filterByService([2, 1], services, SERVICE_APPLE_MUSIC)).toEqual([2, 1]);
    expect(serviceTags(SERVICE_SPOTIFY | SERVICE_APPLE_MUSIC)).toEqual(["Spotify", "Apple"]);
    expect(serviceTags(0)).toEqual([]);
  });

  it("advances the desktop position only while playing", () => {
    const track = {
      title: "t", artist: "a", album: "b", playing: true, position_ms: 10_000, duration_ms: 60_000,
      updated_at_ms: 1_000, can_previous: true, can_next: true, can_play_pause: true,
    };
    expect(livePosition(track, 4_000)).toBe(13_000);
    expect(livePosition(track, 500)).toBe(10_000);
    expect(livePosition(track, 999_000)).toBe(60_000);
    expect(livePosition({ ...track, playing: false }, 4_000)).toBe(10_000);
    expect(livePosition({ ...track, updated_at_ms: 0 }, 4_000)).toBe(10_000);
  });

  it("formats durations", () => {
    expect(formatDuration(0)).toBe("0:00");
    expect(formatDuration(61_400)).toBe("1:01");
    expect(formatDuration(3_600_000)).toBe("60:00");
  });
});
