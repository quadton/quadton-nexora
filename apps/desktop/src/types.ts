export type Platform = "steam" | "epic" | "gog" | "xbox" | "ubisoft" | "ea" | "battlenet" | "rockstar" | "amazon" | "itch" | "manual";

export const BACKLOG_STATUSES = ["want_to_play", "playing", "paused", "completed", "abandoned", "hundred_percent"] as const;
export type BacklogStatus = (typeof BACKLOG_STATUSES)[number];

export const BACKLOG_LABELS: Record<BacklogStatus, string> = {
  want_to_play: "Want to play",
  playing: "Playing",
  paused: "Paused",
  completed: "Completed",
  abandoned: "Abandoned",
  hundred_percent: "100% completed",
};

export type CapabilityLevel = "supported" | "requires_credentials" | "unavailable";

export interface Capability {
  level: CapabilityLevel;
  detail: string;
}

export interface CapabilityMatrix {
  authentication: Capability;
  ownershipVerification: Capability;
  libraryRetrieval: Capability;
  installationDetection: Capability;
  launching: Capability;
  achievements: Capability;
  playtime: Capability;
  metadata: Capability;
}

export interface PlatformDescriptor {
  platform: Platform;
  displayName: string;
  integrationStatus: "available" | "local_only" | "planned";
  summary: string;
  capabilities: CapabilityMatrix;
}

export interface PlatformPresence {
  platform: Platform;
  ownershipVerified: boolean;
  installed: boolean;
}

export type ArtKey =
  | "hollow-signal"
  | "aurora-drift"
  | "bramblewake"
  | "cinder-court"
  | "starless-vale"
  | "glass-harbor"
  | "emberwake"
  | "low-orbit"
  | "mosslight"
  | "paper-kingdoms";

export interface GameSummary {
  id: string;
  title: string;
  description: string | null;
  developer: string | null;
  publisher: string | null;
  releaseDate: string | null;
  genres: string[];
  coverUrl: string | null;
  heroUrl: string | null;
  accentColor: string | null;
  artKey?: ArtKey | null;
  platforms: PlatformPresence[];
  favorite: boolean;
  installed: boolean;
  ownershipVerified: boolean;
  totalPlaytimeSeconds: number;
  lastPlayedAt: string | null;
  backlogStatus: BacklogStatus | null;
  createdAt: string;
  updatedAt: string;
}

export interface Installation {
  id: string;
  gameId: string;
  platform: Platform;
  sourceIdentityId: string | null;
  installPath: string;
  executablePath: string | null;
  launchUri: string | null;
  label: string;
  isPrimary: boolean;
  status: "installed" | "missing" | "unverified";
  detectedAt: string;
  lastSeenAt: string;
}

export type LaunchMethod = "platform_uri" | "direct_executable";

export interface LaunchProfile {
  id: string;
  gameId: string;
  installationId: string | null;
  name: string;
  launchMethod: LaunchMethod;
  arguments: string[];
  isDefault: boolean;
  createdAt: string;
}

export interface Tag {
  id: string;
  name: string;
  color: string | null;
}

export interface PlatformPlaytime {
  platform: Platform;
  platformGameId: string;
  playtimeMinutes: number;
  fetchedAt: string;
}

export interface GameDetail extends GameSummary {
  installations: Installation[];
  launchProfiles: LaunchProfile[];
  tags: Tag[];
  collectionIds: string[];
  /** Official playtime reported by platform APIs (for example Steam GetOwnedGames), kept separate from detected playtime. */
  platformPlaytime?: PlatformPlaytime[];
}

export interface Collection {
  id: string;
  name: string;
  description: string | null;
  color: string | null;
  gameIds: string[];
  createdAt: string;
  updatedAt: string;
}

export interface PlaySession {
  id: string;
  gameId: string;
  gameTitle: string;
  installationId: string | null;
  startedAt: string;
  endedAt: string | null;
  durationSeconds: number;
  detectionSource: string;
  status: "active" | "completed" | "interrupted";
}

export interface DailyPlaytime {
  day: string;
  seconds: number;
}

export interface TopGamePlaytime {
  gameId: string;
  title: string;
  coverUrl: string | null;
  seconds: number;
  sessions: number;
}

export interface PlaytimeSummary {
  totalSeconds: number;
  todaySeconds: number;
  weekSeconds: number;
  monthSeconds: number;
  trackedSessions: number;
  averageSessionSeconds: number;
  longestSessionSeconds: number;
}

export interface PlaytimeReport {
  summary: PlaytimeSummary;
  daily: DailyPlaytime[];
  topGames: TopGamePlaytime[];
  recentSessions: PlaySession[];
}

export interface BacklogItem {
  gameId: string;
  title: string;
  coverUrl: string | null;
  accentColor: string | null;
  status: BacklogStatus;
  progressPercent: number;
  notes: string | null;
  startedAt: string | null;
  completedAt: string | null;
  updatedAt: string;
  totalPlaytimeSeconds: number;
}

export interface BacklogStats {
  total: number;
  active: number;
  finished: number;
  byStatus: Record<string, number>;
}

export interface BacklogOverview {
  items: BacklogItem[];
  stats: BacklogStats;
}

export interface ThemeCompatibility {
  minAppVersion: string;
  colorMode: "dark" | "light";
}

export interface ThemePreview {
  background: string;
  surface: string;
  accent: string;
  text: string;
}

export interface ThemeManifest {
  schemaVersion: string;
  id: string;
  name: string;
  version: string;
  author: string;
  description?: string;
  compatibility: ThemeCompatibility;
  preview: ThemePreview;
  tokens: Record<string, string>;
}

export interface ThemeView extends ThemeManifest {
  source: "builtin" | "local" | "community";
  active: boolean;
  installedAt: string;
}

export type ExtensionKind = "theme" | "ui" | "core" | "platform";
export type ExtensionCapability =
  | "library.read"
  | "stats.read"
  | "events.read"
  | "network"
  | "filesystem.read"
  | "filesystem.write";

export interface ExtensionLimits {
  fuel: number;
  memoryMb: number;
}

export interface ExtensionView {
  schemaVersion: string;
  id: string;
  name: string;
  version: string;
  kind: ExtensionKind;
  author: string;
  description: string;
  apiVersion: string;
  entrypoint: string;
  permissions: ExtensionCapability[];
  limits: ExtensionLimits;
  homepage?: string | null;
  enabled: boolean;
  grantedPermissions: ExtensionCapability[];
  revokedPermissions: ExtensionCapability[];
  packagePath: string;
  installedAt: string;
  updatedAt: string;
}

export interface ExtensionRunResult {
  extensionId: string;
  output: {
    widget: string;
    headline: string;
    libraryLinked: boolean;
    playtimeSeconds?: number;
  };
  fuelLimit: number;
  fuelUsed: number;
}

export interface WishlistItem {
  id: string;
  title: string;
  storeUrl: string | null;
  targetPriceCents: number | null;
  currency: string;
  notes: string | null;
  releaseNotify: boolean;
  addedAt: string;
}

export type Visibility = "private" | "friends" | "public";

export type ProfileImageKind = "avatar" | "banner";

export interface ProfileSettings {
  displayName: string;
  bio: string;
  avatarColor: string;
  /** Uploaded picture as a PNG/JPEG/WebP data URL. Null means initials on avatarColor. */
  avatarDataUrl: string | null;
  /** Uploaded banner as a PNG/JPEG/WebP data URL. */
  bannerDataUrl: string | null;
  visibility: Visibility;
  sharePlaytime: boolean;
  shareAchievements: boolean;
  shareActivity: boolean;
  shareCollections: boolean;
  updatedAt: string;
}

export type DashboardWidgetId = "hero" | "continue" | "week" | "backlog" | "pulse" | "recent" | "favorites";

export interface DashboardWidget {
  id: DashboardWidgetId;
  visible: boolean;
}

export interface AppearanceSettings {
  reduceMotion: boolean;
  cardDensity: "comfortable" | "compact";
  background: "ambient" | "plum" | "graphite" | "none";
}

export interface SyncStatus {
  pending: number;
  failed: number;
  lastPullCursor: number;
  lastSyncAt: string | null;
  lastError: string | null;
}

export interface AccountView {
  userId: string;
  email: string;
  displayName: string;
}

export interface FriendPreview {
  id: string;
  name: string;
  handle: string;
  avatarColor: string;
  avatarDataUrl?: string | null;
  status: "friends" | "incoming" | "outgoing";
  favoriteGenre: string;
  weekSeconds: number;
}

export interface ActivityPreview {
  id: string;
  actorName: string;
  avatarColor: string;
  avatarDataUrl?: string | null;
  summary: string;
  detail: string;
  at: string;
}

export interface AchievementSummary {
  gameId: string;
  title: string;
  unlocked: number;
  total: number;
  latest: string | null;
  source: string;
}

export interface CatalogGame {
  id: string;
  title: string;
  summary: string;
  developer: string;
  publisher: string;
  genres: string[];
  releaseDate: string;
  artKey: ArtKey;
  accentColor: string;
  trendingScore: number;
  storeName: string | null;
  storeUrl: string | null;
}

export interface ManualGameInput {
  title: string;
  installPath: string;
  executablePath?: string;
  launchUri?: string;
  genres?: string[];
}

export interface ScanReport {
  platform: Platform;
  discovered: number;
  installations: number;
  warnings: string[];
}

export interface OwnershipReport {
  platform: Platform;
  verifiedOwned: number;
  newlyLinked: number;
}

export interface SteamWebSyncReport {
  accountId: string;
  displayName: string;
  ownedGames: number;
  playtimeGames: number;
  syncedAt: string;
  warnings?: string[];
}

export interface SteamMetadataReport {
  checked: number;
  updated: number;
  remaining: number;
  warnings?: string[];
}

export interface ActiveSession {
  gameId: string;
  startedAt: string;
  source: "preview" | "desktop";
}

export interface PlatformAccount {
  id: string;
  platform: Platform;
  externalAccountId?: string | null;
  displayName: string | null;
  connectionState: string;
  lastSyncedAt: string | null;
  verifiedGames: number;
}

export interface AppSnapshot {
  appVersion: string;
  mode: "desktop" | "preview";
  account: AccountView | null;
  games: GameSummary[];
  collections: Collection[];
  backlog: BacklogOverview;
  playtime: PlaytimeReport;
  themes: ThemeView[];
  activeThemeId: string;
  extensions: ExtensionView[];
  platforms: PlatformDescriptor[];
  platformAccounts: PlatformAccount[];
  sync: SyncStatus;
  profile: ProfileSettings;
  dashboard: DashboardWidget[];
  wishlist: WishlistItem[];
  catalog: CatalogGame[];
  activeSession: ActiveSession | null;
  friends: FriendPreview[];
  activityFeed: ActivityPreview[];
  achievements: AchievementSummary[];
  appearance: AppearanceSettings;
  activeTheme: ThemeManifest;
  featuredGameId: string | null;
}

export interface SyncRunResult {
  pushed: number;
  pulled: number;
  rejected?: string[];
  previewOnly?: boolean;
}

export interface SaveLaunchProfileInput {
  gameId: string;
  installationId: string | null;
  name: string;
  launchMethod: LaunchMethod;
  arguments: string[];
  isDefault: boolean;
}

export interface AuthResult {
  user: AccountView;
  deviceName: string;
}
