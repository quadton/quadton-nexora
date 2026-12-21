import type { ReactNode } from "react";
import { vi } from "vitest";
import { DemoBridge } from "../bridge/demoBridge";
import type { NexoraBridge } from "../bridge/contract";
import type { AppSnapshot } from "../types";
import { useApp } from "../state/AppContext";

export async function baseSnapshot(overrides: Partial<AppSnapshot> = {}): Promise<AppSnapshot> {
  const base = await new DemoBridge().bootstrap();
  return { ...base, account: null, platformAccounts: [], mode: "preview", ...overrides };
}

export function fakeBridge(snapshot: AppSnapshot, overrides: Record<string, unknown> = {}) {
  return {
    isDemo: true,
    bootstrap: vi.fn(async () => snapshot),
    scanPlatform: vi.fn(async (platform: string) => ({ platform, discovered: 0, installations: 0, warnings: [] })),
    connectSteamOwnership: vi.fn(),
    connectSteamWeb: vi.fn(),
    refreshSteamWeb: vi.fn(),
    repairSteamMetadata: vi.fn(async () => ({ checked: 0, updated: 0, remaining: 0, warnings: [] })),
    disconnectSteam: vi.fn(async () => {}),
    getActiveSession: vi.fn(async () => null),
    updateProfile: vi.fn(async () => {}),
    setProfileImage: vi.fn(async () => {}),
    removeProfileImage: vi.fn(async () => {}),
    setAppearance: vi.fn(async () => {}),
    activateTheme: vi.fn(async () => {}),
    setDashboard: vi.fn(async () => {}),
    logout: vi.fn(async () => {}),
    ...overrides,
  } as unknown as NexoraBridge;
}

/** Renders children only after AppProvider has loaded the snapshot. */
export function Ready({ children }: { children: ReactNode }) {
  const { status } = useApp();
  return status === "ready" ? <>{children}</> : null;
}
