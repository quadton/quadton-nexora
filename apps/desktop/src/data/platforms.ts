import type { Capability, CapabilityLevel, Platform, PlatformDescriptor } from "../types";

const cap = (level: CapabilityLevel, detail: string): Capability => ({ level, detail });

function none(reason: string): Capability {
  return cap("unavailable", reason);
}

export const PLATFORM_LABELS: Record<Platform, string> = {
  steam: "Steam",
  epic: "Epic Games",
  gog: "GOG",
  xbox: "Xbox / Microsoft Store",
  ubisoft: "Ubisoft Connect",
  ea: "EA app",
  battlenet: "Battle.net",
  manual: "Manual entry",
};

export const PLATFORM_SHORT: Record<Platform, string> = {
  steam: "Steam",
  epic: "Epic",
  gog: "GOG",
  xbox: "Xbox",
  ubisoft: "Ubisoft",
  ea: "EA",
  battlenet: "Battle.net",
  manual: "Manual",
};

const NO_API = "No supported public ownership API is available for third-party clients.";

export const PREVIEW_PLATFORMS: PlatformDescriptor[] = [
  {
    platform: "steam",
    displayName: "Steam",
    integrationStatus: "available",
    summary: "Reads installed Steam libraries locally. An optional Web API key adds owned games and official playtime.",
    capabilities: {
      authentication: cap("requires_credentials", "Optional Web API key and SteamID64 for owned games. The key is saved in the OS credential store, never in SQLite."),
      ownershipVerification: cap("requires_credentials", "Optional. Official IPlayerService/GetOwnedGames with a user-supplied Web API key and SteamID64. Installed Steam games work without a key."),
      libraryRetrieval: cap("supported", "Installed titles come from local appmanifest files. Owned titles come from GetOwnedGames."),
      installationDetection: cap("supported", "Parses libraryfolders.vdf and appmanifest_*.acf without a Steam client connection."),
      launching: cap("supported", "Opens steam://rungameid/<appid>. Direct executable launch works when an executable is found."),
      achievements: cap("requires_credentials", "Steam exposes achievements per user, but this release does not synchronize them yet."),
      playtime: cap("supported", "Nexora records detected play sessions locally. With an optional Steam Web API key, Steam's playtime_forever is imported separately as official playtime."),
      metadata: cap("requires_credentials", "GetOwnedGames returns app names and playtime. Rich store metadata is not fetched yet."),
    },
  },
  {
    platform: "epic",
    displayName: "Epic Games",
    integrationStatus: "local_only",
    summary: "Detects installed titles from Epic Games Launcher manifests and launches them through the launcher.",
    capabilities: {
      authentication: none("No supported third-party OAuth flow is exposed for library access."),
      ownershipVerification: none("Epic does not publish an official ownership API for third-party launchers."),
      libraryRetrieval: none("Owned-but-not-installed titles cannot be read without an official API."),
      installationDetection: cap("supported", "Reads EpicGamesLauncher manifest .item files. Fixture-tested; not verified on every launcher version."),
      launching: cap("supported", "Opens com.epicgames.launcher:// app URLs. Direct launch needs a manifest LaunchExecutable."),
      achievements: none("Not provided."),
      playtime: cap("supported", "Nexora records detected local play sessions."),
      metadata: none("Only manifest fields such as display name and description are available."),
    },
  },
  {
    platform: "gog",
    displayName: "GOG",
    integrationStatus: "local_only",
    summary: "Detects installed GOG games from goggame-*.info files in configured library folders.",
    capabilities: {
      authentication: none(NO_API),
      ownershipVerification: none("Not offered without a supported public ownership API."),
      libraryRetrieval: none("Owned-but-not-installed titles cannot be listed."),
      installationDetection: cap("supported", "Reads goggame-*.info metadata from library folders. Fixture-tested, not verified on every GOG client version."),
      launching: cap("supported", "Opens goggalaxy:// or the primary executable listed in the info file."),
      achievements: none("Not provided."),
      playtime: cap("supported", "Nexora records detected local play sessions."),
      metadata: none("Only name and launch task data are available locally."),
    },
  },
  ...[
    ["xbox", "Xbox / Microsoft Store", "Xbox and Microsoft Store access requires an Xbox Live authentication flow that this release does not implement."],
    ["ubisoft", "Ubisoft Connect", "Ubisoft Connect does not expose a supported public library or ownership API for third-party clients."],
    ["ea", "EA app", "EA app does not expose a supported public library or ownership API for third-party clients."],
    ["battlenet", "Battle.net", "Battle.net does not expose a supported public library or ownership API for third-party clients."],
  ].map(
    ([platform, displayName, reason]): PlatformDescriptor => ({
      platform: platform as Platform,
      displayName,
      integrationStatus: "planned",
      summary: reason,
      capabilities: {
        authentication: none(reason),
        ownershipVerification: none(reason),
        libraryRetrieval: none(reason),
        installationDetection: none(reason),
        launching: none(reason),
        achievements: none(reason),
        playtime: none(reason),
        metadata: none(reason),
      },
    }),
  ),
  {
    platform: "manual",
    displayName: "Manual entry",
    integrationStatus: "local_only",
    summary: "Add a game you already own by hand. Manual entries never claim verified ownership.",
    capabilities: {
      authentication: none("Not applicable."),
      ownershipVerification: none("Manual entries are user-asserted and are never labeled verified."),
      libraryRetrieval: none("No automatic retrieval."),
      installationDetection: none("You supply the installation path."),
      launching: cap("supported", "Direct executable launch for registered paths."),
      achievements: none("Not provided."),
      playtime: cap("supported", "Nexora records detected local play sessions."),
      metadata: none("Only user-entered fields are stored."),
    },
  },
];

export const CAPABILITY_LABELS: Array<[keyof PlatformDescriptor["capabilities"], string]> = [
  ["ownershipVerification", "Ownership verification"],
  ["libraryRetrieval", "Library retrieval"],
  ["installationDetection", "Installation detection"],
  ["launching", "Launching"],
  ["achievements", "Achievements"],
  ["playtime", "Playtime"],
  ["metadata", "Metadata"],
  ["authentication", "Authentication"],
];
