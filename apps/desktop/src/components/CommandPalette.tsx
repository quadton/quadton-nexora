import { CornerDownLeft, Search } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { PAGE_IDS, PAGE_LABELS, type PageId } from "../nav";
import { NAV_ICONS } from "../navIcons";
import { useApp, useSnapshot } from "../state/AppContext";
import { GameArtwork } from "./GameArtwork";

type PaletteItem = { kind: "page"; id: PageId; label: string; sub: string } | { kind: "game"; id: string; label: string; sub: string; artKey?: string | null; accentColor?: string | null; coverUrl?: string | null };

export function CommandPalette() {
  const { paletteOpen, setPaletteOpen, navigate, openGame } = useApp();
  const snapshot = useSnapshot();
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!paletteOpen) return;
    setQuery("");
    setSelected(0);
    const previousOverflow = document.body.style.overflow;
    document.body.style.overflow = "hidden";
    const focusTimer = window.setTimeout(() => inputRef.current?.focus(), 20);
    return () => {
      window.clearTimeout(focusTimer);
      document.body.style.overflow = previousOverflow;
    };
  }, [paletteOpen]);

  const items = useMemo<PaletteItem[]>(() => {
    const needle = query.trim().toLowerCase();
    const pages: PaletteItem[] = PAGE_IDS.filter((id) => !needle || PAGE_LABELS[id].toLowerCase().includes(needle) || id.includes(needle)).map((id) => ({
      kind: "page",
      id,
      label: PAGE_LABELS[id],
      sub: "Go to page",
    }));
    const gameSource = needle
      ? snapshot.games.filter((game) => [game.title, game.developer ?? "", game.publisher ?? "", ...game.genres].some((field) => field.toLowerCase().includes(needle)))
      : [...snapshot.games].sort((a, b) => (b.lastPlayedAt ?? "").localeCompare(a.lastPlayedAt ?? "")).slice(0, 6);
    const games: PaletteItem[] = gameSource.slice(0, 8).map((game) => ({
      kind: "game",
      id: game.id,
      label: game.title,
      sub: `${game.genres.slice(0, 2).join(" · ") || "Game"} · ${game.installed ? "Installed" : game.ownershipVerified ? "Owned" : "In library"}`,
      artKey: game.artKey,
      accentColor: game.accentColor,
      coverUrl: game.coverUrl,
    }));
    return [...pages, ...games];
  }, [query, snapshot.games]);

  useEffect(() => {
    setSelected((value) => Math.min(Math.max(value, 0), Math.max(0, items.length - 1)));
  }, [items.length]);

  useEffect(() => {
    if (!paletteOpen) return;
    const node = listRef.current?.querySelector<HTMLElement>(`[data-index="${selected}"]`);
    node?.scrollIntoView?.({ block: "nearest" });
  }, [selected, paletteOpen]);

  if (!paletteOpen) return null;

  const execute = (item: PaletteItem) => {
    if (item.kind === "page") navigate(item.id);
    else openGame(item.id);
    setPaletteOpen(false);
  };

  const pages = items.filter((item) => item.kind === "page");
  const games = items.filter((item) => item.kind === "game");

  return createPortal(
    <div
      className="command-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) setPaletteOpen(false);
      }}
    >
      <div className="command-palette" role="dialog" aria-modal="true" aria-label="Search Nexora">
        <div className="command-input-wrap">
          <Search size={18} aria-hidden="true" />
          <input
            ref={inputRef}
            className="command-input"
            value={query}
            onChange={(event) => {
              setQuery(event.target.value);
              setSelected(0);
            }}
            onKeyDown={(event) => {
              if (event.key === "Escape") {
                event.preventDefault();
                setPaletteOpen(false);
              } else if (event.key === "ArrowDown") {
                event.preventDefault();
                setSelected((value) => (items.length ? (value + 1) % items.length : 0));
              } else if (event.key === "ArrowUp") {
                event.preventDefault();
                setSelected((value) => (items.length ? (value - 1 + items.length) % items.length : 0));
              } else if (event.key === "Enter") {
                event.preventDefault();
                const item = items[selected];
                if (item) execute(item);
              }
            }}
            placeholder="Search games, studios, pages…"
            aria-label="Search games, studios, and pages"
            aria-controls="command-results"
            aria-activedescendant={items[selected] ? `command-item-${selected}` : undefined}
            autoComplete="off"
            spellCheck={false}
          />
          <kbd className="kbd">Esc</kbd>
        </div>
        <div className="command-results" id="command-results" role="listbox" aria-label="Search results" ref={listRef}>
          {items.length === 0 ? (
            <div className="empty-state" style={{ border: 0, background: "transparent", padding: "32px 16px" }}>
              <h3>No matches for “{query.trim()}”</h3>
              <p>Try a game title, genre, studio, or page name.</p>
            </div>
          ) : null}
          {pages.length > 0 ? <div className="command-group-label">{query.trim() ? "Pages" : "Jump to"}</div> : null}
          {pages.map((item) => {
            const index = items.indexOf(item);
            const Icon = NAV_ICONS[item.id as PageId];
            return (
              <button
                key={`page-${item.id}`}
                id={`command-item-${index}`}
                data-index={index}
                data-selected={selected === index}
                type="button"
                role="option"
                aria-selected={selected === index}
                className="command-item"
                onMouseMove={() => setSelected(index)}
                onClick={() => execute(item)}
              >
                <span className="command-item-icon" aria-hidden="true">
                  <Icon size={16} strokeWidth={1.8} />
                </span>
                <span className="command-item-copy">
                  <strong>{item.label}</strong>
                  <span>{item.sub}</span>
                </span>
              </button>
            );
          })}
          {games.length > 0 ? <div className="command-group-label">{query.trim() ? "Games" : "Recently played"}</div> : null}
          {games.map((item) => {
            const index = items.indexOf(item);
            return (
              <button
                key={`game-${item.id}`}
                id={`command-item-${index}`}
                data-index={index}
                data-selected={selected === index}
                type="button"
                role="option"
                aria-selected={selected === index}
                className="command-item"
                onMouseMove={() => setSelected(index)}
                onClick={() => execute(item)}
              >
                <span className="command-item-icon art cover-art" aria-hidden="true">
                  <GameArtwork artKey={item.artKey as never} accentColor={item.accentColor} title={item.label} coverUrl={item.coverUrl} />
                </span>
                <span className="command-item-copy">
                  <strong>{item.label}</strong>
                  <span>{item.sub}</span>
                </span>
              </button>
            );
          })}
        </div>
        <div className="command-footer">
          <span>
            <kbd className="kbd">↑</kbd>
            <kbd className="kbd">↓</kbd> navigate
          </span>
          <span>
            <kbd className="kbd">
              <CornerDownLeft size={10} aria-hidden="true" />
            </kbd>{" "}
            open
          </span>
          <span>
            <kbd className="kbd">Esc</kbd> close
          </span>
        </div>
      </div>
    </div>,
    document.body,
  );
}
