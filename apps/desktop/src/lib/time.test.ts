import { describe, expect, it } from "vitest";

import { formatClockTime, formatLocalDate, formatUtcOffset } from "./time";

describe("time formatting", () => {
  it("formats local time with and without seconds", () => {
    const date = new Date(2026, 11, 23, 7, 5, 9);

    expect(formatClockTime(date)).toBe("07:05:09");
    expect(formatClockTime(date, false)).toBe("07:05");
  });

  it("formats dates in pt-BR", () => {
    const date = new Date(2026, 11, 23, 12, 0, 0);

    expect(formatLocalDate(date)).toContain("2026");
    expect(formatLocalDate(date).toLowerCase()).toContain("dezembro");
  });

  it("formats UTC offsets", () => {
    expect(formatUtcOffset(-3 * 3600)).toBe("UTC-03:00");
    expect(formatUtcOffset(0)).toBe("UTC+00:00");
    expect(formatUtcOffset(5 * 3600 + 30 * 60)).toBe("UTC+05:30");
  });
});
