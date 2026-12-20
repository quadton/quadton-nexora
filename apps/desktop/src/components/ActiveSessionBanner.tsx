import { Square } from "lucide-react";
import { useEffect, useState } from "react";
import { formatElapsed } from "../lib/format";
import { useApp, useSnapshot } from "../state/AppContext";

/** Only this strip runs a per-second clock, and only while a session is active. */
export function ActiveSessionBanner() {
  const { bridge, run } = useApp();
  const snapshot = useSnapshot();
  const [nowMs, setNowMs] = useState(() => Date.now());
  const [ending, setEnding] = useState(false);
  const active = snapshot.activeSession;

  useEffect(() => {
    if (!active) return;
    setNowMs(Date.now());
    const timer = window.setInterval(() => setNowMs(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [active]);

  if (!active) return null;
  const game = snapshot.games.find((item) => item.id === active.gameId);

  const endPreview = async () => {
    if (ending) return;
    setEnding(true);
    await run(() => bridge.stopPreviewSession(), { success: "Preview session ended and saved to your activity." });
    setEnding(false);
  };

  return (
    <div className="session-banner" role="status" aria-live="off">
      <span className="session-pulse" aria-hidden="true" />
      <span className="session-banner-title">{active.source === "preview" ? "Preview session" : "Detected playtime"}</span>
      <span className="session-banner-game">{game?.title ?? "Game"}</span>
      <span className="session-banner-time mono">{formatElapsed(active.startedAt, nowMs)}</span>
      <span className="session-banner-note">{active.source === "preview" ? "Simulated on this PC. Nothing is launched." : "Tracking stops automatically when the game closes."}</span>
      {active.source === "preview" ? (
        <button type="button" className="btn btn-secondary btn-sm" onClick={endPreview} disabled={ending}>
          <Square size={12} aria-hidden="true" />
          {ending ? "Saving…" : "End preview session"}
        </button>
      ) : null}
    </div>
  );
}
