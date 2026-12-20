import obsidian from "../../../../packages/themes/builtin/nexora-obsidian.json";
import daybreak from "../../../../packages/themes/builtin/nexora-daybreak.json";
import type { ThemeManifest, ThemeView } from "../types";

const HEX = /^#[0-9a-fA-F]{6}$/;
const ID = /^[a-z0-9][a-z0-9-]{1,47}$/;
const SEMVER = /^[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.-]+)?$/;
const SAFE_VERSION = /^[0-9]+\.[0-9]+\.[0-9]+$/;

export const BUILTIN_THEMES = [obsidian as ThemeManifest, daybreak as ThemeManifest];

/** Mirrors the Rust validator for immediate preview-mode feedback. The core validates again. */
export function validateTheme(input: unknown): ThemeManifest {
  if (!input || typeof input !== "object") throw new Error("Theme file must contain a theme.");
  const theme = input as Partial<ThemeManifest>;
  if (theme.schemaVersion !== "1.0") throw new Error("Theme file version must be 1.0.");
  if (typeof theme.id !== "string" || !ID.test(theme.id)) throw new Error("Theme ID must be 2–48 lowercase letters, numbers, or hyphens.");
  if (typeof theme.name !== "string" || theme.name.trim().length < 1 || theme.name.length > 60) throw new Error("Theme name must contain 1–60 characters.");
  if (typeof theme.version !== "string" || !SEMVER.test(theme.version)) throw new Error("Theme version must be a number like 1.0.0.");
  if (typeof theme.author !== "string" || theme.author.trim().length < 1) throw new Error("Theme author is required.");
  if (!theme.compatibility || typeof theme.compatibility.minAppVersion !== "string" || !SAFE_VERSION.test(theme.compatibility.minAppVersion)) {
    throw new Error("Minimum app version must be a number like 1.0.0.");
  }
  if (theme.compatibility.colorMode !== "dark" && theme.compatibility.colorMode !== "light") {
    throw new Error("Color mode must be dark or light.");
  }
  if (!theme.preview || !HEX.test(theme.preview.background) || !HEX.test(theme.preview.surface) || !HEX.test(theme.preview.accent) || !HEX.test(theme.preview.text)) {
    throw new Error("Preview colors must be six-digit hex colors like #1A2B3C.");
  }
  if (!theme.tokens || typeof theme.tokens !== "object") throw new Error("Theme style settings are required.");
  const entries = Object.entries(theme.tokens);
  if (entries.length < 1 || entries.length > 80) throw new Error("Theme must define 1–80 style settings.");
  for (const [token, value] of entries) {
    if (!/^--nx-[a-z0-9-]+$/.test(token)) throw new Error(`Style setting "${token}" is not allowed.`);
    if (typeof value !== "string" || value.length > 200) throw new Error(`Style setting "${token}" has an invalid value.`);
    const lower = value.toLowerCase();
    if (["url(", "expression(", "@import", "javascript:", "behavior:", "-moz-binding", "\\", "<", ">"].some((needle) => lower.includes(needle)) || /[;{}]/.test(value)) {
      throw new Error(`Style setting "${token}" contains an unsafe value.`);
    }
  }
  return theme as ThemeManifest;
}

export function parseThemeJson(text: string): ThemeManifest {
  if (text.length > 32 * 1024) throw new Error("Theme file is larger than 32 KB.");
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    throw new Error("Theme file could not be read. Check that it is a Nexora theme file.");
  }
  return validateTheme(parsed);
}

export function builtInThemeViews(nowIso = new Date().toISOString()): ThemeView[] {
  return BUILTIN_THEMES.map((theme) => ({
    ...theme,
    source: "builtin" as const,
    active: theme.id === "nexora-obsidian",
    installedAt: nowIso,
  }));
}

/** Applies validated tokens through CSSOM custom properties; never inserts stylesheet text. */
export function applyThemeToDocument(theme: ThemeManifest): void {
  const root = document.documentElement;
  for (const [token, value] of Object.entries(theme.tokens)) {
    root.style.setProperty(token, value);
  }
  root.dataset.colorMode = theme.compatibility.colorMode;
  root.dataset.theme = theme.id;
  const meta = document.querySelector('meta[name="theme-color"]');
  if (meta) meta.setAttribute("content", theme.preview.background);
}

export function clearThemeOverrides(): void {
  const root = document.documentElement;
  for (const theme of BUILTIN_THEMES) {
    for (const token of Object.keys(theme.tokens)) root.style.removeProperty(token);
  }
}
