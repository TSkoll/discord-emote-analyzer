# HTTP API

All routes are served under `/api`. JSON errors use:

```json
{ "error": { "code": "forbidden", "message": "Admin access is required for this action." } }
```

All `/api` routes except the OAuth sign-in endpoints and `/api/health` require a valid session. Mutating routes (`POST`, `DELETE`) require an admin session plus an `x-csrf-token` header matching the `csrf_token` returned by `GET /api/auth/me` (self-logout requires only the CSRF token and the session). When an `Origin` header is present it must match `APP_BASE_URL`; if `Origin` is absent but `Referer` is present, the Referer's origin is validated instead. API responses are sent with `Cache-Control: no-store`.

## Access model

- **Allowlisted admin** — Discord user ID listed in `ADMIN_USER_IDS`. Can manage scans for every guild the bot is installed in and read every completed snapshot. Does not need to be a guild member.
- **Viewer** — any other authenticated user who is a current member of a guild (verified from the Discord `guilds` OAuth scope and refreshed periodically). Can read **completed** snapshots of that guild only when the snapshot contains captured data related to them (they appear in the snapshot's captured users, having authored an included message or reacted to an included message). Snapshot lists, guild snapshot counts and latest-snapshot links are filtered to those snapshots only.
- Discord server-owner or Administrator permissions do not grant app admin access unless the user ID is allowlisted.
- Incomplete scans, non-member reads, and snapshots without data related to the viewer are never exposed to viewers, and admin routes and every resource-mutating endpoint require an allowlisted admin. Unauthorized snapshot reads return `404` so unrelated snapshots cannot be enumerated.

## Authentication

| Method & path | Description |
|---|---|
| `GET /api/auth/login` | Redirects to Discord OAuth2 (`identify guilds`, Authorization Code + PKCE). Sets a short-lived HttpOnly `eva_oauth_state` cookie bound to the single-use `state`. |
| `GET /api/auth/callback` | OAuth redirect target. Validates the `state` against both the server-side row and the browser-bound state cookie, checks `iss`, exchanges the code, creates a session, clears the state cookie and redirects to `/` (or `/login?error=...`). |
| `GET /api/auth/me` | `200` `{ user: { id, username, global_name, avatar }, is_admin, csrf_token, session_expires_at }` or `401`. |
| `POST /api/auth/logout` | CSRF-protected. Revokes the Discord token, deletes the session, clears the cookie. |

OAuth errors redirected to `/login?error=...`: `server_config`, `access_denied`, `invalid_state`, `oauth_failed`, `missing_scope`.

## Guilds

| Method & path | Access | Description |
|---|---|---|
| `GET /api/guilds` | Authenticated | `{ guilds: [{ id, name, icon, role: "admin" \| "viewer", snapshot_count, latest_snapshot_id, active_scan_id }] }`. Admins see all bot-installed guilds with all completed snapshots; viewers see only current memberships, and their `snapshot_count` / `latest_snapshot_id` include only completed snapshots containing their captured data. |
| `GET /api/guilds/{guildId}/scan-setup` | Admin | Preflight: guild, accessible message-bearing channels, inventory counts and warnings. |

## Scans (admin only)

| Method & path | Description |
|---|---|
| `POST /api/guilds/{guildId}/scans` | Creates and starts a scan. Body: `{ date_from?: number, date_to?: number, include_threads?: boolean, channel_ids?: string[] }`. All timestamps are epoch milliseconds; dates are inclusive. Returns `201 ScanDetailResponse`. One active scan is allowed at a time (`409` otherwise). |
| `GET /api/scans` | `{ scans: ScanSummary[] }`, newest first. |
| `GET /api/scans/{scanId}` | `ScanDetailResponse` including live progress, channel states and warnings. Poll while `queued`/`running`. |
| `POST /api/scans/{scanId}/cancel` | Requests cancellation of a queued/running scan. The status becomes `cancelled` once workers stop. |
| `POST /api/scans/{scanId}/resume` | Resumes an `interrupted` (backend restart) or `cancelled` scan from per-channel cursors. |
| `DELETE /api/scans/{scanId}` | Deletes a terminal scan/snapshot and all facts. Active scans must be cancelled first (`409`). |

`ScanSummary`:

```json
{
  "id": "uuid",
  "guild_id": "snowflake",
  "guild_name": "Server",
  "guild_icon": null,
  "status": "queued | running | completed | failed | cancelled | interrupted",
  "created_at": 0,
  "started_at": null,
  "finished_at": null,
  "cutoff_at": 0,
  "date_from": null,
  "date_to": null,
  "include_threads": true,
  "channel_ids": null,
  "created_by": { "id": "user-id", "username": "name", "global_name": null, "avatar": null },
  "error": null,
  "progress": {
    "channels_total": 0,
    "channels_done": 0,
    "channels_skipped": 0,
    "channels_failed": 0,
    "channels_remaining": 0,
    "messages_scanned": 0,
    "messages_included": 0,
    "emoji_occurrences": 0,
    "reaction_adds": 0,
    "stickers_sent": 0
  }
}
```

`ScanDetailResponse` adds:

- `channels: [{ channel_id, name, kind, parent_id, parent_name, is_thread, status, skip_reason, messages_scanned, messages_included, error }]`
- `warnings: [{ channel_id, code, message, created_at }]`

## Snapshots (read-only)

Snapshots are **completed** scans. Admins can read every completed snapshot. Non-admin users can read a snapshot only when they are a current member of its guild and the snapshot contains captured data related to them (`scan_users` includes their Discord user ID from an included message they sent or a reaction they gave); all other users and snapshots without their data receive `404`.

- `GET /api/snapshots` → `{ snapshots: SnapshotListItem[] }`
- `GET /api/snapshots/{id}/summary` → snapshot metadata, coverage, available filters, totals
- `GET /api/snapshots/{id}/me` → personal stats for the signed-in Discord account under the shared filters
- `GET /api/snapshots/{id}/timeseries` → `{ granularity, points: [{ bucket_start, messages, message_emoji, reaction, sticker }] }`
- `GET /api/snapshots/{id}/emojis` → message or reaction emoji leaderboard
- `GET /api/snapshots/{id}/emojis/detail?kind=messages|reactions&emoji_key=...` → detail for one emoji
- `GET /api/snapshots/{id}/stickers` and `/stickers/detail?sticker_id=...`
- `GET /api/snapshots/{id}/members` → member leaderboard; `/members/detail?user_id=...` → member detail
- `GET /api/snapshots/{id}/channels` → channel breakdown; `/channels/detail?channel_id=...` → channel detail
- `GET /api/snapshots/{id}/inventory` → server emoji/sticker inventory with usage counts (unused first); `/inventory/emojis/detail?emoji_key=...` and `/inventory/stickers/detail?sticker_id=...` → inventory asset detail

### Shared filter parameters

| Parameter | Values | Notes |
|---|---|---|
| `from`, `to` | epoch ms | Inclusive `message_ts` bounds. |
| `channels` | comma-separated snowflakes | Restricts to selected scanned channels. |
| `author_scope` | `members` (default), `all` | `members` excludes bot and webhook authors/reactors. |
| `reaction_kind` | `all` (default), `normal`, `super` | Restricts reaction facts; applies to summary, reaction leaderboards, members, channels and inventory. |
| `emoji_source` | `all` (default), `server`, `external`, `unicode` | Restricts message emoji and reaction emoji by their source (`guild`, `external`, or `unicode`). Stickers match `server` for server inventory stickers and `external` for other/standard stickers; `unicode` matches no stickers. `GET .../inventory` ignores `emoji_source` because its rows are always server-owned assets, while still applying the other filters. |
| `q` | string | Case-insensitive search on names/keys. |
| `sort`, `sort_dir`, `limit`, `offset` | strings/numbers | `sort` picks an endpoint-specific column; `sort_dir` is `asc` or `desc` (default `desc`); `limit` max 200, default 50. Sort keys: `/emojis` `count` (or `share`), `messages`, `unique_users`, `normal`/`burst` (reactions only), `source`, `name`; `/stickers` `count` (or `share`), `messages`, `unique_users`, `source`, `name`; `/members` `total_actions`, `emoji`, `reactions`, `stickers`, `messages`, `name`; `/channels` `total_actions`, `emoji`, `reactions`, `stickers`, `unique_members`, `messages`, `name`. |

### Notes on semantics

- **Detail endpoints:** Every leaderboard row has a matching detail endpoint that applies the same shared filters. Detail `timeseries` are daily UTC buckets spanning the **entire snapshot window** — from the scan's configured `date_from` (or earliest captured message for all-history scans, falling back to fact tables for older snapshots) through `min(date_to, cutoff_at)` — zero-filled even for inactive days, unused inventory assets, or when date filters narrow the values. `GET .../members/detail?user_id=...` returns `MemberDetailResponse` (`member`, `messages_sent`, `emoji_occurrences`, `emoji_messages`, `reaction_adds`, `normal_reactions`, `super_reactions`, `sticker_sends`, `total_actions`, `timeseries`, `top_emojis`, `channels`). `GET .../channels/detail?channel_id=...` returns `ChannelDetailResponse` (`channel`, `messages_sent`, `emoji_occurrences`, `reaction_adds`, `sticker_sends`, `total_actions`, `unique_members`, `timeseries`, `top_users`, `top_emojis`) for completed channels only. Member and channel detail `timeseries` count total emote actions per UTC day; `top_emojis` combines message emoji occurrences and reaction adds, and non-sticker totals follow the active `emoji_source`/`reaction_kind` filters. `GET .../inventory/emojis/detail?emoji_key=...` and `GET .../inventory/stickers/detail?sticker_id=...` resolve guild-owned inventory assets only, ignore `emoji_source` like `/inventory`, and return `InventoryEmojiDetailResponse` (message/reaction/total uses, distinct messages/users) or `StickerDetailResponse` respectively. Missing required IDs return `422`; unknown assets or non-completed channels return `404`.
- **My stats:** `GET /api/snapshots/{id}/me` returns `MyStatsResponse` for the authenticated Discord account using the same shared filters and snapshot access rules as other snapshot endpoints. Fields: `member` (snapshot metadata when captured, otherwise the session profile), `in_snapshot`, `total_actions`, `messages_sent`, `emoji_occurrences`, `emoji_messages`, `reaction_adds`, `normal_reactions`, `super_reactions`, `sticker_sends`, `rank` (competition rank by total emotes among active members in scope; `null` when the viewer has no emote actions), `ranked_members`, `active_days` (UTC days with the viewer's messages or emote actions), `timeseries: [{ bucket_start, messages, message_emoji, reaction, sticker }]` spanning the full snapshot window, `top_emojis`, and `channels` (`[{ channel_id, name, count, messages_sent }]`, where `count` is combined emote actions and `messages_sent` counts the viewer's included messages in that channel under date/channel scope only). Accounts not captured in the scan (for example, an allowlisted admin who is not a guild member) still receive `200` with `in_snapshot: false`, zero metrics, a full zero timeline, and empty breakdowns.
- **Sorting:** leaderboard `sort` keys can be paired with `sort_dir=asc|desc` (default `desc`); any other value returns `422 validation_error`. Primary metric ties fall back to total count descending and then name ascending so pagination stays stable. `share` sorts like `count` (or sends) because the share denominator is fixed within a filtered scope, and `source` orders server → external → Unicode. Inventory rows are returned unused-first and the dashboard re-sorts them client-side.
- **Message volume:** `totals.messages_sent` (summary), `messages` (timeseries points) and `messages_sent` (member and channel rows) count every included message — including plain messages with no emoji, stickers, or reactions. Message counts respect `from`, `to`, `channels` and `author_scope`, but ignore `emoji_source` and `reaction_kind` because those restrict emote/reaction facts rather than whether a message was sent. Member rows are still limited to members with at least one emote action in scope; use `sort=messages` on `/members` or `/channels` to order by message volume. Snapshots captured before the `scan_messages` migration have no message-activity rows and report zero message volume.
- **Sources:** `server` = custom emoji/stickers owned by the scanned server; `external` = custom emoji from other servers plus non-inventory/standard stickers; `unicode` = Unicode emoji only. Share denominators and `scope_count` respect the source filter, except inventory which always describes server-owned assets.
- **Message emojis** count occurrences in message `content` only. Embeds, components, polls, and forwarded-message snapshots are excluded.
- **Reactions** are attributed to every reactor (normal and super reactions are fetched separately). `reaction_adds` counts reactor entries; a member appearing in both normal and super lists for one message/emoji is stored separately by reaction type.
- **Reaction timing** uses the reacted-to message timestamp (`message_ts`), because Discord's REST API does not expose reaction creation times.
- **Stickers** count sticker items on included messages.
- **UTC buckets**: summary `/timeseries` days, weeks (Monday start), and months are grouped in UTC and zero-filled between the first and last non-empty bucket. Detail endpoint timeseries always span the full snapshot window described under **Detail endpoints** regardless of entity activity or active filters. Day buckets start at `bucket_start = floor(message_ts / 86400000) * 86400000`.
- **Share denominators**: leaderboard `scope_count` is the total metric count for the active filters before search (`q`); `total` is the number of rows after search and before pagination.
- **Snapshot boundary**: `cutoff_at` is fixed at scan start. Messages newer than `cutoff_at` (or `date_to`, whichever is earlier) are skipped. Edited messages reflect their content at scan time; deleted messages/reactions are absent.
- **Channels**: only channels the bot can view are returned by Discord; channels without Read Message History (or Connect for voice/stage text) are skipped and reported in channel rows and warnings. Active threads and archived public threads are included when `include_threads` is enabled. Archived private threads are not scanned.
- No raw message text is stored. Facts retain message IDs, channel/author IDs, timestamps, emoji/sticker keys, counts and reaction reactor IDs plus display metadata, and one lightweight row per included message in `scan_messages` for message-volume context.
