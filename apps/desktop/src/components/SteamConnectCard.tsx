import { CircleAlert, CircleCheck, LoaderCircle, LogIn, RefreshCw, ShieldCheck, Unplug } from "lucide-react";
import { useState } from "react";
import { formatRelative } from "../lib/format";
import { useApp, useSnapshot } from "../state/AppContext";

function errorText(error: unknown, fallback: string): string {
  return error instanceof Error && error.message ? error.message : fallback;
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

  const connect = async () => {
    if (busy) return;
    setBusy("connect");
    setError(null);
    try {
      const report = await bridge.connectSteamWeb();
      await refresh();
      toast(
        `Steam connected as ${report.displayName}. ${report.ownedGames} owned ${report.ownedGames === 1 ? "game" : "games"} saved to your local library.`,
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
      await refresh();
      toast(
        `Steam library refreshed: ${report.ownedGames} owned ${report.ownedGames === 1 ? "game" : "games"} in your local library.`,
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
      await refresh();
      toast("Steam disconnected. Sign-in cookies were removed from your system credential store. Saved games stay in your Library.", "success");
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
            {account.lastSyncedAt ? ` · last synced ${formatRelative(account.lastSyncedAt)}` : ""}.
          </span>
        </div>
      ) : (
        <div className="callout">
          <ShieldCheck size={15} aria-hidden="true" />
          <span>
            <strong>Connect Steam to add your owned games.</strong> A separate window opens the real Steam sign-in page for QR sign-in or your
            Steam email, password, and Steam Guard code. Nexora stays local: it reads owned games and playtime only when you click Connect or
            Refresh, changes nothing on your Steam account, and keeps sign-in cookies in your system credential store, never in the database.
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
            ? "Preview: simulates the Steam connection with sample titles. No Steam sign-in happens in the browser."
            : "Read-only. Nothing runs in the background; Steam is contacted only when you click Connect or Refresh."}
        </span>
      </div>

      {error ? (
        <div className="callout danger steam-connect-error" role="alert">
          <CircleAlert size={15} aria-hidden="true" />
          <span>{error}</span>
        </div>
      ) : null}
    </div>
  );
}
