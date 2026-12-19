export function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

export function formatPlaytime(seconds: number, style: "short" | "long" = "short"): string {
  const safe = Math.max(0, Math.floor(seconds));
  if (safe < 60) return style === "long" ? `${safe} seconds` : `${safe}s`;
  const minutes = Math.floor(safe / 60);
  const hours = Math.floor(minutes / 60);
  const remMinutes = minutes % 60;
  if (hours === 0) return style === "long" ? `${minutes} ${minutes === 1 ? "minute" : "minutes"}` : `${minutes}m`;
  if (style === "long") {
    const hourPart = `${hours} ${hours === 1 ? "hour" : "hours"}`;
    return remMinutes > 0 ? `${hourPart} ${remMinutes} ${remMinutes === 1 ? "minute" : "minutes"}` : hourPart;
  }
  return remMinutes > 0 ? `${hours}h ${String(remMinutes).padStart(2, "0")}m` : `${hours}h`;
}

export function formatDecimalHours(seconds: number): string {
  const hours = Math.max(0, seconds) / 3600;
  if (hours >= 100) return `${Math.round(hours)}`;
  if (hours >= 10) return hours.toFixed(0);
  if (hours >= 1) return hours.toFixed(1);
  return hours.toFixed(hours > 0 ? 1 : 0);
}

export function formatDate(iso: string | null | undefined, options: Intl.DateTimeFormatOptions = { month: "short", day: "numeric", year: "numeric" }): string {
  if (!iso) return "Unknown";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "Unknown";
  return new Intl.DateTimeFormat("en", { ...options, timeZone: "UTC" }).format(date);
}

export function formatDateFromDay(day: string): string {
  const date = new Date(`${day}T00:00:00Z`);
  if (Number.isNaN(date.getTime())) return day;
  return new Intl.DateTimeFormat("en", { month: "short", day: "numeric", timeZone: "UTC" }).format(date);
}

export function formatWeekday(day: string): string {
  const date = new Date(`${day}T00:00:00Z`);
  return new Intl.DateTimeFormat("en", { weekday: "short", timeZone: "UTC" }).format(date);
}

const DAY = 86_400_000;

export function formatRelative(iso: string | null | undefined, now: Date = new Date()): string {
  if (!iso) return "Never";
  const then = new Date(iso).getTime();
  if (Number.isNaN(then)) return "Unknown";
  const diff = now.getTime() - then;
  if (diff < 0) {
    const days = Math.ceil(-diff / DAY);
    if (days === 1) return "Tomorrow";
    if (days < 30) return `In ${days} days`;
    return formatDate(iso, { month: "short", year: "numeric" });
  }
  const minutes = Math.floor(diff / 60_000);
  if (minutes < 1) return "Just now";
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.floor(hours / 24);
  if (days === 1) return "Yesterday";
  if (days < 30) return `${days} days ago`;
  return formatDate(iso, { month: "short", day: "numeric" });
}

export function formatElapsed(startedAt: string, nowMs: number): string {
  const elapsed = Math.max(0, Math.floor((nowMs - new Date(startedAt).getTime()) / 1000));
  const hours = Math.floor(elapsed / 3600);
  const minutes = Math.floor((elapsed % 3600) / 60);
  const seconds = elapsed % 60;
  return hours > 0 ? `${hours}:${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}` : `${minutes}:${String(seconds).padStart(2, "0")}`;
}

export function formatPrice(cents: number | null, currency = "USD"): string {
  if (cents === null || Number.isNaN(cents)) return "No target";
  try {
    return new Intl.NumberFormat("en", { style: "currency", currency }).format(cents / 100);
  } catch {
    return `${(cents / 100).toFixed(2)} ${currency}`;
  }
}

export function initials(name: string): string {
  return name
    .trim()
    .split(/\s+/)
    .slice(0, 2)
    .map((part) => part[0]?.toUpperCase() ?? "")
    .join("");
}

export function pluralize(count: number, singular: string, plural = `${singular}s`): string {
  return `${count} ${count === 1 ? singular : plural}`;
}

export function percent(part: number, total: number): number {
  if (total <= 0) return 0;
  return clamp(Math.round((part / total) * 100), 0, 100);
}

export function dayKeyUtc(date: Date): string {
  return date.toISOString().slice(0, 10);
}

export function startOfUtcDay(date: Date): Date {
  return new Date(Date.UTC(date.getUTCFullYear(), date.getUTCMonth(), date.getUTCDate()));
}

export function addUtcDays(date: Date, days: number): Date {
  return new Date(date.getTime() + days * DAY);
}
