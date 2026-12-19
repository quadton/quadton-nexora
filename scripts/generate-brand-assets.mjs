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
if (paths.length !== 4) throw new Error("Expected four feather paths in the primary logo source.");

const recolor = (color) => paths.map((p) => p.replace(/fill="[^"]+"/, `fill="${color}"`)).join("\n  ");
const primaryPaths = paths.join("\n  ");

const WORDMARK = "M0 44 V0 H9 L29 30 V0 H38 V44 H29 L9 14 V44 Z M50 0 H82 V9 H59 V18 H79 V27 H59 V35 H82 V44 H50 Z M94 0 H104 L112 15 L120 0 H130 L117 22 L130 44 H120 L112 29 L104 44 H94 L107 22 Z M162 0 C173 0 182 9 182 22 C182 35 173 44 162 44 C151 44 142 35 142 22 C142 9 151 0 162 0 Z M162 9 C155.5 9 151 14.5 151 22 C151 29.5 155.5 35 162 35 C168.5 35 173 29.5 173 22 C173 14.5 168.5 9 162 9 Z M194 0 H214 C223 0 229 5 229 14 C229 20 225 25 219 27 L231 44 H220 L210 29 H203 V44 H194 Z M203 9 V20 H213 C218 20 220 18 220 14.5 C220 11 218 9 213 9 Z M244 44 L259 0 H269 L284 44 H274 L271 36 H257 L254 44 Z M260 27 H268 L264 15 Z";
const wordmark = (color) => `<g transform="translate(160 48)" fill="${color}" fill-rule="evenodd"><path d="${WORDMARK}"/></g>`;

const svgDoc = (viewBox, body, title = "Nexora feather") =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${viewBox}" role="img" aria-labelledby="nx-title">\n  <title id="nx-title">${title}</title>\n  ${body}\n</svg>\n`;

const brands = [
  ["nexora-feather.svg", svgDoc("0 0 512 512", primaryPaths)],
  ["nexora-feather-mono-dark.svg", svgDoc("0 0 512 512", recolor(INK), "Nexora feather, monochrome for light surfaces")],
  ["nexora-feather-mono-light.svg", svgDoc("0 0 512 512", recolor(PAPER), "Nexora feather, monochrome for dark surfaces")],
  [
    "nexora-feather-on-light.svg",
    svgDoc("0 0 512 512", `<rect width="512" height="512" rx="104" fill="${PAPER}"/>\n  <g transform="translate(34 32) scale(0.86)">\n  ${primaryPaths}\n  </g>`),
  ],
  [
    "nexora-feather-on-dark.svg",
    svgDoc("0 0 512 512", `<rect width="512" height="512" rx="104" fill="${INK}"/>\n  <g transform="translate(34 32) scale(0.86)">\n  ${primaryPaths}\n  </g>`),
  ],
  [
    "nexora-app-icon.svg",
    svgDoc(
      "0 0 1024 1024",
      `<rect width="1024" height="1024" rx="228" fill="${INK}"/>\n  <g transform="translate(20 -6) scale(1.88)">\n  ${primaryPaths}\n  </g>`,
      "Nexora app icon",
    ),
  ],
  [
    "nexora-icon-small.svg",
    svgDoc(
      "0 0 64 64",
      `<rect width="64" height="64" rx="15" fill="${INK}"/>\n  <g transform="translate(3 1) scale(0.112)">\n  ${primaryPaths}\n  </g>`,
      "Nexora small icon",
    ),
  ],
  [
    "nexora-wordmark.svg",
    svgDoc(
      "0 0 456 160",
      `<g transform="translate(16 -4) scale(0.30)">\n  ${primaryPaths}\n  </g>\n  ${wordmark(PAPER)}`,
      "Nexora wordmark",
    ),
  ],
  [
    "nexora-wordmark-on-light.svg",
    svgDoc(
      "0 0 456 160",
      `<g transform="translate(16 -4) scale(0.30)">\n  ${primaryPaths}\n  </g>\n  ${wordmark(INK)}`,
      "Nexora wordmark for light surfaces",
    ),
  ],
  ["nexora-feather-currentcolor.svg", svgDoc("0 0 512 512", recolor("currentColor"), "Nexora feather, inherits color")],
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
