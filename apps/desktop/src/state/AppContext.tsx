import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { getBridge } from "../bridge";
import { DemoBridge } from "../bridge/demoBridge";
import type { NexoraBridge } from "../bridge/contract";
import { gameNeedsSteamMetadata } from "../lib/steam";
import { applyThemeToDocument } from "../lib/themes";
import { pageFromHash, type PageId } from "../nav";
import type { AppSnapshot } from "../types";

export type ToastKind = "info" | "success" | "error";

export interface ToastItem {
  id: number;
  kind: ToastKind;
  message: string;
}

export interface RunOptions {
  success?: string;
  refresh?: boolean;
}

export interface AppContextValue {
  bridge: NexoraBridge;
  status: "loading" | "ready" | "error";
  bootError: string | null;
  snapshot: AppSnapshot | null;
  page: PageId;
  navigate: (page: PageId) => void;
  selectedGameId: string | null;
  openGame: (gameId: string) => void;
  closeGame: () => void;
  paletteOpen: boolean;
  setPaletteOpen: (open: boolean) => void;
  authOpen: boolean;
  openAuth: () => void;
  closeAuth: () => void;
  toasts: ToastItem[];
  dismissToast: (id: number) => void;
  toast: (message: string, kind?: ToastKind) => void;
  refresh: () => Promise<void>;
  retryBoot: () => void;
  run: <T>(task: () => Promise<T>, options?: RunOptions) => Promise<T | null>;
}

const AppContext = createContext<AppContextValue | null>(null);

function errorMessage(error: unknown): string {
  if (error instanceof Error && error.message) return error.message;
  if (typeof error === "string" && error) return error;
  return "Something went wrong. Try again.";
}

interface AppProviderProps {
  children: ReactNode;
  /** Test seam: inject a bridge instead of selecting the runtime adapter. */
  bridge?: NexoraBridge;
}

export function AppProvider({ children, bridge: injectedBridge }: AppProviderProps) {
  const bridgeRef = useRef<NexoraBridge>(injectedBridge ?? getBridge());
  const bridge = bridgeRef.current;
  const [status, setStatus] = useState<"loading" | "ready" | "error">("loading");
  const [bootError, setBootError] = useState<string | null>(null);
  const [snapshot, setSnapshot] = useState<AppSnapshot | null>(null);
  const [page, setPage] = useState<PageId>(() => pageFromHash(window.location.hash));
  const [selectedGameId, setSelectedGameId] = useState<string | null>(null);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [authOpen, setAuthOpen] = useState(false);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [bootAttempt, setBootAttempt] = useState(0);
  const toastId = useRef(0);
  const timers = useRef(new Map<number, ReturnType<typeof setTimeout>>());

  const dismissToast = useCallback((id: number) => {
    setToasts((current) => current.filter((item) => item.id !== id));
    const timer = timers.current.get(id);
    if (timer) {
      clearTimeout(timer);
      timers.current.delete(id);
    }
  }, []);

  const toast = useCallback(
    (message: string, kind: ToastKind = "info") => {
      toastId.current += 1;
      const id = toastId.current;
      setToasts((current) => [...current.slice(-3), { id, kind, message }]);
      const timer = setTimeout(() => dismissToast(id), kind === "error" ? 7000 : 4600);
      timers.current.set(id, timer);
    },
    [dismissToast],
  );

  const refresh = useCallback(async () => {
    const next = await bridge.bootstrap();
    setSnapshot(next);
    setStatus("ready");
    setBootError(null);
  }, [bridge]);

  useEffect(() => {
    let cancelled = false;
    setStatus("loading");
    bridge
      .bootstrap()
      .then((next) => {
        if (cancelled) return;
        setSnapshot(next);
        setStatus("ready");
        setBootError(null);
      })
      .catch((error: unknown) => {
        if (cancelled) return;
        setBootError(errorMessage(error));
        setStatus("error");
      });
    return () => {
      cancelled = true;
    };
  }, [bridge, bootAttempt]);

  useEffect(() => {
    return () => {
      for (const timer of timers.current.values()) clearTimeout(timer);
      timers.current.clear();
    };
  }, []);

  // Apply the validated active theme through CSSOM custom properties only.
  useEffect(() => {
    if (!snapshot) return;
    applyThemeToDocument(snapshot.activeTheme);
    document.documentElement.dataset.reduceMotion = String(snapshot.appearance.reduceMotion);
  }, [snapshot]);

  // The desktop process monitor starts and ends detected sessions in the Rust core. A light
  // three-second check keeps the banner and playtime totals in step without polling full data.
  useEffect(() => {
    if (!snapshot || snapshot.mode !== "desktop") return;
    let cancelled = false;
    let timer: number | undefined;
    const current = snapshot.activeSession;
    const check = async () => {
      try {
        const next = await bridge.getActiveSession();
        if (cancelled) return;
        const changed =
          (next?.gameId ?? null) !== (current?.gameId ?? null) ||
          (next?.startedAt ?? null) !== (current?.startedAt ?? null) ||
          (next?.source ?? null) !== (current?.source ?? null);
        if (changed) {
          await refresh();
          return;
        }
      } catch {
        // Keep the last snapshot if a single local monitor query fails.
      }
      if (!cancelled) timer = window.setTimeout(check, 3000);
    };
    timer = window.setTimeout(check, 2500);
    return () => {
      cancelled = true;
      if (timer !== undefined) window.clearTimeout(timer);
    };
  }, [bridge, refresh, snapshot]);

  useEffect(() => {
    const onHashChange = () => {
      setPage(pageFromHash(window.location.hash));
      try {
        window.scrollTo(0, 0);
      } catch {
        // jsdom and some embedded browsers do not implement scrollTo.
      }
    };
    window.addEventListener("hashchange", onHashChange);
    return () => window.removeEventListener("hashchange", onHashChange);
  }, []);

  // A signed-out account should not leave a previous user's game sheet open. A local profile
  // with no account is the normal first-run state, so only clear after an actual sign-out.
  const hadAccount = useRef(false);
  useEffect(() => {
    if (snapshot?.account) {
      hadAccount.current = true;
    } else if (snapshot && hadAccount.current) {
      hadAccount.current = false;
      setSelectedGameId(null);
      setPaletteOpen(false);
    }
  }, [snapshot]);

  // On desktop, scan local installs from every supported store once per app launch so a new
  // user sees installed titles without any key or sign-in. Failures keep the last snapshot.
  const localScanDone = useRef(false);
  useEffect(() => {
    if (!snapshot || snapshot.mode !== "desktop" || localScanDone.current) return;
    localScanDone.current = true;
    let cancelled = false;
    const scanLocal = async () => {
      let scanned = false;
      for (const platform of ["steam", "epic", "gog", "ea", "ubisoft", "battlenet", "rockstar", "amazon", "itch", "xbox"] as const) {
        try {
          await bridge.scanPlatform(platform);
          scanned = true;
        } catch {
          // A missing launcher or folder is normal; keep scanning the others.
        }
      }
      if (!scanned || cancelled) return;
      try {
        const next = await bridge.bootstrap();
        if (!cancelled) setSnapshot(next);
      } catch {
        // Keep the previous snapshot if the refresh fails.
      }
    };
    void scanLocal();
    return () => {
      cancelled = true;
    };
  }, [bridge, snapshot]);

  // On desktop, repair saved Steam games that still show a placeholder title or no artwork.
  // One read-only public lookup per library load, only when Steam is connected and data is missing.
  const steamRepairDone = useRef(false);
  useEffect(() => {
    if (!snapshot || snapshot.mode !== "desktop" || steamRepairDone.current) return;
    const steamConnected = snapshot.platformAccounts.some(
      (account) => account.platform === "steam" && account.connectionState === "connected",
    );
    if (!steamConnected || !snapshot.games.some(gameNeedsSteamMetadata)) return;
    steamRepairDone.current = true;
    const repair = async () => {
      try {
        const report = await bridge.repairSteamMetadata();
        if (report.updated > 0) {
          const next = await bridge.bootstrap();
          setSnapshot(next);
        }
        const why = report.warnings?.[0];
        if (why) {
          toast(why, report.remaining > 0 ? "error" : "info");
        }
      } catch (error) {
        toast(`Steam game details could not be loaded. ${errorMessage(error)}`, "error");
      }
    };
    void repair();
  }, [bridge, snapshot, toast]);

  const navigate = useCallback((next: PageId) => {
    setPaletteOpen(false);
    if (window.location.hash !== `#/${next}`) {
      window.location.hash = `#/${next}`;
    }
    setPage(next);
    try {
      window.scrollTo(0, 0);
    } catch {
      // ignore
    }
  }, []);

  const openGame = useCallback((gameId: string) => {
    setPaletteOpen(false);
    setSelectedGameId(gameId);
  }, []);

  const closeGame = useCallback(() => setSelectedGameId(null), []);
  const openAuth = useCallback(() => setAuthOpen(true), []);
  const closeAuth = useCallback(() => setAuthOpen(false), []);

  const run = useCallback(
    async <T,>(task: () => Promise<T>, options?: RunOptions): Promise<T | null> => {
      try {
        const result = await task();
        if (options?.refresh !== false) await refresh();
        if (options?.success) toast(options.success, "success");
        return result;
      } catch (error) {
        toast(errorMessage(error), "error");
        return null;
      }
    },
    [refresh, toast],
  );

  const retryBoot = useCallback(() => setBootAttempt((value) => value + 1), []);

  // Global command palette shortcuts: Ctrl/Cmd+K, and "/" outside editable fields.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setPaletteOpen((open) => !open);
        return;
      }
      if (event.key === "/" && !event.metaKey && !event.ctrlKey && !event.altKey) {
        const target = event.target as HTMLElement | null;
        const tag = target?.tagName?.toLowerCase();
        if (tag === "input" || tag === "textarea" || tag === "select" || target?.isContentEditable) return;
        if (document.querySelector('[role="dialog"]')) return;
        event.preventDefault();
        setPaletteOpen(true);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const value = useMemo<AppContextValue>(
    () => ({
      bridge,
      status,
      bootError,
      snapshot,
      page,
      navigate,
      selectedGameId,
      openGame,
      closeGame,
      paletteOpen,
      setPaletteOpen,
      authOpen,
      openAuth,
      closeAuth,
      toasts,
      dismissToast,
      toast,
      refresh,
      retryBoot,
      run,
    }),
    [bridge, status, bootError, snapshot, page, navigate, selectedGameId, openGame, closeGame, paletteOpen, authOpen, toasts, dismissToast, toast, refresh, retryBoot, run],
  );

  return <AppContext.Provider value={value}>{children}</AppContext.Provider>;
}

export function useApp(): AppContextValue {
  const context = useContext(AppContext);
  if (!context) throw new Error("useApp must be used inside AppProvider.");
  return context;
}

/** Convenience selector hook for pages that only mount with a loaded snapshot. */
export function useSnapshot(): AppSnapshot {
  const { snapshot } = useApp();
  if (!snapshot) throw new Error("Your data is not loaded yet.");
  return snapshot;
}

export { DemoBridge };
