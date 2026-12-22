import { beforeEach, describe, expect, it } from "vitest";
import type { NexoraBridge } from "./contract";
import { DemoBridge, PREVIEW_STORAGE_KEY } from "./demoBridge";

function makeBridge(startIso = "2026-12-19T12:00:00Z") {
  let nowMs = Date.parse(startIso);
  const bridge = new DemoBridge(() => new Date(nowMs));
  return {
    bridge: bridge as unknown as NexoraBridge,
    advance(seconds: number) {
      nowMs += seconds * 1000;
    },
  };
}

beforeEach(() => {
  localStorage.clear();
});

describe("DemoBridge bootstrap", () => {
  it("seeds a complete offline library without network access", async () => {
    const { bridge } = makeBridge();
    const snapshot = await bridge.bootstrap();
    expect(snapshot.mode).toBe("preview");
    expect(snapshot.account?.displayName).toBe("Nova");
    expect(snapshot.games).toHaveLength(36);
    expect(snapshot.games.filter((game) => game.ownershipVerified).every((game) => game.platforms.some((presence) => presence.platform === "steam" && presence.ownershipVerified))).toBe(true);
    expect(snapshot.games.find((game) => game.id === "bramblewake")?.ownershipVerified).toBe(false);
    expect(snapshot.games.find((game) => game.id === "atlas-of-small-things")?.installed).toBe(true);
    expect(snapshot.backlog.items.some((item) => item.gameId === "hollow-signal" && item.status === "playing")).toBe(true);
    expect(snapshot.themes).toHaveLength(2);
    expect(snapshot.extensions.some((extension) => extension.id === "playtime-pulse" && extension.enabled)).toBe(true);
    expect(snapshot.catalog.length).toBeGreaterThanOrEqual(14);
  });
});

describe("DemoBridge library mutations", () => {
  it("toggles favorites and persists across bridge instances", async () => {
    const { bridge } = makeBridge();
    await bridge.setFavorite("glass-harbor", true);
    const fresh = await makeBridge().bridge.bootstrap();
    expect(fresh.games.find((game) => game.id === "glass-harbor")?.favorite).toBe(true);
    expect(JSON.parse(localStorage.getItem(PREVIEW_STORAGE_KEY) ?? "{}")).toBeTruthy();
  });

  it("moves backlog items and keeps completion dates explicit", async () => {
    const { bridge } = makeBridge();
    await bridge.setBacklog("glass-harbor", "playing", 35, "Chapter two");
    let snapshot = await bridge.bootstrap();
    let entry = snapshot.backlog.items.find((item) => item.gameId === "glass-harbor");
    expect(entry).toMatchObject({ status: "playing", progressPercent: 35, notes: "Chapter two", completedAt: null });
    expect(snapshot.games.find((game) => game.id === "glass-harbor")?.backlogStatus).toBe("playing");

    await bridge.setBacklog("glass-harbor", "completed", 100, "Done");
    snapshot = await bridge.bootstrap();
    entry = snapshot.backlog.items.find((item) => item.gameId === "glass-harbor");
    expect(entry).toMatchObject({ status: "completed", progressPercent: 100, completedAt: "2026-12-19T12:00:00.000Z" });

    await bridge.setBacklog("glass-harbor", "paused", 60, null);
    snapshot = await bridge.bootstrap();
    expect(snapshot.backlog.items.find((item) => item.gameId === "glass-harbor")?.completedAt).toBeNull();

    await bridge.setBacklog("glass-harbor", null);
    snapshot = await bridge.bootstrap();
    expect(snapshot.backlog.items.some((item) => item.gameId === "glass-harbor")).toBe(false);
  });

  it("validates progress updates and manual game input", async () => {
    const { bridge } = makeBridge();
    await expect(bridge.setBacklogProgress("atlas-of-small-things", 50)).rejects.toThrow(/backlog/);
    await expect(bridge.addManualGame({ title: " ", installPath: "/games/x", executablePath: "/games/x/game" })).rejects.toThrow(/title/);
    await expect(bridge.addManualGame({ title: "X", installPath: "/games/x", launchUri: "https://example.com" })).rejects.toThrow(/Only Steam/);
    const id = await bridge.addManualGame({ title: "Local Jam", installPath: "/games/local-jam", executablePath: "/games/local-jam/run" });
    const snapshot = await bridge.bootstrap();
    const added = snapshot.games.find((game) => game.id === id);
    expect(added?.ownershipVerified).toBe(false);
    expect(added?.installed).toBe(true);
    expect(snapshot.games).toHaveLength(37);
    const detail = await bridge.getGameDetail(id);
    expect(detail.installations[0].installPath).toBe("/games/local-jam");
    expect(detail.launchProfiles[0].launchMethod).toBe("direct_executable");
  });

  it("creates collections and ignores unknown game ids", async () => {
    const { bridge } = makeBridge();
    await expect(bridge.createCollection("  ")).rejects.toThrow(/name/);
    await bridge.createCollection("Sunday co-op", "Short sessions", "#7EE0D0");
    const snapshot = await bridge.bootstrap();
    const collection = snapshot.collections.find((item) => item.name === "Sunday co-op");
    expect(collection).toBeTruthy();
    await bridge.setCollectionGames(collection!.id, ["hollow-signal", "not-a-game", "hollow-signal"]);
    const after = await bridge.bootstrap();
    expect(after.collections.find((item) => item.id === collection!.id)?.gameIds).toEqual(["hollow-signal"]);
  });
});

describe("DemoBridge launching and detection", () => {
  it("simulates an installed game session and records detected playtime on stop", async () => {
    const { bridge, advance } = makeBridge();
    await expect(bridge.launchGame("starless-vale")).rejects.toThrow(/not installed/);
    const started = await bridge.launchGame("atlas-of-small-things");
    expect(started.displayCommand).toBe("preview://steam://rungameid/378591");
    const during = await bridge.bootstrap();
    expect(during.activeSession?.gameId).toBe("atlas-of-small-things");
    await expect(bridge.launchGame("aurora-drift")).rejects.toThrow(/Another preview session/);
    advance(125);
    await bridge.stopPreviewSession();
    const after = await bridge.bootstrap();
    expect(after.activeSession).toBeNull();
    const recorded = after.playtime.recentSessions.find((session) => session.gameId === "atlas-of-small-things" && session.durationSeconds === 125);
    expect(recorded?.status).toBe("completed");
    expect(after.playtime.summary.totalSeconds).toBe(during.playtime.summary.totalSeconds + 125);
    expect(after.playtime.summary.trackedSessions).toBe(during.playtime.summary.trackedSessions + 1);
  });

  it("scans every local store without marking a store as connected", async () => {
    const { bridge } = makeBridge();
    const report = await bridge.scanPlatform("steam");
    expect(report.platform).toBe("steam");
    expect(report.installations).toBeGreaterThan(0);
    expect(report.warnings[0]).toMatch(/sample/i);
    for (const platform of ["ea", "ubisoft", "battlenet", "rockstar", "amazon", "itch", "xbox"] as const) {
      const local = await bridge.scanPlatform(platform);
      expect(local.platform).toBe(platform);
      expect(local.warnings[0]).toMatch(/sample/i);
    }
    const snapshot = await bridge.bootstrap();
    expect(snapshot.platformAccounts.map((account) => account.platform)).toEqual(["steam"]);
  });

  it("validates Steam ownership linking input and keeps the key optional in wording", async () => {
    const { bridge } = makeBridge();
    const key = "0123456789ABCDEF0123456789ABCDEF";
    await expect(bridge.connectSteamOwnership(key, "123")).rejects.toThrow(/17-digit/);
    await expect(bridge.connectSteamOwnership(key, "12345678901234567")).rejects.toThrow(/starts with 7656119/);
    await expect(bridge.connectSteamOwnership("", "76561198000000000")).rejects.toThrow(/Installed games work without a key/);
    await expect(bridge.connectSteamOwnership("preview-key", "76561198000000000")).rejects.toThrow(/32 letters and numbers/);
    // Scanning local installs works with no key at all.
    const scan = await bridge.scanPlatform("steam");
    expect(scan.installations).toBeGreaterThan(0);
    const report = await bridge.connectSteamOwnership(key, "76561198000000000");
    expect(report.platform).toBe("steam");
    expect(report.verifiedOwned).toBeGreaterThan(0);
  });
});

describe("DemoBridge themes and extensions", () => {
  const manifest = JSON.stringify({
    schemaVersion: "1.0",
    id: "community-moss",
    name: "Moss",
    version: "1.0.0",
    author: "Nova",
    compatibility: { minAppVersion: "0.1.0", colorMode: "dark" },
    preview: { background: "#101713", surface: "#17211C", accent: "#9BE15D", text: "#ECF4EE" },
    tokens: { "--nx-accent": "#9BE15D", "--nx-bg": "#101713" },
  });

  it("installs, activates, and removes community themes with guard rails", async () => {
    const { bridge } = makeBridge();
    await bridge.installTheme(manifest);
    await bridge.activateTheme("community-moss");
    let snapshot = await bridge.bootstrap();
    expect(snapshot.activeTheme.id).toBe("community-moss");
    expect(snapshot.themes.find((theme) => theme.id === "community-moss")?.source).toBe("community");
    await expect(bridge.removeTheme("community-moss")).rejects.toThrow(/Activate another theme/);
    await bridge.activateTheme("nexora-obsidian");
    await bridge.removeTheme("community-moss");
    snapshot = await bridge.bootstrap();
    expect(snapshot.themes.some((theme) => theme.id === "community-moss")).toBe(false);
    await expect(bridge.removeTheme("nexora-obsidian")).rejects.toThrow(/Built-in/);
    await expect(bridge.installTheme(manifest.replace("community-moss", "nexora-obsidian"))).rejects.toThrow(/Built-in themes cannot be replaced/);
    await expect(bridge.activateTheme("missing")).rejects.toThrow(/not found/);
  });

  it("runs the sandboxed widget only when enabled and permitted", async () => {
    const { bridge } = makeBridge();
    const first = await bridge.runExtension("playtime-pulse");
    expect(first.output.headline).toBe("36 games linked");
    expect(first.fuelUsed).toBeLessThanOrEqual(first.fuelLimit);

    await bridge.setExtensionPermission("playtime-pulse", "library.read", false);
    await expect(bridge.runExtension("playtime-pulse")).rejects.toThrow(/needs permission to read your library/);
    await expect(bridge.setExtensionPermission("playtime-pulse", "network", true)).rejects.toThrow(/does not declare/);
    await bridge.setExtensionPermission("playtime-pulse", "library.read", true);
    await bridge.setExtensionEnabled("playtime-pulse", false);
    await expect(bridge.runExtension("playtime-pulse")).rejects.toThrow(/disabled/);
    await expect(bridge.runExtension("missing")).rejects.toThrow(/not found/);
  });
});

describe("DemoBridge profile, wishlist, and auth", () => {
  it("updates profile preferences and validates avatar colors", async () => {
    const { bridge } = makeBridge();
    await bridge.updateProfile({ displayName: "  Nova Quinn ", bio: "Backlog archaeologist", visibility: "private", sharePlaytime: true });
    const snapshot = await bridge.bootstrap();
    expect(snapshot.profile.displayName).toBe("Nova Quinn");
    expect(snapshot.profile.visibility).toBe("private");
    expect(snapshot.profile.sharePlaytime).toBe(true);
    await expect(bridge.updateProfile({ displayName: "   " })).rejects.toThrow(/display name/i);
    await expect(bridge.updateProfile({ avatarColor: "purple" })).rejects.toThrow(/six-digit color code/);
  });

  it("stores profile pictures and banners locally and keeps avatarColor as the fallback", async () => {
    const { bridge } = makeBridge();
    const image = "data:image/webp;base64,UklGRgAAAABXRUJQ";
    let snapshot = await bridge.bootstrap();
    expect(snapshot.profile.avatarDataUrl).toBeNull();
    expect(snapshot.profile.bannerDataUrl).toBeNull();

    await bridge.setProfileImage("avatar", image);
    await bridge.setProfileImage("banner", image);
    snapshot = await bridge.bootstrap();
    expect(snapshot.profile.avatarDataUrl).toBe(image);
    expect(snapshot.profile.bannerDataUrl).toBe(image);
    expect(snapshot.profile.avatarColor).toBe("#60466F");

    await expect(bridge.setProfileImage("avatar", "data:image/gif;base64,AAAA")).rejects.toThrow(/PNG, JPEG, or WebP/);
    await expect(bridge.setProfileImage("avatar", `data:image/png;base64,${"A".repeat(800_000)}`)).rejects.toThrow(/512 KB/);

    await bridge.removeProfileImage("avatar");
    snapshot = await bridge.bootstrap();
    expect(snapshot.profile.avatarDataUrl).toBeNull();
    expect(snapshot.profile.bannerDataUrl).toBe(image);
  });

  it("adds and removes wishlist entries", async () => {
    const { bridge } = makeBridge();
    await expect(bridge.addWishlist({ gameId: "tidewright", title: "Tidewright" })).rejects.toThrow(/already on your wishlist/);
    await expect(bridge.addWishlist({ gameId: "glasswing", title: "Glasswing", storeUrl: "http://example.com" })).rejects.toThrow(/start with https:\/\//);
    await bridge.addWishlist({ gameId: "glasswing", title: "Glasswing", targetPriceCents: 1999, notes: "Wait for a sale" });
    let snapshot = await bridge.bootstrap();
    expect(snapshot.wishlist.some((item) => item.id === "glasswing" && item.targetPriceCents === 1999)).toBe(true);
    await bridge.removeWishlist("glasswing");
    snapshot = await bridge.bootstrap();
    expect(snapshot.wishlist.some((item) => item.id === "glasswing")).toBe(false);
  });

  it("supports preview sign-in and sign-out with local validation", async () => {
    const { bridge } = makeBridge();
    await expect(bridge.login("not-an-email", "correct-horse")).rejects.toThrow(/valid email/);
    await expect(bridge.login("nova@example.com", "short")).rejects.toThrow(/8 characters/);
    await bridge.logout();
    expect((await bridge.bootstrap()).account).toBeNull();
    await bridge.login("nova@example.com", "correct-horse");
    let snapshot = await bridge.bootstrap();
    expect(snapshot.account?.email).toBe("nova@nexora.preview");
    expect(snapshot.account).not.toBeNull();
    await bridge.logout();
    snapshot = await bridge.bootstrap();
    expect(snapshot.account).toBeNull();
    // The cached library stays available after sign-out in preview mode.
    expect(snapshot.games).toHaveLength(36);

    await expect(bridge.register("new@example.com", "short", "Newcomer")).rejects.toThrow(/10 characters/);
    await expect(bridge.register("new@example.com", "long-enough-pass", "Newcomer")).resolves.toBeUndefined();
    snapshot = await bridge.bootstrap();
    expect(snapshot.account?.displayName).toBe("Newcomer");
    expect(snapshot.profile.displayName).toBe("Newcomer");
  });
});
