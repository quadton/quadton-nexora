import type { CatalogGame, GameSummary } from "../types";

export type CatalogSection = "trending" | "upcoming" | "recent" | "for-you";

export interface Recommendation {
  game: CatalogGame;
  reason: string;
  score: number;
}

/** Local, deterministic genre ranking. No owned playtime or library data leaves the device. */
export function recommendCatalog(catalog: CatalogGame[], library: GameSummary[], limit = 8): Recommendation[] {
  const owned = new Set(library.map((game) => game.id));
  const genreWeights = new Map<string, number>();
  for (const game of library) {
    let weight = 0.5;
    if (game.totalPlaytimeSeconds > 0) weight += Math.log1p(game.totalPlaytimeSeconds / 3600);
    if (game.favorite) weight += 1.5;
    if (game.backlogStatus === "playing") weight += 1.5;
    if (game.backlogStatus === "want_to_play") weight += 0.75;
    if (game.backlogStatus === "completed" || game.backlogStatus === "hundred_percent") weight += 0.9;
    for (const genre of game.genres) {
      genreWeights.set(genre.toLowerCase(), (genreWeights.get(genre.toLowerCase()) ?? 0) + weight);
    }
  }
  const ownedGenres = [...genreWeights.entries()].sort((a, b) => b[1] - a[1]);

  return catalog
    .filter((game) => !owned.has(game.id))
    .map((game) => {
      const matched = game.genres
        .map((genre) => ({ genre, weight: genreWeights.get(genre.toLowerCase()) ?? 0 }))
        .filter((item) => item.weight > 0)
        .sort((a, b) => b.weight - a.weight);
      const score = matched.reduce((sum, item) => sum + item.weight, 0) * 10 + game.trendingScore / 100;
      let reason = "Popular with Nexora players";
      if (matched.length > 0) {
        const names = matched.slice(0, 2).map((item) => item.genre);
        reason = matched.length === 1 ? `Because you play ${names[0]}` : `Because you play ${names[0]} and ${names[1]}`;
      } else if (ownedGenres.length > 0) {
        reason = "A different direction from your usual genres";
      }
      return { game, reason, score };
    })
    .sort((a, b) => b.score - a.score || a.game.title.localeCompare(b.game.title))
    .slice(0, limit);
}

export function catalogSection(catalog: CatalogGame[], section: CatalogSection, now: Date, limit = 12): CatalogGame[] {
  const today = now.toISOString().slice(0, 10);
  switch (section) {
    case "upcoming":
      return catalog
        .filter((game) => game.releaseDate > today)
        .sort((a, b) => a.releaseDate.localeCompare(b.releaseDate))
        .slice(0, limit);
    case "recent":
      return catalog
        .filter((game) => game.releaseDate <= today)
        .sort((a, b) => b.releaseDate.localeCompare(a.releaseDate))
        .slice(0, limit);
    case "trending":
      return [...catalog].sort((a, b) => b.trendingScore - a.trendingScore || a.title.localeCompare(b.title)).slice(0, limit);
    default:
      return catalog.slice(0, limit);
  }
}
