"use strict";

/**
 * Live status check for the Quadton Nexora online services.
 *
 * Each request runs three checks in parallel, with a 5 second timeout per
 * check. The result is kept in memory for 30 seconds so repeated refreshes
 * do not hammer the upstream services.
 *
 * Response shape:
 *   {
 *     checkedAt: "2026-12-21T00:31:12.000Z",
 *     overall: "up" | "degraded" | "down",
 *     checks: [
 *       { name, status: "up" | "slow" | "down", httpCode, durationMs, detail }
 *     ]
 *   }
 *
 * A check is "slow" when it works but took longer than 3 seconds.
 */

const CHECK_TIMEOUT_MS = 5000;
const SLOW_MS = 3000;
const CACHE_TTL_MS = 30000;

const CLOUD_SYNC_URL = "https://quadton-nexora-api.vercel.app/api/v1/health";
const WEBSITE_URL = "https://quadton-nexora-site.vercel.app/";
const RELEASES_LATEST_URL =
  "https://api.github.com/repos/quadton/quadton-nexora/releases/latest";
const RELEASES_LIST_URL =
  "https://api.github.com/repos/quadton/quadton-nexora/releases?per_page=3";

const GITHUB_HEADERS = {
  Accept: "application/vnd.github+json",
  "User-Agent": "quadton-nexora-status",
  "X-GitHub-Api-Version": "2022-11-28"
};

let cache = null; // { payload, storedAt }
let inFlight = null;

async function request(url, headers) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), CHECK_TIMEOUT_MS);
  const started = Date.now();
  try {
    const response = await fetch(url, {
      headers,
      redirect: "follow",
      signal: controller.signal
    });
    const text = await response.text();
    return {
      statusCode: response.status,
      text,
      durationMs: Date.now() - started
    };
  } catch (error) {
    return { statusCode: 0, text: "", durationMs: Date.now() - started };
  } finally {
    clearTimeout(timer);
  }
}

function parseJson(text) {
  try {
    return JSON.parse(text);
  } catch (error) {
    return null;
  }
}

function rate(ok, durationMs) {
  if (!ok) return "down";
  return durationMs > SLOW_MS ? "slow" : "up";
}

function formatBytes(bytes) {
  if (typeof bytes !== "number" || !isFinite(bytes) || bytes <= 0) return "";
  const mb = bytes / (1024 * 1024);
  if (mb >= 1) return mb.toFixed(1) + " MB";
  return Math.max(1, Math.round(bytes / 1024)) + " KB";
}

// 1. Cloud sync: up when the health reply is 200 and the database is reachable.
async function checkCloudSync() {
  const res = await request(CLOUD_SYNC_URL, { Accept: "application/json" });
  const data = res.statusCode === 200 ? parseJson(res.text) : null;
  const ok = Boolean(data && data.database === "reachable");
  const status = rate(ok, res.durationMs);

  let detail;
  if (status === "up") {
    detail = "Online. Your library and play time can sync between your PCs.";
  } else if (status === "slow") {
    detail = "Online, but it answered slowly. Syncing may take a little longer.";
  } else {
    detail =
      "Cloud sync did not answer. Your library, play time and game launching still work on this PC.";
  }

  return {
    name: "Cloud sync",
    status,
    httpCode: res.statusCode,
    durationMs: res.durationMs,
    detail
  };
}

// 2. Website: up on HTTP 200.
async function checkWebsite() {
  const res = await request(WEBSITE_URL, { Accept: "text/html" });
  const ok = res.statusCode === 200;
  const status = rate(ok, res.durationMs);

  let detail;
  if (status === "up") {
    detail = "Online. The website loads normally.";
  } else if (status === "slow") {
    detail = "Online, but it answered slowly. Pages may take a little longer to open.";
  } else {
    detail = "The website did not answer right now.";
  }

  return {
    name: "Website",
    status,
    httpCode: res.statusCode,
    durationMs: res.durationMs,
    detail
  };
}

// 3. Downloads: up on HTTP 200 when the release has at least one .exe asset.
async function checkDownloads() {
  let res = await request(RELEASES_LATEST_URL, GITHUB_HEADERS);
  let release = res.statusCode === 200 ? parseJson(res.text) : null;
  let httpCode = res.statusCode;
  let durationMs = res.durationMs;

  // GitHub's "latest" route skips pre-releases. Nexora is in alpha, so the
  // latest release is a pre-release and "latest" answers 404. Fall back to
  // the most recent published (not draft) release in the releases list.
  if (!release) {
    const listRes = await request(RELEASES_LIST_URL, GITHUB_HEADERS);
    httpCode = listRes.statusCode;
    durationMs += listRes.durationMs;
    const list = listRes.statusCode === 200 ? parseJson(listRes.text) : null;
    if (Array.isArray(list)) {
      release = list.find((item) => item && !item.draft) || null;
    }
  }

  const assets =
    release && Array.isArray(release.assets) ? release.assets : [];
  const exeAssets = assets.filter(
    (asset) =>
      asset &&
      typeof asset.name === "string" &&
      asset.name.toLowerCase().endsWith(".exe")
  );
  const ok = httpCode === 200 && Boolean(release) && exeAssets.length > 0;
  const status = rate(ok, durationMs);

  let detail;
  if (ok) {
    const tag = release.tag_name || "latest";
    const names = exeAssets
      .map((asset) => {
        const size = formatBytes(asset.size);
        return asset.name + (size ? " (" + size + ")" : "");
      })
      .join(", ");
    detail =
      "Latest release " +
      tag +
      ": " +
      names +
      (status === "slow" ? ". The answer was slow." : ".");
  } else if (release) {
    detail = "The latest release has no Windows installer attached yet.";
  } else {
    detail =
      "The download check did not answer right now. The releases page on GitHub still works.";
  }

  return {
    name: "Downloads",
    status,
    httpCode,
    durationMs,
    detail,
    release: release
      ? {
          tag: release.tag_name || "",
          assets: assets.map((asset) => ({
            name: asset.name,
            size: typeof asset.size === "number" ? asset.size : null
          }))
        }
      : null
  };
}

async function runChecks() {
  const checks = await Promise.all([
    checkCloudSync(),
    checkWebsite(),
    checkDownloads()
  ]);

  let overall = "up";
  for (const check of checks) {
    if (check.status === "down") {
      overall = "down";
      break;
    }
    if (check.status === "slow") overall = "degraded";
  }

  return { checkedAt: new Date().toISOString(), overall, checks };
}

async function getStatus() {
  if (cache && Date.now() - cache.storedAt < CACHE_TTL_MS) {
    return cache.payload;
  }
  if (!inFlight) {
    inFlight = runChecks()
      .then((payload) => {
        cache = { payload, storedAt: Date.now() };
        return payload;
      })
      .finally(() => {
        inFlight = null;
      });
  }
  return inFlight;
}

module.exports = async function handler(req, res) {
  res.setHeader("Cache-Control", "no-store, max-age=0");

  if (req.method && req.method !== "GET" && req.method !== "HEAD") {
    res.statusCode = 405;
    res.setHeader("Allow", "GET, HEAD");
    res.setHeader("Content-Type", "application/json; charset=utf-8");
    res.end(JSON.stringify({ error: "method_not_allowed" }));
    return;
  }

  try {
    const payload = await getStatus();
    res.statusCode = 200;
    res.setHeader("Content-Type", "application/json; charset=utf-8");
    res.end(
      req.method === "HEAD" ? undefined : JSON.stringify(payload)
    );
  } catch (error) {
    res.statusCode = 500;
    res.setHeader("Content-Type", "application/json; charset=utf-8");
    res.end(JSON.stringify({ error: "status_check_failed" }));
  }
};
