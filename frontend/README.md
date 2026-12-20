# Discord Emote Analyzer — Frontend

React 19 + Vite 8 + TypeScript 5.9 single-page app, styled with **Evangelion UI
(EVA-UI)** — the [shadcn registry](https://www.ff.bio/ui/evangelion) from
`ff.bio` (MIT), copied into `src/components/evangelion/`.

The app is the complete frontend for the Discord Emote Analyzer backend in
`../backend`: Discord OAuth sign-in, a guild picker, scan configuration and
live scan progress for administrators, and a read-only analytics dashboard over
completed snapshots for administrators and server members.

## Commands

Run everything from `frontend/` with pnpm:

| Command | What it does |
| --- | --- |
| `pnpm install` | Install dependencies |
| `pnpm dev` | Vite dev server at `http://localhost:5173` (proxies `/api` to `http://127.0.0.1:3000`) |
| `pnpm build` | `tsc --noEmit && vite build` → `dist/` plus bundle analysis in `bundle-analysis/` (`index.html` treemap + `stats.json`) |
| `pnpm typecheck` | `tsc --noEmit` |
| `pnpm test` | `vitest run` — unit tests for `src/lib/format.ts` and `src/lib/api.ts` |
| `pnpm preview` | Serve the production build locally (no `/api` proxy; use a reverse proxy or the backend) |

## Routes & screens

| Route | Screen | Access |
| --- | --- | --- |
| `/login?error=…` | Sign-in screen with friendly OAuth error messages (the query string is stripped after capture) | Unauthenticated |
| `/` | Guild picker: accessible servers with role, completed snapshot count, latest snapshot and active scan links | Any signed-in user |
| `/guilds/:guildId` | Server home: admins get completed snapshots, **START NEW SCAN**, an active-scan banner and the full scan history with cancel / resume / delete (confirm dialogs) and snapshot links; members see only completed snapshots that include their captured activity | Admin (full) / member (filtered read-only snapshots, no scan UI) |
| `/guilds/:guildId/scan/new` | Scan configuration: channel multi-select grouped by category (default all, select all / clear, forum & media flagged thread-only), optional local date window, include-threads switch, inventory counts, warnings, prerequisites alert, 409 conflict handling | Admin only (viewers get **ACCESS DENIED**) |
| `/scans/:scanId` | Live scan progress: polls every 1 s while queued/running, progress bar, stat tiles, per-channel table, warnings, scan metadata, cancel (confirm) / resume / delete (confirm) / open snapshot dashboard | Admin only (viewers get **ACCESS DENIED**) |
| `/snapshots/:snapshotId` | Snapshot dashboard: header with snapshot selector, global filter bar and eight tabs — Overview, My Stats, Message Emojis, Reactions, Stickers, Members, Channels, Inventory. Snapshot selector only lists snapshots visible to the signed-in user. Unknown, incomplete or inaccessible snapshots (including unrelated snapshots and snapshots of servers the viewer has left) show a friendly 404 view | Admin, or current member of the snapshot's guild when the snapshot includes their captured data (enforced by the backend) |
| `*` | Not-found page | Any signed-in user |

While unauthenticated, **every** route renders the login screen (with the
persisted theme switch). The route guards are UX only — the backend enforces
every permission and returns 401/403/404 as appropriate.

### Dashboard details

- **Global filters** (`FiltersBar`): all pages use the full viewport width on desktop with
  token-driven side padding (no max-width container). Local date range (from 00:00:00.000 to
  23:59:59.999 converted to epoch ms), searchable channel multi-select popover
  (default all → `channels` param omitted; subset → comma-separated IDs; empty
  selection cannot be applied), emoji source (`all` / `server` / `external` /
  `unicode`), author scope (`members` default hides bots and webhooks; `all`
  includes them) and reaction kind (`all` / `normal` / `super`, applied to
  reactions everywhere). All filter controls share a 40 px height and align on
  one row at desktop widths (wrapping to 3 / 2 / 1 columns responsively). Active
  filter chips are removable; **RESET FILTERS** restores defaults. Inverted dates
  block tab queries with a notice while the header stays loaded.
- Every tab query key includes the snapshot ID and the derived filter string, so
  search/sort/pagination/date/channel/author/reaction changes refetch with the
  current filters. Filters reset when switching snapshots; the active tab is
  kept in `?tab=` (e.g. `?tab=reactions`).
- **My Stats**: personal tab for the signed-in Discord account queried via
  `GET /snapshots/{id}/me` with the active filters. Hero shows the account
  avatar/name/ID with **RANK #n OF m** and **CAPTURED IN SNAPSHOT** (or **NOT
  CAPTURED IN SNAPSHOT**) badges; eight KPI tiles show my total emotes and
  snapshot share, messages sent and snapshot share, emotes per message, emoji
  occurrences, normal/super reactions, stickers, rank among active members, and
  active UTC days. `MY DAILY ACTIVITY` is an `EvaLineChart` of messages sent and
  total emotes across the full snapshot window, followed by top emojis and top
  channels tables (top channels shows both emote actions and messages sent).
  Viewers with no activity in scope, including admins not
  captured in the scan, get an explanatory notice, zero tiles, a full-window
  flat-zero chart, and empty breakdown hints.
- **Overview**: 8 KPI stat tiles (**Total emotes**, **Messages sent**,
  **Emotes / message**, message emoji, reaction adds, sticker sends, unique
  emoji/stickers and active members), a stacked `EvaAreaChart` timeseries plus a
  companion `EvaLineChart` comparing **Messages sent** with **Total emotes** on
  the same UTC Day/Week/Month buckets, coverage & warnings collapsible, and
  top-5 leaderboards (message emoji, reaction emoji, stickers, members,
  channels) with **VIEW ALL** links that switch tabs. Message counts
  (`messages_sent` / timeseries `messages`) include every scanned message,
  even plain messages with no emote activity, and respect dates, channels and
  author scope while ignoring emoji source and reaction kind filters.
- **Leaderboard tabs**: debounced search, EVA Select sort, EVA Pagination
  (page sizes up to 100 for lists, up to 200 for channels), share as a
  percentage of the filtered scope before search. Every sortable column header
  is a button with a direction indicator (`↕` inactive, `▲`/`▼` active):
  clicking a new column selects it with a sensible default (labels/categories
  ascending, numeric metrics descending) and clicking the active column toggles
  ascending/descending. Header clicks stay in sync with the sort dropdown, which
  offers every sortable column (including Source and Share for emojis/stickers);
  changing sort resets to the first page. Members and Channels also show a
  **Messages sent** column and sorting option; member rows remain limited to
  members with at least one emote action, so reaction-only members show 0
  messages.
- **Detail dialogs**: every data row in Message Emojis, Reactions, Stickers, Members,
  Channels and both Inventory tables has a **DETAILS** button opening an EVA
  Dialog with an identity header, metric grid, UTC daily `EvaLineChart` spanning the
  full snapshot window, and top breakdown tables, all queried with the active filters:
  - Message Emojis / Reactions and Stickers show their existing identity, metrics,
    top users and top channels from `/emojis/detail` and `/stickers/detail`.
  - Members show avatar, bot/webhook tags and user ID, total emotes, messages sent,
    emoji occurrences/messages, normal/super reactions, stickers sent, daily emote
    activity, top emojis (message emoji + reactions) and top channels from
    `/members/detail`.
  - Channels show the channel glyph, kind, thread/parent metadata and ID, total
    emotes, messages sent, emoji occurrences, reactions, stickers, unique members,
    daily emote activity, top users and top emojis from `/channels/detail`.
  - Inventory emoji rows show server-owned identity, USED/UNUSED tag, message uses,
    reaction adds, total uses, distinct messages and unique users, daily inventory
    uses, top users and top channels from `/inventory/emojis/detail`. Inventory
    sticker rows reuse the sticker dialog with `/inventory/stickers/detail`; both
    inventory endpoints ignore the emoji source filter like the inventory tables.
  - The top breakdown tables added for members/channels are top users, top emojis
    (with `EmojiCell`), and top channels using the shared detail table components.
- **Inventory**: server-owned emoji and sticker tables with usage counts,
  `UNUSED` emphasis, a **SHOW UNUSED ONLY** switch and per-row **DETAILS**
  dialogs. Both tables have click-to-sort column headers (name, status, and usage
  columns) sorted locally over the full returned inventory; the initial order
  remains unused-first. Counts respect the active date, channel, author scope and
  reaction kind filters (and the snapshot coverage), and intentionally ignore the
  emoji source filter because every row is server-owned. The switch uses
  app-level CSS to keep its thumb inside the track in all themes and states.
- **Semantics surfaced in the UI**: reactions are bucketed by the reacted-to
  message's date (Discord's REST API exposes no reaction timestamps); analytics
  buckets are UTC days, weeks (Monday start) and months; shares use the filtered
  scope total before search.

## Backend API & auth expectations

The frontend talks to the same-origin backend under `/api` (no environment
variables required; change `API_BASE` in `src/lib/api.ts` if needed).
`pnpm dev` proxies `/api` to `http://127.0.0.1:3000` with `changeOrigin: false`
so the backend sees the browser's `Host` for OAuth/cookies.

- **Authorization visibility**: UI checks are UX only; the backend enforces
  access. Viewers only receive completed snapshots for guilds they are currently
  in (`/api/snapshots` filtered and `/api/guilds` snapshot counts / latest links
  filtered) where their account appears in the snapshot's captured users
  (`scan_users`). Direct access to unrelated, left-guild, incomplete or
  non-member snapshots returns `404`. All mutation controls are admin-only and
  every mutating endpoint is admin + CSRF protected server-side.
- **Session**: HttpOnly `eva_session` cookie; every request uses
  `credentials: "include"`. `GET /api/auth/me` is called on load. A 200 sets the
  user/admin state and the in-memory CSRF token; 401 shows the login screen; any
  other error shows a boot error with retry.
- **Sign in**: the primary button navigates the browser to `/api/auth/login`.
  The backend completes Discord OAuth and redirects to `/` (or
  `/login?error=<code>`). Friendly messages cover `access_denied`,
  `invalid_state`, `oauth_failed`, `missing_scope`, `server_config`.
- **CSRF**: every POST/DELETE sends `x-csrf-token` equal to the `csrf_token`
  from `/api/auth/me` (fetched lazily if a mutation runs before bootstrap).
- **401 handling**: any later 401 from a non-bootstrap request runs the global
  unauthorized handler, drops auth state and returns to the login screen.
- **Logout**: POST `/api/auth/logout` with CSRF; auth state becomes signed out,
  all non-auth queries are cancelled/removed and the login screen is shown.
- **Errors**: responses are normalised to `ApiError(status, code, message)` from
  `{ "error": { "code", "message" } }`, with safe fallbacks for non-JSON/network
  errors. TanStack Query retries network/5xx failures once and never retries
  4xx.
- **Polling**: scan detail polls every 1 s while `queued`/`running`; guild home
  polls `/api/scans` every 3 s while a scan is active (admin only); terminal
  scans invalidate scan/snapshot/guild lists.
- **Asset URLs**: custom emoji use
  `cdn.discordapp.com/emojis/{id}.webp?size=64` (`&animated=true` when
  animated); Unicode renders as text; stickers use
  `media.discordapp.net/stickers/{id}.png|gif?size=80` with a text fallback for
  Lottie/format 3; avatars use the hash URL or the default embed avatar derived
  from `(BigInt(id) >> 22n) % 6n`; guild icons use
  `cdn.discordapp.com/icons/{guildId}/{icon}.webp?size=64`. `AssetImg` shows a
  fallback while loading and after `onError`, so broken/blocked CDN assets never
  leave blank boxes. Snowflakes stay strings end-to-end (only the BigInt
  default-avatar index uses BigInt math).

## Project structure

```text
frontend/
├─ index.html                  # app entry + EVA-UI Google Fonts <link>
├─ components.json             # shadcn config (@eva registry alias)
├─ package.json                # scripts: dev, build, typecheck, preview, test
├─ tsconfig.json               # strict TS, "@/*" -> "./src/*"
├─ vite.config.ts              # react plugin, "@" alias, /api dev proxy
└─ src/
   ├─ main.tsx                 # React 19 createRoot (StrictMode)
   ├─ App.tsx                  # QueryClient + ThemeProvider + EvaShell + AuthProvider + routes
   ├─ App.css                  # all .dea-* app styles on EVA-UI tokens (responsive, 3 themes)
   ├─ index.css                # EVA-UI font variable mapping + body resets
   ├─ lib/
   │  ├─ api.ts                # typed fetch client, ApiError, CSRF, all endpoint functions
   │  ├─ api.test.ts           # unit tests for fetch/CSRF/error/query-string behaviour
   │  ├─ format.ts             # numbers/dates/UTC buckets/assets/filter conversion
   │  ├─ format.test.ts        # unit tests for formatting, dates, filters, URLs
   │  ├─ sort.ts               # column sort state, direction toggles, value comparison
   │  ├─ sort.test.ts          # unit tests for table sort helpers
   │  └─ hooks.ts              # useDebouncedValue
   ├─ theme/ThemeContext.tsx   # EvaTheme state persisted in localStorage["dea-theme"]
   ├─ auth/AuthContext.tsx     # /auth/me bootstrap, CSRF sync, global 401 handler, logout
   ├─ components/
   │  ├─ AppHeader.tsx         # brand link, user chip, ADMIN/READ-ONLY badge, theme switch, logout
   │  ├─ Page.tsx              # AppPage frame (header, main, footer)
   │  ├─ ThemeSwitch.tsx       # EVA SegmentedControl theme switch
   │  ├─ Badges.tsx            # EVA badge wrappers (source, scan/channel status, kind tag)
   │  ├─ AssetImg.tsx          # Discord asset image with loading/error fallback
   │  ├─ UserAvatar.tsx        # UserAvatar + GuildIcon
   │  ├─ EmojiCell.tsx         # emoji visual + name/display/ID (custom CDN or Unicode glyph)
   │  ├─ StickerCell.tsx       # sticker preview (PNG/APNG/GIF or Lottie/fallback) + meta
   │  ├─ EvaSelect.tsx         # @ui-sdk/react Select with EVA classes
   │  ├─ SearchInput.tsx       # EVA-styled search input + clear button
   │  ├─ SortableHeader.tsx    # th button with aria-sort + ↕/▲/▼ indicator
   │  ├─ Pagination.tsx        # prev/next + page-size selector
   │  ├─ States.tsx            # LoadingPanel, ErrorPanel, EmptyState, AccessDeniedView, NotFoundView
   │  └─ evangelion/           # copied EVA-UI source (kept intact; see below)
   └─ pages/
      ├─ LoginPage.tsx
      ├─ GuildsPage.tsx
      ├─ GuildHomePage.tsx
      ├─ ScanConfigPage.tsx
      ├─ ScanProgressPage.tsx
      ├─ NotFoundPage.tsx
      └─ dashboard/
         ├─ DashboardPage.tsx  # summary query, header, snapshot selector, EVA Tabs + TabGate
         ├─ FiltersBar.tsx     # date inputs, channel popover, scope/reaction segments, chips
         ├─ OverviewTab.tsx    # KPIs, stacked area + messages-vs-emotes line charts, coverage, top-5 leaderboards
         ├─ MyStatsTab.tsx     # signed-in viewer's personal stats, rank, shares, activity chart and breakdowns
         ├─ EmojiTabs.tsx      # Message Emojis + Reactions tables and detail dialog
         ├─ StickersTab.tsx    # sticker leaderboard and detail dialog
         ├─ MembersTab.tsx     # member leaderboard, sorting and detail dialog
         ├─ ChannelsTab.tsx    # channel breakdown, sorting and detail dialog
         ├─ InventoryTab.tsx   # server inventory tables, local sorting and detail dialogs
         ├─ shared.tsx         # detail metrics, daily chart, top users/emojis/channels
         └─ tabs.ts            # tab ids + labels
```

## EVA-UI integration

Installed from the official registry with the shadcn CLI:

```sh
pnpm dlx shadcn@latest add https://www.ff.bio/r/eva-all.json -y
```

- `components.json` registers `"@eva": "https://www.ff.bio/r/eva-{name}.json"`,
  so individual items can be re-added later. No Tailwind is installed or needed;
  EVA-UI is plain React 19 + standard CSS. Runtime dependencies from the
  registry: `@ui-sdk/core` / `@ui-sdk/react` `0.1.0-beta.24`,
  `@xyflow/react`, `three` (dev `@types/three`).
- App dependencies added on top: `react-router-dom` (routing) and
  `@tanstack/react-query` (server state); dev: `vitest`.
- **Vite adaptations** (only upstream edits, kept from the foundation):
  `src/components/evangelion/fonts.ts` is the documented Vite version
  (`evaFontVariables = ""`), Google Fonts are linked from `index.html`, and
  `src/index.css` maps `--eva-*` font variables. No other copied EVA-UI files
  were modified. The optional WebGPU post-processing layer (`eva-post`, `.wgsl`
  loader, `EvaPostLayer`) is not installed; `EvaShell` renders without a post
  layer (CSS halation still works in Original, and Modern/Mono carry
  `data-halation`).
- **Theming** (`src/theme/ThemeContext.tsx`, `ThemeSwitch.tsx`): the selected
  `EvaTheme` (`"original" | "modern" | "mono"`) is stored in
  `localStorage["dea-theme"]`, applied via `<EvaShell theme={theme}>`
  (`data-theme="amber" | "modern" | "mono"`, `data-fui` for Modern/Mono) and
  mirrored to `<meta name="theme-color">`. `App.css` drives every custom
  `.dea-*` surface from `--eu-*` tokens with `--fx-*` overrides for Modern/Mono.
- **EVA components used by the app**: `EvaShell`, `EvaAreaChart`,
  `EvaLineChart`, `EvaProgress`, `EvaStatTile`; `@ui-sdk/react` primitives styled
  with EVA classes — `Tabs`, `Dialog`, `AlertDialog`, `Select`, `Popover`,
  `Checkbox`/`CheckboxGroup`, `Switch`, `SegmentedControl`. Charts have no
  emergency flashes or strobing overlays; dialogs and alerts are static.
- **Copied EVA-UI source** (`src/components/evangelion/`): `eva-all` includes
  many additional components (`EvaBarChart`, `EvaStatusPlate`, `EvaMeter`,
  `EvaSyncBlock`, `EvaWaveform`, `EvaEmergency`, `flow.tsx`/`EvaFlow`,
  `topo-map.tsx`/`EvaTopoMap`, `hex-field`, `system-map`, …). They remain
  available and intact under `src/components/evangelion/` for future use.
  `flow.tsx` (`@xyflow/react`) and `topo-map.tsx` (`three`) are optional
  showcase components that the app does not use: their packages are not
  installed, both files are excluded from `tsconfig.json`, and they are not
  bundled. Re-add the packages and remove the `exclude` entries if you want to
  use them.

## Testing & verification

- `pnpm typecheck` — passes.
- `pnpm test` — 37 Vitest tests across `src/lib/format.test.ts`,
  `src/lib/api.test.ts` and `src/lib/sort.test.ts`: number/percent/date
  formatting, local date parsing and validation, filter conversion
  (`toApiFilters`/`filtersKey`/active counts), UTC bucket labels, Discord asset
  URLs (including snowflake default-avatar index), column sort defaults/toggles
  and comparisons, and API fetch behaviour (credentials, query strings including
  `sort_dir` and member/channel/inventory detail URLs plus the `/me` personal-stats URL, CSRF headers and lazy
  token fetch, 204, typed errors, 401 handler, network failures).
- `pnpm build` — passes past the former >500 kB single-chunk warning. Routes are
  code-split with `React.lazy`, and dashboard tabs load on demand, so the entry
  chunk (~390 kB minified / ~125 kB gzip) contains only the app shell, auth,
  login, and shared runtime; scan/dashboard pages and each tab get their own
  chunks. Every build also writes `bundle-analysis/index.html` (rollup-plugin-visualizer
  treemap with gzip/brotli sizes) and `bundle-analysis/stats.json` (raw data);
  CI uploads both as the `frontend-bundle-analysis` artifact.
- **Visual/behavioural verification** was run during development against the
  production build served alongside a temporary, uncommitted mock API server
  and driven with Playwright + headless Microsoft Edge. 58 checks passed,
  covering: login/theme persistence, admin & viewer flows, scan config
  validation / 409 conflict / date conversion / payload, live scan polling to
  completion, cancel/resume/delete with dialogs, snapshot switching, filter
  popover/search/chips/reset, invalid date blocking, all dashboard tabs,
  leaderboard search and detail dialogs, inventory unused toggle, viewer access
  denials and not-found views, logout, login `?error=` handling, 401 on a later
  request, and mobile 390 px layouts (no unclipped page overflow) in Original,
  Modern and Mono themes.

  Not exercised in that pass: the real Rust backend + Discord OAuth round trip
  (mocked with a session cookie), and live Discord CDN images (the fallback
  path was exercised heavily; real CDN URLs are constructed per Discord's
  documented formats).

  Follow-up headless Edge passes against the built app + local backend verified
  message-volume KPIs/charts, Original-theme line-chart X labels, and
  click-to-sort headers on Message Emojis, Reactions, Stickers, Members,
  Channels and both Inventory tables (active `aria-sort`, direction toggles,
  sorted row order, dropdown sync, Modern/Mono styling, 390 px table-wrap
  scrolling without page overflow, and no page/console errors). A later pass
  verified DETAILS dialogs for Members, Channels (including threads), used and
  unused Inventory emoji/stickers (zero metrics and flat-zero full-window charts
  for unused assets, source-independent counts under an emoji source filter), Modern/Mono
  dialog theming, and mobile dialog fit at 390 px. Detail charts were also
  verified to span the full snapshot timeline (including trailing/leading zeros
  and flat-zero charts for unused inventory assets). The My Stats tab was
  verified for a captured guild member (rank/share/KPI tiles, daily messages vs.
  emotes chart spanning the snapshot window, top emojis/channels, source/date
  filter updates and invalid-date gating), an uncaptured admin (notice, zero
  tiles, flat-zero chart, empty breakdowns), Modern/Mono theming, and 390 px
  mobile layout without page overflow or console errors.

## Caveats

- EVA-UI is pinned to registry-declared versions (`@ui-sdk/*` `0.1.0-beta.24`,
  `three` `0.170.0`). Fonts load from Google Fonts at runtime; self-host them
  for offline or stricter-privacy deployments.
- `vite preview` does not proxy `/api`; serve `dist/` behind the backend or a
  reverse proxy that forwards `/api` on the same origin, or use `pnpm dev` with
  the backend on `127.0.0.1:3000`.
- The dashboard is read-only by design; scan mutations are serialised by the
  backend (one active scan at a time) and 409 conflicts are surfaced with a
  link to the active scan when known.
- Inventory counts and setup warnings depend on the bot's Discord permissions
  (View Channel, Read Message History, and access to server emoji/sticker
  lists).
