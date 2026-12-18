use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, NaiveDate, TimeZone, Utc};
use serde::Serialize;
use sqlx::{FromRow, QueryBuilder, Sqlite, SqlitePool};

use crate::error::AppError;
use crate::scanner::ScanRecord;

use super::{AnalyticsFilter, DAY_MS, FactTable, load_channel_meta, push_filters};

#[derive(Debug, Clone, Serialize)]
pub struct SnapshotInfo {
    pub id: String,
    pub guild_id: String,
    pub guild_name: String,
    pub guild_icon: Option<String>,
    pub completed_at: Option<i64>,
    pub cutoff_at: i64,
    pub date_from: Option<i64>,
    pub date_to: Option<i64>,
    pub include_threads: bool,
}

pub fn snapshot_info(scan: &ScanRecord) -> SnapshotInfo {
    SnapshotInfo {
        id: scan.id.clone(),
        guild_id: scan.guild_id.clone(),
        guild_name: scan.guild_name.clone(),
        guild_icon: scan.guild_icon.clone(),
        completed_at: scan.finished_at,
        cutoff_at: scan.cutoff_at,
        date_from: scan.date_from,
        date_to: scan.date_to,
        include_threads: scan.include_threads,
    }
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct SnapshotWarning {
    pub channel_id: Option<String>,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Coverage {
    pub channels_total: i64,
    pub channels_done: i64,
    pub channels_skipped: i64,
    pub channels_failed: i64,
    pub messages_scanned: i64,
    pub messages_included: i64,
    pub warnings: Vec<SnapshotWarning>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FilterChannel {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub parent_id: Option<String>,
    pub parent_name: Option<String>,
    pub is_thread: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AvailableFilters {
    pub channels: Vec<FilterChannel>,
    pub date_from: Option<i64>,
    pub date_to: Option<i64>,
    pub cutoff_at: i64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct SummaryTotals {
    pub total_actions: i64,
    /// Included messages in the active date/channel/author scope. Emoji source and reaction
    /// kind filters do not reduce this count because they filter emote/reaction facts.
    pub messages_sent: i64,
    pub message_emoji_occurrences: i64,
    pub message_emoji_custom_occurrences: i64,
    pub message_emoji_unicode_occurrences: i64,
    pub messages_with_emoji: i64,
    pub emoji_users: i64,
    pub unique_message_emojis: i64,
    pub reaction_adds: i64,
    pub reaction_normal_adds: i64,
    pub reaction_burst_adds: i64,
    pub reacted_messages: i64,
    pub reaction_users: i64,
    pub unique_reaction_emojis: i64,
    pub sticker_sends: i64,
    pub messages_with_stickers: i64,
    pub sticker_users: i64,
    pub unique_stickers: i64,
    pub unique_members: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SnapshotSummaryResponse {
    pub snapshot: SnapshotInfo,
    pub coverage: Coverage,
    pub available_filters: AvailableFilters,
    pub totals: SummaryTotals,
}

#[derive(Debug, FromRow)]
struct EmojiAgg {
    total: i64,
    custom_total: i64,
    unicode_total: i64,
    messages: i64,
    users: i64,
    unique_emojis: i64,
}

#[derive(Debug, FromRow)]
struct ReactionAgg {
    total: i64,
    normal: i64,
    burst: i64,
    messages: i64,
    users: i64,
    unique_emojis: i64,
}

#[derive(Debug, FromRow)]
struct StickerAgg {
    total: i64,
    messages: i64,
    users: i64,
    unique_stickers: i64,
}

async fn fetch_emoji_agg(pool: &SqlitePool, f: &AnalyticsFilter) -> Result<EmojiAgg, sqlx::Error> {
    let mut qb = QueryBuilder::<Sqlite>::new(
        r#"
        SELECT
            COALESCE(SUM(m.occurrences), 0) AS total,
            COALESCE(SUM(CASE WHEN e.kind = 'custom' THEN m.occurrences ELSE 0 END), 0) AS custom_total,
            COALESCE(SUM(CASE WHEN e.kind = 'unicode' THEN m.occurrences ELSE 0 END), 0) AS unicode_total,
            COUNT(DISTINCT m.message_id) AS messages,
            COUNT(DISTINCT m.author_id) AS users,
            COUNT(DISTINCT m.emoji_key) AS unique_emojis
        FROM message_emoji_usage m
        JOIN scan_emojis e ON e.scan_id = m.scan_id AND e.emoji_key = m.emoji_key
        WHERE m.scan_id = 
        "#,
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "m", FactTable::MessageEmoji);
    qb.build_query_as::<EmojiAgg>().fetch_one(pool).await
}

async fn fetch_reaction_agg(
    pool: &SqlitePool,
    f: &AnalyticsFilter,
) -> Result<ReactionAgg, sqlx::Error> {
    let mut qb = QueryBuilder::<Sqlite>::new(
        r#"
        SELECT
            COUNT(*) AS total,
            COALESCE(SUM(CASE WHEN r.reaction_type = 0 THEN 1 ELSE 0 END), 0) AS normal,
            COALESCE(SUM(CASE WHEN r.reaction_type = 1 THEN 1 ELSE 0 END), 0) AS burst,
            COUNT(DISTINCT r.message_id) AS messages,
            COUNT(DISTINCT r.reactor_id) AS users,
            COUNT(DISTINCT r.emoji_key) AS unique_emojis
        FROM reaction_reactors r
        WHERE r.scan_id = 
        "#,
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "r", FactTable::Reaction);
    qb.build_query_as::<ReactionAgg>().fetch_one(pool).await
}

async fn fetch_sticker_agg(
    pool: &SqlitePool,
    f: &AnalyticsFilter,
) -> Result<StickerAgg, sqlx::Error> {
    let mut qb = QueryBuilder::<Sqlite>::new(
        r#"
        SELECT
            COALESCE(SUM(s.occurrences), 0) AS total,
            COUNT(DISTINCT s.message_id) AS messages,
            COUNT(DISTINCT s.author_id) AS users,
            COUNT(DISTINCT s.sticker_id) AS unique_stickers
        FROM sticker_usage s
        WHERE s.scan_id = 
        "#,
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "s", FactTable::Sticker);
    qb.build_query_as::<StickerAgg>().fetch_one(pool).await
}

async fn fetch_message_count(pool: &SqlitePool, f: &AnalyticsFilter) -> Result<i64, sqlx::Error> {
    let message_filter = f.for_messages();
    let mut qb =
        QueryBuilder::<Sqlite>::new("SELECT COUNT(*) FROM scan_messages msg WHERE msg.scan_id = ");
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, &message_filter, "msg", FactTable::MessageEmoji);
    qb.build_query_scalar::<i64>().fetch_one(pool).await
}

async fn fetch_unique_members(pool: &SqlitePool, f: &AnalyticsFilter) -> Result<i64, sqlx::Error> {
    let mut qb = QueryBuilder::<Sqlite>::new("SELECT COUNT(*) FROM (");
    qb.push("SELECT m.author_id AS uid FROM message_emoji_usage m WHERE m.scan_id = ")
        .push_bind(&f.scan_id);
    push_filters(&mut qb, f, "m", FactTable::MessageEmoji);
    qb.push(" UNION SELECT s.author_id AS uid FROM sticker_usage s WHERE s.scan_id = ")
        .push_bind(&f.scan_id);
    push_filters(&mut qb, f, "s", FactTable::Sticker);
    qb.push(" UNION SELECT r.reactor_id AS uid FROM reaction_reactors r WHERE r.scan_id = ")
        .push_bind(&f.scan_id);
    push_filters(&mut qb, f, "r", FactTable::Reaction);
    qb.push(")");
    qb.build_query_scalar::<i64>().fetch_one(pool).await
}

pub async fn snapshot_summary(
    pool: &SqlitePool,
    scan: &ScanRecord,
    f: &AnalyticsFilter,
) -> Result<SnapshotSummaryResponse, AppError> {
    let warnings = sqlx::query_as::<_, SnapshotWarning>(
        "SELECT channel_id, code, message FROM scan_warnings WHERE scan_id = ? ORDER BY id LIMIT 100",
    )
    .bind(&scan.id)
    .fetch_all(pool)
    .await?;

    let channel_meta = load_channel_meta(pool, &scan.id).await?;
    let channels = channel_meta
        .into_iter()
        .filter(|c| c.status == "done")
        .map(|c| FilterChannel {
            id: c.channel_id,
            name: c.name,
            kind: c.kind,
            parent_id: c.parent_id,
            parent_name: c.parent_name,
            is_thread: c.is_thread,
        })
        .collect();

    let emoji_agg = fetch_emoji_agg(pool, f).await?;
    let reaction_agg = fetch_reaction_agg(pool, f).await?;
    let sticker_agg = fetch_sticker_agg(pool, f).await?;
    let messages_sent = fetch_message_count(pool, f).await?;
    let unique_members = fetch_unique_members(pool, f).await?;

    let totals = SummaryTotals {
        total_actions: emoji_agg.total + reaction_agg.total + sticker_agg.total,
        messages_sent,
        message_emoji_occurrences: emoji_agg.total,
        message_emoji_custom_occurrences: emoji_agg.custom_total,
        message_emoji_unicode_occurrences: emoji_agg.unicode_total,
        messages_with_emoji: emoji_agg.messages,
        emoji_users: emoji_agg.users,
        unique_message_emojis: emoji_agg.unique_emojis,
        reaction_adds: reaction_agg.total,
        reaction_normal_adds: reaction_agg.normal,
        reaction_burst_adds: reaction_agg.burst,
        reacted_messages: reaction_agg.messages,
        reaction_users: reaction_agg.users,
        unique_reaction_emojis: reaction_agg.unique_emojis,
        sticker_sends: sticker_agg.total,
        messages_with_stickers: sticker_agg.messages,
        sticker_users: sticker_agg.users,
        unique_stickers: sticker_agg.unique_stickers,
        unique_members,
    };

    Ok(SnapshotSummaryResponse {
        snapshot: snapshot_info(scan),
        coverage: Coverage {
            channels_total: scan.channels_total,
            channels_done: scan.channels_done,
            channels_skipped: scan.channels_skipped,
            channels_failed: scan.channels_failed,
            messages_scanned: scan.messages_scanned,
            messages_included: scan.messages_included,
            warnings,
        },
        available_filters: AvailableFilters {
            channels,
            date_from: scan.date_from,
            date_to: scan.date_to,
            cutoff_at: scan.cutoff_at,
        },
        totals,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct TimeseriesPoint {
    pub bucket_start: i64,
    /// Total included messages in the bucket (date/channel/author filters only; emoji source
    /// and reaction kind do not reduce this count).
    pub messages: i64,
    pub message_emoji: i64,
    pub reaction: i64,
    pub sticker: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TimeseriesResponse {
    pub granularity: &'static str,
    pub points: Vec<TimeseriesPoint>,
}

const DAY_BUCKET_SQL: &str = "CAST({alias}.message_ts / 86400000 AS INTEGER) * 86400000";

async fn daily_series(
    pool: &SqlitePool,
    f: &AnalyticsFilter,
    kind: SeriesKind,
) -> Result<Vec<(i64, i64)>, sqlx::Error> {
    let mut qb = QueryBuilder::<Sqlite>::new("");
    match kind {
        SeriesKind::MessageEmoji => {
            qb.push(format!(
                "SELECT {} AS bucket, COALESCE(SUM(m.occurrences), 0) FROM message_emoji_usage m WHERE m.scan_id = ",
                DAY_BUCKET_SQL.replace("{alias}", "m")
            ));
            qb.push_bind(&f.scan_id);
            push_filters(&mut qb, f, "m", FactTable::MessageEmoji);
            qb.push(" GROUP BY bucket ORDER BY bucket");
        }
        SeriesKind::Sticker => {
            qb.push(format!(
                "SELECT {} AS bucket, COALESCE(SUM(s.occurrences), 0) FROM sticker_usage s WHERE s.scan_id = ",
                DAY_BUCKET_SQL.replace("{alias}", "s")
            ));
            qb.push_bind(&f.scan_id);
            push_filters(&mut qb, f, "s", FactTable::Sticker);
            qb.push(" GROUP BY bucket ORDER BY bucket");
        }
        SeriesKind::Reaction => {
            qb.push(format!(
                "SELECT {} AS bucket, COUNT(*) FROM reaction_reactors r WHERE r.scan_id = ",
                DAY_BUCKET_SQL.replace("{alias}", "r")
            ));
            qb.push_bind(&f.scan_id);
            push_filters(&mut qb, f, "r", FactTable::Reaction);
            qb.push(" GROUP BY bucket ORDER BY bucket");
        }
        SeriesKind::Message => {
            let message_filter = f.for_messages();
            qb.push(format!(
                "SELECT {} AS bucket, COUNT(*) FROM scan_messages msg WHERE msg.scan_id = ",
                DAY_BUCKET_SQL.replace("{alias}", "msg")
            ));
            qb.push_bind(&f.scan_id);
            push_filters(&mut qb, &message_filter, "msg", FactTable::MessageEmoji);
            qb.push(" GROUP BY bucket ORDER BY bucket");
        }
    }
    qb.build_query_as::<(i64, i64)>().fetch_all(pool).await
}

enum SeriesKind {
    MessageEmoji,
    Reaction,
    Sticker,
    Message,
}

fn week_start(day_ms: i64) -> i64 {
    let days = day_ms.div_euclid(DAY_MS);
    let monday_offset = (days + 3).rem_euclid(7);
    (days - monday_offset) * DAY_MS
}

fn month_start(day_ms: i64) -> i64 {
    let dt = DateTime::<Utc>::from_timestamp_millis(day_ms)
        .unwrap_or_else(|| Utc.timestamp_millis_opt(0).unwrap());
    let first = NaiveDate::from_ymd_opt(dt.year(), dt.month(), 1)
        .unwrap_or_else(|| NaiveDate::from_ymd_opt(1970, 1, 1).unwrap());
    Utc.from_utc_datetime(&first.and_hms_opt(0, 0, 0).unwrap())
        .timestamp_millis()
}

fn next_month_start(month_ms: i64) -> i64 {
    let dt = DateTime::<Utc>::from_timestamp_millis(month_ms)
        .unwrap_or_else(|| Utc.timestamp_millis_opt(0).unwrap());
    let (year, month) = if dt.month() == 12 {
        (dt.year() + 1, 1)
    } else {
        (dt.year(), dt.month() + 1)
    };
    let first = NaiveDate::from_ymd_opt(year, month, 1)
        .unwrap_or_else(|| NaiveDate::from_ymd_opt(1970, 1, 1).unwrap());
    Utc.from_utc_datetime(&first.and_hms_opt(0, 0, 0).unwrap())
        .timestamp_millis()
}

fn bucket_for(day_ms: i64, granularity: &str) -> i64 {
    match granularity {
        "week" => week_start(day_ms),
        "month" => month_start(day_ms),
        _ => day_ms.div_euclid(DAY_MS) * DAY_MS,
    }
}

fn next_bucket(current: i64, granularity: &str) -> i64 {
    match granularity {
        "week" => current + 7 * DAY_MS,
        "month" => next_month_start(current),
        _ => current + DAY_MS,
    }
}

pub async fn snapshot_timeseries(
    pool: &SqlitePool,
    scan: &ScanRecord,
    f: &AnalyticsFilter,
    granularity: &'static str,
) -> Result<TimeseriesResponse, AppError> {
    let _ = scan;
    let emoji = daily_series(pool, f, SeriesKind::MessageEmoji).await?;
    let reaction = daily_series(pool, f, SeriesKind::Reaction).await?;
    let sticker = daily_series(pool, f, SeriesKind::Sticker).await?;
    let messages = daily_series(pool, f, SeriesKind::Message).await?;

    // day -> (emoji, reaction, sticker, messages)
    let mut daily: BTreeMap<i64, (i64, i64, i64, i64)> = BTreeMap::new();
    for (bucket, value) in emoji {
        daily
            .entry(bucket.div_euclid(DAY_MS) * DAY_MS)
            .or_default()
            .0 += value;
    }
    for (bucket, value) in reaction {
        daily
            .entry(bucket.div_euclid(DAY_MS) * DAY_MS)
            .or_default()
            .1 += value;
    }
    for (bucket, value) in sticker {
        daily
            .entry(bucket.div_euclid(DAY_MS) * DAY_MS)
            .or_default()
            .2 += value;
    }
    for (bucket, value) in messages {
        daily
            .entry(bucket.div_euclid(DAY_MS) * DAY_MS)
            .or_default()
            .3 += value;
    }
    if daily.is_empty() {
        return Ok(TimeseriesResponse {
            granularity,
            points: Vec::new(),
        });
    }

    let mut grouped: BTreeMap<i64, (i64, i64, i64, i64)> = BTreeMap::new();
    for (day, (e, r, s, m)) in daily {
        let target = bucket_for(day, granularity);
        let entry = grouped.entry(target).or_default();
        entry.0 += e;
        entry.1 += r;
        entry.2 += s;
        entry.3 += m;
    }

    let first = *grouped.keys().next().unwrap_or(&0);
    let last = *grouped.keys().next_back().unwrap_or(&first);
    let mut points = Vec::new();
    let mut current = first;
    let mut guard = 0usize;
    while current <= last && guard < 20_000 {
        let (e, r, s, m) = grouped.get(&current).copied().unwrap_or((0, 0, 0, 0));
        points.push(TimeseriesPoint {
            bucket_start: current,
            messages: m,
            message_emoji: e,
            reaction: r,
            sticker: s,
        });
        current = next_bucket(current, granularity);
        guard += 1;
    }

    Ok(TimeseriesResponse {
        granularity,
        points,
    })
}
