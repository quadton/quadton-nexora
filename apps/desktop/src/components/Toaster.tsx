import { CircleAlert, CircleCheck, Info, X } from "lucide-react";
import { useApp } from "../state/AppContext";

export function Toaster() {
  const { toasts, dismissToast } = useApp();
  if (toasts.length === 0) return null;
  return (
    <div className="toast-region" role="region" aria-label="Notifications" aria-live="polite">
      {toasts.map((toast) => (
        <div key={toast.id} className={`toast ${toast.kind}`} role={toast.kind === "error" ? "alert" : "status"}>
          <span className="toast-icon" aria-hidden="true">
            {toast.kind === "success" ? <CircleCheck size={17} /> : toast.kind === "error" ? <CircleAlert size={17} /> : <Info size={17} />}
          </span>
          <span className="toast-copy">{toast.message}</span>
          <button type="button" className="toast-close" onClick={() => dismissToast(toast.id)} aria-label="Dismiss notification">
            <X size={14} aria-hidden="true" />
          </button>
        </div>
      ))}
    </div>
  );
}
