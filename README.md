<p align="center">
  <img src="assets/branding/readme/nexora-banner-wave.jpg" alt="Quadton Nexora — feather logo and wordmark on a dark banner with purple waves" width="100%">
</p>

<h1 align="center">Quadton Nexora</h1>

<p align="center">
  <strong>A private desktop library for the games you already own.</strong><br>
  Bring your Steam, Epic Games, GOG, EA app, Ubisoft Connect, Battle.net, Rockstar Games Launcher, Amazon Games, itch.io, Xbox app / Microsoft Store and manually added games into one calm library on your PC.
</p>

<p align="center">
  <a href="https://github.com/quadton/quadton-nexora/releases/tag/v0.1.0-alpha.1"><img src="https://img.shields.io/badge/Download-v0.1.0--alpha.1-60466F?style=for-the-badge&logo=github&logoColor=white" alt="Download the latest alpha"></a>
  <a href="https://quadton-nexora-site.vercel.app"><img src="https://img.shields.io/badge/Website-Visit-C5F36A?style=for-the-badge&logoColor=141419" alt="Website"></a>
  <a href="https://discord.gg/TWHdYB4tep"><img src="https://img.shields.io/badge/Discord-Join-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Discord"></a>
  <a href="https://github.com/quadton/quadton-nexora/issues"><img src="https://img.shields.io/badge/Issues-Report%20a%20bug-6E6878?style=for-the-badge&logo=github&logoColor=white" alt="Issues"></a>
</p>

<p align="center">
  <sub>Windows x64 alpha · Unsigned pre-release · MIT license</sub>
</p>

**Quick links:** [Download the latest alpha](https://github.com/quadton/quadton-nexora/releases/tag/v0.1.0-alpha.1) · [Website](https://quadton-nexora-site.vercel.app) · [Discord](https://discord.gg/TWHdYB4tep) · [Issues](https://github.com/quadton/quadton-nexora/issues)

---

## Features

- **Local first.** Your library lives on your PC in a local database. Nexora works offline and needs no account to start.
- **Steam games and playtime.** Use **Connect Steam** in the app to sign in through the real Steam page in a separate window. It reads your owned games and playtime, works with private profiles, and is read-only. Sign-in cookies are kept in Windows Credential Manager. The optional Steam Web API key path still works.
- **More stores, installed games only.** Nexora also finds games installed on this PC from Epic Games, GOG, EA app (Origin), Ubisoft Connect, Battle.net, Rockstar Games Launcher, Amazon Games, itch.io, and Xbox app / Microsoft Store. These stores scan local files only. Nexora never asks for a store password or account, and they are never shown as connected.
- **Launch and playtime.** Launch installed games from any of these stores and track playtime with the process monitor.
- **Playtime and sessions.** Launch games from your library, track each session, and see detected playtime.
- **Backlog.** Keep a personal list of what you want to play and mark games as you go.
- **Insights.** See your playtime, sessions and habits in one place.
- **Themes.** Use the built-in dark and light themes, or install a theme made from safe CSS color tokens.
- **Extensions.** Run small sandboxed WebAssembly extensions with permissions you control.
- **Optional account sync.** Sign in if you want to sync favorites, backlog, collections, profile settings and your theme. Local data stays the source of truth.
- **Friends and activity.** Friends and shared activity are optional. Sharing is off by default, and you choose what is visible.

## Store support

| Store | Owned games | Installed games | Launch | Playtime |
| --- | --- | --- | --- | --- |
| Steam | Yes, full: optional official Web API key (or Connect Steam sign-in) | Local scan | Yes, `steam://` | Detected, plus official Steam playtime when connected |
| Epic Games | No public API; installed games only | Local scan of launcher manifests | Yes, `com.epicgames.launcher://` or game file | Detected |
| GOG | No public API; installed games only | Local scan of library folders | Yes, `goggalaxy://` or game file | Detected |
| EA app (Origin) | No public API; installed games only | Local scan of EA and Origin game folders | Starts the main game file | Detected |
| Ubisoft Connect | No public API; installed games only | Local scan of game folders and install manifests | `uplay://` link or game file | Detected |
| Battle.net | No public API; installed games only | Local scan of the local launcher config | `battlenet://` link or game file | Detected |
| Rockstar Games Launcher | No public API; installed games only | Local scan of Rockstar Games folders | Starts the main game file | Detected |
| Amazon Games | No public API; installed games only | Local scan of library folders | Starts the main game file | Detected |
| itch.io | No public API; installed games only | Local scan of itch app state and app folders | Starts the main game file | Detected |
| Xbox app / Microsoft Store | No public API; installed games only | Local scan of XboxGames folders (protected store packages may not be visible) | Starts the main game file | Detected |

## What Nexora is not

Nexora is **not a storefront**. It does not sell games, copy games, bypass DRM, or replace your launchers. You still buy and play your games in Steam, Epic Games, GOG and other stores.

## Download and status

<p align="center">
  <img src="assets/branding/readme/nexora-banner-plain.jpg" alt="Quadton Nexora feather logo with wordmark on a plain dark background" width="70%">
</p>

Nexora is in **public Windows alpha**. The latest build is a pre-release for **Windows x64**, built from `main` (`fea15923`).

- Installers (`.exe` and `.msi`) and `SHA256SUMS.txt` are on the [v0.1.0-alpha.1 release page](https://github.com/quadton/quadton-nexora/releases/tag/v0.1.0-alpha.1).
- The installers are **not code-signed**, so Windows SmartScreen warns before you run them. Download only from the release page and check the SHA-256 hash if you want to be sure.
- Nexora is **MIT licensed** and the source code is open. See [LICENSE](LICENSE).
- Official website: [quadton-nexora-site.vercel.app](https://quadton-nexora-site.vercel.app)
- Live cloud API: [quadton-nexora-api.vercel.app](https://quadton-nexora-api.vercel.app)

## Repository layout

```
apps/desktop/          React 19 + TypeScript app, and the Tauri 2 shell in src-tauri/
crates/nexora-core/    Rust local engine: SQLite library, store scanners, playtime, sync, themes, extensions
services/cloud/        FastAPI + PostgreSQL API for optional accounts, sync, discovery and friends
packages/themes/       Built-in theme files and their schema
extensions/            Sample sandboxed extension (playtime-pulse)
assets/branding/       Feather logo, wordmark, app icons, and README images in readme/
site/                  Static website: landing page, downloads, terms and privacy
scripts/               Brand asset generator and local website preview server
docs/                  Architecture, database, API, deploy, development, security and contributing guides
```

## Development

### Browser preview

Requirements: Node.js 22+ and npm. This runs the interface with labeled sample data stored in `localStorage`. It is for UI review only: nothing is uploaded and no game is launched.

```bash
cd apps/desktop
npm ci
npm run dev        # http://localhost:3000
```

### Desktop app on Windows

Requirements: Windows 10/11 x64, Visual Studio 2022 Build Tools (Desktop development with C++), Rust 1.85+, and Node.js 22+. See [BUILD-WINDOWS.md](BUILD-WINDOWS.md) for the full steps and QA checklist.

```powershell
cd apps\desktop
npm ci
npm run tauri dev
```

### Desktop checks

```bash
cd apps/desktop
npm run typecheck
npm test
npm run build
```

### Rust core tests

Requirements: Rust 1.85+ and a C compiler (for bundled SQLite).

```bash
cargo test -p nexora-core -- --test-threads=1
```

### Cloud API

Requirements: Python 3.12+ (PostgreSQL 15+ for non-test use).

```bash
python -m venv .venv
.venv/bin/pip install -r services/cloud/requirements-dev.txt

cd services/cloud
export NEXORA_DATABASE_URL=sqlite:///./nexora-cloud.db
export NEXORA_JWT_SECRET="$(python -c 'import secrets; print(secrets.token_urlsafe(48))')"
../../.venv/bin/alembic upgrade head
../../.venv/bin/uvicorn app.main:create_app --factory --reload --port 8000
```

Tests:

```bash
cd services/cloud
../../.venv/bin/python -m pytest -q
```

On Windows, use `.venv\Scripts\` instead of `.venv/bin/`, or follow [BUILD-WINDOWS.md](BUILD-WINDOWS.md). Settings use `NEXORA_`-prefixed environment variables; see `services/cloud/.env.example`.

**Current checks:** 122 Rust core tests pass, 107 Vitest tests pass, and the cloud API test suite passes.

## Documentation

- [Architecture](docs/ARCHITECTURE.md) — modules, local/cloud split, and design decisions
- [Database](docs/DATABASE.md) — local SQLite schema, cloud schema, and sync fields
- [API](docs/API.md) — cloud endpoints and sync contract
- [Deploy](docs/DEPLOY.md) — deploy the cloud API on Vercel and Supabase
- [Windows build](BUILD-WINDOWS.md) — build, run, and test the desktop app on Windows
- [Development](docs/DEVELOPMENT.md) — setup, test commands, and CI
- [Security](docs/SECURITY.md) — threat model, token handling, sandbox, and reporting
- [Contributing](docs/CONTRIBUTING.md) — workflow and rules
- [Website](docs/SITE.md) — how the static site works and how to preview it

## About Quadton

<p align="center">
  <img src="assets/branding/readme/quadton-logo.png" alt="Quadton feather logo" width="76">
</p>

<p align="center">
  Nexora is designed and built by Quadton.
</p>

<p align="center">
  <img src="assets/branding/readme/quadton-banner.png" alt="quadton" width="170">
</p>

## License

Nexora is released under the [MIT License](LICENSE).
