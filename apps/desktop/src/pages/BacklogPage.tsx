import { CircleCheck, GripVertical, Info, Plus } from "lucide-react";
import { useMemo, useState } from "react";
import { GameArtwork } from "../components/GameArtwork";
import { formatDate, formatPlaytime } from "../lib/format";
import { BACKLOG_LABELS, BACKLOG_STATUSES, type BacklogItem, type BacklogStatus } from "../types";
import { useApp, useSnapshot } from "../state/AppContext";

const STATUS_ORDER: BacklogStatus[] = [...BACKLOG_STATUSES];

const STATUS_HINT: Record<BacklogStatus, string> = {
  want_to_play: "Saved for later",
  playing: "In progress now",
  paused: "On hold",
  completed: "Rolled credits",
  abandoned: "Not for me",
  hundred_percent: "Everything done",
};

const STATUS_COLOR: Record<BacklogStatus, string> = {
  want_to_play: "#9AA8FF",
  playing: "var(--nx-accent)",
  paused: "var(--nx-warning)",
  completed: "var(--nx-success)",
  hundred_percent: "var(--nx-success)",
  abandoned: "var(--nx-text-faint)",
};

export function BacklogPage() {
  const snapshot = useSnapshot();
  const { bridge, run, openGame } = useApp();
  const [draggingId, setDraggingId] = useState<string | null>(null);
  const [dragOver, setDragOver] = useState<BacklogStatus | null>(null);

  const gameById = useMemo(() => new Map(snapshot.games.map((game) => [game.id, game])), [snapshot.games]);
  const itemsByStatus = useMemo(() => {
    const map = new Map<BacklogStatus, BacklogItem[]>();
    for (const status of STATUS_ORDER) map.set(status, []);
    for (const item of snapshot.backlog.items) map.get(item.status)?.push(item);
    return map;
  }, [snapshot.backlog.items]);

  const gamesWithoutBacklog = useMemo(() => snapshot.games.filter((game) => !snapshot.backlog.items.some((item) => item.gameId === game.id)), [snapshot.games, snapshot.backlog.items]);

  const history = useMemo(
    () =>
      snapshot.backlog.items
        .filter((item) => item.completedAt)
        .sort((a, b) => (b.completedAt ?? "").localeCompare(a.completedAt ?? "")),
    [snapshot.backlog.items],
  );

  const stats = snapshot.backlog.stats;
  const finished = (stats.byStatus.completed ?? 0) + (stats.byStatus.hundred_percent ?? 0);

  const addGame = async (gameId: string) => {
    if (!gameId) return;
    const game = gameById.get(gameId);
    if (!game) return;
    await run(() => bridge.setBacklog(gameId, "want_to_play", 0, null), { success: `${game.title} added to Want to play.` });
  };

  const moveItem = async (item: BacklogItem, status: BacklogStatus) => {
    if (item.status === status) return;
    const nextProgress = status === "completed" || status === "hundred_percent" ? 100 : status === "want_to_play" ? 0 : item.progressPercent;
    await run(() => bridge.setBacklog(item.gameId, status, nextProgress, item.notes), { success: `${item.title} moved to ${BACKLOG_LABELS[status]}.` });
  };

  return (
    <div className="page backlog-page">
      <header className="page-header">
        <div className="page-header-copy">
          <h1 className="page-title">Backlog</h1>
          <p className="page-desc">A plan, not a verdict. Drag a game between columns or use its status menu. Nexora never marks a game complete because you stopped playing it.</p>
        </div>
        <div className="page-actions">
          <label className="backlog-add">
            <span className="sr-only">Add a game to your backlog</span>
            <select
              className="select"
              value=""
              onChange={(event) => {
                void addGame(event.target.value);
                event.target.value = "";
              }}
              disabled={gamesWithoutBacklog.length === 0}
              aria-label="Add a game to your backlog"
            >
              <option value="">{gamesWithoutBacklog.length === 0 ? "Every game is on your backlog" : "Add a game to backlog…"}</option>
              {gamesWithoutBacklog.map((game) => (
                <option key={game.id} value={game.id}>
                  {game.title}
                </option>
              ))}
            </select>
            <Plus size={16} aria-hidden="true" />
          </label>
        </div>
      </header>

      <div className="stat-grid">
        <div className="stat-card">
          <div className="stat-label">On the backlog</div>
          <div className="stat-value">{stats.total}<span className="stat-unit">games</span></div>
          <div className="stat-meta">{history.length} with a completion date</div>
        </div>
        <div className="stat-card">
          <div className="stat-label">In motion</div>
          <div className="stat-value">{stats.active}<span className="stat-unit">active</span></div>
          <div className="stat-meta">{stats.byStatus.playing ?? 0} playing · {stats.byStatus.paused ?? 0} paused · {stats.byStatus.want_to_play ?? 0} waiting</div>
        </div>
        <div className="stat-card">
          <div className="stat-label">Finished</div>
          <div className="stat-value">{finished}<span className="stat-unit">games</span></div>
          <div className="stat-meta">{stats.byStatus.completed ?? 0} completed · {stats.byStatus.hundred_percent ?? 0} at 100%</div>
        </div>
        <div className="stat-card">
          <div className="stat-label">Set aside</div>
          <div className="stat-value">{stats.byStatus.abandoned ?? 0}<span className="stat-unit">games</span></div>
          <div className="stat-meta">Abandoned on purpose — still yours</div>
        </div>
      </div>

      {stats.total === 0 ? (
        <div className="callout accent backlog-empty-note">
          <Info size={15} aria-hidden="true" />
          <span>
            <strong>Your backlog is empty.</strong> Pick a game above to save it as “Want to play”, or open any game from your library and choose a status.
          </span>
        </div>
      ) : null}

      <div className="backlog-board" role="group" aria-label="Backlog board">
        {STATUS_ORDER.map((status) => {
          const items = itemsByStatus.get(status) ?? [];
          return (
            <section
              key={status}
              className={`backlog-column${dragOver === status ? " drag-over" : ""}`}
              aria-labelledby={`backlog-col-${status}`}
              onDragOver={(event) => {
                if (!draggingId) return;
                event.preventDefault();
                event.dataTransfer.dropEffect = "move";
                setDragOver(status);
              }}
              onDragLeave={(event) => {
                if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setDragOver((current) => (current === status ? null : current));
              }}
              onDrop={(event) => {
                event.preventDefault();
                const id = event.dataTransfer.getData("text/plain") || draggingId;
                setDragOver(null);
                setDraggingId(null);
                if (!id) return;
                const item = snapshot.backlog.items.find((entry) => entry.gameId === id);
                if (item) void moveItem(item, status);
              }}
            >
              <header className="backlog-column-head">
                <span className="backlog-status-dot" style={{ background: STATUS_COLOR[status] }} aria-hidden="true" />
                <div>
                  <h2 id={`backlog-col-${status}`}>{BACKLOG_LABELS[status]}</h2>
                  <p>{STATUS_HINT[status]}</p>
                </div>
                <span className="backlog-count mono">{items.length}</span>
              </header>
              <div className="backlog-column-body">
                {items.length === 0 ? (
                  <div className="backlog-drop-hint">
                    {draggingId ? "Drop here" : items.length === 0 ? "Nothing here yet" : ""}
                  </div>
                ) : (
                  items.map((item) => {
                    const game = gameById.get(item.gameId);
                    const showProgress = item.status !== "want_to_play" && item.status !== "completed" && item.status !== "hundred_percent" && item.status !== "abandoned";
                    return (
                      <article
                        key={item.gameId}
                        className={`backlog-card${draggingId === item.gameId ? " dragging" : ""}`}
                        draggable
                        onDragStart={(event) => {
                          event.dataTransfer.effectAllowed = "move";
                          event.dataTransfer.setData("text/plain", item.gameId);
                          setDraggingId(item.gameId);
                        }}
                        onDragEnd={() => {
                          setDraggingId(null);
                          setDragOver(null);
                        }}
                      >
                        <button type="button" className="backlog-card-main" onClick={() => openGame(item.gameId)} aria-label={`Open ${item.title}`}>
                          <span className="cover-art backlog-card-art">
                            <GameArtwork artKey={game?.artKey} accentColor={item.accentColor} title={item.title} coverUrl={item.coverUrl ?? game?.coverUrl} />
                          </span>
                          <span className="backlog-card-copy">
                            <strong>{item.title}</strong>
                            <span className="backlog-card-meta">
                              {item.status === "want_to_play" ? "Not started" : `${item.progressPercent}%`} · {item.totalPlaytimeSeconds > 0 ? `${formatPlaytime(item.totalPlaytimeSeconds)} detected` : "No detected playtime"}
                            </span>
                            {showProgress ? (
                              <span className="progress-track backlog-card-progress" aria-hidden="true">
                                <span style={{ width: `${item.progressPercent}%` }} />
                              </span>
                            ) : null}
                            {item.notes ? <span className="backlog-note">{item.notes}</span> : null}
                            {item.completedAt ? (
                              <span className="backlog-completed">
                                <CircleCheck size={12} aria-hidden="true" /> Finished {formatDate(item.completedAt)}
                              </span>
                            ) : null}
                          </span>
                        </button>
                        <div className="backlog-card-foot">
                          <label className="sr-only" htmlFor={`move-${item.gameId}`}>
                            Move {item.title} to another status
                          </label>
                          <select id={`move-${item.gameId}`} className="select select-sm backlog-move" value={item.status} onChange={(event) => void moveItem(item, event.target.value as BacklogStatus)}>
                            {STATUS_ORDER.map((option) => (
                              <option key={option} value={option}>
                                {BACKLOG_LABELS[option]}
                              </option>
                            ))}
                          </select>
                          <GripVertical size={15} className="drag-handle" aria-hidden="true" />
                        </div>
                      </article>
                    );
                  })
                )}
              </div>
            </section>
          );
        })}
      </div>

      <section className="section-head" aria-labelledby="history-title">
        <div>
          <h2 className="section-title" id="history-title">Completion history</h2>
          <p className="section-sub">Every finished game keeps the date you marked it. Moving a game out of “Completed” clears the date until you finish it again.</p>
        </div>
      </section>
      {history.length === 0 ? (
        <div className="empty-state">
          <div className="empty-icon"><CircleCheck size={20} aria-hidden="true" /></div>
          <h3>No completions recorded yet</h3>
          <p>When you finish a game, move it to “Completed” or “100% completed”. It will appear here with its completion date.</p>
        </div>
      ) : (
        <ul className="history-list panel">
          {history.map((item) => {
            const game = gameById.get(item.gameId);
            return (
              <li key={item.gameId}>
                <button type="button" className="history-row" onClick={() => openGame(item.gameId)}>
                  <span className="cover-art history-art">
                    <GameArtwork artKey={game?.artKey} accentColor={item.accentColor} title={item.title} coverUrl={item.coverUrl ?? game?.coverUrl} />
                  </span>
                  <span className="history-copy">
                    <strong>{item.title}</strong>
                    <span>{item.notes ?? "No notes"}</span>
                  </span>
                  <span className="history-meta">
                    <span className="badge badge-success">{BACKLOG_LABELS[item.status]}</span>
                    <span className="history-date">{formatDate(item.completedAt)}</span>
                    <span className="history-time mono">{item.totalPlaytimeSeconds > 0 ? `${formatPlaytime(item.totalPlaytimeSeconds)} detected` : "—"}</span>
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
