import type { ComponentType } from "react";
import type { PageId } from "../nav";
import { BacklogPage } from "../pages/BacklogPage";
import { DashboardPage } from "../pages/DashboardPage";
import { DiscoverPage } from "../pages/DiscoverPage";
import { ExtensionsPage } from "../pages/ExtensionsPage";
import { FriendsPage } from "../pages/FriendsPage";
import { InsightsPage } from "../pages/InsightsPage";
import { LibraryPage } from "../pages/LibraryPage";
import { SettingsPage } from "../pages/SettingsPage";
import { ThemesPage } from "../pages/ThemesPage";
import { useApp } from "../state/AppContext";
import { ActiveSessionBanner } from "./ActiveSessionBanner";
import { CommandPalette } from "./CommandPalette";
import { GameDetailSheet } from "./GameDetailSheet";
import { Sidebar } from "./Sidebar";
import { Toaster } from "./Toaster";
import { Topbar } from "./Topbar";

const PAGES: Record<PageId, ComponentType> = {
  dashboard: DashboardPage,
  library: LibraryPage,
  backlog: BacklogPage,
  insights: InsightsPage,
  discover: DiscoverPage,
  themes: ThemesPage,
  extensions: ExtensionsPage,
  friends: FriendsPage,
  settings: SettingsPage,
};

export function AppShell() {
  const { page } = useApp();
  const Page = PAGES[page];

  return (
    <div className="app-shell">
      <button
        type="button"
        className="skip-link"
        onClick={() => {
          const main = document.getElementById("main-content");
          main?.focus({ preventScroll: false });
          main?.scrollIntoView?.({ block: "start" });
        }}
      >
        Skip to main content
      </button>
      <Sidebar />
      <div className="app-main">
        <Topbar />
        <main className="content" id="main-content" tabIndex={-1}>
          <ActiveSessionBanner />
          <Page />
        </main>
      </div>
      <GameDetailSheet />
      <CommandPalette />
      <Toaster />
    </div>
  );
}
