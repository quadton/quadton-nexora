import { afterEach, describe, expect, it } from "vitest";
import { BUILTIN_THEMES, applyThemeToDocument, builtInThemeViews, clearThemeOverrides, parseThemeJson, validateTheme } from "./themes";

const validTheme = {
  schemaVersion: "1.0",
  id: "community-moss",
  name: "Moss",
  version: "1.2.0",
  author: "Nova",
  description: "A mossy variant.",
  compatibility: { minAppVersion: "0.1.0", colorMode: "dark" },
  preview: { background: "#101713", surface: "#17211C", accent: "#9BE15D", text: "#ECF4EE" },
  tokens: { "--nx-accent": "#9BE15D", "--nx-bg": "#101713" },
};

function themeWith(overrides: Record<string, unknown>) {
  return { ...validTheme, ...overrides };
}

describe("validateTheme", () => {
  it("accepts a valid manifest and the built-in themes", () => {
    expect(validateTheme(validTheme).id).toBe("community-moss");
    expect(BUILTIN_THEMES).toHaveLength(2);
    for (const theme of BUILTIN_THEMES) expect(() => validateTheme(theme)).not.toThrow();
  });

  it("rejects malformed identity fields", () => {
    expect(() => validateTheme(null)).toThrow(/contain a theme/);
    expect(() => validateTheme(themeWith({ schemaVersion: "2.0" }))).toThrow(/version must be 1.0/);
    expect(() => validateTheme(themeWith({ id: "Bad_ID" }))).toThrow(/ID must be/);
    expect(() => validateTheme(themeWith({ name: "" }))).toThrow(/name/);
    expect(() => validateTheme(themeWith({ version: "1.0" }))).toThrow(/number like 1.0.0/);
    expect(() => validateTheme(themeWith({ author: " " }))).toThrow(/author/);
  });

  it("rejects unsupported compatibility and preview values", () => {
    expect(() => validateTheme(themeWith({ compatibility: { minAppVersion: "next", colorMode: "dark" } }))).toThrow(/Minimum app version/);
    expect(() => validateTheme(themeWith({ compatibility: { minAppVersion: "0.1.0", colorMode: "sepia" } }))).toThrow(/Color mode/);
    expect(() => validateTheme(themeWith({ preview: { ...validTheme.preview, accent: "lime" } }))).toThrow(/Preview colors/);
  });

  it("rejects token injection and unknown tokens", () => {
    expect(() => validateTheme(themeWith({ tokens: { "--nx-accent": "url(https://evil.example/x)" } }))).toThrow(/unsafe/);
    expect(() => validateTheme(themeWith({ tokens: { "--nx-accent": "red; } body { display:none" } }))).toThrow(/unsafe/);
    expect(() => validateTheme(themeWith({ tokens: { "--nx-accent": "@import 'evil.css'" } }))).toThrow(/unsafe/);
    expect(() => validateTheme(themeWith({ tokens: { "--nx-accent": "javascript:alert(1)" } }))).toThrow(/unsafe/);
    expect(() => validateTheme(themeWith({ tokens: { "--nx-accent": "</style><script>" } }))).toThrow(/unsafe/);
    expect(() => validateTheme(themeWith({ tokens: { "--other-token": "#fff" } }))).toThrow(/not allowed/);
    expect(() => validateTheme(themeWith({ tokens: {} }))).toThrow(/1–80 style settings/);
  });

  it("caps the number and length of tokens", () => {
    const many = Object.fromEntries(Array.from({ length: 81 }, (_, index) => [`--nx-token-${index}`, "#fff"]));
    expect(() => validateTheme(themeWith({ tokens: many }))).toThrow(/1–80 style settings/);
    expect(() => validateTheme(themeWith({ tokens: { "--nx-accent": "#" + "a".repeat(220) } }))).toThrow(/invalid value/);
  });
});

describe("parseThemeJson", () => {
  it("parses valid JSON and reports invalid JSON", () => {
    expect(parseThemeJson(JSON.stringify(validTheme)).name).toBe("Moss");
    expect(() => parseThemeJson("{ nope")).toThrow(/could not be read/);
  });

  it("rejects theme files larger than 32 KB", () => {
    expect(() => parseThemeJson(" ".repeat(32 * 1024 + 1))).toThrow(/32 KB/);
  });
});

describe("theme application", () => {
  afterEach(() => {
    clearThemeOverrides();
    delete document.documentElement.dataset.theme;
    delete document.documentElement.dataset.colorMode;
  });

  it("lists built-in themes with Obsidian active by default", () => {
    const views = builtInThemeViews("2026-12-19T00:00:00Z");
    expect(views.map((theme) => [theme.id, theme.active, theme.compatibility.colorMode, theme.source])).toEqual([
      ["nexora-obsidian", true, "dark", "builtin"],
      ["nexora-daybreak", false, "light", "builtin"],
    ]);
  });

  it("sets custom properties through CSSOM and records modes", () => {
    const theme = validateTheme(validTheme);
    applyThemeToDocument(theme);
    const root = document.documentElement;
    expect(root.dataset.theme).toBe("community-moss");
    expect(root.dataset.colorMode).toBe("dark");
    expect(root.style.getPropertyValue("--nx-accent")).toBe("#9BE15D");
    expect(root.style.getPropertyValue("--nx-bg")).toBe("#101713");

    applyThemeToDocument(BUILTIN_THEMES[1]);
    expect(root.dataset.colorMode).toBe("light");
    expect(root.dataset.theme).toBe("nexora-daybreak");
  });

  it("clears overrides without touching unrelated inline properties", () => {
    const root = document.documentElement;
    root.style.setProperty("--nx-accent", "#9BE15D");
    root.style.setProperty("--unrelated", "1px");
    clearThemeOverrides();
    expect(root.style.getPropertyValue("--nx-accent")).toBe("");
    expect(root.style.getPropertyValue("--unrelated")).toBe("1px");
    root.style.removeProperty("--unrelated");
  });
});
