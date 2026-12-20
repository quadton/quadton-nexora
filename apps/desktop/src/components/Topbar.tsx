import { Moon, RefreshCw, Search, Sun } from "lucide-react";
import { useState } from "react";
import { formatRelative, initials } from "../lib/format";
import { useApp, useSnapshot } from "../state/AppContext";

export function Topbar() {
  const { bridge, navigate, setPaletteOpen, run, toast } = useApp();
  const snapshot = useSnapshot();
  const [syncing, setSyncing] = useState(false);

  const targetTheme = snapshot.themes.find((theme) => theme.id === (snapshot.activeTheme.compatibility.colorMode === "dark" ? "nexora-daybreak" : "nexora-obsidian")) ?? snapshot.themes[0];

  const localOnly = snapshot.mode !== "preview" && !snapshot.account;
  const syncState = snapshot.mode === "preview" || localOnly ? "preview" : snapshot.sync.failed > 0 ? "error" : snapshot.sync.pending > 0 ? "pending" : "synced";
  const syncLabel = snapshot.mode === "preview" ? "Local only" : localOnly ? "Sign in to sync" : snapshot.sync.failed > 0 ? "Sync needs attention" : snapshot.sync.pending > 0 ? `${snapshot.sync.pending} waiting` : snapshot.sync.lastSyncAt ? `Synced ${formatRelative(snapshot.sync.lastSyncAt)}` : "Not synced yet";
  const syncTitle = snapshot.mode === "preview" ? "Local preview data. Nothing is sent to the cloud." : localOnly ? "Cloud sync is optional. Sign in from Settings." : snapshot.sync.lastError ? `Last sync error: ${snapshot.sync.lastError}` : snapshot.sync.lastSyncAt ? `Last synced ${formatRelative(snapshot.sync.lastSyncAt)}` : "Sync now";

  const handleSync = async () => {
    if (syncing) return;
    if (snapshot.mode === "preview") {
      toast("Preview mode keeps changes on this device. Cloud sync runs in the desktop app.", "info");
      return;
    }
    if (!snapshot.account) {
      toast("Cloud sync is optional. Sign in from Settings to sync your library.", "info");
      navigate("settings");
      return;
    }
    setSyncing(true);
    const result = await run(() => bridge.syncNow(), { refresh: true });
    if (result) {
      const rejected = result.rejected?.length ?? 0;
      toast(rejected > 0 ? `Sync finished: ${result.pushed} pushed, ${result.pulled} pulled, ${rejected} rejected.` : `Sync complete: ${result.pushed} pushed, ${result.pulled} pulled.`, rejected > 0 ? "info" : "success");
    }
    setSyncing(false);
  };

  return (
    <header className="topbar">
      <button type="button" className="topbar-search" onClick={() => setPaletteOpen(true)} aria-label="Search games, studios, and pages">
        <Search size={16} aria-hidden="true" />
        <span className="search-label">Search games, studios, pages</span>
        <kbd>⌘K</kbd>
      </button>
      <span className="topbar-spacer" />
      <div className="topbar-actions">
        {snapshot.mode === "preview" ? (
          <span className="preview-tag" title="This window uses local preview data and makes no cloud requests.">
            Preview build
          </span>
        ) : null}
        <button type="button" className="sync-chip" data-state={syncState} onClick={handleSync} title={syncTitle} aria-label={`${syncLabel}. Sync now.`} disabled={syncing}>
          {syncing ? <RefreshCw size={14} className="spin" aria-hidden="true" /> : <span className="sync-dot" aria-hidden="true" />}
          <span className="sync-label">{syncing ? "Syncing" : syncLabel}</span>
        </button>
        {targetTheme ? (
          <button
            type="button"
            className="icon-button"
            title={`Switch to ${targetTheme.name}`}
            aria-label={`Switch theme to ${targetTheme.name}`}
            onClick={() => void run(() => bridge.activateTheme(targetTheme.id), { success: `Theme changed to ${targetTheme.name}.` })}
          >
            {targetTheme.compatibility.colorMode === "dark" ? <Moon size={17} aria-hidden="true" /> : <Sun size={17} aria-hidden="true" />}
          </button>
        ) : null}
        <button type="button" className="avatar avatar-sm" style={{ background: snapshot.profile.avatarColor, border: 0, padding: 0 }} onClick={() => navigate("settings")} aria-label="Open profile settings" title="Profile settings">
          {snapshot.profile.avatarDataUrl ? <img src={snapshot.profile.avatarDataUrl} alt="" /> : initials(snapshot.profile.displayName)}
        </button>
      </div>
    </header>
  );
}
