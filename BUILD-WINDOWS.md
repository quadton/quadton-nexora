# Build and run Quadton Nexora on Windows

This Linux workspace cannot compile the native Tauri shell (it lacks `glib-2.0.pc`, GTK, WebKitGTK, and DBus headers). GitHub Actions builds the Windows installers on `windows-latest` through `.github/workflows/windows-build.yml` on pushes to `main` and on manual dispatch, and uploads the `.msi` and NSIS `-setup.exe` as artifacts. To build locally, use a real Windows machine with the steps below.

## Prerequisites

| Requirement | Notes |
| --- | --- |
| Windows 10/11 x64 | WebView2 Evergreen Runtime is preinstalled on Windows 11 and current Windows 10. If missing, install it from Microsoft. |
| Visual Studio 2022 Build Tools | Select **Desktop development with C++** (MSVC v143 and Windows 10/11 SDK). |
| Rust 1.85 or newer | `rustup` MSVC toolchain: `rustup default stable-msvc`. Check with `rustc --version`. |
| Node.js 22 or newer | Check with `node --version`. |
| Nexora cloud API | Optional. Needed only for cloud sign-in, sync, and the discovery catalog. Local use works without it. Use a local server (`http://127.0.0.1:8000`) or an HTTPS deployment. |
| Python 3.12+ | Only if you run the cloud API locally. |

No GTK, WebKit, or extra system packages are needed on Windows. The Tauri crates use `windows-native` keyring storage (Windows Credential Manager) and bundled SQLite.

## 1. Install frontend dependencies

```powershell
cd apps\desktop
npm ci
```

## 2. Start the cloud API (local development)

In a second PowerShell window, from the repository root:

```powershell
python -m venv .venv
.venv\Scripts\pip install -r services\cloud\requirements-dev.txt
cd services\cloud
$env:NEXORA_DATABASE_URL = "sqlite:///./nexora-cloud.db"   # PostgreSQL in production
$env:NEXORA_JWT_SECRET = "$(python -c 'import secrets; print(secrets.token_urlsafe(48))')"
..\..\.venv\Scripts\alembic upgrade head
..\..\.venv\Scripts\uvicorn app.main:create_app --factory --port 8000
```

Check `http://127.0.0.1:8000/api/v1/health` (or `/docs`) in a browser. For a deployed cloud, set the desktop's URL instead:

```powershell
$env:NEXORA_CLOUD_URL = "https://your-nexora-api.example"
```

In debug builds `NEXORA_CLOUD_URL` defaults to `http://127.0.0.1:8000`. Plain HTTP is allowed only for loopback hosts (`localhost`, `127.0.0.1`, `::1`); every other URL must use HTTPS. Set it before starting the desktop app. See [docs/DEPLOY.md](docs/DEPLOY.md) for deploying the API.

## 3. Run the desktop app in development

From `apps\desktop` (with the cloud API running if you want to sign in):

```powershell
$env:NEXORA_CLOUD_URL = "http://127.0.0.1:8000"   # optional; this is the default
npm run tauri dev
```

Tauri starts Vite on `http://localhost:3000` and opens the native window. The app opens directly to the real local library from SQLite with a local profile. No account and no Steam key are required. If you want cloud sync, sign in optionally from **Settings → Account** (with the cloud API running).

Optional environment overrides:

- `NEXORA_DATA_DIR` — use a custom data directory. Default: `%APPDATA%\com.quadton.nexora`.
- `NEXORA_STEAM_ROOT` — point Steam scanning at a Steam root that is not in the default location.
- `NEXORA_GOG_ROOTS` — Windows path-list of GOG game folders to scan.
- `NEXORA_EA_ROOTS`, `NEXORA_UBISOFT_ROOTS`, `NEXORA_ROCKSTAR_ROOTS`, `NEXORA_AMAZON_ROOTS`, `NEXORA_ITCH_ROOTS`, `NEXORA_XBOX_ROOTS` — Windows path-lists that override the default install folders for those stores.
- `NEXORA_BATTLENET_ROOTS` — Windows path-list of `Battle.net.config` files or folders that contain one.
- `NEXORA_ITCH_STATE` — path to an itch app `state.json` file.
- `RUST_LOG=debug` — verbose shell and monitor logs in the terminal.

## 4. Build release installers

```powershell
cd apps\desktop
npm run tauri build
```

Expected output (Cargo uses the workspace root `target` folder because `apps\desktop\src-tauri` is a member of the root Cargo workspace):

- `target\release\bundle\msi\Quadton Nexora_0.1.0_x64_en-US.msi`
- `target\release\bundle\nsis\Quadton Nexora_0.1.0_x64-setup.exe`
- `target\release\nexora-desktop.exe` (portable executable built by Cargo)

Release builds bake in the API URL **at build time** from the `NEXORA_CLOUD_URL` environment variable. Set it to your `https://` API URL before `npm run tauri build`:

```powershell
$env:NEXORA_CLOUD_URL = "https://your-nexora-api.example"
npm run tauri build
```

The URL must start with `https://`. A release build without `NEXORA_CLOUD_URL` reports that the cloud URL is not configured instead of falling back to a local address. In GitHub Actions, the Windows build workflow uses the repository variable `NEXORA_CLOUD_URL` when it is set, and otherwise the live API `https://quadton-nexora-api.vercel.app`. You can still override the URL at runtime with the `NEXORA_CLOUD_URL` environment variable, for example:

```powershell
[Environment]::SetEnvironmentVariable("NEXORA_CLOUD_URL", "https://your-nexora-api.example", "User")
```

Then sign out of Windows or restart the app. The installed app remembers a signed-in account only from the last successful sign-in; the URL is resolved at each launch in this order: runtime `NEXORA_CLOUD_URL`, build-time URL, then the `http://127.0.0.1:8000` development default in debug builds only.

The `.msi` and `.exe` installers are unsigned. Windows SmartScreen will warn until code signing is configured.

## What to expect on first run

1. **No account or key gate.** The app opens with a local profile. Nothing blocks on first launch and no dialog asks for a Steam key or Steam ID. Cloud sign-in is optional in **Settings → Account** for sync and the discovery catalog; after sign-in, the account is cached in SQLite for offline use. Tokens live only in Windows Credential Manager (service `com.quadton.nexora`, account `cloud-session`), never in SQLite.
2. **Local scan on launch.** On startup the desktop app scans local installs from Steam, Epic Games, GOG, EA app, Ubisoft Connect, Battle.net, Rockstar Games Launcher, Amazon Games, itch.io, and Xbox app / Microsoft Store once, so installed titles appear in the Library without any key. You can scan again with **Library → Scan platforms**. If nothing is found, the Library empty state says: “Games installed on this PC show up here. Add your Steam key only if you want owned games and playtime.” The desktop build bundles no sample games, friends, activity, or achievements.
3. **What the local scan reads.** Steam reads `steamapps\libraryfolders.vdf` and `appmanifest_*.acf` from `%ProgramFiles(x86)%\Steam`, `%ProgramFiles%\Steam`, or `NEXORA_STEAM_ROOT`. Epic reads manifests from `%PROGRAMDATA%\Epic\EpicGamesLauncher\Data\Manifests`. GOG reads `NEXORA_GOG_ROOTS` or `%ProgramFiles(x86)%\GOG Galaxy\Games`. EA app reads `%ProgramFiles(x86)%\EA Games`, `%ProgramFiles(x86)%\Origin Games` (and the Program Files equivalents), or `NEXORA_EA_ROOTS`. Ubisoft Connect reads `%ProgramFiles(x86)%\Ubisoft\Ubisoft Game Launcher\games` or `NEXORA_UBISOFT_ROOTS`, including `uplay_install.manifest` files. Battle.net reads `%APPDATA%\Battle.net\Battle.net.config`, `%PROGRAMDATA%\Battle.net\Battle.net.config`, or paths in `NEXORA_BATTLENET_ROOTS`. Rockstar Games Launcher reads `%ProgramFiles(x86)%\Rockstar Games` or `NEXORA_ROCKSTAR_ROOTS`. Amazon Games reads `%LOCALAPPDATA%\Amazon Games\Library`, `%ProgramFiles(x86)%\Amazon Games`, or `NEXORA_AMAZON_ROOTS`. itch.io reads `%APPDATA%\itch\state.json` (or `NEXORA_ITCH_STATE`) and `%APPDATA%\itch\apps` or `NEXORA_ITCH_ROOTS`. Xbox app / Microsoft Store reads `%SystemDrive%\XboxGames` or `NEXORA_XBOX_ROOTS`; protected store packages in `WindowsApps` may not be visible. These stores have no public third-party library login, so owned-game import is never offered and no sign-in is faked.
4. **Steam key (optional second step).** Installed Steam games, launching, and detected playtime work with no key. Open **Settings → Steam** (or the dismissible Dashboard card) for the short guide: (1) open `https://steamcommunity.com/dev/apikey`, sign in, put `localhost` as the domain, and copy the key; (2) find your SteamID64 in your Steam profile link (`https://steamcommunity.com/my/`) or at `steamidfinder.com`; (3) paste the key and SteamID64 and press **Connect Steam key**. The key adds owned-but-not-installed games and official Steam `playtime_forever` (stored in `platform_playtime`, separate from detected sessions). It is read-only, never asks for your Steam password, and never sees your Steam login. On success the key and SteamID64 are saved in Windows Credential Manager (account `steam-web-api`); later checks can leave the key blank and reuse it. The key is never written to SQLite, logs, sync payloads, or activity events. Wrong keys, wrong SteamID64 values, and private profiles return clear inline errors; the Steam profile and Game details must be public for owned games to load.
5. **Launch and detect playtime.** Launch from the Library or a game sheet. Steam/Epic/GOG installations launch through their validated platform URI by default (`steam://rungameid/...`, `com.epicgames.launcher://apps/...`, `goggalaxy://openGameView/...`). Ubisoft Connect uses `uplay://launch/<id>/0` when the manifest has a game ID, and Battle.net uses `battlenet://<product>`. EA app, Rockstar Games Launcher, Amazon Games, itch.io, Xbox app / Microsoft Store, and stores without a launch link start the main game file found in the game folder. A direct-executable launch profile can also be created by hand. The background process monitor wakes immediately after launch, scans only while a game is watched, matches process names/install path, and records a detected playtime session. A banner shows the active session; it ends automatically after two missed 15-second polls. The Library totals are detected playtime only.
6. **Cloud sync.** The top bar and Settings show pending/pushed/pulled counts and last sync. Only favorites, backlog, collections, profile settings, and the active theme id sync. Installation paths, launch profiles, sessions, and the extension sandbox stay on this PC.
7. **Discovery catalog.** The desktop app bundles no catalog rows. When the cloud discovery service is reachable, its public catalog is cached locally after sign-in/sync; otherwise Discover shows an honest empty state.
8. **Themes and extensions.** Built-in themes are seeded in SQLite. No extensions are bundled in the desktop build; the Extensions page shows an empty state until packages are installed through the core API (no marketplace UI yet).

## Local data and credentials

- SQLite: `%APPDATA%\com.quadton.nexora\nexora.sqlite3` (override with `NEXORA_DATA_DIR`).
- Cloud session tokens: Windows Credential Manager, service `com.quadton.nexora`, account `cloud-session`.
- Steam Web API key: Windows Credential Manager, service `com.quadton.nexora`, account `steam-web-api`.
- Nothing in SQLite stores platform passwords or API keys.

## Manual QA checklist for the Windows machine

The following could not be executed in the Linux sandbox and should be checked on Windows:

- [ ] `npm run tauri build` completes and both installers launch.
- [ ] First launch with no account and no Steam key: confirm the app opens directly, no sign-in screen or key dialog blocks it, and installed titles from the supported stores appear in the Library from the local scan.
- [ ] With no installed games, confirm the empty state shows: “Games installed on this PC show up here. Add your Steam key only if you want owned games and playtime.”
- [ ] Confirm the dismissible Dashboard Steam card appears when no Steam account is connected, opens Settings → Steam, and stays dismissed after dismissal.
- [ ] In Settings → Steam, confirm the 3-step guide links work, wrong SteamID64 and malformed keys show inline errors, and a rejected key or private profile shows a clear inline error.
- [ ] With a real Steam Web API key, confirm owned count, verified badges, and `platform_playtime` rows; confirm the key appears in Windows Credential Manager and not in SQLite. Also test with the key removed/saved state absent: installed Steam games still appear unverified.
- [ ] Sign in optionally from Settings → Account against the cloud API; restart offline and confirm cached local data still opens.
- [ ] Launch a Steam game, wait for the detected session banner, exit the game, and confirm detected playtime and the session timeline update.
- [ ] Create a direct-executable launch profile for a manually added game, launch it, and confirm the same detection path works.
- [ ] Sync with the cloud and confirm pending count reaches zero; confirm device paths never appear in sync payloads.
- [ ] Toggle Windows high contrast / light theme, resize the window to minimum size, and confirm no clipped controls.

## What is not covered yet

- Native compilation, installers, and real game launches were not executed in this workspace.
- No code signing, auto-updater, crash reporter, or installer-level default cloud URL.
- Microsoft Store / MSIX packaging is not configured (only MSI and NSIS targets).
- Cloud PostgreSQL/Docker and cross-device sync over a live network were not exercised here.
- Social graph, friend requests, achievements sync, price history, and extension marketplace are not implemented.
