# Contributing to Quadton Nexora

## Ground rules

1. Do not present unfinished work as complete. Keep the README status table and docs in sync with code.
2. Do not add scraping, DRM bypass, fake ownership, or store checkout. Ownership verification must come from official APIs or explicit labeled assertions.
3. Never commit secrets, tokens, or `.env` files. Use `.env.example` for documentation.
4. Keep installations, executable paths, and launch profiles device-local. Never add them to sync payloads.
5. Do not weaken tests or assertions to make a change pass.

## Workflow

1. Branch from the main branch: `git switch -c feat/short-name`.
2. Make focused changes. Edit existing files before adding new ones.
3. Run the checks that cover your change:
   - Rust core: `cargo test -p nexora-core -- --test-threads=1`
   - Web client: `cd apps/desktop && npx tsc --noEmit && npx vitest run && npx vite build`
   - Cloud: `cd services/cloud && ../../.venv/bin/python -m pytest -q`
4. Update docs when interfaces, schema, env vars, or behavior change.
5. Open a pull request with: what changed, why, how it was tested, and known limits.

## Code style

- **Rust:** `cargo fmt`; clippy-clean where practical; deep modules with small interfaces; no business logic duplicated in the shell. Never hold the database lock while calling another service.
- **TypeScript/React:** strict mode; function components; no direct Tauri imports outside `bridge/tauriBridge.ts`; user-facing copy is short, active, and specific; accessibility is required (labels, focus visibility, keyboard paths, reduced motion).
- **Python:** type hints, Pydantic schemas at API boundaries, parameterized queries, Alembic migrations for every model change.
- **CSS:** design tokens (`--nx-*`) for color, spacing, radius, and motion; respect `prefers-reduced-motion`; avoid idle animations and heavy effects.

## Commit messages

Use imperative mood with a short scope, for example:

```
feat(library): add collection filtering
fix(cloud): reject installation fields in sync push
docs: record Tauri shell gap
```

## License

The final license has not been confirmed. Contributions are accepted only after the license is finalized and a `LICENSE` file is added by the owner.
