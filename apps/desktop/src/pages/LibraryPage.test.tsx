import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { LibraryPage } from "./LibraryPage";
import { AppProvider } from "../state/AppContext";
import { baseSnapshot, fakeBridge, Ready } from "../test/fixtures";
import type { GameSummary } from "../types";

function renderLibrary(snapshot: Awaited<ReturnType<typeof baseSnapshot>>, overrides: Record<string, unknown> = {}) {
  const bridge = fakeBridge(snapshot, overrides);
  render(
    <AppProvider bridge={bridge}>
      <Ready>
        <LibraryPage />
      </Ready>
    </AppProvider>,
  );
  return { bridge };
}

beforeEach(() => {
  localStorage.clear();
  window.location.hash = "#/library";
});

afterEach(() => {
  window.location.hash = "";
});

describe("LibraryPage without a Steam key", () => {
  it("shows the plain empty state and does not ask for a key or Steam ID", async () => {
    const snapshot = await baseSnapshot({ games: [], collections: [], platformAccounts: [] });
    renderLibrary(snapshot);

    expect(await screen.findByRole("heading", { name: "No games in your library yet" })).toBeInTheDocument();
    expect(
      screen.getByText("Games installed on this PC show up here. Add your Steam key only if you want owned games and playtime."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.queryByLabelText(/Steam Web API key/i)).not.toBeInTheDocument();
    expect(screen.queryByLabelText(/SteamID64/i)).not.toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "Scan platforms" }).length).toBeGreaterThan(0);
    expect(screen.getAllByRole("button", { name: "Add a game" }).length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Steam key (optional)" })).toBeInTheDocument();
  });

  it("shows installed-only games as installed and unverified, with the key clearly optional", async () => {
    const base = await baseSnapshot();
    const installedOnly: GameSummary = {
      ...base.games[0],
      id: "installed-only",
      title: "Local Installed Game",
      platforms: [{ platform: "steam", ownershipVerified: false, installed: true }],
      installed: true,
      ownershipVerified: false,
      favorite: false,
      totalPlaytimeSeconds: 0,
      lastPlayedAt: null,
      backlogStatus: null,
    };
    const snapshot = await baseSnapshot({ games: [installedOnly], collections: [], platformAccounts: [] });
    renderLibrary(snapshot);

    expect(await screen.findByText("Local Installed Game")).toBeInTheDocument();
    expect(screen.getByText(/Steam owned games are not connected; a Steam Web API key is optional\./)).toBeInTheDocument();
    expect(screen.queryByTitle("Ownership verified")).not.toBeInTheDocument();
    expect(screen.queryByText("Ownership verified")).not.toBeInTheDocument();
    // The installed card still offers launch and favorites.
    expect(screen.getByRole("button", { name: "Launch Local Installed Game" })).toBeInTheDocument();
  });

  it("sends the user to Settings > Steam from the source strip", async () => {
    const user = userEvent.setup();
    const base = await baseSnapshot();
    const installedOnly: GameSummary = {
      ...base.games[0],
      id: "installed-only",
      title: "Local Installed Game",
      platforms: [{ platform: "steam", ownershipVerified: false, installed: true }],
      installed: true,
      ownershipVerified: false,
    };
    const snapshot = await baseSnapshot({ games: [installedOnly], collections: [], platformAccounts: [] });
    renderLibrary(snapshot);

    await user.click(await screen.findByRole("button", { name: "Add a Steam key" }));
    await waitFor(() => expect(window.location.hash).toBe("#/settings"));
  });

  it("keeps the scan dialog honest about the optional key", async () => {
    const user = userEvent.setup();
    const snapshot = await baseSnapshot({ games: [], collections: [], platformAccounts: [] });
    renderLibrary(snapshot);

    await user.click((await screen.findAllByRole("button", { name: "Scan platforms" }))[0]);
    expect(screen.getByRole("heading", { name: "Steam owned games (optional)" })).toBeInTheDocument();
    expect(screen.getByText(/Installed Steam games appear from the local scan without a key\./)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Open Steam key setup/i })).toBeInTheDocument();
  });
});
