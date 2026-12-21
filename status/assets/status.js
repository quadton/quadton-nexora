/* Status page logic. Fetches the live result from /api/status and renders it.
   No trackers, no history, no storage. The page only shows the result of the
   check that just ran. */
(function () {
  "use strict";

  var STATUS_URL = "/api/status";
  var REQUEST_TIMEOUT_MS = 12000;

  var OVERALL = {
    loading: {
      title: "Checking the services now…",
      sub: "This only takes a few seconds."
    },
    up: {
      title: "All services are working",
      sub: "Everything checked is online right now."
    },
    degraded: {
      title: "Some services have problems",
      sub: "At least one service is slow right now. It still works, but it may take longer."
    },
    down: {
      title: "Something is down",
      sub: "At least one service did not answer. Local features still work without internet."
    },
    error: {
      title: "We could not check the services right now",
      sub: "This does not always mean Nexora is down. Try again in a moment."
    }
  };

  var STATE_LABELS = {
    up: "Working",
    slow: "Slow",
    down: "Down",
    unknown: "Could not check"
  };

  var FALLBACK_CHECKS = [
    { name: "Cloud sync", status: "unknown" },
    { name: "Website", status: "unknown" },
    { name: "Downloads", status: "unknown" }
  ];

  var overallEl = document.getElementById("overall");
  var overallTitle = document.getElementById("overall-title");
  var overallSub = document.getElementById("overall-sub");
  var checkedAtEl = document.getElementById("checked-at");
  var listEl = document.getElementById("check-list");
  var refreshBtn = document.getElementById("refresh");
  var refreshLabel = document.getElementById("refresh-label");
  var errorNote = document.getElementById("error-note");

  var loading = false;

  function formatDuration(ms) {
    if (typeof ms !== "number" || !isFinite(ms) || ms < 0) return "—";
    var seconds = ms / 1000;
    if (seconds >= 10) return seconds.toFixed(1) + " s";
    return seconds.toFixed(2) + " s";
  }

  function formatLocalTime(iso) {
    var date = new Date(iso);
    if (isNaN(date.getTime())) return "";
    try {
      return date.toLocaleTimeString("en-GB", {
        hour: "2-digit",
        minute: "2-digit",
        second: "2-digit"
      });
    } catch (error) {
      return date.toTimeString().slice(0, 8);
    }
  }

  function setOverall(state, copy) {
    overallEl.setAttribute("data-state", state);
    overallTitle.textContent = copy.title;
    overallSub.textContent = copy.sub;
  }

  function setButton(busy) {
    // Use aria-disabled instead of disabled so keyboard focus stays on the
    // button while a check runs. load() ignores clicks while loading.
    refreshBtn.setAttribute("aria-disabled", busy ? "true" : "false");
    refreshBtn.classList.toggle("is-busy", busy);
    refreshBtn.setAttribute("aria-busy", busy ? "true" : "false");
    refreshLabel.textContent = busy ? "Checking…" : "Check again";
  }

  function setCheckedAt(text) {
    checkedAtEl.textContent = text;
  }

  function showErrorNote(show) {
    if (show) {
      errorNote.removeAttribute("hidden");
    } else {
      errorNote.setAttribute("hidden", "");
    }
  }

  function buildRow(check, isLoading) {
    var status = isLoading ? "loading" : check.status || "unknown";
    if (!STATE_LABELS[status] && status !== "loading") status = "unknown";

    var li = document.createElement("li");
    li.className = "check-row";
    li.setAttribute("data-check", "");
    li.setAttribute("data-status", status);

    var dot = document.createElement("span");
    dot.className = "check-dot";
    dot.setAttribute("aria-hidden", "true");

    var body = document.createElement("div");
    body.className = "check-body";

    var head = document.createElement("div");
    head.className = "check-head";

    var name = document.createElement("h3");
    name.className = "check-name";
    name.textContent = check.name || "Service";

    var state = document.createElement("span");
    state.className = "check-state";
    state.textContent = isLoading ? "Checking" : STATE_LABELS[status];

    head.appendChild(name);
    head.appendChild(state);

    var detail = document.createElement("p");
    detail.className = "check-detail";
    if (isLoading) {
      detail.textContent = "Waiting for the check result.";
    } else if (status === "unknown") {
      detail.textContent =
        "This check did not finish. Try again in a moment.";
    } else {
      detail.textContent = check.detail || "";
    }

    body.appendChild(head);
    body.appendChild(detail);

    var time = document.createElement("span");
    time.className = "check-time";
    if (isLoading) {
      time.textContent = "…";
    } else if (status === "unknown") {
      time.textContent = "—";
    } else {
      time.textContent = formatDuration(check.durationMs);
    }

    li.appendChild(dot);
    li.appendChild(body);
    li.appendChild(time);
    return li;
  }

  function renderChecks(checks, isLoading) {
    var steamRow = listEl.querySelector("li:not([data-check])");
    var old = listEl.querySelectorAll("li[data-check]");
    for (var i = 0; i < old.length; i += 1) {
      old[i].remove();
    }

    var fragment = document.createDocumentFragment();
    var items = checks && checks.length ? checks : FALLBACK_CHECKS;
    for (var j = 0; j < items.length; j += 1) {
      fragment.appendChild(buildRow(items[j], isLoading));
    }
    listEl.insertBefore(fragment, steamRow);
    listEl.setAttribute("aria-busy", isLoading ? "true" : "false");
  }

  function deriveOverall(checks) {
    var hasSlow = false;
    for (var i = 0; i < checks.length; i += 1) {
      var status = checks[i] && checks[i].status;
      if (status === "down") return "down";
      if (status === "slow") hasSlow = true;
    }
    return hasSlow ? "degraded" : "up";
  }

  function load() {
    if (loading) return;
    loading = true;

    setOverall("loading", OVERALL.loading);
    setButton(true);
    setCheckedAt("Last check: waiting for the result.");
    showErrorNote(false);
    renderChecks(null, true);

    var controller =
      typeof AbortController === "function" ? new AbortController() : null;
    var timer = controller
      ? window.setTimeout(function () {
          controller.abort();
        }, REQUEST_TIMEOUT_MS)
      : null;

    fetch(STATUS_URL, {
      headers: { Accept: "application/json" },
      cache: "no-store",
      signal: controller ? controller.signal : undefined
    })
      .then(function (response) {
        if (!response.ok) throw new Error("Status check returned " + response.status);
        return response.json();
      })
      .then(function (data) {
        if (!data || !Array.isArray(data.checks) || data.checks.length === 0) {
          throw new Error("Unexpected status data");
        }

        var overall =
          data.overall === "up" ||
          data.overall === "degraded" ||
          data.overall === "down"
            ? data.overall
            : deriveOverall(data.checks);

        setOverall(overall, OVERALL[overall]);
        renderChecks(data.checks, false);

        var time = formatLocalTime(data.checkedAt);
        setCheckedAt(
          time
            ? "Last check: " + time + " (your local time)."
            : "Last check: just now."
        );
      })
      .catch(function () {
        setOverall("error", OVERALL.error);
        renderChecks(FALLBACK_CHECKS, false);
        setCheckedAt("Last check: not available.");
        showErrorNote(true);
      })
      .finally(function () {
        if (timer) window.clearTimeout(timer);
        loading = false;
        setButton(false);
      });
  }

  refreshBtn.addEventListener("click", load);
  load();
})();
