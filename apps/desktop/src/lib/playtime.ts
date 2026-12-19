import type { DailyPlaytime, GameSummary, PlaySession, PlaytimeReport, TopGamePlaytime } from "../types";
import { addUtcDays, dayKeyUtc, startOfUtcDay } from "./format";

/**
 * Pure aggregation over local sessions. Matches the Rust core's definitions:
 * only completed sessions count; a session belongs to the UTC day it started.
 */
export function buildPlaytimeReport(sessions: PlaySession[], games: Pick<GameSummary, "id" | "title" | "coverUrl">[], now: Date): PlaytimeReport {
  const completed = sessions.filter((session) => session.status === "completed");
  const totalSeconds = completed.reduce((sum, session) => sum + session.durationSeconds, 0);
  const today = startOfUtcDay(now);
  const weekStart = addUtcDays(today, -((today.getUTCDay() + 6) % 7));
  const monthStart = new Date(Date.UTC(today.getUTCFullYear(), today.getUTCMonth(), 1));

  const secondsFrom = (start: Date) =>
    completed
      .filter((session) => new Date(session.startedAt).getTime() >= start.getTime())
      .reduce((sum, session) => sum + session.durationSeconds, 0);

  const byDay = new Map<string, number>();
  for (const session of completed) {
    const day = session.startedAt.slice(0, 10);
    byDay.set(day, (byDay.get(day) ?? 0) + session.durationSeconds);
  }
  const daily: DailyPlaytime[] = [];
  for (let offset = 29; offset >= 0; offset -= 1) {
    const day = dayKeyUtc(addUtcDays(today, -offset));
    daily.push({ day, seconds: byDay.get(day) ?? 0 });
  }

  const gameById = new Map(games.map((game) => [game.id, game]));
  const topMap = new Map<string, TopGamePlaytime>();
  for (const session of completed) {
    const game = gameById.get(session.gameId);
    const current = topMap.get(session.gameId) ?? {
      gameId: session.gameId,
      title: game?.title ?? session.gameTitle,
      coverUrl: game?.coverUrl ?? null,
      seconds: 0,
      sessions: 0,
    };
    current.seconds += session.durationSeconds;
    current.sessions += 1;
    topMap.set(session.gameId, current);
  }
  const topGames = [...topMap.values()].sort((a, b) => b.seconds - a.seconds || a.title.localeCompare(b.title)).slice(0, 8);
  const trackedSessions = completed.length;
  const longest = completed.reduce((max, session) => Math.max(max, session.durationSeconds), 0);
  const recentSessions = [...sessions].sort((a, b) => b.startedAt.localeCompare(a.startedAt)).slice(0, 12);

  return {
    summary: {
      totalSeconds,
      todaySeconds: secondsFrom(today),
      weekSeconds: secondsFrom(weekStart),
      monthSeconds: secondsFrom(monthStart),
      trackedSessions,
      averageSessionSeconds: trackedSessions > 0 ? Math.round(totalSeconds / trackedSessions) : 0,
      longestSessionSeconds: longest,
    },
    daily,
    topGames,
    recentSessions,
  };
}

/** Seconds played on each weekday (Mon..Sun) over the last 28 days, including today. */
export function weekdayRhythm(daily: DailyPlaytime[], now: Date): Array<{ label: string; seconds: number }> {
  const labels = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
  const totals = labels.map(() => 0);
  const today = startOfUtcDay(now);
  for (let offset = 0; offset < 28; offset += 1) {
    const day = addUtcDays(today, -offset);
    const key = dayKeyUtc(day);
    const entry = daily.find((item) => item.day === key);
    const mondayIndex = (day.getUTCDay() + 6) % 7;
    totals[mondayIndex] += entry?.seconds ?? 0;
  }
  return labels.map((label, index) => ({ label, seconds: totals[index] }));
}
