import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { AppProvider } from "../state/AppContext";
import { baseSnapshot, fakeBridge, Ready } from "../test/fixtures";
import { STEAM_CARD_DISMISSED_KEY, SteamKeyCard } from "./SteamKeyCard";

beforeEach(() => {
  localStorage.clear();
  window.location.hash = "#/dashboard";
});

describe("SteamKeyCard", () => {
  it("shows a soft optional card and hides it after dismissal", async () => {
    const user = userEvent.setup();
    const snapshot = await baseSnapshot({ platformAccounts: [] });
    render(
      <AppProvider bridge={fakeBridge(snapshot)}>
        <Ready>
          <SteamKeyCard />
        </Ready>
      </AppProvider>,
    );

    expect(await screen.findByRole("heading", { name: "Connect Steam for owned games (optional)" })).toBeInTheDocument();
    expect(screen.getByText(/Installed games already show in your Library\./)).toBeInTheDocument();
    expect(screen.getByText(/without a Web API key or a public profile/)).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Dismiss Steam card" }));
    expect(screen.queryByRole("heading", { name: "Connect Steam for owned games (optional)" })).not.toBeInTheDocument();
    expect(localStorage.getItem(STEAM_CARD_DISMISSED_KEY)).toBe("1");
  });

  it("opens Settings from the card", async () => {
    const user = userEvent.setup();
    const snapshot = await baseSnapshot({ platformAccounts: [] });
    render(
      <AppProvider bridge={fakeBridge(snapshot)}>
        <Ready>
          <SteamKeyCard />
        </Ready>
      </AppProvider>,
    );
    await user.click(await screen.findByRole("button", { name: "Connect Steam in Settings" }));
    await waitFor(() => expect(window.location.hash).toBe("#/settings"));
  });

  it("stays hidden when a Steam account is connected", async () => {
    const base = await baseSnapshot();
    const snapshot = await baseSnapshot({
      platformAccounts: [
        {
          id: "pa-steam",
          platform: "steam",
          displayName: "Steam account",
          connectionState: "connected",
          lastSyncedAt: base.profile.updatedAt,
          verifiedGames: 4,
        },
      ],
    });
    render(
      <AppProvider bridge={fakeBridge(snapshot)}>
        <Ready>
          <SteamKeyCard />
        </Ready>
      </AppProvider>,
    );
    // Wait for the provider to load before asserting the card is absent.
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(screen.queryByRole("heading", { name: "Connect Steam for owned games (optional)" })).not.toBeInTheDocument();
  });
});
