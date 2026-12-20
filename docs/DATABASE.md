# Database design

Nexora has two separate databases with different jobs. Local SQLite is the source of truth for a device; PostgreSQL stores account-level and optional cloud data.

## Local SQLite (`crates/nexora-core/migrations/0001_initial.sql` and later migrations)

Opened by `Database::open(data_dir/nexora.sqlite3)`. Foreign keys are on, WAL journaling is used for file databases, and migrations are tracked in `schema_migrations`.

### Entity relationship overview

```
games 1───* game_identities *───1 platform_accounts
  │              │
  │              └──1 ownerships (verified ownership; per platform account/identity)
  ├──* installations ──* launch_profiles
  ├──* favorites
  ├──* game_tags *──1 tags
  ├──* collection_items *──1 collections
  ├──? backlog_entries 1──* backlog_history
  ├──* play_sessions ──> playtime_daily (aggregates)
  ├──* achievements *──* user_achievements
  └──? wishlist (keyed by game_id)

sync_queue (transactional outbox)      sync_state (pull cursor, last sync)
themes                                 extensions 1──* extension_permissions
profile_settings (single row, id = 1)  activity_events
settings                               account_cache (single row, id = 1)
```

### Table groups

| Group | Tables | Notes |
| --- | --- | --- |
| Identity | `games`, `game_identities` | Canonical title, normalized sort title, metadata, unique platform identity `(platform, platform_game_id)` |
| Ownership | `platform_accounts`, `ownerships` | Only official API or explicit labeled verification writes here |
| Installations | `installations`, `launch_profiles` | **Device-local only**; paths and profiles are never enqueued for sync |
| Organization | `collections`, `collection_items`, `tags`, `game_tags`, `favorites` | Collections and favorites sync; tags are local |
| Play activity | `play_sessions`, `playtime_daily`, `platform_playtime` | One active session per game; completed sessions drive detected totals. `platform_playtime` (migration 2) stores official API playtime (e.g. Steam `playtime_forever`) separately and is never added to detected playtime |
| Backlog | `backlog_entries`, `backlog_history` | Statuses: `want_to_play`, `playing`, `paused`, `completed`, `abandoned`, `hundred_percent`. History records transitions |
| Achievements | `achievements`, `user_achievements` | Schema present; platform sync is not implemented |
| Wishlist | `wishlist` | Target price, currency, notes, release notification flag, HTTPS store link. Persisted locally by the desktop shell through `PreferencesService`; device-local and not in the cloud sync contract |
| Sync | `sync_queue`, `sync_state` | Outbox with one pending row per `(entity_type, entity_id)`, base version, attempts, last error |
| Community | `themes`, `extensions`, `extension_permissions` | Validated manifests, per-capability grants and revocations |
| Account cache | `account_cache`, `profile_settings`, `settings` | Profile visibility defaults to `friends`; all share flags default to off. Migration 3 adds `avatar_image`, `avatar_mime`, `banner_image`, `banner_mime` to `profile_settings`; bytes stay local-first and sync as data URLs in the `profile_settings` record |
| Audit | `activity_events` | Local activity log; never contains credentials |

### Sync vs local-only

- **Synchronized:** `library_game` (title/metadata), `backlog`, `favorite`, `collection`, `profile_settings`.
- **Never synchronized:** `installations`, `launch_profiles`, executable paths, device-local filesystem data, tokens (kept in OS keyring).

### Migrations and safety

- `Database::migrate` applies each embedded migration once inside a transaction.
- `Database::backup_to` uses SQLite's online backup API.
- `Database::integrity_check` runs `PRAGMA integrity_check`.
- Tests cover migration idempotency, sync conflict rules, locking behavior, and recovery of interrupted sessions.

## Cloud PostgreSQL (`services/cloud/app/models.py`)

Managed with SQLAlchemy 2 and Alembic (`alembic upgrade head`). Tests run on SQLite for speed; production requires PostgreSQL (`NEXORA_DATABASE_URL=postgresql+psycopg://...`; `postgres://` and `postgresql://` URLs are normalized to the psycopg driver). PostgreSQL engines use `NullPool` with server-side prepared statements disabled, so serverless functions (Vercel) can use a Supabase/PgBouncer pooled URL and hold no connection between invocations. `_database_url` reads `NEXORA_DATABASE_URL` directly, so migrations run from the CLI without loading app settings. Production startup fails if the URL is not PostgreSQL. See [DEPLOY.md](DEPLOY.md).

```
users 1───1 profiles
  │
  ├──* auth_sessions *───1 devices          (refresh-token families, rotation, revocation)
  ├──* sync_records                          PK (user_id, seq), version per entity
  ├──* sync_counters                         per-user monotonic sequence
  ├──* friendships (requester / addressee)
  └──* activity_events

catalog_games                                editorial discovery catalog
community_packages 1──* package_reviews      themes/extensions registry metadata
```

| Table | Purpose |
| --- | --- |
| `users` | Account identity, Argon2id password hash, status |
| `profiles` | Bio, avatar color (fallback), visibility, share flags, uploaded avatar and banner bytes (`LargeBinary`/`bytea`) with content type and update time. Migration `0002_profile_images` |
| `devices` | Named devices per user; used by `/devices` management |
| `auth_sessions` | Hashed opaque refresh tokens, expiry, revocation, rotation |
| `sync_counters` | One sequence row per user; source of `seq` values |
| `sync_records` | `(user_id, seq)` → entity type/id, version, deleted flag, JSON payload |
| `friendships` | Friend requests and accepted relationships |
| `activity_events` | Optional shared activity, filtered by privacy flags |
| `catalog_games` | Discovery metadata; no storefront checkout |
| `community_packages` | Repository entries with kind, version, author, permissions, status |
| `package_reviews` | Ratings and reviews for community packages |
| `rate_limit_buckets` | One lock row per rate limit key; serializes checks across API processes |
| `rate_limit_hits` | Sliding-window hit log `(bucket, created_at)` used for counts and `Retry-After` |

The cloud never accepts installation paths, executable locations, tokens, or device secrets in sync payloads; the sync router validates entity types and strips/handles records according to the sync contract.
