import { CircleAlert, CircleCheck, LoaderCircle, LogIn, RefreshCw, ShieldCheck, Unplug } from "lucide-react";
import { useState } from "react";
import { formatRelative } from "../lib/format";
import { useApp, useSnapshot } from "../state/AppContext";

const STEAM_WARNINGS_KEY = "nexora.steam-warnings.v1";

function errorText(error: unknown, fallback: string): string {
  return error instanceof Error && error.message ? error.message : fallback;
}

function readSavedWarnings(accountId: string | null | undefined): string[] {
  try {
    const raw = localStorage.getItem(STEAM_WARNINGS_KEY);
    if (!raw) return [];
    const saved = JSON.parse(raw) as { accountId?: string; warnings?: unknown };
    if (saved.accountId !== accountId || !Array.isArray(saved.warnings)) return [];
    return saved.warnings.filter((item): item is string => typeof item === "string" && item.trim().length > 0);
  } catch {
    return [];
  }
}

function saveWarnings(accountId: string, warnings: string[]): void {
  try {
    if (warnings.length === 0) {
      localStorage.removeItem(STEAM_WARNINGS_KEY);
    } else {
      localStorage.setItem(STEAM_WARNINGS_KEY, JSON.stringify({ accountId, warnings }));
    }
  } catch {
    // Warnings still stay visible for this session when storage is unavailable.
  }
}

/**
 * "Connect Steam" card: opens the separate Steam sign-in window, reads owned games once, and
 * saves them to the local library. Refresh and Disconnect are the only other actions.
 */
export function SteamConnectCard() {
  const snapshot = useSnapshot();
  const { bridge, refresh, toast } = useApp();
  const [busy, setBusy] = useState<"connect" | "refresh" | "disconnect" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const account =
    snapshot.platformAccounts.find((item) => item.platform === "steam" && item.connectionState === "connected") ?? null;
  const [warnings, setWarnings] = useState<string[]>(() => readSavedWarnings(account?.externalAccountId));

  const connect = async () => {
    if (busy) return;
    setBusy("connect");
    setError(null);
    try {
      const report = await bridge.connectSteamWeb();
      const reportWarnings = report.warnings ?? [];
      setWarnings(reportWarnings);
      saveWarnings(report.accountId, reportWarnings);
      await refresh();
      toast(
        `Steam connected as ${report.displayName}. ${report.ownedGames} owned ${report.ownedGames === 1 ? "game" : "games"} saved to your library.`,
        "success",
      );
    } catch (caught) {
      setError(errorText(caught, "Steam sign-in did not finish. Try again."));
      // An expired or closed sign-in can change the stored connection state.
      try {
        await refresh();
      } catch {
        // Keep the current snapshot when refresh also fails.
      }
    } finally {
      setBusy(null);
    }
  };

  const refreshLibrary = async () => {
    if (busy) return;
    setBusy("refresh");
    setError(null);
    try {
      const report = await bridge.refreshSteamWeb();
      const reportWarnings = report.warnings ?? [];
      setWarnings(reportWarnings);
      saveWarnings(report.accountId, reportWarnings);
      await refresh();
      toast(
        `Steam library refreshed: ${report.ownedGames} owned ${report.ownedGames === 1 ? "game" : "games"} in your library.`,
        "success",
      );
    } catch (caught) {
      setError(errorText(caught, "Steam could not be refreshed. Try again."));
      try {
        await refresh();
      } catch {
        // Keep the current snapshot when refresh also fails.
      }
    } finally {
      setBusy(null);
    }
  };

  const disconnect = async () => {
    if (busy) return;
    setBusy("disconnect");
    setError(null);
    try {
      await bridge.disconnectSteam();
      setWarnings([]);
      saveWarnings("", []);
      await refresh();
      toast("Steam disconnected. Sign-in details were removed from this PC. Saved games stay in your Library.", "success");
    } catch (caught) {
      setError(errorText(caught, "Steam could not be disconnected. Try again."));
    } finally {
      setBusy(null);
    }
  };

  return (
    <div className="steam-connect">
      {account ? (
        <div className="callout accent" role="status">
          <CircleCheck size={15} aria-hidden="true" />
          <span>
            <strong>Steam account connected.</strong> {account.displayName ?? "Steam account"}
            {account.externalAccountId ? <span className="mono"> · {account.externalAccountId}</span> : null} · {account.verifiedGames} owned{" "}
            {account.verifiedGames === 1 ? "game" : "games"} in your library
            {account.lastSyncedAt ? ` · last checked ${formatRelative(account.lastSyncedAt)}` : ""}.
          </span>
        </div>
      ) : (
        <div className="callout">
          <ShieldCheck size={15} aria-hidden="true" />
          <span>
            <strong>Connect Steam to add your owned games.</strong> A separate window opens the real Steam sign-in page for QR sign-in or your
            Steam email, password, and Steam Guard code. Nexora reads owned games and play time only when you click Connect or
            Refresh. It changes nothing on your Steam account and keeps sign-in details safe on this PC.
          </span>
        </div>
      )}

      <div className="steam-connect-actions">
        {account ? (
          <>
            <button type="button" className="btn btn-primary btn-sm" onClick={() => void refreshLibrary()} disabled={busy !== null}>
              {busy === "refresh" ? <LoaderCircle size={14} className="spin" aria-hidden="true" /> : <RefreshCw size={14} aria-hidden="true" />}
              {busy === "refresh" ? "Refreshing…" : "Refresh now"}
            </button>
            <button type="button" className="btn btn-ghost btn-sm" onClick={() => void disconnect()} disabled={busy !== null}>
              {busy === "disconnect" ? <LoaderCircle size={14} className="spin" aria-hidden="true" /> : <Unplug size={14} aria-hidden="true" />}
              {busy === "disconnect" ? "Disconnecting…" : "Disconnect"}
            </button>
          </>
        ) : (
          <button type="button" className="btn btn-primary btn-sm" onClick={() => void connect()} disabled={busy !== null}>
            {busy === "connect" ? <LoaderCircle size={14} className="spin" aria-hidden="true" /> : <LogIn size={14} aria-hidden="true" />}
            {busy === "connect" ? "Waiting for Steam sign-in…" : "Connect Steam"}
          </button>
        )}
        <span className="field-hint steam-connect-hint">
          {snapshot.mode === "preview"
            ? "Preview: shows a sample Steam connection with sample games. No Steam sign-in happens here."
            : "Read-only. Nothing runs in the background. Nexora contacts Steam only when you click Connect or Refresh."}
        </span>
      </div>

      {error ? (
        <div className="callout danger steam-connect-error" role="alert">
          <CircleAlert size={15} aria-hidden="true" />
          <span>{error}</span>
        </div>
      ) : null}

      {warnings.length > 0 ? (
        <div className="callout warning steam-connect-warning" role="status">
          <CircleAlert size={15} aria-hidden="true" />
          <span>
            {warnings.map((warning, index) => (
              <span key={`${index}-${warning}`}>{index > 0 ? " " : ""}{warning}</span>
            ))}
          </span>
        </div>
      ) : null}
    </div>
  );
}
