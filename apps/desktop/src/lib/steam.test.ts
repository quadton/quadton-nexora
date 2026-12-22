import { describe, expect, it } from "vitest";
import {
  countUnresolvedSteamGames,
  gameNeedsSteamMetadata,
  isPlaceholderSteamTitle,
  isUsableSteamCoverUrl,
} from "./steam";
import type { GameSummary } from "../types";

function game(overrides: Partial<GameSummary> = {}): GameSummary {
  return {
    id: "g1",
    title: "Counter-Strike 2",
    description: null,
    developer: null,
    publisher: null,
    releaseDate: null,
    genres: [],
    coverUrl: "https://cdn.cloudflare.steamstatic.com/steam/apps/730/header.jpg",
    heroUrl: null,
    accentColor: null,
    platforms: [{ platform: "steam", ownershipVerified: true, installed: false }],
    favorite: false,
    installed: false,
    ownershipVerified: true,
    totalPlaytimeSeconds: 0,
    lastPlayedAt: null,
    backlogStatus: null,
    createdAt: "2026-12-20T00:00:00Z",
    updatedAt: "2026-12-20T00:00:00Z",
    ...overrides,
  };
}

describe("Steam metadata helpers", () => {
  it("recognizes legacy placeholders and the safe fallback title", () => {
    expect(isPlaceholderSteamTitle("Steam 730")).toBe(true);
    expect(isPlaceholderSteamTitle("steam app 730")).toBe(true);
    expect(isPlaceholderSteamTitle("Steam app")).toBe(true);
    expect(isPlaceholderSteamTitle("Steam game")).toBe(true);
    expect(isPlaceholderSteamTitle("Counter-Strike 2")).toBe(false);
    expect(isPlaceholderSteamTitle("SteamWorld Dig")).toBe(false);
  });

  it("requests one repair lookup for placeholder titles or missing covers", () => {
    expect(gameNeedsSteamMetadata(game())).toBe(false);
    expect(gameNeedsSteamMetadata(game({ title: "Steam app 730" }))).toBe(true);
    expect(gameNeedsSteamMetadata(game({ title: "Steam game" }))).toBe(true);
    expect(gameNeedsSteamMetadata(game({ coverUrl: null }))).toBe(true);
    expect(gameNeedsSteamMetadata(game({ coverUrl: "http://cdn.example/cover.jpg" }))).toBe(true);
    expect(gameNeedsSteamMetadata(game({ coverUrl: "https://media.steampowered.com/steamcommunity/public/images/apps/730/icon.jpg" }))).toBe(true);
    expect(
      gameNeedsSteamMetadata(
        game({ coverUrl: "https://cdn.cloudflare.steamstatic.com/steam/apps/730/162664aa/header.jpg?t=1" }),
      ),
    ).toBe(true);
    expect(gameNeedsSteamMetadata(game({ platforms: [{ platform: "gog", ownershipVerified: true, installed: false }] }))).toBe(false);
  });

  it("repairs a local Steam install without an account, but leaves a real cover alone", () => {
    const local = [{ platform: "steam" as const, ownershipVerified: false, installed: true }];
    expect(gameNeedsSteamMetadata(game({ platforms: local, title: "Portal 2", coverUrl: null }))).toBe(true);
    expect(
      gameNeedsSteamMetadata(
        game({ platforms: local, title: "Portal 2", coverUrl: "https://cdn.cloudflare.steamstatic.com/steam/apps/620/header.jpg" }),
      ),
    ).toBe(false);
  });

  it("accepts only real Steam header cover URLs", () => {
    expect(isUsableSteamCoverUrl("https://cdn.cloudflare.steamstatic.com/steam/apps/730/header.jpg")).toBe(true);
    expect(isUsableSteamCoverUrl("https://cdn.cloudflare.steamstatic.com/steam/apps/730/header.jpg?t=1")).toBe(true);
    expect(isUsableSteamCoverUrl("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/730/header.jpg?t=1")).toBe(true);
    expect(isUsableSteamCoverUrl("https://cdn.cloudflare.steamstatic.com/steam/apps/730/162664aa/header.jpg?t=1")).toBe(false);
    expect(isUsableSteamCoverUrl("http://cdn.cloudflare.steamstatic.com/steam/apps/730/header.jpg")).toBe(false);
    expect(isUsableSteamCoverUrl(null)).toBe(false);
  });

  it("counts still-unresolved Steam games for the library note", () => {
    const games = [
      game(),
      game({ id: "g2", title: "steam 440" }),
      game({ id: "g3", title: "Steam game" }),
      game({ id: "g4", title: "Steam 620", platforms: [{ platform: "manual", ownershipVerified: false, installed: true }] }),
    ];
    expect(countUnresolvedSteamGames(games)).toBe(2);
  });
});
