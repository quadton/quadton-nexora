import type { Capability, CapabilityLevel, Platform, PlatformDescriptor } from "../types";

const cap = (level: CapabilityLevel, detail: string): Capability => ({ level, detail });

function none(reason: string): Capability {
  return cap("unavailable", reason);
}

export const PLATFORM_LABELS: Record<Platform, string> = {
  steam: "Steam",
  epic: "Epic Games",
  gog: "GOG",
  xbox: "Xbox app / Microsoft Store",
  ubisoft: "Ubisoft Connect",
  ea: "EA app",
  battlenet: "Battle.net",
  rockstar: "Rockstar Games Launcher",
  amazon: "Amazon Games",
  itch: "itch.io",
  manual: "Manual entry",
};

export const PLATFORM_SHORT: Record<Platform, string> = {
  steam: "Steam",
  epic: "Epic",
  gog: "GOG",
  xbox: "Xbox",
  ubisoft: "Ubisoft",
  ea: "EA app",
  battlenet: "Battle.net",
  rockstar: "Rockstar",
  amazon: "Amazon",
  itch: "itch.io",
  manual: "Manual",
};

const NO_API = "No public way to sign in from other apps is available.";

/** Descriptor for a store that only scans installed games on this PC. It is never shown as connected. */
function localPlatform(
  platform: Platform,
  displayName: string,
  summary: string,
  installDetail: string,
  launchDetail: string,
  metadataDetail: string,
): PlatformDescriptor {
  return {
    platform,
    displayName,
    integrationStatus: "local_only",
    summary,
    capabilities: {
      authentication: none(NO_API),
      ownershipVerification: none("Owned games cannot be checked without a public way to ask the store."),
      libraryRetrieval: none("Games you own but have not installed cannot be listed."),
      installationDetection: cap("supported", installDetail),
      launching: cap("supported", launchDetail),
      achievements: none("Not provided."),
      playtime: cap("supported", "Nexora records play time on this PC."),
      metadata: none(metadataDetail),
    },
  };
}

export const PREVIEW_PLATFORMS: PlatformDescriptor[] = [
  {
    platform: "steam",
    displayName: "Steam",
    integrationStatus: "available",
    summary: "Finds installed Steam games on this PC. Connect Steam to add owned games and Steam play time.",
    capabilities: {
      authentication: cap("requires_credentials", "Connect Steam is optional and adds your owned games. Sign-in details stay safe on this PC."),
      ownershipVerification: cap("requires_credentials", "Optional. Connect Steam to check owned games. Installed Steam games work without it."),
      libraryRetrieval: cap("supported", "Installed games are found on this PC. Owned games come from your connected Steam account."),
      installationDetection: cap("supported", "Finds installed Steam games on this PC. No Steam window needs to be open."),
      launching: cap("supported", "Opens games through Steam. Starts the game file directly when one is found."),
      achievements: cap("requires_credentials", "Steam tracks achievements, but Nexora does not sync them yet."),
      playtime: cap("supported", "Nexora records play time on this PC. With Connect Steam, Steam's own play time is shown as a separate total."),
      metadata: cap("requires_credentials", "Steam provides game names and play time. More store details are not loaded yet."),
    },
  },
  {
    platform: "epic",
    displayName: "Epic Games",
    integrationStatus: "local_only",
    summary: "Finds installed Epic Games on this PC and opens them through Epic Games Launcher.",
    capabilities: {
      authentication: none("Epic Games does not offer a way to sign in from other apps."),
      ownershipVerification: none("Epic Games does not provide a public way to check owned games."),
      libraryRetrieval: none("Games you own but have not installed cannot be listed."),
      installationDetection: cap("supported", "Finds installed games from Epic Games Launcher files on this PC. Not checked against every launcher version."),
      launching: cap("supported", "Opens games through Epic Games Launcher. Starting the game file directly needs a launch path from the launcher."),
      achievements: none("Not provided."),
      playtime: cap("supported", "Nexora records play time on this PC."),
      metadata: none("Only the game name and description from the launcher are available."),
    },
  },
  {
    platform: "gog",
    displayName: "GOG",
    integrationStatus: "local_only",
    summary: "Finds installed GOG games in your GOG library folders on this PC.",
    capabilities: {
      authentication: none(NO_API),
      ownershipVerification: none("Owned games cannot be checked without a public way to ask GOG."),
      libraryRetrieval: none("Games you own but have not installed cannot be listed."),
      installationDetection: cap("supported", "Finds installed GOG games from their game files in library folders. Not checked on every GOG Galaxy version."),
      launching: cap("supported", "Opens games through GOG Galaxy or starts the main game file."),
      achievements: none("Not provided."),
      playtime: cap("supported", "Nexora records play time on this PC."),
      metadata: none("Only the game name and start details are available on this PC."),
    },
  },
  localPlatform(
    "ea",
    "EA app",
    "Finds installed EA app and Origin games in your game folders on this PC.",
    "Finds installed games in standard EA and Origin game folders on this PC.",
    "Starts the main game file found in the game folder.",
    "Only the folder name and game file on this PC are available.",
  ),
  localPlatform(
    "ubisoft",
    "Ubisoft Connect",
    "Finds installed Ubisoft Connect games in your game folders on this PC.",
    "Finds installed games in standard Ubisoft Connect game folders and install manifests on this PC.",
    "Opens games through Ubisoft Connect when the game ID is available, or starts the main game file.",
    "Only the game name and start details on this PC are available.",
  ),
  localPlatform(
    "battlenet",
    "Battle.net",
    "Finds installed Battle.net games from the launcher's local config file on this PC.",
    "Finds installed games from Battle.net's local config file on this PC.",
    "Opens games through Battle.net with its product link, or starts the main game file.",
    "Only the game name and start details on this PC are available.",
  ),
  localPlatform(
    "rockstar",
    "Rockstar Games Launcher",
    "Finds installed Rockstar Games Launcher games in your game folders on this PC.",
    "Finds installed games in standard Rockstar Games folders on this PC.",
    "Starts the main game file found in the game folder.",
    "Only the folder name and game file on this PC are available.",
  ),
  localPlatform(
    "amazon",
    "Amazon Games",
    "Finds installed Amazon Games in your library folders on this PC.",
    "Finds installed games in standard Amazon Games library folders on this PC.",
    "Starts the main game file found in the game folder.",
    "Only the folder name and game file on this PC are available.",
  ),
  localPlatform(
    "itch",
    "itch.io",
    "Finds installed itch.io games in your itch app folders on this PC.",
    "Finds installed games from the itch app's local state and app folders on this PC.",
    "Starts the main game file found in the game folder.",
    "Only the game name and start details on this PC are available.",
  ),
  localPlatform(
    "xbox",
    "Xbox app / Microsoft Store",
    "Finds installed Xbox app games in XboxGames folders on this PC.",
    "Finds installed games in XboxGames folders on this PC. Store packages in protected folders may not be visible.",
    "Starts the main game file found in the game folder.",
    "Only the folder name and game file on this PC are available.",
  ),
  {
    platform: "manual",
    displayName: "Manual entry",
    integrationStatus: "local_only",
    summary: "Add a game you already own by hand. Manual entries never claim verified ownership.",
    capabilities: {
      authentication: none("Not applicable."),
      ownershipVerification: none("Hand-added games are never marked as verified."),
      libraryRetrieval: none("No automatic lookup."),
      installationDetection: none("You enter the game folder."),
      launching: cap("supported", "Starts the game file you entered."),
      achievements: none("Not provided."),
      playtime: cap("supported", "Nexora records play time on this PC."),
      metadata: none("Only the details you enter are saved."),
    },
  },
];

export const CAPABILITY_LABELS: Array<[keyof PlatformDescriptor["capabilities"], string]> = [
  ["ownershipVerification", "Owned games"],
  ["libraryRetrieval", "Finding games"],
  ["installationDetection", "Installed games"],
  ["launching", "Launching"],
  ["achievements", "Achievements"],
  ["playtime", "Playtime"],
  ["metadata", "Game details"],
  ["authentication", "Sign-in"],
];
