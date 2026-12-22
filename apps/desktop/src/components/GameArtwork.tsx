import { memo, useId, useState, type ReactNode } from "react";
import type { ArtKey } from "../types";

interface GameArtworkProps {
  artKey?: ArtKey | null;
  accentColor?: string | null;
  title: string;
  /** Remote cover image URL. Only https URLs are loaded; failures fall back to the SVG art. */
  coverUrl?: string | null;
  className?: string;
}

function safeCoverUrl(value: string | null | undefined): string | null {
  const trimmed = value?.trim();
  if (!trimmed || !/^https:\/\//i.test(trimmed)) return null;
  return trimmed;
}

/**
 * Original, text-free poster art rendered as inline SVG. No network requests, no raster
 * assets, and crisp at any density. Each key has its own composition so covers stay
 * recognizable in the grid, hero, backlog, and insights views.
 */
function GameArtworkSvg({ artKey, accentColor, title, className, decorative }: GameArtworkProps & { decorative?: boolean }) {
  const rawId = useId();
  const uid = rawId.replace(/[^a-zA-Z0-9]/g, "");
  const id = (name: string) => `${uid}-${name}`;
  const url = (name: string) => `url(#${id(name)})`;
  const key: ArtKey = artKey ?? "paper-kingdoms";
  const accent = accentColor ?? "#C5F36A";

  const grain = (
    <>
      <pattern id={id("grain")} width="16" height="16" patternUnits="userSpaceOnUse">
        <circle cx="2" cy="3" r="0.7" fill="#ffffff" opacity="0.18" />
        <circle cx="9" cy="11" r="0.55" fill="#000000" opacity="0.22" />
        <circle cx="14" cy="5" r="0.45" fill="#ffffff" opacity="0.12" />
      </pattern>
      <rect width="400" height="500" fill={url("grain")} opacity="0.5" />
    </>
  );

  let scene: ReactNode;

  switch (key) {
    case "hollow-signal":
      scene = (
        <>
          <defs>
            <linearGradient id={id("bg")} x1="0" y1="0" x2="1" y2="1">
              <stop offset="0" stopColor="#06161C" />
              <stop offset="0.55" stopColor="#0E3338" />
              <stop offset="1" stopColor="#1D4B43" />
            </linearGradient>
            <radialGradient id={id("halo")} cx="0.5" cy="0.5" r="0.5">
              <stop offset="0" stopColor="#C5F36A" stopOpacity="0.5" />
              <stop offset="0.55" stopColor="#6FAE85" stopOpacity="0.16" />
              <stop offset="1" stopColor="#0E3338" stopOpacity="0" />
            </radialGradient>
            <linearGradient id={id("moon")} x1="0" y1="0" x2="1" y2="1">
              <stop offset="0" stopColor="#E6FFB4" />
              <stop offset="1" stopColor="#A4DB6C" />
            </linearGradient>
          </defs>
          <rect width="400" height="500" fill={url("bg")} />
          <circle cx="248" cy="200" r="190" fill={url("halo")} />
          <g fill="none" stroke="#C5F36A" opacity="0.22">
            <circle cx="248" cy="200" r="158" strokeDasharray="2 9" />
            <circle cx="248" cy="200" r="184" strokeDasharray="1 14" strokeWidth="0.8" />
            <path d="M26 200 H 70 M 372 200 H 386 M 248 8 V 30" strokeWidth="0.8" />
          </g>
          <circle cx="248" cy="200" r="116" fill={url("moon")} />
          <circle cx="290" cy="170" r="106" fill="#0B282D" />
          <path d="M138 224 C 160 286 230 326 314 300" fill="none" stroke="#C5F36A" strokeWidth="1.2" opacity="0.5" />
          <g fill="none" stroke="#C5F36A" strokeWidth="1.4" opacity="0.55">
            <path d="M30 358 L 98 322 L 132 334 L 196 292" strokeDasharray="3 6" />
            <path d="M30 392 L 114 358 L 170 368" strokeDasharray="1 7" opacity="0.6" />
          </g>
          <g opacity="0.9">
            <path d="M92 402 V 244" stroke="#071A1E" strokeWidth="4" />
            <path d="M92 286 L 128 256 M 92 286 L 60 262" stroke="#071A1E" strokeWidth="2.4" />
            <circle cx="92" cy="240" r="5" fill="#C5F36A" />
            <circle cx="92" cy="240" r="13" fill="none" stroke="#C5F36A" opacity="0.35" />
            <path d="M74 314 C 88 300 98 300 110 314" fill="none" stroke="#071A1E" strokeWidth="2.4" />
          </g>
          <path d="M0 412 C 74 380 128 408 196 420 C 266 432 322 414 400 388 V 500 H 0 Z" fill="#06161B" />
          <path d="M0 444 C 90 420 172 448 258 450 C 318 451 360 440 400 428 V 500 H 0 Z" fill="#041115" />
          <g fill="#C5F36A">
            <circle cx="336" cy="96" r="2" opacity="0.9" />
            <circle cx="356" cy="142" r="1.2" opacity="0.55" />
            <circle cx="58" cy="148" r="1.4" opacity="0.55" />
            <circle cx="30" cy="238" r="1" opacity="0.4" />
          </g>
          {grain}
        </>
      );
      break;

    case "aurora-drift":
      scene = (
        <>
          <defs>
            <linearGradient id={id("bg")} x1="0" y1="0" x2="0.8" y2="1">
              <stop offset="0" stopColor="#080B24" />
              <stop offset="0.5" stopColor="#18144A" />
              <stop offset="1" stopColor="#301C54" />
            </linearGradient>
            <linearGradient id={id("aurora")} x1="0" y1="0" x2="1" y2="0.4">
              <stop offset="0" stopColor="#9AA8FF" stopOpacity="0" />
              <stop offset="0.3" stopColor="#9AA8FF" />
              <stop offset="0.66" stopColor="#D89BFF" />
              <stop offset="1" stopColor="#C5F36A" stopOpacity="0.1" />
            </linearGradient>
            <linearGradient id={id("aurora2")} x1="0" y1="0" x2="1" y2="0.2">
              <stop offset="0" stopColor="#C5F36A" stopOpacity="0" />
              <stop offset="0.45" stopColor="#9AA8FF" stopOpacity="0.85" />
              <stop offset="1" stopColor="#D89BFF" stopOpacity="0.15" />
            </linearGradient>
            <linearGradient id={id("road")} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0" stopColor="#4A3E9A" stopOpacity="0.1" />
              <stop offset="1" stopColor="#9AA8FF" stopOpacity="0.55" />
            </linearGradient>
          </defs>
          <rect width="400" height="500" fill={url("bg")} />
          <circle cx="306" cy="114" r="62" fill="none" stroke="#F5F2F8" opacity="0.16" />
          <circle cx="306" cy="114" r="42" fill="none" stroke="#F5F2F8" opacity="0.1" strokeDasharray="2 7" />
          <g fill="none" strokeLinecap="round">
            <path d="M-40 196 C 60 76 150 212 250 108 C 306 50 364 74 432 32" stroke={url("aurora")} strokeWidth="52" opacity="0.36" />
            <path d="M-30 246 C 80 148 168 250 264 156 C 322 100 376 118 436 84" stroke={url("aurora2")} strokeWidth="20" opacity="0.7" />
            <path d="M-20 300 C 84 220 180 284 268 208 C 330 154 382 168 436 138" stroke={url("aurora")} strokeWidth="6" opacity="0.85" />
            <path d="M20 120 C 100 44 190 116 278 44 C 330 2 380 20 430 -8" stroke="#D89BFF" strokeWidth="1.2" opacity="0.35" />
          </g>
          <path d="M0 356 L 86 276 L 146 330 L 224 260 L 310 338 L 360 300 L 400 328 V 500 H 0 Z" fill="#0A0A26" opacity="0.92" />
          <path d="M0 388 L 74 330 L 142 370 L 214 318 L 286 380 L 400 348 V 500 H 0 Z" fill="#07071B" />
          <path d="M96 500 C 140 430 196 388 238 366 C 260 392 300 404 330 408 C 286 432 252 462 236 500 Z" fill={url("road")} />
          <path d="M150 500 C 176 452 206 414 238 386" fill="none" stroke="#C5F36A" strokeWidth="2" strokeDasharray="16 14" opacity="0.9" />
          <g>
            <path d="M186 420 L 236 390 L 254 400 L 214 434 Z" fill="#0B0B22" />
            <path d="M204 410 L 232 393 L 244 399 L 220 417 Z" fill="#C5F36A" opacity="0.85" />
            <path d="M186 420 L 172 438 M 214 434 L 208 452" stroke="#0B0B22" strokeWidth="4" strokeLinecap="round" />
            <path d="M100 420 C 136 398 168 390 196 390" fill="none" stroke="#D89BFF" strokeWidth="2" opacity="0.55" />
          </g>
          <g fill="#F5F2F8" opacity="0.6">
            <circle cx="52" cy="68" r="1" />
            <circle cx="140" cy="44" r="0.8" />
            <circle cx="358" cy="196" r="0.9" />
            <circle cx="28" cy="170" r="0.7" />
          </g>
          {grain}
        </>
      );
      break;

    case "bramblewake":
      scene = (
        <>
          <defs>
            <linearGradient id={id("bg")} x1="0" y1="0" x2="0.4" y2="1">
              <stop offset="0" stopColor="#0D2620" />
              <stop offset="0.55" stopColor="#1E4030" />
              <stop offset="1" stopColor="#394A24" />
            </linearGradient>
            <radialGradient id={id("halo")} cx="0.5" cy="0.5" r="0.5">
              <stop offset="0" stopColor="#F2C66D" stopOpacity="0.55" />
              <stop offset="1" stopColor="#F2C66D" stopOpacity="0" />
            </radialGradient>
            <linearGradient id={id("hill")} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0" stopColor="#2F5C40" />
              <stop offset="1" stopColor="#183426" />
            </linearGradient>
          </defs>
          <rect width="400" height="500" fill={url("bg")} />
          <circle cx="296" cy="132" r="150" fill={url("halo")} />
          <circle cx="296" cy="132" r="72" fill="#F2C66D" />
          <circle cx="296" cy="132" r="92" fill="none" stroke="#F2C66D" opacity="0.35" strokeDasharray="2 8" />
          <g fill="none" strokeLinecap="round">
            <path d="M-20 338 C 60 250 116 320 176 250 C 220 200 286 236 330 196" stroke="#F2C66D" strokeWidth="3" opacity="0.75" />
            <path d="M-10 372 C 56 306 124 348 190 300 C 242 264 300 282 420 212" stroke="#C5F36A" strokeWidth="2" opacity="0.45" />
            <path d="M22 430 C 44 372 70 340 112 320 C 132 310 150 302 170 290" stroke="#8FBF6A" strokeWidth="2.4" opacity="0.7" />
          </g>
          <g fill="#C5F36A" opacity="0.75">
            <ellipse cx="64" cy="350" rx="12" ry="5" transform="rotate(-38 64 350)" />
            <ellipse cx="94" cy="322" rx="11" ry="4.5" transform="rotate(24 94 322)" />
            <ellipse cx="236" cy="286" rx="11" ry="4.5" transform="rotate(-30 236 286)" />
            <ellipse cx="288" cy="252" rx="9" ry="4" transform="rotate(28 288 252)" />
            <ellipse cx="322" cy="226" rx="9" ry="4" transform="rotate(-24 322 226)" />
          </g>
          <path d="M0 380 C 70 340 138 356 204 384 C 276 414 336 388 400 356 V 500 H 0 Z" fill={url("hill")} />
          <path d="M0 432 C 88 400 160 428 236 446 C 304 462 356 446 400 430 V 500 H 0 Z" fill="#142C21" />
          <g transform="translate(142 330)">
            <path d="M0 64 L 0 26 L 34 4 L 68 26 L 68 64 Z" fill="#12271D" />
            <path d="M-8 28 L 34 -4 L 76 28" fill="none" stroke="#F2C66D" strokeWidth="4" strokeLinecap="round" />
            <rect x="26" y="36" width="16" height="14" rx="2" fill="#F2C66D" />
            <rect x="30" y="40" width="8" height="10" rx="1" fill="#FFE8B4" />
            <path d="M48 8 V -8 M 54 4 C 62 0 58 -12 66 -14 C 74 -16 72 -28 80 -30" fill="none" stroke="#F5F2F8" opacity="0.3" strokeWidth="2" strokeLinecap="round" />
          </g>
          <g fill="#F2C66D" opacity="0.8">
            <circle cx="58" cy="182" r="2.2" />
            <circle cx="86" cy="212" r="1.4" />
            <circle cx="354" cy="250" r="1.8" />
            <circle cx="124" cy="148" r="1.2" />
          </g>
          {grain}
        </>
      );
      break;

    case "cinder-court":
      scene = (
        <>
          <defs>
            <linearGradient id={id("bg")} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0" stopColor="#120C1B" />
              <stop offset="0.55" stopColor="#2A1737" />
              <stop offset="1" stopColor="#180F22" />
            </linearGradient>
            <radialGradient id={id("ember")} cx="0.5" cy="0.5" r="0.5">
              <stop offset="0" stopColor="#FFE8BD" />
              <stop offset="0.45" stopColor="#FFA56E" />
              <stop offset="1" stopColor="#C6574B" stopOpacity="0" />
            </radialGradient>
            <linearGradient id={id("floor")} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0" stopColor="#4A2D5D" />
              <stop offset="1" stopColor="#1A1024" />
            </linearGradient>
          </defs>
          <rect width="400" height="500" fill={url("bg")} />
          <g opacity="0.4" stroke="#D89BFF" fill="none">
            <path d="M20 64 H 380 M 20 96 H 380" strokeWidth="0.7" />
          </g>
          <path d="M72 500 V 214 C 72 126 136 86 200 86 C 264 86 328 126 328 214 V 500 Z" fill="none" stroke="#7B5793" strokeWidth="2.2" />
          <path d="M96 500 V 222 C 96 146 146 108 200 108 C 254 108 304 146 304 222 V 500 Z" fill="#0D0815" />
          <circle cx="200" cy="172" r="88" fill={url("ember")} opacity="0.72" />
          <circle cx="200" cy="172" r="42" fill="#FFD9A3" />
          <circle cx="200" cy="172" r="60" fill="none" stroke="#FFB86B" opacity="0.5" strokeDasharray="2 6" />
          <g>
            <path d="M150 500 L 182 300 H 218 L 250 500 Z" fill={url("floor")} />
            <g fill="#D89BFF" opacity="0.28">
              <path d="M174 330 H 226 L 228 352 H 172 Z" />
              <path d="M168 374 H 232 L 235 400 H 165 Z" />
              <path d="M160 428 H 240 L 244 458 H 156 Z" />
            </g>
            <g stroke="#1A1024" strokeWidth="2" opacity="0.7">
              <path d="M182 300 L 160 500 M 218 300 L 240 500" />
            </g>
          </g>
          <g fill="#1B1028">
            <rect x="34" y="286" width="20" height="214" rx="3" />
            <path d="M30 286 L 44 250 L 58 286 Z" />
            <rect x="346" y="330" width="20" height="170" rx="3" />
            <path d="M342 330 L 356 296 L 370 330 Z" />
          </g>
          <g fill="#C5F36A">
            <circle cx="44" cy="246" r="3.4" />
            <circle cx="356" cy="292" r="3" />
          </g>
          <path d="M304 60 L 384 22" stroke="#C5F36A" strokeWidth="2" opacity="0.75" />
          <circle cx="84" cy="150" r="2" fill="#D89BFF" opacity="0.8" />
          <circle cx="320" cy="208" r="1.6" fill="#FFB86B" opacity="0.8" />
          {grain}
        </>
      );
      break;

    case "starless-vale":
      scene = (
        <>
          <defs>
            <linearGradient id={id("bg")} x1="0" y1="0" x2="0.3" y2="1">
              <stop offset="0" stopColor="#070A1D" />
              <stop offset="0.5" stopColor="#151139" />
              <stop offset="1" stopColor="#281B52" />
            </linearGradient>
            <linearGradient id={id("nebula")} x1="0" y1="0" x2="1" y2="0.3">
              <stop offset="0" stopColor="#60466F" stopOpacity="0" />
              <stop offset="0.5" stopColor="#8E6AD6" stopOpacity="0.55" />
              <stop offset="1" stopColor="#60466F" stopOpacity="0" />
            </linearGradient>
            <linearGradient id={id("hill")} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0" stopColor="#2A2058" />
              <stop offset="1" stopColor="#0B0920" />
            </linearGradient>
            <radialGradient id={id("fire")} cx="0.5" cy="0.5" r="0.5">
              <stop offset="0" stopColor="#FFD9A3" stopOpacity="0.9" />
              <stop offset="0.5" stopColor="#FF9D6C" stopOpacity="0.4" />
              <stop offset="1" stopColor="#FF9D6C" stopOpacity="0" />
            </radialGradient>
          </defs>
          <rect width="400" height="500" fill={url("bg")} />
          <path d="M-30 190 C 80 70 170 196 294 90 C 340 50 390 64 430 36" fill="none" stroke={url("nebula")} strokeWidth="86" />
          <path d="M-20 220 C 100 130 190 220 300 136 C 352 96 392 106 430 88" fill="none" stroke="#A58BFF" strokeWidth="1.4" opacity="0.4" />
          <g fill="none" stroke="#8E6AD6" opacity="0.25">
            <path d="M30 88 C 110 44 200 92 290 52" />
            <path d="M52 112 C 130 70 220 116 312 78" strokeDasharray="2 8" />
          </g>
          <path d="M0 328 C 62 282 122 290 176 314 C 232 340 288 306 400 260 V 500 H 0 Z" fill="#1C1741" />
          <path d="M0 362 C 80 330 140 352 212 376 C 280 398 336 372 400 344 V 500 H 0 Z" fill={url("hill")} />
          <path d="M0 420 C 92 396 162 426 242 444 C 314 460 360 446 400 432 V 500 H 0 Z" fill="#090818" />
          <path d="M86 500 C 130 452 176 430 222 402 C 252 426 292 430 332 440 C 288 452 250 470 228 500 Z" fill="#A58BFF" opacity="0.14" />
          <path d="M130 500 C 166 464 196 440 222 418" fill="none" stroke="#C5F36A" strokeWidth="1.4" strokeDasharray="1 10" strokeLinecap="round" opacity="0.7" />
          <g transform="translate(226 386)">
            <circle cx="18" cy="4" r="36" fill={url("fire")} />
            <path d="M8 16 L 18 -4 L 28 16 Z" fill="#1A132E" />
            <path d="M18 24 C 22 16 16 12 20 6 C 24 12 28 14 24 22 C 22 25 20 25 18 24 Z" fill="#FFB86B" />
            <path d="M-12 26 L -4 2 L 6 26 Z" fill="#120E24" />
            <circle cx="-2" cy="8" r="1.6" fill="#FFD9A3" />
          </g>
          <g fill="#C5F36A">
            <circle cx="86" cy="472" r="1.8" opacity="0.7" />
            <circle cx="306" cy="466" r="1.4" opacity="0.5" />
            <circle cx="344" cy="424" r="1" opacity="0.45" />
          </g>
          {grain}
        </>
      );
      break;

    case "glass-harbor":
      scene = (
        <>
          <defs>
            <linearGradient id={id("bg")} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0" stopColor="#06232A" />
              <stop offset="0.55" stopColor="#0E4047" />
              <stop offset="1" stopColor="#175856" />
            </linearGradient>
            <radialGradient id={id("halo")} cx="0.5" cy="0.5" r="0.5">
              <stop offset="0" stopColor="#B8F2E6" stopOpacity="0.55" />
              <stop offset="1" stopColor="#7EE0D0" stopOpacity="0" />
            </radialGradient>
            <linearGradient id={id("beam")} x1="0" y1="0" x2="1" y2="0">
              <stop offset="0" stopColor="#B8F2E6" stopOpacity="0.5" />
              <stop offset="1" stopColor="#B8F2E6" stopOpacity="0" />
            </linearGradient>
            <linearGradient id={id("water")} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0" stopColor="#0B343B" />
              <stop offset="1" stopColor="#051B21" />
            </linearGradient>
          </defs>
          <rect width="400" height="500" fill={url("bg")} />
          <circle cx="296" cy="126" r="128" fill={url("halo")} />
          <circle cx="296" cy="126" r="54" fill="#CFF5EC" opacity="0.92" />
          <circle cx="296" cy="126" r="72" fill="none" stroke="#7EE0D0" opacity="0.4" strokeDasharray="2 7" />
          <g>
            <rect x="0" y="270" width="58" height="150" fill="#0B3037" />
            <rect x="58" y="226" width="44" height="194" fill="#104047" />
            <rect x="102" y="288" width="54" height="132" fill="#0C363D" />
            <rect x="156" y="252" width="38" height="168" fill="#12464C" />
            <rect x="194" y="304" width="62" height="116" fill="#0A2E35" />
            <polygon points="58,226 80,200 102,226" fill="#123F45" />
            <rect x="102" y="272" width="54" height="16" fill="#164C52" />
            <g fill="#7EE0D0" opacity="0.82">
              <rect x="68" y="246" width="6" height="8" />
              <rect x="84" y="272" width="6" height="8" />
              <rect x="68" y="302" width="6" height="8" />
              <rect x="116" y="318" width="6" height="8" />
              <rect x="134" y="342" width="6" height="8" />
              <rect x="168" y="278" width="5" height="7" />
              <rect x="204" y="330" width="6" height="8" />
              <rect x="222" y="356" width="6" height="8" />
              <rect x="24" y="300" width="5" height="7" />
              <rect x="38" y="332" width="5" height="7" />
            </g>
          </g>
          <g>
            <path d="M318 420 V 206 L 332 186 L 346 206 V 420 Z" fill="#0B3138" />
            <rect x="322" y="170" width="20" height="20" rx="3" fill="#123F45" />
            <rect x="326" y="174" width="12" height="12" rx="2" fill="#C5F36A" />
            <path d="M336 176 L 400 140 V 220 Z" fill={url("beam")} />
            <path d="M312 420 V 232 H 352 V 420 Z" fill="#0D383F" />
          </g>
          <rect x="0" y="404" width="400" height="96" fill={url("water")} />
          <g stroke="#7EE0D0" fill="none" opacity="0.45">
            <path d="M0 410 H 400" strokeWidth="1" />
            <path d="M248 432 H 344 M 262 448 H 330 M 274 466 H 316" strokeWidth="2.2" strokeLinecap="round" opacity="0.5" />
            <path d="M32 444 H 110 M 48 462 H 152 M 18 480 H 86" strokeWidth="1.6" strokeLinecap="round" opacity="0.35" />
          </g>
          <g transform="translate(168 300) rotate(14)">
            <rect x="0" y="0" width="40" height="40" fill="#B8F2E6" opacity="0.16" stroke="#B8F2E6" strokeWidth="1.2" />
            <path d="M0 0 L 40 40 M 40 0 L 0 40" stroke="#B8F2E6" strokeWidth="0.9" opacity="0.5" />
          </g>
          <circle cx="60" cy="88" r="2" fill="#7EE0D0" opacity="0.8" />
          <circle cx="130" cy="126" r="1.3" fill="#B8F2E6" opacity="0.6" />
          {grain}
        </>
      );
      break;

    case "emberwake":
      scene = (
        <>
          <defs>
            <linearGradient id={id("bg")} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0" stopColor="#190A10" />
              <stop offset="0.5" stopColor="#3C141E" />
              <stop offset="1" stopColor="#71291F" />
            </linearGradient>
            <linearGradient id={id("sun")} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0" stopColor="#FFD7A1" />
              <stop offset="0.55" stopColor="#FF9D6C" />
              <stop offset="1" stopColor="#DE4E2B" />
            </linearGradient>
            <radialGradient id={id("coal")} cx="0.5" cy="0.5" r="0.5">
              <stop offset="0" stopColor="#F2FFD0" />
              <stop offset="0.35" stopColor="#FFB86B" stopOpacity="0.9" />
              <stop offset="1" stopColor="#FF9D6C" stopOpacity="0" />
            </radialGradient>
          </defs>
          <rect width="400" height="500" fill={url("bg")} />
          <circle cx="200" cy="346" r="142" fill={url("sun")} />
          <g fill="#1A0A10">
            <path d="M0 356 L 60 328 L 118 350 L 176 318 L 238 348 L 310 314 L 400 352 V 500 H 0 Z" />
            <path d="M0 402 L 78 372 L 148 396 L 232 368 L 306 396 L 400 374 V 500 H 0 Z" />
          </g>
          <g fill="none" stroke="#FFB86B" strokeLinecap="round" opacity="0.7">
            <path d="M58 430 C 12 372 82 322 46 264" strokeWidth="2" />
            <path d="M330 436 C 376 376 314 330 354 272" strokeWidth="1.6" opacity="0.7" />
            <path d="M282 250 C 270 226 288 214 280 192" strokeWidth="1.4" opacity="0.6" />
          </g>
          <g transform="translate(182 268)">
            <circle cx="18" cy="0" r="42" fill={url("coal")} />
            <circle cx="18" cy="0" r="7" fill="#F5FFD7" />
            <path d="M8 58 C 8 30 14 16 18 10 C 22 16 28 30 28 58 Z" fill="#150810" />
            <path d="M14 8 L 18 -6 L 22 8 Z" fill="#150810" />
            <path d="M18 18 L 2 34 M 18 18 L 34 34" stroke="#150810" strokeWidth="5" strokeLinecap="round" />
          </g>
          <path d="M0 452 C 96 430 172 456 260 464 C 324 470 366 458 400 448 V 500 H 0 Z" fill="#10060B" />
          <g fill="#FFB86B">
            <circle cx="92" cy="136" r="2.6" />
            <circle cx="128" cy="88" r="1.6" opacity="0.8" />
            <circle cx="306" cy="112" r="2" opacity="0.9" />
            <circle cx="338" cy="188" r="1.4" opacity="0.7" />
            <circle cx="64" cy="212" r="1.4" opacity="0.6" />
            <circle cx="262" cy="64" r="1.2" opacity="0.6" />
          </g>
          <path d="M0 96 C 70 60 130 104 196 68" fill="none" stroke="#C5F36A" strokeWidth="1" opacity="0.35" />
          {grain}
        </>
      );
      break;

    case "low-orbit":
      scene = (
        <>
          <defs>
            <linearGradient id={id("bg")} x1="0" y1="0" x2="0.6" y2="1">
              <stop offset="0" stopColor="#080614" />
              <stop offset="0.55" stopColor="#1A0F31" />
              <stop offset="1" stopColor="#2D1848" />
            </linearGradient>
            <radialGradient id={id("planet")} cx="0.34" cy="0.3" r="0.8">
              <stop offset="0" stopColor="#C4A3F2" />
              <stop offset="0.4" stopColor="#8B62C9" />
              <stop offset="0.75" stopColor="#4A2C7C" />
              <stop offset="1" stopColor="#1D103C" />
            </radialGradient>
            <linearGradient id={id("ring")} x1="0" y1="0" x2="1" y2="0">
              <stop offset="0" stopColor="#FFB86B" stopOpacity="0.15" />
              <stop offset="0.4" stopColor="#FFB86B" />
              <stop offset="1" stopColor="#FFD7A1" stopOpacity="0.5" />
            </linearGradient>
            <clipPath id={id("planet-clip")}>
              <circle cx="278" cy="262" r="138" />
            </clipPath>
          </defs>
          <rect width="400" height="500" fill={url("bg")} />
          <circle cx="278" cy="262" r="138" fill={url("planet")} />
          <g clipPath={url("planet-clip")} opacity="0.28">
            <ellipse cx="278" cy="212" rx="170" ry="22" fill="#FFB86B" />
            <ellipse cx="278" cy="262" rx="180" ry="26" fill="#C4A3F2" />
            <ellipse cx="278" cy="314" rx="170" ry="20" fill="#3E236F" />
            <ellipse cx="278" cy="364" rx="160" ry="18" fill="#FFB86B" />
          </g>
          <g transform="rotate(-20 278 262)" fill="none">
            <ellipse cx="278" cy="262" rx="214" ry="50" stroke={url("ring")} strokeWidth="7" opacity="0.85" />
            <ellipse cx="278" cy="262" rx="236" ry="58" stroke="#FFB86B" strokeWidth="1.2" opacity="0.5" />
            <ellipse cx="278" cy="262" rx="192" ry="42" stroke="#FFD7A1" strokeWidth="1" opacity="0.45" />
          </g>
          <g opacity="0.85">
            <path d="M30 118 A 280 280 0 0 1 380 72" fill="none" stroke="#C5F36A" strokeWidth="1.2" strokeDasharray="3 9" />
            <circle cx="30" cy="118" r="3" fill="#C5F36A" />
          </g>
          <g transform="translate(68 352)">
            <rect x="18" y="10" width="58" height="16" rx="4" fill="#E9E2F5" />
            <rect x="34" y="0" width="20" height="36" rx="3" fill="#B9B0CC" />
            <rect x="40" y="4" width="8" height="8" rx="2" fill="#C5F36A" />
            <rect x="-22" y="8" width="38" height="20" rx="2" fill="#60466F" />
            <rect x="-22" y="8" width="38" height="20" rx="2" fill="none" stroke="#D3C6E8" strokeWidth="0.8" opacity="0.5" />
            <rect x="78" y="8" width="38" height="20" rx="2" fill="#60466F" />
            <rect x="78" y="8" width="38" height="20" rx="2" fill="none" stroke="#D3C6E8" strokeWidth="0.8" opacity="0.5" />
            <path d="M-22 18 H -42 M 116 18 H 136" stroke="#D3C6E8" strokeWidth="1.2" opacity="0.6" />
          </g>
          <circle cx="88" cy="82" r="13" fill="#60466F" opacity="0.75" />
          <circle cx="112" cy="64" r="4" fill="#C5F36A" opacity="0.7" />
          <g fill="#F5F2F8" opacity="0.55">
            <circle cx="44" cy="46" r="0.9" />
            <circle cx="146" cy="28" r="0.7" />
            <circle cx="354" cy="56" r="0.9" />
            <circle cx="380" cy="410" r="0.7" />
          </g>
          {grain}
        </>
      );
      break;

    case "mosslight":
      scene = (
        <>
          <defs>
            <linearGradient id={id("bg")} x1="0" y1="0" x2="0.4" y2="1">
              <stop offset="0" stopColor="#051714" />
              <stop offset="0.55" stopColor="#0D2B22" />
              <stop offset="1" stopColor="#1B3C2A" />
            </linearGradient>
            <radialGradient id={id("glow")} cx="0.5" cy="0.5" r="0.5">
              <stop offset="0" stopColor="#E6FFB4" stopOpacity="0.85" />
              <stop offset="0.3" stopColor="#C5F36A" stopOpacity="0.4" />
              <stop offset="1" stopColor="#C5F36A" stopOpacity="0" />
            </radialGradient>
            <linearGradient id={id("trunk")} x1="0" y1="0" x2="1" y2="0">
              <stop offset="0" stopColor="#0A221B" />
              <stop offset="1" stopColor="#163D2C" />
            </linearGradient>
          </defs>
          <rect width="400" height="500" fill={url("bg")} />
          <g fill={url("trunk")}>
            <rect x="26" y="0" width="36" height="500" rx="14" />
            <rect x="340" y="0" width="42" height="500" rx="16" />
            <path d="M62 38 C 130 6 190 18 250 46" fill="none" stroke="#0A221B" strokeWidth="12" strokeLinecap="round" />
            <path d="M340 86 C 296 58 260 66 226 86" fill="none" stroke="#0D2A20" strokeWidth="9" strokeLinecap="round" />
          </g>
          <g fill="none" stroke="#1D4A35" opacity="0.75">
            <path d="M138 500 C 132 430 160 386 196 344" strokeWidth="3" />
            <path d="M260 500 C 266 444 246 406 214 366" strokeWidth="2.4" />
          </g>
          <g stroke="#C5F36A" fill="#1E4E38" opacity="0.92">
            <path d="M196 344 C 186 320 166 308 146 306 C 158 324 176 338 196 344 Z" />
            <path d="M196 344 C 206 318 226 306 246 302 C 236 322 218 338 196 344 Z" />
            <path d="M214 366 C 204 344 186 334 168 332 C 180 348 196 362 214 366 Z" />
            <path d="M214 366 C 224 342 242 332 260 328 C 250 346 234 360 214 366 Z" />
          </g>
          <circle cx="200" cy="196" r="120" fill={url("glow")} />
          <path d="M200 0 V 132" stroke="#3C6A4E" strokeWidth="2" />
          <rect x="176" y="130" width="48" height="66" rx="10" fill="#102B21" stroke="#C5F36A" strokeWidth="2" />
          <rect x="184" y="140" width="32" height="46" rx="5" fill="#C5F36A" />
          <rect x="192" y="148" width="16" height="30" rx="3" fill="#F4FFD9" />
          <path d="M170 196 H 230" stroke="#C5F36A" strokeWidth="3" strokeLinecap="round" opacity="0.6" />
          <g fill="#0E2C22">
            <path d="M0 430 C 60 398 116 418 178 436 C 240 454 304 420 360 404 C 378 398 392 400 400 404 V 500 H 0 Z" />
            <path d="M0 470 C 84 446 160 474 238 480 C 304 486 354 472 400 462 V 500 H 0 Z" fill="#071B15" />
          </g>
          <g fill="none" stroke="#C5F36A" strokeLinecap="round" opacity="0.5">
            <path d="M20 500 C 48 462 70 446 106 434" strokeWidth="2" />
            <path d="M380 500 C 356 458 334 442 302 432" strokeWidth="2" />
            <path d="M52 470 C 44 452 52 440 64 430 M 336 464 C 344 448 336 436 324 426" strokeWidth="1.4" />
          </g>
          <g fill="#C5F36A">
            <circle cx="118" cy="232" r="2.4" opacity="0.9" />
            <circle cx="284" cy="262" r="2" opacity="0.8" />
            <circle cx="312" cy="176" r="1.4" opacity="0.6" />
            <circle cx="86" cy="164" r="1.4" opacity="0.55" />
            <circle cx="252" cy="308" r="1.2" opacity="0.5" />
          </g>
          {grain}
        </>
      );
      break;

    case "paper-kingdoms":
    default:
      scene = (
        <>
          <defs>
            <linearGradient id={id("bg")} x1="0" y1="0" x2="0.4" y2="1">
              <stop offset="0" stopColor="#F4E7D0" />
              <stop offset="0.6" stopColor="#E7D3B2" />
              <stop offset="1" stopColor="#D5B98D" />
            </linearGradient>
            <linearGradient id={id("paper")} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0" stopColor="#7B5C8C" />
              <stop offset="1" stopColor="#4F3A5E" />
            </linearGradient>
          </defs>
          <rect width="400" height="500" fill={url("bg")} />
          <circle cx="302" cy="118" r="62" fill="#F2C66D" />
          <circle cx="302" cy="118" r="80" fill="none" stroke="#60466F" strokeWidth="1.4" strokeDasharray="2 8" opacity="0.45" />
          <g transform="translate(86 128)">
            <path d="M-22 122 L 10 6 L 34 48 L 56 -24 L 90 70 L 114 30 L 142 122 Z" fill="#60466F" opacity="0.2" transform="translate(5 6)" />
            <path d="M-22 122 L 10 6 L 34 48 L 56 -24 L 90 70 L 114 30 L 142 122 Z" fill={url("paper")} />
            <path d="M56 -24 V 122 M 10 6 L 34 48 L 56 44 L 90 70 L 114 30 L 122 122" fill="none" stroke="#F4E7D0" strokeWidth="1.2" opacity="0.35" />
            <path d="M56 -24 V -48 L 80 -38 L 56 -28" fill="#2A1D33" />
            <rect x="50" y="64" width="12" height="20" rx="6" fill="#F2C66D" />
            <rect x="24" y="88" width="10" height="16" rx="5" fill="#C5F36A" />
            <rect x="92" y="92" width="10" height="16" rx="5" fill="#C5F36A" />
          </g>
          <g fill="none">
            <path d="M236 96 C 280 72 332 76 380 58" stroke="#60466F" strokeWidth="1.2" opacity="0.5" />
            <path d="M326 70 L 348 56 L 342 82 Z" fill="#C5F36A" stroke="#2A1D33" strokeWidth="1.2" />
          </g>
          <g>
            <path d="M0 330 C 70 288 142 300 206 334 C 274 370 336 340 400 306 V 500 H 0 Z" fill="#8C6A9E" opacity="0.55" transform="translate(0 8)" />
            <path d="M0 330 C 70 288 142 300 206 334 C 274 370 336 340 400 306 V 500 H 0 Z" fill="#8C6A9E" />
            <path d="M0 382 C 82 340 158 366 230 394 C 300 420 352 398 400 372 V 500 H 0 Z" fill="#60466F" />
            <path d="M0 434 C 82 400 158 424 236 450 C 310 474 358 452 400 436 V 500 H 0 Z" fill="#2A1D33" />
          </g>
          <g transform="translate(44 318)">
            <rect x="0" y="0" width="58" height="82" rx="6" fill="#F6ECD9" transform="rotate(-9 29 41)" />
            <rect x="6" y="4" width="58" height="82" rx="6" fill="#FBF3E4" stroke="#60466F" strokeWidth="1.6" transform="rotate(-2 35 45)" />
            <path d="M35 22 L 47 44 L 35 66 L 23 44 Z" fill="#60466F" transform="rotate(-2 35 45)" />
            <circle cx="35" cy="44" r="6" fill="#C5F36A" />
          </g>
          <g transform="translate(300 384) rotate(8)">
            <rect x="0" y="0" width="50" height="70" rx="5" fill="#EBDCC4" stroke="#2A1D33" strokeWidth="1.4" />
            <path d="M10 18 H 40 M 10 30 H 40 M 10 42 H 28" stroke="#2A1D33" strokeWidth="2" opacity="0.65" />
            <path d="M34 52 L 40 46 L 46 52 L 40 58 Z" fill="#C5F36A" />
          </g>
          <g fill="#60466F" opacity="0.4">
            <circle cx="30" cy="72" r="1.4" />
            <circle cx="60" cy="102" r="1" />
            <circle cx="360" cy="180" r="1.2" />
          </g>
          {grain}
        </>
      );
      break;
  }

  return (
    <svg
      viewBox="0 0 400 500"
      preserveAspectRatio="xMidYMid slice"
      className={className}
      role={decorative ? undefined : "img"}
      aria-label={decorative ? undefined : `Cover artwork for ${title}`}
      aria-hidden={decorative ? "true" : undefined}
      style={{ display: "block", width: "100%", height: "100%" }}
      data-accent={accent}
      focusable="false"
    >
      {scene}
    </svg>
  );
}

function GameArtworkInner({ coverUrl, ...props }: GameArtworkProps) {
  const cover = safeCoverUrl(coverUrl);
  const [failedCover, setFailedCover] = useState<string | null>(null);
  const showCover = Boolean(cover) && failedCover !== cover;
  // The generated art always sits under the cover image. If the image is slow, blocked, or
  // fails to load, the card still shows a picture instead of an empty box.
  return (
    <span className={`game-artwork${props.className ? ` ${props.className}` : ""}`}>
      <span className="game-artwork-fallback">
        <GameArtworkSvg {...props} decorative={showCover} />
      </span>
      {showCover && cover ? (
        <img
          className="game-artwork-image"
          src={cover}
          alt=""
          role="img"
          aria-label={`Cover artwork for ${props.title}`}
          loading="lazy"
          decoding="async"
          referrerPolicy="no-referrer"
          onError={() => setFailedCover(cover)}
        />
      ) : null}
    </span>
  );
}

export const GameArtwork = memo(GameArtworkInner);
