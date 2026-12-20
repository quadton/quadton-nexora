import { CircleAlert, RotateCcw } from "lucide-react";
import type { ReactNode } from "react";
import { AppShell } from "./components/AppShell";
import { AuthScreen } from "./components/AuthScreen";
import { Toaster } from "./components/Toaster";
import { AppProvider, useApp } from "./state/AppContext";

function BootScreen() {
  return (
    <div className="boot-screen">
      <div className="boot-card" role="status" aria-live="polite">
        <img src="/branding/nexora-feather-on-dark.svg" alt="" />
        <h1>Opening your library</h1>
        <p>Loading local data and checking your session.</p>
        <div className="boot-bar" aria-hidden="true" />
      </div>
    </div>
  );
}

function ErrorScreen() {
  const { bootError, retryBoot } = useApp();
  return (
    <div className="error-screen">
      <div className="error-card" role="alert">
        <div className="empty-icon">
          <CircleAlert size={20} aria-hidden="true" />
        </div>
        <h1>Nexora could not open your library</h1>
        <p>{bootError ?? "The local core did not respond. Your data on disk has not been changed."}</p>
        <button type="button" className="btn btn-secondary" onClick={retryBoot}>
          <RotateCcw size={15} aria-hidden="true" /> Try again
        </button>
      </div>
    </div>
  );
}

export function Root() {
  const { status, snapshot, bridge, refresh, authOpen, closeAuth } = useApp();
  let content: ReactNode;
  if (status === "loading") content = <BootScreen />;
  else if (status === "error" || !snapshot) content = <ErrorScreen />;
  else if (authOpen) {
    content = (
      <>
        <AuthScreen
          bridge={bridge}
          mode={snapshot.mode}
          onDone={async () => {
            await refresh();
            closeAuth();
          }}
          onCancel={closeAuth}
        />
        <Toaster />
      </>
    );
  } else {
    // No account gate: a local profile opens the full app on first launch.
    content = <AppShell />;
  }
  const background = snapshot?.appearance.background ?? "ambient";
  return (
    <div className="app-root" data-background={background} data-density={snapshot?.appearance.cardDensity ?? "comfortable"}>
      <div className="ambient-layer" aria-hidden="true" />
      {content}
    </div>
  );
}

export function App() {
  return (
    <AppProvider>
      <Root />
    </AppProvider>
  );
}
