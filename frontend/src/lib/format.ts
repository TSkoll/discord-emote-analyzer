/**
 * Formatting, asset URL and dashboard-filter helpers.
 * Snowflake IDs are always kept as strings (never converted to JS numbers).
 */

import {
  appendFilterParams,
  type AnalyticsFilterParams,
  type Granularity,
  type UserProfile,
} from "@/lib/api";

// ---------------------------------------------------------------------------
// Numbers & percents
// ---------------------------------------------------------------------------

const numberFormat = new Intl.NumberFormat("en-US");
const compactNumberFormat = new Intl.NumberFormat("en-US", {
  notation: "compact",
  maximumFractionDigits: 1,
});
const percentFormat = new Intl.NumberFormat("en-US", {
  style: "percent",
  maximumFractionDigits: 1,
});

/** Full grouped integer, e.g. 12,345. Null/NaN renders as "0". */
export function formatNumber(value: number | null | undefined): string {
  if (value == null || !Number.isFinite(value)) return "0";
  return numberFormat.format(value);
}

/** Compact number for tight chart axes and KPI tiles, e.g. 12.3K. */
export function formatCompactNumber(value: number | null | undefined): string {
  if (value == null || !Number.isFinite(value)) return "0";
  return compactNumberFormat.format(value);
}

/** Format a 0..1 share fraction as a percent, e.g. 0.1234 -> "12.3%". */
export function formatPercent(fraction: number | null | undefined): string {
  if (fraction == null || !Number.isFinite(fraction) || fraction <= 0) return "0%";
  if (fraction < 0.001) return "<0.1%";
  return percentFormat.format(fraction);
}

export function pluralize(count: number, singular: string, plural?: string): string {
  return `${formatNumber(count)} ${count === 1 ? singular : (plural ?? `${singular}s`)}`;
}

// ---------------------------------------------------------------------------
// Dates
// ---------------------------------------------------------------------------

const dateTimeFormat = new Intl.DateTimeFormat(undefined, {
  dateStyle: "medium",
  timeStyle: "short",
});
const dateFormat = new Intl.DateTimeFormat(undefined, { dateStyle: "medium" });

/** Local date + time for completed timestamps, cutoffs and messages. */
export function formatDateTime(ms: number | null | undefined): string {
  if (ms == null) return "—";
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) return "—";
  return dateTimeFormat.format(date);
}

/** Local calendar date only. */
export function formatDate(ms: number | null | undefined): string {
  if (ms == null) return "—";
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) return "—";
  return dateFormat.format(date);
}

const utcDayShort = new Intl.DateTimeFormat("en-US", {
  timeZone: "UTC",
  month: "short",
  day: "numeric",
});
const utcDayLong = new Intl.DateTimeFormat("en-US", {
  timeZone: "UTC",
  month: "short",
  day: "numeric",
  year: "numeric",
});
const utcMonthShort = new Intl.DateTimeFormat("en-US", {
  timeZone: "UTC",
  month: "short",
  year: "numeric",
});
const utcMonthLong = new Intl.DateTimeFormat("en-US", {
  timeZone: "UTC",
  month: "long",
  year: "numeric",
});

/**
 * Labels for analytics buckets. Buckets are aligned to UTC days, weeks (Monday
 * start) and months by the backend, so the formatter always uses UTC.
 */
export function utcBucketLabel(ms: number, granularity: Granularity, long = false): string {
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) return "—";
  if (granularity === "month") {
    return (long ? utcMonthLong : utcMonthShort).format(date);
  }
  if (granularity === "week") {
    const day = (long ? utcDayLong : utcDayShort).format(date);
    return long ? `Week of ${day} (UTC)` : `Wk ${day}`;
  }
  const day = (long ? utcDayLong : utcDayShort).format(date);
  return long ? `${day} (UTC)` : day;
}

export const UTC_BUCKET_NOTE =
  "Buckets are aligned to UTC days, weeks (Monday start) and months. Reaction timing uses the reacted-to message's timestamp.";

/** Human-readable scan/snapshot data window in local time. */
export function describeDateWindow(
  dateFrom: number | null | undefined,
  dateTo: number | null | undefined,
  cutoffAt: number | null | undefined,
): string {
  if (dateFrom != null && dateTo != null) {
    return `${formatDate(dateFrom)} – ${formatDate(dateTo)}`;
  }
  if (dateFrom != null) {
    return `From ${formatDate(dateFrom)} → ${cutoffAt != null ? formatDate(cutoffAt) : "cutoff"}`;
  }
  if (dateTo != null) {
    return `Up to ${formatDate(dateTo)}`;
  }
  return `All history up to ${cutoffAt != null ? formatDate(cutoffAt) : "cutoff"}`;
}

// ---------------------------------------------------------------------------
// Discord asset URLs (always with fallbacks in the UI layer)
// ---------------------------------------------------------------------------

export function emojiImageUrl(customEmojiId: string, animated: boolean): string {
  return `https://cdn.discordapp.com/emojis/${encodeURIComponent(customEmojiId)}.webp?size=64${
    animated ? "&animated=true" : ""
  }`;
}

/** PNG for static/APNG stickers (format 1/2), GIF for GIF stickers (4); null for Lottie (3). */
export function stickerImageUrl(stickerId: string, formatType: number): string | null {
  const id = encodeURIComponent(stickerId);
  if (formatType === 1 || formatType === 2) {
    return `https://media.discordapp.net/stickers/${id}.png?size=80`;
  }
  if (formatType === 4) {
    return `https://media.discordapp.net/stickers/${id}.gif?size=80`;
  }
  return null;
}

export function stickerFormatLabel(formatType: number): string {
  switch (formatType) {
    case 1:
      return "PNG";
    case 2:
      return "APNG";
    case 3:
      return "Lottie";
    case 4:
      return "GIF";
    default:
      return `Format ${formatType}`;
  }
}

export function avatarUrl(userId: string, avatarHash: string | null | undefined): string | null {
  if (avatarHash) {
    return `https://cdn.discordapp.com/avatars/${encodeURIComponent(userId)}/${encodeURIComponent(
      avatarHash,
    )}.webp?size=64`;
  }
  try {
    const index = (BigInt(userId) >> 22n) % 6n;
    return `https://cdn.discordapp.com/embed/avatars/${index}.png`;
  } catch {
    return null;
  }
}

export function guildIconUrl(guildId: string, icon: string | null | undefined): string | null {
  if (!icon) return null;
  return `https://cdn.discordapp.com/icons/${encodeURIComponent(guildId)}/${encodeURIComponent(
    icon,
  )}.webp?size=64`;
}

// ---------------------------------------------------------------------------
// Names & labels
// ---------------------------------------------------------------------------

export function userDisplayName(user: { username: string; global_name?: string | null }): string {
  const global = user.global_name?.trim();
  return global ? global : user.username;
}

export function initialsOf(name: string | null | undefined): string {
  const cleaned = (name ?? "").trim();
  if (!cleaned) return "?";
  const parts = cleaned.split(/\s+/).filter(Boolean);
  if (parts.length >= 2) return `${parts[0][0] ?? ""}${parts[1][0] ?? ""}`.toUpperCase();
  return cleaned.slice(0, 2).toUpperCase();
}

/** Authenticated viewer badge text for a user profile. */
export function profileName(user: UserProfile): string {
  return userDisplayName(user);
}

const CHANNEL_KIND_TAGS: Record<string, string> = {
  text: "TEXT",
  voice: "VOICE",
  announcement: "ANNOUNCE",
  thread: "THREAD",
  stage: "STAGE",
  forum: "FORUM",
  media: "MEDIA",
  category: "CATEGORY",
};

/** Short uppercase channel-kind tag (e.g. "TEXT", "FORUM"). */
export function channelKindTag(kind: string): string {
  return CHANNEL_KIND_TAGS[kind] ?? kind.toUpperCase();
}

export function channelKindLabel(kind: string): string {
  switch (kind) {
    case "text":
      return "Text channel";
    case "voice":
      return "Voice channel";
    case "announcement":
      return "Announcement channel";
    case "thread":
      return "Thread";
    case "stage":
      return "Stage channel";
    case "forum":
      return "Forum channel";
    case "media":
      return "Media channel";
    default:
      return kind;
  }
}

/** Compact glyph used before channel names. */
export function channelGlyph(kind: string): string {
  switch (kind) {
    case "text":
    case "announcement":
      return "#";
    case "voice":
    case "stage":
      return "♪";
    case "forum":
    case "media":
      return "▤";
    case "thread":
      return "↳";
    default:
      return "•";
  }
}

export function sourceLabel(source: string): string {
  switch (source) {
    case "guild":
      return "Server";
    case "external":
      return "External";
    case "unicode":
      return "Unicode";
    case "other":
      return "Other";
    default:
      return source;
  }
}

// ---------------------------------------------------------------------------
// Dashboard filters
// ---------------------------------------------------------------------------

export type EmojiSourceFilter = "all" | "server" | "external" | "unicode";

export interface DashboardFilters {
  /** Local calendar date (YYYY-MM-DD) or "". Start-of-day is inclusive. */
  fromDate: string;
  /** Local calendar date (YYYY-MM-DD) or "". End-of-day is inclusive. */
  toDate: string;
  /** null = all available channels (param omitted); otherwise explicit channel IDs. */
  channelIds: string[] | null;
  emojiSource: EmojiSourceFilter;
  authorScope: "members" | "all";
  reactionKind: "all" | "normal" | "super";
}

export const DEFAULT_FILTERS: DashboardFilters = {
  fromDate: "",
  toDate: "",
  channelIds: null,
  emojiSource: "all",
  authorScope: "members",
  reactionKind: "all",
};

const DATE_PATTERN = /^(\d{4})-(\d{2})-(\d{2})$/;

function parseLocalDateParts(value: string): { year: number; month: number; day: number } | null {
  const match = DATE_PATTERN.exec(value);
  if (!match) return null;
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  if (month < 1 || month > 12 || day < 1 || day > 31) return null;
  const probe = new Date(year, month - 1, day, 12, 0, 0, 0);
  if (probe.getFullYear() !== year || probe.getMonth() !== month - 1 || probe.getDate() !== day) {
    return null;
  }
  return { year, month, day };
}

/** Local 00:00:00.000 for a YYYY-MM-DD date, or null if empty/invalid. */
export function parseLocalDateStart(value: string): number | null {
  const parts = parseLocalDateParts(value);
  if (!parts) return null;
  return new Date(parts.year, parts.month - 1, parts.day, 0, 0, 0, 0).getTime();
}

/** Local 23:59:59.999 for a YYYY-MM-DD date, or null if empty/invalid. */
export function parseLocalDateEnd(value: string): number | null {
  const parts = parseLocalDateParts(value);
  if (!parts) return null;
  return new Date(parts.year, parts.month - 1, parts.day, 23, 59, 59, 999).getTime();
}

/** Validation message for the date inputs, or null when they're acceptable. */
export function dateRangeError(filters: Pick<DashboardFilters, "fromDate" | "toDate">): string | null {
  const { fromDate, toDate } = filters;
  const fromTrim = fromDate.trim();
  const toTrim = toDate.trim();
  const from = fromTrim ? parseLocalDateStart(fromTrim) : null;
  const to = toTrim ? parseLocalDateEnd(toTrim) : null;
  if (fromTrim && from === null) return "Start date is not a valid date.";
  if (toTrim && to === null) return "End date is not a valid date.";
  if (from !== null && to !== null && from > to) {
    return "Start date must be on or before the end date.";
  }
  return null;
}

/** Convert UI filter state to wire params, omitting defaults/unset values. */
export function toApiFilters(filters: DashboardFilters): AnalyticsFilterParams {
  const api: AnalyticsFilterParams = {};
  const from = filters.fromDate.trim() ? parseLocalDateStart(filters.fromDate.trim()) : null;
  const to = filters.toDate.trim() ? parseLocalDateEnd(filters.toDate.trim()) : null;
  if (from !== null) api.from = from;
  if (to !== null) api.to = to;
  if (filters.channelIds !== null && filters.channelIds.length > 0) {
    api.channels = [...filters.channelIds];
  }
  if (filters.emojiSource !== "all") api.emoji_source = filters.emojiSource;
  if (filters.authorScope === "all") api.author_scope = "all";
  if (filters.reactionKind !== "all") api.reaction_kind = filters.reactionKind;
  return api;
}

/** Stable query-string key for the active API filters (used for query keys and resets). */
export function filtersKey(filters: AnalyticsFilterParams): string {
  return appendFilterParams(new URLSearchParams(), filters).toString();
}

/** How many filter groups differ from defaults. */
export function countActiveFilters(filters: DashboardFilters): number {
  let count = 0;
  if (filters.fromDate.trim() || filters.toDate.trim()) count += 1;
  if (filters.channelIds !== null) count += 1;
  if (filters.emojiSource !== "all") count += 1;
  if (filters.authorScope === "all") count += 1;
  if (filters.reactionKind !== "all") count += 1;
  return count;
}

export function isDefaultFilters(filters: DashboardFilters): boolean {
  return countActiveFilters(filters) === 0;
}

/** Convert epoch ms to a YYYY-MM-DD local date string (for date input defaults/min/max). */
export function toLocalDateInput(ms: number | null | undefined): string {
  if (ms == null) return "";
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) return "";
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, "0");
  const d = String(date.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

/** Tiny non-cryptographic hash for client-side list keys if ever needed. */
export function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}
