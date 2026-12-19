export const PAGE_IDS = ["dashboard", "library", "backlog", "insights", "discover", "themes", "extensions", "friends", "settings"] as const;

export type PageId = (typeof PAGE_IDS)[number];

export const PAGE_LABELS: Record<PageId, string> = {
  dashboard: "Dashboard",
  library: "Library",
  backlog: "Backlog",
  insights: "Insights",
  discover: "Discover",
  themes: "Themes",
  extensions: "Extensions",
  friends: "Friends",
  settings: "Settings",
};

export const PAGE_GROUPS: Array<{ label: string; pages: PageId[] }> = [
  { label: "Workspace", pages: ["dashboard", "library", "backlog", "insights", "discover"] },
  { label: "Community", pages: ["themes", "extensions", "friends"] },
];

export function isPageId(value: string): value is PageId {
  return (PAGE_IDS as readonly string[]).includes(value);
}

export function pageFromHash(hash: string): PageId {
  const cleaned = hash.replace(/^#\/?/, "").split("?")[0];
  return isPageId(cleaned) ? cleaned : "dashboard";
}
