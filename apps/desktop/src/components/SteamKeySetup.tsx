import { CircleAlert, CircleCheck, ExternalLink, KeyRound, LoaderCircle, ShieldCheck } from "lucide-react";
import { useEffect, useState, type FormEvent } from "react";
import { formatRelative } from "../lib/format";
import { useApp, useSnapshot } from "../state/AppContext";

export const STEAM_KEY_HELP_URL = "https://steamcommunity.com/dev/apikey";
export const STEAM_PROFILE_URL = "https://steamcommunity.com/my/";
export const STEAM_ID_FINDER_URL = "https://steamidfinder.com/";

/** SteamID64 for an individual account is 17 digits and starts with 7656119. */
export function validateSteamId(value: string): string | null {
  const id = value.trim();
  if (!id) return "Enter your SteamID64.";
  if (!/^7656119\d{10}$/.test(id)) {
    return "SteamID64 must be the 17-digit number that starts with 7656119. It is in your Steam profile link.";
  }
  return null;
}

/** Steam Web API keys are 32 hexadecimal characters. */
export function validateSteamApiKey(value: string): string | null {
  const key = value.trim();
  if (!key) return "Enter your Steam Web API key.";
  if (!/^[0-9a-fA-F]{32}$/.test(key)) {
    return "Steam Web API keys are 32 letters and numbers. Copy the key again from steamcommunity.com/dev/apikey.";
  }
  return null;
}

export function SteamKeySetup() {
  const snapshot = useSnapshot();
  const { bridge, refresh, toast } = useApp();
  const [apiKey, setApiKey] = useState("");
  const [steamId, setSteamId] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<string | null>(null);

  const connected =
    snapshot.platformAccounts.find((account) => account.platform === "steam" && account.connectionState === "connected") ?? null;

  useEffect(() => {
    if (connected?.externalAccountId && !steamId) setSteamId(connected.externalAccountId);
    // Only prefill when the connected account changes or first appears.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [connected?.externalAccountId]);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (busy) return;
    setError(null);
    setResult(null);
    const key = apiKey.trim();
    const id = steamId.trim();
    const idError = validateSteamId(id);
    if (idError) {
      setError(idError);
      return;
    }
    // A saved key can be reused when the account is already connected; otherwise a key is needed.
    const keyError = key || !connected ? validateSteamApiKey(key) : null;
    if (keyError) {
      setError(keyError);
      return;
    }
    setBusy(true);
    try {
      const report = await bridge.connectSteamOwnership(key, id);
      setApiKey("");
      await refresh();
      const message = `Steam reported ${report.verifiedOwned} owned ${report.verifiedOwned === 1 ? "game" : "games"}. ${report.newlyLinked} newly linked as verified.`;
      setResult(message);
      toast(message, "success");
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Steam could not be checked. Try again.");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="form-stack">
      {connected ? (
        <div className="callout accent" role="status">
          <CircleCheck size={15} aria-hidden="true" />
          <span>
            <strong>Steam connected.</strong> {connected.displayName ?? "Steam account"} · {connected.verifiedGames} owned{" "}
            {connected.verifiedGames === 1 ? "game" : "games"} verified
            {connected.lastSyncedAt ? ` · checked ${formatRelative(connected.lastSyncedAt)}` : ""}. Installed Steam games stay available without the
            key.
          </span>
        </div>
      ) : (
        <div className="callout">
          <KeyRound size={15} aria-hidden="true" />
          <span>
            <strong>Not connected. No key is needed for installed games.</strong> Your Library shows installed Steam, Epic Games, and GOG titles from
            the local scan. Add a key only if you want owned games and official playtime.
          </span>
        </div>
      )}

      <ol className="steam-steps">
        <li>
          <strong>Get a Web API key.</strong> Open{" "}
          <a href={STEAM_KEY_HELP_URL} target="_blank" rel="noreferrer">
            {STEAM_KEY_HELP_URL} <ExternalLink size={12} aria-hidden="true" />
          </a>{" "}
          and sign in. Put <code>localhost</code> as the domain. Copy the key.
        </li>
        <li>
          <strong>Find your SteamID64.</strong> Open{" "}
          <a href={STEAM_PROFILE_URL} target="_blank" rel="noreferrer">
            your Steam profile <ExternalLink size={12} aria-hidden="true" />
          </a>{" "}
          ({STEAM_PROFILE_URL}). The long 17-digit number at the end of the profile link is your SteamID64. You can also paste your profile link at{" "}
          <a href={STEAM_ID_FINDER_URL} target="_blank" rel="noreferrer">
            steamidfinder.com <ExternalLink size={12} aria-hidden="true" />
          </a>
          .
        </li>
        <li>
          <strong>Paste and connect.</strong> Enter the key and SteamID64 below, then press Connect. The key adds owned games and official Steam
          playtime. It is read-only: Nexora never asks for your Steam password and never sees your Steam login. The key stays in Windows Credential
          Manager and is never written to SQLite or logs. Your Steam profile and Game details must be public for Steam to list owned games.
        </li>
      </ol>

      <form className="form-stack" onSubmit={submit} noValidate>
        <div className="form-row">
          <div>
            <label className="field-label" htmlFor="steam-api-key">
              Steam Web API key
            </label>
            <input
              id="steam-api-key"
              className="input input-sm"
              type="password"
              value={apiKey}
              onChange={(event) => setApiKey(event.target.value)}
              placeholder={connected ? "Leave blank to reuse the saved key" : "32 letters and numbers"}
              autoComplete="off"
              spellCheck={false}
              disabled={busy}
              aria-describedby="steam-api-key-hint"
            />
            <p className="field-hint" id="steam-api-key-hint">
              Saved in Windows Credential Manager only after Steam accepts it. Never saved in SQLite or logs.
            </p>
          </div>
          <div>
            <label className="field-label" htmlFor="steam-steamid">
              SteamID64
            </label>
            <input
              id="steam-steamid"
              className="input input-sm mono"
              value={steamId}
              onChange={(event) => setSteamId(event.target.value)}
              placeholder="7656119…"
              inputMode="numeric"
              autoComplete="off"
              spellCheck={false}
              disabled={busy}
              aria-describedby="steam-steamid-hint"
            />
            <p className="field-hint" id="steam-steamid-hint">
              The 17-digit number at the end of your Steam profile link.
            </p>
          </div>
        </div>
        <div className="scan-platform-foot">
          <button type="submit" className="btn btn-primary btn-sm" disabled={busy}>
            {busy ? <LoaderCircle size={14} className="spin" aria-hidden="true" /> : <ShieldCheck size={14} aria-hidden="true" />}
            {busy ? "Contacting Steam…" : "Connect Steam key"}
          </button>
          <span className="field-hint" style={{ marginTop: 0 }}>
            {snapshot.mode === "preview"
              ? "Preview: a 32-character key and a SteamID64 starting with 7656119 link the sample Steam titles. No network request is made."
              : "Without a key, Nexora still shows installed Steam games and detected playtime. The key is optional."}
          </span>
        </div>
        {error ? (
          <div className="callout danger" role="alert">
            <CircleAlert size={15} aria-hidden="true" />
            <span>{error}</span>
          </div>
        ) : null}
        {result ? (
          <div className="callout accent" role="status">
            <ShieldCheck size={15} aria-hidden="true" />
            <span>{result}</span>
          </div>
        ) : null}
      </form>
    </div>
  );
}
