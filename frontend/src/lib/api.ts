/**
 * Typed client for the Discord Emote Analyzer backend (`/api`, same-origin cookies).
 *
 * - Every request sends `credentials: "include"` so the HttpOnly session cookie goes along.
 * - Mutations automatically carry the per-session `x-csrf-token` header (from `/api/auth/me`).
 * - Errors are normalised to `ApiError` from the backend's `{ error: { code, message } }` envelope.
 * - A global 401 handler lets the auth layer drop back to the login screen.
 */

export const API_BASE = "/api";

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

export class ApiError extends Error {
  readonly status: number;
  readonly code: string;

  constructor(status: number, code: string, message: string) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
  }

  get isUnauthorized(): boolean {
    return this.status === 401;
  }

  get isForbidden(): boolean {
    return this.status === 403;
  }

  get isNotFound(): boolean {
    return this.status === 404;
  }

  get isConflict(): boolean {
    return this.status === 409;
  }

  get isValidation(): boolean {
    return this.status === 422 || this.status === 400;
  }
}

// ---------------------------------------------------------------------------
// Session / CSRF plumbing
// ---------------------------------------------------------------------------

let csrfToken: string | null = null;
let unauthorizedHandler: (() => void) | null = null;

/** Store the CSRF token returned by `/api/auth/me` (null when signed out). */
export function setCsrfToken(token: string | null): void {
  csrfToken = token;
}

/** Register the callback invoked whenever a non-auth request returns 401. */
export function setUnauthorizedHandler(handler: (() => void) | null): void {
  unauthorizedHandler = handler;
}

// ---------------------------------------------------------------------------
// Types (mirrors backend/src/api/**, backend/src/analytics/**)
// ---------------------------------------------------------------------------

export interface UserProfile {
  id: string;
  username: string;
  global_name: string | null;
  avatar: string | null;
}

export interface MeResponse {
  user: UserProfile;
  is_admin: boolean;
  csrf_token: string;
  session_expires_at: number;
}

export type GuildRole = "admin" | "viewer";

export interface GuildListItem {
  id: string;
  name: string;
  icon: string | null;
  role: GuildRole;
  snapshot_count: number;
  latest_snapshot_id: string | null;
  active_scan_id: string | null;
}

export interface GuildListResponse {
  guilds: GuildListItem[];
}

export interface SetupChannel {
  id: string;
  name: string;
  kind: string;
  parent_id: string | null;
  parent_name: string | null;
  position: number;
  is_thread_container: boolean;
}

export interface ScanSetupResponse {
  guild: { id: string; name: string; icon: string | null };
  channels: SetupChannel[];
  emoji_count: number | null;
  sticker_count: number | null;
  warnings: string[];
}

export type ScanStatus = "queued" | "running" | "completed" | "failed" | "cancelled" | "interrupted";
export type ScanChannelStatus = "pending" | "running" | "done" | "skipped" | "failed";

export interface ScanProgress {
  channels_total: number;
  channels_done: number;
  channels_skipped: number;
  channels_failed: number;
  channels_remaining: number;
  messages_scanned: number;
  messages_included: number;
  emoji_occurrences: number;
  reaction_adds: number;
  stickers_sent: number;
}

export interface ScanSummary {
  id: string;
  guild_id: string;
  guild_name: string;
  guild_icon: string | null;
  status: ScanStatus;
  created_at: number;
  started_at: number | null;
  finished_at: number | null;
  cutoff_at: number;
  date_from: number | null;
  date_to: number | null;
  include_threads: boolean;
  channel_ids: string[] | null;
  created_by: UserProfile;
  error: string | null;
  progress: ScanProgress;
}

export interface ScanChannelItem {
  channel_id: string;
  name: string;
  kind: string;
  parent_id: string | null;
  parent_name: string | null;
  is_thread: boolean;
  status: ScanChannelStatus;
  skip_reason: string | null;
  messages_scanned: number;
  messages_included: number;
  error: string | null;
}

export interface ScanWarningItem {
  channel_id: string | null;
  code: string;
  message: string;
  created_at: number;
}

export interface ScanDetailResponse {
  scan: ScanSummary;
  channels: ScanChannelItem[];
  warnings: ScanWarningItem[];
}

export interface ScanListResponse {
  scans: ScanSummary[];
}

export interface CreateScanRequest {
  date_from?: number | null;
  date_to?: number | null;
  include_threads?: boolean;
  channel_ids?: string[] | null;
}

export interface SnapshotListItem {
  id: string;
  guild_id: string;
  guild_name: string;
  guild_icon: string | null;
  completed_at: number | null;
  cutoff_at: number;
  date_from: number | null;
  date_to: number | null;
  messages_included: number;
  message_emoji_occurrences: number;
  reaction_adds: number;
  stickers_sent: number;
  channels_done: number;
  channels_total: number;
}

export interface SnapshotListResponse {
  snapshots: SnapshotListItem[];
}

export interface SnapshotInfo {
  id: string;
  guild_id: string;
  guild_name: string;
  guild_icon: string | null;
  completed_at: number | null;
  cutoff_at: number;
  date_from: number | null;
  date_to: number | null;
  include_threads: boolean;
}

export interface SnapshotWarning {
  channel_id: string | null;
  code: string;
  message: string;
}

export interface Coverage {
  channels_total: number;
  channels_done: number;
  channels_skipped: number;
  channels_failed: number;
  messages_scanned: number;
  messages_included: number;
  warnings: SnapshotWarning[];
}

export interface FilterChannel {
  id: string;
  name: string;
  kind: string;
  parent_id: string | null;
  parent_name: string | null;
  is_thread: boolean;
}

export interface AvailableFilters {
  channels: FilterChannel[];
  date_from: number | null;
  date_to: number | null;
  cutoff_at: number;
}

export interface SummaryTotals {
  total_actions: number;
  messages_sent: number;
  message_emoji_occurrences: number;
  message_emoji_custom_occurrences: number;
  message_emoji_unicode_occurrences: number;
  messages_with_emoji: number;
  emoji_users: number;
  unique_message_emojis: number;
  reaction_adds: number;
  reaction_normal_adds: number;
  reaction_burst_adds: number;
  reacted_messages: number;
  reaction_users: number;
  unique_reaction_emojis: number;
  sticker_sends: number;
  messages_with_stickers: number;
  sticker_users: number;
  unique_stickers: number;
  unique_members: number;
}

export interface SnapshotSummaryResponse {
  snapshot: SnapshotInfo;
  coverage: Coverage;
  available_filters: AvailableFilters;
  totals: SummaryTotals;
}

export type Granularity = "day" | "week" | "month";

export interface TimeseriesPoint {
  bucket_start: number;
  messages: number;
  message_emoji: number;
  reaction: number;
  sticker: number;
}

export interface TimeseriesResponse {
  granularity: Granularity;
  points: TimeseriesPoint[];
}

export interface MyActivityPoint {
  bucket_start: number;
  messages: number;
  message_emoji: number;
  reaction: number;
  sticker: number;
}

export type EmojiUsageKind = "messages" | "reactions";
export type EmojiAssetSource = "guild" | "external" | "unicode";

export interface EmojiRow {
  emoji_key: string;
  kind: "custom" | "unicode";
  custom_emoji_id: string | null;
  name: string | null;
  display: string;
  animated: boolean;
  source: EmojiAssetSource;
  count: number;
  messages: number;
  unique_users: number;
  share: number;
  normal_count?: number;
  burst_count?: number;
}

export interface EmojiListResponse {
  usage: EmojiUsageKind;
  items: EmojiRow[];
  total: number;
  scope_count: number;
  limit: number;
  offset: number;
}

export interface EmojiMetaDto {
  emoji_key: string;
  kind: "custom" | "unicode";
  custom_emoji_id: string | null;
  name: string | null;
  display: string;
  animated: boolean;
  source: EmojiAssetSource;
  in_guild: boolean;
  available: boolean | null;
}

export interface CountPoint {
  bucket_start: number;
  count: number;
}

export interface DetailUserRow {
  user_id: string;
  username: string;
  global_name: string | null;
  avatar: string | null;
  is_bot: boolean;
  is_webhook: boolean;
  count: number;
}

export interface DetailChannelRow {
  channel_id: string;
  name: string;
  count: number;
}

export interface DetailEmojiRow {
  emoji: EmojiMetaDto;
  count: number;
}

export interface EmojiDetailResponse {
  emoji: EmojiMetaDto;
  usage: EmojiUsageKind;
  count: number;
  normal_count?: number;
  burst_count?: number;
  messages: number;
  unique_users: number;
  share: number;
  timeseries: CountPoint[];
  top_users: DetailUserRow[];
  channels: DetailChannelRow[];
}

export type StickerSource = "guild" | "other";

export interface StickerRow {
  sticker_id: string;
  name: string;
  format_type: number;
  source: StickerSource;
  in_guild: boolean;
  count: number;
  messages: number;
  unique_users: number;
  share: number;
}

export interface StickerListResponse {
  items: StickerRow[];
  total: number;
  scope_count: number;
  limit: number;
  offset: number;
}

export interface StickerMetaDto {
  sticker_id: string;
  name: string;
  format_type: number;
  source: StickerSource;
  in_guild: boolean;
  description: string | null;
  available: boolean | null;
}

export interface StickerDetailResponse {
  sticker: StickerMetaDto;
  count: number;
  messages: number;
  unique_users: number;
  share: number;
  timeseries: CountPoint[];
  top_users: DetailUserRow[];
  channels: DetailChannelRow[];
}

export interface MemberUser {
  id: string;
  username: string;
  global_name: string | null;
  avatar: string | null;
  is_bot: boolean;
  is_webhook: boolean;
}

export interface MemberRow {
  user: MemberUser;
  emoji_occurrences: number;
  emoji_messages: number;
  reaction_adds: number;
  normal_reactions: number;
  super_reactions: number;
  sticker_sends: number;
  total_actions: number;
  messages_sent: number;
}

export interface MemberListResponse {
  items: MemberRow[];
  total: number;
  limit: number;
  offset: number;
}

export interface MemberDetailResponse {
  member: MemberUser;
  messages_sent: number;
  emoji_occurrences: number;
  emoji_messages: number;
  reaction_adds: number;
  normal_reactions: number;
  super_reactions: number;
  sticker_sends: number;
  total_actions: number;
  timeseries: CountPoint[];
  top_emojis: DetailEmojiRow[];
  channels: DetailChannelRow[];
}

export interface MyStatsChannelRow {
  channel_id: string;
  name: string;
  count: number;
  messages_sent: number;
}

export interface MyStatsResponse {
  member: MemberUser;
  in_snapshot: boolean;
  total_actions: number;
  messages_sent: number;
  emoji_occurrences: number;
  emoji_messages: number;
  reaction_adds: number;
  normal_reactions: number;
  super_reactions: number;
  sticker_sends: number;
  rank: number | null;
  ranked_members: number;
  active_days: number;
  timeseries: MyActivityPoint[];
  top_emojis: DetailEmojiRow[];
  channels: MyStatsChannelRow[];
}

export interface ChannelRow {
  channel_id: string;
  name: string;
  kind: string;
  parent_id: string | null;
  parent_name: string | null;
  is_thread: boolean;
  emoji_occurrences: number;
  reaction_adds: number;
  sticker_sends: number;
  total_actions: number;
  unique_members: number;
  messages_sent: number;
}

export interface ChannelListResponse {
  items: ChannelRow[];
  total: number;
  limit: number;
  offset: number;
}

export interface ChannelMetaDto {
  channel_id: string;
  name: string;
  kind: string;
  parent_id: string | null;
  parent_name: string | null;
  is_thread: boolean;
}

export interface ChannelDetailResponse {
  channel: ChannelMetaDto;
  messages_sent: number;
  emoji_occurrences: number;
  reaction_adds: number;
  sticker_sends: number;
  total_actions: number;
  unique_members: number;
  timeseries: CountPoint[];
  top_users: DetailUserRow[];
  top_emojis: DetailEmojiRow[];
}

export interface InventoryEmojiRow {
  emoji_key: string;
  name: string | null;
  display: string;
  custom_emoji_id: string | null;
  animated: boolean;
  available: boolean | null;
  message_occurrences: number;
  reaction_adds: number;
  total_uses: number;
  used: boolean;
}

export interface InventoryStickerRow {
  sticker_id: string;
  name: string;
  format_type: number;
  available: boolean | null;
  sends: number;
  used: boolean;
}

export interface InventoryResponse {
  emojis: InventoryEmojiRow[];
  stickers: InventoryStickerRow[];
}

export interface InventoryEmojiDetailResponse {
  emoji: EmojiMetaDto;
  message_occurrences: number;
  reaction_adds: number;
  total_uses: number;
  messages: number;
  unique_users: number;
  timeseries: CountPoint[];
  top_users: DetailUserRow[];
  channels: DetailChannelRow[];
}

/**
 * Common analytics filter params (already converted to wire form).
 * Unset / default values are omitted when building the query string.
 */
export interface AnalyticsFilterParams {
  from?: number;
  to?: number;
  channels?: string[];
  emoji_source?: "server" | "external" | "unicode";
  author_scope?: "members" | "all";
  reaction_kind?: "all" | "normal" | "super";
}

// ---------------------------------------------------------------------------
// Fetch core
// ---------------------------------------------------------------------------

type QueryValue = string | number | boolean | null | undefined;
export type QueryParams = Record<string, QueryValue>;

function withQuery(path: string, params?: QueryParams | URLSearchParams): string {
  if (!params) return path;
  const search = params instanceof URLSearchParams ? params : new URLSearchParams();
  if (!(params instanceof URLSearchParams)) {
    for (const [key, value] of Object.entries(params)) {
      if (value === undefined || value === null || value === "") continue;
      search.set(key, String(value));
    }
  }
  const qs = search.toString();
  return qs ? `${path}?${qs}` : path;
}

function defaultErrorMessage(status: number): string {
  switch (status) {
    case 400:
      return "The request was invalid.";
    case 401:
      return "Your session has expired. Sign in again.";
    case 403:
      return "You don't have permission to do that.";
    case 404:
      return "That resource could not be found.";
    case 409:
      return "That action conflicts with the current state. Refresh and try again.";
    case 422:
      return "Some of the submitted values are invalid.";
    case 502:
      return "The server could not reach Discord. Try again shortly.";
    case 503:
      return "The service is temporarily unavailable. Try again shortly.";
    default:
      return status >= 500 ? "The server hit an unexpected error. Try again." : `Request failed (${status}).`;
  }
}

function extractError(data: unknown, status: number): { code: string; message: string } {
  if (data && typeof data === "object" && "error" in data) {
    const envelope = (data as { error?: unknown }).error;
    if (envelope && typeof envelope === "object") {
      const { code, message } = envelope as { code?: unknown; message?: unknown };
      return {
        code: typeof code === "string" && code ? code : `http_${status}`,
        message: typeof message === "string" && message.trim() ? message : defaultErrorMessage(status),
      };
    }
  }
  return { code: `http_${status}`, message: defaultErrorMessage(status) };
}

async function ensureCsrfToken(): Promise<string | null> {
  if (csrfToken) return csrfToken;
  try {
    const me = await apiFetch<MeResponse>("/auth/me");
    csrfToken = me.csrf_token;
    return csrfToken;
  } catch {
    return null;
  }
}

interface FetchOptions {
  method?: "GET" | "POST" | "DELETE";
  body?: unknown;
  signal?: AbortSignal;
  query?: QueryParams | URLSearchParams;
}

export async function apiFetch<T>(path: string, options: FetchOptions = {}): Promise<T> {
  const { method = "GET", body, signal, query } = options;
  const isMutation = method !== "GET";
  const headers: Record<string, string> = { Accept: "application/json" };

  if (body !== undefined) headers["Content-Type"] = "application/json";
  if (isMutation) {
    const token = await ensureCsrfToken();
    if (token) headers["x-csrf-token"] = token;
  }

  const url = withQuery(`${API_BASE}${path}`, query);
  let response: Response;
  try {
    response = await fetch(url, {
      method,
      headers,
      credentials: "include",
      body: body !== undefined ? JSON.stringify(body) : undefined,
      signal,
    });
  } catch (err) {
    if (err instanceof DOMException && err.name === "AbortError") throw err;
    throw new ApiError(
      0,
      "network_error",
      "Could not reach the server. Check your connection and try again.",
    );
  }

  if (response.status === 204) return undefined as T;

  let data: unknown = null;
  const text = await response.text();
  if (text) {
    try {
      data = JSON.parse(text) as unknown;
    } catch {
      data = null;
    }
  }

  if (!response.ok) {
    const { code, message } = extractError(data, response.status);
    const error = new ApiError(response.status, code, message);
    if (response.status === 401 && path !== "/auth/me") {
      unauthorizedHandler?.();
    }
    throw error;
  }

  return data as T;
}

// ---------------------------------------------------------------------------
// Query-string helpers
// ---------------------------------------------------------------------------

/** Append API filter params (from/to/channels/author_scope/reaction_kind) to a URLSearchParams. */
export function appendFilterParams(
  search: URLSearchParams,
  filters?: AnalyticsFilterParams,
): URLSearchParams {
  if (!filters) return search;
  if (filters.from !== undefined) search.set("from", String(filters.from));
  if (filters.to !== undefined) search.set("to", String(filters.to));
  if (filters.channels && filters.channels.length > 0) {
    search.set("channels", filters.channels.join(","));
  }
  if (filters.emoji_source) {
    search.set("emoji_source", filters.emoji_source);
  }
  if (filters.author_scope && filters.author_scope !== "members") {
    search.set("author_scope", filters.author_scope);
  }
  if (filters.reaction_kind && filters.reaction_kind !== "all") {
    search.set("reaction_kind", filters.reaction_kind);
  }
  return search;
}

export type SortDirection = "asc" | "desc";

interface ListParams {
  q?: string;
  sort?: string;
  sortDir?: SortDirection;
  limit?: number;
  offset?: number;
  filters?: AnalyticsFilterParams;
}

function analyticsQuery(extra: QueryParams, filters?: AnalyticsFilterParams): URLSearchParams {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(extra)) {
    if (value === undefined || value === null || value === "") continue;
    search.set(key, String(value));
  }
  return appendFilterParams(search, filters);
}

function seg(value: string): string {
  return encodeURIComponent(value);
}

// ---------------------------------------------------------------------------
// Auth
// ---------------------------------------------------------------------------

export function loginUrl(): string {
  return `${API_BASE}/auth/login`;
}

export function getMe(): Promise<MeResponse> {
  return apiFetch<MeResponse>("/auth/me");
}

export function logout(): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>("/auth/logout", { method: "POST" });
}

// ---------------------------------------------------------------------------
// Guilds
// ---------------------------------------------------------------------------

export function getGuilds(): Promise<GuildListResponse> {
  return apiFetch<GuildListResponse>("/guilds");
}

export function getScanSetup(guildId: string): Promise<ScanSetupResponse> {
  return apiFetch<ScanSetupResponse>(`/guilds/${seg(guildId)}/scan-setup`);
}

// ---------------------------------------------------------------------------
// Scans
// ---------------------------------------------------------------------------

export function createScan(guildId: string, body: CreateScanRequest): Promise<ScanDetailResponse> {
  return apiFetch<ScanDetailResponse>(`/guilds/${seg(guildId)}/scans`, { method: "POST", body });
}

export function getScans(): Promise<ScanListResponse> {
  return apiFetch<ScanListResponse>("/scans");
}

export function getScan(scanId: string): Promise<ScanDetailResponse> {
  return apiFetch<ScanDetailResponse>(`/scans/${seg(scanId)}`);
}

export function cancelScan(scanId: string): Promise<ScanDetailResponse> {
  return apiFetch<ScanDetailResponse>(`/scans/${seg(scanId)}/cancel`, { method: "POST" });
}

export function resumeScan(scanId: string): Promise<ScanDetailResponse> {
  return apiFetch<ScanDetailResponse>(`/scans/${seg(scanId)}/resume`, { method: "POST" });
}

export function deleteScan(scanId: string): Promise<void> {
  return apiFetch<void>(`/scans/${seg(scanId)}`, { method: "DELETE" });
}

// ---------------------------------------------------------------------------
// Snapshots (read-only analytics)
// ---------------------------------------------------------------------------

export function getSnapshots(): Promise<SnapshotListResponse> {
  return apiFetch<SnapshotListResponse>("/snapshots");
}

export function getSnapshotSummary(
  snapshotId: string,
  filters?: AnalyticsFilterParams,
): Promise<SnapshotSummaryResponse> {
  return apiFetch<SnapshotSummaryResponse>(`/snapshots/${seg(snapshotId)}/summary`, {
    query: analyticsQuery({}, filters),
  });
}

export function getTimeseries(
  snapshotId: string,
  granularity: Granularity,
  filters?: AnalyticsFilterParams,
): Promise<TimeseriesResponse> {
  return apiFetch<TimeseriesResponse>(`/snapshots/${seg(snapshotId)}/timeseries`, {
    query: analyticsQuery({ granularity }, filters),
  });
}

export function getMyStats(
  snapshotId: string,
  filters?: AnalyticsFilterParams,
): Promise<MyStatsResponse> {
  return apiFetch<MyStatsResponse>(`/snapshots/${seg(snapshotId)}/me`, {
    query: analyticsQuery({}, filters),
  });
}

export function getEmojis(
  snapshotId: string,
  params: ListParams & { kind: EmojiUsageKind },
): Promise<EmojiListResponse> {
  return apiFetch<EmojiListResponse>(`/snapshots/${seg(snapshotId)}/emojis`, {
    query: analyticsQuery(
      {
        kind: params.kind,
        q: params.q,
        sort: params.sort,
        sort_dir: params.sortDir,
        limit: params.limit,
        offset: params.offset,
      },
      params.filters,
    ),
  });
}

export function getEmojiDetail(
  snapshotId: string,
  params: { emojiKey: string; kind: EmojiUsageKind; filters?: AnalyticsFilterParams },
): Promise<EmojiDetailResponse> {
  return apiFetch<EmojiDetailResponse>(`/snapshots/${seg(snapshotId)}/emojis/detail`, {
    query: analyticsQuery({ emoji_key: params.emojiKey, kind: params.kind }, params.filters),
  });
}

export function getStickers(snapshotId: string, params: ListParams): Promise<StickerListResponse> {
  return apiFetch<StickerListResponse>(`/snapshots/${seg(snapshotId)}/stickers`, {
    query: analyticsQuery(
      {
        q: params.q,
        sort: params.sort,
        sort_dir: params.sortDir,
        limit: params.limit,
        offset: params.offset,
      },
      params.filters,
    ),
  });
}

export function getStickerDetail(
  snapshotId: string,
  params: { stickerId: string; filters?: AnalyticsFilterParams },
): Promise<StickerDetailResponse> {
  return apiFetch<StickerDetailResponse>(`/snapshots/${seg(snapshotId)}/stickers/detail`, {
    query: analyticsQuery({ sticker_id: params.stickerId }, params.filters),
  });
}

export function getMembers(snapshotId: string, params: ListParams): Promise<MemberListResponse> {
  return apiFetch<MemberListResponse>(`/snapshots/${seg(snapshotId)}/members`, {
    query: analyticsQuery(
      {
        q: params.q,
        sort: params.sort,
        sort_dir: params.sortDir,
        limit: params.limit,
        offset: params.offset,
      },
      params.filters,
    ),
  });
}

export function getChannels(snapshotId: string, params: ListParams): Promise<ChannelListResponse> {
  return apiFetch<ChannelListResponse>(`/snapshots/${seg(snapshotId)}/channels`, {
    query: analyticsQuery(
      {
        q: params.q,
        sort: params.sort,
        sort_dir: params.sortDir,
        limit: params.limit,
        offset: params.offset,
      },
      params.filters,
    ),
  });
}

export function getChannelDetail(
  snapshotId: string,
  params: { channelId: string; filters?: AnalyticsFilterParams },
): Promise<ChannelDetailResponse> {
  return apiFetch<ChannelDetailResponse>(`/snapshots/${seg(snapshotId)}/channels/detail`, {
    query: analyticsQuery({ channel_id: params.channelId }, params.filters),
  });
}

export function getMemberDetail(
  snapshotId: string,
  params: { userId: string; filters?: AnalyticsFilterParams },
): Promise<MemberDetailResponse> {
  return apiFetch<MemberDetailResponse>(`/snapshots/${seg(snapshotId)}/members/detail`, {
    query: analyticsQuery({ user_id: params.userId }, params.filters),
  });
}

export function getInventory(
  snapshotId: string,
  filters?: AnalyticsFilterParams,
): Promise<InventoryResponse> {
  return apiFetch<InventoryResponse>(`/snapshots/${seg(snapshotId)}/inventory`, {
    query: analyticsQuery({}, filters),
  });
}

export function getInventoryEmojiDetail(
  snapshotId: string,
  params: { emojiKey: string; filters?: AnalyticsFilterParams },
): Promise<InventoryEmojiDetailResponse> {
  return apiFetch<InventoryEmojiDetailResponse>(
    `/snapshots/${seg(snapshotId)}/inventory/emojis/detail`,
    {
      query: analyticsQuery({ emoji_key: params.emojiKey }, params.filters),
    },
  );
}

export function getInventoryStickerDetail(
  snapshotId: string,
  params: { stickerId: string; filters?: AnalyticsFilterParams },
): Promise<StickerDetailResponse> {
  return apiFetch<StickerDetailResponse>(
    `/snapshots/${seg(snapshotId)}/inventory/stickers/detail`,
    {
      query: analyticsQuery({ sticker_id: params.stickerId }, params.filters),
    },
  );
}
