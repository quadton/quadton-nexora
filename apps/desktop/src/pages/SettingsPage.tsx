import { CircleAlert, CircleCheck, HardDrive, Info, KeyRound, LoaderCircle, LogOut, Minus, Palette, RefreshCw, RotateCcw, Save, ShieldCheck, Trash2, Upload } from "lucide-react";
import { useEffect, useState, type ChangeEvent, type FormEvent } from "react";
import { Avatar } from "../components/Avatar";
import { Modal } from "../components/Modal";
import { SteamConnectCard } from "../components/SteamConnectCard";
import { SteamKeySetup } from "../components/SteamKeySetup";
import { DemoBridge } from "../bridge/demoBridge";
import { CAPABILITY_LABELS, PLATFORM_LABELS } from "../data/platforms";
import { formatDate, formatRelative } from "../lib/format";
import { prepareProfileImage, PROFILE_IMAGE_ACCEPT } from "../lib/profileImage";
import type { AppearanceSettings, CapabilityLevel, PlatformDescriptor, ProfileImageKind } from "../types";
import { useApp, useSnapshot } from "../state/AppContext";

const CAP_COLORS = ["#60466F", "#8B5E9E", "#3E6B6B", "#8A5A3C", "#4B5B8F", "#7A4B62"];

function levelIcon(level: CapabilityLevel, label: string) {
  if (level === "supported") return <CircleCheck size={16} aria-label={label} className="cap-icon supported" />;
  if (level === "requires_credentials") return <KeyRound size={15} aria-label={label} className="cap-icon credentials" />;
  return <Minus size={16} aria-label={label} className="cap-icon unavailable" />;
}

const LEVEL_LABEL: Record<CapabilityLevel, string> = {
  supported: "Supported",
  requires_credentials: "Optional credentials",
  unavailable: "Not available",
};

function PlatformMatrix({ platforms }: { platforms: PlatformDescriptor[] }) {
  return (
    <div className="matrix-wrap">
      <table className="cap-matrix">
        <caption className="sr-only">Platform integration capability matrix</caption>
        <thead>
          <tr>
            <th scope="col">Platform</th>
            {CAPABILITY_LABELS.map(([key, label]) => (
              <th scope="col" key={key} title={label}>
                {label.split(" ")[0]}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {platforms.map((platform) => (
            <tr key={platform.platform}>
              <th scope="row">
                <span className="matrix-platform">
                  {platform.displayName}
                  <span className={`badge ${platform.integrationStatus === "available" ? "badge-accent" : platform.integrationStatus === "local_only" ? "badge-plum" : "badge-neutral"}`}>
                    {platform.integrationStatus === "available" ? "Available" : platform.integrationStatus === "local_only" ? "Local only" : "Planned"}
                  </span>
                </span>
              </th>
              {CAPABILITY_LABELS.map(([key, label]) => {
                const capability = platform.capabilities[key];
                return (
                  <td key={key} title={`${label}: ${LEVEL_LABEL[capability.level]} — ${capability.detail}`}>
                    {levelIcon(capability.level, `${label}: ${LEVEL_LABEL[capability.level]}`)}
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export function SettingsPage() {
  const snapshot = useSnapshot();
  const { bridge, run, refresh, toast, navigate, openAuth } = useApp();
  const [name, setName] = useState(snapshot.profile.displayName);
  const [bio, setBio] = useState(snapshot.profile.bio);
  const [avatarColor, setAvatarColor] = useState(snapshot.profile.avatarColor);
  const [avatarImage, setAvatarImage] = useState<string | null>(snapshot.profile.avatarDataUrl);
  const [bannerImage, setBannerImage] = useState<string | null>(snapshot.profile.bannerDataUrl);
  const [uploading, setUploading] = useState<ProfileImageKind | null>(null);
  const [savingProfile, setSavingProfile] = useState(false);
  const [profileError, setProfileError] = useState<string | null>(null);
  const [syncing, setSyncing] = useState(false);
  const [resetOpen, setResetOpen] = useState(false);
  const [resetting, setResetting] = useState(false);

  // Keep the form in step with the persisted profile after saves or sync pulls.
  useEffect(() => {
    setName(snapshot.profile.displayName);
    setBio(snapshot.profile.bio);
    setAvatarColor(snapshot.profile.avatarColor);
    setAvatarImage(snapshot.profile.avatarDataUrl);
    setBannerImage(snapshot.profile.bannerDataUrl);
  }, [snapshot.profile.displayName, snapshot.profile.bio, snapshot.profile.avatarColor, snapshot.profile.avatarDataUrl, snapshot.profile.bannerDataUrl, snapshot.profile.updatedAt]);

  const dirty = name.trim() !== snapshot.profile.displayName || bio !== snapshot.profile.bio || avatarColor !== snapshot.profile.avatarColor;

  const saveProfile = async (event: FormEvent) => {
    event.preventDefault();
    if (savingProfile) return;
    setProfileError(null);
    if (!name.trim()) {
      setProfileError("Display name must not be blank.");
      return;
    }
    setSavingProfile(true);
    try {
      await bridge.updateProfile({ displayName: name.trim(), bio, avatarColor });
      await refresh();
      toast("Profile saved.", "success");
    } catch (error) {
      setProfileError(error instanceof Error ? error.message : "Profile could not be saved.");
    } finally {
      setSavingProfile(false);
    }
  };

  // Picked images are cropped and resized in the browser, shown at once, then saved locally.
  // Nothing here needs a cloud account or a network connection.
  const pickImage = async (event: ChangeEvent<HTMLInputElement>, kind: ProfileImageKind) => {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (!file || uploading) return;
    setProfileError(null);
    setUploading(kind);
    const apply = kind === "avatar" ? setAvatarImage : setBannerImage;
    const previous = kind === "avatar" ? snapshot.profile.avatarDataUrl : snapshot.profile.bannerDataUrl;
    try {
      const dataUrl = await prepareProfileImage(file, kind);
      apply(dataUrl);
      await bridge.setProfileImage(kind, dataUrl);
      await refresh();
      toast(kind === "avatar" ? "Profile picture updated." : "Banner updated.", "success");
    } catch (error) {
      apply(previous);
      setProfileError(error instanceof Error ? error.message : "The image could not be saved.");
    } finally {
      setUploading(null);
    }
  };

  const removeImage = async (kind: ProfileImageKind) => {
    if (uploading) return;
    setProfileError(null);
    setUploading(kind);
    const apply = kind === "avatar" ? setAvatarImage : setBannerImage;
    const previous = kind === "avatar" ? snapshot.profile.avatarDataUrl : snapshot.profile.bannerDataUrl;
    apply(null);
    try {
      await bridge.removeProfileImage(kind);
      await refresh();
      toast(kind === "avatar" ? "Profile picture removed. Avatar color is used again." : "Banner removed.", "success");
    } catch (error) {
      apply(previous);
      setProfileError(error instanceof Error ? error.message : "The image could not be removed.");
    } finally {
      setUploading(null);
    }
  };

  const setAppearance = async (patch: Partial<AppearanceSettings>) => {
    await run(() => bridge.setAppearance(patch), { refresh: true });
  };

  const applyTheme = async (themeId: string, themeName: string) => {
    await run(() => bridge.activateTheme(themeId), { success: `${themeName} is now active.` });
  };

  const syncNow = async () => {
    if (syncing) return;
    if (snapshot.mode === "preview") {
      toast("Preview mode keeps changes on this device. Cloud sync runs in the desktop app.", "info");
      return;
    }
    setSyncing(true);
    const result = await run(() => bridge.syncNow(), { refresh: true });
    if (result) {
      const rejected = result.rejected?.length ?? 0;
      toast(rejected > 0 ? `Sync finished with ${rejected} rejected ${rejected === 1 ? "record" : "records"}.` : `Sync complete: ${result.pushed} pushed, ${result.pulled} pulled.`, rejected > 0 ? "info" : "success");
    }
    setSyncing(false);
  };

  const resetPreview = async () => {
    if (!(bridge instanceof DemoBridge) || resetting) return;
    setResetting(true);
    bridge.resetPreview();
    await refresh();
    setResetting(false);
    setResetOpen(false);
    toast("Preview data was reset to the sample library.", "success");
  };

  const syncStateLabel = snapshot.mode === "preview" ? "Local preview only" : snapshot.sync.failed > 0 ? "Needs attention" : snapshot.sync.pending > 0 ? `${snapshot.sync.pending} changes waiting` : snapshot.sync.lastSyncAt ? "Up to date" : "Not synced yet";

  return (
    <div className="page settings-page">
      <header className="page-header">
        <div className="page-header-copy">
          <h1 className="page-title">Settings</h1>
          <p className="page-desc">Your account, appearance, platform capabilities, and local data. Platform paths never leave this device, and every integration states plainly what it can and cannot do.</p>
        </div>
      </header>

      <div className="settings-grid">
        <div className="settings-main">
          <section className="panel panel-pad" aria-labelledby="settings-account">
            <div className="widget-head">
              <div>
                <h2 className="panel-title" id="settings-account">Account</h2>
                <p className="panel-sub">
                  {snapshot.account
                    ? `Signed in as ${snapshot.account.email}. Display name and bio sync with your profile settings.`
                    : "Local profile on this PC. Cloud sign-in is optional; Nexora works without an account."}
                </p>
              </div>
              {!snapshot.account ? <span className="badge badge-plum">Optional</span> : null}
            </div>
            {!snapshot.account ? (
              <div className="callout" style={{ marginBottom: 14 }}>
                <Info size={15} aria-hidden="true" />
                <span>
                  <strong>No account needed.</strong> Your library, backlog, and detected playtime stay on this PC.{" "}
                  <button type="button" className="text-link" onClick={openAuth}>
                    Sign in or create an account
                  </button>{" "}
                  only if you want cloud sync.
                </span>
              </div>
            ) : null}
            <form className="account-form" onSubmit={saveProfile}>
              <div className="profile-image-editor">
                <div className="profile-banner-upload">
                  {bannerImage ? (
                    <img className="profile-banner-preview" src={bannerImage} alt="Profile banner preview" />
                  ) : (
                    <span className="field-hint">No banner yet. A banner is a 1024 × 512 PNG, JPEG, or WebP image up to 1 MB.</span>
                  )}
                  <div className="profile-image-actions">
                    <label className="btn btn-secondary btn-sm" htmlFor="profile-banner-input">
                      {uploading === "banner" ? <LoaderCircle size={14} className="spin" aria-hidden="true" /> : <Upload size={14} aria-hidden="true" />}
                      Upload banner
                    </label>
                    <input
                      id="profile-banner-input"
                      className="sr-only"
                      type="file"
                      accept={PROFILE_IMAGE_ACCEPT}
                      aria-label="Upload banner"
                      onChange={(event) => void pickImage(event, "banner")}
                      disabled={uploading !== null || savingProfile}
                    />
                    {bannerImage ? (
                      <button type="button" className="btn btn-ghost btn-sm" onClick={() => void removeImage("banner")} disabled={uploading !== null}>
                        <Trash2 size={14} aria-hidden="true" /> Remove banner
                      </button>
                    ) : null}
                  </div>
                </div>
                <div className="account-avatar-row">
                  <Avatar name={name || snapshot.profile.displayName} color={avatarColor} image={avatarImage} size="lg" />
                  <div>
                    <span className="field-label" style={{ marginBottom: 8 }}>Profile picture and avatar color</span>
                    <div className="color-row" role="group" aria-label="Avatar color">
                      {CAP_COLORS.map((color) => (
                        <button key={color} type="button" className={`color-swatch${avatarColor === color ? " active" : ""}`} style={{ background: color }} aria-label={`Use avatar color ${color}`} aria-pressed={avatarColor === color} onClick={() => setAvatarColor(color)} />
                      ))}
                    </div>
                    <div className="profile-image-actions">
                      <label className="btn btn-secondary btn-sm" htmlFor="profile-avatar-input">
                        {uploading === "avatar" ? <LoaderCircle size={14} className="spin" aria-hidden="true" /> : <Upload size={14} aria-hidden="true" />}
                        Upload picture
                      </label>
                      <input
                        id="profile-avatar-input"
                        className="sr-only"
                        type="file"
                        accept={PROFILE_IMAGE_ACCEPT}
                        aria-label="Upload profile picture"
                        onChange={(event) => void pickImage(event, "avatar")}
                        disabled={uploading !== null || savingProfile}
                      />
                      {avatarImage ? (
                        <button type="button" className="btn btn-ghost btn-sm" onClick={() => void removeImage("avatar")} disabled={uploading !== null}>
                          <Trash2 size={14} aria-hidden="true" /> Remove picture
                        </button>
                      ) : null}
                    </div>
                    <p className="field-hint">Resized to 256 × 256. PNG, JPEG, or WebP up to 512 KB. Without a picture, your initials show on the avatar color.</p>
                  </div>
                </div>
              </div>
              <div className="form-row">
                <div>
                  <label className="field-label" htmlFor="settings-name">Display name</label>
                  <input id="settings-name" className="input" value={name} onChange={(event) => setName(event.target.value)} maxLength={60} disabled={savingProfile} />
                </div>
                {snapshot.account ? (
                  <div>
                    <label className="field-label" htmlFor="settings-email">Email</label>
                    <input id="settings-email" className="input" value={snapshot.account.email} readOnly disabled aria-describedby="settings-email-hint" />
                    <p className="field-hint" id="settings-email-hint">Email changes are handled by account management on the cloud service.</p>
                  </div>
                ) : (
                  <div>
                    <span className="field-label">Cloud account</span>
                    <p className="field-hint" style={{ marginTop: 8 }}>Not signed in. Cloud sync is optional.</p>
                  </div>
                )}
              </div>
              <div>
                <label className="field-label" htmlFor="settings-bio">Bio <span className="faint">({bio.length}/280)</span></label>
                <textarea id="settings-bio" className="textarea" rows={2} value={bio} onChange={(event) => setBio(event.target.value)} maxLength={280} placeholder="A line about the games you love." disabled={savingProfile} />
              </div>
              {profileError ? (
                <div className="field-error" role="alert"><CircleAlert size={15} aria-hidden="true" /> {profileError}</div>
              ) : null}
              <div className="account-actions">
                <button type="submit" className="btn btn-primary" disabled={!dirty || savingProfile}>
                  {savingProfile ? <LoaderCircle size={15} className="spin" aria-hidden="true" /> : <Save size={15} aria-hidden="true" />}
                  Save profile
                </button>
                {snapshot.account ? (
                  <button type="button" className="btn btn-ghost" onClick={() => void run(() => bridge.logout(), { success: "Signed out. Your cached library stays on this device." })}>
                    <LogOut size={15} aria-hidden="true" /> Sign out
                  </button>
                ) : null}
              </div>
            </form>
          </section>

          <section className="panel panel-pad" aria-labelledby="settings-steam">
            <div className="widget-head">
              <div>
                <h2 className="panel-title" id="settings-steam">Steam</h2>
                <p className="panel-sub">
                  Connect Steam to add owned games without a Web API key and without a public profile. Installed Steam games show in your Library
                  from the local scan. The Web API key below is an optional alternative.
                </p>
              </div>
              <span className="badge badge-plum">Optional</span>
            </div>
            <SteamConnectCard />
            <div className="settings-subsection">
              <h3 className="panel-title panel-title-sm">Alternative: Steam Web API key</h3>
              <p className="panel-sub">Optional second path. It needs a public profile and a Steam Web API key.</p>
            </div>
            <SteamKeySetup />
          </section>

          <section className="panel panel-pad" aria-labelledby="settings-appearance">
            <div className="widget-head">
              <div>
                <h2 className="panel-title" id="settings-appearance">Appearance</h2>
                <p className="panel-sub">Themes set tokens; these preferences tune how the dashboard uses them.</p>
              </div>
              <button type="button" className="section-link" onClick={() => navigate("themes")}>
                <Palette size={14} aria-hidden="true" /> All themes
              </button>
            </div>
            <div className="appearance-theme-row">
              {snapshot.themes.filter((theme) => theme.source === "builtin").map((theme) => {
                const active = theme.id === snapshot.activeThemeId;
                return (
                  <button key={theme.id} type="button" className={`appearance-theme${active ? " active" : ""}`} onClick={() => void applyTheme(theme.id, theme.name)} aria-pressed={active}>
                    <span className="appearance-theme-swatch" style={{ background: theme.preview.background, color: theme.preview.text }} aria-hidden="true">
                      <i style={{ background: theme.preview.surface }} />
                      <b style={{ background: theme.preview.accent }} />
                      <em style={{ background: theme.tokens["--nx-secondary"] ?? theme.preview.accent }} />
                    </span>
                    <span>
                      <strong>{theme.name}</strong>
                      <small>{theme.compatibility.colorMode === "dark" ? "Dark theme" : "Light theme"}{active ? " · active" : ""}</small>
                    </span>
                  </button>
                );
              })}
            </div>
            <div className="appearance-options">
              <div>
                <span className="field-label">Background</span>
                <div className="segmented" role="group" aria-label="Background">
                  {([
                    ["ambient", "Ambient"],
                    ["plum", "Plum"],
                    ["graphite", "Graphite"],
                    ["none", "Flat"],
                  ] as Array<[AppearanceSettings["background"], string]>).map(([value, label]) => (
                    <button key={value} type="button" aria-pressed={snapshot.appearance.background === value} onClick={() => void setAppearance({ background: value })}>{label}</button>
                  ))}
                </div>
              </div>
              <div>
                <span className="field-label">Card density</span>
                <div className="segmented" role="group" aria-label="Card density">
                  {(["comfortable", "compact"] as const).map((value) => (
                    <button key={value} type="button" aria-pressed={snapshot.appearance.cardDensity === value} onClick={() => void setAppearance({ cardDensity: value })}>
                      {value === "comfortable" ? "Comfortable" : "Compact"}
                    </button>
                  ))}
                </div>
              </div>
              <div className="switch-row appearance-motion">
                <div className="switch-row-copy">
                  <strong>Reduce motion</strong>
                  <span>Disables entrance, hover, and transition movement. The operating system’s reduced-motion preference is always respected too.</span>
                </div>
                <button type="button" className="switch" role="switch" aria-checked={snapshot.appearance.reduceMotion} aria-label="Reduce motion" onClick={() => void setAppearance({ reduceMotion: !snapshot.appearance.reduceMotion })} />
              </div>
            </div>
          </section>

          <section className="panel panel-pad" aria-labelledby="settings-platforms">
            <div className="widget-head">
              <div>
                <h2 className="panel-title" id="settings-platforms">Platform capability matrix</h2>
                <p className="panel-sub">Every integration states its real limits. A planned platform is never shown as working.</p>
              </div>
              <button type="button" className="section-link" onClick={() => navigate("library")}>
                <RefreshCw size={14} aria-hidden="true" /> Scans are in Library
              </button>
            </div>
            <div className="matrix-legend" aria-hidden="true">
              <span><CircleCheck size={15} className="cap-icon supported" /> Supported</span>
              <span><KeyRound size={15} className="cap-icon credentials" /> Optional credentials</span>
              <span><Minus size={15} className="cap-icon unavailable" /> Not available</span>
            </div>
            <PlatformMatrix platforms={snapshot.platforms} />
            <div className="platform-details">
              {snapshot.platforms.map((platform) => (
                <details key={platform.platform} className="platform-detail">
                  <summary>
                    <span>{PLATFORM_LABELS[platform.platform]}</span>
                    <span className={`badge ${platform.integrationStatus === "available" ? "badge-accent" : platform.integrationStatus === "local_only" ? "badge-plum" : "badge-neutral"}`}>
                      {platform.integrationStatus === "available" ? "Available" : platform.integrationStatus === "local_only" ? "Local detection" : "Planned"}
                    </span>
                  </summary>
                  <p className="platform-detail-summary">{platform.summary}</p>
                  <dl className="platform-cap-list">
                    {CAPABILITY_LABELS.map(([key, label]) => {
                      const capability = platform.capabilities[key];
                      return (
                        <div key={key}>
                          <dt>{levelIcon(capability.level, LEVEL_LABEL[capability.level])}<span>{label}</span></dt>
                          <dd><strong>{LEVEL_LABEL[capability.level]}.</strong> {capability.detail}</dd>
                        </div>
                      );
                    })}
                  </dl>
                </details>
              ))}
            </div>
          </section>
        </div>

        <aside className="settings-side">
          <section className="panel panel-pad" aria-labelledby="settings-sync">
            <div className="widget-head">
              <div>
                <h2 className="panel-title" id="settings-sync">Sync &amp; local data</h2>
                <p className="panel-sub">Local SQLite is authoritative. The cloud is a sync partner, not a requirement for your library.</p>
              </div>
            </div>
            <dl className="sync-facts">
              <div><dt>Mode</dt><dd>{snapshot.mode === "preview" ? "Browser preview (local only)" : "Desktop core"}</dd></div>
              <div><dt>Status</dt><dd><span className="sync-facts-dot" data-state={snapshot.mode === "preview" ? "preview" : snapshot.sync.failed > 0 ? "error" : "ok"} aria-hidden="true" />{syncStateLabel}</dd></div>
              <div><dt>Last sync</dt><dd>{snapshot.sync.lastSyncAt ? formatRelative(snapshot.sync.lastSyncAt) : "Never"}</dd></div>
              <div><dt>Waiting to push</dt><dd className="mono">{snapshot.sync.pending}</dd></div>
              <div><dt>Rejected / failed</dt><dd className="mono">{snapshot.sync.failed}</dd></div>
              <div><dt>Pull cursor</dt><dd className="mono">{snapshot.sync.lastPullCursor}</dd></div>
            </dl>
            {snapshot.sync.lastError ? (
              <div className="callout danger" style={{ marginTop: 12 }}>
                <CircleAlert size={15} aria-hidden="true" />
                <span><strong>Last sync error.</strong> {snapshot.sync.lastError}</span>
              </div>
            ) : null}
            <button type="button" className="btn btn-secondary btn-block" style={{ marginTop: 14 }} onClick={() => void syncNow()} disabled={syncing}>
              {syncing ? <LoaderCircle size={15} className="spin" aria-hidden="true" /> : <RefreshCw size={15} aria-hidden="true" />}
              {syncing ? "Syncing…" : "Sync now"}
            </button>
            <ul className="sync-notes">
              <li><ShieldCheck size={14} aria-hidden="true" /> Only favorites, backlog, collections, profile settings, and chosen theme id sync. Installation paths, launch profiles, sessions, and the extension sandbox stay device-local.</li>
              <li><HardDrive size={14} aria-hidden="true" /> Local database backup exists in the Rust core using SQLite <code>VACUUM INTO</code>. Backup and restore controls are not wired into this UI build yet.</li>
              {snapshot.mode === "preview" ? (
                <li><Info size={14} aria-hidden="true" /> Preview changes live in this browser’s localStorage. Nothing is uploaded, and no sync is simulated.</li>
              ) : null}
            </ul>
          </section>

          <section className="panel panel-pad" aria-labelledby="settings-about">
            <div className="widget-head">
              <div>
                <h2 className="panel-title" id="settings-about">About Nexora</h2>
                <p className="panel-sub">Quadton Nexora brings owned games, honest platform limits, and local performance into one desktop app.</p>
              </div>
            </div>
            <dl className="sync-facts">
              <div><dt>Version</dt><dd className="mono">{snapshot.appVersion}</dd></div>
              <div><dt>Interface</dt><dd>Tauri 2 + React + TypeScript</dd></div>
              <div><dt>Core</dt><dd>Rust · SQLite · Wasmtime</dd></div>
              <div><dt>Active theme</dt><dd>{snapshot.activeTheme.name} v{snapshot.activeTheme.version}</dd></div>
              <div><dt>Profile updated</dt><dd>{formatDate(snapshot.profile.updatedAt)}</dd></div>
            </dl>
            <p className="field-hint" style={{ marginTop: 12 }}>
              {snapshot.mode === "preview"
                ? "Native bundles must be built on each target operating system. In this browser preview the interface runs against local preview data, not the Rust core."
                : "This desktop build runs against the Rust core and its local SQLite database on this PC. Platform scans, ownership checks, and launching happen locally."}
            </p>
          </section>

          {snapshot.mode === "preview" ? (
            <section className="panel panel-pad danger-zone" aria-labelledby="settings-preview">
              <div className="widget-head">
                <div>
                  <h2 className="panel-title" id="settings-preview">Preview data</h2>
                  <p className="panel-sub">Reset the sample library, backlog, imports, and preferences stored in this browser.</p>
                </div>
              </div>
              <button type="button" className="btn btn-danger btn-block" onClick={() => setResetOpen(true)}>
                <RotateCcw size={15} aria-hidden="true" /> Reset preview data
              </button>
            </section>
          ) : null}
        </aside>
      </div>

      {resetOpen ? (
        <Modal
          open
          onClose={() => setResetOpen(false)}
          title="Reset preview data?"
          description="This clears changes stored in this browser and restores the sample library. It only affects preview data, never a desktop database or cloud account."
          footer={
            <>
              <button type="button" className="btn btn-ghost" onClick={() => setResetOpen(false)} disabled={resetting}>Cancel</button>
              <button type="button" className="btn btn-danger" onClick={() => void resetPreview()} disabled={resetting}>
                {resetting ? <LoaderCircle size={15} className="spin" aria-hidden="true" /> : <RotateCcw size={15} aria-hidden="true" />}
                Reset preview data
              </button>
            </>
          }
        >
          <div className="callout warning">
            <CircleAlert size={15} aria-hidden="true" />
            <span>Favorites, backlog changes, imported themes, wishlist items, profile changes, and play sessions added in preview mode will be discarded.</span>
          </div>
        </Modal>
      ) : null}
    </div>
  );
}
