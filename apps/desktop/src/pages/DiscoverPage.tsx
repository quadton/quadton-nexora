import { Bookmark, BookmarkCheck, CalendarDays, Compass, ExternalLink, Info, LoaderCircle, Plus, Sparkles, Trash2, TrendingUp } from "lucide-react";
import { useMemo, useState, type FormEvent } from "react";
import { GameArtwork } from "../components/GameArtwork";
import { Modal } from "../components/Modal";
import { formatDate, formatPrice, formatRelative } from "../lib/format";
import { catalogSection, recommendCatalog, type CatalogSection } from "../lib/recommend";
import type { CatalogGame, WishlistItem } from "../types";
import { useApp, useSnapshot } from "../state/AppContext";

type DiscoverTab = "for-you" | "trending" | "upcoming" | "recent";

const TAB_LABELS: Record<DiscoverTab, string> = {
  "for-you": "For you",
  trending: "Trending",
  upcoming: "Upcoming",
  recent: "Recently released",
};

function releaseLabel(game: CatalogGame, now: Date): string {
  const today = now.toISOString().slice(0, 10);
  if (game.releaseDate > today) {
    const relative = formatRelative(`${game.releaseDate}T00:00:00Z`, now);
    return relative.startsWith("In ") ? `Releases in ${relative.slice(3).toLowerCase()}` : `Releases ${relative.toLowerCase()}`;
  }
  if (game.releaseDate === today) return "Out today";
  return `Released ${formatDate(game.releaseDate, { month: "short", day: "numeric", year: "numeric" })}`;
}

function parsePrice(input: string): number | null | "invalid" {
  const trimmed = input.trim().replace(",", ".");
  if (!trimmed) return null;
  const value = Number(trimmed);
  if (!Number.isFinite(value) || value < 0 || value > 100_000) return "invalid";
  return Math.round(value * 100);
}

function CatalogDialog({ game, onClose }: { game: CatalogGame; onClose: () => void }) {
  const snapshot = useSnapshot();
  const { bridge, run, openGame } = useApp();
  const existing = snapshot.wishlist.find((item) => item.id === game.id);
  const owned = snapshot.games.find((item) => item.id === game.id);
  const [target, setTarget] = useState(existing?.targetPriceCents ? (existing.targetPriceCents / 100).toFixed(2) : "");
  const [busy, setBusy] = useState(false);
  const now = new Date();

  const addToWishlist = async (event: FormEvent) => {
    event.preventDefault();
    if (busy) return;
    const cents = parsePrice(target);
    if (cents === "invalid") {
      await run(() => Promise.reject(new Error("Enter a target price like 24.99, or leave it blank.")));
      return;
    }
    setBusy(true);
    const result = await run(
      () => bridge.addWishlist({ gameId: game.id, title: game.title, targetPriceCents: cents, currency: "USD", notes: null, releaseNotify: true }),
      { success: `${game.title} added to your wishlist.` },
    );
    setBusy(false);
    if (result !== null) onClose();
  };

  return (
    <Modal open onClose={onClose} title={game.title} description={releaseLabel(game, now)} size="wide">
      <div className="catalog-dialog">
        <div className="cover-art catalog-dialog-art">
          <GameArtwork artKey={game.artKey} accentColor={game.accentColor} title={game.title} />
        </div>
        <div className="catalog-dialog-copy">
          <div className="badge-row">
            {game.genres.map((genre) => (
              <span className="badge badge-plum" key={genre}>{genre}</span>
            ))}
          </div>
          <p className="catalog-dialog-summary">{game.summary}</p>
          <dl className="meta-grid catalog-meta">
            <div><dt>Developer</dt><dd>{game.developer}</dd></div>
            <div><dt>Publisher</dt><dd>{game.publisher}</dd></div>
            <div><dt>Release date</dt><dd>{formatDate(game.releaseDate)}</dd></div>
            <div><dt>Store</dt><dd>{game.storeName ?? "Not linked yet"}</dd></div>
          </dl>
          <div className="callout">
            <Info size={15} aria-hidden="true" />
            <span><strong>Nexora is not a storefront.</strong> It does not sell this game. When a store link is available, it opens the original store in your browser.</span>
          </div>
          {owned ? (
            <div className="catalog-own">
              <span className="badge badge-success">Already in your library</span>
              <button
                type="button"
                className="btn btn-secondary"
                onClick={() => {
                  onClose();
                  openGame(owned.id);
                }}
              >
                Open game details
              </button>
            </div>
          ) : existing ? (
            <div className="catalog-own">
              <span className="badge badge-accent"><BookmarkCheck size={12} aria-hidden="true" /> On your wishlist · target {formatPrice(existing.targetPriceCents, existing.currency)}</span>
              <button type="button" className="btn btn-ghost" onClick={() => void run(() => bridge.removeWishlist(existing.id), { success: `${game.title} removed from your wishlist.` })}>
                Remove
              </button>
            </div>
          ) : (
            <form className="catalog-wish-form" onSubmit={addToWishlist}>
              <div>
                <label className="field-label" htmlFor="catalog-target">Target price <span className="faint">(optional, USD)</span></label>
                <input id="catalog-target" className="input" inputMode="decimal" value={target} onChange={(event) => setTarget(event.target.value)} placeholder="24.99" disabled={busy} />
              </div>
              <button type="submit" className="btn btn-primary" disabled={busy}>
                {busy ? <LoaderCircle size={15} className="spin" aria-hidden="true" /> : <Bookmark size={15} aria-hidden="true" />}
                Add to wishlist
              </button>
            </form>
          )}
        </div>
      </div>
    </Modal>
  );
}

function WishlistFormDialog({ onClose }: { onClose: () => void }) {
  const snapshot = useSnapshot();
  const { bridge, run } = useApp();
  const [title, setTitle] = useState("");
  const [target, setTarget] = useState("");
  const [currency, setCurrency] = useState("USD");
  const [storeUrl, setStoreUrl] = useState("");
  const [notes, setNotes] = useState("");
  const [releaseNotify, setReleaseNotify] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (busy) return;
    setError(null);
    const cleanTitle = title.trim();
    if (!cleanTitle) {
      setError("Enter the game’s title.");
      return;
    }
    if (snapshot.wishlist.some((item) => item.title.toLowerCase() === cleanTitle.toLowerCase())) {
      setError("That game is already on your wishlist.");
      return;
    }
    const cents = parsePrice(target);
    if (cents === "invalid") {
      setError("Enter a target price like 24.99, or leave it blank.");
      return;
    }
    if (storeUrl.trim() && !/^https:\/\/\S+$/i.test(storeUrl.trim())) {
      setError("Store links must start with https://.");
      return;
    }
    setBusy(true);
    const slug = cleanTitle.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/(^-|-$)/g, "") || "game";
    const result = await run(
      () =>
        bridge.addWishlist({
          gameId: `custom-${slug}`,
          title: cleanTitle,
          targetPriceCents: cents,
          currency,
          notes: notes.trim() || null,
          releaseNotify,
          storeUrl: storeUrl.trim() || null,
        }),
      { success: `${cleanTitle} added to your wishlist.` },
    );
    setBusy(false);
    if (result !== null) onClose();
  };

  return (
    <Modal
      open
      onClose={onClose}
      title="Add a wishlist item"
      description="Track a game you are waiting for. Only add a store link if you know it points to the official store."
      footer={
        <>
          <button type="button" className="btn btn-ghost" onClick={onClose} disabled={busy}>Cancel</button>
          <button type="submit" form="wishlist-form" className="btn btn-primary" disabled={busy}>
            {busy ? <LoaderCircle size={15} className="spin" aria-hidden="true" /> : <Plus size={15} aria-hidden="true" />}
            Add to wishlist
          </button>
        </>
      }
    >
      <form id="wishlist-form" className="form-stack" onSubmit={submit} noValidate>
        <div>
          <label className="field-label" htmlFor="wish-title">Title</label>
          <input id="wish-title" className="input" value={title} onChange={(event) => setTitle(event.target.value)} placeholder="Game title" maxLength={140} disabled={busy} data-autofocus />
        </div>
        <div className="form-row">
          <div>
            <label className="field-label" htmlFor="wish-target">Target price <span className="faint">(optional)</span></label>
            <input id="wish-target" className="input" inputMode="decimal" value={target} onChange={(event) => setTarget(event.target.value)} placeholder="24.99" disabled={busy} />
          </div>
          <div>
            <label className="field-label" htmlFor="wish-currency">Currency</label>
            <select id="wish-currency" className="select" value={currency} onChange={(event) => setCurrency(event.target.value)} disabled={busy}>
              <option value="USD">USD</option>
              <option value="EUR">EUR</option>
              <option value="GBP">GBP</option>
            </select>
          </div>
        </div>
        <div>
          <label className="field-label" htmlFor="wish-url">Official store link <span className="faint">(optional)</span></label>
          <input id="wish-url" className="input" type="url" value={storeUrl} onChange={(event) => setStoreUrl(event.target.value)} placeholder="https://store.example/game" spellCheck={false} disabled={busy} />
        </div>
        <div>
          <label className="field-label" htmlFor="wish-notes">Notes <span className="faint">(optional)</span></label>
          <textarea id="wish-notes" className="textarea" rows={2} value={notes} onChange={(event) => setNotes(event.target.value)} placeholder="Why you are waiting, which edition…" maxLength={280} disabled={busy} />
        </div>
        <div className="switch-row">
          <div className="switch-row-copy">
            <strong>Track release date</strong>
            <span>Saved as a preference. Alerts are delivered only once a notification service is configured.</span>
          </div>
          <button type="button" className="switch" role="switch" aria-checked={releaseNotify} aria-label="Track release date" onClick={() => setReleaseNotify((value) => !value)} disabled={busy} />
        </div>
        {error ? (
          <div className="field-error" role="alert">
            <Info size={14} aria-hidden="true" /> {error}
          </div>
        ) : null}
      </form>
    </Modal>
  );
}

export function DiscoverPage() {
  const snapshot = useSnapshot();
  const { bridge, run } = useApp();
  const [tab, setTab] = useState<DiscoverTab>("for-you");
  const [genre, setGenre] = useState("all");
  const [detailGame, setDetailGame] = useState<CatalogGame | null>(null);
  const [wishOpen, setWishOpen] = useState(false);
  const now = new Date();

  const genreOptions = useMemo(() => [...new Set(snapshot.catalog.flatMap((game) => game.genres))].sort((a, b) => a.localeCompare(b)), [snapshot.catalog]);
  const wishlistIds = useMemo(() => new Set(snapshot.wishlist.map((item) => item.id)), [snapshot.wishlist]);
  const libraryIds = useMemo(() => new Set(snapshot.games.map((item) => item.id)), [snapshot.games]);

  const entries = useMemo(() => {
    let list: Array<{ game: CatalogGame; reason: string }>;
    if (tab === "for-you") {
      list = recommendCatalog(snapshot.catalog, snapshot.games, 24).map((item) => ({ game: item.game, reason: item.reason }));
    } else {
      const section = tab as CatalogSection;
      list = catalogSection(snapshot.catalog, section, now, 30).map((game) => ({
        game,
        reason: section === "upcoming" ? releaseLabel(game, now) : section === "recent" ? releaseLabel(game, now) : "Trending across Nexora players",
      }));
    }
    if (genre !== "all") list = list.filter((entry) => entry.game.genres.some((item) => item.toLowerCase() === genre));
    return list;
  }, [tab, genre, snapshot.catalog, snapshot.games, now]);

  const toggleWishlist = async (game: CatalogGame, currentlyWishlisted: boolean) => {
    if (currentlyWishlisted) {
      await run(() => bridge.removeWishlist(game.id), { success: `${game.title} removed from your wishlist.` });
    } else {
      await run(
        () => bridge.addWishlist({ gameId: game.id, title: game.title, targetPriceCents: null, currency: "USD", notes: null, releaseNotify: false }),
        { success: `${game.title} added to your wishlist.` },
      );
    }
  };

  const removeWish = async (item: WishlistItem) => {
    await run(() => bridge.removeWishlist(item.id), { success: `${item.title} removed from your wishlist.` });
  };

  return (
    <div className="page discover-page">
      <header className="page-header">
        <div className="page-header-copy">
          <h1 className="page-title">Discover</h1>
          <p className="page-desc">Find your next game and buy it from the store you trust. Recommendations are ranked on this device from your genres, favorites, playtime, and backlog.</p>
        </div>
        <div className="page-actions">
          <button type="button" className="btn btn-secondary" onClick={() => setWishOpen(true)}>
            <Plus size={15} aria-hidden="true" /> Add wishlist item
          </button>
        </div>
      </header>

      <div className="callout discover-note">
        <Compass size={15} aria-hidden="true" />
        <span>
          <strong>Not a storefront.</strong> Nexora never sells or distributes games.{" "}
          {snapshot.mode === "preview"
            ? "Catalog entries are sample editorial data in this browser preview."
            : "Catalog entries come from your Nexora cloud discovery service when it is reachable; the desktop app bundles no catalog rows."}{" "}
          Store links only appear when you add or a data source provides an official URL.
        </span>
      </div>

      <div className="discover-controls">
        <div className="segmented" role="group" aria-label="Discovery section">
          {(Object.keys(TAB_LABELS) as DiscoverTab[]).map((value) => (
            <button key={value} type="button" aria-pressed={tab === value} onClick={() => setTab(value)}>
              {TAB_LABELS[value]}
            </button>
          ))}
        </div>
        <div className="chip-row discover-genres" role="group" aria-label="Filter by genre">
          <button type="button" className="chip" aria-pressed={genre === "all"} onClick={() => setGenre("all")}>All genres</button>
          {genreOptions.map((value) => (
            <button key={value} type="button" className="chip" aria-pressed={genre === value} onClick={() => setGenre(value)}>
              {value}
            </button>
          ))}
        </div>
      </div>

      <div className="section-head" aria-labelledby="catalog-heading">
        <div>
          <h2 className="section-title" id="catalog-heading">{TAB_LABELS[tab]}</h2>
          <p className="section-sub">
            {tab === "for-you" ? "Local genre matching — no library data leaves this device." : tab === "upcoming" ? "Announced releases, soonest first." : tab === "recent" ? (snapshot.mode === "preview" ? "Newest releases in the sample catalog." : "Newest releases in the cloud catalog.") : "What players are looking at right now."}
          </p>
        </div>
        <span className="faint discover-count">{entries.length} {entries.length === 1 ? "game" : "games"}</span>
      </div>

      {entries.length === 0 ? (
        <div className="empty-state">
          <div className="empty-icon"><Sparkles size={20} aria-hidden="true" /></div>
          {snapshot.mode === "desktop" && snapshot.catalog.length === 0 ? (
            <>
              <h3>No catalog entries yet</h3>
              <p>The discovery catalog is served by your Nexora cloud service and none is cached on this device right now. Your library, backlog, and wishlist still work offline.</p>
            </>
          ) : (
            <>
              <h3>Nothing matches this mix</h3>
              <p>Try another section or clear the genre filter. For you recommendations exclude games that are already in your library.</p>
              <button type="button" className="btn btn-secondary" onClick={() => { setGenre("all"); setTab("trending"); }}>Show trending games</button>
            </>
          )}
        </div>
      ) : (
        <div className="discover-grid">
          {entries.map(({ game, reason }) => {
            const owned = libraryIds.has(game.id);
            const wishlisted = wishlistIds.has(game.id);
            const upcoming = game.releaseDate > now.toISOString().slice(0, 10);
            return (
              <article className="discover-card" key={game.id}>
                <button type="button" className="discover-main" onClick={() => setDetailGame(game)} aria-label={`Open details for ${game.title}`}>
                  <span className="cover-art discover-art">
                    <GameArtwork artKey={game.artKey} accentColor={game.accentColor} title={game.title} />
                  </span>
                  <span className="discover-copy">
                    <span className="discover-title-row">
                      <strong>{game.title}</strong>
                      {owned ? <span className="badge badge-success">In library</span> : upcoming ? <span className="badge badge-plum">Upcoming</span> : null}
                    </span>
                    <span className="discover-meta">{game.genres.slice(0, 2).join(" · ")} · {game.developer}</span>
                    <span className="discover-summary">{game.summary}</span>
                  </span>
                </button>
                <div className="discover-foot">
                  <span className="discover-reason">
                    {tab === "for-you" ? <Sparkles size={13} aria-hidden="true" /> : tab === "upcoming" ? <CalendarDays size={13} aria-hidden="true" /> : <TrendingUp size={13} aria-hidden="true" />}
                    {reason}
                  </span>
                  {owned ? (
                    <span className="discover-owned">In your library</span>
                  ) : (
                    <button type="button" className={`btn btn-sm ${wishlisted ? "btn-quiet" : "btn-secondary"}`} onClick={() => void toggleWishlist(game, wishlisted)} aria-pressed={wishlisted}>
                      {wishlisted ? <BookmarkCheck size={14} aria-hidden="true" /> : <Bookmark size={14} aria-hidden="true" />}
                      {wishlisted ? "On wishlist" : "Wishlist"}
                    </button>
                  )}
                </div>
              </article>
            );
          })}
        </div>
      )}

      <div className="section-head" aria-labelledby="wishlist-heading">
        <div>
          <h2 className="section-title" id="wishlist-heading">Wishlist</h2>
          <p className="section-sub">Target prices and notes stay with your account. Nexora links out to the store; it never sells games.</p>
        </div>
        <span className="faint discover-count">{snapshot.wishlist.length} {snapshot.wishlist.length === 1 ? "item" : "items"}</span>
      </div>

      <div className="wishlist-layout">
        <div className="panel wishlist-panel">
          {snapshot.wishlist.length === 0 ? (
            <div className="empty-state wishlist-empty">
              <div className="empty-icon"><Bookmark size={20} aria-hidden="true" /></div>
              <h3>Your wishlist is empty</h3>
              <p>Add a game from the catalog above, or add any title with your own target price and store link.</p>
              <button type="button" className="btn btn-secondary" onClick={() => setWishOpen(true)}>Add wishlist item</button>
            </div>
          ) : (
            <ul className="wishlist-list">
              {snapshot.wishlist.map((item) => (
                <li key={item.id} className="wishlist-row">
                  <span className="wishlist-icon" aria-hidden="true"><Bookmark size={15} /></span>
                  <div className="wishlist-copy">
                    <strong>{item.title}</strong>
                    <span>
                      Target {formatPrice(item.targetPriceCents, item.currency)}
                      {item.notes ? ` · ${item.notes}` : ""}
                      {item.releaseNotify ? " · Release date tracked" : ""}
                    </span>
                    {item.storeUrl ? (
                      <a href={item.storeUrl} target="_blank" rel="noopener noreferrer" className="wishlist-link">
                        Open original store <ExternalLink size={12} aria-hidden="true" />
                      </a>
                    ) : null}
                  </div>
                  <button type="button" className="icon-button" onClick={() => void removeWish(item)} aria-label={`Remove ${item.title} from wishlist`} title="Remove from wishlist">
                    <Trash2 size={15} aria-hidden="true" />
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
        <aside className="panel panel-pad price-watch" aria-labelledby="price-watch-title">
          <h2 className="panel-title" id="price-watch-title">Price watch</h2>
          <p className="panel-sub">Store comparison, regional pricing, discounts, and price history need a reliable store data source.</p>
          <ul className="price-watch-list">
            <li><span className="badge badge-neutral">Not connected</span> <span>Price history and discount alerts</span></li>
            <li><span className="badge badge-neutral">Not connected</span> <span>Regional store comparison</span></li>
            <li><span className="badge badge-accent">Stored</span> <span>Your target price, notes, and release preference</span></li>
          </ul>
          <p className="field-hint">Nexora will not guess prices or scrape fragile storefront pages. Until a store data source is configured on the cloud service, this panel stays honest and your wishlist stays useful.</p>
        </aside>
      </div>

      {detailGame ? <CatalogDialog game={detailGame} onClose={() => setDetailGame(null)} /> : null}
      {wishOpen ? <WishlistFormDialog onClose={() => setWishOpen(false)} /> : null}
    </div>
  );
}
