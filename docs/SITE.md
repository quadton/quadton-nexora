# Quadton Nexora website (`site/`)

The official website is a pure static site in `site/`. It has no build step, no external fonts or scripts, no trackers, and no environment variables or secrets. It is separate from the desktop app and the cloud API, and changes in `site/` do not affect either.

## Files

```
site/
  index.html                         Landing page: hero, download, features, release note, footer
  terms.html                         Terms of Service (served at /terms)
  privacy.html                       Privacy Policy (served at /privacy)
  404.html                           Not-found page
  favicon.svg                        Copied from apps/desktop/public/favicon.svg
  robots.txt
  vercel.json                        cleanUrls plus static security headers (CSP, nosniff, frame deny)
  assets/
    site.css                         Styles, light and dark via prefers-color-scheme
    site.js                          Reads the latest release from the GitHub API for the download section
    og-image.png                     Open Graph image (1200x630)
    branding/                        Copied from apps/desktop/public/branding
    fonts/                           Self-hosted Sora, Manrope and Geist Mono (SIL OFL, license files included)
```

The branding files and fonts are copied into `site/assets/`, so the site does not depend on `apps/desktop` at runtime. The Open Graph image was made from the same feather, wordmark and fonts.

## Preview locally

No dependencies are needed. From the repository root:

```bash
python3 scripts/preview_site.py
```

Open `http://127.0.0.1:4173/`. The script serves `site/`, maps `/terms` and `/privacy` to the `.html` files (like Vercel's `cleanUrls`), serves `404.html` for unknown paths, and sends the same security headers as `site/vercel.json`. Any plain static file server also works for `/index.html`, `/terms.html` and `/privacy.html`.

## How the download section works

`site/assets/site.js` requests `https://api.github.com/repos/quadton/quadton-nexora/releases`, takes the newest non-draft release, and fills in the version tag, publish date, installer file names and sizes, the `.exe` and `.msi` direct links, the `SHA256SUMS.txt` link and the release notes link. If the request fails, times out or is rate-limited, the static fallback links stay in place and point to `https://github.com/quadton/quadton-nexora/releases/latest`.

## Deploy on Vercel

1. In Vercel: **Add New → Project → Import Git Repository** and choose `quadton/quadton-nexora`.
2. Set **Root Directory** to `site`.
3. Set **Framework Preset** to **Other**. Leave the build command and output directory empty: the site is served as static files from `site/` as-is.
4. Do not add environment variables. None are used.
5. Deploy, then check `/`, `/terms`, `/privacy` and a missing path (should return `404.html` with status 404).

`site/vercel.json` enables clean URLs (`/terms` serves `terms.html`) and adds `X-Content-Type-Options`, `X-Frame-Options`, `Referrer-Policy`, `Permissions-Policy` and a Content-Security-Policy that allows scripts, styles, fonts and images only from the site itself, and `fetch` only to the site and `https://api.github.com`.

### Open Graph image URL

The `og:image` tags use the relative path `/assets/og-image.png` because no production domain is set yet. After the site has a stable domain, change the six `og:image` (and `twitter:image`) tags to the full `https://<domain>/assets/og-image.png` URL so social previews work on every crawler.

## Content rules

- Do not add invented features, user numbers, reviews, testimonials or roadmap promises.
- Keep the feature list tied to what the app really does: no-key first launch with local install detection for Steam, Epic Games, GOG, EA app, Ubisoft Connect, Battle.net, Rockstar Games Launcher, Amazon Games, itch.io, and Xbox app / Microsoft Store, detected playtime, launch through the owning store, optional Steam Web API key in Settings → Steam, optional profile, optional account with cloud sync, friends and opt-in sharing, offline use, Discover (catalog supplied by the online service when reachable; Nexora never sells games) and the command palette.
- Only the public contact routes are listed on the site: GitHub issues and Discord (`Genesis26.`, username `genesispcbuilder26`). Do not add a personal email address.

## Legal draft note

`terms.html` and `privacy.html` are plain-language drafts written for the 1.0 release, not legal advice. Review them as the service changes, especially these points:

- **Terms:** the warranty and liability wording, and the "no account required / account security" wording, should fit the owner's jurisdiction and plans (for example, whether cloud accounts will stay free).
- **Privacy:** confirm the storage locations named (Vercel for the API, Supabase for PostgreSQL), the statement that passwords are stored as one-way hashes, the data already stored for domain hosting (the owner is responsible for the Supabase and Vercel accounts), the deletion process (GitHub issue or Discord message only, no email published), and whether account deletion should also mention backups or retention periods.
- **Age and regional rules:** no minimum-age or regional clauses are included yet. Add them if the site or cloud service is offered widely.
