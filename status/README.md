# Nexora Status

A small, honest status page for the Quadton Nexora online services. It shows live check results only, with the time of the last check. No uptime numbers, no history, no analytics, no external fonts or CDN calls. It uses the same font stack as the site with the system fallback.

## Files

- `index.html` — the page.
- `assets/status.css`, `assets/status.js` — styles and page logic.
- `assets/branding/` — copies of the Nexora logo and wordmark from `site/`.
- `api/status.js` — the Vercel Node function that runs the checks.
- `vercel.json` — security headers and function settings.

## Preview locally

From the repo root:

```sh
npx serve status
```

This serves the static files only. The `/api/status` function does **not** run under `npx serve`, so the page shows its plain error state ("We could not check the services right now") and the Steam sign-in row. That is expected.

To run the function locally too, use the Vercel CLI from this folder:

```sh
cd status
npx vercel dev
```

## How the function works

`api/status.js` runs three checks in parallel on each request, each with a 5 second timeout:

1. **Cloud sync** — `GET https://quadton-nexora-api.vercel.app/api/v1/health`. Up when the reply is 200 and the JSON has `"database": "reachable"`.
2. **Website** — `GET https://quadton-nexora-site.vercel.app/`. Up on 200.
3. **Downloads** — `GET https://api.github.com/repos/quadton/quadton-nexora/releases/latest`. Up on 200 with at least one `.exe` asset. GitHub's `latest` route skips pre-releases, and Nexora is in alpha, so when `latest` gives no release the function falls back to the most recent non-draft release in `releases?per_page=3`. The reply includes the tag and the asset names and sizes.

A check is `up` when it works, `slow` when it works but took more than 3 seconds, and `down` otherwise. The result is kept in memory for 30 seconds, so refreshing does not hammer the upstream services. Each response sends `Cache-Control: no-store`.

The reply looks like this:

```json
{
  "checkedAt": "2026-12-21T00:31:12.000Z",
  "overall": "up",
  "checks": [
    { "name": "Cloud sync", "status": "up", "httpCode": 200, "durationMs": 210, "detail": "..." },
    { "name": "Website", "status": "up", "httpCode": 200, "durationMs": 270, "detail": "..." },
    { "name": "Downloads", "status": "up", "httpCode": 200, "durationMs": 410, "detail": "...", "release": { "tag": "...", "assets": [] } }
  ]
}
```

`overall` is `up` when every check is up or slow, `degraded` when any check is slow, and `down` when any check is down.

Steam sign-in is a static row in `index.html`. It is not checked, because it connects directly from the user's PC to Steam's own servers.

## Deploy (Vercel)

- Project root directory: `status`
- Framework preset: Other
- Build command: none
- Output directory: `.` (default)
- No environment variables are needed
- `api/status.js` is detected as a Node function automatically. Node 20 or newer is recommended for built-in `fetch`.
