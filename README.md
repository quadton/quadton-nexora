# Quadton Nexora

Nexora is a local-first, cross-platform desktop gaming platform. It unifies the games you already own across Steam, Epic Games, GOG, and manual entries into one private library. It tracks detected playtime, manages a personal backlog, visualizes statistics, supports validated CSS-variable themes and capability-gated WebAssembly widgets, and syncs supported library data through a FastAPI + PostgreSQL cloud service.

Nexora is **not** a storefront. It does not sell games, ship unauthorized copies, bypass DRM, scrape platforms to fake ownership, or replace the original launchers.

> **Status: engineering preview.** The Rust core, cloud API, and React client are implemented and covered by tests. The Tauri desktop shell and several integrations are not finished. Read [Current status and known gaps](#current-status-and-known-gaps) before evaluating or releasing.

---

## Repository layout

```
apps/desktop/          React 19 + TypeScript + Vite client, and the Tauri 2 shell in src-tauri/
crates/nexora-core/    Rust local-first engine: SQLite, adapters, launcher, playtime, sync, themes, Wasmtime extensions
services/cloud/        FastAPI + SQLAlchemy + Alembic + PostgreSQL cloud monolith
packages/themes/       Built-in theme manifests and JSON Schema
extensions/            Sample sandboxed extension (playtime-pulse)
assets/branding/       Vector feather logo variants, wordmarks, exported PNGs
scripts/               Brand asset generator
docs/                  Architecture, database, API, development, security, and contribution guides
```

## Current status and known gaps

### Implemented and verified in this workspace

| Area | What was verified | Evidence |
| --- | --- | --- |
| Rust core (`nexora-core`) | SQLite migrations, library and ownership separation, launcher command building, session tracker, playtime aggregation, sync outbox/conflict rules, theme validation, extension runtime limits | `cargo test -p nexora-core -- --test-threads=1` → **66 passed** |
| Cloud API (`services/cloud`) | Auth, device sessions, sync push/pull, social privacy, discovery, registry, migrations | `pytest -q` → **26 passed, 4 warnings** (SQLite test database) |
| Web client | All nine pages, auth, command palette, dialogs, theme switching, light/dark modes, responsive layout at 390 / 820 / 1440 px | `tsc --noEmit` clean; `vitest run` → **68 passed** in 9 files; `vite build` succeeds; browser pass in dark and light themes |
| Brand | Procedural feather SVG and icon set generated from one source | `assets/branding/`, `apps/desktop/public/branding/`, `apps/desktop/src-tauri/icons/` |
| Backend live process | Not verified. Only the test client against the test database ran. | — |

### Implemented but **not compiled or verified here**

- **Tauri 2 shell** (`apps/desktop/src-tauri`): `src/lib.rs` is still a placeholder `run()` with no IPC commands. The React client therefore runs through `DemoBridge` (localStorage preview data) in a browser. `TauriBridge` defines the 29 intended IPC command names, but no Rust command handlers exist yet. A native build needs GTK/WebKit/DBus development libraries (`glib-2.0.pc`, `webkit2gtk-4.1`, `libdbus-1-dev`) that are not installed in this environment, and package installation was not permitted.
- **Platform integrations**: Steam has real local manifest parsing and an official `IPlayerService/GetOwnedGames` client, and Epic/GOG have local detection adapters in `nexora-core`. These were exercised with fixtures only, never with real installed games or live platform accounts. Xbox, Ubisoft Connect, EA app, and Battle.net use an honest `UnavailableAdapter`.
- **Cloud runtime**: PostgreSQL 17 and the Docker images were not started here. The cloud test suite uses SQLite. Real JWT/refresh-token flows and sync between two devices were not exercised over a network.

### Not implemented

- Tauri IPC command handlers, Tauri configuration (`tauri.conf.json`), capabilities, background process monitor loop, and native installers/bundles.
- React + TypeScript UI-extension SDK package and shared API-contract package (`packages/extension-sdk`, `packages/contracts`). The extension runtime and a WAT sample extension exist in Rust.
- Compiled `extension.wasm` sample. The runtime accepts WAT/WebAssembly and the bundled `extensions/playtime-pulse/extension.wat` is validated by Rust tests.
- Community repository browsing, friend requests/accept in the client, real price history/regional pricing, object storage for artwork/backups, and achievement synchronization from platforms. These screens state their limits in the UI.
- Personal backlog goals and backup/restore UI (database backup exists in Rust core as `Database::backup_to`).
- Performance benchmarks on real Windows, Linux, and macOS machines. No performance claims are made.

## Quick start (browser preview)

Requirements: Node.js 22+ and npm. This runs the full interface with clearly labeled sample data stored only in `localStorage` under `nexora.preview.v2`. Nothing is uploaded and no game is launched.

```bash
cd apps/desktop
npm ci            # or npm install if no lockfile is present
npm run dev       # http://localhost:3000
```

Any valid email and a password of at least 8 characters opens the preview library.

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
../../.venv/bin/alembic upgrade head
../../.venv/bin/uvicorn app.main:app --reload --port 8000
```

Tests:

```bash
cd services/cloud
../../.venv/bin/python -m pytest -q
```

Configuration uses `NEXORA_`-prefixed environment variables. See `services/cloud/.env.example`. In production, `NEXORA_JWT_SECRET` must be replaced and `NEXORA_DATABASE_URL` must point to PostgreSQL.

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
- **Logo:** hand-built vector feather in `assets/branding/nexora-feather.svg`, with monochrome, on-light, on-dark, small-size, app-icon, and NEXORA wordmark variants. Regenerate exports with `node scripts/generate-brand-assets.mjs`.
- **Artwork:** original procedural inline-SVG posters (`GameArtwork.tsx`), with no external image requests.

## Documentation

- [Architecture](docs/ARCHITECTURE.md) — modules, seams, local/cloud split, decisions
- [Database](docs/DATABASE.md) — local SQLite schema, cloud schema, ERD, sync fields
- [API](docs/API.md) — cloud endpoints and sync contract
- [Development](docs/DEVELOPMENT.md) — setup, native prerequisites, test commands, CI
- [Security](docs/SECURITY.md) — threat model, token handling, sandbox, reporting
- [Contributing](docs/CONTRIBUTING.md) — workflow and rules

## License

The intended license has **not been confirmed**. Workspace manifests currently carry the provisional identifier `Apache-2.0`, but no `LICENSE` file is included until the owner confirms the final license. Do not redistribute until that is settled.
