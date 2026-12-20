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

const NO_API = "No public way to check owned games is available for other apps.";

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
  ...[
    ["xbox", "Xbox / Microsoft Store", "Xbox and Microsoft Store support needs a sign-in method that this version does not have yet."],
    ["ubisoft", "Ubisoft Connect", "Ubisoft Connect does not offer a public way for other apps to see your library or check owned games."],
    ["ea", "EA app", "EA app does not offer a public way for other apps to see your library or check owned games."],
    ["battlenet", "Battle.net", "Battle.net does not offer a public way for other apps to see your library or check owned games."],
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
