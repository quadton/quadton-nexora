import {
  ArrowDown,
  ArrowUp,
  CircleAlert,
  CirclePlay,
  Clock,
  Eye,
  EyeOff,
  Heart,
  Info,
  Layers,
  ListChecks,
  LoaderCircle,
  Play,
  RefreshCw,
  SlidersHorizontal,
  Sparkles,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { GameArtwork } from "../components/GameArtwork";
import { SteamKeyCard } from "../components/SteamKeyCard";
import { BACKLOG_LABELS, type AppearanceSettings, type DashboardWidgetId, type ExtensionRunResult, type GameSummary, type PlaytimeReport } from "../types";
import { formatDecimalHours, formatPlaytime, formatRelative, percent } from "../lib/format";
import { addUtcDays, dayKeyUtc, formatDateFromDay, formatWeekday, startOfUtcDay } from "../lib/format";
import { useApp, useSnapshot } from "../state/AppContext";

const WIDGET_LABELS: Record<DashboardWidgetId, string> = {
  hero: "Featured game",
  continue: "Jump back in",
  week: "This week",
  backlog: "Backlog snapshot",
  pulse: "Playtime Pulse",
  recent: "Recently added",
  favorites: "Favorites",
};

const STATUS_DOTS: Record<string, string> = {
  playing: "var(--nx-accent)",
  want_to_play: "#9AA8FF",
  paused: "var(--nx-warning)",
  completed: "var(--nx-success)",
  hundred_percent: "var(--nx-success)",
  abandoned: "var(--nx-text-faint)",
};

function ShelfCard({
  game,
  meta,
  onOpen,
  onLaunch,
  launching,
}: {
  game: GameSummary;
  meta: string;
  onOpen: (id: string) => void;
  onLaunch: (game: GameSummary) => void;
  launching: boolean;
}) {
  const backlogItem = game.backlogStatus === "playing" ? game : null;
  return (
    <article className="shelf-card">
      <button type="button" className="shelf-main" onClick={() => onOpen(game.id)} aria-label={`Open ${game.title}`}>
        <span className="cover-art shelf-art">
          <GameArtwork artKey={game.artKey} accentColor={game.accentColor} title={game.title} coverUrl={game.coverUrl} />
        </span>
        <span className="shelf-copy">
          <strong>{game.title}</strong>
          <span className="shelf-meta">{meta}</span>
          {backlogItem ? <span className="shelf-progress" aria-hidden="true"><i style={{ width: "60%" }} /></span> : null}
        </span>
      </button>
      {game.favorite ? (
        <span className="shelf-fav" aria-label="Favorite">
          <Heart size={12} fill="currentColor" aria-hidden="true" />
        </span>
      ) : null}
      {game.installed ? (
        <button type="button" className="icon-button bordered shelf-launch" onClick={() => onLaunch(game)} disabled={launching} aria-label={`Launch ${game.title}`} title="Launch game">
          {launching ? <LoaderCircle size={14} className="spin" aria-hidden="true" /> : <Play size={14} aria-hidden="true" />}
        </button>
      ) : null}
    </article>
  );
}

function WeekWidget({ report }: { report: PlaytimeReport }) {
  const { navigate } = useApp();
  const today = startOfUtcDay(new Date());
  const days = Array.from({ length: 7 }, (_, index) => {
    const day = addUtcDays(today, index - 6);
    const key = dayKeyUtc(day);
    const entry = report.daily.find((item) => item.day === key);
    return { key, label: formatWeekday(key), seconds: entry?.seconds ?? 0, isToday: index === 6 };
  });
  const max = Math.max(1, ...days.map((day) => day.seconds));
  return (
    <section className="panel panel-pad widget-week" aria-labelledby="week-widget-title">
      <div className="widget-head">
        <div>
          <h2 className="panel-title" id="week-widget-title">This week</h2>
          <p className="panel-sub">Play time from sessions on this PC.</p>
        </div>
        <button type="button" className="section-link" onClick={() => navigate("insights")}>
          Insights
        </button>
      </div>
      <div className="week-value">
        <span className="week-number">{formatDecimalHours(report.summary.weekSeconds)}</span>
        <span className="week-unit">hours</span>
      </div>
      <p className="week-meta">{formatPlaytime(report.summary.weekSeconds)} across {report.summary.trackedSessions} {report.summary.trackedSessions === 1 ? "session" : "sessions"}</p>
      <div className="week-bars" role="img" aria-label={`Daily play time for the last seven days: ${days.map((day) => `${day.label} ${formatPlaytime(day.seconds, "long")}`).join(", ")}.`}>
        {days.map((day) => (
          <div className="week-bar-col" key={day.key} title={`${formatDateFromDay(day.key)} · ${formatPlaytime(day.seconds, "long")}`}>
            <div className="week-bar-track">
              <span className={`week-bar${day.isToday ? " today" : ""}`} style={{ height: `${Math.max(day.seconds > 0 ? 6 : 2, percent(day.seconds, max))}%` }} />
            </div>
            <span className={`week-bar-label${day.isToday ? " today" : ""}`}>{day.label.slice(0, 2)}</span>
          </div>
        ))}
      </div>
    </section>
  );
}

function BacklogWidget() {
  const snapshot = useSnapshot();
  const { navigate, openGame } = useApp();
  const { stats, items } = snapshot.backlog;
  const activeItems = items.filter((item) => item.status === "playing" || item.status === "want_to_play" || item.status === "paused").slice(0, 3);
  const total = Math.max(1, stats.total);
  return (
    <section className="panel panel-pad widget-backlog" aria-labelledby="backlog-widget-title">
      <div className="widget-head">
        <div>
          <h2 className="panel-title" id="backlog-widget-title">Backlog</h2>
          <p className="panel-sub">A plan you control, never an automatic verdict.</p>
        </div>
        <button type="button" className="section-link" onClick={() => navigate("backlog")}>
          Open backlog
        </button>
      </div>
      <div className="backlog-widget-summary">
        <div>
          <span className="week-number">{stats.active}</span>
          <span className="week-unit">active</span>
        </div>
        <span className="muted backlog-widget-total">{stats.finished} finished of {stats.total}</span>
      </div>
      <div className="backlog-segments" role="img" aria-label={`Backlog: ${stats.byStatus.playing ?? 0} playing, ${stats.byStatus.want_to_play ?? 0} want to play, ${stats.byStatus.paused ?? 0} paused, ${stats.byStatus.completed ?? 0} completed, ${stats.byStatus.hundred_percent ?? 0} at 100 percent, ${stats.byStatus.abandoned ?? 0} abandoned.`}>
        {["playing", "want_to_play", "paused", "completed", "hundred_percent", "abandoned"].map((status) => {
          const count = stats.byStatus[status] ?? 0;
          if (count === 0) return null;
          return <span key={status} style={{ width: `${(count / total) * 100}%`, background: STATUS_DOTS[status] }} title={`${BACKLOG_LABELS[status as keyof typeof BACKLOG_LABELS]}: ${count}`} />;
        })}
      </div>
      {activeItems.length === 0 ? (
        <p className="field-hint" style={{ marginTop: 14 }}>Nothing active right now. Add a game from your library when you are ready.</p>
      ) : (
        <ul className="backlog-mini-list">
          {activeItems.map((item) => {
            const game = snapshot.games.find((entry) => entry.id === item.gameId);
            return (
              <li key={item.gameId}>
                <button type="button" className="backlog-mini-item" onClick={() => openGame(item.gameId)}>
                  <span className="cover-art backlog-mini-art">
                    <GameArtwork artKey={game?.artKey} accentColor={item.accentColor} title={item.title} coverUrl={item.coverUrl ?? game?.coverUrl} />
                  </span>
                  <span className="backlog-mini-copy">
                    <strong>{item.title}</strong>
                    <span>
                      {BACKLOG_LABELS[item.status]}
                      {item.status !== "want_to_play" ? ` · ${item.progressPercent}%` : ""}
                    </span>
                  </span>
                  <span className="backlog-mini-dot" style={{ background: STATUS_DOTS[item.status] }} aria-hidden="true" />
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}

function PulseWidget() {
  const { bridge, navigate } = useApp();
  const snapshot = useSnapshot();
  const extension = snapshot.extensions.find((item) => item.id === "playtime-pulse");
  const [result, setResult] = useState<ExtensionRunResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [running, setRunning] = useState(false);

  const grantKey = extension ? `${extension.enabled}:${extension.grantedPermissions.join(",")}` : "missing";

  const runWidget = useCallback(async () => {
    if (!extension) return;
    setRunning(true);
    setError(null);
    try {
      const next = await bridge.runExtension("playtime-pulse");
      setResult(next);
    } catch (caught) {
      setResult(null);
      setError(caught instanceof Error ? caught.message : "The extension did not return a result.");
    } finally {
      setRunning(false);
    }
  }, [bridge, extension]);

  useEffect(() => {
    if (!extension || !extension.enabled) {
      setResult(null);
      setError(null);
      return;
    }
    void runWidget();
    // Re-run only when enablement or granted permissions change.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [grantKey]);

  if (!extension) {
    return (
      <section className="panel panel-pad widget-full pulse-widget" aria-labelledby="pulse-widget-title">
        <div className="widget-head">
          <div>
            <h2 className="panel-title" id="pulse-widget-title">Extensibility</h2>
            <p className="panel-sub">No dashboard extension is installed.</p>
          </div>
          <button type="button" className="section-link" onClick={() => navigate("extensions")}>Extensions</button>
        </div>
      </section>
    );
  }

  const allowed = extension.enabled && extension.grantedPermissions.includes("library.read") && extension.permissions.includes("library.read");
  const fuelRatio = result ? percent(result.fuelUsed, result.fuelLimit) : 0;

  return (
    <section className="panel panel-pad widget-full pulse-widget" aria-labelledby="pulse-widget-title">
      <div className="widget-head">
        <div className="pulse-title-group">
          <span className="empty-icon pulse-icon" aria-hidden="true">
            <Sparkles size={17} />
          </span>
          <div>
            <h2 className="panel-title" id="pulse-widget-title">{extension.name}</h2>
            <p className="panel-sub">A community widget that runs safely inside Nexora.</p>
          </div>
        </div>
        <button type="button" className="section-link" onClick={() => navigate("extensions")}>
          Manage permissions
        </button>
      </div>
      <div className="pulse-body">
        <div className="pulse-output" aria-live="polite">
          {!extension.enabled ? (
            <div className="callout">
              <Info size={15} aria-hidden="true" />
              <span>This widget is disabled. Enable it on the Extensions page to run it again.</span>
            </div>
          ) : !allowed ? (
            <div className="callout warning">
              <CircleAlert size={15} aria-hidden="true" />
              <span><strong>Permission is off.</strong> Allow “Read your library” on the Extensions page to run this widget.</span>
            </div>
          ) : running && !result ? (
            <div className="pulse-loading"><LoaderCircle size={16} className="spin" aria-hidden="true" /> Running widget…</div>
          ) : error ? (
            <div className="callout danger" role="alert">
              <CircleAlert size={15} aria-hidden="true" />
              <span>{error}</span>
            </div>
          ) : result ? (
            <>
              <span className="pulse-kicker">Widget output</span>
              <strong className="pulse-headline">{result.output.headline}</strong>
              <span className="pulse-sub">
                {result.output.libraryLinked ? "Your library is connected." : "Your library is not connected."} {snapshot.mode === "preview" ? "Preview result from the sample extension." : "Result from the widget."}
              </span>
            </>
          ) : (
            <span className="pulse-sub">No output yet.</span>
          )}
        </div>
        <div className="pulse-facts">
          <div className="pulse-fact-row">
            <span>Work used</span>
            <span className="mono">{result ? `${result.fuelUsed.toLocaleString()} / ${result.fuelLimit.toLocaleString()}` : `Limit ${extension.limits.fuel.toLocaleString()}`}</span>
          </div>
          <div className="pulse-fuel-bar" aria-hidden="true">
            <span style={{ width: `${Math.max(fuelRatio, result ? 3 : 0)}%` }} />
          </div>
          <ul className="pulse-notes">
            <li><Layers size={13} aria-hidden="true" /> Runs in its own safe space. It cannot touch your files or the internet.</li>
            <li><Clock size={13} aria-hidden="true" /> Uses at most {extension.limits.memoryMb} MB of memory and a limited amount of work.</li>
            <li><Heart size={13} aria-hidden="true" /> Allowed: {extension.grantedPermissions.includes("library.read") ? "Read your library" : "nothing"}. Turning a permission off takes effect on the next run.</li>
          </ul>
          <div className="pulse-actions">
            <button type="button" className="btn btn-secondary btn-sm" onClick={() => { setError(null); void runWidget(); }} disabled={running || !extension.enabled}>
              {running ? <LoaderCircle size={14} className="spin" aria-hidden="true" /> : <RefreshCw size={14} aria-hidden="true" />}
              Run again
            </button>
          </div>
        </div>
      </div>
    </section>
  );
}

export function DashboardPage() {
  const snapshot = useSnapshot();
  const { bridge, run, refresh, toast, openGame, navigate } = useApp();
  const [customizing, setCustomizing] = useState(false);
  const [launchingId, setLaunchingId] = useState<string | null>(null);

  const now = new Date();
  const firstName = snapshot.profile.displayName.split(/\s+/)[0] || snapshot.profile.displayName;
  const dateLabel = new Intl.DateTimeFormat("en", { weekday: "long", month: "long", day: "numeric" }).format(now);
  const featured = snapshot.games.find((game) => game.id === snapshot.featuredGameId) ?? snapshot.games.find((game) => game.id === "hollow-signal") ?? snapshot.games[0];
  const backlogByGame = useMemo(() => new Map(snapshot.backlog.items.map((item) => [item.gameId, item])), [snapshot.backlog.items]);

  const recent = useMemo(
    () =>
      snapshot.games
        .filter((game) => game.lastPlayedAt)
        .sort((a, b) => (b.lastPlayedAt ?? "").localeCompare(a.lastPlayedAt ?? ""))
        .slice(0, 8),
    [snapshot.games],
  );
  const recentlyAdded = useMemo(() => [...snapshot.games].sort((a, b) => b.createdAt.localeCompare(a.createdAt)).slice(0, 8), [snapshot.games]);
  const favorites = useMemo(
    () => snapshot.games.filter((game) => game.favorite).sort((a, b) => b.totalPlaytimeSeconds - a.totalPlaytimeSeconds).slice(0, 8),
    [snapshot.games],
  );

  const launch = async (game: GameSummary) => {
    if (launchingId) return;
    setLaunchingId(game.id);
    try {
      await bridge.launchGame(game.id);
      await refresh();
      toast(
        snapshot.mode === "preview" ? "Preview session started. Nothing was launched on this PC." : `Launch requested for ${game.title}. Nexora will record the session when the game starts.`,
        "success",
      );
    } catch (error) {
      toast(error instanceof Error ? error.message : "The game could not be launched.", "error");
    } finally {
      setLaunchingId(null);
    }
  };

  const featuredBacklog = featured ? backlogByGame.get(featured.id) : undefined;

  const setLayout = (layout: typeof snapshot.dashboard) => run(() => bridge.setDashboard(layout), { refresh: true });
  const moveWidget = (index: number, direction: -1 | 1) => {
    const target = index + direction;
    if (target < 0 || target >= snapshot.dashboard.length) return;
    const next = [...snapshot.dashboard];
    [next[index], next[target]] = [next[target], next[index]];
    void setLayout(next);
  };
  const toggleWidget = (index: number) => {
    const next = snapshot.dashboard.map((widget, position) => (position === index ? { ...widget, visible: !widget.visible } : widget));
    void setLayout(next);
  };
  const setAppearance = (patch: Partial<AppearanceSettings>) => run(() => bridge.setAppearance(patch), { refresh: true });

  const visibleWidgets = snapshot.dashboard.filter((widget) => widget.visible);

  const renderWidget = (widgetId: DashboardWidgetId) => {
    if (widgetId === "hero") {
      if (!featured) {
        return (
          <section key="hero" className="dash-hero card widget-full">
            <div className="dash-hero-content">
              <span className="badge badge-plum">Your library</span>
              <h2 className="dash-hero-title">Start with the games you already own.</h2>
              <p className="dash-hero-desc">Installed games appear from the scan on this PC. Connect Steam if you want owned games. Nexora keeps owned games, installed games, and game details separate from the start.</p>
              <div className="dash-hero-actions">
                <button type="button" className="btn btn-primary btn-lg" onClick={() => navigate("library")}>Open library</button>
              </div>
            </div>
          </section>
        );
      }
      return (
        <section key="hero" className="dash-hero card widget-full" aria-labelledby="featured-title">
          <div className="dash-hero-content">
            <div className="badge-row">
              <span className="badge badge-accent">Featured game</span>
              {featuredBacklog ? <span className="badge badge-plum">{BACKLOG_LABELS[featuredBacklog.status]}</span> : null}
              {featured.ownershipVerified ? <span className="badge badge-neutral">Ownership verified</span> : null}
            </div>
            <h2 className="dash-hero-title" id="featured-title">{featured.title}</h2>
            <p className="dash-hero-desc">{featured.description}</p>
            <p className="dash-hero-meta">
              {featured.developer ?? "Unknown developer"}
              {featured.releaseDate ? ` · ${featured.releaseDate.slice(0, 4)}` : ""}
              {featured.genres.length ? ` · ${featured.genres.slice(0, 3).join(" / ")}` : ""}
            </p>
            {featuredBacklog && featuredBacklog.progressPercent > 0 && featuredBacklog.status !== "completed" && featuredBacklog.status !== "hundred_percent" ? (
              <div className="dash-hero-progress">
                <div className="progress-track" aria-hidden="true"><span style={{ width: `${featuredBacklog.progressPercent}%` }} /></div>
                <span>{featuredBacklog.progressPercent}% through</span>
              </div>
            ) : null}
            <div className="dash-hero-actions">
              {featured.installed ? (
                <button type="button" className="btn btn-primary btn-lg" onClick={() => void launch(featured)} disabled={launchingId !== null}>
                  {launchingId === featured.id ? <LoaderCircle size={18} className="spin" aria-hidden="true" /> : <Play size={17} aria-hidden="true" />}
                  {snapshot.activeSession?.gameId === featured.id ? "Session running" : "Continue playing"}
                </button>
              ) : null}
              <button type="button" className="btn btn-secondary btn-lg" onClick={() => openGame(featured.id)}>
                View details
              </button>
            </div>
          </div>
          <div className="dash-hero-art cover-art" aria-hidden="true">
            <GameArtwork artKey={featured.artKey} accentColor={featured.accentColor} title={featured.title} coverUrl={featured.coverUrl} />
          </div>
        </section>
      );
    }
    if (widgetId === "continue") {
      return (
        <section key="continue" className="widget-full" aria-labelledby="continue-title">
          <div className="section-head">
            <div>
              <h2 className="section-title" id="continue-title">Jump back in</h2>
              <p className="section-sub">Installed games you played recently. Play time comes from sessions on this PC, not from the game itself.</p>
            </div>
            <button type="button" className="section-link" onClick={() => navigate("library")}>Open library</button>
          </div>
          {recent.length === 0 ? (
            <div className="empty-state">
              <div className="empty-icon"><CirclePlay size={20} aria-hidden="true" /></div>
              <h3>No play sessions yet</h3>
              <p>Launch an installed game from Nexora. It will show up here after your first play session.</p>
            </div>
          ) : (
            <div className="shelf" role="list">
              {recent.map((game) => (
                <div role="listitem" key={game.id}>
                  <ShelfCard
                    game={game}
                    meta={`${formatRelative(game.lastPlayedAt)} · ${formatPlaytime(game.totalPlaytimeSeconds)}`}
                    onOpen={openGame}
                    onLaunch={(item) => void launch(item)}
                    launching={launchingId === game.id}
                  />
                </div>
              ))}
            </div>
          )}
        </section>
      );
    }
    if (widgetId === "week") return <WeekWidget key="week" report={snapshot.playtime} />;
    if (widgetId === "backlog") return <BacklogWidget key="backlog" />;
    if (widgetId === "pulse") return <PulseWidget key="pulse" />;
    if (widgetId === "recent") {
      return (
        <section key="recent" className="widget-full" aria-labelledby="recent-title">
          <div className="section-head">
            <div>
              <h2 className="section-title" id="recent-title">Recently added</h2>
              <p className="section-sub">The newest arrivals in your unified library.</p>
            </div>
            <button type="button" className="section-link" onClick={() => navigate("library")}>Browse all {snapshot.games.length}</button>
          </div>
          {recentlyAdded.length === 0 ? (
            <div className="empty-state">
              <div className="empty-icon"><ListChecks size={20} aria-hidden="true" /></div>
              <h3>No games yet</h3>
              <p>Games installed on this PC show up here. Connect Steam only if you want owned games and Steam play time.</p>
            </div>
          ) : (
            <div className="shelf" role="list">
              {recentlyAdded.map((game) => (
                <div role="listitem" key={game.id}>
                  <ShelfCard game={game} meta={`Added ${formatRelative(game.createdAt)}`} onOpen={openGame} onLaunch={(item) => void launch(item)} launching={launchingId === game.id} />
                </div>
              ))}
            </div>
          )}
        </section>
      );
    }
    return (
      <section key="favorites" className="widget-full" aria-labelledby="favorites-title">
        <div className="section-head">
          <div>
            <h2 className="section-title" id="favorites-title">Favorites</h2>
            <p className="section-sub">The games you keep coming back to.</p>
          </div>
          <button type="button" className="section-link" onClick={() => navigate("library")}>Find favorites</button>
        </div>
        {favorites.length === 0 ? (
          <div className="empty-state">
            <div className="empty-icon"><Heart size={20} aria-hidden="true" /></div>
            <h3>No favorites yet</h3>
            <p>Open any game and press Favorite. Favorites sync with your account.</p>
          </div>
        ) : (
          <div className="shelf" role="list">
            {favorites.map((game) => (
              <div role="listitem" key={game.id}>
                <ShelfCard game={game} meta={game.totalPlaytimeSeconds > 0 ? `${formatPlaytime(game.totalPlaytimeSeconds)} played` : "Owned"} onOpen={openGame} onLaunch={(item) => void launch(item)} launching={launchingId === game.id} />
              </div>
            ))}
          </div>
        )}
      </section>
    );
  };

  return (
    <div className="page dashboard-page">
      <header className="page-header">
        <div className="page-header-copy">
          <h1 className="page-title">Welcome back, {firstName}</h1>
          <p className="page-desc">
            {dateLabel} · {snapshot.backlog.stats.active} active in your backlog · {formatPlaytime(snapshot.playtime.summary.weekSeconds)} detected this week.
          </p>
        </div>
        <div className="page-actions">
          <button type="button" className="btn btn-secondary" onClick={() => setCustomizing((value) => !value)} aria-expanded={customizing} aria-controls="dashboard-customize">
            <SlidersHorizontal size={16} aria-hidden="true" />
            {customizing ? "Close customization" : "Customize"}
          </button>
        </div>
      </header>

      <SteamKeyCard />

      {customizing ? (
        <section className="panel customize-panel" id="dashboard-customize" aria-label="Customize dashboard">
          <div className="customize-head">
            <div>
              <h2 className="panel-title">Customize dashboard</h2>
              <p className="panel-sub">Changes save immediately. Reorder widgets, change what leads, and tune the backdrop.</p>
            </div>
            <button type="button" className="btn btn-primary btn-sm" onClick={() => setCustomizing(false)}>Done</button>
          </div>
          <div className="customize-grid">
            <div className="customize-block">
              <h3>Widgets</h3>
              <p className="field-hint" style={{ marginTop: 0, marginBottom: 10 }}>Hide what you do not need, or move a widget up and down.</p>
              <ul className="widget-list">
                {snapshot.dashboard.map((widget, index) => (
                  <li key={widget.id} className={widget.visible ? "" : "is-hidden"}>
                    <span className="widget-order mono">{String(index + 1).padStart(2, "0")}</span>
                    <span className="widget-name">{WIDGET_LABELS[widget.id]}</span>
                    <button type="button" className="icon-button bordered widget-move" aria-label={`Move ${WIDGET_LABELS[widget.id]} up`} title="Move up" onClick={() => moveWidget(index, -1)} disabled={index === 0}>
                      <ArrowUp size={14} aria-hidden="true" />
                    </button>
                    <button type="button" className="icon-button bordered widget-move" aria-label={`Move ${WIDGET_LABELS[widget.id]} down`} title="Move down" onClick={() => moveWidget(index, 1)} disabled={index === snapshot.dashboard.length - 1}>
                      <ArrowDown size={14} aria-hidden="true" />
                    </button>
                    <button type="button" className="switch" role="switch" aria-checked={widget.visible} aria-label={`Show ${WIDGET_LABELS[widget.id]}`} onClick={() => toggleWidget(index)}>
                      <span className="sr-only">{widget.visible ? <Eye size={14} /> : <EyeOff size={14} />}</span>
                    </button>
                  </li>
                ))}
              </ul>
            </div>
            <div className="customize-block">
              <h3>Look &amp; feel</h3>
              <div className="form-stack" style={{ marginTop: 10 }}>
                <div>
                  <label className="field-label" htmlFor="customize-featured">Featured game</label>
                  <select id="customize-featured" className="select" value={featured?.id ?? ""} onChange={(event) => void run(() => bridge.setFeaturedGame(event.target.value), { refresh: true })}>
                    {snapshot.games.map((game) => (
                      <option key={game.id} value={game.id}>{game.title}</option>
                    ))}
                  </select>
                  <p className="field-hint">The hero above uses this game’s artwork and description.</p>
                </div>
                <div>
                  <span className="field-label">Background</span>
                  <div className="segmented" role="group" aria-label="Dashboard background">
                    {([
                      ["ambient", "Ambient"],
                      ["plum", "Plum"],
                      ["graphite", "Graphite"],
                      ["none", "Flat"],
                    ] as Array<[AppearanceSettings["background"], string]>).map(([value, label]) => (
                      <button key={value} type="button" aria-pressed={snapshot.appearance.background === value} onClick={() => void setAppearance({ background: value })}>
                        {label}
                      </button>
                    ))}
                  </div>
                </div>
                <div>
                  <span className="field-label">Card density</span>
                  <div className="segmented" role="group" aria-label="Card density">
                    {(["comfortable", "compact"] as const).map((value) => (
                      <button key={value} type="button" aria-pressed={snapshot.appearance.cardDensity === value} onClick={() => void setAppearance({ cardDensity: value })}>
                        {value === "comfortable" ? "Comfortable" : "Compact"}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="switch-row">
                  <div className="switch-row-copy">
                    <strong>Reduce motion</strong>
                    <span>Removes entrance and hover movement beyond a simple fade.</span>
                  </div>
                  <button type="button" className="switch" role="switch" aria-checked={snapshot.appearance.reduceMotion} aria-label="Reduce motion" onClick={() => void setAppearance({ reduceMotion: !snapshot.appearance.reduceMotion })} />
                </div>
                <div className="callout">
                  <Layers size={15} aria-hidden="true" />
                  <span>Want a different palette? <button type="button" className="text-link" onClick={() => navigate("themes")}>Browse themes</button> or import a community theme.</span>
                </div>
              </div>
            </div>
          </div>
        </section>
      ) : null}

      {visibleWidgets.length === 0 ? (
        <div className="empty-state">
          <div className="empty-icon"><ListChecks size={20} aria-hidden="true" /></div>
          <h3>Every widget is hidden</h3>
          <p>Open Customize to bring back the sections you want on your dashboard.</p>
          <button type="button" className="btn btn-primary" onClick={() => setCustomizing(true)}>Customize dashboard</button>
        </div>
      ) : (
        <div className="dash-widgets">{visibleWidgets.map((widget) => renderWidget(widget.id))}</div>
      )}
    </div>
  );
}
