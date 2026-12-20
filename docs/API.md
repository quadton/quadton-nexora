# Cloud API

Base URL: `/api/v1` (configurable with `NEXORA_API_PREFIX`). Interactive OpenAPI docs are enabled outside production at `/docs` and `/openapi.json`.

All authenticated endpoints require `Authorization: Bearer <access token>` (JWT, HS256, 15-minute default). Refresh tokens are opaque, rotated on every refresh, stored hashed server-side, and bound to a device session.

## Health

| Method | Path | Notes |
| --- | --- | --- |
| GET | `/health` | Process liveness, no database check |
| GET | `/api/v1/health` | Checks database connectivity |

## Authentication and devices

| Method | Path | Purpose |
| --- | --- | --- |
| POST | `/api/v1/auth/register` | Create account (`email`, `password` ≥ 10 chars, `displayName`, `deviceName`, `platform`) → user, device, access token, refresh token, expiry |
| POST | `/api/v1/auth/login` | Sign in (`email`, `password`, `deviceName`, `platform`) |
| POST | `/api/v1/auth/refresh` | Rotate refresh token; reuse of an old token revokes the session |
| POST | `/api/v1/auth/logout` | Revoke the current session |
| GET | `/api/v1/auth/me` | Current user |
| GET | `/api/v1/devices` | List the user's device sessions |
| DELETE | `/api/v1/devices/{device_id}` | Revoke a device session |

## Synchronization

| Method | Path | Purpose |
| --- | --- | --- |
| POST | `/api/v1/sync/push` | Submit up to `NEXORA_MAX_SYNC_BATCH` (default 100) mutations with `entityType`, `entityId`, `operation`, `baseVersion`, `payload` |
| GET | `/api/v1/sync/pull?cursor=<seq>&limit=<n>` | Incremental pull; returns records with `seq`, `version`, `deleted`, `payload`, plus `nextCursor` and `hasMore` |

Allowed entity types: `library_game`, `backlog`, `favorite`, `collection`, `profile_settings`.

Push responses report each item as applied, conflicted, or rejected. On version conflicts the server record wins ties by the deterministic last-writer-wins rule; clients reconcile with the returned record. The server increments a per-user sequence in `sync_counters` for each accepted change, so pull cursors never skip concurrent updates.

Installations, executable paths, and launch profiles are **not** valid sync entity types and are rejected.

## Social (optional, private by default)

| Method | Path | Purpose |
| --- | --- | --- |
| GET | `/api/v1/users/{user_id}/profile` | Public/friend profile, filtered by visibility and share flags. Includes `avatarUrl` and `bannerUrl` paths when images are set |
| PATCH | `/api/v1/me/profile` | Update display name, bio, avatar color, visibility, share flags |
| PUT | `/api/v1/me/profile/avatar` | Upload a profile picture as the raw body (`Content-Type: image/png`, `image/jpeg`, or `image/webp`); cap `NEXORA_MAX_AVATAR_BYTES` (default 512 KiB) |
| DELETE | `/api/v1/me/profile/avatar` | Remove the profile picture; `avatarColor` stays the fallback |
| PUT | `/api/v1/me/profile/banner` | Upload a banner the same way; cap `NEXORA_MAX_BANNER_BYTES` (default 1 MiB) |
| DELETE | `/api/v1/me/profile/banner` | Remove the banner |
| GET | `/api/v1/users/{user_id}/avatar` | Serve the uploaded profile picture bytes, or `404` when none is set |
| GET | `/api/v1/users/{user_id}/banner` | Serve the uploaded banner bytes, or `404` when none is set |
| POST | `/api/v1/friends/requests` | Send friend request |
| GET | `/api/v1/friends` | List friendships and pending requests |
| POST | `/api/v1/friends/requests/{friendship_id}/accept` | Accept request |
| DELETE | `/api/v1/friends/{friendship_id}` | Remove friend / cancel request |
| GET | `/api/v1/feed` | Activity feed limited to what friends share |

Default profile visibility is `friends`; playtime, achievements, activity, and collection sharing default to off.

Profile picture and banner bytes live on the `profiles` row (PostgreSQL `bytea`) and are capped in size. Only PNG, JPEG, and WebP are accepted; SVG and other formats are refused. The image is checked against its magic bytes, not only its declared type. Uploads and `avatarImage`/`bannerImage` in `profile_settings` sync records share the same validation. `avatarColor` remains the fallback when no picture is set. Image URLs are public and unauthenticated so clients can render them in an `<img>` tag; profile visibility still controls the text fields (bio, sharing flags). Image URLs are local API paths such as `/api/v1/users/{id}/avatar?v=<unix>`.

The `profile_settings` sync payload may include `avatarImage` and `bannerImage` as PNG/JPEG/WebP base64 data URLs (or `null` to remove). Omitting a key keeps the current image. An applied record also updates the profile row so the avatar/banner endpoints serve the same image.

## Discovery and catalog

| Method | Path | Purpose |
| --- | --- | --- |
| GET | `/api/v1/discovery/games` | Catalog list (not a storefront; no checkout) |
| GET | `/api/v1/discovery/games/{game_id}` | Catalog game |
| GET | `/api/v1/discovery/recommendations` | Simple catalog recommendations |
| POST | `/api/v1/admin/catalog` | Admin: add catalog entry |
| DELETE | `/api/v1/admin/catalog/{game_id}` | Admin: remove catalog entry |

## Community repository metadata

| Method | Path | Purpose |
| --- | --- | --- |
| POST | `/api/v1/registry/packages` | Publish package metadata |
| GET | `/api/v1/registry/packages` | List packages (filterable) |
| GET | `/api/v1/registry/packages/{package_id}` | Package details |
| POST | `/api/v1/registry/packages/{package_id}/reviews` | Add rating/review |
| GET | `/api/v1/registry/packages/{package_id}/reviews` | List reviews |
| POST | `/api/v1/admin/packages/{package_id}/moderation` | Admin: moderation decision |

Repository packages are metadata. The client does not browse or install from the repository yet; the desktop extension page works with locally installed manifests.

## Rate limits

All limits are stored in the database (`rate_limit_buckets`, `rate_limit_hits`) as a sliding-window log, so they hold across several stateless API processes. No counters live in process memory. When a limit is reached the API returns `429 Too Many Requests` with a `Retry-After` header (seconds) and this body:

```json
{ "detail": "Too many requests. Try again in 42 seconds." }
```

| Route group | Key | Default limit | Settings |
| --- | --- | --- | --- |
| `POST /auth/login` | client IP **and** SHA-256 of the email | 10 per 15 minutes each | `NEXORA_RATE_LIMIT_LOGIN_ATTEMPTS`, `NEXORA_RATE_LIMIT_LOGIN_WINDOW_SECONDS` |
| `POST /auth/register` | client IP **and** SHA-256 of the email | 10 per 15 minutes each | `NEXORA_RATE_LIMIT_REGISTER_ATTEMPTS`, `NEXORA_RATE_LIMIT_REGISTER_WINDOW_SECONDS` |
| `POST /auth/refresh` | client IP | 30 per minute | `NEXORA_RATE_LIMIT_REFRESH_ATTEMPTS`, `NEXORA_RATE_LIMIT_REFRESH_WINDOW_SECONDS` |
| Sync, social, devices, profile, registry writes, admin | signed-in user id | 120 per minute | `NEXORA_RATE_LIMIT_API_REQUESTS`, `NEXORA_RATE_LIMIT_API_WINDOW_SECONDS` |
| Public discovery and registry reads | client IP | 120 per minute | same API settings |

Email addresses are hashed before they are used as a bucket key. The client IP is `request.client.host`; set `NEXORA_TRUST_PROXY_HEADERS=true` only when a trusted reverse proxy overwrites `X-Forwarded-For`. Set `NEXORA_RATE_LIMIT_ENABLED=false` (or `rate_limit_enabled=False` in tests) to turn limiting off. The limiter lives in `app/ratelimit.py`.

## Error format and limits

- Validation errors use `422` with `detail` items of `{loc, msg, type}` only; rejected input values (such as passwords) are never echoed. Auth failures `401`; forbidden `403`; missing resources `404`; too many requests `429`; image too large `413`; unsupported image type `415`; conflicts are reported inside sync responses. Unhandled errors return `500` with `{"detail":"Internal server error"}`.
- Request bodies are validated by Pydantic schemas. Sync payload size, batch size, field lengths, URL schemes, and ownership boundaries are enforced server-side.
- Every response includes `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, and `Referrer-Policy: no-referrer`; HTTPS requests also get `Strict-Transport-Security`. CORS headers are sent only for origins listed in `NEXORA_CORS_ORIGINS` (empty by default; wildcards are rejected). `Retry-After` is exposed to browser clients.
- HTTPS is mandatory outside loopback development (`CloudContext` in Rust enforces this; in deployment the API sits behind the host's TLS, for example Vercel). See [DEPLOY.md](DEPLOY.md).
- Do not send passwords or tokens in URLs or logs.
