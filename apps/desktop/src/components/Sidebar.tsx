import { LogOut, Moon, Sun } from "lucide-react";
import { useState } from "react";
import { initials } from "../lib/format";
import { PAGE_GROUPS, PAGE_LABELS, type PageId } from "../nav";
import { NAV_ICONS } from "../navIcons";
import { useApp, useSnapshot } from "../state/AppContext";

export function Sidebar() {
  const { page, navigate, bridge, run } = useApp();
  const snapshot = useSnapshot();
  const [switching, setSwitching] = useState(false);

  const targetTheme = snapshot.themes.find((theme) => theme.id === (snapshot.activeTheme.compatibility.colorMode === "dark" ? "nexora-daybreak" : "nexora-obsidian")) ?? snapshot.themes[0];
  const counts: Partial<Record<PageId, number>> = {
    library: snapshot.games.length,
    backlog: snapshot.backlog.stats.active,
  };

  const toggleTheme = async () => {
    if (!targetTheme || switching) return;
    setSwitching(true);
    await run(() => bridge.activateTheme(targetTheme.id), { success: `Theme changed to ${targetTheme.name}.` });
    setSwitching(false);
  };

  const renderLink = (id: PageId) => {
    const Icon = NAV_ICONS[id];
    const active = page === id;
    return (
      <a
        key={id}
        href={`#/${id}`}
        className={`nav-item${active ? " active" : ""}`}
        aria-current={active ? "page" : undefined}
        title={PAGE_LABELS[id]}
        onClick={(event) => {
          event.preventDefault();
          navigate(id);
        }}
      >
        <Icon className="nav-icon" aria-hidden="true" strokeWidth={1.8} />
        <span className="nav-text">{PAGE_LABELS[id]}</span>
        {counts[id] !== undefined ? <span className="nav-count">{counts[id]}</span> : null}
      </a>
    );
  };

  return (
    <aside className="sidebar" aria-label="Primary navigation">
      <a
        href="#/dashboard"
        className="brand"
        aria-label="Nexora dashboard"
        onClick={(event) => {
          event.preventDefault();
          navigate("dashboard");
        }}
      >
        <img src="/branding/nexora-feather.svg" alt="" width={30} height={30} />
        <span className="brand-word">NEXORA</span>
      </a>
      <nav className="nav-scroll" aria-label="Sections">
        {PAGE_GROUPS.map((group) => (
          <div className="nav-group" key={group.label}>
            <div className="nav-group-label">{group.label}</div>
            <div className="nav-list">{group.pages.map(renderLink)}</div>
          </div>
        ))}
        <div className="nav-group nav-settings">
          <div className="nav-list">{renderLink("settings")}</div>
        </div>
      </nav>
      <div className="sidebar-footer">
        {targetTheme ? (
          <button type="button" className="theme-quick" onClick={toggleTheme} disabled={switching} title={`Switch to ${targetTheme.name}`} aria-label={`Switch theme to ${targetTheme.name}`}>
            <span className="theme-swatch" aria-hidden="true">
              <i style={{ background: "#60466F" }} />
              <i style={{ background: "#C5F36A" }} />
            </span>
            <span className="theme-quick-text">
              <strong>{snapshot.activeTheme.name}</strong>
              <span>{targetTheme.compatibility.colorMode === "light" ? "Switch to light" : "Switch to dark"}</span>
            </span>
            {targetTheme.compatibility.colorMode === "dark" ? <Moon size={16} aria-hidden="true" /> : <Sun size={16} aria-hidden="true" />}
          </button>
        ) : null}
        <div className="user-card">
          <span className="avatar avatar-sm" style={{ background: snapshot.profile.avatarColor }} aria-hidden="true">
            {initials(snapshot.profile.displayName)}
          </span>
          <div className="user-meta">
            <strong>{snapshot.profile.displayName}</strong>
            <span>{snapshot.account?.email ?? "Local profile"}</span>
          </div>
          {snapshot.account ? (
            <button type="button" className="icon-button" aria-label="Sign out" title="Sign out" onClick={() => void run(() => bridge.logout(), { success: "Signed out. Your local library stays on this device." })}>
              <LogOut size={16} aria-hidden="true" />
            </button>
          ) : null}
        </div>
      </div>
    </aside>
  );
}
