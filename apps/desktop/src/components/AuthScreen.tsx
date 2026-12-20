import { CircleAlert, Eye, EyeOff, Layers, LoaderCircle, ShieldCheck, WifiOff } from "lucide-react";
import { useState, type FormEvent } from "react";
import type { NexoraBridge } from "../bridge/contract";

interface AuthScreenProps {
  bridge: NexoraBridge;
  mode: "desktop" | "preview";
  onDone: () => Promise<void> | void;
  onCancel?: () => void;
}

export function AuthScreen({ bridge, mode, onDone, onCancel }: AuthScreenProps) {
  const [tab, setTab] = useState<"login" | "register">("login");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [displayName, setDisplayName] = useState("");
  const [showPassword, setShowPassword] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (busy) return;
    setError(null);
    const cleanEmail = email.trim();
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(cleanEmail)) {
      setError("Enter a valid email address.");
      return;
    }
    if (tab === "login" && password.length < 8) {
      setError("Password must contain at least 8 characters.");
      return;
    }
    if (tab === "register" && password.length < 10) {
      setError("Use at least 10 characters for your password.");
      return;
    }
    if (tab === "register" && !displayName.trim()) {
      setError("Enter a display name.");
      return;
    }
    setBusy(true);
    try {
      if (tab === "login") await bridge.login(cleanEmail, password);
      else await bridge.register(cleanEmail, password, displayName.trim());
      await onDone();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "We could not sign you in. Try again.");
    } finally {
      setBusy(false);
    }
  };

  const switchTab = (next: "login" | "register") => {
    setTab(next);
    setError(null);
  };

  return (
    <div className="auth-screen">
      <section className="auth-story" aria-labelledby="auth-story-title">
        <div className="auth-brand">
          <img src="/branding/nexora-feather-on-dark.svg" alt="" width={40} height={40} />
          <span>NEXORA</span>
        </div>
        <img className="auth-mark" src="/branding/nexora-feather.svg" alt="" aria-hidden="true" />
        <div className="auth-story-copy">
          <h1 id="auth-story-title">Every game you own. One quiet place.</h1>
          <p>Nexora brings your libraries together, keeps ownership and installations honest, and stays fast whether or not the cloud is reachable.</p>
          <ul className="auth-points">
            <li>
              <Layers size={17} aria-hidden="true" />
              <span>One library across Steam, Epic Games, GOG, and games you add yourself.</span>
            </li>
            <li>
              <ShieldCheck size={17} aria-hidden="true" />
              <span>Verified ownership, detected installs, and metadata are always kept separate.</span>
            </li>
            <li>
              <WifiOff size={17} aria-hidden="true" />
              <span>Your cached library and installed games keep working through cloud outages.</span>
            </li>
          </ul>
        </div>
        <p className="auth-foot">Quadton Nexora · {mode === "preview" ? "Desktop preview" : "Windows desktop"}</p>
      </section>

      <section className="auth-panel" aria-labelledby="auth-title">
        <div className="auth-card">
          {onCancel ? (
            <button type="button" className="section-link auth-back" onClick={onCancel}>
              Back to library
            </button>
          ) : null}
          <div className="auth-tabs" role="tablist" aria-label="Account">
            <button type="button" role="tab" aria-selected={tab === "login"} onClick={() => switchTab("login")} className={tab === "login" ? "active" : ""}>
              Sign in
            </button>
            <button type="button" role="tab" aria-selected={tab === "register"} onClick={() => switchTab("register")} className={tab === "register" ? "active" : ""}>
              Create account
            </button>
          </div>
          <h2 id="auth-title">{tab === "login" ? "Welcome back" : "Start your library"}</h2>
          <p className="auth-sub">
            {tab === "login"
              ? "Sign in to sync your library across devices. Cloud sign-in is optional; your local library works without it."
              : "One account keeps your library, backlog, and themes together across devices. It is optional."}
          </p>

          <form className="form-stack" onSubmit={submit} noValidate>
            {tab === "register" ? (
              <div>
                <label className="field-label" htmlFor="auth-name">
                  Display name
                </label>
                <input id="auth-name" name="name" className="input" autoComplete="nickname" value={displayName} onChange={(event) => setDisplayName(event.target.value)} placeholder="How friends will see you" maxLength={60} disabled={busy} />
              </div>
            ) : null}
            <div>
              <label className="field-label" htmlFor="auth-email">
                Email
              </label>
              <input id="auth-email" name="email" type="email" className="input" autoComplete="email" value={email} onChange={(event) => setEmail(event.target.value)} placeholder="you@example.com" disabled={busy} required />
            </div>
            <div>
              <label className="field-label" htmlFor="auth-password">
                Password
              </label>
              <div className="auth-password-wrap">
                <input
                  id="auth-password"
                  name="password"
                  type={showPassword ? "text" : "password"}
                  className="input"
                  autoComplete={tab === "login" ? "current-password" : "new-password"}
                  value={password}
                  onChange={(event) => setPassword(event.target.value)}
                  placeholder={tab === "register" ? "At least 10 characters" : "Your password"}
                  minLength={tab === "register" ? 10 : 8}
                  disabled={busy}
                  required
                />
                <button type="button" className="icon-button auth-password-toggle" onClick={() => setShowPassword((value) => !value)} aria-label={showPassword ? "Hide password" : "Show password"} aria-pressed={showPassword}>
                  {showPassword ? <EyeOff size={16} aria-hidden="true" /> : <Eye size={16} aria-hidden="true" />}
                </button>
              </div>
              {tab === "register" ? <p className="field-hint">Passwords are hashed with Argon2id on the server and never stored in plain text.</p> : null}
            </div>
            {error ? (
              <div className="field-error" role="alert">
                <CircleAlert size={15} aria-hidden="true" />
                <span>{error}</span>
              </div>
            ) : null}
            <button type="submit" className="btn btn-primary btn-lg btn-block" disabled={busy}>
              {busy ? <LoaderCircle size={17} className="spin" aria-hidden="true" /> : null}
              {busy ? (tab === "login" ? "Signing in…" : "Creating account…") : tab === "login" ? (mode === "preview" ? "Enter preview" : "Sign in") : "Create account"}
            </button>
          </form>

          {mode === "preview" ? (
            <div className="callout accent auth-note">
              <ShieldCheck size={15} aria-hidden="true" />
              <span>
                <strong>Preview mode.</strong> Any valid email and password opens the sample library. Nothing is sent anywhere and nothing is validated against a server.
              </span>
            </div>
          ) : (
            <div className="callout auth-note">
              <ShieldCheck size={15} aria-hidden="true" />
              <span>
                <strong>Local-first.</strong> After your first sign-in, your cached library stays available if the cloud service is unreachable. Access tokens are kept in the operating system credential store.
              </span>
            </div>
          )}
        </div>
      </section>
    </div>
  );
}
