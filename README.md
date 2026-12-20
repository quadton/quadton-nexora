# Quadton Nexora

Nexora is a local-first, cross-platform desktop gaming platform. It unifies the games you already own across Steam, Epic Games, GOG, and manual entries into one private library. It tracks detected playtime, manages a personal backlog, visualizes statistics, supports validated CSS-variable themes and capability-gated WebAssembly widgets, and syncs supported library data through a FastAPI + PostgreSQL cloud service.

Nexora is **not** a storefront. It does not sell games, ship unauthorized copies, bypass DRM, scrape platforms to fake ownership, or replace the original launchers.

> **Status: Windows desktop source build.** The Rust core, cloud API, React client, and Tauri 2 shell (IPC commands, SQLite store, process monitor, keychain-backed Steam API key, configs, capabilities) are implemented. The shell still has to be compiled and exercised on a real Windows machine — this Linux workspace cannot build GTK/WebKit dependencies. Read [Current status and known gaps](#current-status-and-known-gaps) and [BUILD-WINDOWS.md](BUILD-WINDOWS.md) before evaluating or releasing.

---

## Repository layout

```
apps/desktop/          React 19 + TypeScript + Vite client, and the Tauri 2 shell in src-tauri/
crates/nexora-core/    Rust local-first engine: SQLite, adapters, launcher, playtime, sync, themes, Wasmtime extensions
services/cloud/        FastAPI + SQLAlchemy + Alembic + PostgreSQL cloud monolith
packages/themes/       Built-in theme manifests and JSON Schema
extensions/            Sample sandboxed extension (playtime-pulse)
assets/branding/       Vector feather logo variants, wordmarks, exported PNGs
site/                  Official static website (landing, downloads, terms, privacy); see docs/SITE.md
scripts/               Brand asset generator and local website preview server
docs/                  Architecture, database, API, development, security, and contribution guides
```

## Current status and known gaps

### Implemented and verified in this workspace

| Area | What was verified | Evidence |
| --- | --- | --- |
| Rust core (`nexora-core`) | SQLite migrations (incl. separate official platform playtime and profile images), library and ownership separation, launcher command building, session tracker, playtime aggregation, sync outbox/conflict rules, profile/preferences/wishlist including picture and banner validation, keychain credential vault seam, catalog cache, theme validation, extension runtime limits | `cargo test -p nexora-core -- --test-threads=1` → **88 passed** |
| Cloud API (`services/cloud`) | Auth, device sessions, sync push/pull, social privacy, discovery, registry, migrations, database-backed rate limits (429 + `Retry-After`), avatar and banner upload/serve, Vercel FastAPI preset entry (`main.py`), startup config checks, CORS allowlist, security headers, secret redaction | `pytest -q` → **62 passed, 6 warnings** (SQLite test database) |
| Web client | All nine pages, auth, command palette, dialogs, theme switching, light/dark modes, responsive layout at 390 / 820 / 1440 px, profile picture/banner picking and resize rules | `tsc --noEmit` clean; `vitest run` → **96 passed** in 16 files; `vite build` succeeds; no-key first-launch, optional Steam key flow, and profile image flow covered by tests |
| Brand | Rebuilt feather logo (plum + acid lime on dark) with SVG app icon, small icon, monochrome light/dark, on-dark/on-light tiles, vector NEXORA wordmark, PNG exports, and Windows `.ico`/`.icns` icons | `assets/branding/`, `apps/desktop/public/branding/`, `apps/desktop/src-tauri/icons/`; `node scripts/generate-brand-assets.mjs`; `npx tauri icon` |
| Backend live process | Not verified. Only the test client against the test database ran. | — |

### Implemented but **not compiled or verified here**

- **Tauri 2 shell** (`apps/desktop/src-tauri`): wired with `tauri.conf.json`, a minimal `core:default` capability for the `main` window, 32 explicit IPC commands (including `get_active_session`, `set_profile_image`, and `remove_profile_image`) that call `nexora-core`, a background process-monitor thread, an optional keychain-backed Steam Web API key vault, and Windows Credential Manager cloud tokens. First launch has no account or key gate; cloud sign-in and the Steam key are optional in Settings. The React app selects `TauriBridge` when `window.__TAURI_INTERNALS__` exists and uses `DemoBridge` only in the browser preview (labeled **Preview build**). Cross-checked against cached Tauri 2.13.1 / tauri-macros 2.8.1 sources and the CLI config schema. **The shell has not been compiled**: a native build needs GTK/WebKit/DBus development libraries (`glib-2.0.pc`, `webkit2gtk-4.1`, `libdbus-1-dev`) unavailable in this Linux container. See [BUILD-WINDOWS.md](BUILD-WINDOWS.md).
- **Platform integrations**: Steam has real local manifest parsing (`libraryfolders.vdf`, `appmanifest_*.acf`) that needs no key, plus an optional official `IPlayerService/GetOwnedGames` client for owned games and official playtime; Epic/GOG have local detection adapters. These were exercised with fixtures only, never with real installed games or live platform accounts. Xbox, Ubisoft Connect, EA app, and Battle.net use an honest `UnavailableAdapter`. No store offers a public third-party OAuth login for library access, so none is shown or simulated.
- **Cloud runtime**: PostgreSQL 17 and the Docker images were not started here. The cloud test suite uses SQLite. Real JWT/refresh-token flows and sync between two devices were not exercised over a network.

### Not implemented

- Windows installers are built in GitHub Actions and are unsigned (no code signing or auto-updater). The workflow bakes in `NEXORA_CLOUD_URL` from the repository variable when set, otherwise the live API `https://quadton-nexora-api.vercel.app`; a runtime `NEXORA_CLOUD_URL` overrides it.
- React + TypeScript UI-extension SDK package and shared API-contract package (`packages/extension-sdk`, `packages/contracts`). The extension runtime and a WAT sample extension exist in Rust, but no extensions are bundled or installable through the desktop UI yet.
- Compiled `extension.wasm` sample. The runtime accepts WAT/WebAssembly and the bundled `extensions/playtime-pulse/extension.wat` is validated by Rust tests.
- Community repository browsing, friend requests/accept in the client, real price history/regional pricing, object storage for artwork/backups, and achievement synchronization from platforms. These screens state their limits in the UI.
- Personal backlog goals and backup/restore UI (database backup exists in Rust core as `Database::backup_to`).
- Performance benchmarks on real Windows, Linux, and macOS machines. No performance claims are made.

## First run and the optional Steam key

- **No gate on first launch.** The desktop app opens to a local profile with no cloud account, no Steam key, and no blocking dialog. On launch it scans local Steam, Epic Games, and GOG installs once so installed titles appear in the Library. If nothing is found, the empty state says: “Games installed on this PC show up here. Add your Steam key only if you want owned games and playtime.”
- **Cloud sign-in is optional.** It is available in **Settings → Account** only for sync and the discovery catalog. Local SQLite stays authoritative and works offline.
- **Profile picture and banner work without an account.** In **Settings → Account** you can pick a PNG, JPEG, or WebP image. The app crops and resizes it on the client (256×256 avatar, 1024×512 banner), shows it at once, and stores it locally, so it keeps working offline. Files over 10 MB or other formats get a clear message. Without a picture, the initials on `avatarColor` stay the fallback. When signed in, the picture and banner sync inside the `profile_settings` record like the rest of the profile. The cloud API stores them on the profile row with a size cap (512 KiB avatar, 1 MiB banner) and serves them at `/api/v1/users/{id}/avatar` and `/banner`.
- **Cloud API rate limits are database-backed.** Login and register allow 10 attempts per 15 minutes per IP and per hashed email; refresh allows 30 per minute per IP; sync, social, devices, profile, and other signed-in routes allow 120 per minute per user; public discovery allows 120 per minute per IP. Over-limit calls return `429` with `Retry-After` and a clear message. Counters live in `rate_limit_buckets` / `rate_limit_hits` in the database, so they hold across stateless or multi-process hosting, and can be disabled with `NEXORA_RATE_LIMIT_ENABLED=false` (tests do this).
- **Steam Web API key is optional.** Without it, Nexora shows installed Steam games, launching, and detected playtime. A key adds owned-but-not-installed Steam games and official Steam playtime (`playtime_forever`). The short 3-step guide lives in **Settings → Steam** and in a dismissible Dashboard card: get a key at `https://steamcommunity.com/dev/apikey` (domain `localhost`), find the SteamID64 in the Steam profile link or at `steamidfinder.com`, then paste and connect. The key is read-only, never asks for a Steam password, and is saved only in Windows Credential Manager (`com.quadton.nexora` / `steam-web-api`) after Steam accepts it — never in SQLite or logs. Wrong keys, malformed SteamID64 values, and private profiles get specific inline errors.
- **No Steam or store sign-in is faked.** Epic Games, GOG, Xbox, Ubisoft Connect, EA app, and Battle.net do not offer a public OAuth app registration for third-party library access, so they have no account login; their local installation detection stays available where implemented.

## Windows desktop build

See [BUILD-WINDOWS.md](BUILD-WINDOWS.md) for prerequisites, exact PowerShell commands (`npm run tauri dev`, `npm run tauri build`), runtime environment variables, and a manual QA checklist.

## Quick start (browser preview)

This browser-only mode is for UI review; it uses `DemoBridge` with clearly labeled sample data and is not the desktop data path.

Requirements: Node.js 22+ and npm. This runs the full interface with clearly labeled sample data stored only in `localStorage` under `nexora.preview.v2`. Nothing is uploaded and no game is launched.

```bash
cd apps/desktop
npm ci            # or npm install if no lockfile is present
npm run dev       # http://localhost:3000
```

The preview opens directly with sample data. Signing in is optional; cloud sync runs only in the desktop app.

## Run the Rust core tests

Requirements: Rust 1.85+ and a C compiler (for bundled SQLite).

```bash
cargo test -p nexora-core -- --test-threads=1
```

## Run the cloud API

Requirements: Python 3.12+ (PostgreSQL 15+ for non-test use).

```bash
python -m venv .venv
.venv/bin/pip install -r services/cloud/requirements-dev.txt

cd services/cloud
export NEXORA_DATABASE_URL=sqlite:///./nexora-cloud.db   # PostgreSQL in production
# NEXORA_JWT_SECRET is required: python -c "import secrets; print(secrets.token_urlsafe(48))"
export NEXORA_JWT_SECRET="$(python -c 'import secrets; print(secrets.token_urlsafe(48))')"
../../.venv/bin/alembic upgrade head
../../.venv/bin/uvicorn app.main:create_app --factory --reload --port 8000
```

Tests:

```bash
cd services/cloud
../../.venv/bin/python -m pytest -q
```

Configuration uses `NEXORA_`-prefixed environment variables. See `services/cloud/.env.example`. `NEXORA_DATABASE_URL` and `NEXORA_JWT_SECRET` have no built-in defaults. In production the API refuses to start when `NEXORA_JWT_SECRET` is missing, shorter than 32 characters, or still the development placeholder, or when `NEXORA_DATABASE_URL` is not PostgreSQL. For Vercel + Supabase deployment, see [Deploying the cloud API](docs/DEPLOY.md).

## Desktop client checks

```bash
cd apps/desktop
npx tsc --noEmit
npx vitest run
npx vite build
```

## Design system

- **Palette (60–30–10):** Obsidian `#141419` dominant, Royal Plum `#60466F` secondary, Acid Lime `#C5F36A` accent. Dark is the default; Nexora Daybreak is a complete light theme.
- **Type:** Sora (display), Manrope (body), Geist Mono (data), bundled locally through Fontsource.
- **Tokens:** CSS custom properties named `--nx-*`, set through CSSOM only — never by injecting stylesheet text.
- **Logo:** rebuilt from the supplied plum/acid-lime feather reference in `assets/branding/nexora-feather.svg`, with monochrome, on-light, on-dark, small-size, app-icon, and vector NEXORA wordmark variants. Regenerate exports with `node scripts/generate-brand-assets.mjs`; regenerate Tauri `.ico`/`.icns` icons with `npx tauri icon assets/branding/exports/nexora-icon-1024.png` from `apps/desktop`.
- **Artwork:** original procedural inline-SVG posters (`GameArtwork.tsx`), with no external image requests.

## Documentation

- [Architecture](docs/ARCHITECTURE.md) — modules, seams, local/cloud split, decisions
- [Database](docs/DATABASE.md) — local SQLite schema, cloud schema, ERD, sync fields
- [API](docs/API.md) — cloud endpoints and sync contract
- [Deploy](docs/DEPLOY.md) — Vercel serverless + Supabase Postgres steps and after-deploy checklist
- [Windows build](BUILD-WINDOWS.md) — Windows prerequisites, build/run commands, runtime behavior, QA checklist
- [Development](docs/DEVELOPMENT.md) — setup, native prerequisites, test commands, CI
- [Security](docs/SECURITY.md) — threat model, token handling, sandbox, reporting
- [Contributing](docs/CONTRIBUTING.md) — workflow and rules

## License

The intended license has **not been confirmed**. Workspace manifests currently carry the provisional identifier `Apache-2.0`, but no `LICENSE` file is included until the owner confirms the final license. Do not redistribute until that is settled.
