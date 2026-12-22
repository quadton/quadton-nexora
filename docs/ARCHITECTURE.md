# Architecture

## System shape

```
┌──────────────────────────── Desktop ────────────────────────────┐
│  React 19 + TypeScript + Vite (apps/desktop/src)                │
│  Pages ──► AppContext ──► NexoraBridge seam                     │
│                           ├── DemoBridge  (browser preview)     │
│                           └── TauriBridge (explicit invoke)     │
│                                   │                             │
│  Tauri 2 shell (apps/desktop/src-tauri)                         │
│   30 IPC commands · process monitor · keyring token/key vault   │
│                                   │                             │
│  nexora-core (crates/nexora-core)                               │
│   db · library · backlog · launcher · playtime · monitor        │
│   adapters · sync · auth · http · themes · extensions           │
│   preferences · secrets · token_store                           │
└───────────────────────────────┬─────────────────────────────────┘
                                │ HTTPS + JWT (only when signed in)
┌───────────────────────────────▼─────────────────────────────────┐
│  FastAPI modular monolith (services/cloud)                      │
│  auth · devices · sync · social · discovery · registry          │
│  PostgreSQL via SQLAlchemy 2 + Alembic                          │
└─────────────────────────────────────────────────────────────────┘
```

## Key seams and decisions

### `NexoraBridge` (frontend)

All UI code depends on one `NexoraBridge` interface (`apps/desktop/src/bridge/contract.ts`). `TauriBridge` calls an explicit allow-list of 30 Tauri commands through `invoke` (29 original commands plus `get_active_session` for monitor change detection). `DemoBridge` implements the same interface over `localStorage` for browser previews and component tests. The runtime selects the bridge in `bridge/index.ts`: Tauri when `window.__TAURI_INTERNALS__` exists, otherwise the clearly labeled preview bridge. Components never import `@tauri-apps/api` directly. Error messages are normalized by `cleanError`.

The shell (`apps/desktop/src-tauri/src/lib.rs`) manages the `NexoraCore`, the `SessionTracker`, a process-monitor worker thread that wakes on launch and scans only while a game is watched, the cloud/sync context, and the keychain-backed Steam credential vault. `get_bootstrap` builds the full `AppSnapshot` shape expected by the client, with empty friends/activity/achievements and no bundled catalog or sample games. Startup SQLite path is `%APPDATA%\com.quadton.nexora\nexora.sqlite3` on Windows (override with `NEXORA_DATA_DIR`).

### Deep Rust modules

`nexora-core` is one crate with independent modules:

- **`db`** — one SQLite handle behind a mutex, embedded migrations, backup, integrity check, settings, account cache, activity log. Never holds the DB lock while calling another service method.
- **`library`** — unified identity, separate facts for verified ownership, detected installations, and metadata. Matching is by platform identity first, then normalized title. Manual games are explicitly unverified.
- **`adapters`** — capability matrix per platform. Steam: local manifest parsing (`appmanifest_*.acf`, `libraryfolders.vdf`) plus official `IPlayerService/GetOwnedGames`. Epic, GOG, EA app, Ubisoft Connect, Battle.net, Rockstar Games Launcher, Amazon Games, itch.io, and Xbox app / Microsoft Store: versioned local-install adapters (local folders, manifests/config/state files) with launch and detected playtime only. Manual entry uses `UnavailableAdapter::manual()`.
- **`launcher`** — chooses installation and profile, validates arguments, starts platform URIs through the OS handler or direct executables via `Command::new(...).args(...)` with **no shell**, so shell syntax is never interpreted.
- **`playtime` + `monitor`** — `SessionTracker` polls watched games only while work is pending (no idle polling), supports one active session per game, and credits completed sessions. Process-derived time is labeled **detected playtime**.
- **`sync`** — transactional outbox with one pending mutation per entity, per-entity base versions, deterministic last-writer-wins (server wins ties), exponential backoff, and incremental pull by per-user sequence cursor. Only `library_game`, `backlog`, `favorite`, `collection`, and `profile_settings` may sync. Installation paths, executables, and launch profiles never sync.
- **`auth` / `http` / `token_store`** — Argon2id is used server-side; the client stores JWTs and rotating opaque refresh tokens only in the OS credential store (keyring) and keeps access tokens out of SQLite. `CloudContext` refreshes tokens in one place and reads the public discovery catalog without tokens. `http::ReqwestHttp` refuses plain HTTP except loopback (`localhost` / `127.0.0.1` / `::1`) for local cloud development and never follows redirects. The cloud URL resolves in this order: runtime `NEXORA_CLOUD_URL`, the `https://` URL baked in at build time for release builds (`NEXORA_CLOUD_URL` at build time), then the loopback development default in debug builds.
- **`preferences`** — profile settings (single row, synced through the outbox as `profile_settings`), including validated profile picture and banner bytes (stored locally, sent as data URLs in the sync record), dashboard layout, appearance, featured game, wishlist, and cached cloud catalog. `adopt_account_name` seeds the profile display name from the signed-in account only while the profile is untouched.
- **`secrets`** — OS keychain-backed Steam Web API credential vault (`steam-web-api` entry) over the same keyring service as cloud tokens. Credentials are validated and saved only after a successful official API check; they never enter SQLite or sync.
- **`themes`** — JSON manifests validated in Rust and mirrored in TypeScript. Tokens must be `--nx-*` CSS custom properties and cannot contain URLs, scripts, braces, semicolons, backslashes, or `@import`.
- **`extensions`** — Wasmtime 34 with no WASI. Host imports are explicit and capability-gated: `nexora_library_count`, `nexora_stats_playtime_seconds`, `nexora_emit`, `nexora_log`. Fuel and memory limits apply per run. Permissions are re-checked on every run, so revocation takes effect immediately; updates reset grants.

### Cloud modular monolith

One FastAPI app with six routers mounted under `/api/v1`. PostgreSQL tables are separate from local SQLite tables. Sync writes bump a per-user `sync_counters` sequence; `sync_records` is keyed by `(user_id, seq)` so a pull cursor never misses a concurrent update. `POST /sync/push` rejects entities outside the allowed sync contract. Refresh tokens are opaque, stored hashed (SHA-256), rotated on refresh, and bound to revocable device sessions.

### Frontend structure

- `state/AppContext.tsx` owns bootstrapping, bridge access, hash routing, toasts, action wrapper `run`, theme application, shortcuts, and `data-color-mode` / `data-density` attributes.
- `pages/` holds Dashboard, Library, Backlog, Insights, Discover, Themes, Extensions, Friends, Settings.
- `lib/` holds pure logic: formatting, playtime aggregation (mirrors Rust definitions), deterministic local recommendations, theme validation, fixed-row virtualization.
- Library grid is virtualized with overscan; only the visible window is rendered. Theme changes apply via CSSOM custom properties.

## Design decisions worth knowing

1. **Local SQLite is authoritative.** The cloud is a synchronization and optional social/discovery service, not a dependency for reading your cached library.
2. **Ownership, installation, and metadata are separate facts.** Stopping play never marks a game completed. Adding a manual game never grants verified ownership.
3. **Tauri IPC is narrow.** Only 30 named commands are exposed; there is no generic "run command", filesystem, or HTTP command. The capability file grants only `core:default` to the `main` window, and the CSP restricts scripts to self and connections to Tauri IPC.
4. **No scraping.** Missing platform APIs are documented as unavailable instead of replaced with fragile HTML scraping.
5. **Recommendations run locally** in preview. The server exposes deterministic catalog sorting and a simple recommendation endpoint; no playtime or library payload leaves the device for ranking.
6. **The dashboard editorial cover stays dark in both themes** so artwork and white copy keep contrast; the rest of the interface follows the active theme.
7. **Themes and extensions are different categories**: themes are declarative JSON tokens; UI/core extensions are WebAssembly modules with manifests; platform integrations are Rust adapters.
8. **No microservices and no object storage yet.** Artwork uses local/procedural assets; backups and object storage are listed as remaining work.
