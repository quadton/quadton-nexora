import { CircleAlert, Clock, Info, LoaderCircle, Package, Play, Puzzle, ShieldCheck, Sparkles } from "lucide-react";
import { useState } from "react";
import { percent } from "../lib/format";
import type { ExtensionCapability, ExtensionRunResult, ExtensionView } from "../types";
import { useApp, useSnapshot } from "../state/AppContext";

const PERMISSION_COPY: Record<ExtensionCapability, { title: string; detail: string; activeHost: boolean }> = {
  "library.read": {
    title: "Read library count",
    detail: "Calls nexora_library_count to receive the number of games in your library. No titles, paths, or account data are exposed.",
    activeHost: true,
  },
  "stats.read": {
    title: "Read playtime totals",
    detail: "Calls nexora_stats_playtime_seconds for aggregate lifetime detected playtime. No per-game history is exposed.",
    activeHost: true,
  },
  "events.read": {
    title: "Receive game events",
    detail: "Declared for game start and exit events. No event subscription host function is exposed in this build.",
    activeHost: false,
  },
  network: {
    title: "Network access",
    detail: "No network host function is exposed in this build. Granting it has no effect until a narrowly scoped host import exists.",
    activeHost: false,
  },
  "filesystem.read": {
    title: "Read files",
    detail: "No filesystem host function is exposed in this build. Extensions cannot read files.",
    activeHost: false,
  },
  "filesystem.write": {
    title: "Write files",
    detail: "No filesystem host function is exposed in this build. Extensions cannot write files.",
    activeHost: false,
  },
};

const KIND_LABEL: Record<ExtensionView["kind"], string> = {
  ui: "UI widget",
  theme: "Theme",
  core: "Core extension",
  platform: "Platform integration",
};

export function ExtensionsPage() {
  const snapshot = useSnapshot();
  const { bridge, run, refresh, toast } = useApp();
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [results, setResults] = useState<Record<string, ExtensionRunResult>>({});
  const [errors, setErrors] = useState<Record<string, string>>({});

  const toggleEnabled = async (extension: ExtensionView, enabled: boolean) => {
    await run(() => bridge.setExtensionEnabled(extension.id, enabled), {
      success: enabled ? `${extension.name} enabled.` : `${extension.name} disabled. Saved permissions stay as you left them.`,
    });
  };

  const togglePermission = async (extension: ExtensionView, capability: ExtensionCapability, granted: boolean) => {
    await run(() => bridge.setExtensionPermission(extension.id, capability, granted), {
      success: granted ? `“${capability}” granted to ${extension.name}.` : `“${capability}” revoked. ${extension.name} will be blocked from using it on its next run.`,
    });
  };

  const runExtension = async (extension: ExtensionView) => {
    if (busyKey) return;
    setBusyKey(`run:${extension.id}`);
    setErrors((current) => ({ ...current, [extension.id]: "" }));
    try {
      const result = await bridge.runExtension(extension.id);
      setResults((current) => ({ ...current, [extension.id]: result }));
    } catch (error) {
      setResults((current) => {
        const next = { ...current };
        delete next[extension.id];
        return next;
      });
      setErrors((current) => ({ ...current, [extension.id]: error instanceof Error ? error.message : "The extension failed to run." }));
    } finally {
      setBusyKey(null);
    }
  };

  const refreshWidget = async () => {
    await refresh();
    toast(snapshot.mode === "preview" ? "Preview extension state refreshed." : "Extension state refreshed from the local core.", "info");
  };

  return (
    <div className="page extensions-page">
      <header className="page-header">
        <div className="page-header-copy">
          <h1 className="page-title">Extensions</h1>
          <p className="page-desc">Capability-gated WebAssembly widgets. Each extension runs in an isolated Wasmtime sandbox with no WASI, explicit host imports, fuel and memory limits, and permissions you can revoke at any time.</p>
        </div>
        <div className="page-actions">
          <button type="button" className="btn btn-secondary" onClick={() => void refreshWidget()}>
            <Clock size={15} aria-hidden="true" /> Refresh state
          </button>
        </div>
      </header>

      {snapshot.extensions.length === 0 ? (
        <div className="empty-state">
          <div className="empty-icon"><Puzzle size={20} aria-hidden="true" /></div>
          <h3>No extensions installed</h3>
          <p>Extensions add focused widgets and UI pieces without access to your files, network, or account. Install trusted packages from the repository once it is connected in the desktop app.</p>
        </div>
      ) : (
        <div className="extension-list">
          {snapshot.extensions.map((extension) => {
            const enabled = extension.enabled;
            const allowed = extension.permissions.filter((capability) => extension.grantedPermissions.includes(capability));
            const result = results[extension.id];
            const error = errors[extension.id];
            const fuelRatio = result ? percent(result.fuelUsed, result.fuelLimit) : 0;
            const canReadLibrary = enabled && allowed.includes("library.read");
            const sampleWidget = extension.id === "playtime-pulse";
            return (
              <article className="extension-card panel" key={extension.id} aria-labelledby={`ext-${extension.id}-name`}>
                <div className="extension-head">
                  <span className="empty-icon extension-icon" aria-hidden="true">
                    <Sparkles size={19} />
                  </span>
                  <div className="extension-title">
                    <div className="extension-name-row">
                      <h2 id={`ext-${extension.id}-name`}>{extension.name}</h2>
                      <span className="badge badge-plum">{KIND_LABEL[extension.kind]}</span>
                      <span className="badge badge-neutral">v{extension.version}</span>
                      {extension.id === "playtime-pulse" ? <span className="badge badge-accent">Bundled sample</span> : null}
                    </div>
                    <p className="extension-byline">by {extension.author} · API {extension.apiVersion} · {extension.packagePath.startsWith("bundled://") ? "bundled with Nexora" : "installed locally"}</p>
                  </div>
                  <div className="extension-toggle">
                    <span className="extension-toggle-label">{enabled ? "Enabled" : "Disabled"}</span>
                    <button type="button" className="switch" role="switch" aria-checked={enabled} aria-label={`Enable ${extension.name}`} onClick={() => void toggleEnabled(extension, !enabled)} />
                  </div>
                </div>

                <p className="extension-desc">{extension.description}</p>

                <div className="extension-columns">
                  <section className="extension-block" aria-labelledby={`ext-${extension.id}-permissions`}>
                    <div className="extension-block-head">
                      <h3 id={`ext-${extension.id}-permissions`}>Permissions</h3>
                      <span className="faint">{allowed.length} of {extension.permissions.length} granted</span>
                    </div>
                    {extension.permissions.length === 0 ? (
                      <p className="field-hint">This extension declares no capabilities. It can compute, but it cannot read your library or stats.</p>
                    ) : (
                      <ul className="permission-list">
                        {extension.permissions.map((capability) => {
                          const granted = extension.grantedPermissions.includes(capability);
                          const revoked = extension.revokedPermissions.includes(capability);
                          const copy = PERMISSION_COPY[capability];
                          return (
                            <li key={capability} className="permission-row">
                              <div className="permission-copy">
                                <div className="permission-title">
                                  <code>{capability}</code>
                                  <span>{copy.title}</span>
                                  {revoked && !granted ? <span className="badge badge-warning">Revoked</span> : null}
                                  {!copy.activeHost ? <span className="badge badge-neutral">No host import yet</span> : null}
                                </div>
                                <p>{copy.detail}</p>
                              </div>
                              <button
                                type="button"
                                className="switch"
                                role="switch"
                                aria-checked={granted}
                                aria-label={`${granted ? "Revoke" : "Grant"} ${capability} for ${extension.name}`}
                                onClick={() => void togglePermission(extension, capability, !granted)}
                              />
                            </li>
                          );
                        })}
                      </ul>
                    )}
                    <p className="field-hint">Permissions reset on update, and revocation is checked at the start of every run. The module receives no import for any capability it was not granted.</p>
                  </section>

                  <section className="extension-block" aria-labelledby={`ext-${extension.id}-run`}>
                    <div className="extension-block-head">
                      <h3 id={`ext-${extension.id}-run`}>Try it</h3>
                      <span className="faint">{snapshot.mode === "preview" ? "Preview simulation only" : "Runs in the local Wasmtime sandbox"}</span>
                    </div>
                    <div className="extension-run-box">
                      {!enabled ? (
                        <div className="callout"><Info size={15} aria-hidden="true" /><span>This extension is disabled. Enable it above before running.</span></div>
                      ) : !canReadLibrary ? (
                        <div className="callout warning"><CircleAlert size={15} aria-hidden="true" /><span><strong>Blocked by permissions.</strong> Grant <code>library.read</code> to run this widget.</span></div>
                      ) : error ? (
                        <div className="callout danger" role="alert"><CircleAlert size={15} aria-hidden="true" /><span>{error}</span></div>
                      ) : result ? (
                        <div className="extension-output" aria-live="polite">
                          <span className="faint extension-output-label">Output</span>
                          <strong>{result.output.headline}</strong>
                          <span className="field-hint" style={{ marginTop: 0 }}>
                            Library linked: {result.output.libraryLinked ? "yes" : "no"} · Fuel {result.fuelUsed.toLocaleString()} of {result.fuelLimit.toLocaleString()} ({fuelRatio}%){snapshot.mode === "preview" ? " · Preview result for the bundled sample" : ""}
                          </span>
                          <div className="fuel-bar" aria-hidden="true"><span style={{ width: `${Math.max(fuelRatio, 3)}%` }} /></div>
                        </div>
                      ) : (
                        <p className="field-hint" style={{ marginTop: 0 }}>No output yet. Run the widget to call its exported function and see the sandboxed result.</p>
                      )}
                    </div>
                    <div className="extension-run-actions">
                      <button type="button" className="btn btn-primary" onClick={() => void runExtension(extension)} disabled={!enabled || busyKey !== null}>
                        {busyKey === `run:${extension.id}` ? <LoaderCircle size={15} className="spin" aria-hidden="true" /> : <Play size={15} aria-hidden="true" />}
                        Run widget
                      </button>
                      <span className="field-hint" style={{ marginTop: 0 }}>{sampleWidget ? "Playtime Pulse reads only the library count." : "Output is returned through the extension runtime."}</span>
                    </div>
                  </section>
                </div>

                <div className="extension-limits">
                  <span><Package size={13} aria-hidden="true" /> Fuel limit <strong className="mono">{extension.limits.fuel.toLocaleString()}</strong></span>
                  <span><ShieldCheck size={13} aria-hidden="true" /> Memory limit <strong className="mono">{extension.limits.memoryMb} MB</strong></span>
                  <span><Clock size={13} aria-hidden="true" /> Updated {new Date(extension.updatedAt).toLocaleDateString("en", { month: "short", day: "numeric", year: "numeric" })}</span>
                  <code className="extension-entry">{extension.entrypoint}</code>
                </div>
              </article>
            );
          })}
        </div>
      )}

      <div className="extensions-info-grid">
        <section className="panel panel-pad" aria-labelledby="sandbox-title">
          <h2 className="panel-title" id="sandbox-title">Inside the sandbox</h2>
          <p className="panel-sub">The runtime is deliberately small so the safety story is easy to verify.</p>
          <ul className="sandbox-facts">
            <li><strong>Wasmtime, no WASI.</strong><span>Extensions get no ambient filesystem, environment variables, clocks, sockets, or process access.</span></li>
            <li><strong>Explicit host imports only.</strong><span>Only granted capabilities are linked: <code>nexora_library_count</code>, <code>nexora_stats_playtime_seconds</code>, <code>nexora_emit</code>, and <code>nexora_log</code>.</span></li>
            <li><strong>Bounded execution.</strong><span>Every run has a fuel budget, a memory cap, and a timeout; runaway loops and memory bombs terminate with an error.</span></li>
            <li><strong>Revocation beats caching.</strong><span>Granted permissions are reloaded from the local database before each run, so revoking access takes effect immediately.</span></li>
          </ul>
        </section>
        <section className="panel panel-pad" aria-labelledby="repo-title">
          <h2 className="panel-title" id="repo-title">Community repository</h2>
          <p className="panel-sub">The cloud service already provides the repository foundation. The desktop browsing flow is not connected yet.</p>
          <ul className="repo-status-list">
            <li><span className="badge badge-success">Ready on the API</span><span>Package listings, versions, permissions disclosure, reviews and ratings, verified publisher flags, and moderation.</span></li>
            <li><span className="badge badge-neutral">Not wired here</span><span>Browsing, one-click install, and update delivery inside this desktop build.</span></li>
            <li><span className="badge badge-neutral">Not wired here</span><span>Author profiles and package signing in the client.</span></li>
          </ul>
          <div className="callout">
            <Info size={15} aria-hidden="true" />
            <span>Until repository install is connected, only the bundled Playtime Pulse extension can run. Themes can already be imported from JSON on the Themes page.</span>
          </div>
        </section>
      </div>
    </div>
  );
}
