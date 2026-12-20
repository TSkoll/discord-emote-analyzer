# Discord Emote Analyzer

A historical snapshot analyzer for **emoji, reaction, and sticker usage** in a Discord server.

- **Backend:** Rust — Axum, Tokio, reqwest, SQLite (sqlx). Discord OAuth2 login, allowlisted scan admins, read-only guild-member viewers, a rate-limited Discord REST scanner with resumable progress, and a typed analytics API.
- **Frontend:** React 19 + Vite + TypeScript, built with [Evangelion UI (EVA-UI)](https://www.ff.bio/ui/evangelion) — a copy-in shadcn registry of accessible control-room components.
- **Snapshots only:** a scan produces an immutable snapshot; there is no live bot or Gateway connection.

See [`docs/API.md`](docs/API.md) for the full HTTP API contract and metric semantics.

## Features

- **Full attribution:** counts emoji in message content (custom, animated, external, and Unicode), reactions with **every reactor** (normal and super reactions), and stickers.
- **Server-wide scope:** scans all accessible message-bearing channels — text, announcement, forum/media threads, active threads, archived public threads, and voice/stage text chat where the bot has access — with optional channel selection, date range, and thread toggle.
- **Live progress:** admins watch per-channel progress, warnings, and counters while a scan runs; active scans can be cancelled and interrupted/cancelled scans resumed from per-channel cursors.
- **Dashboard:** overview KPIs (including **Total emotes**, **Messages sent** and **Emotes / message**) and time series, with message volume charted against emote activity for context; a personal **My Stats** tab for the signed-in account (captured/zero state, totals, shares, rank, active days, daily messages vs. emotes, top emojis and top channels with messages sent); message emoji and reaction leaderboards, sticker and member leaderboards, channel breakdown, per-entity detail dialogs for emoji, reactions, stickers, members, channels and server inventory assets (identity, metrics, UTC daily chart, top breakdowns), unused server emoji/sticker inventory, and filters for dates, channels, emoji source (server/external/Unicode), members vs. everyone, and normal vs. super reactions. Dashboard tables support click-to-sort column headers in ascending or descending order, synced with the sort selector.
- **Access control:** Discord OAuth2 sign-in. Only operator-allowlisted Discord user IDs can start/cancel/resume/delete scans or modify any resource. Other authenticated users get read-only access only to completed snapshots of servers they are **currently** in that also contain captured data related to them (their own included messages or reactions); unrelated snapshots and snapshots from servers they have left are hidden and return `404`.
- **Privacy by design:** message text is parsed in memory and never stored. Only IDs, timestamps, emoji/sticker keys, counts, reactor IDs and display metadata are persisted.
- **Resilient scanning:** Discord rate-limit headers and 429/5xx responses are handled with backoff, per-bucket pacing, bounded channel concurrency, and atomic per-message checkpoints.

## Prerequisites

- Rust (edition 2024; tested with `rustc`/`cargo` 1.100) and a C compiler for bundled SQLite (MSVC toolchain on Windows).
- Node.js 20+ and `pnpm` (tested with Node 26 / pnpm 12).
- A Discord application with a bot user that you can add to the target server.

## Discord setup

1. Create an application at the [Discord Developer Portal](https://discord.com/developers/applications).
2. **Bot:**
   - Copy the bot token to `DISCORD_BOT_TOKEN`.
   - Enable the **Message Content Intent** under *Privileged Gateway Intents*. Discord requires this intent before it returns message `content` through its APIs. Smaller apps can toggle it directly; larger apps must apply for access. Reactions and stickers still work without it, but message emoji usage will be empty.
3. **OAuth2:**
   - Copy the Client ID and Client Secret to `DISCORD_CLIENT_ID` and `DISCORD_CLIENT_SECRET`.
   - Add an exact redirect URI:
     - Development (Vite proxy): `http://localhost:5173/api/auth/callback`
     - Production: `https://your-domain.example/api/auth/callback`
   - The app requests only the `identify` and `guilds` scopes. It never receives email or message access through the user token.
4. **Invite the bot** with the `bot` scope and only the permissions it needs:
   - `View Channels` + `Read Message History` → permission integer `66560`:
     `https://discord.com/oauth2/authorize?client_id=YOUR_CLIENT_ID&scope=bot&permissions=66560`
   - The bot does **not** need Administrator, message sending, or reaction permissions.
   - Voice/stage text chat additionally requires `Connect`; channels the bot cannot read are skipped and reported in the scan's coverage warnings.
5. **Choose scan admins:** enable Developer Mode in Discord, copy the Discord user IDs of the people who may run scans, and put them in `ADMIN_USER_IDS` (comma-separated). This is the only source of admin access — server owner or Discord Administrator roles do not grant admin access unless the user ID is allowlisted.

## Configuration

Copy `.env.example` to `.env` in the repository root and fill it in.

| Variable | Required | Description |
|---|---|---|
| `DISCORD_BOT_TOKEN` | For scanning | Bot token used only server-side for scanning and guild metadata. |
| `DISCORD_CLIENT_ID` | For login | OAuth2 client ID (same application as the bot). |
| `DISCORD_CLIENT_SECRET` | For login | OAuth2 client secret, kept server-side. |
| `TOKEN_ENCRYPTION_KEY` | For login | Base64-encoded 32-byte key for AES-256-GCM encryption of Discord OAuth tokens at rest. Generate with `openssl rand -base64 32` or PowerShell: `[Convert]::ToBase64String((1..32 \| ForEach-Object { Get-Random -Maximum 256 }))`. Rotating this key invalidates stored OAuth tokens; users sign in again. |
| `ADMIN_USER_IDS` | For scanning | Comma-separated Discord user IDs allowed to manage scans. Changes require a backend restart. Empty means no one can scan. |
| `APP_BASE_URL` | Yes | Public origin where the app is served. Used as the default OAuth redirect base and for the `Origin` check on CSRF-protected requests. Dev: `http://localhost:5173`; production: `https://your-domain.example`. |
| `DISCORD_REDIRECT_URI` | No | Overrides the redirect URI. Defaults to `{APP_BASE_URL}/api/auth/callback`. Must match the Developer Portal exactly. |
| `COOKIE_SECURE` | No | `true`/`false`. Defaults to `true` when `APP_BASE_URL` is HTTPS, otherwise `false`. Set `true` in production. |
| `BIND_ADDR` | No | Defaults to `127.0.0.1:3000`. |
| `DATABASE_URL` | No | Defaults to `sqlite://data/analyzer.sqlite3`. |
| `FRONTEND_DIR` | No | Defaults to `frontend/dist`. The backend serves the built SPA from this directory. |
| `SESSION_TTL_SECS` | No | Defaults to 7 days. |
| `MEMBERSHIP_REFRESH_SECS` | No | How long non-admin guild membership data is cached before re-checking Discord. Defaults to 300 seconds. |
| `SCAN_CONCURRENCY` | No | Channel worker count during a scan, 1–8. Defaults to 2. |
| `DISCORD_API_BASE`, `DISCORD_OAUTH_*_URL` | No | Overrides used for tests or proxies; leave unset in normal use. |

## Running locally (development)

From the repository root:

```powershell
# Terminal 1 — backend API on http://127.0.0.1:3000
cargo run --manifest-path backend/Cargo.toml

# Terminal 2 — React + Vite dev server on http://localhost:5173
cd frontend
pnpm install
pnpm dev
```

Open `http://localhost:5173`. The Vite dev server proxies `/api` (including the OAuth callback) to the backend. Make sure `APP_BASE_URL=http://localhost:5173` and the registered redirect URI is `http://localhost:5173/api/auth/callback`.

Sign in with Discord using an allowlisted user ID to create and run scans. Other current members of scanned servers can sign in and view completed snapshots read-only when the snapshot includes their captured messages or reactions.

## Running with Docker

A multi-stage [`Dockerfile`](Dockerfile) builds the React frontend and Rust backend and produces a small runtime image that serves the SPA and `/api` on port `3000`.

```powershell
# 1. Use Docker-appropriate values in .env, at minimum:
#    APP_BASE_URL=http://localhost:3000
#    DISCORD_REDIRECT_URI=http://localhost:3000/api/auth/callback
#    (register that exact redirect URI in the Discord Developer Portal)
#    plus DISCORD_CLIENT_ID/SECRET, TOKEN_ENCRYPTION_KEY, ADMIN_USER_IDS, DISCORD_BOT_TOKEN.

# 2. Build and run with a persistent data volume
docker build -t discord-emote-analyzer .
docker run -d --name emote-analyzer --env-file .env -p 3000:3000 `
  -v emote-analyzer-data:/app/data discord-emote-analyzer
```

Or use the included [`docker-compose.yml`](docker-compose.yml):

```powershell
docker compose up -d --build
docker compose logs -f
```

Open `http://localhost:3000`. For a public deployment, set `APP_BASE_URL` to your HTTPS origin (for example `https://emotes.example.com`) and register `https://emotes.example.com/api/auth/callback`; the app derives the redirect URI and `COOKIE_SECURE` from `APP_BASE_URL`, and CSRF `Origin` checks require the browser's origin to match it.

Notes:

- The image runs as non-root user `app` (UID/GID `10001`). A named volume mounted at `/app/data` is initialized with the correct ownership automatically. If you bind-mount a host directory instead, make it writable by UID `10001` (for example `chown -R 10001:10001 ./data` on Linux).
- `/app/data` holds the SQLite database (`analyzer.sqlite3`); mount it to keep snapshots and sessions across container replacements.
- The image exposes port `3000`, has a `HEALTHCHECK` against `/api/health`, and does not bake in `.env` or secrets. Pass configuration at runtime with `--env-file .env` or Compose.
- `APP_BASE_URL` must be the browser-facing origin, not `http://0.0.0.0:3000` and not the Vite dev origin `http://localhost:5173`.

## GitHub Actions

Two workflows live in [`.github/workflows`](.github/workflows):

- **CI** (`ci.yml`) runs on pushes to `main`, pull requests and manual dispatch:
  - Backend: `cargo build --locked --all-targets`, `cargo test --locked --all-targets`, `cargo fmt --all --check`, and `cargo clippy --locked --all-targets -- -D warnings` in `backend/` (with cargo caching).
  - Frontend: `pnpm install --frozen-lockfile`, `pnpm typecheck`, `pnpm test`, and `pnpm build` in `frontend/` on Node 24 with pnpm 12.21.0. The build emits a bundle analysis (interactive treemap `index.html` + raw `stats.json` under `frontend/bundle-analysis/`), uploaded as the `frontend-bundle-analysis` workflow artifact.
- **Release** (`release.yml`) runs on pushes to `main` and manual dispatch. It builds the root `Dockerfile` and pushes a `linux/amd64` image to Docker Hub tagged `latest` and the backend `Cargo.toml` version (for example `1.0.0`), using GitHub Actions build cache.

To enable the release workflow, configure the repository:

- Actions variable `DOCKERHUB_REPOSITORY` — Docker Hub namespace/owner (for example `your-user`).
- Actions secrets `DOCKERHUB_USERNAME` and `DOCKERHUB_TOKEN` — Docker Hub credentials with push access.

The published image name is `${DOCKERHUB_REPOSITORY}/discord-emote-analyzer`.

## Production build

```powershell
cd frontend
pnpm install --frozen-lockfile
pnpm build
cd ..
cargo build --release --manifest-path backend/Cargo.toml
```

Set at least:

```dotenv
APP_BASE_URL=https://your-domain.example
DISCORD_REDIRECT_URI=https://your-domain.example/api/auth/callback
COOKIE_SECURE=true
BIND_ADDR=127.0.0.1:3000
ADMIN_USER_IDS=...
```

Run `backend/target/release/emote-analyzer(.exe)` from the repository root (so `frontend/dist`, `.env`, and `data/` resolve as expected) behind an HTTPS reverse proxy (Caddy, nginx, etc.). The backend serves both the SPA and `/api` on the same origin.

Deployment notes:

- Serve over **HTTPS** when other users access the app. Keep `COOKIE_SECURE=true`. Discord requires exact redirect URI matches.
- Run **one backend instance** against the SQLite database. Active scan state is held in-process; SQLite provides durable snapshots and sessions.
- Back up the `data/` directory and `TOKEN_ENCRYPTION_KEY` together if you want to preserve sessions across restarts.
- EVA-UI fonts currently load from Google Fonts via `frontend/index.html`; self-host the font files there if you need offline use or a stricter CSP.

## How scans work

1. An allowlisted admin chooses a guild, optional channels, optional dates, and whether to include threads. Starting a scan fixes a **cutoff timestamp**; newer messages are ignored.
2. Discovery lists accessible channels, guild emoji/sticker inventory, active threads, and archived public threads under selected parent channels. Forum/media channels contribute their threads.
3. Channel workers page backwards through history (`limit=100`) and, for each included message, parse content emoji, sticker items, and reactions. For every reaction, all reactor pages are fetched for normal reactions (`type=0`) and, when present, super reactions (`type=1`).
4. Each message is committed atomically: facts, discovered users/emoji, channel cursor, and live scan counters. Cancelled or interrupted scans resume from the last committed message. Only one scan runs at a time.
5. When finished, the scan status becomes `completed` and its data is available as a read-only snapshot. Skipped channels (missing access/history, deleted channels) and partial reaction fetches are recorded as warnings and shown in coverage.

### Metric semantics

- **Message emojis:** occurrences in message `content` only. Custom emoji (`<:name:id>`, `<a:name:id>`) and Unicode emoji are counted; custom markup in code spans/blocks and escaped markup is ignored. Embeds, components, polls, and forwarded-message snapshots are excluded.
- **Unicode normalization:** variation selectors (`U+FE0F`) are ignored for identity so `❤` and `❤️` count as the same emoji. Skin-tone modifiers, ZWJ sequences, flags and keycaps remain part of the emoji (for example, `👍🏽` is distinct from `👍`).
- **Reactions:** every reactor is attributed. `reaction_kind=all|normal|super` filters the reactor facts; normal and super reactions are stored separately and totals are derived from fetched reactors. Aggregate Discord reaction counts are stored alongside for reference.
- **Reaction timing:** Discord's REST API does not expose when a reaction was added. All reaction statistics are bucketed by the **reacted-to message's timestamp**. The dashboard notes this.
- **Messages:** every included message is recorded in `scan_messages` (IDs, channel, author, timestamp — never content), including plain messages with no emote activity. This drives the `Messages sent` KPI, `Emotes / message`, the `Messages vs Emotes` line chart, and the `Messages sent` columns and sorting in the Members and Channels tables. Message counts respect date range, channel selection, and author scope, but ignore emoji source and reaction kind filters so they always provide traffic context.
- **Stickers:** every sticker item on included messages. Server stickers are distinguished from other/standard stickers when present in the guild inventory.
- **People:** messages and reactions by bots and webhooks are collected and flagged. The dashboard defaults to human members only; switch `author_scope=all` (the "Include bots & webhooks" filter) to include them.
- **Time buckets:** daily, weekly (Monday start), and monthly summary timeseries are grouped in UTC and zero-filled between the first and last non-empty bucket. Detail dialog charts span the full snapshot window (configured `date_from` or earliest captured message through `min(date_to, cutoff_at)`), with zero values on inactive days and for unused assets.
- **Snapshots are current-state at scan time:** edits are visible in their current form, deleted messages/reactions are absent, and reactions added while a scan runs may be included. There is no retroactive recovery of deleted content.

## Access control and security

- **Sessions:** opaque random session tokens stored hashed in SQLite; cookies are `HttpOnly`, `SameSite=Lax`, `Secure` in HTTPS deployments. Session expiry defaults to 7 days.
- **OAuth hardening:** Authorization Code + PKCE (S256), single-use server-side `state` bound to a short-lived HttpOnly browser cookie, `iss` check (`https://discord.com`), required `identify` + `guilds` scopes, server-side confidential-client token exchange. Discord access/refresh tokens are encrypted at rest with AES-256-GCM and never returned to the browser.
- **CSRF:** all mutating endpoints require an admin session and a per-session `x-csrf-token` (self-logout requires the token and session only); `Origin` is validated when present and `Referer` origin when `Origin` is absent. API responses send `Cache-Control: no-store`; no permissive CORS is configured.
- **Authorization:** enforced server-side on every route. `ADMIN_USER_IDS` is the sole source of admin status, and every resource-mutating endpoint or scan route requires it. Snapshot endpoints require either admin status or both current verified guild membership and a `scan_users` entry proving the snapshot contains data related to the viewer; snapshot lists, guild snapshot counts and latest-snapshot links are filtered the same way. Incomplete, non-member, left-guild, and unrelated snapshots all return `404`. Membership is refreshed from Discord (default every 5 minutes and on token refresh); if tokens are revoked or the user leaves, access ends.
- **Logout:** revokes the Discord token, deletes the session, and clears the cookie.
- **Rate limiting/abuse:** single active scan per backend instance; conservative Discord bucket pacing and retry limits; warnings are length-capped. OAuth errors are logged without tokens or verifier values.

## Testing

```powershell
# Rust unit tests + integration tests (mock Discord API and OAuth server)
cargo test --manifest-path backend/Cargo.toml

# Frontend typecheck, unit tests, and production build
cd frontend
pnpm install
pnpm typecheck
pnpm test
pnpm build
```

Backend integration tests cover OAuth state/PKCE/issuer/scope validation, the browser-bound OAuth state cookie, CSRF/Origin/Referer enforcement, API no-store headers, admin-allowlist behavior, viewer read-only denials for every mutation, snapshot visibility limited to current guilds with captured viewer data (including guild counts and hidden/unrelated snapshots), membership and token refresh, logout/revocation, full scan pipelines (custom/Unicode/external emoji, reactions with normal/super reactors, stickers, threads, inventory), message-volume tracking for plain and active messages, member/channel/inventory detail endpoints, the personal `/me` stats endpoint (captured viewer, filtered viewer, and not-captured admin), scope/date filters, emoji source filtering, ascending/descending leaderboard sorting and validation, rate-limit recovery, skipped channels/warnings, concurrent-scan conflicts, cancel/resume idempotency, deletion, interrupted-scan recovery, SPA fallback behavior, and analytics aggregations. Frontend Vitest tests cover formatting, filter/query conversion, asset URLs, and the typed API client (CSRF headers, error envelopes, 401 handling, query building).

## Project layout

```text
backend/
  migrations/                SQLite migrations: 0001_init.sql, 0002_scan_messages.sql
  data/emoji-test.txt        Unicode 18.0 emoji-test data (bundled at compile time)
  src/
    auth/                    OAuth client, PKCE/crypto, sessions, CSRF, AuthUser extractor
    discord/                 typed Discord models, rate-limited REST client
    emoji/                   Unicode data lookup + custom/Unicode parser + reaction keys
    scanner/                 discovery, channel workers, reactor attribution, checkpoints
    analytics/               summary, timeseries, leaderboards, details, inventory queries
    api/                     Axum routes: auth, guilds, scans, snapshots
  tests/                     integration tests with mock Discord/OAuth server
frontend/
  src/components/evangelion/ copied EVA-UI registry source (MIT)
  src/                       React app (routes, auth, dashboard, API client)
docs/API.md                  HTTP API reference
```

## Limitations

- **Historical snapshots only:** no live Gateway tracking; rerun a scan for fresh data.
- **Discord API visibility:** channels the bot cannot view are omitted by Discord itself; messages in DMs or servers without the bot cannot be scanned. Missing message history permissions yield skipped channels with warnings, not failures.
- **Deleted/edited data:** deleted messages and removed reactions cannot be recovered; edits show their current content. Snapshots captured before the `scan_messages` migration have no per-message volume data and show zero message context.
- **Reaction timestamps:** unavailable via REST; bucketed by reacted-to message date.
- **Archived private threads** are not enumerated (active private threads the bot can see are included).
- **Embeds, components, polls, and forwards** are excluded from emoji detection.
- **Single-process design:** one backend instance with SQLite; no horizontal scaling or background scheduler.
- **Fonts** load from Google Fonts by default.

## Licenses and credits

- [Evangelion UI (EVA-UI)](https://www.ff.bio/ui/evangelion) — MIT License; component source copied into `frontend/src/components/evangelion/`.
- Unicode emoji data (`backend/data/emoji-test.txt`) — © Unicode, Inc., used under the [Unicode Terms of Use](https://www.unicode.org/terms_of_use.html).
- Built with Rust, Axum, SQLx, reqwest, React, Vite, and TanStack Query.
