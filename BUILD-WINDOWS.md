# Build and run Quadton Nexora on Windows

This Linux workspace cannot compile the native Tauri shell (it lacks `glib-2.0.pc`, GTK, WebKitGTK, and DBus headers). GitHub Actions builds the Windows installers on `windows-latest` through `.github/workflows/windows-build.yml` on pushes to `main` and on manual dispatch, and uploads the `.msi` and NSIS `-setup.exe` as artifacts. To build locally, use a real Windows machine with the steps below.

## Prerequisites

| Requirement | Notes |
| --- | --- |
| Windows 10/11 x64 | WebView2 Evergreen Runtime is preinstalled on Windows 11 and current Windows 10. If missing, install it from Microsoft. |
| Visual Studio 2022 Build Tools | Select **Desktop development with C++** (MSVC v143 and Windows 10/11 SDK). |
| Rust 1.85 or newer | `rustup` MSVC toolchain: `rustup default stable-msvc`. Check with `rustc --version`. |
| Node.js 22 or newer | Check with `node --version`. |
| Nexora cloud API | Required for the first sign-in and optional sync/discovery. Use a local server (`http://127.0.0.1:8000`) or an HTTPS deployment. |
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
..\..\.venv\Scripts\alembic upgrade head
$env:NEXORA_DATABASE_URL = "sqlite:///./nexora-cloud.db"
$env:NEXORA_JWT_SECRET = "development-only-secret-change-before-production-32bytes"
..\..\.venv\Scripts\uvicorn app.main:app --port 8000
```

Check `http://127.0.0.1:8000/api/v1/health` (or `/docs`) in a browser. For a deployed cloud, set the desktop's URL instead:

```powershell
$env:NEXORA_CLOUD_URL = "https://your-nexora-api.example"
```

`NEXORA_CLOUD_URL` defaults to `http://127.0.0.1:8000`. It must use HTTPS except for localhost/127.0.0.1. Set it before starting the desktop app.

## 3. Run the desktop app in development

From `apps\desktop` (with the cloud API running if you want to sign in):

```powershell
$env:NEXORA_CLOUD_URL = "http://127.0.0.1:8000"   # optional; this is the default
npm run tauri dev
```

Tauri starts Vite on `http://localhost:3000` and opens the native window. The first window shows **Sign in / Create account**. Register a cloud account, then the app opens the real local library from SQLite.

Optional environment overrides:

- `NEXORA_DATA_DIR` — use a custom data directory. Default: `%APPDATA%\com.quadton.nexora`.
- `NEXORA_STEAM_ROOT` — point Steam scanning at a Steam root that is not in the default location.
- `NEXORA_GOG_ROOTS` — Windows path-list of GOG game folders to scan.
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

`NEXORA_CLOUD_URL` is read at runtime, not compiled in. The installed app uses `http://127.0.0.1:8000` unless you start it with `NEXORA_CLOUD_URL` set, for example:

```powershell
[Environment]::SetEnvironmentVariable("NEXORA_CLOUD_URL", "https://your-nexora-api.example", "User")
```

Then sign out of Windows or restart the app. If you need a per-user default baked into an installer later, add a Tauri config/plugin for settings; it is not implemented yet.

The `.msi` and `.exe` installers are unsigned. Windows SmartScreen will warn until code signing is configured.

## What to expect on first run

1. **Account gate.** The account is checked against the cloud API. After the first successful sign-in, the account is cached in SQLite; if the cloud is temporarily unreachable, the cached account and local library still open. Signing out needs no network to clear local state. Tokens live only in Windows Credential Manager (service `com.quadton.nexora`, account `cloud-session`), never in SQLite.
2. **Empty local library.** The desktop build bundles no sample games, friends, activity, or achievements. Library, Backlog, Insights, and Dashboard start empty until you scan or add games.
3. **Scan local installs.** Open **Library → Scan platforms**. Steam reads `steamapps\libraryfolders.vdf` and `appmanifest_*.acf` from `%ProgramFiles(x86)%\Steam`, `%ProgramFiles%\Steam`, or `NEXORA_STEAM_ROOT`. Epic reads manifests from `%PROGRAMDATA%\Epic\EpicGamesLauncher\Data\Manifests`. GOG reads `NEXORA_GOG_ROOTS` or `%ProgramFiles(x86)%\GOG Galaxy\Games`. Xbox, Ubisoft Connect, EA app, and Battle.net show **not connected / not available**.
4. **Verify Steam ownership.** In the same dialog, enter a Steam Web API key and SteamID64. Nexora calls `IPlayerService/GetOwnedGames` directly. On success, the key and SteamID64 are saved in Windows Credential Manager (account `steam-web-api`); later checks can leave the key blank and reuse the saved value. The key is never written to SQLite, logs, sync payloads, or activity events. Steam passwords are never requested. Owned games link as verified ownership; Steam's `playtime_forever` is stored in the local `platform_playtime` table separately from detected playtime.
5. **Launch and detect playtime.** Launch from the Library or a game sheet. Steam/Epic/GOG installations launch through their validated platform URI by default (`steam://rungameid/...`, `com.epicgames.launcher://apps/...`, `goggalaxy://openGameView/...`), or through a direct-executable launch profile if you create one. The background process monitor wakes immediately after launch, scans only while a game is watched, matches process names/install path, and records a detected playtime session. A banner shows the active session; it ends automatically after two missed 15-second polls. The Library totals are detected playtime only.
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
- [ ] Register and sign in against the cloud API; restart offline and confirm cached local data still opens.
- [ ] Scan a real Steam install (including a second library from `libraryfolders.vdf`) and confirm titles appear as installed.
- [ ] Scan real Epic manifests and a GOG folder; confirm detections and that the other platforms stay unavailable.
- [ ] Verify Steam ownership with a real Web API key; confirm owned count, verified badges, and that `platform_playtime` rows exist; confirm the key appears in Windows Credential Manager and not in SQLite.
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
