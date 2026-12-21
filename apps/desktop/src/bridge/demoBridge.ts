import sampleExtensionManifest from "../../../../extensions/playtime-pulse/manifest.json";
import { ALL_CATALOG, ALL_GAME_SEEDS, DETAILED_GAMES, type GameSeed } from "../data/catalog";
import { PREVIEW_PLATFORMS } from "../data/platforms";
import { buildPlaytimeReport } from "../lib/playtime";
import { validateImageDataUrl } from "../lib/profileImage";
import { BUILTIN_THEMES, builtInThemeViews, parseThemeJson, validateTheme } from "../lib/themes";
import {
  BACKLOG_STATUSES,
  type AccountView,
  type ActiveSession,
  type ActivityPreview,
  type AppearanceSettings,
  type AppSnapshot,
  type BacklogItem,
  type BacklogOverview,
  type BacklogStatus,
  type Collection,
  type DashboardWidget,
  type DashboardWidgetId,
  type ExtensionCapability,
  type ExtensionRunResult,
  type ExtensionView,
  type FriendPreview,
  type GameDetail,
  type GameSummary,
  type Installation,
  type LaunchProfile,
  type ManualGameInput,
  type OwnershipReport,
  type PlaySession,
  type Platform,
  type ProfileImageKind,
  type ProfileSettings,
  type SaveLaunchProfileInput,
  type ScanReport,
  type SteamWebSyncReport,
  type SyncRunResult,
  type ThemeManifest,
  type ThemeView,
  type WishlistItem,
  type AchievementSummary,
} from "../types";

export const PREVIEW_STORAGE_KEY = "nexora.preview.v2";
const DAY = 86_400_000;

interface BacklogEntryState {
  gameId: string;
  status: BacklogStatus;
  progressPercent: number;
  notes: string | null;
  startedAt: string | null;
  completedAt: string | null;
  updatedAt: string;
}

interface ManualGameRecord {
  summary: GameSummary;
  installation: Installation;
}

export interface DemoState {
  version: 2;
  signedOut: boolean;
  favorites: Record<string, boolean>;
  backlog: Record<string, BacklogEntryState>;
  collections: Collection[];
  sessions: PlaySession[];
  activeSession: ActiveSession | null;
  themeId: string;
  communityThemes: ThemeView[];
  extensions: ExtensionView[];
  profile: ProfileSettings;
  dashboard: DashboardWidget[];
  wishlist: WishlistItem[];
  appearance: AppearanceSettings;
  friends: FriendPreview[];
  feed: ActivityPreview[];
  manualGames: ManualGameRecord[];
  launchProfiles: Record<string, LaunchProfile[]>;
  steamVerifiedIds: string[];
  steamConnected: boolean;
  steamLastSyncedAt: string | null;
  lastSyncAt: string | null;
  featuredGameId: string | null;
}

const PREVIEW_ACCOUNT: AccountView = {
  userId: "preview-local-user",
  email: "nova@nexora.preview",
  displayName: "Nova",
};

const DEFAULT_DASHBOARD: DashboardWidget[] = [
  { id: "hero", visible: true },
  { id: "continue", visible: true },
  { id: "week", visible: true },
  { id: "backlog", visible: true },
  { id: "pulse", visible: true },
  { id: "recent", visible: true },
  { id: "favorites", visible: true },
];

const ACHIEVEMENT_PREVIEW: AchievementSummary[] = [
  { gameId: "hollow-signal", title: "Hollow Signal", unlocked: 18, total: 34, latest: "Answered the first transmission", source: "Preview sample" },
  { gameId: "bramblewake", title: "Bramblewake", unlocked: 22, total: 22, latest: "A glade restored", source: "Preview sample" },
  { gameId: "cinder-court", title: "Cinder Court", unlocked: 11, total: 28, latest: "Three moves ahead", source: "Preview sample" },
  { gameId: "mosslight", title: "Mosslight", unlocked: 30, total: 30, latest: "Every seed found", source: "Preview sample" },
];

function agoIso(now: Date, days: number, extraMs = 0): string {
  return new Date(now.getTime() - days * DAY - extraMs).toISOString();
}

function uid(prefix: string): string {
  const random = globalThis.crypto?.randomUUID?.() ?? Math.random().toString(36).slice(2);
  return `${prefix}-${random}`;
}

function appIdFor(gameId: string): string {
  let hash = 0;
  for (let i = 0; i < gameId.length; i += 1) hash = (hash * 31 + gameId.charCodeAt(i)) % 2_000_000;
  return String(100_000 + hash);
}

function uriFor(platform: Platform, gameId: string): string | null {
  switch (platform) {
    case "steam":
      return `steam://rungameid/${appIdFor(gameId)}`;
    case "epic":
      return `com.epicgames.launcher://apps/${gameId}?action=launch&silent=true`;
    case "gog":
      return `goggalaxy://openGameView/${appIdFor(gameId)}`;
    default:
      return null;
  }
}

function buildSeedSessions(now: Date): PlaySession[] {
  const sessions: PlaySession[] = [];
  const detailed = new Map(DETAILED_GAMES.map((seed) => [seed.id, seed]));
  const counts = [12, 8, 5, 16, 0, 3, 7, 9, 11, 4];
  const averages = [96, 62, 44, 108, 0, 58, 52, 86, 42, 56];
  DETAILED_GAMES.forEach((seed, gameIndex) => {
    if (seed.backlog?.status === "want_to_play") return;
    const count = counts[gameIndex] ?? 4;
    for (let i = 0; i < count; i += 1) {
      const minutes = Math.max(18, (averages[gameIndex] ?? 50) + (((i * 17 + gameIndex * 11) % 37) - 15));
      const duration = minutes * 60;
      let started: Date;
      if (seed.backlog?.status === "playing" && i === 0) {
        started = new Date(now.getTime() - (duration + (gameIndex + 1) * 1500) * 1000);
      } else if (seed.backlog?.status === "playing" && i === 1) {
        started = new Date(now.getTime() - DAY - ((gameIndex % 5) + 1) * 3_600_000);
      } else {
        started = new Date(now.getTime() - (3 + i * 4 + gameIndex * 2) * DAY - (((gameIndex + i) % 5) * 1_800_000));
      }
      const ended = new Date(started.getTime() + duration * 1000);
      if (ended.getTime() > now.getTime()) continue;
      sessions.push({
        id: `preview-session-${seed.id}-${i}`,
        gameId: seed.id,
        gameTitle: seed.title,
        installationId: null,
        startedAt: started.toISOString(),
        endedAt: ended.toISOString(),
        durationSeconds: duration,
        detectionSource: "process_monitor",
        status: "completed",
      });
    }
  });
  const interruptedStart = new Date(now.getTime() - 5 * DAY);
  sessions.push({
    id: `preview-session-paper-kingdoms-interrupted`,
    gameId: "paper-kingdoms",
    gameTitle: detailed.get("paper-kingdoms")?.title ?? "Paper Kingdoms",
    installationId: null,
    startedAt: interruptedStart.toISOString(),
    endedAt: new Date(interruptedStart.getTime() + 60_000).toISOString(),
    durationSeconds: 0,
    detectionSource: "process_monitor",
    status: "interrupted",
  });
  return sessions;
}

export function createDemoState(now: Date = new Date()): DemoState {
  const nowIso = now.toISOString();
  const backlog: Record<string, BacklogEntryState> = {};
  for (const seed of DETAILED_GAMES) {
    if (!seed.backlog) continue;
    backlog[seed.id] = {
      gameId: seed.id,
      status: seed.backlog.status,
      progressPercent: seed.backlog.progress,
      notes: seed.backlog.notes ?? null,
      startedAt: seed.backlog.startedDaysAgo !== undefined ? agoIso(now, seed.backlog.startedDaysAgo) : null,
      completedAt: seed.backlog.completedDaysAgo !== undefined ? agoIso(now, seed.backlog.completedDaysAgo) : null,
      updatedAt: agoIso(now, seed.backlog.completedDaysAgo ?? 1, 3_600_000),
    };
  }

  const seedAccount = DETAILED_GAMES.filter((seed) => seed.platforms.some((p) => p.platform === "steam")).map((seed) => seed.id);
  const extensionManifest = sampleExtensionManifest as {
    schemaVersion: string;
    id: string;
    name: string;
    version: string;
    kind: ExtensionView["kind"];
    author: string;
    description: string;
    apiVersion: string;
    entrypoint: string;
    permissions: ExtensionCapability[];
    limits: ExtensionView["limits"];
    homepage?: string;
  };
  const extension: ExtensionView = {
    ...extensionManifest,
    enabled: true,
    grantedPermissions: ["library.read"],
    revokedPermissions: [],
    packagePath: "bundled://extensions/playtime-pulse/extension.wasm",
    installedAt: agoIso(now, 4),
    updatedAt: agoIso(now, 4),
  };

  const friday: Collection = {
    id: "friday-night",
    name: "Friday night",
    description: "Spaces to share with friends.",
    color: "#C5F36A",
    gameIds: ["hollow-signal", "aurora-drift", "low-orbit"],
    createdAt: agoIso(now, 30),
    updatedAt: agoIso(now, 6),
  };
  const quiet: Collection = {
    id: "quiet-evenings",
    name: "Quiet evenings",
    description: "Low-pressure worlds for after work.",
    color: "#A58BFF",
    gameIds: ["bramblewake", "starless-vale", "glass-harbor"],
    createdAt: agoIso(now, 24),
    updatedAt: agoIso(now, 9),
  };

  const friends: FriendPreview[] = [
    { id: "friend-maya", name: "Maya Chen", handle: "@mayamakes", avatarColor: "#C5F36A", status: "friends", favoriteGenre: "Cozy", weekSeconds: 7_200 },
    { id: "friend-theo", name: "Theo Okafor", handle: "@theo", avatarColor: "#9AA8FF", status: "friends", favoriteGenre: "Strategy", weekSeconds: 12_600 },
    { id: "friend-ines", name: "Ines Varga", handle: "@ines", avatarColor: "#F2C66D", status: "incoming", favoriteGenre: "Mystery", weekSeconds: 5_400 },
  ];
  const feed: ActivityPreview[] = [
    { id: "feed-1", actorName: "Maya Chen", avatarColor: "#C5F36A", summary: "finished Bramblewake", detail: "22 of 22 achievements", at: new Date(now.getTime() - 3 * 3_600_000).toISOString() },
    { id: "feed-2", actorName: "Theo Okafor", avatarColor: "#9AA8FF", summary: "played Cinder Court for 2h 10m", detail: "Ashen Gambit, turn 14", at: new Date(now.getTime() - 19 * 3_600_000).toISOString() },
    { id: "feed-3", actorName: "Maya Chen", avatarColor: "#C5F36A", summary: "added a game to Quiet evenings", detail: "A shared collection", at: agoIso(now, 2) },
  ];

  return {
    version: 2,
    signedOut: false,
    favorites: {},
    backlog,
    collections: [friday, quiet],
    sessions: buildSeedSessions(now),
    activeSession: null,
    themeId: "nexora-obsidian",
    communityThemes: [],
    extensions: [extension],
    profile: {
      displayName: "Nova",
      bio: "Slowly working through a very specific backlog.",
      avatarColor: "#60466F",
      avatarDataUrl: null,
      bannerDataUrl: null,
      visibility: "friends",
      sharePlaytime: false,
      shareAchievements: false,
      shareActivity: false,
      shareCollections: false,
      updatedAt: nowIso,
    },
    dashboard: DEFAULT_DASHBOARD,
    wishlist: [
      { id: "starless-vale", title: "Starless Vale", storeUrl: null, targetPriceCents: 3_999, currency: "USD", notes: "Wishlisted before release.", releaseNotify: true, addedAt: agoIso(now, 3) },
      { id: "tidewright", title: "Tidewright", storeUrl: null, targetPriceCents: 2_499, currency: "USD", notes: null, releaseNotify: true, addedAt: agoIso(now, 5) },
      { id: "velvet-static", title: "Velvet Static", storeUrl: null, targetPriceCents: 2_999, currency: "USD", notes: "From the Hollow Signal studio.", releaseNotify: true, addedAt: agoIso(now, 8) },
    ],
    appearance: { reduceMotion: false, cardDensity: "comfortable", background: "ambient" },
    friends,
    feed,
    manualGames: [],
    launchProfiles: {
      "hollow-signal": [
        {
          id: "profile-hollow-windowed",
          gameId: "hollow-signal",
          installationId: "steam:hollow-signal",
          name: "Windowed, no launcher overlay",
          launchMethod: "direct_executable",
          arguments: ["--windowed", "--no-overlay"],
          isDefault: false,
          createdAt: agoIso(now, 14),
        },
      ],
    },
    steamVerifiedIds: seedAccount,
    steamConnected: true,
    steamLastSyncedAt: null,
    lastSyncAt: null,
    featuredGameId: "hollow-signal",
  };
}

function loadState(): DemoState {
  try {
    const raw = localStorage.getItem(PREVIEW_STORAGE_KEY);
    if (!raw) return createDemoState();
    const parsed = JSON.parse(raw) as DemoState;
    if (parsed.version !== 2 || !parsed.profile || !Array.isArray(parsed.dashboard)) return createDemoState();
    // Built-in themes and manifests can change between releases; merge from code.
    parsed.communityThemes = (parsed.communityThemes ?? []).filter((theme) => !BUILTIN_THEMES.some((b) => b.id === theme.id));
    // Profiles saved before pictures existed have no image fields yet.
    parsed.profile.avatarDataUrl ??= null;
    parsed.profile.bannerDataUrl ??= null;
    parsed.steamConnected ??= true;
    parsed.steamLastSyncedAt ??= null;
    return parsed;
  } catch {
    return createDemoState();
  }
}

function profileFromSeed(seed: GameSeed, state: DemoState, now: Date): GameSummary {
  const platforms = seed.platforms.map((presence) => ({
    ...presence,
    // Only Steam has an official verification path in this release.
    ownershipVerified: presence.platform === "steam" && (presence.ownershipVerified || state.steamVerifiedIds.includes(seed.id)),
  }));
  const entry = state.backlog[seed.id];
  const createdAt = agoIso(now, seed.addedDaysAgo);
  return {
    id: seed.id,
    title: seed.title,
    description: seed.description,
    developer: seed.developer,
    publisher: seed.publisher,
    releaseDate: seed.releaseDate,
    genres: seed.genres,
    coverUrl: null,
    heroUrl: null,
    accentColor: seed.accentColor,
    artKey: seed.artKey,
    platforms,
    favorite: state.favorites[seed.id] ?? seed.favorite,
    installed: platforms.some((presence) => presence.installed),
    ownershipVerified: platforms.some((presence) => presence.ownershipVerified),
    totalPlaytimeSeconds: 0,
    lastPlayedAt: null,
    backlogStatus: entry?.status ?? null,
    createdAt,
    updatedAt: entry?.updatedAt ?? createdAt,
  };
}

function buildInstallations(game: GameSummary, seed: GameSeed | undefined, index: number, now: Date): Installation[] {
  if (game.id.startsWith("manual-")) return [];
  if (seed?.manualInstall) {
    const manual = seed.manualInstall;
    return [
      {
        id: "manual:paper-kingdoms",
        gameId: game.id,
        platform: "manual",
        sourceIdentityId: null,
        installPath: manual.path,
        executablePath: manual.executable,
        launchUri: null,
        label: manual.label,
        isPrimary: true,
        status: "installed",
        detectedAt: agoIso(now, 12),
        lastSeenAt: now.toISOString(),
      },
    ];
  }
  const installed = game.platforms.filter((presence) => presence.installed);
  return installed.map((presence, position) => {
    const platform = presence.platform;
    const slug = game.id.replace(/[^a-z0-9]+/g, "-");
    return {
      id: `${platform}:${game.id}`,
      gameId: game.id,
      platform,
      sourceIdentityId: null,
      installPath: `/preview/${platform}/${slug}`,
      executablePath: `/preview/${platform}/${slug}/${slug}.exe`,
      launchUri: uriFor(platform, game.id),
      label: platform === "steam" ? `Steam library ${appIdFor(game.id)}` : platform === "manual" ? "Preview build" : `${platform.toUpperCase()} install`,
      isPrimary: position === 0,
      status: "installed",
      detectedAt: agoIso(now, 20 + index),
      lastSeenAt: now.toISOString(),
    };
  });
}

function buildBacklogOverview(games: GameSummary[], state: DemoState): BacklogOverview {
  const gameMap = new Map(games.map((game) => [game.id, game]));
  const byStatus: Record<string, number> = Object.fromEntries(BACKLOG_STATUSES.map((status) => [status, 0]));
  const items: BacklogItem[] = [];
  for (const entry of Object.values(state.backlog)) {
    const game = gameMap.get(entry.gameId);
    if (!game) continue;
    byStatus[entry.status] = (byStatus[entry.status] ?? 0) + 1;
    items.push({
      gameId: entry.gameId,
      title: game.title,
      coverUrl: game.coverUrl,
      accentColor: game.accentColor,
      status: entry.status,
      progressPercent: entry.progressPercent,
      notes: entry.notes,
      startedAt: entry.startedAt,
      completedAt: entry.completedAt,
      updatedAt: entry.updatedAt,
      totalPlaytimeSeconds: game.totalPlaytimeSeconds,
    });
  }
  const order: Record<BacklogStatus, number> = { playing: 0, want_to_play: 1, paused: 2, completed: 3, hundred_percent: 4, abandoned: 5 };
  items.sort((a, b) => order[a.status] - order[b.status] || b.updatedAt.localeCompare(a.updatedAt));
  return {
    items,
    stats: {
      total: items.length,
      active: items.filter((item) => ["playing", "want_to_play", "paused"].includes(item.status)).length,
      finished: items.filter((item) => ["completed", "hundred_percent", "abandoned"].includes(item.status)).length,
      byStatus,
    },
  };
}

function buildSnapshotFromState(state: DemoState, now: Date): AppSnapshot {
  const games: GameSummary[] = ALL_GAME_SEEDS.map((seed) => {
    const summary = profileFromSeed(seed, state, now);
    const playtime = state.sessions.filter((s) => s.gameId === seed.id && s.status === "completed");
    summary.totalPlaytimeSeconds = playtime.reduce((sum, s) => sum + s.durationSeconds, 0);
    const latest = playtime.reduce<string | null>((max, s) => (max === null || s.startedAt > max ? s.startedAt : max), null);
    summary.lastPlayedAt = latest;
    return summary;
  });
  for (const record of state.manualGames) {
    const playtime = state.sessions.filter((s) => s.gameId === record.summary.id && s.status === "completed");
    games.push({
      ...record.summary,
      totalPlaytimeSeconds: playtime.reduce((sum, s) => sum + s.durationSeconds, 0),
      lastPlayedAt: playtime.reduce<string | null>((max, s) => (max === null || s.startedAt > max ? s.startedAt : max), null),
      backlogStatus: state.backlog[record.summary.id]?.status ?? null,
      favorite: state.favorites[record.summary.id] ?? false,
    });
  }
  games.sort((a, b) => a.title.localeCompare(b.title));

  const report = buildPlaytimeReport(state.sessions, games, now);
  const themes: ThemeView[] = [
    ...builtInThemeViews(now.toISOString()).map((theme) => ({ ...theme, active: theme.id === state.themeId })),
    ...state.communityThemes.map((theme) => ({ ...theme, active: theme.id === state.themeId })),
  ];
  const activeTheme = themes.find((theme) => theme.active) ?? themes[0];
  const account = state.signedOut ? null : { ...PREVIEW_ACCOUNT, displayName: state.profile.displayName };
  const steamVerified = ALL_GAME_SEEDS.filter((seed) => state.steamVerifiedIds.includes(seed.id)).length;
  const platformAccounts = state.signedOut || !state.steamConnected
    ? []
    : [
        {
          id: "preview-steam-account",
          platform: "steam" as const,
          externalAccountId: "76561198000000000",
          displayName: "Preview Steam account",
          connectionState: "connected",
          lastSyncedAt: state.steamLastSyncedAt ?? agoIso(now, 1),
          verifiedGames: steamVerified,
        },
      ];
  const featured = games.find((game) => game.id === state.featuredGameId) ?? games.find((game) => game.id === "hollow-signal") ?? games[0];

  return {
    appVersion: "0.1.0-preview",
    mode: "preview",
    account,
    games,
    collections: state.collections,
    backlog: buildBacklogOverview(games, state),
    playtime: report,
    themes,
    activeThemeId: activeTheme.id,
    extensions: state.extensions,
    platforms: PREVIEW_PLATFORMS,
    platformAccounts,
    sync: {
      pending: 0,
      failed: 0,
      lastPullCursor: 0,
      lastSyncAt: state.lastSyncAt,
      lastError: null,
    },
    profile: state.profile,
    dashboard: state.dashboard,
    wishlist: state.wishlist,
    catalog: ALL_CATALOG,
    activeSession: state.activeSession,
    friends: state.friends,
    activityFeed: state.feed,
    achievements: state.signedOut ? [] : ACHIEVEMENT_PREVIEW,
    appearance: state.appearance,
    activeTheme: activeTheme as ThemeManifest,
    featuredGameId: featured?.id ?? null,
  };
}

function getStateFromRecord(state: DemoState, gameId: string): BacklogEntryState {
  const existing = state.backlog[gameId];
  const nowIso = new Date().toISOString();
  return (
    existing ?? {
      gameId,
      status: "want_to_play",
      progressPercent: 0,
      notes: null,
      startedAt: null,
      completedAt: null,
      updatedAt: nowIso,
    }
  );
}

export class DemoBridge {
  readonly isDemo = true;
  private state: DemoState;
  private readonly now: () => Date;

  constructor(now: () => Date = () => new Date()) {
    this.now = now;
    this.state = loadState();
  }

  private persist(): void {
    try {
      localStorage.setItem(PREVIEW_STORAGE_KEY, JSON.stringify(this.state));
    } catch (error) {
      console.warn("Preview state could not be saved locally", error);
    }
  }

  private seedFor(gameId: string): { seed: GameSeed; index: number } | null {
    const index = ALL_GAME_SEEDS.findIndex((seed) => seed.id === gameId);
    return index >= 0 ? { seed: ALL_GAME_SEEDS[index], index } : null;
  }

  private snapshot(): AppSnapshot {
    return buildSnapshotFromState(this.state, this.now());
  }

  async bootstrap(): Promise<AppSnapshot> {
    return this.snapshot();
  }

  async getActiveSession(): Promise<ActiveSession | null> {
    return this.state.activeSession;
  }

  async getGameDetail(gameId: string): Promise<GameDetail> {
    const now = this.now();
    const snapshot = this.snapshot();
    const game = snapshot.games.find((item) => item.id === gameId);
    if (!game) throw new Error("Game not found in your library.");
    const found = this.seedFor(gameId);
    const manual = this.state.manualGames.find((item) => item.summary.id === gameId);
    let installations: Installation[];
    if (manual) {
      installations = [{ ...manual.installation, isPrimary: true }];
    } else if (found) {
      installations = buildInstallations(game, found.seed, found.index, now);
    } else {
      installations = [];
    }
    let launchProfiles: LaunchProfile[] = this.state.launchProfiles[gameId] ?? [];
    if (manual && launchProfiles.length === 0) {
      launchProfiles = [
        {
          id: `profile-${gameId}-default`,
          gameId,
          installationId: installations[0]?.id ?? null,
          name: "Direct launch",
          launchMethod: "direct_executable",
          arguments: [],
          isDefault: true,
          createdAt: now.toISOString(),
        },
      ];
    }
    const tags = game.genres.slice(0, 2).map((genre, index) => ({ id: `genre-${gameId}-${index}`, name: genre, color: null }));
    return {
      ...game,
      installations,
      launchProfiles,
      tags,
      collectionIds: snapshot.collections.filter((collection) => collection.gameIds.includes(gameId)).map((collection) => collection.id),
    };
  }

  async setFavorite(gameId: string, favorite: boolean): Promise<void> {
    this.state.favorites[gameId] = favorite;
    this.persist();
  }

  async setBacklog(gameId: string, status: BacklogStatus | null, progressPercent?: number, notes?: string | null): Promise<void> {
    if (status === null) {
      delete this.state.backlog[gameId];
      this.persist();
      return;
    }
    const now = this.now();
    const nowIso = now.toISOString();
    const entry = getStateFromRecord(this.state, gameId);
    const previous = entry.status;
    entry.status = status;
    if (progressPercent !== undefined) entry.progressPercent = Math.min(100, Math.max(0, Math.round(progressPercent)));
    if (status === "hundred_percent") entry.progressPercent = 100;
    if (notes !== undefined) entry.notes = notes;
    if (status === "playing" && !entry.startedAt) entry.startedAt = nowIso;
    if (status === "completed" || status === "hundred_percent") {
      if (!entry.completedAt) entry.completedAt = nowIso;
    } else if (status !== "abandoned" && previous !== status) {
      entry.completedAt = null;
    }
    entry.updatedAt = nowIso;
    this.state.backlog[gameId] = entry;
    this.persist();
  }

  async setBacklogProgress(gameId: string, progressPercent: number, notes?: string | null): Promise<void> {
    const entry = this.state.backlog[gameId];
    if (!entry) throw new Error("Add this game to your backlog before setting progress.");
    entry.progressPercent = Math.min(100, Math.max(0, Math.round(progressPercent)));
    if (notes !== undefined) entry.notes = notes;
    entry.updatedAt = this.now().toISOString();
    this.persist();
  }

  async saveLaunchProfile(input: SaveLaunchProfileInput): Promise<void> {
    const name = input.name.trim();
    if (!name || name.length > 60) throw new Error("Profile name must contain 1–60 characters.");
    if (input.arguments.length > 64 || input.arguments.some((arg) => arg.length > 2048 || arg.includes("\0"))) {
      throw new Error("Launch arguments exceed safe limits.");
    }
    const existing = this.state.launchProfiles[input.gameId] ?? [];
    if (existing.some((profile) => profile.name.toLowerCase() === name.toLowerCase())) {
      throw new Error("A launch profile with this name already exists.");
    }
    const profiles = input.isDefault ? existing.map((profile) => ({ ...profile, isDefault: false })) : existing;
    profiles.push({
      id: uid("profile"),
      gameId: input.gameId,
      installationId: input.installationId,
      name,
      launchMethod: input.launchMethod,
      arguments: input.arguments,
      isDefault: input.isDefault,
      createdAt: this.now().toISOString(),
    });
    this.state.launchProfiles[input.gameId] = profiles;
    this.persist();
  }

  async launchGame(gameId: string, installationId?: string | null, profileId?: string | null): Promise<{ displayCommand: string }> {
    const snapshot = this.snapshot();
    const game = snapshot.games.find((item) => item.id === gameId);
    if (!game) throw new Error("Game not found in your library.");
    if (!game.installed) throw new Error("This game is not installed. Install it in its original platform first.");
    if (this.state.activeSession) {
      if (this.state.activeSession.gameId === gameId) return { displayCommand: `preview://launch/${gameId} (already running)` };
      throw new Error("Another preview session is running. End it before launching a second game.");
    }
    const detail = await this.getGameDetail(gameId);
    const installation = installationId
      ? detail.installations.find((item) => item.id === installationId)
      : detail.installations.find((item) => item.isPrimary) ?? detail.installations[0];
    if (!installation) throw new Error("No installed copy was found for this game.");
    const profile = profileId ? detail.launchProfiles.find((item) => item.id === profileId) : detail.launchProfiles.find((item) => item.isDefault);
    const command = profile?.launchMethod === "direct_executable" ? `preview://direct/${installation.id}${profile.arguments.length ? ` ${profile.arguments.join(" ")}` : ""}` : `preview://${installation.launchUri ?? installation.id}`;
    this.state.activeSession = { gameId, startedAt: this.now().toISOString(), source: "preview" };
    this.persist();
    return { displayCommand: command };
  }

  async stopPreviewSession(): Promise<void> {
    const active = this.state.activeSession;
    if (!active) return;
    const now = this.now();
    const duration = Math.max(1, Math.floor((now.getTime() - new Date(active.startedAt).getTime()) / 1000));
    const snapshot = this.snapshot();
    const game = snapshot.games.find((item) => item.id === active.gameId);
    this.state.sessions.push({
      id: uid("preview-session"),
      gameId: active.gameId,
      gameTitle: game?.title ?? "Unknown game",
      installationId: null,
      startedAt: active.startedAt,
      endedAt: now.toISOString(),
      durationSeconds: duration,
      detectionSource: "preview_session",
      status: "completed",
    });
    this.state.activeSession = null;
    this.persist();
  }

  async scanPlatform(platform: Platform): Promise<ScanReport> {
    const descriptor = PREVIEW_PLATFORMS.find((item) => item.platform === platform);
    if (!descriptor || descriptor.integrationStatus === "planned") {
      throw new Error(descriptor?.summary ?? "This integration is not available yet.");
    }
    if (platform === "xbox" || platform === "ubisoft" || platform === "ea" || platform === "battlenet") {
      throw new Error(descriptor.summary);
    }
    if (platform === "manual") return { platform, discovered: 0, installations: 0, warnings: [] };
    const matches = ALL_GAME_SEEDS.filter((seed) => seed.platforms.some((presence) => presence.platform === platform && presence.installed));
    const discovered = platform === "steam" ? ALL_GAME_SEEDS.filter((seed) => seed.platforms.some((presence) => presence.platform === "steam")).length : matches.length;
    return {
      platform,
      discovered,
      installations: matches.length,
      warnings: ["Preview mode: sample results are shown instead of scanning this PC."],
    };
  }

  async connectSteamOwnership(apiKey: string, steamId: string): Promise<OwnershipReport> {
    const id = steamId.trim();
    const key = apiKey.trim();
    if (!id) throw new Error("Enter your Steam ID.");
    if (!/^7656119\d{10}$/.test(id)) {
      throw new Error("Steam ID must be the 17-digit number that starts with 7656119. It is in your Steam profile link.");
    }
    if (!key) throw new Error("Enter your Steam key. Installed games work without a key.");
    if (!/^[0-9a-fA-F]{32}$/.test(key)) {
      throw new Error("Steam keys are 32 letters and numbers. Copy the key again from steamcommunity.com/dev/apikey.");
    }
    const eligible = ALL_GAME_SEEDS.filter((seed) => seed.platforms.some((presence) => presence.platform === "steam"));
    const already = new Set(this.state.steamVerifiedIds);
    const newly = eligible.filter((seed) => !already.has(seed.id));
    this.state.steamVerifiedIds = eligible.map((seed) => seed.id);
    this.persist();
    return { platform: "steam", verifiedOwned: eligible.length, newlyLinked: newly.length };
  }

  private previewSteamReport(): SteamWebSyncReport {
    const steamGames = ALL_GAME_SEEDS.filter((seed) => seed.platforms.some((presence) => presence.platform === "steam"));
    return {
      accountId: "76561198000000000",
      displayName: "Preview Steam account",
      ownedGames: steamGames.length,
      playtimeGames: steamGames.length,
      syncedAt: this.now().toISOString(),
      warnings: [],
    };
  }

  async connectSteamWeb(): Promise<SteamWebSyncReport> {
    this.state.steamConnected = true;
    this.state.steamLastSyncedAt = this.now().toISOString();
    this.state.steamVerifiedIds = ALL_GAME_SEEDS.filter((seed) => seed.platforms.some((presence) => presence.platform === "steam")).map((seed) => seed.id);
    this.persist();
    return this.previewSteamReport();
  }

  async refreshSteamWeb(): Promise<SteamWebSyncReport> {
    if (!this.state.steamConnected || this.state.signedOut) {
      throw new Error("Steam is not connected. Sign in to Steam again.");
    }
    this.state.steamLastSyncedAt = this.now().toISOString();
    this.persist();
    return this.previewSteamReport();
  }

  async repairSteamMetadata(): Promise<{ checked: number; updated: number; remaining: number; warnings: string[] }> {
    return { checked: 0, updated: 0, remaining: 0, warnings: [] };
  }

  async disconnectSteam(): Promise<void> {
    this.state.steamConnected = false;
    this.state.steamLastSyncedAt = null;
    this.state.steamVerifiedIds = [];
    this.persist();
  }

  async addManualGame(input: ManualGameInput): Promise<string> {
    const title = input.title.trim();
    if (!title) throw new Error("Enter a title.");
    if (!input.installPath.trim()) throw new Error("Enter an installation folder.");
    if (!input.executablePath?.trim() && !input.launchUri?.trim()) throw new Error("Enter a game file or a launch link.");
    if (input.launchUri && !/^(steam|com\.epicgames\.launcher|goggalaxy):/i.test(input.launchUri.trim())) {
      throw new Error("Only Steam, Epic Games, and GOG launch links are supported.");
    }
    const now = this.now();
    const id = uid("manual");
    const summary: GameSummary = {
      id,
      title,
      description: "Added by hand. Not verified.",
      developer: null,
      publisher: null,
      releaseDate: null,
      genres: input.genres ?? [],
      coverUrl: null,
      heroUrl: null,
      accentColor: "#C5F36A",
      artKey: "paper-kingdoms",
      platforms: [{ platform: "manual", ownershipVerified: false, installed: true }],
      favorite: false,
      installed: true,
      ownershipVerified: false,
      totalPlaytimeSeconds: 0,
      lastPlayedAt: null,
      backlogStatus: null,
      createdAt: now.toISOString(),
      updatedAt: now.toISOString(),
    };
    const installation: Installation = {
      id: `manual:${id}`,
      gameId: id,
      platform: "manual",
      sourceIdentityId: null,
      installPath: input.installPath.trim(),
      executablePath: input.executablePath?.trim() || null,
      launchUri: input.launchUri?.trim() || null,
      label: "Hand-added copy",
      isPrimary: true,
      status: "installed",
      detectedAt: now.toISOString(),
      lastSeenAt: now.toISOString(),
    };
    this.state.manualGames.push({ summary, installation });
    this.persist();
    return id;
  }

  async createCollection(name: string, description?: string | null, color?: string | null): Promise<void> {
    const trimmed = name.trim();
    if (!trimmed) throw new Error("Enter a collection name.");
    const nowIso = this.now().toISOString();
    this.state.collections.push({
      id: uid("collection"),
      name: trimmed.slice(0, 80),
      description: description?.trim() || null,
      color: color || "#C5F36A",
      gameIds: [],
      createdAt: nowIso,
      updatedAt: nowIso,
    });
    this.persist();
  }

  async setCollectionGames(collectionId: string, gameIds: string[]): Promise<void> {
    const collection = this.state.collections.find((item) => item.id === collectionId);
    if (!collection) throw new Error("Collection not found.");
    const known = new Set(this.snapshot().games.map((game) => game.id));
    collection.gameIds = [...new Set(gameIds)].filter((id) => known.has(id));
    collection.updatedAt = this.now().toISOString();
    this.persist();
  }

  async activateTheme(themeId: string): Promise<void> {
    const snapshot = this.snapshot();
    if (!snapshot.themes.some((theme) => theme.id === themeId)) throw new Error("Theme not found.");
    this.state.themeId = themeId;
    this.persist();
  }

  async installTheme(json: string): Promise<void> {
    const manifest = parseThemeJson(json);
    if (BUILTIN_THEMES.some((theme) => theme.id === manifest.id)) throw new Error("Built-in themes cannot be replaced.");
    const nowIso = this.now().toISOString();
    const existing = this.state.communityThemes.findIndex((theme) => theme.id === manifest.id);
    const view: ThemeView = { ...manifest, source: "community", active: false, installedAt: nowIso };
    if (existing >= 0) this.state.communityThemes[existing] = view;
    else this.state.communityThemes.push(view);
    this.persist();
  }

  async removeTheme(themeId: string): Promise<void> {
    if (BUILTIN_THEMES.some((theme) => theme.id === themeId)) throw new Error("Built-in themes cannot be removed.");
    if (this.state.themeId === themeId) throw new Error("Activate another theme before removing this one.");
    this.state.communityThemes = this.state.communityThemes.filter((theme) => theme.id !== themeId);
    this.persist();
  }

  async setExtensionEnabled(extensionId: string, enabled: boolean): Promise<void> {
    const extension = this.state.extensions.find((item) => item.id === extensionId);
    if (!extension) throw new Error("Extension not found.");
    extension.enabled = enabled;
    extension.updatedAt = this.now().toISOString();
    this.persist();
  }

  async setExtensionPermission(extensionId: string, capability: ExtensionCapability, granted: boolean): Promise<void> {
    const extension = this.state.extensions.find((item) => item.id === extensionId);
    if (!extension) throw new Error("Extension not found.");
    if (!extension.permissions.includes(capability)) throw new Error(`This extension does not declare "${capability}".`);
    const nowIso = this.now().toISOString();
    if (granted) {
      if (!extension.grantedPermissions.includes(capability)) extension.grantedPermissions.push(capability);
      extension.revokedPermissions = extension.revokedPermissions.filter((item) => item !== capability);
    } else {
      extension.grantedPermissions = extension.grantedPermissions.filter((item) => item !== capability);
      if (!extension.revokedPermissions.includes(capability)) extension.revokedPermissions.push(capability);
    }
    extension.updatedAt = nowIso;
    this.persist();
  }

  async runExtension(extensionId: string): Promise<ExtensionRunResult> {
    const extension = this.state.extensions.find((item) => item.id === extensionId);
    if (!extension) throw new Error("Extension not found.");
    if (!extension.enabled) throw new Error(`Extension "${extensionId}" is disabled.`);
    if (!extension.grantedPermissions.includes("library.read")) throw new Error("This extension needs permission to read your library.");
    const count = this.snapshot().games.length;
    return {
      extensionId,
      output: {
        widget: extensionId,
        headline: count > 0 ? `${count} games linked` : "Library empty",
        libraryLinked: count > 0,
      },
      fuelLimit: extension.limits.fuel,
      fuelUsed: 18_420,
    };
  }

  async updateProfile(patch: Partial<Pick<ProfileSettings, "displayName" | "bio" | "avatarColor" | "visibility" | "sharePlaytime" | "shareAchievements" | "shareActivity" | "shareCollections">>): Promise<void> {
    const profile = this.state.profile;
    if (patch.displayName !== undefined) {
      const name = patch.displayName.trim();
      if (!name) throw new Error("Enter a display name.");
      profile.displayName = name.slice(0, 60);
    }
    if (patch.bio !== undefined) profile.bio = patch.bio.slice(0, 280);
    if (patch.avatarColor !== undefined) {
      if (!/^#[0-9a-fA-F]{6}$/.test(patch.avatarColor)) throw new Error("Avatar color must be a six-digit color code like #60466F.");
      profile.avatarColor = patch.avatarColor;
    }
    for (const field of ["visibility", "sharePlaytime", "shareAchievements", "shareActivity", "shareCollections"] as const) {
      if (patch[field] !== undefined) {
        (profile as unknown as Record<string, unknown>)[field] = patch[field];
      }
    }
    profile.updatedAt = this.now().toISOString();
    this.persist();
  }

  async setProfileImage(kind: ProfileImageKind, dataUrl: string): Promise<void> {
    const error = validateImageDataUrl(dataUrl, kind);
    if (error) throw new Error(error);
    if (kind === "avatar") this.state.profile.avatarDataUrl = dataUrl;
    else this.state.profile.bannerDataUrl = dataUrl;
    this.state.profile.updatedAt = this.now().toISOString();
    this.persist();
  }

  async removeProfileImage(kind: ProfileImageKind): Promise<void> {
    if (kind === "avatar") this.state.profile.avatarDataUrl = null;
    else this.state.profile.bannerDataUrl = null;
    this.state.profile.updatedAt = this.now().toISOString();
    this.persist();
  }

  async setDashboard(layout: DashboardWidget[]): Promise<void> {
    const allowed: DashboardWidgetId[] = ["hero", "continue", "week", "backlog", "pulse", "recent", "favorites"];
    const seen = new Set<string>();
    const cleaned = layout.filter((widget) => {
      if (!allowed.includes(widget.id) || seen.has(widget.id)) return false;
      seen.add(widget.id);
      return true;
    });
    // Keep every widget in the persisted layout so hidden widgets can be re-enabled later.
    for (const id of allowed) if (!seen.has(id)) cleaned.push({ id, visible: false });
    this.state.dashboard = cleaned;
    this.persist();
  }

  async setAppearance(patch: Partial<AppearanceSettings>): Promise<void> {
    this.state.appearance = { ...this.state.appearance, ...patch };
    this.persist();
  }

  async setFeaturedGame(gameId: string): Promise<void> {
    if (!this.snapshot().games.some((game) => game.id === gameId)) throw new Error("Game not found.");
    this.state.featuredGameId = gameId;
    this.persist();
  }

  async addWishlist(input: { gameId: string; title: string; targetPriceCents?: number | null; currency?: string; notes?: string | null; releaseNotify?: boolean; storeUrl?: string | null }): Promise<void> {
    if (this.state.wishlist.some((item) => item.id === input.gameId)) throw new Error("This game is already on your wishlist.");
    if (input.targetPriceCents !== undefined && input.targetPriceCents !== null && (input.targetPriceCents < 0 || input.targetPriceCents > 1_000_000_00)) {
      throw new Error("Enter a sensible target price.");
    }
    if (input.storeUrl && !/^https:\/\//i.test(input.storeUrl)) throw new Error("Store links must start with https://.");
    const item: WishlistItem = {
      id: input.gameId,
      title: input.title,
      storeUrl: input.storeUrl ?? null,
      targetPriceCents: input.targetPriceCents ?? null,
      currency: (input.currency ?? "USD").toUpperCase().slice(0, 3),
      notes: input.notes?.trim() || null,
      releaseNotify: input.releaseNotify ?? false,
      addedAt: this.now().toISOString(),
    };
    this.state.wishlist.push(item);
    this.persist();
  }

  async removeWishlist(gameId: string): Promise<void> {
    this.state.wishlist = this.state.wishlist.filter((item) => item.id !== gameId);
    this.persist();
  }

  async syncNow(): Promise<SyncRunResult> {
    this.state.lastSyncAt = this.now().toISOString();
    this.persist();
    // Preview data is local-only. No request is sent and no sync is simulated.
    return { pushed: 0, pulled: 0, previewOnly: true };
  }

  async login(email: string, password: string, displayName?: string): Promise<void> {
    if (!email.includes("@") || password.length < 8) throw new Error("Enter a valid email and a password of at least 8 characters.");
    this.state.signedOut = false;
    if (displayName?.trim()) this.state.profile.displayName = displayName.trim();
    this.persist();
  }

  async register(email: string, password: string, displayName: string): Promise<void> {
    if (!email.includes("@")) throw new Error("Enter a valid email address.");
    if (password.length < 10) throw new Error("Use at least 10 characters for your password.");
    if (!displayName.trim()) throw new Error("Enter a display name.");
    this.state.signedOut = false;
    this.state.profile.displayName = displayName.trim();
    this.persist();
  }

  async logout(): Promise<void> {
    this.state.signedOut = true;
    this.state.activeSession = null;
    this.persist();
  }

  resetPreview(): void {
    this.state = createDemoState(this.now());
    this.persist();
  }
}

export { validateTheme };
