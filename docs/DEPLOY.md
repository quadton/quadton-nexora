# Deploying the cloud API (Vercel + Supabase Postgres)

The cloud API in `services/cloud` runs as a Vercel Python serverless function against a hosted PostgreSQL database (Supabase). Local `uvicorn` and the Dockerfile still work for development.

All values below are **placeholders**. Never commit real secrets, connection strings, or tokens to the repository, docs, logs, or issues.

## What the deployment relies on

- `services/cloud/main.py` defines the FastAPI instance `app` at the project root (the Root Directory `services/cloud`). Vercel's FastAPI preset finds it and serves the whole app as one function. Every request keeps its original path.
- `services/cloud/vercel.json` only sets the maximum duration for `main.py`. It must **not** contain a catch-all `rewrites` rule: a rewrite sends the path `/api/index` (the entry file path) to the app, so FastAPI matches no route and every path returns `404` with `{"detail":"Not Found"}`.
- `services/cloud/.python-version` selects Python 3.12.
- `services/cloud/requirements.txt` is installed by Vercel for the function.
- Production PostgreSQL uses SQLAlchemy `NullPool` with psycopg server-side prepared statements disabled, so no connection is held between serverless invocations and PgBouncer transaction pooling works. Point `NEXORA_DATABASE_URL` at the **pooled** connection string.
- Rate limiting and all other state live in PostgreSQL. Nothing is kept in process memory, and there is no in-process scheduler.
- Alembic migrations are **never** run at import time or on Vercel. You run them from your machine against the Supabase database before the first deploy and after each new migration.

## 1. Create the Supabase database

1. In Supabase, create a project (choose a region close to your Vercel region) and save the database password in a password manager.
2. Open **Project Settings → Database → Connection pooling** and copy two URLs:
   - **Transaction pooler** (port `6543`) — used by the Vercel function as `NEXORA_DATABASE_URL`.
   - **Session pooler** (port `5432`) or the direct connection — used once for `alembic upgrade head`, because migrations should not run through the transaction pooler.

   The URLs look like this (placeholders only):

   ```
   postgresql://postgres.<project-ref>:<DB-PASSWORD>@aws-0-<region>.pooler.supabase.com:6543/postgres?sslmode=require
   postgresql://postgres.<project-ref>:<DB-PASSWORD>@aws-0-<region>.pooler.supabase.com:5432/postgres?sslmode=require
   ```

   Nexora accepts `postgresql://`, `postgres://`, or `postgresql+psycopg://` and uses the psycopg driver either way. Never paste these URLs into a file that is committed.

## 2. Run the database migrations from your machine

Use the **session pooler** or direct URL for this step (it also works in CI with SQLite for tests).

```bash
cd services/cloud
python -m venv ../../.venv
../../.venv/bin/pip install -r requirements.txt

export NEXORA_DATABASE_URL='postgresql://postgres.<project-ref>:<DB-PASSWORD>@aws-0-<region>.pooler.supabase.com:5432/postgres?sslmode=require'
../../.venv/bin/alembic upgrade head
```

PowerShell equivalent:

```powershell
cd services\cloud
..\..\.venv\Scripts\pip install -r requirements.txt
$env:NEXORA_DATABASE_URL = "postgresql://postgres.<project-ref>:<DB-PASSWORD>@aws-0-<region>.pooler.supabase.com:5432/postgres?sslmode=require"
..\..\.venv\Scripts\alembic upgrade head
```

Migrations read only `NEXORA_DATABASE_URL`; they do not need `NEXORA_JWT_SECRET` and do not load the app. Tables created include `users`, `profiles` (with avatar/banner bytes), `devices`, `auth_sessions`, `sync_records`, `sync_counters`, `friendships`, `activity_events`, `catalog_games`, `community_packages`, `package_reviews`, `rate_limit_buckets`, and `rate_limit_hits`.

## 3. Create the Vercel project

1. Push the repository to GitHub (this repo).
2. In Vercel: **Add New → Project → Import Git Repository** and choose the Nexora repository.
3. Set **Root Directory** to `services/cloud` and **Framework Preset** to **FastAPI**. Leave the build/output commands empty. Vercel finds the `app` instance in `main.py` at the project root and sends every request to it with its original path. Do not add rewrites or an `api/` function file.
4. Under **Settings → Environment Variables** (Production, and Preview if you use it), add:

   | Variable | Value |
   | --- | --- |
   | `NEXORA_ENVIRONMENT` | `production` |
   | `NEXORA_DATABASE_URL` | Transaction pooler URL from step 1, e.g. `postgresql://postgres.<project-ref>:<DB-PASSWORD>@aws-0-<region>.pooler.supabase.com:6543/postgres?sslmode=require` |
   | `NEXORA_JWT_SECRET` | A fresh random value of at least 32 characters — see the command below |
   | `NEXORA_TRUST_PROXY_HEADERS` | `true` (Vercel terminates TLS and sets `X-Forwarded-For` / `X-Forwarded-Proto`; this enables per-client rate limits and HSTS behind the proxy) |
   | `NEXORA_CORS_ORIGINS` | `[]` (the desktop app is not a browser; if a browser client is ever added, list explicit origins such as `["https://app.example.com"]`. Wildcards such as `*` are rejected) |

   Generate the JWT secret once and store it only in Vercel's environment variables (and your password manager):

   ```bash
   python -c "import secrets; print(secrets.token_urlsafe(48))"
   ```

   Optional overrides (defaults are fine): `NEXORA_RATE_LIMIT_ENABLED=true`, the `NEXORA_RATE_LIMIT_*` values from `services/cloud/.env.example`, `NEXORA_MAX_AVATAR_BYTES=524288`, `NEXORA_MAX_BANNER_BYTES=1048576`.

5. Do not set `NEXORA_ENVIRONMENT` to `development` in Vercel. In production the app refuses to start if `NEXORA_JWT_SECRET` is missing, shorter than 32 characters, or still the development placeholder, or if `NEXORA_DATABASE_URL` is not PostgreSQL. Startup errors never print the secret or the URL.

## 4. Deploy

- From the Vercel dashboard, press **Deploy** (or push to the connected branch).
- Or from the command line with the Vercel CLI, from `services/cloud`:

  ```bash
  vercel --prod
  ```

After the deploy, note the project URL, for example `https://<your-project>.vercel.app`.

## 5. Point the desktop app at the deployed API

Release builds bake in the HTTPS API URL at build time. The URL must start with `https://`; a release build with no build-time URL has cloud features disabled with a clear message, and it never falls back to plain HTTP. Debug builds still default to `http://127.0.0.1:8000`, and the Rust client allows plain HTTP only for loopback hosts (`localhost`, `127.0.0.1`, `::1`).

In PowerShell, from `apps/desktop`:

```powershell
$env:NEXORA_CLOUD_URL = "https://<your-project>.vercel.app"
npm run tauri build
```

In GitHub Actions, the Windows build workflow bakes in the repository variable `NEXORA_CLOUD_URL` when you set it, and otherwise the live API `https://quadton-nexora-api.vercel.app`. Set the variable only when the build must use a different `https://` API URL. You can still override the URL at runtime with the `NEXORA_CLOUD_URL` environment variable (for example while testing):

```powershell
[Environment]::SetEnvironmentVariable("NEXORA_CLOUD_URL", "https://<your-project>.vercel.app", "User")
```

Local development against the local API does not need this: `uvicorn` on `http://127.0.0.1:8000` works with the debug default.

## 6. Verify the deploy (checklist)

Run these after the deploy. Use test accounts you do not mind keeping in the database.

1. **Health and headers**
   - `GET https://<your-project>.vercel.app/health` returns `200` with `{"status":"ok","version":"..."}`.
   - `GET https://<your-project>.vercel.app/api/v1/health` returns `200` with `{"status":"ok", ..., "database":"reachable"}`.
   - The response includes `x-content-type-options: nosniff`, `x-frame-options: DENY`, `referrer-policy: no-referrer`, and (over HTTPS) `strict-transport-security: max-age=31536000; includeSubDomains`.
   - In production, `/docs` and `/openapi.json` return `404`.
2. **Register** — `POST /api/v1/auth/register` with `{"email":"<test-email-1>","password":"<10+ char password with a letter and a digit>","displayName":"Test One","deviceName":"Checklist","platform":"windows"}` returns `201` with `accessToken` and `refreshToken`.
3. **Login** — `POST /api/v1/auth/login` with the same email and password returns `200`. A wrong password returns `401` with `"Invalid email or password"` and never repeats the password.
4. **Upload avatar** — `PUT /api/v1/me/profile/avatar` with `Authorization: Bearer <accessToken>`, `Content-Type: image/png`, and a small PNG body returns `200` with an `avatarUrl`. `GET https://<your-project>.vercel.app<avatarUrl>` returns the PNG bytes with `Content-Type: image/png` and `x-content-type-options: nosniff`. A GIF or a PNG over 512 KiB is refused with a clear message.
5. **Rate limit (429)** — send more than 10 bad `POST /api/v1/auth/login` requests for the same email or from the same IP within 15 minutes. The extra requests return `429` with a `Retry-After` header and `{"detail":"Too many requests. Try again in <n> seconds."}`. Counters live in PostgreSQL, so the limit also holds across serverless instances. Use a different test email or wait 15 minutes to continue.
6. **Friends** — register a second test account. From account 1, `POST /api/v1/friends/requests` with `{"addresseeId":"<account-2 user id>"}` returns `201`. From account 2, `POST /api/v1/friends/requests/<id>/accept` returns `200`. `GET /api/v1/friends` on both accounts lists the accepted friendship, and the other user's summary includes `avatarUrl` when that user has a picture.
7. **Desktop** — install or run the desktop build, open **Settings → Account**, sign in with a test account, and press **Sync now**. The top bar shows the sync result. Check that a profile picture picked in Settings appears after reopening the app (offline too) and after signing in on a second device.

## Rotating secrets and troubleshooting

- **Rotate `NEXORA_JWT_SECRET`** in Vercel and redeploy. All access tokens signed with the old secret stop working; users sign in again. Rate limit counters and data are unaffected.
- **Rotate the Supabase database password** in Supabase, then update `NEXORA_DATABASE_URL` in Vercel and redeploy.
- **Migrations** — after pulling new code with a new Alembic revision, re-run step 2 with the session pooler URL before deploying the new API version.
- **Every route returns `404` with `{"detail":"Not Found"}`** while the response has the Nexora security headers: the request reaches FastAPI with the wrong path. Check that `vercel.json` has no `rewrites` rule and that the project uses the **FastAPI** preset with `main.py` at the project root. The app must be served from `main.py` (`app = create_app()`), not from a rewritten file path.
- **`RuntimeError: NEXORA_JWT_SECRET ...`** at startup means the Vercel environment variable is missing, short, or still the development placeholder.
- **`RuntimeError: production must use PostgreSQL ...`** means `NEXORA_DATABASE_URL` is missing or still points at SQLite.
- If every client shares one login rate limit, check that `NEXORA_TRUST_PROXY_HEADERS=true` is set on Vercel; without it the API sees only the proxy address.
- Never put real secrets in this document, issues, or commits.
