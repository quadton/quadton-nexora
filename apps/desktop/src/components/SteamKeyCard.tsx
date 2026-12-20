import { KeyRound, X } from "lucide-react";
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

/** Soft, dismissible reminder that a Steam key is optional. Hidden once a Steam account is connected. */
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
    <section className="panel panel-pad steam-key-card" aria-labelledby="steam-key-card-title">
      <div className="widget-head">
        <div className="steam-key-card-copy">
          <span className="empty-icon steam-key-icon" aria-hidden="true">
            <KeyRound size={17} />
          </span>
          <div>
            <h2 className="panel-title" id="steam-key-card-title">
              Add your Steam key (optional)
            </h2>
            <p className="panel-sub">
              Installed games already show in your Library. A Steam Web API key adds owned games and official Steam playtime. It is read-only and never
              sees your Steam password.
            </p>
          </div>
        </div>
        <div className="steam-key-card-actions">
          <button type="button" className="btn btn-secondary btn-sm" onClick={() => navigate("settings")}>
            Set up in Settings
          </button>
          <button type="button" className="icon-button" aria-label="Dismiss Steam key card" title="Dismiss" onClick={dismiss}>
            <X size={15} aria-hidden="true" />
          </button>
        </div>
      </div>
    </section>
  );
}
