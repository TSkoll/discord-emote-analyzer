use std::collections::{BTreeMap, HashMap};

use serde::Serialize;
use sqlx::{QueryBuilder, Sqlite, SqlitePool};

use crate::error::AppError;
use crate::models::UserProfile;
use crate::scanner::ScanRecord;

use super::leaderboards::{
    CountPoint, DetailChannelRow, DetailUserRow, EmojiMetaDto, MemberUser, fallback_emoji_parts,
    snapshot_day_bounds, zero_fill_days,
};
use super::{
    AnalyticsFilter, ChannelMetaRow, DAY_MS, EmojiMetaRow, FactTable, UserMetaRow,
    load_channel_meta, load_emoji_meta, load_user_meta, push_filters,
};

const TOP_USERS_LIMIT: usize = 10;
const TOP_CHANNELS_LIMIT: usize = 25;
const TOP_EMOJIS_LIMIT: usize = 10;

#[derive(Debug, Clone, Serialize)]
pub struct DetailEmojiRow {
    pub emoji: EmojiMetaDto,
    pub count: i64,
}

#[derive(Debug, Clone, Copy)]
enum DetailScope<'a> {
    Member(&'a str),
    Channel(&'a str),
}

fn push_scope_predicate(
    qb: &mut QueryBuilder<'_, Sqlite>,
    alias: &str,
    scope: DetailScope<'_>,
    member_column: &str,
    channel_column: &str,
) {
    match scope {
        DetailScope::Member(id) => {
            qb.push(format!(" AND {alias}.{member_column} = "))
                .push_bind(id.to_string());
        }
        DetailScope::Channel(id) => {
            qb.push(format!(" AND {alias}.{channel_column} = "))
                .push_bind(id.to_string());
        }
    }
}

async fn load_channel_meta_map(
    pool: &SqlitePool,
    scan_id: &str,
) -> Result<HashMap<String, ChannelMetaRow>, sqlx::Error> {
    Ok(load_channel_meta(pool, scan_id)
        .await?
        .into_iter()
        .map(|c| (c.channel_id.clone(), c))
        .collect())
}

fn emoji_meta_for(meta_map: &HashMap<String, EmojiMetaRow>, key: &str) -> EmojiMetaDto {
    match meta_map.get(key) {
        Some(m) => EmojiMetaDto::from(m),
        None => {
            let (kind, custom_emoji_id, name, display, animated, source) =
                fallback_emoji_parts(key);
            EmojiMetaDto {
                emoji_key: key.to_string(),
                kind,
                custom_emoji_id,
                name,
                display,
                animated,
                source,
                in_guild: false,
                available: None,
            }
        }
    }
}

fn emoji_label(meta_map: &HashMap<String, EmojiMetaRow>, key: &str) -> String {
    match meta_map.get(key) {
        Some(m) => m
            .name
            .clone()
            .unwrap_or_else(|| m.display.clone())
            .to_lowercase(),
        None => key.to_lowercase(),
    }
}

fn detail_emoji_rows(
    counts: HashMap<String, i64>,
    meta_map: &HashMap<String, EmojiMetaRow>,
    limit: usize,
) -> Vec<DetailEmojiRow> {
    let mut rows: Vec<(String, i64)> = counts.into_iter().collect();
    rows.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| emoji_label(meta_map, &a.0).cmp(&emoji_label(meta_map, &b.0)))
            .then_with(|| a.0.cmp(&b.0))
    });
    rows.into_iter()
        .take(limit)
        .map(|(key, count)| DetailEmojiRow {
            emoji: emoji_meta_for(meta_map, &key),
            count,
        })
        .collect()
}

fn detail_user_rows(
    counts: HashMap<String, i64>,
    users: &HashMap<String, UserMetaRow>,
    limit: usize,
) -> Vec<DetailUserRow> {
    let mut rows: Vec<(String, i64)> = counts.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    rows.into_iter()
        .take(limit)
        .map(|(uid, count)| DetailUserRow::from_meta(users.get(&uid), &uid, count))
        .collect()
}

fn detail_channel_rows(
    counts: HashMap<String, i64>,
    channels: &HashMap<String, ChannelMetaRow>,
    limit: usize,
) -> Vec<DetailChannelRow> {
    let mut rows: Vec<(String, i64)> = counts.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    rows.into_iter()
        .take(limit)
        .map(|(channel_id, count)| DetailChannelRow {
            name: channels
                .get(&channel_id)
                .map(|c| c.name.clone())
                .unwrap_or_else(|| format!("channel-{channel_id}")),
            channel_id,
            count,
        })
        .collect()
}

/// Combined emote totals per emoji key for one member or channel: message emoji occurrences
/// plus reaction adds. Stickers are not emojis and stay in their own metric.
async fn combined_totals_by_emoji(
    pool: &SqlitePool,
    f: &AnalyticsFilter,
    scope: DetailScope<'_>,
) -> Result<HashMap<String, i64>, sqlx::Error> {
    let mut totals: HashMap<String, i64> = HashMap::new();

    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT m.emoji_key, COALESCE(SUM(m.occurrences), 0) FROM message_emoji_usage m WHERE m.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "m", FactTable::MessageEmoji);
    push_scope_predicate(&mut qb, "m", scope, "author_id", "channel_id");
    qb.push(" GROUP BY m.emoji_key");
    for (key, count) in qb.build_query_as::<(String, i64)>().fetch_all(pool).await? {
        *totals.entry(key).or_insert(0) += count;
    }

    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT r.emoji_key, COUNT(*) FROM reaction_reactors r WHERE r.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "r", FactTable::Reaction);
    push_scope_predicate(&mut qb, "r", scope, "reactor_id", "channel_id");
    qb.push(" GROUP BY r.emoji_key");
    for (key, count) in qb.build_query_as::<(String, i64)>().fetch_all(pool).await? {
        *totals.entry(key).or_insert(0) += count;
    }

    Ok(totals)
}

/// Included messages sent per channel by one member, using the message-volume filter rules
/// (ignores emoji source and reaction kind; respects dates, channels and author scope).
async fn member_message_totals_by_channel(
    pool: &SqlitePool,
    f: &AnalyticsFilter,
    user_id: &str,
) -> Result<HashMap<String, i64>, sqlx::Error> {
    let message_filter = f.for_messages();
    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT msg.channel_id, COUNT(*) FROM scan_messages msg WHERE msg.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, &message_filter, "msg", FactTable::MessageEmoji);
    qb.push(" AND msg.author_id = ").push_bind(user_id);
    qb.push(" GROUP BY msg.channel_id");
    Ok(qb
        .build_query_as::<(String, i64)>()
        .fetch_all(pool)
        .await?
        .into_iter()
        .collect())
}

/// Combined emote totals per channel for one member.
async fn combined_channel_totals_for_member(
    pool: &SqlitePool,
    f: &AnalyticsFilter,
    user_id: &str,
) -> Result<HashMap<String, i64>, sqlx::Error> {
    let mut totals: HashMap<String, i64> = HashMap::new();

    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT m.channel_id, COALESCE(SUM(m.occurrences), 0) FROM message_emoji_usage m WHERE m.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "m", FactTable::MessageEmoji);
    qb.push(" AND m.author_id = ").push_bind(user_id);
    qb.push(" GROUP BY m.channel_id");
    for (channel_id, count) in qb.build_query_as::<(String, i64)>().fetch_all(pool).await? {
        *totals.entry(channel_id).or_insert(0) += count;
    }

    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT r.channel_id, COUNT(*) FROM reaction_reactors r WHERE r.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "r", FactTable::Reaction);
    qb.push(" AND r.reactor_id = ").push_bind(user_id);
    qb.push(" GROUP BY r.channel_id");
    for (channel_id, count) in qb.build_query_as::<(String, i64)>().fetch_all(pool).await? {
        *totals.entry(channel_id).or_insert(0) += count;
    }

    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT s.channel_id, COALESCE(SUM(s.occurrences), 0) FROM sticker_usage s WHERE s.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "s", FactTable::Sticker);
    qb.push(" AND s.author_id = ").push_bind(user_id);
    qb.push(" GROUP BY s.channel_id");
    for (channel_id, count) in qb.build_query_as::<(String, i64)>().fetch_all(pool).await? {
        *totals.entry(channel_id).or_insert(0) += count;
    }

    Ok(totals)
}

/// Combined emote totals per user for one channel.
async fn combined_user_totals_for_channel(
    pool: &SqlitePool,
    f: &AnalyticsFilter,
    channel_id: &str,
) -> Result<HashMap<String, i64>, sqlx::Error> {
    let mut totals: HashMap<String, i64> = HashMap::new();

    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT m.author_id, COALESCE(SUM(m.occurrences), 0) FROM message_emoji_usage m WHERE m.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "m", FactTable::MessageEmoji);
    qb.push(" AND m.channel_id = ").push_bind(channel_id);
    qb.push(" GROUP BY m.author_id");
    for (uid, count) in qb.build_query_as::<(String, i64)>().fetch_all(pool).await? {
        *totals.entry(uid).or_insert(0) += count;
    }

    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT r.reactor_id, COUNT(*) FROM reaction_reactors r WHERE r.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "r", FactTable::Reaction);
    qb.push(" AND r.channel_id = ").push_bind(channel_id);
    qb.push(" GROUP BY r.reactor_id");
    for (uid, count) in qb.build_query_as::<(String, i64)>().fetch_all(pool).await? {
        *totals.entry(uid).or_insert(0) += count;
    }

    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT s.author_id, COALESCE(SUM(s.occurrences), 0) FROM sticker_usage s WHERE s.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "s", FactTable::Sticker);
    qb.push(" AND s.channel_id = ").push_bind(channel_id);
    qb.push(" GROUP BY s.author_id");
    for (uid, count) in qb.build_query_as::<(String, i64)>().fetch_all(pool).await? {
        *totals.entry(uid).or_insert(0) += count;
    }

    Ok(totals)
}

/// Daily total emote actions (message emoji + reactions + stickers) for one member or channel,
/// grouped by UTC day. Callers zero-fill across the full snapshot window.
async fn combined_daily_actions(
    pool: &SqlitePool,
    f: &AnalyticsFilter,
    scope: DetailScope<'_>,
) -> Result<Vec<(i64, i64)>, sqlx::Error> {
    let mut daily: BTreeMap<i64, i64> = BTreeMap::new();

    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT CAST(m.message_ts / 86400000 AS INTEGER) * 86400000 AS bucket, COALESCE(SUM(m.occurrences), 0) FROM message_emoji_usage m WHERE m.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "m", FactTable::MessageEmoji);
    push_scope_predicate(&mut qb, "m", scope, "author_id", "channel_id");
    qb.push(" GROUP BY bucket ORDER BY bucket");
    for (bucket, count) in qb.build_query_as::<(i64, i64)>().fetch_all(pool).await? {
        *daily.entry(bucket).or_insert(0) += count;
    }

    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT CAST(r.message_ts / 86400000 AS INTEGER) * 86400000 AS bucket, COUNT(*) FROM reaction_reactors r WHERE r.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "r", FactTable::Reaction);
    push_scope_predicate(&mut qb, "r", scope, "reactor_id", "channel_id");
    qb.push(" GROUP BY bucket ORDER BY bucket");
    for (bucket, count) in qb.build_query_as::<(i64, i64)>().fetch_all(pool).await? {
        *daily.entry(bucket).or_insert(0) += count;
    }

    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT CAST(s.message_ts / 86400000 AS INTEGER) * 86400000 AS bucket, COALESCE(SUM(s.occurrences), 0) FROM sticker_usage s WHERE s.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "s", FactTable::Sticker);
    push_scope_predicate(&mut qb, "s", scope, "author_id", "channel_id");
    qb.push(" GROUP BY bucket ORDER BY bucket");
    for (bucket, count) in qb.build_query_as::<(i64, i64)>().fetch_all(pool).await? {
        *daily.entry(bucket).or_insert(0) += count;
    }

    Ok(daily.into_iter().collect())
}

// ---------------------------------------------------------------------------
// Member detail
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct MemberDetailResponse {
    pub member: MemberUser,
    pub messages_sent: i64,
    pub emoji_occurrences: i64,
    pub emoji_messages: i64,
    pub reaction_adds: i64,
    pub normal_reactions: i64,
    pub super_reactions: i64,
    pub sticker_sends: i64,
    pub total_actions: i64,
    pub timeseries: Vec<CountPoint>,
    pub top_emojis: Vec<DetailEmojiRow>,
    pub channels: Vec<DetailChannelRow>,
}

struct MemberStats {
    messages_sent: i64,
    emoji_occurrences: i64,
    emoji_messages: i64,
    reaction_adds: i64,
    normal_reactions: i64,
    super_reactions: i64,
    sticker_sends: i64,
}

impl MemberStats {
    fn total_actions(&self) -> i64 {
        self.emoji_occurrences + self.reaction_adds + self.sticker_sends
    }
}

async fn compute_member_stats(
    pool: &SqlitePool,
    f: &AnalyticsFilter,
    user_id: &str,
) -> Result<MemberStats, sqlx::Error> {
    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT COALESCE(SUM(m.occurrences), 0), COUNT(DISTINCT m.message_id) FROM message_emoji_usage m WHERE m.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "m", FactTable::MessageEmoji);
    qb.push(" AND m.author_id = ").push_bind(user_id);
    let (emoji_occurrences, emoji_messages): (i64, i64) =
        qb.build_query_as().fetch_one(pool).await?;

    let mut qb = QueryBuilder::<Sqlite>::new(
        r#"
        SELECT COUNT(*),
               COALESCE(SUM(CASE WHEN r.reaction_type = 0 THEN 1 ELSE 0 END), 0),
               COALESCE(SUM(CASE WHEN r.reaction_type = 1 THEN 1 ELSE 0 END), 0)
        FROM reaction_reactors r WHERE r.scan_id = 
        "#,
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "r", FactTable::Reaction);
    qb.push(" AND r.reactor_id = ").push_bind(user_id);
    let (reaction_adds, normal_reactions, super_reactions): (i64, i64, i64) =
        qb.build_query_as().fetch_one(pool).await?;

    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT COALESCE(SUM(s.occurrences), 0) FROM sticker_usage s WHERE s.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "s", FactTable::Sticker);
    qb.push(" AND s.author_id = ").push_bind(user_id);
    let sticker_sends: i64 = qb.build_query_scalar().fetch_one(pool).await?;

    // Message count stays context-only: it ignores emoji source and reaction kind filters.
    let message_filter = f.for_messages();
    let mut qb =
        QueryBuilder::<Sqlite>::new("SELECT COUNT(*) FROM scan_messages msg WHERE msg.scan_id = ");
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, &message_filter, "msg", FactTable::MessageEmoji);
    qb.push(" AND msg.author_id = ").push_bind(user_id);
    let messages_sent: i64 = qb.build_query_scalar().fetch_one(pool).await?;

    Ok(MemberStats {
        messages_sent,
        emoji_occurrences,
        emoji_messages,
        reaction_adds,
        normal_reactions,
        super_reactions,
        sticker_sends,
    })
}

pub async fn member_detail(
    pool: &SqlitePool,
    scan: &ScanRecord,
    f: &AnalyticsFilter,
    user_id: &str,
) -> Result<MemberDetailResponse, AppError> {
    let users = load_user_meta(pool, &scan.id).await?;
    let Some(meta) = users.get(user_id) else {
        return Err(AppError::NotFound(
            "Member not found in this snapshot.".to_string(),
        ));
    };
    let member = MemberUser {
        id: meta.user_id.clone(),
        username: meta.username.clone(),
        global_name: meta.global_name.clone(),
        avatar: meta.avatar.clone(),
        is_bot: meta.is_bot,
        is_webhook: meta.is_webhook,
    };
    let emoji_meta = load_emoji_meta(pool, &scan.id).await?;
    let channel_meta = load_channel_meta_map(pool, &scan.id).await?;
    let day_bounds = snapshot_day_bounds(pool, scan).await?;
    let stats = compute_member_stats(pool, f, user_id).await?;

    let emoji_counts = combined_totals_by_emoji(pool, f, DetailScope::Member(user_id)).await?;
    let top_emojis = detail_emoji_rows(emoji_counts, &emoji_meta, TOP_EMOJIS_LIMIT);
    let channel_counts = combined_channel_totals_for_member(pool, f, user_id).await?;
    let channels = detail_channel_rows(channel_counts, &channel_meta, TOP_CHANNELS_LIMIT);
    let daily = combined_daily_actions(pool, f, DetailScope::Member(user_id)).await?;
    let timeseries = zero_fill_days(daily, day_bounds);

    Ok(MemberDetailResponse {
        member,
        messages_sent: stats.messages_sent,
        emoji_occurrences: stats.emoji_occurrences,
        emoji_messages: stats.emoji_messages,
        reaction_adds: stats.reaction_adds,
        normal_reactions: stats.normal_reactions,
        super_reactions: stats.super_reactions,
        sticker_sends: stats.sticker_sends,
        total_actions: stats.total_actions(),
        timeseries,
        top_emojis,
        channels,
    })
}

// ---------------------------------------------------------------------------
// Personal ("my stats") view for the signed-in viewer
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct MyActivityPoint {
    pub bucket_start: i64,
    pub messages: i64,
    pub message_emoji: i64,
    pub reaction: i64,
    pub sticker: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MyStatsChannelRow {
    pub channel_id: String,
    pub name: String,
    /// Combined emote actions by the viewer in this channel (message emoji + reactions + stickers).
    pub count: i64,
    /// Included messages sent by the viewer in this channel (date/channel scope; ignores
    /// emoji source and reaction kind filters, matching the overall messages-sent KPI).
    pub messages_sent: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MyStatsResponse {
    pub member: MemberUser,
    /// True when the signed-in account appears in this snapshot's captured users.
    pub in_snapshot: bool,
    pub total_actions: i64,
    pub messages_sent: i64,
    pub emoji_occurrences: i64,
    pub emoji_messages: i64,
    pub reaction_adds: i64,
    pub normal_reactions: i64,
    pub super_reactions: i64,
    pub sticker_sends: i64,
    /// Competition rank by total emotes among active members in the active filter scope
    /// (None when the viewer has no emote actions in scope).
    pub rank: Option<i64>,
    pub ranked_members: i64,
    /// UTC days with at least one of the viewer's messages or emote actions in scope.
    pub active_days: i64,
    /// Daily timeline spanning the full snapshot window (same bounds as detail charts).
    pub timeseries: Vec<MyActivityPoint>,
    pub top_emojis: Vec<DetailEmojiRow>,
    pub channels: Vec<MyStatsChannelRow>,
}

/// Total emote actions per member in the active filter scope, used for viewer ranking.
async fn member_totals_in_scope(
    pool: &SqlitePool,
    f: &AnalyticsFilter,
) -> Result<Vec<(String, i64)>, sqlx::Error> {
    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT uid, SUM(cnt) AS total FROM (SELECT m.author_id AS uid, m.occurrences AS cnt FROM message_emoji_usage m WHERE m.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "m", FactTable::MessageEmoji);
    qb.push(" UNION ALL SELECT s.author_id AS uid, s.occurrences AS cnt FROM sticker_usage s WHERE s.scan_id = ")
        .push_bind(&f.scan_id);
    push_filters(&mut qb, f, "s", FactTable::Sticker);
    qb.push(" UNION ALL SELECT r.reactor_id AS uid, 1 AS cnt FROM reaction_reactors r WHERE r.scan_id = ")
        .push_bind(&f.scan_id);
    push_filters(&mut qb, f, "r", FactTable::Reaction);
    qb.push(") AS per_user GROUP BY uid");
    qb.build_query_as::<(String, i64)>().fetch_all(pool).await
}

/// Viewer daily messages + emote facts, zero-filled across the full snapshot window.
async fn viewer_daily_activity(
    pool: &SqlitePool,
    f: &AnalyticsFilter,
    user_id: &str,
    bounds: Option<(i64, i64)>,
) -> Result<Vec<MyActivityPoint>, sqlx::Error> {
    let mut daily: BTreeMap<i64, (i64, i64, i64, i64)> = BTreeMap::new();

    let message_filter = f.for_messages();
    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT CAST(msg.message_ts / 86400000 AS INTEGER) * 86400000 AS bucket, COUNT(*) FROM scan_messages msg WHERE msg.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, &message_filter, "msg", FactTable::MessageEmoji);
    qb.push(" AND msg.author_id = ")
        .push_bind(user_id)
        .push(" GROUP BY bucket ORDER BY bucket");
    for (bucket, count) in qb.build_query_as::<(i64, i64)>().fetch_all(pool).await? {
        daily.entry(bucket).or_default().0 += count;
    }

    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT CAST(m.message_ts / 86400000 AS INTEGER) * 86400000 AS bucket, COALESCE(SUM(m.occurrences), 0) FROM message_emoji_usage m WHERE m.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "m", FactTable::MessageEmoji);
    qb.push(" AND m.author_id = ")
        .push_bind(user_id)
        .push(" GROUP BY bucket ORDER BY bucket");
    for (bucket, count) in qb.build_query_as::<(i64, i64)>().fetch_all(pool).await? {
        daily.entry(bucket).or_default().1 += count;
    }

    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT CAST(r.message_ts / 86400000 AS INTEGER) * 86400000 AS bucket, COUNT(*) FROM reaction_reactors r WHERE r.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "r", FactTable::Reaction);
    qb.push(" AND r.reactor_id = ")
        .push_bind(user_id)
        .push(" GROUP BY bucket ORDER BY bucket");
    for (bucket, count) in qb.build_query_as::<(i64, i64)>().fetch_all(pool).await? {
        daily.entry(bucket).or_default().2 += count;
    }

    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT CAST(s.message_ts / 86400000 AS INTEGER) * 86400000 AS bucket, COALESCE(SUM(s.occurrences), 0) FROM sticker_usage s WHERE s.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "s", FactTable::Sticker);
    qb.push(" AND s.author_id = ")
        .push_bind(user_id)
        .push(" GROUP BY bucket ORDER BY bucket");
    for (bucket, count) in qb.build_query_as::<(i64, i64)>().fetch_all(pool).await? {
        daily.entry(bucket).or_default().3 += count;
    }

    let (first, last) = match bounds {
        Some((first, last)) => {
            let first = first.div_euclid(DAY_MS) * DAY_MS;
            let last = last.div_euclid(DAY_MS) * DAY_MS;
            let first = daily.keys().next().map(|&d| d.min(first)).unwrap_or(first);
            let last = daily
                .keys()
                .next_back()
                .map(|&d| d.max(last))
                .unwrap_or(last);
            (first, last.max(first))
        }
        None => {
            let Some(first) = daily.keys().next().copied() else {
                return Ok(Vec::new());
            };
            let last = daily.keys().next_back().copied().unwrap_or(first);
            (first, last)
        }
    };

    let mut out = Vec::new();
    let mut day = first;
    let mut guard = 0usize;
    while day <= last && guard < 20_000 {
        let (messages, message_emoji, reaction, sticker) =
            daily.get(&day).copied().unwrap_or_default();
        out.push(MyActivityPoint {
            bucket_start: day,
            messages,
            message_emoji,
            reaction,
            sticker,
        });
        day += DAY_MS;
        guard += 1;
    }
    Ok(out)
}

pub async fn my_stats(
    pool: &SqlitePool,
    scan: &ScanRecord,
    f: &AnalyticsFilter,
    user: &UserProfile,
) -> Result<MyStatsResponse, AppError> {
    let users = load_user_meta(pool, &scan.id).await?;
    let in_snapshot = users.contains_key(&user.id);
    let member = match users.get(&user.id) {
        Some(meta) => MemberUser {
            id: meta.user_id.clone(),
            username: meta.username.clone(),
            global_name: meta.global_name.clone(),
            avatar: meta.avatar.clone(),
            is_bot: meta.is_bot,
            is_webhook: meta.is_webhook,
        },
        None => MemberUser {
            id: user.id.clone(),
            username: user.username.clone(),
            global_name: user.global_name.clone(),
            avatar: user.avatar.clone(),
            is_bot: false,
            is_webhook: false,
        },
    };
    let emoji_meta = load_emoji_meta(pool, &scan.id).await?;
    let channel_meta = load_channel_meta_map(pool, &scan.id).await?;
    let day_bounds = snapshot_day_bounds(pool, scan).await?;

    let stats = compute_member_stats(pool, f, &user.id).await?;
    let total_actions = stats.total_actions();

    let member_totals = member_totals_in_scope(pool, f).await?;
    let ranked_members = member_totals.len() as i64;
    let rank = if total_actions > 0 {
        Some(
            1 + member_totals
                .iter()
                .filter(|(_, total)| *total > total_actions)
                .count() as i64,
        )
    } else {
        None
    };

    let timeseries = viewer_daily_activity(pool, f, &user.id, day_bounds).await?;
    let active_days = timeseries
        .iter()
        .filter(|p| p.messages > 0 || p.message_emoji + p.reaction + p.sticker > 0)
        .count() as i64;

    let emoji_counts = combined_totals_by_emoji(pool, f, DetailScope::Member(&user.id)).await?;
    let top_emojis = detail_emoji_rows(emoji_counts, &emoji_meta, TOP_EMOJIS_LIMIT);
    let channel_counts = combined_channel_totals_for_member(pool, f, &user.id).await?;
    let channel_messages = member_message_totals_by_channel(pool, f, &user.id).await?;
    let mut channel_rows: Vec<(String, i64)> = channel_counts.into_iter().collect();
    channel_rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let channels: Vec<MyStatsChannelRow> = channel_rows
        .into_iter()
        .take(TOP_CHANNELS_LIMIT)
        .map(|(channel_id, count)| MyStatsChannelRow {
            name: channel_meta
                .get(&channel_id)
                .map(|c| c.name.clone())
                .unwrap_or_else(|| format!("channel-{channel_id}")),
            messages_sent: channel_messages.get(&channel_id).copied().unwrap_or(0),
            channel_id,
            count,
        })
        .collect();

    Ok(MyStatsResponse {
        member,
        in_snapshot,
        total_actions,
        messages_sent: stats.messages_sent,
        emoji_occurrences: stats.emoji_occurrences,
        emoji_messages: stats.emoji_messages,
        reaction_adds: stats.reaction_adds,
        normal_reactions: stats.normal_reactions,
        super_reactions: stats.super_reactions,
        sticker_sends: stats.sticker_sends,
        rank,
        ranked_members,
        active_days,
        timeseries,
        top_emojis,
        channels,
    })
}

// ---------------------------------------------------------------------------
// Channel detail
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct ChannelMetaDto {
    pub channel_id: String,
    pub name: String,
    pub kind: String,
    pub parent_id: Option<String>,
    pub parent_name: Option<String>,
    pub is_thread: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChannelDetailResponse {
    pub channel: ChannelMetaDto,
    pub messages_sent: i64,
    pub emoji_occurrences: i64,
    pub reaction_adds: i64,
    pub sticker_sends: i64,
    pub total_actions: i64,
    pub unique_members: i64,
    pub timeseries: Vec<CountPoint>,
    pub top_users: Vec<DetailUserRow>,
    pub top_emojis: Vec<DetailEmojiRow>,
}

pub async fn channel_detail(
    pool: &SqlitePool,
    scan: &ScanRecord,
    f: &AnalyticsFilter,
    channel_id: &str,
) -> Result<ChannelDetailResponse, AppError> {
    let channel_meta = load_channel_meta_map(pool, &scan.id).await?;
    let Some(meta) = channel_meta.get(channel_id) else {
        return Err(AppError::NotFound(
            "Channel not found in this snapshot.".to_string(),
        ));
    };
    if meta.status != "done" {
        return Err(AppError::NotFound(
            "Channel not found in this snapshot.".to_string(),
        ));
    }
    let channel = ChannelMetaDto {
        channel_id: meta.channel_id.clone(),
        name: meta.name.clone(),
        kind: meta.kind.clone(),
        parent_id: meta.parent_id.clone(),
        parent_name: meta.parent_name.clone(),
        is_thread: meta.is_thread,
    };
    let users = load_user_meta(pool, &scan.id).await?;
    let emoji_meta = load_emoji_meta(pool, &scan.id).await?;
    let day_bounds = snapshot_day_bounds(pool, scan).await?;

    let message_filter = f.for_messages();
    let mut qb =
        QueryBuilder::<Sqlite>::new("SELECT COUNT(*) FROM scan_messages msg WHERE msg.scan_id = ");
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, &message_filter, "msg", FactTable::MessageEmoji);
    qb.push(" AND msg.channel_id = ").push_bind(channel_id);
    let messages_sent: i64 = qb.build_query_scalar().fetch_one(pool).await?;

    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT COALESCE(SUM(m.occurrences), 0) FROM message_emoji_usage m WHERE m.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "m", FactTable::MessageEmoji);
    qb.push(" AND m.channel_id = ").push_bind(channel_id);
    let emoji_occurrences: i64 = qb.build_query_scalar().fetch_one(pool).await?;

    let mut qb =
        QueryBuilder::<Sqlite>::new("SELECT COUNT(*) FROM reaction_reactors r WHERE r.scan_id = ");
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "r", FactTable::Reaction);
    qb.push(" AND r.channel_id = ").push_bind(channel_id);
    let reaction_adds: i64 = qb.build_query_scalar().fetch_one(pool).await?;

    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT COALESCE(SUM(s.occurrences), 0) FROM sticker_usage s WHERE s.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "s", FactTable::Sticker);
    qb.push(" AND s.channel_id = ").push_bind(channel_id);
    let sticker_sends: i64 = qb.build_query_scalar().fetch_one(pool).await?;

    let mut qb = QueryBuilder::<Sqlite>::new("SELECT COUNT(*) FROM (");
    qb.push("SELECT m.author_id AS uid FROM message_emoji_usage m WHERE m.scan_id = ")
        .push_bind(&f.scan_id);
    push_filters(&mut qb, f, "m", FactTable::MessageEmoji);
    qb.push(" AND m.channel_id = ")
        .push_bind(channel_id)
        .push(" UNION SELECT s.author_id AS uid FROM sticker_usage s WHERE s.scan_id = ")
        .push_bind(&f.scan_id);
    push_filters(&mut qb, f, "s", FactTable::Sticker);
    qb.push(" AND s.channel_id = ")
        .push_bind(channel_id)
        .push(" UNION SELECT r.reactor_id AS uid FROM reaction_reactors r WHERE r.scan_id = ")
        .push_bind(&f.scan_id);
    push_filters(&mut qb, f, "r", FactTable::Reaction);
    qb.push(" AND r.channel_id = ")
        .push_bind(channel_id)
        .push(")");
    let unique_members: i64 = qb.build_query_scalar().fetch_one(pool).await?;

    let user_counts = combined_user_totals_for_channel(pool, f, channel_id).await?;
    let top_users = detail_user_rows(user_counts, &users, TOP_USERS_LIMIT);
    let emoji_counts = combined_totals_by_emoji(pool, f, DetailScope::Channel(channel_id)).await?;
    let top_emojis = detail_emoji_rows(emoji_counts, &emoji_meta, TOP_EMOJIS_LIMIT);
    let daily = combined_daily_actions(pool, f, DetailScope::Channel(channel_id)).await?;
    let timeseries = zero_fill_days(daily, day_bounds);

    Ok(ChannelDetailResponse {
        channel,
        messages_sent,
        emoji_occurrences,
        reaction_adds,
        sticker_sends,
        total_actions: emoji_occurrences + reaction_adds + sticker_sends,
        unique_members,
        timeseries,
        top_users,
        top_emojis,
    })
}

// ---------------------------------------------------------------------------
// Inventory emoji detail (server-owned assets; ignores emoji_source)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct InventoryEmojiDetailResponse {
    pub emoji: EmojiMetaDto,
    pub message_occurrences: i64,
    pub reaction_adds: i64,
    pub total_uses: i64,
    pub messages: i64,
    pub unique_users: i64,
    pub timeseries: Vec<CountPoint>,
    pub top_users: Vec<DetailUserRow>,
    pub channels: Vec<DetailChannelRow>,
}

pub async fn inventory_emoji_detail(
    pool: &SqlitePool,
    scan: &ScanRecord,
    f: &AnalyticsFilter,
    emoji_key: &str,
) -> Result<InventoryEmojiDetailResponse, AppError> {
    let meta_map = load_emoji_meta(pool, &scan.id).await?;
    let Some(meta) = meta_map.get(emoji_key) else {
        return Err(AppError::NotFound(
            "Emoji not found in this snapshot.".to_string(),
        ));
    };
    if !(meta.in_guild && meta.source == "guild") {
        return Err(AppError::NotFound(
            "Emoji not found in server inventory.".to_string(),
        ));
    }
    let usage_filter = f.without_emoji_source();
    let users = load_user_meta(pool, &scan.id).await?;
    let channel_meta = load_channel_meta_map(pool, &scan.id).await?;
    let day_bounds = snapshot_day_bounds(pool, scan).await?;

    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT COALESCE(SUM(m.occurrences), 0) FROM message_emoji_usage m WHERE m.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, &usage_filter, "m", FactTable::MessageEmoji);
    qb.push(" AND m.emoji_key = ").push_bind(emoji_key);
    let message_occurrences: i64 = qb.build_query_scalar().fetch_one(pool).await?;

    let mut qb =
        QueryBuilder::<Sqlite>::new("SELECT COUNT(*) FROM reaction_reactors r WHERE r.scan_id = ");
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, &usage_filter, "r", FactTable::Reaction);
    qb.push(" AND r.emoji_key = ").push_bind(emoji_key);
    let reaction_adds: i64 = qb.build_query_scalar().fetch_one(pool).await?;

    // Distinct messages and users across both message-emoji and reaction usages.
    let mut qb = QueryBuilder::<Sqlite>::new("SELECT COUNT(*) FROM (");
    qb.push("SELECT m.message_id FROM message_emoji_usage m WHERE m.scan_id = ")
        .push_bind(&f.scan_id);
    push_filters(&mut qb, &usage_filter, "m", FactTable::MessageEmoji);
    qb.push(" AND m.emoji_key = ")
        .push_bind(emoji_key)
        .push(" UNION SELECT r.message_id FROM reaction_reactors r WHERE r.scan_id = ")
        .push_bind(&f.scan_id);
    push_filters(&mut qb, &usage_filter, "r", FactTable::Reaction);
    qb.push(" AND r.emoji_key = ")
        .push_bind(emoji_key)
        .push(")");
    let messages: i64 = qb.build_query_scalar().fetch_one(pool).await?;

    let mut qb = QueryBuilder::<Sqlite>::new("SELECT COUNT(*) FROM (");
    qb.push("SELECT m.author_id FROM message_emoji_usage m WHERE m.scan_id = ")
        .push_bind(&f.scan_id);
    push_filters(&mut qb, &usage_filter, "m", FactTable::MessageEmoji);
    qb.push(" AND m.emoji_key = ")
        .push_bind(emoji_key)
        .push(" UNION SELECT r.reactor_id FROM reaction_reactors r WHERE r.scan_id = ")
        .push_bind(&f.scan_id);
    push_filters(&mut qb, &usage_filter, "r", FactTable::Reaction);
    qb.push(" AND r.emoji_key = ")
        .push_bind(emoji_key)
        .push(")");
    let unique_users: i64 = qb.build_query_scalar().fetch_one(pool).await?;

    let mut daily: BTreeMap<i64, i64> = BTreeMap::new();
    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT CAST(m.message_ts / 86400000 AS INTEGER) * 86400000 AS bucket, COALESCE(SUM(m.occurrences), 0) FROM message_emoji_usage m WHERE m.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, &usage_filter, "m", FactTable::MessageEmoji);
    qb.push(" AND m.emoji_key = ")
        .push_bind(emoji_key)
        .push(" GROUP BY bucket ORDER BY bucket");
    for (bucket, count) in qb.build_query_as::<(i64, i64)>().fetch_all(pool).await? {
        *daily.entry(bucket).or_insert(0) += count;
    }
    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT CAST(r.message_ts / 86400000 AS INTEGER) * 86400000 AS bucket, COUNT(*) FROM reaction_reactors r WHERE r.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, &usage_filter, "r", FactTable::Reaction);
    qb.push(" AND r.emoji_key = ")
        .push_bind(emoji_key)
        .push(" GROUP BY bucket ORDER BY bucket");
    for (bucket, count) in qb.build_query_as::<(i64, i64)>().fetch_all(pool).await? {
        *daily.entry(bucket).or_insert(0) += count;
    }

    let mut user_totals: HashMap<String, i64> = HashMap::new();
    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT m.author_id, COALESCE(SUM(m.occurrences), 0) AS cnt FROM message_emoji_usage m WHERE m.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, &usage_filter, "m", FactTable::MessageEmoji);
    qb.push(" AND m.emoji_key = ")
        .push_bind(emoji_key)
        .push(" GROUP BY m.author_id");
    for (uid, count) in qb.build_query_as::<(String, i64)>().fetch_all(pool).await? {
        *user_totals.entry(uid).or_insert(0) += count;
    }
    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT r.reactor_id, COUNT(*) AS cnt FROM reaction_reactors r WHERE r.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, &usage_filter, "r", FactTable::Reaction);
    qb.push(" AND r.emoji_key = ")
        .push_bind(emoji_key)
        .push(" GROUP BY r.reactor_id");
    for (uid, count) in qb.build_query_as::<(String, i64)>().fetch_all(pool).await? {
        *user_totals.entry(uid).or_insert(0) += count;
    }

    let mut channel_totals: HashMap<String, i64> = HashMap::new();
    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT m.channel_id, COALESCE(SUM(m.occurrences), 0) AS cnt FROM message_emoji_usage m WHERE m.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, &usage_filter, "m", FactTable::MessageEmoji);
    qb.push(" AND m.emoji_key = ")
        .push_bind(emoji_key)
        .push(" GROUP BY m.channel_id");
    for (channel_id, count) in qb.build_query_as::<(String, i64)>().fetch_all(pool).await? {
        *channel_totals.entry(channel_id).or_insert(0) += count;
    }
    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT r.channel_id, COUNT(*) AS cnt FROM reaction_reactors r WHERE r.scan_id = ",
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, &usage_filter, "r", FactTable::Reaction);
    qb.push(" AND r.emoji_key = ")
        .push_bind(emoji_key)
        .push(" GROUP BY r.channel_id");
    for (channel_id, count) in qb.build_query_as::<(String, i64)>().fetch_all(pool).await? {
        *channel_totals.entry(channel_id).or_insert(0) += count;
    }

    Ok(InventoryEmojiDetailResponse {
        emoji: EmojiMetaDto::from(meta),
        message_occurrences,
        reaction_adds,
        total_uses: message_occurrences + reaction_adds,
        messages,
        unique_users,
        timeseries: zero_fill_days(daily.into_iter().collect(), day_bounds),
        top_users: detail_user_rows(user_totals, &users, TOP_USERS_LIMIT),
        channels: detail_channel_rows(channel_totals, &channel_meta, TOP_CHANNELS_LIMIT),
    })
}
