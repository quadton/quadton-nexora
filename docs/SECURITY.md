# Security and reliability

## Principles

- Local-first data stays useful during cloud outages. Authentication is required to use Nexora, but the cached account and library remain readable offline.
- The client never handles plaintext passwords beyond the sign-in request. Passwords are hashed with Argon2id on the server.
- Access and refresh tokens are stored through the operating system credential store (`keyring`; per-OS features in `nexora-core`). Linux uses the native Secret Service backend; availability depends on a running keyring provider. SQLite never stores tokens.
- No shell execution. Direct executables are started with `Command::new(program).args(args).current_dir(...)`. Launch arguments are limits-checked (≤ 64 args, ≤ 2048 bytes each, no NUL). Platform launch URIs are restricted to `steam:`, `com.epicgames.cloud:`, and `goggalaxy:` schemes by core validation.
- No scraping, DRM bypass, or credential collection for other platforms. Steam is the only platform with an official ownership verification path in this build, using a user-supplied Web API key for that call only.
- Tauri IPC is intended to be an explicit allow-list of commands through `TauriBridge`. No arbitrary command, filesystem, or network command should be exposed to the webview. **The shell that enforces this is not implemented yet.**

## Cloud protections

- HTTPS is required by the Rust `CloudContext`, except `http://localhost` and `127.0.0.1` for development.
- Inputs are validated with Pydantic schemas; SQL is parameterized through SQLAlchemy.
- Authorization is account-scoped on every protected route. Friendship and profile visibility rules decide what friends can read.
- Refresh tokens are opaque, stored only as SHA-256 hashes, rotated on refresh, and revoked together with their device session.
- Sync accepts only the allowed entity types and rejects installation paths, executable locations, and unknown fields outside the contract. Records are versioned; conflicts resolve deterministically and are returned to the client.
- Production refuses to start with the development JWT secret and refuses SQLite as the database.
- CORS is disabled unless explicit origins are configured; allowed methods and headers are a narrow list.

## Theme and extension sandbox

- Theme manifests are capped at 32 KiB and at most 80 tokens named `--nx-*`. Values containing `url(`, `expression(`, `@import`, `javascript:`, `behavior:`, `-moz-binding`, backslash, `<`, `>`, `;`, `{`, or `}` are rejected in Rust and mirrored in TypeScript. Tokens are applied through CSSOM `style.setProperty`, never by inserting CSS text.
- Extensions run in Wasmtime with **no WASI**. Only four host functions can be linked: `nexora_library_count`, `nexora_stats_playtime_seconds`, `nexora_emit`, and `nexora_log`. Each call checks the stored permission grant.
- Fuel and memory limits come from the manifest and are enforced per run. Permission revocation applies to the next run without reinstalling; extension updates reset grants.
- Network, filesystem, and game-event permissions are declared in the UI but have no host import in this build, so granting them cannot expose data.
- The extension repository and install-from-network flow are not implemented. Do not describe the sample extension as a marketplace.

## Reporting and known risks

- Native Tauri shell, packaging, updater, and code signing are not implemented. Do not ship a desktop build until those are complete and reviewed.
- Cloud live deployment with PostgreSQL and TLS was not exercised here. Validate migrations, cookie-free token storage, and reverse-proxy headers before production use.
- Object storage for future artwork/backups has no design or encryption at rest yet; add it with per-user access control and short-lived signed URLs.
- Local SQLite is not encrypted. If local database confidentiality is required, use OS full-disk encryption or add SQLCipher with an OS-keyring-held key.

Report vulnerabilities privately to the project owner. Do not include secrets, tokens, or personal data in public issues.
