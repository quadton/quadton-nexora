import {
  CircleAlert,
  Heart,
  Info,
  Layers,
  LoaderCircle,
  Monitor,
  Play,
  Plus,
  Save,
  ShieldCheck,
  Square,
  Trash2,
  X,
} from "lucide-react";
import { useEffect, useState, type FormEvent } from "react";
import { formatDate, formatPlaytime, formatRelative } from "../lib/format";
import { PLATFORM_SHORT } from "../data/platforms";
import { BACKLOG_LABELS, BACKLOG_STATUSES, type BacklogStatus, type GameDetail, type LaunchMethod } from "../types";
import { useApp, useSnapshot } from "../state/AppContext";
import { GameArtwork } from "./GameArtwork";
import { Modal } from "./Modal";

function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : "Something went wrong. Try again.";
}

export function GameDetailSheet() {
  const { selectedGameId, closeGame, bridge, run, refresh, toast, navigate } = useApp();
  const snapshot = useSnapshot();
  const summary = selectedGameId ? snapshot.games.find((game) => game.id === selectedGameId) : null;

  const [detail, setDetail] = useState<GameDetail | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [reloadKey, setReloadKey] = useState(0);
  const [installationId, setInstallationId] = useState("");
  const [profileId, setProfileId] = useState("");
  const [launching, setLaunching] = useState(false);
  const [launchError, setLaunchError] = useState<string | null>(null);
  const [progress, setProgress] = useState(0);
  const [notes, setNotes] = useState("");
  const [savingBacklog, setSavingBacklog] = useState(false);
  const [showProfileForm, setShowProfileForm] = useState(false);
  const [profileName, setProfileName] = useState("");
  const [profileMethod, setProfileMethod] = useState<LaunchMethod>("platform_uri");
  const [profileArgs, setProfileArgs] = useState("");
  const [profileDefault, setProfileDefault] = useState(false);
  const [profileError, setProfileError] = useState<string | null>(null);
  const [savingProfile, setSavingProfile] = useState(false);

  useEffect(() => {
    if (!selectedGameId) {
      setDetail(null);
      setLoadError(null);
      setShowProfileForm(false);
      setLaunchError(null);
      return;
    }
    let cancelled = false;
    setLoadError(null);
    setDetail((current) => (current?.id === selectedGameId ? current : null));
    bridge
      .getGameDetail(selectedGameId)
      .then((next) => {
        if (!cancelled) setDetail(next);
      })
      .catch((error: unknown) => {
        if (!cancelled) setLoadError(messageOf(error));
      });
    return () => {
      cancelled = true;
    };
  }, [selectedGameId, bridge, snapshot, reloadKey]);

  // Reset per-game controls when a different game opens.
  useEffect(() => {
    setInstallationId("");
    setProfileId("");
    setLaunchError(null);
    setShowProfileForm(false);
    setProfileError(null);
    setProfileName("");
    setProfileArgs("");
    setProfileDefault(false);
  }, [selectedGameId]);

  const backlogItem = selectedGameId ? snapshot.backlog.items.find((item) => item.gameId === selectedGameId) : undefined;

  useEffect(() => {
    if (!detail) return;
    setProgress(backlogItem?.progressPercent ?? 0);
    setNotes(backlogItem?.notes ?? "");
  }, [detail?.id, backlogItem?.updatedAt, backlogItem?.progressPercent, backlogItem?.notes]);

  const effectiveInstallationId = installationId || detail?.installations.find((item) => item.isPrimary)?.id || detail?.installations[0]?.id || "";
  const effectiveProfileId = profileId || detail?.launchProfiles.find((profile) => profile.isDefault)?.id || detail?.launchProfiles[0]?.id || "";

  const launch = async () => {
    if (!detail || launching) return;
    setLaunching(true);
    setLaunchError(null);
    try {
      const result = await bridge.launchGame(detail.id, effectiveInstallationId || null, effectiveProfileId || null);
      await refresh();
      toast(
        snapshot.mode === "preview"
          ? `Preview session started (${result.displayCommand}). Nothing was launched on this computer.`
          : `Launch requested for ${detail.title}. Nexora will detect the session when the game starts.`,
        "success",
      );
    } catch (error) {
      setLaunchError(messageOf(error));
    } finally {
      setLaunching(false);
    }
  };

  const toggleFavorite = async () => {
    if (!detail) return;
    const next = !detail.favorite;
    await run(() => bridge.setFavorite(detail.id, next), { success: next ? `${detail.title} added to favorites.` : `${detail.title} removed from favorites.` });
  };

  const changeBacklogStatus = async (next: string) => {
    if (!detail) return;
    if (next === "") {
      await run(() => bridge.setBacklog(detail.id, null), { success: `${detail.title} removed from your backlog.` });
      return;
    }
    const status = next as BacklogStatus;
    const nextProgress = status === "hundred_percent" ? 100 : status === "want_to_play" ? 0 : status === "completed" ? Math.max(progress, 100) : progress;
    await run(() => bridge.setBacklog(detail.id, status, nextProgress, notes || null), { success: `Backlog status set to ${BACKLOG_LABELS[status]}.` });
  };

  const backlogDirty = !!backlogItem && (progress !== backlogItem.progressPercent || (notes || null) !== backlogItem.notes);

  const saveProgress = async (event: FormEvent) => {
    event.preventDefault();
    if (!detail || !backlogItem) return;
    setSavingBacklog(true);
    await run(() => bridge.setBacklogProgress(detail.id, progress, notes.trim() ? notes.trim() : null), { success: "Backlog progress saved." });
    setSavingBacklog(false);
  };

  const toggleCollection = async (collectionId: string) => {
    if (!detail) return;
    const collection = snapshot.collections.find((item) => item.id === collectionId);
    if (!collection) return;
    const has = collection.gameIds.includes(detail.id);
    const nextIds = has ? collection.gameIds.filter((id) => id !== detail.id) : [...collection.gameIds, detail.id];
    await run(() => bridge.setCollectionGames(collectionId, nextIds), { success: has ? `Removed from ${collection.name}.` : `Added to ${collection.name}.` });
  };

  const saveProfile = async (event: FormEvent) => {
    event.preventDefault();
    if (!detail) return;
    setProfileError(null);
    const name = profileName.trim();
    if (!name) {
      setProfileError("Give the profile a name.");
      return;
    }
    const args = profileArgs.trim() ? profileArgs.trim().split(/\s+/) : [];
    if (args.length > 64) {
      setProfileError("Use at most 64 launch arguments.");
      return;
    }
    if (profileMethod === "platform_uri" && !detail.installations.some((item) => item.launchUri)) {
      setProfileError("This installation has no platform launch URI. Choose direct executable instead.");
      return;
    }
    if (profileMethod === "direct_executable" && !detail.installations.some((item) => item.executablePath)) {
      setProfileError("No executable path is known for this game. Choose the platform launcher instead.");
      return;
    }
    setSavingProfile(true);
    try {
      await bridge.saveLaunchProfile({ gameId: detail.id, installationId: effectiveInstallationId || null, name, launchMethod: profileMethod, arguments: args, isDefault: profileDefault });
      await refresh();
      setShowProfileForm(false);
      setProfileName("");
      setProfileArgs("");
      setProfileDefault(false);
      toast("Launch profile saved.", "success");
    } catch (error) {
      setProfileError(messageOf(error));
    } finally {
      setSavingProfile(false);
    }
  };

  const game = detail ?? summary;
  if (!selectedGameId) return null;

  return (
    <Modal open={!!selectedGameId} onClose={closeGame} title={game?.title ?? "Game details"} variant="sheet">
      <div className="sheet-scroll">
        {game ? (
          <div className="detail-hero">
            <div className="detail-hero-art cover-art">
              <GameArtwork artKey={game.artKey} accentColor={game.accentColor} title={game.title} />
            </div>
            <div className="detail-hero-scrim" aria-hidden="true" />
            <button type="button" className="icon-button bordered detail-close" onClick={closeGame} aria-label="Close game details">
              <X size={18} aria-hidden="true" />
            </button>
            <div className="detail-hero-content">
              <div className="badge-row">
                {game.ownershipVerified ? (
                  <span className="badge badge-accent">
                    <ShieldCheck size={12} aria-hidden="true" /> Ownership verified
                  </span>
                ) : (
                  <span className="badge badge-neutral">Ownership not verified</span>
                )}
                {game.installed ? (
                  <span className="badge badge-success">
                    <Monitor size={12} aria-hidden="true" /> Installed
                  </span>
                ) : (
                  <span className="badge badge-neutral">Not installed</span>
                )}
                {backlogItem ? <span className="badge badge-plum">{BACKLOG_LABELS[backlogItem.status]}</span> : null}
              </div>
              <h2>{game.title}</h2>
              <p className="detail-byline">
                {game.developer ?? "Unknown developer"}
                {game.releaseDate ? ` · ${formatDate(game.releaseDate, { year: "numeric", month: "short" })}` : ""}
                {game.totalPlaytimeSeconds > 0 ? ` · ${formatPlaytime(game.totalPlaytimeSeconds)} detected` : ""}
              </p>
            </div>
          </div>
        ) : (
          <div className="detail-hero detail-hero-empty">
            <button type="button" className="icon-button bordered detail-close" onClick={closeGame} aria-label="Close game details">
              <X size={18} aria-hidden="true" />
            </button>
          </div>
        )}

        <div className="detail-body">
          {loadError ? (
            <div className="empty-state">
              <div className="empty-icon">
                <CircleAlert size={20} aria-hidden="true" />
              </div>
              <h3>We could not load this game</h3>
              <p>{loadError}</p>
              <button type="button" className="btn btn-secondary" onClick={() => setReloadKey((value) => value + 1)}>
                Try again
              </button>
            </div>
          ) : null}

          {!detail && !loadError ? (
            <div className="detail-loading" role="status" aria-live="polite">
              <LoaderCircle size={18} className="spin" aria-hidden="true" /> Loading game details…
            </div>
          ) : null}

          {detail && !loadError ? (
            <>
              {!summary ? (
                <div className="callout warning" style={{ marginBottom: 14 }}>
                  <Info size={15} aria-hidden="true" />
                  <span>This game is not in the current library snapshot. Reopen the library to refresh.</span>
                </div>
              ) : null}

              <div className="detail-actions">
                <button type="button" className="btn btn-primary btn-lg" onClick={launch} disabled={!detail.installed || detail.installations.length === 0 || launching}>
                  {launching ? <LoaderCircle size={18} className="spin" aria-hidden="true" /> : snapshot.activeSession?.gameId === detail.id ? <Square size={15} aria-hidden="true" /> : <Play size={17} aria-hidden="true" />}
                  {launching ? "Launching…" : !detail.installed ? "Not installed" : snapshot.activeSession?.gameId === detail.id ? "Session running" : "Launch game"}
                </button>
                <button type="button" className="btn btn-secondary btn-lg" onClick={toggleFavorite} aria-pressed={detail.favorite}>
                  <Heart size={17} fill={detail.favorite ? "currentColor" : "none"} aria-hidden="true" />
                  {detail.favorite ? "Favorited" : "Favorite"}
                </button>
              </div>

              {launchError ? (
                <div className="callout danger detail-inline-alert" role="alert">
                  <CircleAlert size={15} aria-hidden="true" />
                  <span>
                    <strong>Launch failed.</strong> {launchError}
                  </span>
                </div>
              ) : null}

              {!detail.installed ? (
                <div className="callout detail-inline-alert">
                  <Info size={15} aria-hidden="true" />
                  <span>
                    {detail.ownershipVerified
                      ? "You own this game, but no installation was found on this device. Install it in its original platform, then scan again."
                      : "No installation was found on this device. If you own it elsewhere, use “Add a game” in the Library to register a local installation."}
                  </span>
                </div>
              ) : (
                <div className="detail-launch-options">
                  {detail.installations.length > 1 ? (
                    <div>
                      <label className="field-label" htmlFor="detail-installation">
                        Installation
                      </label>
                      <select id="detail-installation" className="select select-sm" value={effectiveInstallationId} onChange={(event) => setInstallationId(event.target.value)}>
                        {detail.installations.map((installation) => (
                          <option key={installation.id} value={installation.id}>
                            {installation.label} · {PLATFORM_SHORT[installation.platform]}
                          </option>
                        ))}
                      </select>
                    </div>
                  ) : null}
                  {detail.launchProfiles.length > 0 ? (
                    <div>
                      <label className="field-label" htmlFor="detail-profile">
                        Launch profile
                      </label>
                      <select id="detail-profile" className="select select-sm" value={effectiveProfileId} onChange={(event) => setProfileId(event.target.value)}>
                        <option value="">Platform default</option>
                        {detail.launchProfiles.map((profile) => (
                          <option key={profile.id} value={profile.id}>
                            {profile.name} · {profile.launchMethod === "direct_executable" ? "Direct" : "Platform"} {profile.arguments.length ? `(${profile.arguments.join(" ")})` : ""}
                          </option>
                        ))}
                      </select>
                    </div>
                  ) : null}
                </div>
              )}

              {detail.description ? <p className="detail-description">{detail.description}</p> : null}

              <div className="detail-tag-row">
                {detail.tags.map((tag) => (
                  <span className="chip chip-static" key={tag.id}>
                    {tag.name}
                  </span>
                ))}
              </div>

              <section className="detail-section" aria-labelledby={`backlog-${detail.id}-heading`}>
                <div className="detail-section-head">
                  <div>
                    <h3 id={`backlog-${detail.id}-heading`}>Your backlog</h3>
                    <p>Only you change this status. Nexora never marks a game complete because you stopped playing.</p>
                  </div>
                </div>
                <div className="detail-backlog">
                  <div className="form-row">
                    <div>
                      <label className="field-label" htmlFor="detail-backlog-status">
                        Status
                      </label>
                      <select id="detail-backlog-status" className="select" value={backlogItem?.status ?? ""} onChange={(event) => void changeBacklogStatus(event.target.value)}>
                        {!backlogItem ? <option value="">Not in your backlog</option> : null}
                        {BACKLOG_STATUSES.map((status) => (
                          <option key={status} value={status}>
                            {BACKLOG_LABELS[status]}
                          </option>
                        ))}
                      </select>
                    </div>
                    <div>
                      <label className="field-label" htmlFor="detail-backlog-progress">
                        Progress <span className="mono muted">{progress}%</span>
                      </label>
                      <input
                        id="detail-backlog-progress"
                        type="range"
                        min={0}
                        max={100}
                        step={5}
                        value={progress}
                        disabled={!backlogItem || backlogItem.status === "completed" || backlogItem.status === "hundred_percent"}
                        onChange={(event) => setProgress(Number(event.target.value))}
                        aria-valuetext={`${progress} percent`}
                      />
                    </div>
                  </div>
                  {backlogItem ? (
                    <>
                      <div>
                        <label className="field-label" htmlFor="detail-backlog-notes">
                          Private notes
                        </label>
                        <textarea
                          id="detail-backlog-notes"
                          className="textarea"
                          rows={2}
                          maxLength={1000}
                          value={notes}
                          onChange={(event) => setNotes(event.target.value)}
                          placeholder="Where you left off, a build to try, who to play with…"
                        />
                      </div>
                      <div className="detail-backlog-foot">
                        <span className="faint detail-small">
                          {backlogItem.completedAt ? `Completed ${formatDate(backlogItem.completedAt)} · ` : ""}
                          Updated {formatRelative(backlogItem.updatedAt)}
                        </span>
                        <div className="detail-backlog-buttons">
                          <button type="button" className="btn btn-ghost btn-sm" onClick={() => void run(() => bridge.setBacklog(detail.id, null), { success: `${detail.title} removed from your backlog.` })}>
                            <Trash2 size={14} aria-hidden="true" /> Remove
                          </button>
                          <button type="button" className="btn btn-secondary btn-sm" onClick={(event) => void saveProgress(event)} disabled={!backlogDirty || savingBacklog}>
                            {savingBacklog ? <LoaderCircle size={14} className="spin" aria-hidden="true" /> : <Save size={14} aria-hidden="true" />}
                            Save notes
                          </button>
                        </div>
                      </div>
                    </>
                  ) : (
                    <p className="field-hint">Choose a status to add this game to your backlog. Your notes, progress, and completion date sync across devices.</p>
                  )}
                </div>
              </section>

              <section className="detail-section" aria-labelledby={`collections-${detail.id}-heading`}>
                <div className="detail-section-head">
                  <div>
                    <h3 id={`collections-${detail.id}-heading`}>Collections</h3>
                    <p>Organize freely. Collections never change ownership verification.</p>
                  </div>
                  <button
                    type="button"
                    className="section-link"
                    onClick={() => {
                      closeGame();
                      navigate("library");
                    }}
                  >
                    Manage collections
                  </button>
                </div>
                {snapshot.collections.length === 0 ? (
                  <p className="field-hint">No collections yet. Create one from the Library page.</p>
                ) : (
                  <div className="collection-check-list">
                    {snapshot.collections.map((collection) => {
                      const checked = collection.gameIds.includes(detail.id);
                      return (
                        <button key={collection.id} type="button" className={`collection-check${checked ? " checked" : ""}`} aria-pressed={checked} onClick={() => void toggleCollection(collection.id)}>
                          <span className="collection-check-dot" style={{ background: collection.color ?? "var(--nx-accent)" }} aria-hidden="true" />
                          <span className="collection-check-name">{collection.name}</span>
                          <span className="collection-check-count mono">{collection.gameIds.length}</span>
                          <span className="collection-check-mark" aria-hidden="true">
                            {checked ? "Included" : "Add"}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                )}
              </section>

              <section className="detail-section" aria-labelledby={`installs-${detail.id}-heading`}>
                <div className="detail-section-head">
                  <div>
                    <h3 id={`installs-${detail.id}-heading`}>Installations &amp; launch profiles</h3>
                    <p>Device-local only. Paths and launch profiles are never uploaded or synced.</p>
                  </div>
                  {detail.installations.length > 0 ? (
                    <button type="button" className="section-link" onClick={() => setShowProfileForm((value) => !value)} aria-expanded={showProfileForm}>
                      <Plus size={14} aria-hidden="true" /> New profile
                    </button>
                  ) : null}
                </div>

                {detail.installations.length === 0 ? (
                  <p className="field-hint">No installation is registered on this device.</p>
                ) : (
                  <ul className="install-list">
                    {detail.installations.map((installation) => (
                      <li key={installation.id} className="install-item">
                        <div className="install-item-top">
                          <span className="platform-badge" title={PLATFORM_SHORT[installation.platform]}>
                            {PLATFORM_SHORT[installation.platform].slice(0, 3).toUpperCase()}
                          </span>
                          <strong>{installation.label}</strong>
                          {installation.isPrimary ? <span className="badge badge-neutral">Primary</span> : null}
                          <span className={`badge ${installation.status === "installed" ? "badge-success" : "badge-warning"}`}>{installation.status}</span>
                        </div>
                        <div className="install-path mono" title={installation.executablePath ?? installation.installPath}>
                          {installation.executablePath ?? installation.installPath}
                        </div>
                        <div className="install-meta faint detail-small">
                          Last seen {formatRelative(installation.lastSeenAt)}
                          {installation.launchUri ? ` · Launch URI ${installation.launchUri}` : ""}
                        </div>
                      </li>
                    ))}
                  </ul>
                )}

                {showProfileForm ? (
                  <form className="profile-form" onSubmit={saveProfile}>
                    <div className="form-row">
                      <div>
                        <label className="field-label" htmlFor="profile-name">
                          Profile name
                        </label>
                        <input id="profile-name" className="input input-sm" value={profileName} onChange={(event) => setProfileName(event.target.value)} placeholder="Windowed, 120 Hz…" maxLength={60} disabled={savingProfile} />
                      </div>
                      <div>
                        <label className="field-label" htmlFor="profile-method">
                          Launch method
                        </label>
                        <select id="profile-method" className="select select-sm" value={profileMethod} onChange={(event) => setProfileMethod(event.target.value as LaunchMethod)} disabled={savingProfile}>
                          <option value="platform_uri">Platform launcher</option>
                          <option value="direct_executable">Direct executable</option>
                        </select>
                      </div>
                    </div>
                    <div>
                      <label className="field-label" htmlFor="profile-args">
                        Arguments
                      </label>
                      <input id="profile-args" className="input input-sm mono" value={profileArgs} onChange={(event) => setProfileArgs(event.target.value)} placeholder="--windowed --no-overlay" disabled={savingProfile} />
                      <p className="field-hint">Split on spaces. Arguments are passed as an array, never through a shell. Shell operators are not interpreted.</p>
                    </div>
                    <div className="switch-row">
                      <div className="switch-row-copy">
                        <strong>Make default for this game</strong>
                        <span>Used when you press Launch game.</span>
                      </div>
                      <button type="button" className="switch" role="switch" aria-checked={profileDefault} aria-label="Make default launch profile" onClick={() => setProfileDefault((value) => !value)} />
                    </div>
                    {profileError ? (
                      <div className="field-error" role="alert">
                        <CircleAlert size={14} aria-hidden="true" /> {profileError}
                      </div>
                    ) : null}
                    <div className="profile-form-actions">
                      <button type="button" className="btn btn-ghost btn-sm" onClick={() => setShowProfileForm(false)} disabled={savingProfile}>
                        Cancel
                      </button>
                      <button type="submit" className="btn btn-primary btn-sm" disabled={savingProfile}>
                        {savingProfile ? <LoaderCircle size={14} className="spin" aria-hidden="true" /> : <Save size={14} aria-hidden="true" />}
                        Save profile
                      </button>
                    </div>
                  </form>
                ) : null}

                {detail.launchProfiles.length > 0 ? (
                  <ul className="profile-list">
                    {detail.launchProfiles.map((profile) => (
                      <li key={profile.id}>
                        <div>
                          <strong>{profile.name}</strong>
                          <span>
                            {profile.launchMethod === "direct_executable" ? "Direct executable" : "Platform launcher"}
                            {profile.arguments.length ? ` · ${profile.arguments.join(" ")}` : ""}
                          </span>
                        </div>
                        {profile.isDefault ? <span className="badge badge-accent">Default</span> : null}
                      </li>
                    ))}
                  </ul>
                ) : null}
              </section>

              <section className="detail-section" aria-labelledby={`meta-${detail.id}-heading`}>
                <div className="detail-section-head">
                  <div>
                    <h3 id={`meta-${detail.id}-heading`}>Details &amp; sources</h3>
                    <p>Ownership verification, detected installations, and metadata are stored as separate facts.</p>
                  </div>
                </div>
                <dl className="meta-grid">
                  <div>
                    <dt>Developer</dt>
                    <dd>{detail.developer ?? "Unknown"}</dd>
                  </div>
                  <div>
                    <dt>Publisher</dt>
                    <dd>{detail.publisher ?? "Unknown"}</dd>
                  </div>
                  <div>
                    <dt>Release date</dt>
                    <dd>{detail.releaseDate ? formatDate(detail.releaseDate) : "Unknown"}</dd>
                  </div>
                  <div>
                    <dt>Genres</dt>
                    <dd>{detail.genres.length ? detail.genres.join(", ") : "Not listed"}</dd>
                  </div>
                  <div>
                    <dt>Added to library</dt>
                    <dd>{formatDate(detail.createdAt)}</dd>
                  </div>
                  <div>
                    <dt>Last played</dt>
                    <dd>{detail.lastPlayedAt ? formatRelative(detail.lastPlayedAt) : "Never"}</dd>
                  </div>
                  {detail.platformPlaytime?.some((entry) => entry.playtimeMinutes > 0) ? (
                    <div>
                      <dt>Platform-reported playtime</dt>
                      <dd>
                        {detail.platformPlaytime
                          .filter((entry) => entry.playtimeMinutes > 0)
                          .map((entry) => `${formatPlaytime(entry.playtimeMinutes * 60)} (${PLATFORM_SHORT[entry.platform] ?? entry.platform})`)
                          .join(" · ")}
                      </dd>
                    </div>
                  ) : null}
                </dl>
                {detail.platforms.length > 0 ? (
                  <ul className="source-list">
                    {detail.platforms.map((presence) => (
                      <li key={presence.platform}>
                        <span className="platform-badge">{PLATFORM_SHORT[presence.platform].slice(0, 3).toUpperCase()}</span>
                        <span className="source-name">{PLATFORM_SHORT[presence.platform]}</span>
                        {presence.ownershipVerified ? (
                          <span className="badge badge-accent">
                            <ShieldCheck size={12} aria-hidden="true" /> Ownership verified
                          </span>
                        ) : (
                          <span className="badge badge-neutral">Ownership unverified</span>
                        )}
                        {presence.installed ? <span className="badge badge-success">Installed here</span> : null}
                      </li>
                    ))}
                  </ul>
                ) : (
                  <p className="field-hint">No connected platform reports this title yet.</p>
                )}
              </section>

              <div className="callout detail-sync-note">
                <Layers size={15} aria-hidden="true" />
                <span>
                  <strong>What syncs:</strong> favorites, backlog status and notes, collections, and profile settings. <strong>What stays here:</strong> installation paths, detected sessions, and launch profiles.
                </span>
              </div>
            </>
          ) : null}
        </div>
      </div>
    </Modal>
  );
}
