# Security and reliability

## Principles

- Local-first data stays useful during cloud outages. Cloud sign-in is optional; the app opens with a local profile and the local library works offline and without an account.
- The client never handles plaintext passwords beyond the sign-in request. Passwords are hashed with Argon2id on the server.
- Access and refresh tokens are stored through the operating system credential store (`keyring`; per-OS features in `nexora-core`). Linux uses the native Secret Service backend; availability depends on a running keyring provider. SQLite never stores tokens.
- No shell execution. Direct executables are started with `Command::new(program).args(args).current_dir(...)`. Launch arguments are limits-checked (≤ 64 args, ≤ 2048 bytes each, no NUL). Platform launch URIs are restricted to `steam:`, `com.epicgames.launcher:`, `goggalaxy:`, `uplay:`, and `battlenet:` schemes by core validation.
- No scraping, DRM bypass, or credential collection for other platforms. Steam is the only platform with an official ownership verification path in this build, using an optional user-supplied Web API key for owned games and playtime. Installed Steam, Epic Games, GOG, EA app, Ubisoft Connect, Battle.net, Rockstar Games Launcher, Amazon Games, itch.io, and Xbox app / Microsoft Store titles are found from local files without any key. New stores only scan standard install folders, launcher manifests/config files, or local state files; they never ask for a store password or account. No store login is simulated.
- Tauri IPC is an explicit allow-list of 33 commands through `TauriBridge` and `tauri::generate_handler!`. No arbitrary command, filesystem, or network command is exposed to the webview. The `main` window receives only `core:default`, and the production CSP restricts scripts to self and connections to Tauri IPC. **The shell has not yet been compiled or tested on Windows.**
- Profile pictures and banners are picked with a normal file input in **Settings → Account**. The webview center-crops and resizes them (avatar 256×256, banner 1024×512) and encodes WebP/JPEG before any bytes reach the core. Files must be PNG, JPEG, or WebP; the client rejects other types and files over 10 MB before reading them. Rust validates the decoded data URL again: allowed MIME type, size cap (512 KiB avatar, 1 MiB banner), base64 shape, and magic bytes that match the declared type. No SVG is accepted. Pictures are stored in local SQLite, work offline, and sync inside the `profile_settings` record; a malformed remote image is ignored with a warning rather than blocking sync.
- Steam Web API keys are optional and supplied by the user for the official `GetOwnedGames` endpoint. In the desktop shell, the key is saved in Windows Credential Manager (`com.quadton.nexora` / `steam-web-api`) only after a successful API check. It is read-only, never written to SQLite, logs, sync payloads, or activity events, and no Steam password is ever requested.

## Cloud protections

- HTTPS is required by the Rust `CloudContext`. Plain HTTP is allowed only for loopback hosts (`localhost`, `127.0.0.1`, `::1`) in development. Release builds use an `https://` API URL supplied at build time (`NEXORA_CLOUD_URL`); a runtime `NEXORA_CLOUD_URL` can override it.
- Inputs are validated with Pydantic schemas; SQL is parameterized through SQLAlchemy.
- Authorization is account-scoped on every protected route. Friendship and profile visibility rules decide what friends can read.
- Refresh tokens are opaque, stored only as SHA-256 hashes, rotated on refresh, and revoked together with their device session.
- Sync accepts only the allowed entity types and rejects installation paths, executable locations, and unknown fields outside the contract. Records are versioned; conflicts resolve deterministically and are returned to the client.
- `NEXORA_DATABASE_URL` and `NEXORA_JWT_SECRET` are read only from the environment (or a local `.env`); neither has a built-in default, and both are excluded from `Settings` repr output. Startup fails in production when the JWT secret is missing, shorter than 32 characters, or still the development placeholder, or when the database URL is not PostgreSQL. Startup errors name the variable only and never repeat its value.
- Error responses never echo request input: `422` validation errors keep `loc`, `msg`, and `type` only (so a rejected password is not returned), and unhandled exceptions return `{"detail":"Internal server error"}` while logging only the method, path, and exception class. A logging filter on the cloud loggers redacts the JWT secret, the database password, URL credentials, and bearer tokens.
- CORS is disabled unless explicit origins are configured via `NEXORA_CORS_ORIGINS`. Wildcards, paths, and credentials in origins are rejected when settings load. Allowed methods and headers are a narrow list, `Retry-After` is exposed, and credentials are not allowed.
- Every API response carries `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, and `Referrer-Policy: no-referrer`. `Strict-Transport-Security: max-age=31536000; includeSubDomains` is added only on HTTPS requests (direct TLS, or `X-Forwarded-Proto: https` when `NEXORA_TRUST_PROXY_HEADERS=true` or in production).
- Interactive API docs (`/docs`, `/openapi.json`) are disabled in production.
- Serverless hosting uses SQLAlchemy `NullPool` and disables psycopg server-side prepared statements, so no pooled connection is held between invocations and PgBouncer transaction pooling works. Alembic migrations run from the command line only, never at app import time.
- Rate limiting is stored in the database (`rate_limit_buckets`, `rate_limit_hits`), never in process memory, so it also holds for stateless or multi-process hosting. Login and register allow 10 attempts per 15 minutes per IP and per hashed email; refresh allows 30 per minute per IP; authenticated sync/social routes allow 120 per minute per user; public discovery allows 120 per minute per IP. Over-limit requests get `429` with `Retry-After` and a clear message. Email keys are SHA-256 hashed; `X-Forwarded-For` is trusted only when `NEXORA_TRUST_PROXY_HEADERS=true` is set behind a trusted proxy. The limiter can be disabled with `NEXORA_RATE_LIMIT_ENABLED=false` (tests use this).
- Uploaded profile images are capped in size (512 KiB avatar, 1 MiB banner), checked against their magic bytes, and limited to PNG, JPEG, and WebP. They are stored on the `profiles` row and served from public `/api/v1/users/{id}/avatar` and `/banner` URLs with `X-Content-Type-Options: nosniff`; profile visibility still governs bio and sharing flags. `avatarColor` remains the fallback.

## Theme and extension sandbox

- Theme manifests are capped at 32 KiB and at most 80 tokens named `--nx-*`. Values containing `url(`, `expression(`, `@import`, `javascript:`, `behavior:`, `-moz-binding`, backslash, `<`, `>`, `;`, `{`, or `}` are rejected in Rust and mirrored in TypeScript. Tokens are applied through CSSOM `style.setProperty`, never by inserting CSS text.
- Extensions run in Wasmtime with **no WASI**. Only four host functions can be linked: `nexora_library_count`, `nexora_stats_playtime_seconds`, `nexora_emit`, and `nexora_log`. Each call checks the stored permission grant.
- Fuel and memory limits come from the manifest and are enforced per run. Permission revocation applies to the next run without reinstalling; extension updates reset grants.
- Network, filesystem, and game-event permissions are declared in the UI but have no host import in this build, so granting them cannot expose data.
- The extension repository and install-from-network flow are not implemented. Do not describe the sample extension as a marketplace.

## Reporting and known risks

- Native packaging output, code signing, and auto-updater are not configured or verified. The Tauri shell source and configs exist, but no Windows build was produced in this workspace; build and test on Windows before shipping.
- Cloud live deployment with PostgreSQL and TLS was not exercised here. The Vercel serverless entry (`main.py` at the project root for the FastAPI preset, plus `vercel.json` with no path rewrites, since a catch-all rewrite changes the path FastAPI sees and makes every route return 404) and Supabase steps in [DEPLOY.md](DEPLOY.md) are prepared; validate migrations, the after-deploy checklist, and reverse-proxy headers against the live project before production use.
- Object storage for future artwork/backups has no design or encryption at rest yet; add it with per-user access control and short-lived signed URLs.
- Local SQLite is not encrypted. If local database confidentiality is required, use OS full-disk encryption or add SQLCipher with an OS-keyring-held key.

Report vulnerabilities privately to the project owner. Do not include secrets, tokens, or personal data in public issues.
