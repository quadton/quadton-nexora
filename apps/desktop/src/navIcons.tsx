import { ChartColumn, Compass, LayoutDashboard, LibraryBig, ListChecks, Palette, Puzzle, Settings, Users, type LucideIcon } from "lucide-react";
import type { PageId } from "./nav";

export const NAV_ICONS: Record<PageId, LucideIcon> = {
  dashboard: LayoutDashboard,
  library: LibraryBig,
  backlog: ListChecks,
  insights: ChartColumn,
  discover: Compass,
  themes: Palette,
  extensions: Puzzle,
  friends: Users,
  settings: Settings,
};
