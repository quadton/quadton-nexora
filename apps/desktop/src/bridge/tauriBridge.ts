import { invoke } from "@tauri-apps/api/core";
import type {
  ActiveSession,
  AppearanceSettings,
  AppSnapshot,
  BacklogStatus,
  DashboardWidget,
  ExtensionCapability,
  ExtensionRunResult,
  GameDetail,
  ManualGameInput,
  OwnershipReport,
  ProfileImageKind,
  ProfileSettings,
  SaveLaunchProfileInput,
  ScanReport,
  SteamWebSyncReport,
  SteamMetadataReport,
  SyncRunResult,
  WishlistItem,
  Platform,
} from "../types";

function cleanError(error: unknown): Error {
  if (typeof error === "string") return new Error(error);
  if (error && typeof error === "object" && "message" in error && typeof (error as { message: unknown }).message === "string") {
    return new Error((error as { message: string }).message);
  }
  return new Error("The desktop core returned an unexpected error.");
}

/** Adapter over the narrow, explicitly allow-listed Tauri IPC commands. */
export class TauriBridge {
  readonly isDemo = false;

  private async call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
    try {
      return await invoke<T>(command, args);
    } catch (error) {
      throw cleanError(error);
    }
  }

  bootstrap(): Promise<AppSnapshot> {
    return this.call("get_bootstrap");
  }

  getActiveSession(): Promise<ActiveSession | null> {
    return this.call("get_active_session");
  }

  getGameDetail(gameId: string): Promise<GameDetail> {
    return this.call("get_game_detail", { gameId });
  }

  async setFavorite(gameId: string, favorite: boolean): Promise<void> {
    await this.call("set_favorite", { gameId, favorite });
  }

  async setBacklog(gameId: string, status: BacklogStatus | null, progressPercent?: number, notes?: string | null): Promise<void> {
    await this.call("set_backlog", { gameId, status, progressPercent: progressPercent ?? null, notes: notes ?? null });
  }

  async setBacklogProgress(gameId: string, progressPercent: number, notes?: string | null): Promise<void> {
    await this.call("set_backlog_progress", { gameId, progressPercent, notes: notes ?? null });
  }

  async saveLaunchProfile(input: SaveLaunchProfileInput): Promise<void> {
    await this.call("save_launch_profile", { input });
  }

  launchGame(gameId: string, installationId?: string | null, profileId?: string | null): Promise<{ displayCommand: string }> {
    return this.call("launch_game", { gameId, installationId: installationId ?? null, profileId: profileId ?? null });
  }

  async stopPreviewSession(): Promise<void> {
    throw new Error("Play sessions stop automatically when the game process exits in the desktop app.");
  }

  scanPlatform(platform: Platform): Promise<ScanReport> {
    return this.call("scan_platform", { platform });
  }

  connectSteamOwnership(apiKey: string, steamId: string): Promise<OwnershipReport> {
    return this.call("connect_steam_ownership", { apiKey, steamId });
  }

  connectSteamWeb(): Promise<SteamWebSyncReport> {
    return this.call("connect_steam_web");
  }

  refreshSteamWeb(): Promise<SteamWebSyncReport> {
    return this.call("refresh_steam_web");
  }

  repairSteamMetadata(): Promise<SteamMetadataReport> {
    return this.call("repair_steam_metadata");
  }

  async disconnectSteam(): Promise<void> {
    await this.call("disconnect_steam");
  }

  addManualGame(input: ManualGameInput): Promise<string> {
    return this.call("add_manual_game", { input });
  }

  async createCollection(name: string, description?: string | null, color?: string | null): Promise<void> {
    await this.call("create_collection", { name, description: description ?? null, color: color ?? null });
  }

  async setCollectionGames(collectionId: string, gameIds: string[]): Promise<void> {
    await this.call("set_collection_games", { collectionId, gameIds });
  }

  async activateTheme(themeId: string): Promise<void> {
    await this.call("activate_theme", { themeId });
  }

  async installTheme(json: string): Promise<void> {
    await this.call("install_theme", { json });
  }

  async removeTheme(themeId: string): Promise<void> {
    await this.call("remove_theme", { themeId });
  }

  async setExtensionEnabled(extensionId: string, enabled: boolean): Promise<void> {
    await this.call("set_extension_enabled", { extensionId, enabled });
  }

  async setExtensionPermission(extensionId: string, capability: ExtensionCapability, granted: boolean): Promise<void> {
    await this.call("set_extension_permission", { extensionId, capability, granted });
  }

  runExtension(extensionId: string): Promise<ExtensionRunResult> {
    return this.call("run_extension", { extensionId });
  }

  async updateProfile(patch: Partial<Pick<ProfileSettings, "displayName" | "bio" | "avatarColor" | "visibility" | "sharePlaytime" | "shareAchievements" | "shareActivity" | "shareCollections">>): Promise<void> {
    await this.call("update_profile", { patch });
  }

  async setProfileImage(kind: ProfileImageKind, dataUrl: string): Promise<void> {
    await this.call("set_profile_image", { kind, dataUrl });
  }

  async removeProfileImage(kind: ProfileImageKind): Promise<void> {
    await this.call("remove_profile_image", { kind });
  }

  async setDashboard(layout: DashboardWidget[]): Promise<void> {
    await this.call("set_dashboard", { layout });
  }

  async setAppearance(patch: Partial<AppearanceSettings>): Promise<void> {
    await this.call("set_appearance", { patch });
  }

  async setFeaturedGame(gameId: string): Promise<void> {
    await this.call("set_featured_game", { gameId });
  }

  async addWishlist(input: { gameId: string; title: string; targetPriceCents?: number | null; currency?: string; notes?: string | null; releaseNotify?: boolean; storeUrl?: string | null }): Promise<void> {
    const payload: Omit<WishlistItem, "addedAt"> = {
      id: input.gameId,
      title: input.title,
      storeUrl: input.storeUrl ?? null,
      targetPriceCents: input.targetPriceCents ?? null,
      currency: (input.currency ?? "USD").toUpperCase().slice(0, 3),
      notes: input.notes ?? null,
      releaseNotify: input.releaseNotify ?? false,
    };
    await this.call("add_wishlist", { input: payload });
  }

  async removeWishlist(gameId: string): Promise<void> {
    await this.call("remove_wishlist", { gameId });
  }

  syncNow(): Promise<SyncRunResult> {
    return this.call("sync_now");
  }

  async login(email: string, password: string): Promise<void> {
    await this.call("login", { email, password });
  }

  async register(email: string, password: string, displayName: string): Promise<void> {
    await this.call("register", { email, password, displayName });
  }

  async logout(): Promise<void> {
    await this.call("logout");
  }
}

export type NexoraBridge = TauriBridge;
