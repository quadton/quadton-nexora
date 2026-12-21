import { Activity, Clock, Info, Timer, Trophy } from "lucide-react";
import { useMemo, useState } from "react";
import { GameArtwork } from "../components/GameArtwork";
import { formatDateFromDay, formatDecimalHours, formatPlaytime, formatRelative, percent } from "../lib/format";
import { weekdayRhythm } from "../lib/playtime";
import { useApp, useSnapshot } from "../state/AppContext";

export function InsightsPage() {
  const snapshot = useSnapshot();
  const { openGame } = useApp();
  const report = snapshot.playtime;
  const daily = report.daily;
  const now = new Date();
  const [selectedDay, setSelectedDay] = useState(() => daily[daily.length - 1]?.day ?? "");

  const maxDaily = Math.max(1, ...daily.map((day) => day.seconds));
  const selected = daily.find((day) => day.day === selectedDay) ?? daily[daily.length - 1];
  const topSeconds = Math.max(1, report.topGames[0]?.seconds ?? 1);
  const rhythm = useMemo(() => weekdayRhythm(daily, now), [daily, now]);
  const maxRhythm = Math.max(1, ...rhythm.map((day) => day.seconds));
  const gameById = useMemo(() => new Map(snapshot.games.map((game) => [game.id, game])), [snapshot.games]);

  return (
    <div className="page insights-page">
      <header className="page-header">
        <div className="page-header-copy">
          <h1 className="page-title">Insights</h1>
          <p className="page-desc">Play time from sessions on this PC. It is a useful estimate, not exact in-game time. Time may include launchers and idle time.</p>
        </div>
      </header>

      <div className="stat-grid">
        <div className="stat-card">
          <div className="stat-label"><Clock size={14} aria-hidden="true" /> Lifetime play time</div>
          <div className="stat-value">{formatDecimalHours(report.summary.totalSeconds)}<span className="stat-unit">hours</span></div>
          <div className="stat-meta">{formatPlaytime(report.summary.totalSeconds)} across {report.summary.trackedSessions} {report.summary.trackedSessions === 1 ? "session" : "sessions"}</div>
        </div>
        <div className="stat-card">
          <div className="stat-label"><Activity size={14} aria-hidden="true" /> This week</div>
          <div className="stat-value">{formatDecimalHours(report.summary.weekSeconds)}<span className="stat-unit">hours</span></div>
          <div className="stat-meta">{formatPlaytime(report.summary.weekSeconds)} since Monday</div>
        </div>
        <div className="stat-card">
          <div className="stat-label"><Timer size={14} aria-hidden="true" /> This month</div>
          <div className="stat-value">{formatDecimalHours(report.summary.monthSeconds)}<span className="stat-unit">hours</span></div>
          <div className="stat-meta">{formatPlaytime(report.summary.monthSeconds)} so far this calendar month</div>
        </div>
        <div className="stat-card">
          <div className="stat-label"><Trophy size={14} aria-hidden="true" /> Longest session</div>
          <div className="stat-value">{formatDecimalHours(report.summary.longestSessionSeconds)}<span className="stat-unit">hours</span></div>
          <div className="stat-meta">Average session {formatPlaytime(report.summary.averageSessionSeconds)}</div>
        </div>
      </div>

      <div className="insights-grid">
        <section className="panel panel-pad activity-panel" aria-labelledby="activity-title">
          <div className="widget-head">
            <div>
              <h2 className="panel-title" id="activity-title">Last 30 days</h2>
              <p className="panel-sub">Play time for each day. Hover over or focus a bar to read its value.</p>
            </div>
            <div className="activity-readout" aria-live="polite">
              <span className="faint">{selected ? formatDateFromDay(selected.day) : "No data"}</span>
              <strong>{selected ? formatPlaytime(selected.seconds) : "0m"}</strong>
            </div>
          </div>
          <div className="activity-scroll">
            <div className="activity-chart" role="group" aria-label="Daily play time for the last 30 days">
              {daily.map((day) => (
                <button
                  key={day.day}
                  type="button"
                  className={`activity-col${selectedDay === day.day ? " is-selected" : ""}`}
                  onMouseEnter={() => setSelectedDay(day.day)}
                  onFocus={() => setSelectedDay(day.day)}
                  onClick={() => setSelectedDay(day.day)}
                  aria-label={`${formatDateFromDay(day.day)}: ${formatPlaytime(day.seconds, "long")}`}
                  aria-pressed={selectedDay === day.day}
                  title={`${formatDateFromDay(day.day)} · ${formatPlaytime(day.seconds, "long")}`}
                >
                  <span className="activity-track">
                    <span className="activity-bar" style={{ height: `${day.seconds > 0 ? Math.max(4, percent(day.seconds, maxDaily)) : 1.5}%` }} />
                  </span>
                </button>
              ))}
            </div>
            <div className="activity-axis" aria-hidden="true">
              <span>{formatDateFromDay(daily[0]?.day ?? "")}</span>
              <span>{formatDateFromDay(daily[7]?.day ?? "")}</span>
              <span>{formatDateFromDay(daily[14]?.day ?? "")}</span>
              <span>{formatDateFromDay(daily[21]?.day ?? "")}</span>
              <span>Today</span>
            </div>
          </div>
          <p className="chart-foot">
            <Info size={13} aria-hidden="true" /> Lifetime average is {formatPlaytime(Math.round(report.summary.averageSessionSeconds))} per completed session. Days without sessions show a baseline mark.
          </p>
        </section>

        <section className="panel panel-pad rhythm-panel" aria-labelledby="rhythm-title">
          <div className="widget-head">
            <div>
              <h2 className="panel-title" id="rhythm-title">Your week in rhythm</h2>
              <p className="panel-sub">Play time by weekday over the last 28 days.</p>
            </div>
          </div>
          <ul className="rhythm-list">
            {rhythm.map((day) => (
              <li key={day.label}>
                <span className="rhythm-label">{day.label}</span>
                <span className="rhythm-track" aria-hidden="true">
                  <span style={{ width: `${day.seconds > 0 ? Math.max(3, percent(day.seconds, maxRhythm)) : 0}%` }} />
                </span>
                <span className="rhythm-value mono">{day.seconds > 0 ? formatPlaytime(day.seconds) : "—"}</span>
              </li>
            ))}
          </ul>
          <p className="chart-foot">Days use a common world clock so totals match your history.</p>
        </section>
      </div>

      <div className="insights-grid insights-lower">
        <section className="panel panel-pad" aria-labelledby="top-games-title">
          <div className="widget-head">
            <div>
              <h2 className="panel-title" id="top-games-title">Most played</h2>
              <p className="panel-sub">Ranked by finished session time on this PC.</p>
            </div>
          </div>
          {report.topGames.length === 0 ? (
            <p className="field-hint">No completed sessions yet. Launch a game from Nexora and end the session to see it here.</p>
          ) : (
            <ol className="top-games-list">
              {report.topGames.slice(0, 6).map((game, index) => {
                const summary = gameById.get(game.gameId);
                return (
                  <li key={game.gameId}>
                    <button type="button" className="top-game-row" onClick={() => snapshot.games.some((item) => item.id === game.gameId) && openGame(game.gameId)}>
                      <span className="top-rank mono">{index + 1}</span>
                      <span className="cover-art top-art">
                        <GameArtwork artKey={summary?.artKey} accentColor={summary?.accentColor} title={game.title} coverUrl={game.coverUrl ?? summary?.coverUrl} />
                      </span>
                      <span className="top-copy">
                        <strong>{game.title}</strong>
                        <span>{game.sessions} {game.sessions === 1 ? "session" : "sessions"}</span>
                        <span className="top-bar-track" aria-hidden="true">
                          <span style={{ width: `${Math.max(4, Math.round((game.seconds / topSeconds) * 100))}%` }} />
                        </span>
                      </span>
                      <span className="top-time mono">{formatPlaytime(game.seconds)}</span>
                    </button>
                  </li>
                );
              })}
            </ol>
          )}
        </section>

        <section className="panel panel-pad achievements-panel" aria-labelledby="achievements-title">
          <div className="widget-head">
            <div>
              <h2 className="panel-title" id="achievements-title">Achievements</h2>
              <p className="panel-sub">Progress by game, shown only when a source provides it.</p>
            </div>
            <span className="badge badge-neutral">Not synced yet</span>
          </div>
          {snapshot.achievements.length === 0 ? (
            <div className="empty-state achievements-empty">
              <div className="empty-icon"><Trophy size={20} aria-hidden="true" /></div>
              <h3>No achievements yet</h3>
              <p>Achievements are not available yet. Nexora leaves this section empty instead of making up progress.</p>
            </div>
          ) : (
            <>
              <ul className="achievement-list">
                {snapshot.achievements.map((entry) => {
                  const game = gameById.get(entry.gameId);
                  return (
                    <li key={entry.gameId}>
                      <button type="button" className="achievement-row" onClick={() => game && openGame(entry.gameId)}>
                        <span className="cover-art achievement-art">
                          <GameArtwork artKey={game?.artKey} accentColor={game?.accentColor} title={entry.title} />
                        </span>
                        <span className="achievement-copy">
                          <span className="achievement-top">
                            <strong>{entry.title}</strong>
                            <span className="mono">{entry.unlocked} / {entry.total}</span>
                          </span>
                          <span className="progress-track" aria-hidden="true">
                            <span style={{ width: `${percent(entry.unlocked, entry.total)}%` }} />
                          </span>
                          <span className="achievement-sub">
                            {percent(entry.unlocked, entry.total)}% unlocked{entry.latest ? ` · Latest: ${entry.latest}` : ""}
                          </span>
                        </span>
                      </button>
                    </li>
                  );
                })}
              </ul>
              <div className="callout" style={{ marginTop: 12 }}>
                <Info size={15} aria-hidden="true" />
                <span><strong>Preview sample.</strong> These rows use sample achievement data. In the desktop app the list stays empty until a real source provides achievements.</span>
              </div>
            </>
          )}
        </section>
      </div>

      <section className="section-head" aria-labelledby="sessions-title">
        <div>
          <h2 className="section-title" id="sessions-title">Session history</h2>
          <p className="section-sub">Your latest sessions on this PC. Interrupted sessions count as zero time, and play time never marks a game complete.</p>
        </div>
      </section>
      {report.recentSessions.length === 0 ? (
        <div className="empty-state">
          <div className="empty-icon"><Clock size={20} aria-hidden="true" /></div>
          <h3>No sessions recorded</h3>
          <p>Start an installed game from Nexora. A session is recorded when the game closes.</p>
        </div>
      ) : (
        <div className="panel session-table-wrap">
          <table className="session-table">
            <caption className="sr-only">Recent play sessions recorded on this PC</caption>
            <thead>
              <tr>
                <th scope="col">Game</th>
                <th scope="col">Started</th>
                <th scope="col">Duration</th>
                <th scope="col">Status</th>
                <th scope="col">Source</th>
              </tr>
            </thead>
            <tbody>
              {report.recentSessions.map((session) => (
                <tr key={session.id}>
                  <td className="session-game">{session.gameTitle}</td>
                  <td>{formatRelative(session.startedAt)}</td>
                  <td className="mono">{session.durationSeconds > 0 ? formatPlaytime(session.durationSeconds) : "—"}</td>
                  <td>
                    <span className={`badge ${session.status === "completed" ? "badge-success" : session.status === "active" ? "badge-accent" : "badge-warning"}`}>
                      {session.status === "completed" ? "Completed" : session.status === "active" ? "Active" : "Ended early"}
                    </span>
                  </td>
                  <td className="faint">{session.detectionSource === "preview" ? "Preview" : "Game session"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
