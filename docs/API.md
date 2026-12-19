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
| GET | `/api/v1/users/{user_id}/profile` | Public/friend profile, filtered by visibility and share flags |
| PATCH | `/api/v1/me/profile` | Update display name, bio, avatar color, visibility, share flags |
| POST | `/api/v1/friends/requests` | Send friend request |
| GET | `/api/v1/friends` | List friendships and pending requests |
| POST | `/api/v1/friends/requests/{friendship_id}/accept` | Accept request |
| DELETE | `/api/v1/friends/{friendship_id}` | Remove friend / cancel request |
| GET | `/api/v1/feed` | Activity feed limited to what friends share |

Default profile visibility is `friends`; playtime, achievements, activity, and collection sharing default to off.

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

## Error format and limits

- Validation errors use `422`; auth failures `401`; forbidden `403`; missing resources `404`; conflicts are reported inside sync responses.
- Request bodies are validated by Pydantic schemas. Sync payload size, batch size, field lengths, URL schemes, and ownership boundaries are enforced server-side.
- HTTPS is mandatory outside localhost development (`NEXORA_DATABASE_URL`-style config validation lives in the Rust `CloudContext`; the API itself should sit behind TLS in deployment).
- Do not send passwords or tokens in URLs or logs.
