import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: invokeMock }));

import { isTauriRuntime } from "./contract";
import { getBridge, setBridge } from "./index";
import { TauriBridge } from "./tauriBridge";

beforeEach(() => {
  invokeMock.mockReset();
  invokeMock.mockResolvedValue(null);
  setBridge(null);
  delete window.__TAURI_INTERNALS__;
});

afterEach(() => {
  delete window.__TAURI_INTERNALS__;
  setBridge(null);
});

describe("TauriBridge IPC seam", () => {
  it("selects the real bridge only when the Tauri runtime marker is present", () => {
    expect(isTauriRuntime()).toBe(false);
    expect(getBridge()).not.toBeInstanceOf(TauriBridge);

    window.__TAURI_INTERNALS__ = {};
    setBridge(null);
    expect(isTauriRuntime()).toBe(true);
    expect(getBridge()).toBeInstanceOf(TauriBridge);
  });

  it("invokes allow-listed commands with the camelCase argument keys Tauri expects", async () => {
    const bridge = new TauriBridge();

    await bridge.bootstrap();
    expect(invokeMock).toHaveBeenLastCalledWith("get_bootstrap", undefined);

    await bridge.getActiveSession();
    expect(invokeMock).toHaveBeenLastCalledWith("get_active_session", undefined);

    await bridge.launchGame("game-1", null, "profile-1");
    expect(invokeMock).toHaveBeenLastCalledWith("launch_game", { gameId: "game-1", installationId: null, profileId: "profile-1" });

    await bridge.setBacklog("game-1", "playing", 25, null);
    expect(invokeMock).toHaveBeenLastCalledWith("set_backlog", { gameId: "game-1", status: "playing", progressPercent: 25, notes: null });

    await bridge.connectSteamOwnership("key", "76561198000000001");
    expect(invokeMock).toHaveBeenLastCalledWith("connect_steam_ownership", { apiKey: "key", steamId: "76561198000000001" });

    await bridge.connectSteamWeb();
    expect(invokeMock).toHaveBeenLastCalledWith("connect_steam_web", undefined);

    await bridge.refreshSteamWeb();
    expect(invokeMock).toHaveBeenLastCalledWith("refresh_steam_web", undefined);

    await bridge.repairSteamMetadata();
    expect(invokeMock).toHaveBeenLastCalledWith("repair_steam_metadata", undefined);

    await bridge.disconnectSteam();
    expect(invokeMock).toHaveBeenLastCalledWith("disconnect_steam", undefined);

    await bridge.register("pilot@nexora.test", "longenoughpassword", "Pilot");
    expect(invokeMock).toHaveBeenLastCalledWith("register", { email: "pilot@nexora.test", password: "longenoughpassword", displayName: "Pilot" });

    await bridge.addWishlist({ gameId: "hollow-signal", title: "Hollow Signal", targetPriceCents: 2499, currency: "usd", releaseNotify: true });
    expect(invokeMock).toHaveBeenLastCalledWith("add_wishlist", {
      input: {
        id: "hollow-signal",
        title: "Hollow Signal",
        storeUrl: null,
        targetPriceCents: 2499,
        currency: "USD",
        notes: null,
        releaseNotify: true,
      },
    });
  });

  it("sends profile picture and banner data URLs through allow-listed commands", async () => {
    const bridge = new TauriBridge();
    const dataUrl = "data:image/webp;base64,UklGRgAAAABXRUJQ";

    await bridge.setProfileImage("avatar", dataUrl);
    expect(invokeMock).toHaveBeenLastCalledWith("set_profile_image", { kind: "avatar", dataUrl });

    await bridge.setProfileImage("banner", dataUrl);
    expect(invokeMock).toHaveBeenLastCalledWith("set_profile_image", { kind: "banner", dataUrl });

    await bridge.removeProfileImage("avatar");
    expect(invokeMock).toHaveBeenLastCalledWith("remove_profile_image", { kind: "avatar" });
  });

  it("normalizes serialized core errors and refuses preview-only session stops", async () => {
    const bridge = new TauriBridge();
    invokeMock.mockRejectedValueOnce({ code: "VALIDATION", message: "validation failed: bad color" });
    await expect(bridge.setFavorite("game-1", true)).rejects.toThrow("validation failed: bad color");

    await expect(bridge.stopPreviewSession()).rejects.toThrow("Play sessions stop automatically");
  });
});
