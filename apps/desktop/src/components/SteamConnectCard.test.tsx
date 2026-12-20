import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { AppProvider } from "../state/AppContext";
import { baseSnapshot, fakeBridge, Ready } from "../test/fixtures";
import type { AppSnapshot } from "../types";
import { SteamConnectCard } from "./SteamConnectCard";

function renderCard(snapshot: AppSnapshot, overrides: Record<string, unknown> = {}) {
  const bridge = fakeBridge(snapshot, overrides);
  render(
    <AppProvider bridge={bridge}>
      <Ready>
        <SteamConnectCard />
      </Ready>
    </AppProvider>,
  );
  return { bridge };
}

function connectedSnapshot(base: AppSnapshot): AppSnapshot {
  return {
    ...base,
    platformAccounts: [
      {
        id: "pa-steam",
        platform: "steam",
        externalAccountId: "76561198000000001",
        displayName: "Nova",
        connectionState: "connected",
        lastSyncedAt: base.profile.updatedAt,
        verifiedGames: 12,
      },
    ],
  };
}

beforeEach(() => {
  localStorage.clear();
});

describe("SteamConnectCard", () => {
  it("offers Connect Steam with a local, read-only note when not connected", async () => {
    const snapshot = await baseSnapshot({ platformAccounts: [] });
    renderCard(snapshot);

    expect(await screen.findByRole("button", { name: "Connect Steam" })).toBeInTheDocument();
    const text = (document.body.textContent ?? "").replace(/\s+/g, " ");
    expect(text).toMatch(/Connect Steam to add your owned games\./);
    expect(text).toMatch(/QR sign-in or your Steam email, password, and Steam Guard code/);
    expect(text).toMatch(/It changes nothing on your Steam account/);
    expect(text).toMatch(/keeps sign-in details safe on this PC/);
    expect(screen.queryByRole("button", { name: "Refresh now" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Disconnect" })).not.toBeInTheDocument();
  });

  it("connects, refreshes the snapshot, and shows account name, game count, and sync time", async () => {
    const user = userEvent.setup();
    const base = await baseSnapshot({ platformAccounts: [] });
    const connected = connectedSnapshot(base);
    const bootstrap = vi.fn(async () => base).mockResolvedValueOnce(base).mockResolvedValue(connected);
    const connectSteamWeb = vi.fn(async () => ({
      accountId: "76561198000000001",
      displayName: "Nova",
      ownedGames: 12,
      playtimeGames: 11,
      syncedAt: base.profile.updatedAt,
    }));
    renderCard(base, { bootstrap, connectSteamWeb });

    await user.click(await screen.findByRole("button", { name: "Connect Steam" }));

    await waitFor(() => expect(connectSteamWeb).toHaveBeenCalledTimes(1));
    expect(await screen.findByText(/Steam account connected\./)).toBeInTheDocument();
    expect(screen.getByText(/Nova/)).toBeInTheDocument();
    expect(screen.getByText(/12 owned games in your library/)).toBeInTheDocument();
    expect(screen.getByText(/last checked/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Refresh now" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Disconnect" })).toBeInTheDocument();
  });

  it("shows Steam sync warnings in the card when play time could not be loaded", async () => {
    const user = userEvent.setup();
    const base = await baseSnapshot();
    const refreshSteamWeb = vi.fn(async () => ({
      accountId: "76561198000000001",
      displayName: "Nova",
      ownedGames: 12,
      playtimeGames: 0,
      syncedAt: base.profile.updatedAt,
      warnings: ["Steam did not share play time. Owned games were kept with no play time."],
    }));
    renderCard(connectedSnapshot(base), { refreshSteamWeb });

    await user.click(await screen.findByRole("button", { name: "Refresh now" }));

    expect(await screen.findByText(/Steam did not share play time\./)).toBeInTheDocument();
    expect(refreshSteamWeb).toHaveBeenCalledTimes(1);
  });

  it("shows a clear error when Steam asks the user to sign in again", async () => {
    const user = userEvent.setup();
    const base = await baseSnapshot();
    const refreshSteamWeb = vi.fn(async () => {
      throw new Error("Your Steam sign-in has expired. Sign in to Steam again.");
    });
    renderCard(connectedSnapshot(base), { refreshSteamWeb });

    await user.click(await screen.findByRole("button", { name: "Refresh now" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(/Sign in to Steam again/);
    expect(refreshSteamWeb).toHaveBeenCalledTimes(1);
  });

  it("disconnects and removes the saved sign-in", async () => {
    const user = userEvent.setup();
    const base = await baseSnapshot();
    const disconnected = { ...base, platformAccounts: [] };
    const bootstrap = vi.fn(async () => base).mockResolvedValueOnce(connectedSnapshot(base)).mockResolvedValue(disconnected);
    const disconnectSteam = vi.fn(async () => {});
    renderCard(connectedSnapshot(base), { bootstrap, disconnectSteam });

    await user.click(await screen.findByRole("button", { name: "Disconnect" }));

    await waitFor(() => expect(disconnectSteam).toHaveBeenCalledTimes(1));
    expect(await screen.findByRole("button", { name: "Connect Steam" })).toBeInTheDocument();
  });
});
