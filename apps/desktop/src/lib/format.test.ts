import { describe, expect, it } from "vitest";
import { clamp, formatDate, formatDecimalHours, formatElapsed, formatPlaytime, formatPrice, formatRelative, initials, percent, pluralize } from "./format";

describe("formatPlaytime", () => {
  it("formats short durations", () => {
    expect(formatPlaytime(0)).toBe("0s");
    expect(formatPlaytime(45)).toBe("45s");
    expect(formatPlaytime(45, "long")).toBe("45 seconds");
    expect(formatPlaytime(60)).toBe("1m");
    expect(formatPlaytime(59)).toBe("59s");
  });

  it("formats hours and padded minutes", () => {
    expect(formatPlaytime(3600)).toBe("1h");
    expect(formatPlaytime(3660)).toBe("1h 01m");
    expect(formatPlaytime(86_400 + 5 * 60)).toBe("24h 05m");
    expect(formatPlaytime(3600, "long")).toBe("1 hour");
    expect(formatPlaytime(3660, "long")).toBe("1 hour 1 minute");
    expect(formatPlaytime(60, "long")).toBe("1 minute");
  });

  it("never returns a negative duration", () => {
    expect(formatPlaytime(-500)).toBe("0s");
  });
});

describe("formatElapsed", () => {
  it("shows minutes and seconds, then hours", () => {
    expect(formatElapsed("2026-12-19T12:00:00Z", Date.parse("2026-12-19T12:05:09Z"))).toBe("5:09");
    expect(formatElapsed("2026-12-19T12:00:00Z", Date.parse("2026-12-19T13:05:09Z"))).toBe("1:05:09");
  });

  it("clamps clock skew to zero", () => {
    expect(formatElapsed("2026-12-19T12:00:10Z", Date.parse("2026-12-19T12:00:00Z"))).toBe("0:00");
  });
});

describe("formatRelative", () => {
  const now = new Date("2026-12-19T12:00:00Z");

  it("handles missing and invalid dates", () => {
    expect(formatRelative(null, now)).toBe("Never");
    expect(formatRelative("not-a-date", now)).toBe("Unknown");
  });

  it("formats past timestamps", () => {
    expect(formatRelative("2026-12-19T11:59:40Z", now)).toBe("Just now");
    expect(formatRelative("2026-12-19T11:15:00Z", now)).toBe("45m ago");
    expect(formatRelative("2026-12-19T07:00:00Z", now)).toBe("5h ago");
    expect(formatRelative("2026-12-18T11:00:00Z", now)).toBe("Yesterday");
    expect(formatRelative("2026-12-09T12:00:00Z", now)).toBe("10 days ago");
  });

  it("formats future timestamps", () => {
    expect(formatRelative("2026-12-20T12:00:00Z", now)).toBe("Tomorrow");
    expect(formatRelative("2026-12-24T12:00:00Z", now)).toBe("In 5 days");
  });
});

describe("formatDecimalHours", () => {
  it("scales precision down as hours grow", () => {
    expect(formatDecimalHours(0)).toBe("0");
    expect(formatDecimalHours(3600)).toBe("1.0");
    expect(formatDecimalHours(36_000)).toBe("10");
    expect(formatDecimalHours(360_000)).toBe("100");
  });
});

describe("small helpers", () => {
  it("clamps values", () => {
    expect(clamp(5, 0, 10)).toBe(5);
    expect(clamp(-1, 0, 10)).toBe(0);
    expect(clamp(99, 0, 10)).toBe(10);
  });

  it("formats prices and missing targets", () => {
    expect(formatPrice(1999)).toBe("$19.99");
    expect(formatPrice(0)).toBe("$0.00");
    expect(formatPrice(null)).toBe("No target");
  });

  it("builds initials and plurals", () => {
    expect(initials("Maya Chen")).toBe("MC");
    expect(initials("  nova  ")).toBe("N");
    expect(initials("Ines Maria Varga")).toBe("IM");
    expect(pluralize(1, "game")).toBe("1 game");
    expect(pluralize(2, "game")).toBe("2 games");
    expect(pluralize(0, "session")).toBe("0 sessions");
  });

  it("calculates safe percentages", () => {
    expect(percent(1, 3)).toBe(33);
    expect(percent(5, 5)).toBe(100);
    expect(percent(5, 0)).toBe(0);
    expect(percent(-2, 5)).toBe(0);
  });

  it("formats dates in UTC", () => {
    expect(formatDate("2026-09-18T00:00:00Z")).toBe("Sep 18, 2026");
    expect(formatDate("bad")).toBe("Unknown");
    expect(formatDate(null)).toBe("Unknown");
  });
});
