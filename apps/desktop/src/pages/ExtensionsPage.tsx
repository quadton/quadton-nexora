import { CircleAlert, Clock, Info, LoaderCircle, Package, Play, Puzzle, ShieldCheck, Sparkles } from "lucide-react";
import { useState } from "react";
import { percent } from "../lib/format";
import type { ExtensionCapability, ExtensionRunResult, ExtensionView } from "../types";
import { useApp, useSnapshot } from "../state/AppContext";

const PERMISSION_COPY: Record<ExtensionCapability, { title: string; detail: string; activeHost: boolean }> = {
  "library.read": {
    title: "Read your library",
    detail: "Lets the extension see how many games are in your library. It cannot see game names, paths, or account details.",
    activeHost: true,
  },
  "stats.read": {
    title: "Read play time totals",
    detail: "Lets the extension see your total play time on this PC. It cannot see per-game history.",
    activeHost: true,
  },
  "events.read": {
    title: "Receive game events",
    detail: "Planned for when games start or close. Not available yet.",
    activeHost: false,
  },
  network: {
    title: "Network access",
    detail: "Not available yet. Turning this on has no effect until network access is added.",
    activeHost: false,
  },
  "filesystem.read": {
    title: "Read files",
    detail: "Not available yet. Extensions cannot read files.",
    activeHost: false,
  },
  "filesystem.write": {
    title: "Write files",
    detail: "Not available yet. Extensions cannot write files.",
    activeHost: false,
  },
};

const KIND_LABEL: Record<ExtensionView["kind"], string> = {
  ui: "Widget",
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
      success: granted ? `“${PERMISSION_COPY[capability].title}” is on for ${extension.name}.` : `“${PERMISSION_COPY[capability].title}” is off. ${extension.name} cannot use it on the next run.`,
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
      setErrors((current) => ({ ...current, [extension.id]: error instanceof Error ? error.message : "The extension could not run." }));
    } finally {
      setBusyKey(null);
    }
  };

  const refreshWidget = async () => {
    await refresh();
    toast(snapshot.mode === "preview" ? "Preview extension list refreshed." : "Extension list refreshed.", "info");
  };

  return (
    <div className="page extensions-page">
      <header className="page-header">
        <div className="page-header-copy">
          <h1 className="page-title">Extensions</h1>
          <p className="page-desc">Add-ons that add small widgets and features. Each extension runs in its own safe space with limits and permissions you can turn off at any time.</p>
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
          <p>Extensions add small widgets and features without access to your files, internet, or account. You will be able to install trusted extensions from the community list once it is ready in the desktop app.</p>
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
                    <p className="extension-byline">by {extension.author} · version {extension.apiVersion} · {extension.packagePath.startsWith("bundled://") ? "included with Nexora" : "saved on this PC"}</p>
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
                      <span className="faint">{allowed.length} of {extension.permissions.length} allowed</span>
                    </div>
                    {extension.permissions.length === 0 ? (
                      <p className="field-hint">This extension asks for no permissions. It cannot read your library or play time.</p>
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
                                  <span>{copy.title}</span>
                                  {revoked && !granted ? <span className="badge badge-warning">Off</span> : null}
                                  {!copy.activeHost ? <span className="badge badge-neutral">Not available yet</span> : null}
                                </div>
                                <p>{copy.detail}</p>
                              </div>
                              <button
                                type="button"
                                className="switch"
                                role="switch"
                                aria-checked={granted}
                                aria-label={`${granted ? "Turn off" : "Allow"} ${PERMISSION_COPY[capability].title} for ${extension.name}`}
                                onClick={() => void togglePermission(extension, capability, !granted)}
                              />
                            </li>
                          );
                        })}
                      </ul>
                    )}
                    <p className="field-hint">Permissions reset on update. Nexora checks them at the start of every run, and an extension cannot use a permission that is off.</p>
                  </section>

                  <section className="extension-block" aria-labelledby={`ext-${extension.id}-run`}>
                    <div className="extension-block-head">
                      <h3 id={`ext-${extension.id}-run`}>Try it</h3>
                      <span className="faint">{snapshot.mode === "preview" ? "Preview only" : "Runs safely on this PC"}</span>
                    </div>
                    <div className="extension-run-box">
                      {!enabled ? (
                        <div className="callout"><Info size={15} aria-hidden="true" /><span>This extension is disabled. Enable it above before running.</span></div>
                      ) : !canReadLibrary ? (
                        <div className="callout warning"><CircleAlert size={15} aria-hidden="true" /><span><strong>Blocked by permissions.</strong> Turn on “Read your library” to run this widget.</span></div>
                      ) : error ? (
                        <div className="callout danger" role="alert"><CircleAlert size={15} aria-hidden="true" /><span>{error}</span></div>
                      ) : result ? (
                        <div className="extension-output" aria-live="polite">
                          <span className="faint extension-output-label">Output</span>
                          <strong>{result.output.headline}</strong>
                          <span className="field-hint" style={{ marginTop: 0 }}>
                            Library connected: {result.output.libraryLinked ? "yes" : "no"} · Work used: {fuelRatio}%{snapshot.mode === "preview" ? " · Preview result for the included sample" : ""}
                          </span>
                          <div className="fuel-bar" aria-hidden="true"><span style={{ width: `${Math.max(fuelRatio, 3)}%` }} /></div>
                        </div>
                      ) : (
                        <p className="field-hint" style={{ marginTop: 0 }}>No output yet. Run the widget to see its result.</p>
                      )}
                    </div>
                    <div className="extension-run-actions">
                      <button type="button" className="btn btn-primary" onClick={() => void runExtension(extension)} disabled={!enabled || busyKey !== null}>
                        {busyKey === `run:${extension.id}` ? <LoaderCircle size={15} className="spin" aria-hidden="true" /> : <Play size={15} aria-hidden="true" />}
                        Run widget
                      </button>
                      <span className="field-hint" style={{ marginTop: 0 }}>{sampleWidget ? "Playtime Pulse reads only the number of games in your library." : "The widget shows its result here."}</span>
                    </div>
                  </section>
                </div>

                <div className="extension-limits">
                  <span><Package size={13} aria-hidden="true" /> Work limit <strong className="mono">{extension.limits.fuel.toLocaleString()}</strong></span>
                  <span><ShieldCheck size={13} aria-hidden="true" /> Memory limit <strong className="mono">{extension.limits.memoryMb} MB</strong></span>
                  <span><Clock size={13} aria-hidden="true" /> Updated {new Date(extension.updatedAt).toLocaleDateString("en", { month: "short", day: "numeric", year: "numeric" })}</span>
                </div>
              </article>
            );
          })}
        </div>
      )}

      <div className="extensions-info-grid">
        <section className="panel panel-pad" aria-labelledby="sandbox-title">
          <h2 className="panel-title" id="sandbox-title">How extensions stay safe</h2>
          <p className="panel-sub">Extensions run in a small, locked-down space so they cannot harm your PC.</p>
          <ul className="sandbox-facts">
            <li><strong>Locked-down space.</strong><span>Extensions get no access to your files, settings, clock, network, or running apps.</span></li>
            <li><strong>Only allowed actions.</strong><span>An extension can use only the permissions you turn on: read your library count, read play time totals, show a result, and write a log.</span></li>
            <li><strong>Strict limits.</strong><span>Every run has a work limit, a memory cap, and a time limit. A stuck or greedy widget stops with an error.</span></li>
            <li><strong>Permissions take effect at once.</strong><span>Nexora reloads your permissions before each run, so turning one off works right away.</span></li>
          </ul>
        </section>
        <section className="panel panel-pad" aria-labelledby="repo-title">
          <h2 className="panel-title" id="repo-title">Community list</h2>
          <p className="panel-sub">A community list of extensions is planned but not available yet.</p>
          <ul className="repo-status-list">
            <li><span className="badge badge-neutral">Planned</span><span>Extension listings, versions, permission details, reviews and ratings, verified authors, and moderation.</span></li>
            <li><span className="badge badge-neutral">Not ready yet</span><span>Browsing, one-click install, and updates in the desktop app.</span></li>
            <li><span className="badge badge-neutral">Not ready yet</span><span>Author profiles and extension signing.</span></li>
          </ul>
          <div className="callout">
            <Info size={15} aria-hidden="true" />
            <span>Until the community list is ready, only the included Playtime Pulse extension can run. You can already import themes on the Themes page.</span>
          </div>
        </section>
      </div>
    </div>
  );
}
