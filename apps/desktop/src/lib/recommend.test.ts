import { describe, expect, it } from "vitest";
import type { CatalogGame, GameSummary } from "../types";
import { catalogSection, recommendCatalog } from "./recommend";

function catalogGame(id: string, genres: string[], releaseDate = "2026-01-01", trendingScore = 50): CatalogGame {
  return {
    id,
    title: id[0].toUpperCase() + id.slice(1),
    summary: "…",
    developer: "Studio",
    publisher: "Studio",
    genres,
    releaseDate,
    artKey: "paper-kingdoms",
    accentColor: "#C5F36A",
    trendingScore,
    storeName: null,
    storeUrl: null,
  };
}

function libraryGame(id: string, genres: string[], extra: Partial<GameSummary> = {}): GameSummary {
  return {
    id,
    title: id,
    description: "",
    developer: null,
    publisher: null,
    releaseDate: null,
    genres,
    coverUrl: null,
    heroUrl: null,
    accentColor: "#C5F36A",
    artKey: "paper-kingdoms",
    platforms: [],
    favorite: false,
    installed: false,
    ownershipVerified: false,
    totalPlaytimeSeconds: 0,
    lastPlayedAt: null,
    backlogStatus: null,
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
    ...extra,
  };
}

describe("recommendCatalog", () => {
  const library = [
    libraryGame("owned", ["Sci-fi", "Mystery"], { favorite: true, totalPlaytimeSeconds: 72_000 }),
    libraryGame("cozy-owned", ["Cozy"], { backlogStatus: "completed" }),
  ];
  const catalog = [
    catalogGame("owned", ["Sci-fi"]),
    catalogGame("signal", ["Sci-fi", "Adventure"], "2026-01-01", 60),
    catalogGame("garden", ["Cozy"], "2026-01-01", 90),
    catalogGame("mystery", ["Mystery", "Horror"], "2026-01-01", 99),
    catalogGame("racing", ["Racing"], "2026-01-01", 10),
  ];

  it("excludes games already in the library", () => {
    const picks = recommendCatalog(catalog, library, 10);
    expect(picks.map((pick) => pick.game.id)).toEqual(["mystery", "signal", "garden", "racing"]);
  });

  it("ranks by genre affinity and explains the reason", () => {
    const picks = recommendCatalog(catalog, library, 10);
    const byId = new Map(picks.map((pick) => [pick.game.id, pick]));
    expect(byId.get("mystery")?.reason).toMatch(/^Because you play (Mystery|Sci-fi)/);
    expect(byId.get("garden")?.reason).toBe("Because you play Cozy");
    expect(byId.get("racing")?.reason).toBe("A different direction from your usual genres");
    expect(byId.get("mystery")!.score).toBeGreaterThan(byId.get("racing")!.score);
  });

  it("respects the limit and is deterministic", () => {
    const first = recommendCatalog(catalog, library, 2).map((pick) => pick.game.id);
    const second = recommendCatalog(catalog, library, 2).map((pick) => pick.game.id);
    expect(first).toEqual(second);
    expect(first).toHaveLength(2);
  });
});

describe("catalogSection", () => {
  const now = new Date("2026-12-19T12:00:00Z");
  const catalog = [
    catalogGame("old", ["RPG"], "2024-05-01", 20),
    catalogGame("recent", ["RPG"], "2026-11-20", 95),
    catalogGame("upcoming-far", ["RPG"], "2027-06-01", 40),
    catalogGame("upcoming-near", ["RPG"], "2027-02-01", 70),
    catalogGame("today", ["RPG"], "2026-12-19", 60),
  ];

  it("lists upcoming releases soonest first", () => {
    expect(catalogSection(catalog, "upcoming", now).map((game) => game.id)).toEqual(["upcoming-near", "upcoming-far"]);
  });

  it("lists recent releases newest first and includes today", () => {
    expect(catalogSection(catalog, "recent", now).map((game) => game.id)).toEqual(["today", "recent", "old"]);
  });

  it("sorts trending by score and applies limits", () => {
    expect(catalogSection(catalog, "trending", now, 2).map((game) => game.id)).toEqual(["recent", "upcoming-near"]);
  });
});
