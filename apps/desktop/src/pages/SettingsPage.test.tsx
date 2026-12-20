import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SettingsPage } from "./SettingsPage";
import { AppProvider } from "../state/AppContext";
import { baseSnapshot, fakeBridge, Ready } from "../test/fixtures";
import type { AppSnapshot } from "../types";

const { TINY_AVATAR, TINY_BANNER } = vi.hoisted(() => ({
  TINY_AVATAR: "data:image/webp;base64,UklGRgAAAABXRUJQ",
  TINY_BANNER: "data:image/webp;base64,UklGRgAAAABXRUJR",
}));

// jsdom has no canvas or image decoder. Keep the real file validators, and let the resize step
// return a small fixed data URL so the upload flow can be tested end to end.
vi.mock("../lib/profileImage", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../lib/profileImage")>();
  return {
    ...actual,
    prepareProfileImage: vi.fn(async (file: File, kind: "avatar" | "banner") => {
      const error = actual.validateProfileImageFile(file, kind);
      if (error) throw new Error(error);
      return kind === "avatar" ? TINY_AVATAR : TINY_BANNER;
    }),
  };
});

function renderSettings(snapshot: AppSnapshot, overrides: Record<string, unknown> = {}) {
  const bridge = fakeBridge(snapshot, overrides);
  render(
    <AppProvider bridge={bridge}>
      <Ready>
        <SettingsPage />
      </Ready>
    </AppProvider>,
  );
  return { bridge };
}

beforeEach(() => {
  localStorage.clear();
  window.location.hash = "#/settings";
});

afterEach(() => {
  window.location.hash = "";
});

describe("Settings > Steam optional key flow", () => {
  it("shows the optional three-step guide with the real Steam links", async () => {
    const snapshot = await baseSnapshot();
    renderSettings(snapshot);

    expect(await screen.findByRole("heading", { level: 2, name: "Steam" })).toBeInTheDocument();
    expect(screen.getByText(/Not connected\. No key is needed for installed games\./)).toBeInTheDocument();
    expect(screen.getByText(/Add a key only if you want owned games and official playtime\./)).toBeInTheDocument();

    const apiKeyLink = screen.getByRole("link", { name: /steamcommunity\.com\/dev\/apikey/i });
    expect(apiKeyLink).toHaveAttribute("href", "https://steamcommunity.com/dev/apikey");
    const profileLink = screen.getByRole("link", { name: /your Steam profile/i });
    expect(profileLink).toHaveAttribute("href", "https://steamcommunity.com/my/");
    const finderLink = screen.getByRole("link", { name: /steamidfinder\.com/i });
    expect(finderLink).toHaveAttribute("href", "https://steamidfinder.com/");
    const text = (document.body.textContent ?? "").replace(/\s+/g, " ");
    expect(text).toMatch(/Get a Web API key\./);
    expect(text).toMatch(/Put localhost as the domain\. Copy the key\./);
    expect(text).toMatch(/The long 17-digit number at the end of the profile link is your SteamID64\./);
    expect(text).toMatch(/The key adds owned games and official Steam playtime\./);
    expect(text).toMatch(/read-only: Nexora never asks for your Steam password and never sees your Steam login/);
    expect(text).toMatch(/Windows Credential Manager/);
    expect(text).toMatch(/never written to SQLite or logs/);
  });

  it("shows inline errors for a wrong SteamID64 and a wrong key without calling the bridge", async () => {
    const user = userEvent.setup();
    const snapshot = await baseSnapshot();
    const { bridge } = renderSettings(snapshot);
    const connect = (bridge as unknown as { connectSteamOwnership: ReturnType<typeof vi.fn> }).connectSteamOwnership;

    const keyInput = await screen.findByLabelText("Steam Web API key");
    const idInput = screen.getByLabelText("SteamID64");
    const submit = screen.getByRole("button", { name: "Connect Steam key" });

    await user.type(idInput, "12345");
    await user.type(keyInput, "0123456789ABCDEF0123456789ABCDEF");
    await user.click(submit);
    expect(screen.getByRole("alert")).toHaveTextContent(/SteamID64 must be the 17-digit number that starts with 7656119/);
    expect(connect).not.toHaveBeenCalled();

    await user.clear(idInput);
    await user.type(idInput, "76561198000000000");
    await user.clear(keyInput);
    await user.type(keyInput, "not-a-real-key");
    await user.click(submit);
    expect(screen.getByRole("alert")).toHaveTextContent(/Steam Web API keys are 32 letters and numbers/);
    expect(connect).not.toHaveBeenCalled();
  });

  it("shows Steam's error for a rejected key or private profile inline", async () => {
    const user = userEvent.setup();
    const snapshot = await baseSnapshot();
    const connect = vi.fn(async () => {
      throw new Error("Steam rejected the Web API key. Copy the key again from steamcommunity.com/dev/apikey and check your SteamID64.");
    });
    renderSettings(snapshot, { connectSteamOwnership: connect });

    await user.type(await screen.findByLabelText("Steam Web API key"), "0123456789ABCDEF0123456789ABCDEF");
    await user.type(screen.getByLabelText("SteamID64"), "76561198000000000");
    await user.click(screen.getByRole("button", { name: "Connect Steam key" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(/Steam rejected the Web API key/);
    expect(connect).toHaveBeenCalledWith("0123456789ABCDEF0123456789ABCDEF", "76561198000000000");
  });

  it("connects with a valid key, clears the key field, and shows the connected account", async () => {
    const user = userEvent.setup();
    const base = await baseSnapshot();
    const connectedSnapshot: AppSnapshot = {
      ...base,
      platformAccounts: [
        {
          id: "pa-steam",
          platform: "steam",
          externalAccountId: "76561198000000000",
          displayName: "Steam account",
          connectionState: "connected",
          lastSyncedAt: base.profile.updatedAt,
          verifiedGames: 12,
        },
      ],
    };
    const bootstrap = vi.fn(async () => base).mockResolvedValueOnce(base).mockResolvedValue(connectedSnapshot);
    const connect = vi.fn(async () => ({ platform: "steam" as const, verifiedOwned: 12, newlyLinked: 3 }));
    renderSettings(base, { bootstrap, connectSteamOwnership: connect });

    const keyInput = (await screen.findByLabelText("Steam Web API key")) as HTMLInputElement;
    await user.type(keyInput, " 0123456789ABCDEF0123456789ABCDEF ");
    await user.type(screen.getByLabelText("SteamID64"), " 76561198000000000 ");
    await user.click(screen.getByRole("button", { name: "Connect Steam key" }));

    await waitFor(() => expect(connect).toHaveBeenCalledWith("0123456789ABCDEF0123456789ABCDEF", "76561198000000000"));
    expect(await screen.findByText(/Steam reported 12 owned games\. 3 newly linked as verified\./)).toBeInTheDocument();
    expect(keyInput.value).toBe("");
    expect(await screen.findByText(/Steam connected\./)).toBeInTheDocument();
    expect(screen.getByText(/12 owned games verified/)).toBeInTheDocument();
  });

  it("shows a local profile with optional sign-in and no sign-out button when no account exists", async () => {
    const snapshot = await baseSnapshot();
    renderSettings(snapshot);

    expect(await screen.findByText(/Local profile on this PC\. Cloud sign-in is optional; Nexora works without an account\./)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Sign in or create an account" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Sign out/i })).not.toBeInTheDocument();
  });
});

describe("Settings > profile picture and banner", () => {
  it("shows initials on the avatar color when no picture is set", async () => {
    const snapshot = await baseSnapshot();
    renderSettings(snapshot);

    expect(await screen.findByLabelText("Upload profile picture")).toBeInTheDocument();
    const avatar = document.querySelector(".account-avatar-row .avatar");
    expect(avatar).not.toBeNull();
    expect(avatar?.querySelector("img")).toBeNull();
    expect(avatar?.textContent).toBe("N");
    expect(screen.getByText(/No banner yet\./)).toBeInTheDocument();
  });

  it("uploads a picked picture, shows it right away, and saves it through the bridge", async () => {
    const user = userEvent.setup();
    const snapshot = await baseSnapshot();
    const updated: AppSnapshot = { ...snapshot, profile: { ...snapshot.profile, avatarDataUrl: TINY_AVATAR } };
    const bootstrap = vi.fn().mockResolvedValueOnce(snapshot).mockResolvedValue(updated);
    const { bridge } = renderSettings(snapshot, { bootstrap });
    const setProfileImage = (bridge as unknown as { setProfileImage: ReturnType<typeof vi.fn> }).setProfileImage;

    const input = await screen.findByLabelText("Upload profile picture");
    await user.upload(input, new File(["png-bytes"], "me.png", { type: "image/png" }));

    await waitFor(() => expect(setProfileImage).toHaveBeenCalledWith("avatar", TINY_AVATAR));
    await waitFor(() => expect(document.querySelector(".account-avatar-row .avatar img")).toHaveAttribute("src", TINY_AVATAR));
  });

  it("uploads a banner and removes both pictures through the bridge", async () => {
    const user = userEvent.setup();
    const snapshot = await baseSnapshot();
    snapshot.profile = { ...snapshot.profile, bannerDataUrl: TINY_BANNER };
    const cleared: AppSnapshot = { ...snapshot, profile: { ...snapshot.profile, bannerDataUrl: null } };
    const bootstrap = vi.fn().mockResolvedValueOnce(snapshot).mockResolvedValue(cleared);
    const { bridge } = renderSettings(snapshot, { bootstrap });
    const removeProfileImage = (bridge as unknown as { removeProfileImage: ReturnType<typeof vi.fn> }).removeProfileImage;

    expect(await screen.findByAltText("Profile banner preview")).toHaveAttribute("src", TINY_BANNER);
    await user.click(screen.getByRole("button", { name: "Remove banner" }));
    await waitFor(() => expect(removeProfileImage).toHaveBeenCalledWith("banner"));
    expect(screen.queryByAltText("Profile banner preview")).not.toBeInTheDocument();
  });

  it("rejects wrong file types and oversized files with a clear message", async () => {
    const user = userEvent.setup({ applyAccept: false });
    const snapshot = await baseSnapshot();
    const { bridge } = renderSettings(snapshot);
    const setProfileImage = (bridge as unknown as { setProfileImage: ReturnType<typeof vi.fn> }).setProfileImage;

    const input = await screen.findByLabelText("Upload profile picture");
    await user.upload(input, new File(["gif-bytes"], "anim.gif", { type: "image/gif" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Use a PNG, JPEG, or WebP image.");

    const huge = new File(["x"], "huge.png", { type: "image/png" });
    Object.defineProperty(huge, "size", { value: 11 * 1024 * 1024 });
    await user.upload(input, huge);
    expect(await screen.findByRole("alert")).toHaveTextContent(/too large/i);
    expect(setProfileImage).not.toHaveBeenCalled();
  });
});
