import type { GameSummary } from "../types";

const PLACEHOLDER_TITLE = /^steam(?: app)? \d+$/i;
const LEGACY_ICON_PREFIX = "https://media.steampowered.com/steamcommunity/public/images/apps/";

/** True for old saved placeholder titles, the safe fallback title, and raw app ID labels. */
export function isPlaceholderSteamTitle(title: string): boolean {
  const trimmed = title.trim();
  return PLACEHOLDER_TITLE.test(trimmed) || trimmed.toLowerCase() === "steam game";
}

export function isSteamOwnedGame(game: Pick<GameSummary, "platforms">): boolean {
  return game.platforms.some((presence) => presence.platform === "steam" && presence.ownershipVerified);
}

/** True when a Steam-owned game still needs a name or a real cover image from the store lookup. */
export function gameNeedsSteamMetadata(game: GameSummary): boolean {
  if (!isSteamOwnedGame(game)) return false;
  const cover = game.coverUrl?.trim() ?? "";
  const hasUsableCover = /^https:\/\//i.test(cover) && !cover.startsWith(LEGACY_ICON_PREFIX);
  return isPlaceholderSteamTitle(game.title) || !hasUsableCover;
}

/** Count of Steam-owned games still showing a placeholder title instead of a store name. */
export function countUnresolvedSteamGames(games: GameSummary[]): number {
  return games.filter((game) => isSteamOwnedGame(game) && isPlaceholderSteamTitle(game.title)).length;
}
