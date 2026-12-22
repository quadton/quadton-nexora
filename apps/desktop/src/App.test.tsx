import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Root } from "./App";
import { AppProvider } from "./state/AppContext";
import { baseSnapshot, fakeBridge } from "./test/fixtures";

beforeEach(() => {
  localStorage.clear();
  window.location.hash = "#/dashboard";
});

afterEach(() => {
  window.location.hash = "";
});

describe("first launch without an account or Steam key", () => {
  it("opens straight to the app with no sign-in gate or key dialog", async () => {
    window.location.hash = "#/library";
    const snapshot = await baseSnapshot({ mode: "desktop", account: null, platformAccounts: [], games: [] });
    const bridge = fakeBridge(snapshot);
    render(
      <AppProvider bridge={bridge}>
        <Root />
      </AppProvider>,
    );

    expect(await screen.findByRole("heading", { name: "Library" })).toBeInTheDocument();
    expect(screen.getByText("Games installed on this PC show up here. Connect Steam only if you want owned games and Steam play time.")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Welcome back" })).not.toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    // The desktop launch scans local installs from every supported store once on its own.
    const scan = (bridge as unknown as { scanPlatform: ReturnType<typeof vi.fn> }).scanPlatform;
    await waitFor(() => expect(scan).toHaveBeenCalledWith("steam"));
    for (const platform of ["epic", "gog", "ea", "ubisoft", "battlenet", "rockstar", "amazon", "itch", "xbox"]) {
      expect(scan).toHaveBeenCalledWith(platform);
    }
  });

  it("asks for one Steam metadata repair for a local Steam game without a cover", async () => {
    const base = await baseSnapshot({ mode: "desktop", account: null, platformAccounts: [] });
    const sample = base.games[0];
    const snapshot = await baseSnapshot({
      mode: "desktop",
      account: null,
      platformAccounts: [],
      games: [
        {
          ...sample,
          title: "Portal 2",
          coverUrl: null,
          ownershipVerified: false,
          installed: true,
          platforms: [{ platform: "steam", ownershipVerified: false, installed: true }],
        },
      ],
    });
    const bridge = fakeBridge(snapshot);
    render(
      <AppProvider bridge={bridge}>
        <Root />
      </AppProvider>,
    );
    const repair = (bridge as unknown as { repairSteamMetadata: ReturnType<typeof vi.fn> }).repairSteamMetadata;
    await waitFor(() => expect(repair).toHaveBeenCalledTimes(1));
  });

  it("keeps cloud sign-in optional from Settings with a way back", async () => {
    const user = userEvent.setup();
    window.location.hash = "#/settings";
    const snapshot = await baseSnapshot({ mode: "desktop", account: null, platformAccounts: [], games: [] });
    const bridge = fakeBridge(snapshot);
    render(
      <AppProvider bridge={bridge}>
        <Root />
      </AppProvider>,
    );

    await user.click(await screen.findByRole("button", { name: "Sign in or create an account" }));
    expect(await screen.findByRole("heading", { name: "Welcome back" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Back to library" }));
    expect(await screen.findByRole("heading", { name: "Settings" })).toBeInTheDocument();
  });
});
