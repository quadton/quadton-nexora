# Development guide

## Prerequisites

| Tool | Version | Used for |
| --- | --- | --- |
| Rust | 1.85+ | `nexora-core` and the Tauri shell |
| Node.js / npm | 22+ | React client, tests, Vite build |
| Python | 3.12+ | FastAPI cloud service and tests |
| PostgreSQL | 15+ | Cloud production-like runs (tests use SQLite) |
| C compiler | any recent | bundled SQLite via `rusqlite` |

### Native Tauri prerequisites (not installed in the CI container used to build this snapshot)

- **Linux:** `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `pkg-config`, `libdbus-1-dev`; a keyring provider (Secret Service) for token storage.
- **Windows:** WebView2 runtime and the Rust MSVC toolchain.
- **macOS:** Xcode command line tools.

A native `cargo check -p nexora-desktop` in this Linux workspace stops at `glib-2.0.pc not found`. The Tauri shell is wired but must be compiled on a supported desktop OS; see [BUILD-WINDOWS.md](../BUILD-WINDOWS.md) for the Windows commands and QA checklist. Optional runtime overrides: `NEXORA_CLOUD_URL` (debug builds default to `http://127.0.0.1:8000`; plain HTTP is allowed only for loopback hosts `localhost`, `127.0.0.1`, and `::1`; release builds require an `https://` URL supplied at build time), `NEXORA_DATA_DIR` (SQLite location), and `RUST_LOG` (shell/monitor logs). See [DEPLOY.md](DEPLOY.md) for the deployed URL setup.

## Web client

```bash
cd apps/desktop
npm ci                  # use npm install if package-lock.json is absent
npm run dev             # Vite on http://localhost:3000
npm run typecheck       # tsc --noEmit
npm test                # vitest run
npm run build           # tsc --noEmit && vite build
```

When exposing the dev server through a tunnel or preview proxy, Vite 8 requires the proxy hostname in `__VITE_ADDITIONAL_SERVER_ALLOWED_HOSTS` (comma-separated). Do not use `allowedHosts: true` in committed config.

Browser preview uses `DemoBridge` (`localStorage` key `nexora.preview.v2`). Reset preview data from **Settings → Preview data → Reset preview**.

## Rust core

```bash
cargo test -p nexora-core -- --test-threads=1
cargo clippy -p nexora-core --all-targets -- -D warnings   # optional local check
```

SQLite tests use isolated temporary or in-memory databases. Tests avoid real platform credentials by using fixtures and adapter seams.

## Cloud service

```bash
python -m venv .venv
.venv/bin/pip install -r services/cloud/requirements-dev.txt

cd services/cloud
NEXORA_DATABASE_URL=sqlite:///./dev.db ../../.venv/bin/alembic upgrade head
../../.venv/bin/uvicorn app.main:create_app --factory --reload --port 8000

../../.venv/bin/python -m pytest -q
```

Environment variables use the `NEXORA_` prefix:

| Variable | Default | Notes |
| --- | --- | --- |
| `NEXORA_ENVIRONMENT` | `development` | `development`, `test`, or `production` |
| `NEXORA_DATABASE_URL` | `sqlite:///./nexora-cloud.db` | Must be PostgreSQL in production |
| `NEXORA_JWT_SECRET` | development placeholder | Must be ≥ 32 chars and replaced in production |
| `NEXORA_ACCESS_TOKEN_MINUTES` | `15` | 1–120 |
| `NEXORA_REFRESH_TOKEN_DAYS` | `30` | 1–180 |
| `NEXORA_CORS_ORIGINS` | empty | JSON list, e.g. `["https://app.example"]` |
| `NEXORA_API_PREFIX` | `/api/v1` | Router prefix |
| `NEXORA_MAX_SYNC_BATCH` | `100` | 1–500 |

See `services/cloud/.env.example`.

### Docker (provided, not verified in this workspace)

```bash
cp services/cloud/.env.example services/cloud/.env   # edit secrets
docker compose up --build
```

The API image runs Alembic before starting Uvicorn. PostgreSQL is exposed only to the compose network.

## Test layout

| Layer | Location | Command |
| --- | --- | --- |
| Rust unit/integration | `crates/nexora-core/src/**` (`#[cfg(test)]`) | `cargo test -p nexora-core -- --test-threads=1` |
| Frontend pure logic and bridge | `apps/desktop/src/{lib,bridge}/*.test.ts` | `npx vitest run` |
| Frontend components | `apps/desktop/src/components/*.test.tsx` | `npx vitest run` |
| Cloud API and migrations | `services/cloud/tests/` | `pytest -q` |
| CI | `.github/workflows/ci.yml` | — |

Frontend tests run in jsdom with a `ResizeObserver`, `matchMedia`, `scrollTo`, and dialog shim in `src/test/setup.ts`. Screenshots and browser logs are local verification only and are ignored by Git.

## Brand assets

```bash
node scripts/generate-brand-assets.mjs
npx tauri icon apps/desktop/src-tauri/icons/icon.png -o apps/desktop/src-tauri/icons
```

Keep only the icons under `apps/desktop/src-tauri/icons` (desktop PNGs, `icon.ico`, `icon.icns`); remove `android/`, `ios/`, and Store logos unless a mobile target is added.
