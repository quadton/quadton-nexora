import type { DemoBridge } from "./demoBridge";
import type { TauriBridge } from "./tauriBridge";

/**
 * The single seam between the React UI and the Rust core. In Tauri it is implemented by
 * TauriBridge (explicit IPC commands); in a plain browser it is implemented by DemoBridge
 * (localStorage-only preview data). Components depend on this interface, never on Tauri.
 */
export type NexoraBridge = DemoBridge | TauriBridge;

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && typeof window.__TAURI_INTERNALS__ !== "undefined";
}
