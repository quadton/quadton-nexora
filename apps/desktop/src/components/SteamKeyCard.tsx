import { Gamepad2, X } from "lucide-react";
import { useState } from "react";
import { useApp, useSnapshot } from "../state/AppContext";

export const STEAM_CARD_DISMISSED_KEY = "nexora.steam-card-dismissed.v1";

function readDismissed(): boolean {
  try {
    return localStorage.getItem(STEAM_CARD_DISMISSED_KEY) === "1";
  } catch {
    return false;
  }
}

/** Soft, dismissible reminder that connecting Steam is optional. Hidden once a Steam account is connected. */
export function SteamKeyCard() {
  const snapshot = useSnapshot();
  const { navigate } = useApp();
  const [dismissed, setDismissed] = useState(readDismissed);

  const connected = snapshot.platformAccounts.some((account) => account.platform === "steam" && account.connectionState === "connected");
  if (connected || dismissed) return null;

  const dismiss = () => {
    setDismissed(true);
    try {
      localStorage.setItem(STEAM_CARD_DISMISSED_KEY, "1");
    } catch {
      // Dismissing still hides the card for this session if storage is unavailable.
    }
  };

  return (
    <section className="panel panel-pad steam-key-card" aria-labelledby="steam-connect-card-title">
      <div className="widget-head">
        <div className="steam-key-card-copy">
          <span className="empty-icon steam-key-icon" aria-hidden="true">
            <Gamepad2 size={17} />
          </span>
          <div>
            <h2 className="panel-title" id="steam-connect-card-title">
              Connect Steam for owned games (optional)
            </h2>
            <p className="panel-sub">
              Installed games already show in your Library. Connect Steam in Settings to add owned games and Steam play time. You do not need a key or a
              public profile. Sign-in opens in its own window, is read-only, and stays on this PC.
            </p>
          </div>
        </div>
        <div className="steam-key-card-actions">
          <button type="button" className="btn btn-secondary btn-sm" onClick={() => navigate("settings")}>
            Connect Steam in Settings
          </button>
          <button type="button" className="icon-button" aria-label="Dismiss Steam card" title="Dismiss" onClick={dismiss}>
            <X size={15} aria-hidden="true" />
          </button>
        </div>
      </div>
    </section>
  );
}
