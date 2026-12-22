import {
  ArrowUpRight,
  CircleAlert,
  Heart,
  Info,
  KeyRound,
  LayoutGrid,
  ListChecks,
  LoaderCircle,
  Monitor,
  Play,
  Plus,
  RefreshCw,
  Rows3,
  Search,
  ShieldCheck,
  X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { GameArtwork } from "../components/GameArtwork";
import { Modal } from "../components/Modal";
import { useElementSize } from "../hooks/useElementSize";
import { formatPlaytime } from "../lib/format";
import { countUnresolvedSteamGames } from "../lib/steam";
import { computeVirtualGrid, columnsForWidth } from "../lib/virtual";
import { PLATFORM_LABELS, PLATFORM_SHORT } from "../data/platforms";
import type { GameSummary, Platform, PlatformPresence, ScanReport } from "../types";
import { useApp, useSnapshot } from "../state/AppContext";

type QuickFilter = "all" | "installed" | "verified" | "favorites";
type SortMode = "title" | "recent" | "playtime" | "added";

function PlatformBadges({ presences }: { presences: PlatformPresence[] }) {
  if (presences.length === 0) return null;
  return (
    <span className="platform-badges">
      {presences.map((presence) => {
        const detail = `${PLATFORM_SHORT[presence.platform]} · ${presence.ownershipVerified ? "ownership verified" : "ownership unverified"}${presence.installed ? " · installed on this device" : ""}`;
        return (
          <span key={presence.platform} className="platform-badge" title={detail} aria-label={detail}>
            {PLATFORM_SHORT[presence.platform].slice(0, 3).toUpperCase()}
          </span>
        );
      })}
    </span>
  );
}

function GameCard({
  game,
  onOpen,
  onLaunch,
  onFavorite,
  launching,
}: {
  game: GameSummary;
  onOpen: (id: string) => void;
  onLaunch: (game: GameSummary) => void;
  onFavorite: (game: GameSummary) => void;
  launching: boolean;
}) {
  return (
    <article className="game-card" role="listitem">
      <button type="button" className="game-card-main" onClick={() => onOpen(game.id)} aria-label={`Open ${game.title}. ${game.installed ? "Installed" : "Not installed"}${game.ownershipVerified ? ", ownership verified" : ""}.`}>
        <span className="cover-art game-cover">
          <GameArtwork artKey={game.artKey} accentColor={game.accentColor} title={game.title} coverUrl={game.coverUrl} />
        </span>
        <span className="game-body">
          <span className="game-title">{game.title}</span>
          <span className="game-meta">
            <span className="game-meta-left">
              <PlatformBadges presences={game.platforms} />
              {game.genres[0] ? <span className="game-genre">{game.genres[0]}</span> : null}
            </span>
            {game.totalPlaytimeSeconds > 0 ? <span className="game-hours mono">{formatPlaytime(game.totalPlaytimeSeconds)}</span> : null}
          </span>
        </span>
      </button>
      <div className="game-cover-flags">
        {game.ownershipVerified ? (
          <span className="cover-flag verified" title="Ownership verified">
            <ShieldCheck size={13} aria-hidden="true" />
            <span className="sr-only">Ownership verified</span>
          </span>
        ) : null}
        {game.installed ? (
          <span className="cover-flag installed" title="Installed on this device">
            <Monitor size={13} aria-hidden="true" />
            <span className="sr-only">Installed on this device</span>
          </span>
        ) : null}
      </div>
      <button
        type="button"
        className={`icon-button bordered game-fav${game.favorite ? " is-favorite" : ""}`}
        aria-pressed={game.favorite}
        aria-label={game.favorite ? `Remove ${game.title} from favorites` : `Add ${game.title} to favorites`}
        title={game.favorite ? "Remove from favorites" : "Add to favorites"}
        onClick={() => onFavorite(game)}
      >
        <Heart size={15} fill={game.favorite ? "currentColor" : "none"} aria-hidden="true" />
      </button>
      {game.installed ? (
        <button type="button" className="icon-button game-launch" onClick={() => onLaunch(game)} disabled={launching} aria-label={`Launch ${game.title}`} title="Launch game">
          {launching ? <LoaderCircle size={15} className="spin" aria-hidden="true" /> : <Play size={15} aria-hidden="true" />}
        </button>
      ) : null}
    </article>
  );
}

function GameListRow({
  game,
  onOpen,
  onLaunch,
  onFavorite,
  launching,
}: {
  game: GameSummary;
  onOpen: (id: string) => void;
  onLaunch: (game: GameSummary) => void;
  onFavorite: (game: GameSummary) => void;
  launching: boolean;
}) {
  return (
    <article className="game-list-row" role="listitem">
      <button type="button" className="game-list-open" onClick={() => onOpen(game.id)} aria-label={`Open ${game.title}`}>
        <span className="cover-art game-list-art">
          <GameArtwork artKey={game.artKey} accentColor={game.accentColor} title={game.title} coverUrl={game.coverUrl} />
        </span>
        <span className="game-list-copy">
          <strong>{game.title}</strong>
          <span className="game-list-sub">
            <PlatformBadges presences={game.platforms} />
            <span>{[game.genres.slice(0, 2).join(" · "), game.developer].filter(Boolean).join(" — ") || "No details yet"}</span>
          </span>
        </span>
      </button>
      <div className="game-list-facts">
        {game.ownershipVerified ? (
          <span className="badge badge-accent">
            <ShieldCheck size={12} aria-hidden="true" /> Verified
          </span>
        ) : (
          <span className="badge badge-neutral">Unverified</span>
        )}
        <span className={`badge ${game.installed ? "badge-success" : "badge-neutral"}`}>{game.installed ? "Installed" : "Not installed"}</span>
      </div>
      <span className="game-list-hours mono">{game.totalPlaytimeSeconds > 0 ? formatPlaytime(game.totalPlaytimeSeconds) : "—"}</span>
      <div className="game-list-actions">
        <button type="button" className={`icon-button bordered${game.favorite ? " is-favorite" : ""}`} aria-pressed={game.favorite} aria-label={game.favorite ? `Remove ${game.title} from favorites` : `Add ${game.title} to favorites`} onClick={() => onFavorite(game)} title={game.favorite ? "Remove from favorites" : "Add to favorites"}>
          <Heart size={15} fill={game.favorite ? "currentColor" : "none"} aria-hidden="true" />
        </button>
        {game.installed ? (
          <button type="button" className="icon-button bordered" onClick={() => onLaunch(game)} disabled={launching} aria-label={`Launch ${game.title}`} title="Launch game">
            {launching ? <LoaderCircle size={15} className="spin" aria-hidden="true" /> : <Play size={15} aria-hidden="true" />}
          </button>
        ) : null}
      </div>
    </article>
  );
}

function ScanDialog({ onClose }: { onClose: () => void }) {
  const snapshot = useSnapshot();
  const { bridge, refresh, toast, navigate } = useApp();
  const [busyPlatform, setBusyPlatform] = useState<Platform | null>(null);
  const [reports, setReports] = useState<Partial<Record<Platform, ScanReport>>>({});
  const [errors, setErrors] = useState<Partial<Record<Platform, string>>>({});

  const scan = async (platform: Platform) => {
    if (busyPlatform) return;
    setBusyPlatform(platform);
    setErrors((current) => ({ ...current, [platform]: undefined }));
    try {
      const report = await bridge.scanPlatform(platform);
      setReports((current) => ({ ...current, [platform]: report }));
      await refresh();
      toast(`Scan finished. ${report.installations} installed ${report.installations === 1 ? "game" : "games"} found.`, "success");
    } catch (error) {
      setErrors((current) => ({ ...current, [platform]: error instanceof Error ? error.message : "Scan failed." }));
    } finally {
      setBusyPlatform(null);
    }
  };

  const platforms = snapshot.platforms.filter((platform) => platform.platform !== "manual");

  return (
    <Modal
      open
      onClose={onClose}
      title="Platforms & scans"
      description="See what each platform can do on this PC. Nexora never reads other apps' data secretly, and never asks for a platform password."
      footer={
        <button type="button" className="btn btn-secondary" onClick={onClose}>
          Done
        </button>
      }
    >
      <div className="scan-list">
        {platforms.map((descriptor) => {
          const platform = descriptor.platform;
          const report = reports[platform];
          const error = errors[platform];
          const planned = descriptor.integrationStatus === "planned";
          return (
            <section className="scan-platform" key={platform} aria-labelledby={`scan-${platform}-title`}>
              <div className="scan-platform-head">
                <div>
                  <h3 id={`scan-${platform}-title`}>{PLATFORM_LABELS[platform]}</h3>
                  <p>{descriptor.summary}</p>
                </div>
                <span className={`badge ${descriptor.integrationStatus === "available" ? "badge-accent" : descriptor.integrationStatus === "local_only" ? "badge-plum" : "badge-neutral"}`}>
                  {descriptor.integrationStatus === "available" ? "Available" : descriptor.integrationStatus === "local_only" ? "Installed games" : "Planned"}
                </span>
              </div>
              <div className="scan-platform-foot">
                {!planned ? (
                  <button type="button" className="btn btn-secondary btn-sm" onClick={() => void scan(platform)} disabled={busyPlatform !== null}>
                    {busyPlatform === platform ? <LoaderCircle size={14} className="spin" aria-hidden="true" /> : <RefreshCw size={14} aria-hidden="true" />}
                    {busyPlatform === platform ? "Scanning…" : "Scan this device"}
                  </button>
                ) : (
                  <span className="field-hint" style={{ marginTop: 0 }}>Not available in this release.</span>
                )}
                {descriptor.integrationStatus === "local_only" ?                   <span className="field-hint" style={{ marginTop: 0 }}>Nexora can find installed games for this platform. It cannot check owned games.</span> : null}
              </div>
              {report ? (
                <div className="callout accent scan-result" role="status">
                  <Info size={15} aria-hidden="true" />
                  <span>
                    <strong>{report.discovered} games</strong> found. <strong>{report.installations}</strong> are installed.
                    {report.warnings.length ? ` ${report.warnings.join(" ")}` : ""}
                  </span>
                </div>
              ) : null}
              {error ? (
                <div className="callout danger scan-result" role="alert">
                  <CircleAlert size={15} aria-hidden="true" />
                  <span>{error}</span>
                </div>
              ) : null}
            </section>
          );
        })}

        <section className="scan-platform scan-steam" aria-labelledby="steam-verify-title">
          <div className="scan-platform-head">
            <div>
              <h3 id="steam-verify-title">Steam owned games (optional)</h3>
              <p>
                Installed Steam games appear from the scan on this PC without a key. Connect Steam to add owned games and Steam play time. A Steam key
                is an optional other way. The key is read-only, never asks for your Steam password, and stays safe on this PC — never in logs or sync.
              </p>
            </div>
            <span className="badge badge-plum">Optional</span>
          </div>
          <div className="scan-platform-foot">
            <button
              type="button"
              className="btn btn-secondary btn-sm"
              onClick={() => {
                onClose();
                navigate("settings");
              }}
            >
              <KeyRound size={14} aria-hidden="true" /> Open Steam setup
            </button>
            <span className="field-hint" style={{ marginTop: 0 }}>Settings &gt; Steam has a short 3-step guide.</span>
          </div>
        </section>
      </div>
    </Modal>
  );
}

function AddGameDialog({ onClose }: { onClose: () => void }) {
  const { bridge, run } = useApp();
  const [title, setTitle] = useState("");
  const [installPath, setInstallPath] = useState("");
  const [executablePath, setExecutablePath] = useState("");
  const [launchUri, setLaunchUri] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (busy) return;
    setError(null);
    if (!title.trim()) {
      setError("Enter a title.");
      return;
    }
    if (!installPath.trim()) {
      setError("Enter the installation folder on this device.");
      return;
    }
    if (!executablePath.trim() && !launchUri.trim()) {
      setError("Enter a game file or a launch link.");
      return;
    }
    setBusy(true);
    const result = await run(
      () =>
        bridge.addManualGame({
          title: title.trim(),
          installPath: installPath.trim(),
          executablePath: executablePath.trim() || undefined,
          launchUri: launchUri.trim() || undefined,
        }),
      { success: `${title.trim()} was added to your library. It stays unverified.` },
    );
    setBusy(false);
    if (result !== null) onClose();
  };

  return (
    <Modal
      open
      onClose={onClose}
      title="Add a game by hand"
      description="For games you own outside connected platforms. Hand-added games are marked unverified and never claim to come from a platform."
      footer={
        <>
          <button type="button" className="btn btn-ghost" onClick={onClose} disabled={busy}>Cancel</button>
          <button type="submit" form="add-game-form" className="btn btn-primary" disabled={busy}>
            {busy ? <LoaderCircle size={15} className="spin" aria-hidden="true" /> : <Plus size={15} aria-hidden="true" />}
            Add game
          </button>
        </>
      }
    >
      <form id="add-game-form" className="form-stack" onSubmit={submit} noValidate>
        <div>
          <label className="field-label" htmlFor="manual-title">Title</label>
          <input id="manual-title" className="input" value={title} onChange={(event) => setTitle(event.target.value)} placeholder="Game title" maxLength={140} disabled={busy} data-autofocus />
        </div>
        <div>
          <label className="field-label" htmlFor="manual-path">Installation folder</label>
          <input id="manual-path" className="input mono" value={installPath} onChange={(event) => setInstallPath(event.target.value)} placeholder="/home/you/Games/My Game" spellCheck={false} disabled={busy} />
          <p className="field-hint">Saved only on this PC and never synced. Other devices will not see this folder.</p>
        </div>
        <div className="form-row">
          <div>
            <label className="field-label" htmlFor="manual-exe">Game file <span className="faint">(optional)</span></label>
            <input id="manual-exe" className="input mono" value={executablePath} onChange={(event) => setExecutablePath(event.target.value)} placeholder="/home/you/Games/My Game/game" spellCheck={false} disabled={busy} />
          </div>
          <div>
            <label className="field-label" htmlFor="manual-uri">Launch link <span className="faint">(optional)</span></label>
            <input id="manual-uri" className="input mono" value={launchUri} onChange={(event) => setLaunchUri(event.target.value)} placeholder="steam://rungameid/…" spellCheck={false} disabled={busy} />
          </div>
        </div>
        <p className="field-hint">Only Steam, Epic Games, GOG, Ubisoft Connect, and Battle.net launch links are accepted. Nexora starts game files directly, so command text is never run.</p>
        {error ? (
          <div className="field-error" role="alert">
            <CircleAlert size={15} aria-hidden="true" /> {error}
          </div>
        ) : null}
      </form>
    </Modal>
  );
}

function NewCollectionDialog({ onClose }: { onClose: () => void }) {
  const { bridge, run } = useApp();
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [color, setColor] = useState("#C5F36A");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const colors = ["#C5F36A", "#A58BFF", "#9AA8FF", "#F2C66D", "#FF9D6C", "#7EE0D0"];

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (busy) return;
    if (!name.trim()) {
      setError("Enter a collection name.");
      return;
    }
    setError(null);
    setBusy(true);
    const result = await run(() => bridge.createCollection(name.trim(), description.trim() || null, color), { success: `Collection “${name.trim()}” created. Add games from any game’s details.` });
    setBusy(false);
    if (result !== null) onClose();
  };

  return (
    <Modal
      open
      onClose={onClose}
      title="New collection"
      description="Collections are for your own organization. Adding a game never changes whether you own it."
      footer={
        <>
          <button type="button" className="btn btn-ghost" onClick={onClose} disabled={busy}>Cancel</button>
          <button type="submit" form="new-collection-form" className="btn btn-primary" disabled={busy}>
            {busy ? <LoaderCircle size={15} className="spin" aria-hidden="true" /> : <Plus size={15} aria-hidden="true" />}
            Create collection
          </button>
        </>
      }
    >
      <form id="new-collection-form" className="form-stack" onSubmit={submit} noValidate>
        <div>
          <label className="field-label" htmlFor="collection-name">Name</label>
          <input id="collection-name" className="input" value={name} onChange={(event) => setName(event.target.value)} placeholder="Sunday co-op" maxLength={80} disabled={busy} data-autofocus />
        </div>
        <div>
          <label className="field-label" htmlFor="collection-desc">Description <span className="faint">(optional)</span></label>
          <input id="collection-desc" className="input" value={description} onChange={(event) => setDescription(event.target.value)} placeholder="What belongs here?" maxLength={200} disabled={busy} />
        </div>
        <div>
          <span className="field-label">Color</span>
          <div className="color-row" role="group" aria-label="Collection color">
            {colors.map((swatch) => (
              <button key={swatch} type="button" className={`color-swatch${color === swatch ? " active" : ""}`} style={{ background: swatch }} aria-label={`Use color ${swatch}`} aria-pressed={color === swatch} onClick={() => setColor(swatch)} />
            ))}
          </div>
        </div>
        {error ? (
          <div className="field-error" role="alert">
            <CircleAlert size={15} aria-hidden="true" /> {error}
          </div>
        ) : null}
      </form>
    </Modal>
  );
}

export function LibraryPage() {
  const snapshot = useSnapshot();
  const { bridge, run, refresh, toast, openGame, navigate } = useApp();
  const [query, setQuery] = useState("");
  const [quick, setQuick] = useState<QuickFilter>("all");
  const [platform, setPlatform] = useState<Platform | "all">("all");
  const [genre, setGenre] = useState("all");
  const [collectionId, setCollectionId] = useState<string | "all">("all");
  const [sort, setSort] = useState<SortMode>("title");
  const [view, setView] = useState<"grid" | "list">("grid");
  const [scanOpen, setScanOpen] = useState(false);
  const [addOpen, setAddOpen] = useState(false);
  const [collectionOpen, setCollectionOpen] = useState(false);
  const [scrollTop, setScrollTop] = useState(0);
  const [launchingId, setLaunchingId] = useState<string | null>(null);
  const [setScrollNode, size, scrollNode] = useElementSize<HTMLDivElement>();
  const searchRef = useRef<HTMLInputElement>(null);

  const genres = useMemo(() => [...new Set(snapshot.games.flatMap((game) => game.genres))].sort((a, b) => a.localeCompare(b)), [snapshot.games]);
  const platformOptions = useMemo(() => [...new Set(snapshot.games.flatMap((game) => game.platforms.map((presence) => presence.platform)))], [snapshot.games]);
  const selectedCollection = collectionId === "all" ? null : snapshot.collections.find((collection) => collection.id === collectionId) ?? null;

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    const list = snapshot.games.filter((game) => {
      if (quick === "installed" && !game.installed) return false;
      if (quick === "verified" && !game.ownershipVerified) return false;
      if (quick === "favorites" && !game.favorite) return false;
      if (platform !== "all" && !game.platforms.some((presence) => presence.platform === platform)) return false;
      if (genre !== "all" && !game.genres.some((item) => item.toLowerCase() === genre)) return false;
      if (selectedCollection && !selectedCollection.gameIds.includes(game.id)) return false;
      if (needle) {
        const haystack = [game.title, game.developer ?? "", game.publisher ?? "", ...game.genres].join(" ").toLowerCase();
        if (!haystack.includes(needle)) return false;
      }
      return true;
    });
    const sorted = [...list];
    switch (sort) {
      case "recent":
        sorted.sort((a, b) => (b.lastPlayedAt ?? "").localeCompare(a.lastPlayedAt ?? "") || a.title.localeCompare(b.title));
        break;
      case "playtime":
        sorted.sort((a, b) => b.totalPlaytimeSeconds - a.totalPlaytimeSeconds || a.title.localeCompare(b.title));
        break;
      case "added":
        sorted.sort((a, b) => b.createdAt.localeCompare(a.createdAt) || a.title.localeCompare(b.title));
        break;
      default:
        sorted.sort((a, b) => a.title.localeCompare(b.title));
    }
    return sorted;
  }, [snapshot.games, quick, platform, genre, selectedCollection, query, sort]);

  useEffect(() => {
    if (scrollNode) scrollNode.scrollTop = 0;
    setScrollTop(0);
  }, [query, quick, platform, genre, collectionId, sort, view, scrollNode]);

  useEffect(() => {
    if (collectionId !== "all" && !snapshot.collections.some((collection) => collection.id === collectionId)) {
      setCollectionId("all");
    }
  }, [collectionId, snapshot.collections]);

  const gap = 18;
  const minCard = snapshot.appearance.cardDensity === "compact" ? 172 : 202;
  const columns = view === "grid" ? columnsForWidth(Math.max(0, size.width - 8), minCard, gap) : 1;
  const cardWidth = view === "grid" && columns > 0 ? Math.max(120, (Math.max(0, size.width - 8) - gap * (columns - 1)) / columns) : 560;
  const rowHeight = view === "grid" ? Math.round(cardWidth * 1.24 + (snapshot.appearance.cardDensity === "compact" ? 68 : 76)) : 86;
  const rowGap = view === "grid" ? 20 : 10;
  const windowed = computeVirtualGrid({
    itemCount: filtered.length,
    columns,
    rowHeight,
    rowGap,
    scrollTop,
    viewportHeight: size.height || 720,
    overscanRows: 2,
  });

  const hasActiveFilters = query.trim() !== "" || quick !== "all" || platform !== "all" || genre !== "all" || collectionId !== "all";

  const clearFilters = () => {
    setQuery("");
    setQuick("all");
    setPlatform("all");
    setGenre("all");
    setCollectionId("all");
  };

  const launch = async (game: GameSummary) => {
    if (launchingId) return;
    setLaunchingId(game.id);
    try {
      await bridge.launchGame(game.id);
      await refresh();
      toast(snapshot.mode === "preview" ? "Preview session started. Nothing was launched on this PC." : `Launch requested for ${game.title}. Play time starts when the game opens.`, "success");
    } catch (error) {
      toast(error instanceof Error ? error.message : "The game could not be launched.", "error");
    } finally {
      setLaunchingId(null);
    }
  };

  const toggleFavorite = async (game: GameSummary) => {
    const next = !game.favorite;
    await run(() => bridge.setFavorite(game.id, next), { success: next ? `${game.title} added to favorites.` : `${game.title} removed from favorites.` });
  };

  const visibleGames = filtered.slice(windowed.startIndex, windowed.endIndex);
  const steamAccount = snapshot.platformAccounts.find((account) => account.platform === "steam" && account.connectionState === "connected") ?? null;
  const unresolvedSteamGames = countUnresolvedSteamGames(snapshot.games);

  return (
    <div className="page library-page">
      <header className="page-header">
        <div className="page-header-copy">
          <h1 className="page-title">Library</h1>
          <p className="page-desc">Games installed on this PC and owned games from Steam if you connect it. These are kept separate. {snapshot.games.length} games in your library.</p>
        </div>
        <div className="page-actions">
          <button type="button" className="btn btn-secondary" onClick={() => setScanOpen(true)}>
            <RefreshCw size={15} aria-hidden="true" /> Scan platforms
          </button>
          <button type="button" className="btn btn-primary" onClick={() => setAddOpen(true)}>
            <Plus size={16} aria-hidden="true" /> Add a game
          </button>
        </div>
      </header>

      {snapshot.games.length === 0 ? (
        <div className="empty-state">
          <div className="empty-icon"><ListChecks size={20} aria-hidden="true" /></div>
          <h3>No games in your library yet</h3>
          <p>Games installed on this PC show up here. Connect Steam only if you want owned games and Steam play time.</p>
          <div className="empty-actions">
            <button type="button" className="btn btn-primary" onClick={() => setScanOpen(true)}>Scan platforms</button>
            <button type="button" className="btn btn-secondary" onClick={() => setAddOpen(true)}>Add a game</button>
            <button type="button" className="btn btn-ghost" onClick={() => navigate("settings")}>Connect Steam</button>
          </div>
        </div>
      ) : (
        <>
          <div className="callout library-sources" role="status">
            <Info size={15} aria-hidden="true" />
            <span>
              <strong>Installed games</strong> come from scans of Steam, Epic Games, GOG, EA app, Ubisoft Connect, Battle.net, Rockstar Games Launcher, Amazon Games, itch.io, and Xbox app / Microsoft Store on this PC.{" "}
              {steamAccount ? (
                <>
                  <strong>Steam account:</strong> {steamAccount.displayName ?? "Connected"} · {steamAccount.verifiedGames} owned{" "}
                  {steamAccount.verifiedGames === 1 ? "game" : "games"} added.{" "}
                  {unresolvedSteamGames > 0 ? (
                    <span className="library-steam-note" role="status">
                      Steam did not return names for {unresolvedSteamGames} owned {unresolvedSteamGames === 1 ? "game" : "games"}. They show as “Steam game”. Check your internet connection, then press Refresh now in Settings → Steam.
                    </span>
                  ) : null}
                </>
              ) : (
                <>
                  Steam owned games are not added yet.{" "}
                  <button type="button" className="text-link" onClick={() => navigate("settings")}>Connect Steam</button>
                </>
              )}
            </span>
          </div>
          <section className="panel library-controls" aria-label="Library filters">
            <div className="library-search-row">
              <div className="input-wrap library-search">
                <Search size={16} aria-hidden="true" />
                <input ref={searchRef} type="search" className="input" value={query} onChange={(event) => setQuery(event.target.value)} placeholder="Search titles, studios, genres…" aria-label="Search your library" />
                {query ? (
                  <button type="button" className="icon-button input-clear" aria-label="Clear search" onClick={() => { setQuery(""); searchRef.current?.focus(); }}>
                    <X size={14} aria-hidden="true" />
                  </button>
                ) : null}
              </div>
              <div className="chip-row library-quick" role="group" aria-label="Quick filters">
                {([
                  ["all", "All games"],
                  ["installed", "Installed"],
                  ["verified", "Verified"],
                  ["favorites", "Favorites"],
                ] as Array<[QuickFilter, string]>).map(([value, label]) => (
                  <button key={value} type="button" className="chip" aria-pressed={quick === value} onClick={() => setQuick(value)}>
                    {label}
                  </button>
                ))}
              </div>
              <div className="segmented view-toggle" role="group" aria-label="Layout">
                <button type="button" aria-pressed={view === "grid"} aria-label="Grid view" title="Grid view" onClick={() => setView("grid")}>
                  <LayoutGrid size={15} aria-hidden="true" />
                </button>
                <button type="button" aria-pressed={view === "list"} aria-label="List view" title="List view" onClick={() => setView("list")}>
                  <Rows3 size={15} aria-hidden="true" />
                </button>
              </div>
            </div>

            <div className="library-filter-row">
              <label className="filter-field">
                <span>Platform</span>
                <select className="select select-sm" value={platform} onChange={(event) => setPlatform(event.target.value as Platform | "all")}>
                  <option value="all">Any platform</option>
                  {platformOptions.map((value) => (
                    <option key={value} value={value}>{PLATFORM_LABELS[value]}</option>
                  ))}
                </select>
              </label>
              <label className="filter-field">
                <span>Genre</span>
                <select className="select select-sm" value={genre} onChange={(event) => setGenre(event.target.value)}>
                  <option value="all">All genres</option>
                  {genres.map((value) => (
                    <option key={value} value={value}>{value}</option>
                  ))}
                </select>
              </label>
              <label className="filter-field">
                <span>Sort by</span>
                <select className="select select-sm" value={sort} onChange={(event) => setSort(event.target.value as SortMode)}>
                  <option value="title">Title A–Z</option>
                  <option value="recent">Recently played</option>
                  <option value="playtime">Most played</option>
                  <option value="added">Recently added</option>
                </select>
              </label>
              <div className="library-result-count" role="status" aria-live="polite">
                <strong className="numeric">{filtered.length}</strong> of {snapshot.games.length} games
                {hasActiveFilters ? (
                  <button type="button" className="section-link clear-filters" onClick={clearFilters}>
                    Clear filters
                  </button>
                ) : null}
              </div>
            </div>

            <div className="collection-row" role="group" aria-label="Collections">
              <button type="button" className="chip collection-chip" aria-pressed={collectionId === "all"} onClick={() => setCollectionId("all")}>
                All collections <span className="chip-count">{snapshot.games.length}</span>
              </button>
              {snapshot.collections.map((collection) => (
                <button key={collection.id} type="button" className="chip collection-chip" aria-pressed={collectionId === collection.id} onClick={() => setCollectionId(collection.id)}>
                  <span className="collection-dot" style={{ background: collection.color ?? "var(--nx-accent)" }} aria-hidden="true" />
                  {collection.name} <span className="chip-count">{collection.gameIds.length}</span>
                </button>
              ))}
              <button type="button" className="chip collection-add" onClick={() => setCollectionOpen(true)}>
                <Plus size={14} aria-hidden="true" /> New collection
              </button>
            </div>
          </section>

          <div
            className={`library-scroller${view === "list" ? " is-list" : ""}`}
            ref={setScrollNode}
            onScroll={(event) => setScrollTop(event.currentTarget.scrollTop)}
            tabIndex={0}
            role="region"
            aria-label={`Library results, ${filtered.length} games`}
          >
            {filtered.length === 0 ? (
              <div className="empty-state library-empty">
                <div className="empty-icon"><Search size={20} aria-hidden="true" /></div>
                <h3>{selectedCollection && selectedCollection.gameIds.length === 0 ? `“${selectedCollection.name}” is empty` : "No games match these filters"}</h3>
                <p>
                  {selectedCollection && selectedCollection.gameIds.length === 0
                    ? "Open any game and add it to this collection from the Collections section."
                    : "Try a different search, platform, or filter. Ownership and installation are separate, so “Verified” shows only Steam games checked with Connect Steam or a Steam key."}
                </p>
                <button type="button" className="btn btn-secondary" onClick={clearFilters}>Show all games</button>
              </div>
            ) : (
              <>
                <div className="virtual-canvas" style={{ height: windowed.totalHeight }}>
                  <div
                    className={view === "grid" ? "virtual-grid" : "virtual-list"}
                    role="list"
                    style={
                      view === "grid"
                        ? {
                            transform: `translateY(${windowed.offsetTop}px)`,
                            gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`,
                            columnGap: gap,
                            rowGap,
                          }
                        : { transform: `translateY(${windowed.offsetTop}px)`, rowGap }
                    }
                  >
                    {visibleGames.map((game) =>
                      view === "grid" ? (
                        <GameCard key={game.id} game={game} onOpen={openGame} onLaunch={(item) => void launch(item)} onFavorite={(item) => void toggleFavorite(item)} launching={launchingId === game.id} />
                      ) : (
                        <GameListRow key={game.id} game={game} onOpen={openGame} onLaunch={(item) => void launch(item)} onFavorite={(item) => void toggleFavorite(item)} launching={launchingId === game.id} />
                      ),
                    )}
                  </div>
                </div>
                <p className="virtual-note faint">
                  <ArrowUpRight size={12} aria-hidden="true" /> Showing {visibleGames.length} of {filtered.length} games.
                </p>
              </>
            )}
          </div>
        </>
      )}

      {scanOpen ? <ScanDialog onClose={() => setScanOpen(false)} /> : null}
      {addOpen ? <AddGameDialog onClose={() => setAddOpen(false)} /> : null}
      {collectionOpen ? <NewCollectionDialog onClose={() => setCollectionOpen(false)} /> : null}
    </div>
  );
}
