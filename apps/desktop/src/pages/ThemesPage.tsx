import { CircleAlert, Download, FileJson, Info, LoaderCircle, Palette, Trash2, Upload } from "lucide-react";
import { useMemo, useRef, useState, type ChangeEvent, type FormEvent } from "react";
import { Modal } from "../components/Modal";
import { parseThemeJson } from "../lib/themes";
import type { ThemeManifest, ThemeView } from "../types";
import { useApp, useSnapshot } from "../state/AppContext";

function ThemePreview({ theme }: { theme: ThemeView }) {
  const background = theme.preview.background;
  const surface = theme.tokens["--nx-surface"] ?? theme.preview.surface;
  const sidebar = theme.tokens["--nx-sidebar"] ?? theme.preview.surface;
  const raised = theme.tokens["--nx-surface-raised"] ?? theme.preview.surface;
  const border = theme.tokens["--nx-border-strong"] ?? "rgba(128,128,128,0.25)";
  const text = theme.preview.text;
  const accent = theme.preview.accent;
  const muted = theme.tokens["--nx-text-muted"] ?? text;
  return (
    <div className="theme-preview" style={{ background, color: text }} aria-hidden="true">
      <div className="theme-mock" style={{ background: surface, borderColor: border }}>
        <div className="theme-mock-side" style={{ background: sidebar, borderColor: border }}>
          <span className="tm-dot" style={{ background: accent }} />
          <span className="tm-line" style={{ background: muted, width: "72%" }} />
          <span className="tm-line" style={{ background: muted, width: "54%" }} />
          <span className="tm-line" style={{ background: muted, width: "64%" }} />
          <span className="tm-line active" style={{ background: accent, width: "80%" }} />
          <span className="tm-line" style={{ background: muted, width: "48%" }} />
        </div>
        <div className="theme-mock-main">
          <div className="theme-mock-bar">
            <span className="tm-line" style={{ background: text, width: "34%", height: 6 }} />
            <span className="tm-pill" style={{ background: raised, borderColor: border }} />
          </div>
          <div className="theme-mock-hero" style={{ background: raised, borderColor: border }}>
            <div>
              <span className="tm-line" style={{ background: text, width: "70%", height: 7 }} />
              <span className="tm-line" style={{ background: muted, width: "88%" }} />
              <span className="tm-line" style={{ background: muted, width: "62%" }} />
              <span className="tm-button" style={{ background: accent }} />
            </div>
            <span className="tm-art" style={{ background: accent, opacity: 0.85 }} />
          </div>
          <div className="theme-mock-row">
            <span className="tm-card" style={{ background: raised, borderColor: border }} />
            <span className="tm-card" style={{ background: raised, borderColor: border }} />
            <span className="tm-card" style={{ background: raised, borderColor: border }} />
          </div>
        </div>
      </div>
    </div>
  );
}

function ImportThemeDialog({ onClose }: { onClose: () => void }) {
  const snapshot = useSnapshot();
  const { bridge, run } = useApp();
  const [text, setText] = useState("");
  const [fileError, setFileError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const fileRef = useRef<HTMLInputElement>(null);

  const validation = useMemo(() => {
    if (!text.trim()) return { theme: null as ThemeManifest | null, error: null as string | null };
    try {
      return { theme: parseThemeJson(text), error: null as string | null };
    } catch (error) {
      return { theme: null as ThemeManifest | null, error: error instanceof Error ? error.message : "Theme manifest is invalid." };
    }
  }, [text]);

  const starterTemplate = useMemo(() => {
    const base = snapshot.activeTheme;
    const template: ThemeManifest = {
      schemaVersion: "1.0",
      id: "my-nexora-theme",
      name: "My Nexora theme",
      version: "1.0.0",
      author: "Your name",
      description: "A short description of what makes this theme feel right.",
      compatibility: { minAppVersion: "0.1.0", colorMode: base.compatibility.colorMode },
      preview: { ...base.preview },
      tokens: { ...base.tokens },
    };
    return JSON.stringify(template, null, 2);
  }, [snapshot.activeTheme]);

  const loadFile = async (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    if (!file) return;
    setFileError(null);
    if (file.size > 32 * 1024) {
      setFileError("Theme files must be 32 KiB or smaller.");
      event.target.value = "";
      return;
    }
    try {
      const content = await file.text();
      setText(content);
    } catch {
      setFileError("That file could not be read. Check its permissions and try again.");
    }
    event.target.value = "";
  };

  const downloadStarter = () => {
    const blob = new Blob([starterTemplate], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.href = url;
    link.download = "my-nexora-theme.json";
    document.body.appendChild(link);
    link.click();
    link.remove();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (busy || !validation.theme) return;
    setBusy(true);
    const result = await run(() => bridge.installTheme(text), { success: `“${validation.theme?.name}” installed. Apply it whenever you are ready.` });
    setBusy(false);
    if (result !== null) onClose();
  };

  return (
    <Modal
      open
      onClose={onClose}
      title="Import a theme"
      description="Paste a theme manifest or choose a .json file. Nexora validates every token before installing anything."
      size="wide"
      footer={
        <>
          <button type="button" className="btn btn-ghost" onClick={downloadStarter} title="Download a manifest based on the active theme">
            <Download size={15} aria-hidden="true" /> Starter manifest
          </button>
          <span style={{ flex: 1 }} />
          <button type="button" className="btn btn-secondary" onClick={onClose} disabled={busy}>Cancel</button>
          <button type="submit" form="theme-import-form" className="btn btn-primary" disabled={busy || !validation.theme}>
            {busy ? <LoaderCircle size={15} className="spin" aria-hidden="true" /> : <Upload size={15} aria-hidden="true" />}
            Install theme
          </button>
        </>
      }
    >
      <form id="theme-import-form" className="form-stack" onSubmit={submit}>
        <div className="import-file-row">
          <input ref={fileRef} id="theme-file" type="file" accept=".json,application/json" className="sr-only" onChange={(event) => void loadFile(event)} />
          <button type="button" className="btn btn-secondary btn-sm" onClick={() => fileRef.current?.click()}>
            <FileJson size={15} aria-hidden="true" /> Choose JSON file
          </button>
          <span className="field-hint" style={{ marginTop: 0 }}>Up to 32 KiB. Nothing is uploaded — validation happens locally.</span>
        </div>
        <div>
          <label className="field-label" htmlFor="theme-json">Theme manifest</label>
          <textarea
            id="theme-json"
            className="textarea mono import-textarea"
            value={text}
            onChange={(event) => setText(event.target.value)}
            placeholder={'{\n  "schemaVersion": "1.0",\n  "id": "my-nexora-theme",\n  …\n}'}
            spellCheck={false}
            rows={11}
            aria-invalid={!!validation.error}
            aria-describedby="theme-validation"
          />
        </div>

        <div id="theme-validation" aria-live="polite">
          {fileError ? (
            <div className="field-error" role="alert"><CircleAlert size={15} aria-hidden="true" /> {fileError}</div>
          ) : validation.error ? (
            <div className="callout danger" role="alert">
              <CircleAlert size={15} aria-hidden="true" />
              <span><strong>Not installable yet.</strong> {validation.error}</span>
            </div>
          ) : validation.theme ? (
            <div className="import-preview">
              <div className="import-preview-head">
                <strong>{validation.theme.name}</strong>
                <span className="faint">by {validation.theme.author} · v{validation.theme.version} · {Object.keys(validation.theme.tokens).length} tokens</span>
              </div>
              <div className="import-swatches" aria-hidden="true">
                <span style={{ background: validation.theme.preview.background }} title="Background" />
                <span style={{ background: validation.theme.preview.surface }} title="Surface" />
                <span style={{ background: validation.theme.preview.accent }} title="Accent" />
                <span style={{ background: validation.theme.preview.text }} title="Text" />
              </div>
              <span className="badge badge-success">Manifest valid</span>
            </div>
          ) : (
            <div className="callout">
              <Info size={15} aria-hidden="true" />
              <span>
                <strong>Theme rules:</strong> schemaVersion 1.0, id of 2–48 lowercase letters, digits, or hyphens, semver version, dark or light mode, and 1–80 tokens named <code>--nx-…</code>. Values cannot contain URLs, scripts, braces, semicolons, or @import.
              </span>
            </div>
          )}
        </div>
      </form>
    </Modal>
  );
}

export function ThemesPage() {
  const snapshot = useSnapshot();
  const { bridge, run } = useApp();
  const [importOpen, setImportOpen] = useState(false);
  const [busyTheme, setBusyTheme] = useState<string | null>(null);

  const apply = async (theme: ThemeView) => {
    if (busyTheme) return;
    setBusyTheme(theme.id);
    await run(() => bridge.activateTheme(theme.id), { success: `${theme.name} is now active.` });
    setBusyTheme(null);
  };

  const remove = async (theme: ThemeView) => {
    if (busyTheme) return;
    setBusyTheme(theme.id);
    await run(() => bridge.removeTheme(theme.id), { success: `${theme.name} removed.` });
    setBusyTheme(null);
  };

  return (
    <div className="page themes-page">
      <header className="page-header">
        <div className="page-header-copy">
          <h1 className="page-title">Themes</h1>
          <p className="page-desc">Change the look without writing code. Each theme is a versioned JSON manifest of <code>--nx-*</code> tokens, validated before it can touch the interface.</p>
        </div>
        <div className="page-actions">
          <button type="button" className="btn btn-primary" onClick={() => setImportOpen(true)}>
            <Upload size={15} aria-hidden="true" /> Import theme
          </button>
        </div>
      </header>

      <div className="callout accent themes-note">
        <Palette size={15} aria-hidden="true" />
        <span>
          <strong>Level 1 customization is live.</strong> Themes style colors, surfaces, typography, radii, shadows, and layout tokens. Dashboard widgets and richer UI extensions use the sandboxed extension runtime on the Extensions page.
        </span>
      </div>

      <div className="theme-grid">
        {snapshot.themes.map((theme) => {
          const active = theme.id === snapshot.activeThemeId;
          const builtin = theme.source === "builtin";
          return (
            <article key={theme.id} className={`theme-card${active ? " is-active" : ""}`} aria-labelledby={`theme-${theme.id}-name`}>
              <ThemePreview theme={theme} />
              <div className="theme-card-body">
                <div className="theme-title-row">
                  <h2 id={`theme-${theme.id}-name`}>{theme.name}</h2>
                  {active ? <span className="badge badge-accent">Active</span> : null}
                </div>
                <p className="theme-author">by {theme.author} · version {theme.version}</p>
                {theme.description ? <p className="theme-desc">{theme.description}</p> : null}
                <div className="theme-meta-row">
                  <span className="badge badge-neutral">{theme.compatibility.colorMode === "dark" ? "Dark" : "Light"}</span>
                  <span className={`badge ${builtin ? "badge-plum" : "badge-accent"}`}>{builtin ? "Built-in" : "Imported"}</span>
                  <span className="faint">Needs app ≥ {theme.compatibility.minAppVersion}</span>
                </div>
                <div className="theme-actions">
                  <button type="button" className={`btn ${active ? "btn-quiet" : "btn-primary"}`} onClick={() => void apply(theme)} disabled={active || busyTheme !== null}>
                    {busyTheme === theme.id ? <LoaderCircle size={15} className="spin" aria-hidden="true" /> : null}
                    {active ? "Currently active" : "Apply theme"}
                  </button>
                  {!builtin ? (
                    <button type="button" className="btn btn-ghost btn-sm theme-remove" onClick={() => void remove(theme)} disabled={active || busyTheme !== null} title={active ? "Activate another theme before removing this one" : "Remove imported theme"}>
                      <Trash2 size={14} aria-hidden="true" /> Remove
                    </button>
                  ) : null}
                </div>
              </div>
            </article>
          );
        })}
      </div>

      <div className="theme-help panel panel-pad">
        <h2 className="panel-title">How themes are applied</h2>
        <div className="theme-help-grid">
          <div>
            <strong>Validated, not executed.</strong>
            <p>The Rust core and the preview bridge check schema, token names, lengths, and value characters. A manifest cannot inject CSS rules, scripts, or external URLs.</p>
          </div>
          <div>
            <strong>Tokens only.</strong>
            <p>Themes set CSS custom properties such as <code>--nx-bg</code>, <code>--nx-surface</code>, <code>--nx-accent</code>, <code>--nx-radius-lg</code>, and <code>--nx-font-display</code>. Application structure and behavior stay fixed.</p>
          </div>
          <div>
            <strong>Reversible by design.</strong>
            <p>Activating a theme replaces those properties immediately. Switching back to a built-in theme removes any previous overrides, so a broken import cannot strand your interface.</p>
          </div>
        </div>
      </div>

      {importOpen ? <ImportThemeDialog onClose={() => setImportOpen(false)} /> : null}
    </div>
  );
}
