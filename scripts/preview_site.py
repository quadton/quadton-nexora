#!/usr/bin/env python3
"""Preview the static website in site/ locally, with Vercel-like clean URLs.

Usage:
    python3 scripts/preview_site.py [--port 4173] [--host 0.0.0.0]

The site itself has no build step. This script only maps /terms -> terms.html,
serves 404.html with a 404 status, and adds the same security headers as
site/vercel.json so the local preview matches the deploy.
"""

from __future__ import annotations

import argparse
import http.server
import mimetypes
import os
import posixpath
import urllib.parse

SITE_DIR = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "site")

SECURITY_HEADERS = {
    "X-Content-Type-Options": "nosniff",
    "X-Frame-Options": "DENY",
    "Referrer-Policy": "strict-origin-when-cross-origin",
    "Permissions-Policy": "camera=(), microphone=(), geolocation=()",
    "Content-Security-Policy": (
        "default-src 'self'; img-src 'self'; style-src 'self'; script-src 'self'; "
        "font-src 'self'; connect-src 'self' https://api.github.com; base-uri 'self'; "
        "form-action 'none'; frame-ancestors 'none'"
    ),
}

mimetypes.add_type("image/svg+xml", ".svg")
mimetypes.add_type("font/woff2", ".woff2")


class SiteHandler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=SITE_DIR, **kwargs)

    def translate_path(self, path: str) -> str:
        parsed = urllib.parse.urlsplit(path)
        clean = posixpath.normpath(urllib.parse.unquote(parsed.path))
        parts = [part for part in clean.split("/") if part not in ("", ".", "..")]
        target = os.path.join(SITE_DIR, *parts)
        if os.path.isdir(target):
            index = os.path.join(target, "index.html")
            if os.path.isfile(index):
                return index
        if not os.path.splitext(target)[1] and os.path.isfile(target + ".html"):
            return target + ".html"
        return target

    def end_headers(self) -> None:
        for key, value in SECURITY_HEADERS.items():
            self.send_header(key, value)
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def send_error(self, code: int, message: str | None = None, explain: str | None = None) -> None:
        if code == 404:
            page = os.path.join(SITE_DIR, "404.html")
            if os.path.isfile(page):
                with open(page, "rb") as handle:
                    body = handle.read()
                self.send_response(404)
                self.send_header("Content-Type", "text/html; charset=utf-8")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                if self.command != "HEAD":
                    self.wfile.write(body)
                return
        super().send_error(code, message, explain)


def main() -> None:
    parser = argparse.ArgumentParser(description="Serve the Quadton Nexora static site locally.")
    parser.add_argument("--port", type=int, default=4173)
    parser.add_argument("--host", default="0.0.0.0")
    args = parser.parse_args()
    server = http.server.ThreadingHTTPServer((args.host, args.port), SiteHandler)
    print(f"Serving {SITE_DIR} at http://127.0.0.1:{args.port}/ (Ctrl+C to stop)")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print("\nStopped.")
    finally:
        server.server_close()


if __name__ == "__main__":
    main()
