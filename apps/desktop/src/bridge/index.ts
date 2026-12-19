import { DemoBridge } from "./demoBridge";
import { isTauriRuntime, type NexoraBridge } from "./contract";
import { TauriBridge } from "./tauriBridge";

let bridge: NexoraBridge | null = null;

export function getBridge(): NexoraBridge {
  if (!bridge) {
    bridge = isTauriRuntime() ? new TauriBridge() : new DemoBridge();
  }
  return bridge;
}

/** Test hook: inject a bridge instance (for example a fake) before mounting the app. */
export function setBridge(next: NexoraBridge | null): void {
  bridge = next;
}

export type { NexoraBridge } from "./contract";
