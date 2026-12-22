import type { GameSummary } from "../types";

const PLACEHOLDER_TITLE = /^steam(?: app)? \d+$/i;
const LEGACY_ICON_PREFIX = "https://media.steampowered.com/steamcommunity/public/images/apps/";
const CDN_APP_PREFIX = "https://cdn.cloudflare.steamstatic.com/steam/apps/";

/** True for old saved placeholder titles, the safe fallback title, and raw app ID labels. */
export function isPlaceholderSteamTitle(title: string): boolean {
  const trimmed = title.trim();
  const lower = trimmed.toLowerCase();
  return PLACEHOLDER_TITLE.test(trimmed) || lower === "steam game" || lower === "steam app";
}

export function isSteamOwnedGame(game: Pick<GameSummary, "platforms">): boolean {
  return game.platforms.some((presence) => presence.platform === "steam" && presence.ownershipVerified);
}

/** True for a Steam game found on this PC or linked to a Steam account. */
export function hasSteamPresence(game: Pick<GameSummary, "platforms">): boolean {
  return game.platforms.some(
    (presence) => presence.platform === "steam" && (presence.ownershipVerified || presence.installed),
  );
}

/**
 * A real Steam header URL is https and is not the old tiny icon or the broken hashed CDN path
 * (`/steam/apps/730/<hash>/header.jpg`) that an earlier lookup saved and the CDN answers with 404.
 */
export function isUsableSteamCoverUrl(value: string | null | undefined): boolean {
  const cover = value?.trim() ?? "";
  if (!/^https:\/\//i.test(cover)) return false;
  if (cover.startsWith(LEGACY_ICON_PREFIX)) return false;
  if (cover.startsWith(CDN_APP_PREFIX)) {
    const rest = cover.slice(CDN_APP_PREFIX.length);
    const slash = rest.indexOf("/");
    if (slash < 0) return false;
    const path = rest.slice(slash + 1).split("?")[0];
    return path === "header.jpg";
  }
  return true;
}

/** True when a Steam game (owned or installed on this PC) needs a name or a real cover. */
export function gameNeedsSteamMetadata(game: GameSummary): boolean {
  if (!hasSteamPresence(game)) return false;
  return isPlaceholderSteamTitle(game.title) || !isUsableSteamCoverUrl(game.coverUrl);
}

/** Count of Steam-owned games still showing a placeholder title instead of a store name. */
export function countUnresolvedSteamGames(games: GameSummary[]): number {
  return games.filter((game) => isSteamOwnedGame(game) && isPlaceholderSteamTitle(game.title)).length;
}
