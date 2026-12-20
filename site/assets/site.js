/* Loads the latest GitHub release for the download section.
   If the GitHub API is rate-limited or fails, the static fallback links
   (which point to the latest release page) stay in place. No trackers. */
(function () {
  "use strict";

  var API_URL = "https://api.github.com/repos/quadton/quadton-nexora/releases";
  var RELEASES_URL = "https://github.com/quadton/quadton-nexora/releases";
  var LATEST_RELEASE_URL = RELEASES_URL + "/latest";

  var exeLink = document.getElementById("download-exe");
  if (!exeLink) return;

  var msiLink = document.getElementById("download-msi");
  var checksumLink = document.getElementById("checksum-link");
  var notesLink = document.getElementById("notes-link");
  var tagEl = document.getElementById("release-tag");
  var dateEl = document.getElementById("release-date");
  var statusEl = document.getElementById("release-status");
  var exeMeta = document.getElementById("exe-meta");
  var msiMeta = document.getElementById("msi-meta");

  function formatBytes(bytes) {
    if (typeof bytes !== "number" || !isFinite(bytes) || bytes <= 0) return "";
    var mb = bytes / (1024 * 1024);
    if (mb >= 1) return mb.toFixed(1) + " MB";
    return Math.max(1, Math.round(bytes / 1024)) + " KB";
  }

  function formatDate(iso) {
    if (!iso) return "";
    var date = new Date(iso);
    if (isNaN(date.getTime())) return "";
    try {
      return new Intl.DateTimeFormat("en", { year: "numeric", month: "short", day: "numeric" }).format(date);
    } catch (error) {
      return date.toISOString().slice(0, 10);
    }
  }

  function setFallback(message) {
    tagEl.textContent = "Latest release";
    dateEl.textContent = "";
    statusEl.textContent = message;
    statusEl.classList.add("is-fallback");
  }

  function pickAsset(assets, predicate) {
    for (var i = 0; i < assets.length; i += 1) {
      if (predicate(assets[i])) return assets[i];
    }
    return null;
  }

  function applyRelease(release) {
    var tag = release.tag_name || "";
    var assets = Array.isArray(release.assets) ? release.assets : [];

    var exe = pickAsset(assets, function (asset) {
      var name = (asset.name || "").toLowerCase();
      return name.endsWith(".exe") && name.indexOf("setup") !== -1;
    }) || pickAsset(assets, function (asset) {
      return (asset.name || "").toLowerCase().endsWith(".exe");
    });

    var msi = pickAsset(assets, function (asset) {
      return (asset.name || "").toLowerCase().endsWith(".msi");
    });

    var sums = pickAsset(assets, function (asset) {
      return (asset.name || "").toLowerCase() === "sha256sums.txt";
    });

    if (tag) {
      tagEl.textContent = tag;
      tagEl.title = release.name || tag;
    }

    var released = formatDate(release.published_at || release.created_at);
    dateEl.textContent = released ? "Published " + released : "";

    if (exe && exe.browser_download_url) {
      exeLink.href = exe.browser_download_url;
      exeLink.textContent = "Download setup .exe";
      exeLink.setAttribute("download", "");
      var exeSize = formatBytes(exe.size);
      exeMeta.textContent = exe.name + (exeSize ? " · " + exeSize : "");
    } else {
      exeLink.href = release.html_url || LATEST_RELEASE_URL;
      exeMeta.textContent = "No .exe asset is attached to " + (tag || "this release") + ". Open the release page instead.";
    }

    if (msi && msi.browser_download_url) {
      msiLink.href = msi.browser_download_url;
      msiLink.textContent = "Download .msi installer";
      msiLink.setAttribute("download", "");
      var msiSize = formatBytes(msi.size);
      msiMeta.textContent = msi.name + (msiSize ? " · " + msiSize : "");
    } else {
      msiLink.href = release.html_url || LATEST_RELEASE_URL;
      msiMeta.textContent = "No .msi asset is attached to " + (tag || "this release") + ". Open the release page instead.";
    }

    if (sums && sums.browser_download_url) {
      checksumLink.href = sums.browser_download_url;
    }

    if (release.html_url) {
      notesLink.href = release.html_url;
    }

    statusEl.classList.remove("is-fallback");
    statusEl.textContent = "Showing the latest release from GitHub" + (tag ? " (" + tag + ")." : ".") + " File sizes come from the release assets.";
  }

  var controller = typeof AbortController === "function" ? new AbortController() : null;
  var timer = controller ? window.setTimeout(function () { controller.abort(); }, 8000) : null;

  fetch(API_URL, {
    headers: { Accept: "application/vnd.github+json" },
    signal: controller ? controller.signal : undefined
  })
    .then(function (response) {
      if (!response.ok) throw new Error("GitHub API returned " + response.status);
      return response.json();
    })
    .then(function (releases) {
      if (!Array.isArray(releases)) throw new Error("Unexpected release data");
      for (var i = 0; i < releases.length; i += 1) {
        if (releases[i] && !releases[i].draft) {
          applyRelease(releases[i]);
          return;
        }
      }
      throw new Error("No published release found");
    })
    .catch(function () {
      setFallback("Live release details are not available right now. The buttons above open the latest release page on GitHub, where you can download the installers, SHA256SUMS.txt and read the release notes.");
    })
    .finally(function () {
      if (timer) window.clearTimeout(timer);
    });
})();
