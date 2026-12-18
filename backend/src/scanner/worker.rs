use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Arc, Mutex as StdMutex};

use chrono::DateTime;
use sqlx::{Sqlite, Transaction};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use crate::db::now_ms;
use crate::discord::DiscordError;
use crate::discord::models::{DiscordMessage, DiscordUser, MessageReaction, StickerItem};
use crate::emoji::{
    EmojiKind, ParsedEmoji, ReactionEmojiInfo, parse_message_emojis, reaction_lookup_segment,
    resolve_reaction_emoji,
};
use crate::state::AppState;

use super::{ScanRecord, snowflake_from_ms};

const PAGE_LIMIT: u8 = 100;
const WARNING_MAX_LEN: usize = 300;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct PendingChannel {
    pub channel_id: String,
    pub name: String,
    pub cursor_before: Option<String>,
}

pub async fn load_pending_channels(
    pool: &sqlx::SqlitePool,
    scan_id: &str,
) -> anyhow::Result<Vec<PendingChannel>> {
    let channels = sqlx::query_as::<_, PendingChannel>(
        "SELECT channel_id, name, cursor_before FROM scan_channels WHERE scan_id = ? AND status = 'pending' ORDER BY position, channel_id",
    )
    .bind(scan_id)
    .fetch_all(pool)
    .await?;
    Ok(channels)
}

pub async fn run_workers(
    state: Arc<AppState>,
    scan: Arc<ScanRecord>,
    token: CancellationToken,
    pending: Vec<PendingChannel>,
) -> anyhow::Result<()> {
    if pending.is_empty() || token.is_cancelled() {
        return Ok(());
    }

    let queue = Arc::new(StdMutex::new(VecDeque::from(pending)));
    let worker_count = state
        .config
        .scan_concurrency
        .clamp(1, 8)
        .min(queue.lock().map(|q| q.len()).unwrap_or(1))
        .max(1);

    let mut set = JoinSet::new();
    for _ in 0..worker_count {
        let state = state.clone();
        let scan = scan.clone();
        let token = token.clone();
        let queue = queue.clone();
        set.spawn(async move { worker_loop(state, scan, token, queue).await });
    }

    while let Some(joined) = set.join_next().await {
        match joined {
            Ok(Ok(())) => {}
            Ok(Err(err)) => {
                set.abort_all();
                return Err(err);
            }
            Err(err) if err.is_cancelled() => {}
            Err(err) => {
                set.abort_all();
                return Err(anyhow::anyhow!("scan worker task failed: {err}"));
            }
        }
    }
    Ok(())
}

async fn worker_loop(
    state: Arc<AppState>,
    scan: Arc<ScanRecord>,
    token: CancellationToken,
    queue: Arc<StdMutex<VecDeque<PendingChannel>>>,
) -> anyhow::Result<()> {
    loop {
        if token.is_cancelled() {
            return Ok(());
        }
        let next = {
            let mut guard = queue.lock().unwrap_or_else(|p| p.into_inner());
            guard.pop_front()
        };
        let Some(channel) = next else {
            return Ok(());
        };
        process_channel(&state, &scan, &token, &channel).await?;
    }
}

fn parse_timestamp_ms(raw: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|dt| dt.timestamp_millis())
}

fn truncate_text(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max).collect();
        out.push('…');
        out
    }
}

#[derive(Debug, Clone)]
struct FactWarning {
    code: &'static str,
    message: String,
}

#[derive(Debug, Clone)]
struct StickerOccurrence {
    sticker_id: String,
    name: String,
    format_type: i64,
    occurrences: i64,
}

#[derive(Debug, Clone)]
struct ReactionData {
    info: ReactionEmojiInfo,
    total_count: i64,
    normal_count: i64,
    burst_count: i64,
    reactors_complete: bool,
    reactors: Vec<(DiscordUser, u8)>,
}

struct MessageFacts {
    message_id: String,
    author: DiscordUser,
    author_is_bot: bool,
    author_is_webhook: bool,
    message_ts: i64,
    emojis: Vec<ParsedEmoji>,
    stickers: Vec<StickerOccurrence>,
    reactions: Vec<ReactionData>,
    warnings: Vec<FactWarning>,
}

async fn process_channel(
    state: &AppState,
    scan: &ScanRecord,
    token: &CancellationToken,
    channel: &PendingChannel,
) -> anyhow::Result<()> {
    mark_channel_running(state, scan, channel).await?;

    let initial_before = snowflake_from_ms(scan.effective_end_ms().saturating_add(1));
    let mut cursor: Option<String> = channel.cursor_before.clone();
    let mut reached_date_from = false;

    loop {
        if token.is_cancelled() {
            return Ok(());
        }
        let before_for_fetch = cursor.clone().or_else(|| Some(initial_before.clone()));
        let page = match state
            .discord
            .get_channel_messages(&channel.channel_id, before_for_fetch.as_deref(), PAGE_LIMIT)
            .await
        {
            Ok(page) => page,
            Err(err) => {
                return handle_channel_fetch_error(state, scan, channel, err).await;
            }
        };
        if page.is_empty() {
            break;
        }
        let page_len = page.len();

        for message in page {
            if token.is_cancelled() {
                return Ok(());
            }

            let Some(ts) = parse_timestamp_ms(&message.timestamp) else {
                advance_cursor(state, scan, &channel.channel_id, &message.id).await?;
                cursor = Some(message.id.clone());
                continue;
            };

            if ts > scan.cutoff_at || scan.date_to.map(|d| ts > d).unwrap_or(false) {
                advance_cursor(state, scan, &channel.channel_id, &message.id).await?;
                cursor = Some(message.id.clone());
                continue;
            }

            if let Some(date_from) = scan.date_from
                && ts < date_from
            {
                reached_date_from = true;
                break;
            }

            let message_id = message.id.clone();
            let facts = collect_message_facts(state, scan, channel, message, ts).await?;
            persist_message(state, scan, &channel.channel_id, &facts).await?;
            cursor = Some(message_id);
        }

        if reached_date_from || page_len < PAGE_LIMIT as usize {
            break;
        }
        if cursor.is_none() {
            break;
        }
    }

    finalize_channel_done(state, scan, channel, cursor).await
}

async fn collect_message_facts(
    state: &AppState,
    scan: &ScanRecord,
    channel: &PendingChannel,
    message: DiscordMessage,
    message_ts: i64,
) -> anyhow::Result<MessageFacts> {
    let parsed_emojis = parse_message_emojis(&message.content);

    let sticker_items: Vec<StickerItem> = if !message.sticker_items.is_empty() {
        message.sticker_items.clone()
    } else {
        message
            .stickers
            .iter()
            .map(|s| StickerItem {
                id: s.id.clone(),
                name: s.name.clone(),
                format_type: s.format_type,
            })
            .collect()
    };
    let mut sticker_map: BTreeMap<String, StickerOccurrence> = BTreeMap::new();
    for item in sticker_items {
        if item.id.is_empty() {
            continue;
        }
        let entry = sticker_map
            .entry(item.id.clone())
            .or_insert_with(|| StickerOccurrence {
                sticker_id: item.id.clone(),
                name: if item.name.trim().is_empty() {
                    format!("sticker-{}", item.id)
                } else {
                    item.name.clone()
                },
                format_type: item.format_type.unwrap_or(1),
                occurrences: 0,
            });
        entry.occurrences += 1;
    }

    let mut warnings: Vec<FactWarning> = Vec::new();
    let mut reactions: Vec<ReactionData> = Vec::new();
    for reaction in message.reactions.clone().unwrap_or_default() {
        if let Some(data) =
            collect_reaction(state, channel, &message.id, &reaction, &mut warnings).await?
        {
            reactions.push(data);
        }
    }

    let author = message.author.clone();
    let author_is_bot = author.bot.unwrap_or(false);
    let author_is_webhook = message.webhook_id.is_some();

    let _ = scan;
    Ok(MessageFacts {
        message_id: message.id,
        author,
        author_is_bot,
        author_is_webhook,
        message_ts,
        emojis: parsed_emojis,
        stickers: sticker_map.into_values().collect(),
        reactions,
        warnings,
    })
}

async fn fetch_all_reaction_users(
    state: &AppState,
    channel_id: &str,
    message_id: &str,
    emoji_encoded: &str,
    reaction_type: u8,
) -> Result<Vec<DiscordUser>, DiscordError> {
    let mut users: Vec<DiscordUser> = Vec::new();
    let mut after: Option<String> = None;
    loop {
        let page = state
            .discord
            .get_reaction_users(
                channel_id,
                message_id,
                emoji_encoded,
                reaction_type,
                after.as_deref(),
                PAGE_LIMIT,
            )
            .await?;
        let page_len = page.len();
        let last_id = page.last().map(|u| u.id.clone());
        users.extend(page);
        if page_len < PAGE_LIMIT as usize {
            break;
        }
        match last_id {
            Some(id) if after.as_deref() != Some(id.as_str()) => after = Some(id),
            _ => break,
        }
    }
    Ok(users)
}

async fn collect_reaction(
    state: &AppState,
    channel: &PendingChannel,
    message_id: &str,
    reaction: &MessageReaction,
    warnings: &mut Vec<FactWarning>,
) -> anyhow::Result<Option<ReactionData>> {
    let Some(info) = resolve_reaction_emoji(&reaction.emoji) else {
        warnings.push(FactWarning {
            code: "reaction_emoji_unresolved",
            message: format!(
                "A reaction in #{} could not be identified and was skipped.",
                channel.name
            ),
        });
        return Ok(None);
    };

    let segment = reaction_lookup_segment(&reaction.emoji);
    let details = reaction.count_details.clone();
    let need_normal = details.as_ref().map(|d| d.normal > 0).unwrap_or(true);
    let need_burst = details.as_ref().map(|d| d.burst > 0).unwrap_or(false);

    let mut reactors: HashMap<(String, u8), DiscordUser> = HashMap::new();
    let mut reactors_complete = true;
    let mut fetched_normal = 0i64;
    let mut fetched_burst = 0i64;

    match segment.as_deref() {
        None => {
            reactors_complete = false;
            warnings.push(FactWarning {
                code: "reaction_reactors_unavailable",
                message: format!(
                    "Reactors for a reaction in #{} could not be listed because the emoji no longer resolves; totals were kept.",
                    channel.name
                ),
            });
        }
        Some(segment) => {
            for (reaction_type, needed) in [(0u8, need_normal), (1u8, need_burst)] {
                if !needed {
                    continue;
                }
                match fetch_all_reaction_users(
                    state,
                    &channel.channel_id,
                    message_id,
                    segment,
                    reaction_type,
                )
                .await
                {
                    Ok(users) => {
                        if reaction_type == 0 {
                            fetched_normal = users.len() as i64;
                        } else {
                            fetched_burst = users.len() as i64;
                        }
                        for user in users {
                            reactors.insert((user.id.clone(), reaction_type), user);
                        }
                    }
                    Err(err) if err.is_unauthorized() => {
                        return Err(anyhow::anyhow!(
                            "Discord authentication failed while scanning"
                        ));
                    }
                    Err(err) => {
                        reactors_complete = false;
                        warnings.push(FactWarning {
                            code: "reaction_fetch_incomplete",
                            message: truncate_text(
                                &format!(
                                    "Some reactors could not be fetched in #{}: {}",
                                    channel.name,
                                    err.summary()
                                ),
                                WARNING_MAX_LEN,
                            ),
                        });
                    }
                }
            }
        }
    }

    let normal_count = details.as_ref().map(|d| d.normal).unwrap_or(fetched_normal);
    let burst_count = details.as_ref().map(|d| d.burst).unwrap_or(fetched_burst);

    let reactors: Vec<(DiscordUser, u8)> = reactors
        .into_iter()
        .map(|((_, reaction_type), user)| (user, reaction_type))
        .collect();

    Ok(Some(ReactionData {
        info,
        total_count: reaction.count,
        normal_count,
        burst_count,
        reactors_complete,
        reactors,
    }))
}

async fn mark_channel_running(
    state: &AppState,
    scan: &ScanRecord,
    channel: &PendingChannel,
) -> anyhow::Result<()> {
    let _lock = state.scan_write_lock.lock().await;
    let now = now_ms();
    sqlx::query(
        "UPDATE scan_channels SET status = 'running', started_at = COALESCE(started_at, ?), finished_at = NULL, error = NULL, skip_reason = NULL WHERE scan_id = ? AND channel_id = ?",
    )
    .bind(now)
    .bind(&scan.id)
    .bind(&channel.channel_id)
    .execute(&state.db)
    .await?;
    Ok(())
}

async fn advance_cursor(
    state: &AppState,
    scan: &ScanRecord,
    channel_id: &str,
    message_id: &str,
) -> anyhow::Result<()> {
    let _lock = state.scan_write_lock.lock().await;
    let now = now_ms();
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "UPDATE scan_channels SET cursor_before = ?, started_at = COALESCE(started_at, ?), messages_scanned = messages_scanned + 1 WHERE scan_id = ? AND channel_id = ?",
    )
    .bind(message_id)
    .bind(now)
    .bind(&scan.id)
    .bind(channel_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE scans SET messages_scanned = messages_scanned + 1 WHERE id = ?")
        .bind(&scan.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

async fn upsert_user_tx(
    tx: &mut Transaction<'_, Sqlite>,
    scan_id: &str,
    user: &DiscordUser,
    is_bot: bool,
    is_webhook: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO scan_users (scan_id, user_id, username, global_name, avatar, is_bot, is_webhook)
        VALUES (?, ?, ?, ?, ?, ?, ?)
        ON CONFLICT(scan_id, user_id) DO UPDATE SET
            username = excluded.username,
            global_name = excluded.global_name,
            avatar = excluded.avatar,
            is_bot = excluded.is_bot,
            is_webhook = excluded.is_webhook
        "#,
    )
    .bind(scan_id)
    .bind(&user.id)
    .bind(&user.username)
    .bind(&user.global_name)
    .bind(&user.avatar)
    .bind(is_bot)
    .bind(is_webhook)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn insert_discovered_emoji_tx(
    tx: &mut Transaction<'_, Sqlite>,
    scan_id: &str,
    emoji_key: &str,
    kind: EmojiKind,
    custom_id: Option<&str>,
    name: Option<&str>,
    display: &str,
    animated: bool,
) -> Result<(), sqlx::Error> {
    let source = match kind {
        EmojiKind::Custom => "external",
        EmojiKind::Unicode => "unicode",
    };
    sqlx::query(
        r#"
        INSERT OR IGNORE INTO scan_emojis
            (scan_id, emoji_key, kind, custom_emoji_id, name, display, animated, source, in_guild, available)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, 0, NULL)
        "#,
    )
    .bind(scan_id)
    .bind(emoji_key)
    .bind(kind.as_str())
    .bind(custom_id)
    .bind(name)
    .bind(display)
    .bind(animated)
    .bind(source)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn persist_message(
    state: &AppState,
    scan: &ScanRecord,
    channel_id: &str,
    facts: &MessageFacts,
) -> anyhow::Result<()> {
    let _lock = state.scan_write_lock.lock().await;
    let now = now_ms();
    let mut tx = state.db.begin().await?;

    upsert_user_tx(
        &mut tx,
        &scan.id,
        &facts.author,
        facts.author_is_bot,
        facts.author_is_webhook,
    )
    .await?;

    // Record the message itself (not just emote facts) so dashboards can chart total
    // message volume alongside emote activity. Plain messages with no emoji, stickers,
    // or reactions still produce one row here.
    sqlx::query(
        r#"
        INSERT OR IGNORE INTO scan_messages
            (scan_id, message_id, channel_id, author_id, author_is_bot, author_is_webhook, message_ts)
        VALUES (?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&scan.id)
    .bind(&facts.message_id)
    .bind(channel_id)
    .bind(&facts.author.id)
    .bind(facts.author_is_bot)
    .bind(facts.author_is_webhook)
    .bind(facts.message_ts)
    .execute(&mut *tx)
    .await?;

    let mut inserted_emoji_occurrences: i64 = 0;
    for emoji in &facts.emojis {
        insert_discovered_emoji_tx(
            &mut tx,
            &scan.id,
            &emoji.key,
            emoji.kind,
            emoji.custom_emoji_id.as_deref(),
            emoji.name.as_deref(),
            &emoji.display,
            emoji.animated,
        )
        .await?;
        let result = sqlx::query(
            r#"
            INSERT OR IGNORE INTO message_emoji_usage
                (scan_id, message_id, channel_id, author_id, author_is_bot, author_is_webhook, message_ts, emoji_key, occurrences)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&scan.id)
        .bind(&facts.message_id)
        .bind(channel_id)
        .bind(&facts.author.id)
        .bind(facts.author_is_bot)
        .bind(facts.author_is_webhook)
        .bind(facts.message_ts)
        .bind(&emoji.key)
        .bind(emoji.occurrences)
        .execute(&mut *tx)
        .await?;
        if result.rows_affected() > 0 {
            inserted_emoji_occurrences += emoji.occurrences;
        }
    }

    let mut inserted_stickers: i64 = 0;
    for sticker in &facts.stickers {
        sqlx::query(
            r#"
            INSERT OR IGNORE INTO scan_stickers
                (scan_id, sticker_id, name, format_type, source, in_guild, description, available)
            VALUES (?, ?, ?, ?, 'other', 0, NULL, NULL)
            "#,
        )
        .bind(&scan.id)
        .bind(&sticker.sticker_id)
        .bind(&sticker.name)
        .bind(sticker.format_type)
        .execute(&mut *tx)
        .await?;
        let result = sqlx::query(
            r#"
            INSERT OR IGNORE INTO sticker_usage
                (scan_id, message_id, channel_id, author_id, author_is_bot, author_is_webhook, message_ts, sticker_id, occurrences)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&scan.id)
        .bind(&facts.message_id)
        .bind(channel_id)
        .bind(&facts.author.id)
        .bind(facts.author_is_bot)
        .bind(facts.author_is_webhook)
        .bind(facts.message_ts)
        .bind(&sticker.sticker_id)
        .bind(sticker.occurrences)
        .execute(&mut *tx)
        .await?;
        if result.rows_affected() > 0 {
            inserted_stickers += sticker.occurrences;
        }
    }

    let mut inserted_reaction_adds: i64 = 0;
    for reaction in &facts.reactions {
        insert_discovered_emoji_tx(
            &mut tx,
            &scan.id,
            &reaction.info.key,
            reaction.info.kind,
            reaction.info.custom_emoji_id.as_deref(),
            reaction.info.name.as_deref(),
            &reaction.info.display,
            reaction.info.animated,
        )
        .await?;

        sqlx::query(
            r#"
            INSERT OR IGNORE INTO reaction_usage
                (scan_id, message_id, channel_id, message_author_id, message_ts, emoji_key,
                 total_count, normal_count, burst_count, reactors_complete)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&scan.id)
        .bind(&facts.message_id)
        .bind(channel_id)
        .bind(&facts.author.id)
        .bind(facts.message_ts)
        .bind(&reaction.info.key)
        .bind(reaction.total_count)
        .bind(reaction.normal_count)
        .bind(reaction.burst_count)
        .bind(reaction.reactors_complete)
        .execute(&mut *tx)
        .await?;

        for (reactor, reaction_type) in &reaction.reactors {
            let reactor_is_bot = reactor.bot.unwrap_or(false);
            upsert_user_tx(&mut tx, &scan.id, reactor, reactor_is_bot, false).await?;
            let inserted = sqlx::query(
                r#"
                INSERT OR IGNORE INTO reaction_reactors
                    (scan_id, message_id, channel_id, reactor_id, reactor_is_bot, reactor_is_webhook,
                     message_ts, emoji_key, reaction_type)
                VALUES (?, ?, ?, ?, ?, 0, ?, ?, ?)
                "#,
            )
            .bind(&scan.id)
            .bind(&facts.message_id)
            .bind(channel_id)
            .bind(&reactor.id)
            .bind(reactor_is_bot)
            .bind(facts.message_ts)
            .bind(&reaction.info.key)
            .bind(*reaction_type as i64)
            .execute(&mut *tx)
            .await?;
            if inserted.rows_affected() > 0 {
                inserted_reaction_adds += 1;
            }
        }
    }

    for warning in &facts.warnings {
        sqlx::query(
            "INSERT INTO scan_warnings (scan_id, channel_id, code, message, created_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&scan.id)
        .bind(channel_id)
        .bind(warning.code)
        .bind(truncate_text(&warning.message, WARNING_MAX_LEN))
        .bind(now)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query(
        "UPDATE scan_channels SET cursor_before = ?, started_at = COALESCE(started_at, ?), messages_scanned = messages_scanned + 1, messages_included = messages_included + 1 WHERE scan_id = ? AND channel_id = ?",
    )
    .bind(&facts.message_id)
    .bind(now)
    .bind(&scan.id)
    .bind(channel_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        UPDATE scans SET
            messages_scanned = messages_scanned + 1,
            messages_included = messages_included + 1,
            emoji_occurrences = emoji_occurrences + ?,
            reaction_adds = reaction_adds + ?,
            stickers_sent = stickers_sent + ?
        WHERE id = ?
        "#,
    )
    .bind(inserted_emoji_occurrences)
    .bind(inserted_reaction_adds)
    .bind(inserted_stickers)
    .bind(&scan.id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

async fn handle_channel_fetch_error(
    state: &AppState,
    scan: &ScanRecord,
    channel: &PendingChannel,
    err: DiscordError,
) -> anyhow::Result<()> {
    if err.is_unauthorized() {
        anyhow::bail!("Discord authentication failed while reading channel history");
    }
    if err.is_forbidden() {
        return finalize_channel_skipped(
            state,
            scan,
            channel,
            "missing_access",
            format!(
                "Channel #{} was skipped: the bot needs View Channel and Read Message History there.",
                channel.name
            ),
        )
        .await;
    }
    if err.is_not_found() {
        return finalize_channel_skipped(
            state,
            scan,
            channel,
            "not_found",
            format!(
                "Channel #{} no longer exists or is not accessible to the bot.",
                channel.name
            ),
        )
        .await;
    }
    if err.is_bad_request() {
        return finalize_channel_skipped(
            state,
            scan,
            channel,
            "unsupported_channel",
            format!(
                "Channel #{} does not support message history retrieval.",
                channel.name
            ),
        )
        .await;
    }
    finalize_channel_failed(state, scan, channel, &err.summary()).await
}

async fn finalize_channel_done(
    state: &AppState,
    scan: &ScanRecord,
    channel: &PendingChannel,
    cursor: Option<String>,
) -> anyhow::Result<()> {
    let _lock = state.scan_write_lock.lock().await;
    let now = now_ms();
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "UPDATE scan_channels SET status = 'done', cursor_before = ?, finished_at = ?, skip_reason = NULL, error = NULL, started_at = COALESCE(started_at, ?) WHERE scan_id = ? AND channel_id = ?",
    )
    .bind(&cursor)
    .bind(now)
    .bind(now)
    .bind(&scan.id)
    .bind(&channel.channel_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE scans SET channels_done = channels_done + 1 WHERE id = ?")
        .bind(&scan.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

async fn finalize_channel_skipped(
    state: &AppState,
    scan: &ScanRecord,
    channel: &PendingChannel,
    reason: &str,
    warning: String,
) -> anyhow::Result<()> {
    let _lock = state.scan_write_lock.lock().await;
    let now = now_ms();
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "UPDATE scan_channels SET status = 'skipped', skip_reason = ?, error = NULL, finished_at = ?, started_at = COALESCE(started_at, ?) WHERE scan_id = ? AND channel_id = ?",
    )
    .bind(reason)
    .bind(now)
    .bind(now)
    .bind(&scan.id)
    .bind(&channel.channel_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE scans SET channels_skipped = channels_skipped + 1 WHERE id = ?")
        .bind(&scan.id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO scan_warnings (scan_id, channel_id, code, message, created_at) VALUES (?, ?, 'channel_skipped', ?, ?)",
    )
    .bind(&scan.id)
    .bind(&channel.channel_id)
    .bind(truncate_text(&warning, WARNING_MAX_LEN))
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

async fn finalize_channel_failed(
    state: &AppState,
    scan: &ScanRecord,
    channel: &PendingChannel,
    error: &str,
) -> anyhow::Result<()> {
    let _lock = state.scan_write_lock.lock().await;
    let now = now_ms();
    let message = truncate_text(
        &format!("Channel #{} failed: {error}", channel.name),
        WARNING_MAX_LEN,
    );
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "UPDATE scan_channels SET status = 'failed', skip_reason = NULL, error = ?, finished_at = ?, started_at = COALESCE(started_at, ?) WHERE scan_id = ? AND channel_id = ?",
    )
    .bind(truncate_text(error, WARNING_MAX_LEN))
    .bind(now)
    .bind(now)
    .bind(&scan.id)
    .bind(&channel.channel_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE scans SET channels_failed = channels_failed + 1 WHERE id = ?")
        .bind(&scan.id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO scan_warnings (scan_id, channel_id, code, message, created_at) VALUES (?, ?, 'channel_failed', ?, ?)",
    )
    .bind(&scan.id)
    .bind(&channel.channel_id)
    .bind(&message)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}
