import { describe, expect, it } from "vitest";

import {
  availabilityLabel,
  formatClockLabel,
  formatDuration,
  formatDurationWords,
  formatMediaDuration,
  recurrenceLabel,
  timeUntil,
  whereLabel,
} from "./format";

describe("format helpers", () => {
  it("formats countdown and stopwatch durations", () => {
    expect(formatDuration(65_432)).toBe("01:05");
    expect(formatDuration(65_432, true)).toBe("01:05.43");
    expect(formatDuration(3_665_000)).toBe("01:01:05");
    expect(formatDuration(0)).toBe("00:00");
  });

  it("formats durations in words", () => {
    expect(formatDurationWords(3_600_000)).toBe("1 h");
    expect(formatDurationWords(90_000)).toBe("1 min 30 s");
    expect(formatDurationWords(0)).toBe("0 s");
  });

  it("formats media durations", () => {
    expect(formatMediaDuration(null)).toBe("—");
    expect(formatMediaDuration(65_000)).toBe("1:05");
    expect(formatMediaDuration(3_665_000)).toBe("1:01:05");
  });

  it("formats alarm clock labels", () => {
    expect(formatClockLabel("7:5")).toBe("07:05");
    expect(formatClockLabel("23:59")).toBe("23:59");
    expect(formatClockLabel("invalid")).toBe("invalid");
  });

  it("describes recurrences in natural language", () => {
    expect(recurrenceLabel({ type: "once", date: "2026-12-25" })).toBe(
      "Uma vez · 25/12/2026",
    );
    expect(recurrenceLabel({ type: "weekly", days: [1, 2, 3, 4, 5] })).toBe(
      "Dias úteis (Seg–Sex)",
    );
    expect(recurrenceLabel({ type: "weekly", days: [7, 6] })).toBe("Fins de semana");
    expect(recurrenceLabel({ type: "weekly", days: [1, 2, 3, 4, 5, 6, 7] })).toBe(
      "Todos os dias",
    );
    expect(recurrenceLabel({ type: "weekly", days: [6, 7, 1] })).toBe("Seg, Sáb e Dom");
    expect(recurrenceLabel({ type: "weekly", days: [3, 1] })).toBe("Seg, Qua");
  });

  it("computes relative time until an instant", () => {
    const now = new Date("2026-12-23T12:00:00.000Z");
    expect(timeUntil("2026-12-23T11:59:00.000Z", now)).toBe("agora");
    expect(timeUntil("2026-12-23T12:00:30.000Z", now)).toBe("em menos de 1 min");
    expect(timeUntil("2026-12-23T12:05:00.000Z", now)).toBe("em 5 min");
    expect(timeUntil("2026-12-23T13:30:00.000Z", now)).toBe("em 1 h 30 min");
    expect(timeUntil("2026-12-23T14:00:00.000Z", now)).toBe("em 2 h");
    expect(timeUntil("2026-12-25T15:00:00.000Z", now)).toBe("em 2 d 3 h");
    expect(timeUntil(null, now)).toBe("");
  });

  it("labels media availability and shortens paths", () => {
    expect(availabilityLabel("available")).toBe("Disponível");
    expect(availabilityLabel("missing")).toBe("Ausente");
    expect(availabilityLabel("unreadable")).toBe("Sem permissão");
    expect(availabilityLabel("other")).toBe("other");
    expect(whereLabel("/home/user/Music/song.mp3")).toBe("…/Music/song.mp3");
    expect(whereLabel("C:\\Users\\klok\\b.mp3")).toBe("…/klok/b.mp3");
    expect(whereLabel("/short.mp3")).toBe("/short.mp3");
    expect(whereLabel(null)).toBe("—");
  });
});
