#!/usr/bin/env node
// Generates the Nexora feather brand family from one set of vector paths.
// Usage: node scripts/generate-brand-assets.mjs
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { createRequire } from "node:module";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const require = createRequire(join(root, "apps/desktop/package.json"));
const sharp = require("sharp");

const PLUM = "#60466F";
const LIME = "#C5F36A";
const INK = "#141419";
const PAPER = "#F5F2FA";

const primarySource = await readFile(join(root, "apps/desktop/src/assets/branding/nexora-feather.svg"), "utf8");
const paths = primarySource.match(/<path[^>]*\/>/g) ?? [];
if (paths.length !== 5) throw new Error("Expected five feather paths in the primary logo source.");

const recolor = (color) => paths.map((p) => p.replace(/fill="[^"]+"/, `fill="${color}"`)).join("\n  ");
const primaryPaths = paths.join("\n  ");

const svgDoc = (viewBox, body, title = "Nexora feather") =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${viewBox}" role="img" aria-labelledby="nx-title">\n  <title id="nx-title">${title}</title>\n  ${body}\n</svg>\n`;

const brands = [
  ["nexora-feather.svg", svgDoc("0 0 256 256", primaryPaths)],
  ["nexora-feather-mono-dark.svg", svgDoc("0 0 256 256", recolor(INK), "Nexora feather, monochrome for light surfaces")],
  ["nexora-feather-mono-light.svg", svgDoc("0 0 256 256", recolor(PAPER), "Nexora feather, monochrome for dark surfaces")],
  [
    "nexora-feather-on-light.svg",
    svgDoc("0 0 256 256", `<rect width="256" height="256" rx="52" fill="${PAPER}"/>\n  <g transform="translate(9 9) scale(0.93)">\n  ${primaryPaths}\n  </g>`),
  ],
  [
    "nexora-feather-on-dark.svg",
    svgDoc("0 0 256 256", `<rect width="256" height="256" rx="52" fill="${INK}"/>\n  <g transform="translate(9 9) scale(0.93)">\n  ${primaryPaths}\n  </g>`),
  ],
  [
    "nexora-app-icon.svg",
    svgDoc(
      "0 0 1024 1024",
      `<rect width="1024" height="1024" rx="228" fill="${INK}"/>\n  <g transform="translate(92 100) scale(3.16)">\n  ${primaryPaths}\n  </g>`,
      "Nexora app icon",
    ),
  ],
  [
    "nexora-icon-small.svg",
    svgDoc(
      "0 0 64 64",
      `<rect width="64" height="64" rx="15" fill="${INK}"/>\n  <g transform="translate(4.7 5.6) scale(0.205)">\n  ${primaryPaths}\n  </g>`,
      "Nexora small icon",
    ),
  ],
  [
    "nexora-wordmark.svg",
    svgDoc(
      "0 0 456 160",
      `<g transform="translate(18 10) scale(0.56)">\n  ${primaryPaths}\n  </g>\n  <text x="140" y="103" fill="${PAPER}" font-family="'Sora', 'Manrope', 'Segoe UI', sans-serif" font-size="64" font-weight="650" letter-spacing="7">NEXORA</text>`,
      "Nexora wordmark",
    ),
  ],
  [
    "nexora-wordmark-on-light.svg",
    svgDoc(
      "0 0 456 160",
      `<g transform="translate(18 10) scale(0.56)">\n  ${primaryPaths}\n  </g>\n  <text x="140" y="103" fill="${INK}" font-family="'Sora', 'Manrope', 'Segoe UI', sans-serif" font-size="64" font-weight="650" letter-spacing="7">NEXORA</text>`,
      "Nexora wordmark for light surfaces",
    ),
  ],
  ["nexora-feather-currentcolor.svg", svgDoc("0 0 256 256", recolor("currentColor"), "Nexora feather, inherits color")],
];

const brandingDir = join(root, "assets/branding");
const publicBrandingDir = join(root, "apps/desktop/public/branding");
const exportsDir = join(brandingDir, "exports");
await mkdir(brandingDir, { recursive: true });
await mkdir(publicBrandingDir, { recursive: true });
await mkdir(exportsDir, { recursive: true });

for (const [name, content] of brands) {
  await writeFile(join(brandingDir, name), content, "utf8");
  await writeFile(join(publicBrandingDir, name), content, "utf8");
}
await writeFile(join(root, "apps/desktop/public/favicon.svg"), brands.find(([name]) => name === "nexora-app-icon.svg")[1], "utf8");

// PNG exports (transparent outside the rounded icon tile).
const appIconSvg = brands.find(([name]) => name === "nexora-app-icon.svg")[1];
const iconPng = await sharp(Buffer.from(appIconSvg), { density: 96 }).resize(1024, 1024).png().toBuffer();
for (const size of [1024, 512, 256, 128, 64, 48, 32, 16]) {
  await sharp(iconPng).resize(size, size).png().toFile(join(exportsDir, `nexora-icon-${size}.png`));
}
await sharp(Buffer.from(brands.find(([name]) => name === "nexora-wordmark.svg")[1]), { density: 192 }).resize({ width: 912 }).png().toFile(join(exportsDir, "nexora-wordmark.png"));
await sharp(Buffer.from(brands.find(([name]) => name === "nexora-wordmark-on-light.svg")[1]), { density: 192 }).resize({ width: 912 }).png().toFile(join(exportsDir, "nexora-wordmark-on-light.png"));

const tauriIcons = join(root, "apps/desktop/src-tauri/icons");
await mkdir(tauriIcons, { recursive: true });
for (const size of [32, 128, 256, 512]) {
  await sharp(iconPng).resize(size, size).png().toFile(join(tauriIcons, `${size}x${size}.png`));
}
await sharp(iconPng).resize(256, 256).png().toFile(join(tauriIcons, "128x128@2x.png"));
await sharp(iconPng).resize(512, 512).png().toFile(join(tauriIcons, "icon.png"));

console.log(`Generated ${brands.length} SVG brand assets and PNG exports in assets/branding.`);
