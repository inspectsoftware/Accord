import { describe, expect, it } from "vitest";
import { formatDuration, indexById, latestOnly, toRows } from "./store";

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

  it("formats durations", () => {
    expect(formatDuration(0)).toBe("0:00");
    expect(formatDuration(61_400)).toBe("1:01");
    expect(formatDuration(3_600_000)).toBe("60:00");
  });
});
