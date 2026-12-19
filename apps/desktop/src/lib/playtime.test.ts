import { describe, expect, it } from "vitest";
import type { GameSummary, PlaySession } from "../types";
import { buildPlaytimeReport, weekdayRhythm } from "./playtime";

const NOW = new Date("2026-12-19T12:00:00Z"); // Saturday

function session(id: string, gameId: string, gameTitle: string, startedAt: string, durationSeconds: number, status: PlaySession["status"] = "completed"): PlaySession {
  return {
    id,
    gameId,
    gameTitle,
    installationId: null,
    startedAt,
    endedAt: new Date(new Date(startedAt).getTime() + durationSeconds * 1000).toISOString(),
    durationSeconds,
    detectionSource: "preview_session",
    status,
  };
}

const games = [
  { id: "a", title: "Alpha", coverUrl: null },
  { id: "b", title: "Beta", coverUrl: "local://b.png" },
] as Array<Pick<GameSummary, "id" | "title" | "coverUrl">>;

const sessions: PlaySession[] = [
  session("s1", "a", "Alpha", "2026-12-19T10:00:00Z", 3600),
  session("s2", "b", "Beta", "2026-12-14T09:00:00Z", 1800),
  session("s3", "a", "Alpha", "2026-12-13T09:00:00Z", 900),
  session("s4", "b", "Beta", "2026-11-30T09:00:00Z", 600),
  session("active", "a", "Alpha", "2026-12-19T11:50:00Z", 999, "active"),
];

describe("buildPlaytimeReport", () => {
  const report = buildPlaytimeReport(sessions, games, NOW);

  it("counts only completed sessions", () => {
    expect(report.summary.trackedSessions).toBe(4);
    expect(report.summary.totalSeconds).toBe(6900);
  });

  it("separates today, week, and month windows on UTC boundaries", () => {
    expect(report.summary.todaySeconds).toBe(3600);
    expect(report.summary.weekSeconds).toBe(5400); // Mon Dec 14 onward
    expect(report.summary.monthSeconds).toBe(6300); // Dec 1 onward
    expect(report.summary.averageSessionSeconds).toBe(1725);
    expect(report.summary.longestSessionSeconds).toBe(3600);
  });

  it("builds a fixed 30-day daily series ending today", () => {
    expect(report.daily).toHaveLength(30);
    expect(report.daily[0].day).toBe("2026-11-20");
    expect(report.daily[29]).toEqual({ day: "2026-12-19", seconds: 3600 });
    expect(report.daily.find((entry) => entry.day === "2026-12-14")?.seconds).toBe(1800);
    expect(report.daily.find((entry) => entry.day === "2026-12-12")?.seconds).toBe(0);
  });

  it("ranks most-played games by detected time", () => {
    expect(report.topGames.map((game) => [game.gameId, game.seconds, game.sessions])).toEqual([
      ["a", 4500, 2],
      ["b", 2400, 2],
    ]);
    expect(report.topGames[1].coverUrl).toBe("local://b.png");
  });

  it("orders recent sessions newest first and keeps active sessions visible", () => {
    expect(report.recentSessions[0].id).toBe("active");
    expect(report.recentSessions[1].id).toBe("s1");
    expect(report.recentSessions).toHaveLength(5);
  });
});

describe("weekdayRhythm", () => {
  it("aggregates the last 28 days by weekday", () => {
    const report = buildPlaytimeReport(sessions, games, NOW);
    const rhythm = weekdayRhythm(report.daily, NOW);
    expect(rhythm.map((item) => item.label)).toEqual(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]);
    expect(rhythm[0]).toEqual({ label: "Mon", seconds: 2400 }); // Dec 14 + Nov 30
    expect(rhythm[5].seconds).toBe(3600); // Saturday
    expect(rhythm[6].seconds).toBe(900); // Sunday
    expect(rhythm[1].seconds).toBe(0);
  });
});
