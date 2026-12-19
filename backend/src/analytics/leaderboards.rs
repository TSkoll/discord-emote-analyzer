use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Serialize;
use sqlx::{QueryBuilder, Sqlite, SqlitePool};

use crate::error::AppError;
use crate::scanner::ScanRecord;

use super::{
    AnalyticsFilter, ChannelMetaRow, DAY_MS, EmojiMetaRow, FactTable, SortDirection,
    StickerMetaRow, UserMetaRow, load_channel_meta, load_emoji_meta, load_sticker_meta,
    load_user_meta, push_filters,
};

fn like_contains(value: &str, needle_lower: &str) -> bool {
    value.to_lowercase().contains(needle_lower)
}

/// Order two comparable primary values, reversing the comparison for descending sorts.
fn cmp_dir<T: Ord>(a: T, b: T, dir: SortDirection) -> Ordering {
    match dir {
        SortDirection::Asc => a.cmp(&b),
        SortDirection::Desc => b.cmp(&a),
    }
}

fn emoji_source_rank(source: &str) -> u8 {
    match source {
        "guild" => 0,
        "external" => 1,
        "unicode" => 2,
        _ => 3,
    }
}

fn sticker_source_rank(source: &str) -> u8 {
    match source {
        "guild" => 0,
        "other" => 1,
        _ => 2,
    }
}

// ---------------------------------------------------------------------------
// Emoji leaderboard & detail
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct EmojiRow {
    pub emoji_key: String,
    pub kind: String,
    pub custom_emoji_id: Option<String>,
    pub name: Option<String>,
    pub display: String,
    pub animated: bool,
    pub source: String,
    pub count: i64,
    pub messages: i64,
    pub unique_users: i64,
    pub share: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normal_count: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub burst_count: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EmojiListResponse {
    pub usage: &'static str,
    pub items: Vec<EmojiRow>,
    pub total: i64,
    pub scope_count: i64,
    pub limit: i64,
    pub offset: i64,
}

pub(super) fn fallback_emoji_parts(
    key: &str,
) -> (String, Option<String>, Option<String>, String, bool, String) {
    if let Some(id) = key.strip_prefix("custom:") {
        (
            "custom".to_string(),
            Some(id.to_string()),
            None,
            key.to_string(),
            false,
            "external".to_string(),
        )
    } else {
        let display = key.strip_prefix("unicode:").unwrap_or(key).to_string();
        (
            "unicode".to_string(),
            None,
            None,
            display,
            false,
            "unicode".to_string(),
        )
    }
}

fn emoji_row_from_meta(
    key: &str,
    meta: Option<&EmojiMetaRow>,
    count: i64,
    messages: i64,
    unique_users: i64,
) -> EmojiRow {
    match meta {
        Some(m) => EmojiRow {
            emoji_key: m.emoji_key.clone(),
            kind: m.kind.clone(),
            custom_emoji_id: m.custom_emoji_id.clone(),
            name: m.name.clone(),
            display: m.display.clone(),
            animated: m.animated,
            source: m.source.clone(),
            count,
            messages,
            unique_users,
            share: 0.0,
            normal_count: None,
            burst_count: None,
        },
        None => {
            let (kind, custom_emoji_id, name, display, animated, source) =
                fallback_emoji_parts(key);
            EmojiRow {
                emoji_key: key.to_string(),
                kind,
                custom_emoji_id,
                name,
                display,
                animated,
                source,
                count,
                messages,
                unique_users,
                share: 0.0,
                normal_count: None,
                burst_count: None,
            }
        }
    }
}

pub async fn emoji_leaderboard(
    pool: &SqlitePool,
    scan: &ScanRecord,
    f: &AnalyticsFilter,
    usage: &'static str,
) -> Result<EmojiListResponse, AppError> {
    let meta = load_emoji_meta(pool, &scan.id).await?;
    let mut rows: Vec<EmojiRow>;

    if usage == "reactions" {
        let mut qb = QueryBuilder::<Sqlite>::new(
            r#"
            SELECT r.emoji_key,
                   COUNT(*) AS cnt,
                   COALESCE(SUM(CASE WHEN r.reaction_type = 0 THEN 1 ELSE 0 END), 0) AS normal,
                   COALESCE(SUM(CASE WHEN r.reaction_type = 1 THEN 1 ELSE 0 END), 0) AS burst,
                   COUNT(DISTINCT r.message_id) AS msgs,
                   COUNT(DISTINCT r.reactor_id) AS users
            FROM reaction_reactors r
            WHERE r.scan_id = 
            "#,
        );
        qb.push_bind(&f.scan_id);
        push_filters(&mut qb, f, "r", FactTable::Reaction);
        qb.push(" GROUP BY r.emoji_key");
        let aggs: Vec<(String, i64, i64, i64, i64, i64)> =
            qb.build_query_as().fetch_all(pool).await?;
        rows = aggs
            .into_iter()
            .map(|(key, cnt, normal, burst, msgs, users)| {
                let mut row = emoji_row_from_meta(&key, meta.get(&key), cnt, msgs, users);
                row.normal_count = Some(normal);
                row.burst_count = Some(burst);
                row
            })
            .collect();
    } else {
        let mut qb = QueryBuilder::<Sqlite>::new(
            r#"
            SELECT m.emoji_key,
                   COALESCE(SUM(m.occurrences), 0) AS cnt,
                   COUNT(DISTINCT m.message_id) AS msgs,
                   COUNT(DISTINCT m.author_id) AS users
            FROM message_emoji_usage m
            WHERE m.scan_id = 
            "#,
        );
        qb.push_bind(&f.scan_id);
        push_filters(&mut qb, f, "m", FactTable::MessageEmoji);
        qb.push(" GROUP BY m.emoji_key");
        let aggs: Vec<(String, i64, i64, i64)> = qb.build_query_as().fetch_all(pool).await?;
        rows = aggs
            .into_iter()
            .map(|(key, cnt, msgs, users)| {
                emoji_row_from_meta(&key, meta.get(&key), cnt, msgs, users)
            })
            .collect();
    }

    let scope_count: i64 = rows.iter().map(|r| r.count).sum();
    for row in &mut rows {
        row.share = if scope_count > 0 {
            row.count as f64 / scope_count as f64
        } else {
            0.0
        };
    }

    if let Some(q) = &f.q {
        let needle = q.to_lowercase();
        rows.retain(|row| {
            like_contains(&row.emoji_key, &needle)
                || like_contains(&row.display, &needle)
                || row
                    .name
                    .as_deref()
                    .map(|n| like_contains(n, &needle))
                    .unwrap_or(false)
        });
    }

    let name_key = |row: &EmojiRow| {
        row.name
            .clone()
            .unwrap_or_else(|| row.display.clone())
            .to_lowercase()
    };
    let dir = f.sort_dir;
    match f.sort.as_deref().unwrap_or("count") {
        "messages" => rows.sort_by(|a, b| {
            cmp_dir(a.messages, b.messages, dir)
                .then_with(|| b.count.cmp(&a.count))
                .then_with(|| name_key(a).cmp(&name_key(b)))
        }),
        "unique_users" => rows.sort_by(|a, b| {
            cmp_dir(a.unique_users, b.unique_users, dir)
                .then_with(|| b.count.cmp(&a.count))
                .then_with(|| name_key(a).cmp(&name_key(b)))
        }),
        "normal" if usage == "reactions" => rows.sort_by(|a, b| {
            cmp_dir(
                a.normal_count.unwrap_or(0),
                b.normal_count.unwrap_or(0),
                dir,
            )
            .then_with(|| b.count.cmp(&a.count))
            .then_with(|| name_key(a).cmp(&name_key(b)))
        }),
        "burst" if usage == "reactions" => rows.sort_by(|a, b| {
            cmp_dir(a.burst_count.unwrap_or(0), b.burst_count.unwrap_or(0), dir)
                .then_with(|| b.count.cmp(&a.count))
                .then_with(|| name_key(a).cmp(&name_key(b)))
        }),
        "source" => rows.sort_by(|a, b| {
            cmp_dir(
                emoji_source_rank(&a.source),
                emoji_source_rank(&b.source),
                dir,
            )
            .then_with(|| b.count.cmp(&a.count))
            .then_with(|| name_key(a).cmp(&name_key(b)))
        }),
        "name" => rows.sort_by(|a, b| {
            cmp_dir(name_key(a), name_key(b), dir).then_with(|| b.count.cmp(&a.count))
        }),
        // Share is proportional to count within a fixed scope, so both sort identically.
        "share" | "count" => rows.sort_by(|a, b| {
            cmp_dir(a.count, b.count, dir).then_with(|| name_key(a).cmp(&name_key(b)))
        }),
        _ => rows.sort_by(|a, b| {
            cmp_dir(a.count, b.count, dir).then_with(|| name_key(a).cmp(&name_key(b)))
        }),
    }

    let total = rows.len() as i64;
    let offset = f.offset as usize;
    let limit = f.limit as usize;
    let items: Vec<EmojiRow> = rows.into_iter().skip(offset).take(limit).collect();

    Ok(EmojiListResponse {
        usage,
        items,
        total,
        scope_count,
        limit: f.limit,
        offset: f.offset,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct EmojiMetaDto {
    pub emoji_key: String,
    pub kind: String,
    pub custom_emoji_id: Option<String>,
    pub name: Option<String>,
    pub display: String,
    pub animated: bool,
    pub source: String,
    pub in_guild: bool,
    pub available: Option<bool>,
}

impl From<&EmojiMetaRow> for EmojiMetaDto {
    fn from(m: &EmojiMetaRow) -> Self {
        Self {
            emoji_key: m.emoji_key.clone(),
            kind: m.kind.clone(),
            custom_emoji_id: m.custom_emoji_id.clone(),
            name: m.name.clone(),
            display: m.display.clone(),
            animated: m.animated,
            source: m.source.clone(),
            in_guild: m.in_guild,
            available: m.available,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CountPoint {
    pub bucket_start: i64,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DetailUserRow {
    pub user_id: String,
    pub username: String,
    pub global_name: Option<String>,
    pub avatar: Option<String>,
    pub is_bot: bool,
    pub is_webhook: bool,
    pub count: i64,
}

impl DetailUserRow {
    pub(super) fn from_meta(user: Option<&UserMetaRow>, user_id: &str, count: i64) -> Self {
        match user {
            Some(u) => Self {
                user_id: u.user_id.clone(),
                username: u.username.clone(),
                global_name: u.global_name.clone(),
                avatar: u.avatar.clone(),
                is_bot: u.is_bot,
                is_webhook: u.is_webhook,
                count,
            },
            None => Self {
                user_id: user_id.to_string(),
                username: format!("user-{user_id}"),
                global_name: None,
                avatar: None,
                is_bot: false,
                is_webhook: false,
                count,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DetailChannelRow {
    pub channel_id: String,
    pub name: String,
    pub count: i64,
}

/// Inclusive UTC day-bucket bounds for the snapshot's full timeline: from the scan's
/// configured `date_from` (or its earliest captured message when scanning all history)
/// through its effective end (`min(date_to, cutoff_at)`). Ignores active dashboard filters
/// so detail charts always show the entire snapshot duration with zeros on inactive days.
pub(super) async fn snapshot_day_bounds(
    pool: &SqlitePool,
    scan: &ScanRecord,
) -> Result<Option<(i64, i64)>, sqlx::Error> {
    let earliest = match scan.date_from {
        Some(from) => Some(from),
        None => {
            let message_min: Option<i64> =
                sqlx::query_scalar("SELECT MIN(message_ts) FROM scan_messages WHERE scan_id = ?")
                    .bind(&scan.id)
                    .fetch_one(pool)
                    .await?;
            match message_min {
                Some(ts) => Some(ts),
                // Snapshots captured before scan_messages existed fall back to their fact tables.
                None => {
                    sqlx::query_scalar(
                        r#"
                        SELECT MIN(ts) FROM (
                            SELECT MIN(message_ts) AS ts FROM message_emoji_usage WHERE scan_id = ?
                            UNION ALL
                            SELECT MIN(message_ts) AS ts FROM sticker_usage WHERE scan_id = ?
                            UNION ALL
                            SELECT MIN(message_ts) AS ts FROM reaction_reactors WHERE scan_id = ?
                        )
                        "#,
                    )
                    .bind(&scan.id)
                    .bind(&scan.id)
                    .bind(&scan.id)
                    .fetch_one(pool)
                    .await?
                }
            }
        }
    };
    let Some(earliest) = earliest else {
        return Ok(None);
    };
    let latest = scan.effective_end_ms().max(earliest);
    Ok(Some((
        earliest.div_euclid(DAY_MS) * DAY_MS,
        latest.div_euclid(DAY_MS) * DAY_MS,
    )))
}

pub(super) fn zero_fill_days(
    points: Vec<(i64, i64)>,
    bounds: Option<(i64, i64)>,
) -> Vec<CountPoint> {
    let map: BTreeMap<i64, i64> = points
        .into_iter()
        .map(|(day, count)| (day.div_euclid(DAY_MS) * DAY_MS, count))
        .fold(BTreeMap::new(), |mut acc, (day, count)| {
            *acc.entry(day).or_insert(0) += count;
            acc
        });
    let (first, last) = match bounds {
        Some((first, last)) => {
            let first = first.div_euclid(DAY_MS) * DAY_MS;
            let last = last.div_euclid(DAY_MS) * DAY_MS;
            // Defensive: keep any out-of-window point visible rather than dropping its count.
            let first = map.keys().next().map(|&d| d.min(first)).unwrap_or(first);
            let last = map.keys().next_back().map(|&d| d.max(last)).unwrap_or(last);
            (first, last.max(first))
        }
        None => {
            if map.is_empty() {
                return Vec::new();
            }
            let first = *map.keys().next().unwrap_or(&0);
            let last = *map.keys().next_back().unwrap_or(&first);
            (first, last)
        }
    };
    let mut out = Vec::new();
    let mut day = first;
    let mut guard = 0usize;
    while day <= last && guard < 20_000 {
        out.push(CountPoint {
            bucket_start: day,
            count: map.get(&day).copied().unwrap_or(0),
        });
        day += DAY_MS;
        guard += 1;
    }
    out
}

#[derive(Debug, Clone, Serialize)]
pub struct EmojiDetailResponse {
    pub emoji: EmojiMetaDto,
    pub usage: &'static str,
    pub count: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normal_count: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub burst_count: Option<i64>,
    pub messages: i64,
    pub unique_users: i64,
    pub share: f64,
    pub timeseries: Vec<CountPoint>,
    pub top_users: Vec<DetailUserRow>,
    pub channels: Vec<DetailChannelRow>,
}

pub async fn emoji_detail(
    pool: &SqlitePool,
    scan: &ScanRecord,
    f: &AnalyticsFilter,
    emoji_key: &str,
    usage: &'static str,
) -> Result<EmojiDetailResponse, AppError> {
    let meta_map = load_emoji_meta(pool, &scan.id).await?;
    let Some(meta) = meta_map.get(emoji_key) else {
        return Err(AppError::NotFound(
            "Emoji not found in this snapshot.".to_string(),
        ));
    };
    let day_bounds = snapshot_day_bounds(pool, scan).await?;
    let users = load_user_meta(pool, &scan.id).await?;
    let channels_meta: HashMap<String, ChannelMetaRow> = load_channel_meta(pool, &scan.id)
        .await?
        .into_iter()
        .map(|c| (c.channel_id.clone(), c))
        .collect();

    // Scope total (without the emoji filter) for share.
    let mut scope_qb = QueryBuilder::<Sqlite>::new("");
    if usage == "reactions" {
        scope_qb.push("SELECT COUNT(*) FROM reaction_reactors r WHERE r.scan_id = ");
        scope_qb.push_bind(&f.scan_id);
        push_filters(&mut scope_qb, f, "r", FactTable::Reaction);
    } else {
        scope_qb.push(
            "SELECT COALESCE(SUM(m.occurrences), 0) FROM message_emoji_usage m WHERE m.scan_id = ",
        );
        scope_qb.push_bind(&f.scan_id);
        push_filters(&mut scope_qb, f, "m", FactTable::MessageEmoji);
    }
    let scope_count: i64 = scope_qb.build_query_scalar().fetch_one(pool).await?;

    let (count, normal_count, burst_count, messages, unique_users): (
        i64,
        Option<i64>,
        Option<i64>,
        i64,
        i64,
    ) = if usage == "reactions" {
        let mut qb = QueryBuilder::<Sqlite>::new(
            r#"
                SELECT COUNT(*),
                       COALESCE(SUM(CASE WHEN r.reaction_type = 0 THEN 1 ELSE 0 END), 0),
                       COALESCE(SUM(CASE WHEN r.reaction_type = 1 THEN 1 ELSE 0 END), 0),
                       COUNT(DISTINCT r.message_id),
                       COUNT(DISTINCT r.reactor_id)
                FROM reaction_reactors r WHERE r.scan_id = 
                "#,
        );
        qb.push_bind(&f.scan_id);
        push_filters(&mut qb, f, "r", FactTable::Reaction);
        qb.push(" AND r.emoji_key = ").push_bind(emoji_key);
        let row: (i64, i64, i64, i64, i64) = qb.build_query_as().fetch_one(pool).await?;
        (row.0, Some(row.1), Some(row.2), row.3, row.4)
    } else {
        let mut qb = QueryBuilder::<Sqlite>::new(
            r#"
                SELECT COALESCE(SUM(m.occurrences), 0), COUNT(DISTINCT m.message_id), COUNT(DISTINCT m.author_id)
                FROM message_emoji_usage m WHERE m.scan_id = 
                "#,
        );
        qb.push_bind(&f.scan_id);
        push_filters(&mut qb, f, "m", FactTable::MessageEmoji);
        qb.push(" AND m.emoji_key = ").push_bind(emoji_key);
        let row: (i64, i64, i64) = qb.build_query_as().fetch_one(pool).await?;
        (row.0, None, None, row.1, row.2)
    };

    // Daily series for this entity.
    let mut series_qb = QueryBuilder::<Sqlite>::new("");
    if usage == "reactions" {
        series_qb.push("SELECT CAST(r.message_ts / 86400000 AS INTEGER) * 86400000 AS bucket, COUNT(*) FROM reaction_reactors r WHERE r.scan_id = ");
        series_qb.push_bind(&f.scan_id);
        push_filters(&mut series_qb, f, "r", FactTable::Reaction);
        series_qb.push(" AND r.emoji_key = ").push_bind(emoji_key);
        series_qb.push(" GROUP BY bucket ORDER BY bucket");
    } else {
        series_qb.push("SELECT CAST(m.message_ts / 86400000 AS INTEGER) * 86400000 AS bucket, COALESCE(SUM(m.occurrences), 0) FROM message_emoji_usage m WHERE m.scan_id = ");
        series_qb.push_bind(&f.scan_id);
        push_filters(&mut series_qb, f, "m", FactTable::MessageEmoji);
        series_qb.push(" AND m.emoji_key = ").push_bind(emoji_key);
        series_qb.push(" GROUP BY bucket ORDER BY bucket");
    }
    let series: Vec<(i64, i64)> = series_qb.build_query_as().fetch_all(pool).await?;

    // Top users.
    let mut top_users: Vec<DetailUserRow> = Vec::new();
    if usage == "reactions" {
        let mut qb = QueryBuilder::<Sqlite>::new(
            "SELECT r.reactor_id, COUNT(*) AS cnt FROM reaction_reactors r WHERE r.scan_id = ",
        );
        qb.push_bind(&f.scan_id);
        push_filters(&mut qb, f, "r", FactTable::Reaction);
        qb.push(" AND r.emoji_key = ").push_bind(emoji_key);
        qb.push(" GROUP BY r.reactor_id ORDER BY cnt DESC, r.reactor_id LIMIT 10");
        let rows: Vec<(String, i64)> = qb.build_query_as().fetch_all(pool).await?;
        for (uid, cnt) in rows {
            top_users.push(DetailUserRow::from_meta(users.get(&uid), &uid, cnt));
        }
    } else {
        let mut qb = QueryBuilder::<Sqlite>::new(
            "SELECT m.author_id, COALESCE(SUM(m.occurrences), 0) AS cnt FROM message_emoji_usage m WHERE m.scan_id = ",
        );
        qb.push_bind(&f.scan_id);
        push_filters(&mut qb, f, "m", FactTable::MessageEmoji);
        qb.push(" AND m.emoji_key = ").push_bind(emoji_key);
        qb.push(" GROUP BY m.author_id ORDER BY cnt DESC, m.author_id LIMIT 10");
        let rows: Vec<(String, i64)> = qb.build_query_as().fetch_all(pool).await?;
        for (uid, cnt) in rows {
            top_users.push(DetailUserRow::from_meta(users.get(&uid), &uid, cnt));
        }
    }

    // Channel breakdown.
    let mut channel_qb = QueryBuilder::<Sqlite>::new("");
    if usage == "reactions" {
        channel_qb.push(
            "SELECT r.channel_id, COUNT(*) AS cnt FROM reaction_reactors r WHERE r.scan_id = ",
        );
        channel_qb.push_bind(&f.scan_id);
        push_filters(&mut channel_qb, f, "r", FactTable::Reaction);
        channel_qb.push(" AND r.emoji_key = ").push_bind(emoji_key);
        channel_qb.push(" GROUP BY r.channel_id ORDER BY cnt DESC, r.channel_id LIMIT 25");
    } else {
        channel_qb.push("SELECT m.channel_id, COALESCE(SUM(m.occurrences), 0) AS cnt FROM message_emoji_usage m WHERE m.scan_id = ");
        channel_qb.push_bind(&f.scan_id);
        push_filters(&mut channel_qb, f, "m", FactTable::MessageEmoji);
        channel_qb.push(" AND m.emoji_key = ").push_bind(emoji_key);
        channel_qb.push(" GROUP BY m.channel_id ORDER BY cnt DESC, m.channel_id LIMIT 25");
    }
    let channel_rows: Vec<(String, i64)> = channel_qb.build_query_as().fetch_all(pool).await?;
    let channels = channel_rows
        .into_iter()
        .map(|(channel_id, count)| {
            let name = channels_meta
                .get(&channel_id)
                .map(|c| c.name.clone())
                .unwrap_or_else(|| format!("channel-{channel_id}"));
            DetailChannelRow {
                channel_id,
                name,
                count,
            }
        })
        .collect();

    Ok(EmojiDetailResponse {
        emoji: EmojiMetaDto::from(meta),
        usage,
        count,
        normal_count,
        burst_count,
        messages,
        unique_users,
        share: if scope_count > 0 {
            count as f64 / scope_count as f64
        } else {
            0.0
        },
        timeseries: zero_fill_days(series, day_bounds),
        top_users,
        channels,
    })
}

// ---------------------------------------------------------------------------
// Sticker leaderboard & detail
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct StickerRow {
    pub sticker_id: String,
    pub name: String,
    pub format_type: i64,
    pub source: String,
    pub in_guild: bool,
    pub count: i64,
    pub messages: i64,
    pub unique_users: i64,
    pub share: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StickerListResponse {
    pub items: Vec<StickerRow>,
    pub total: i64,
    pub scope_count: i64,
    pub limit: i64,
    pub offset: i64,
}

pub async fn sticker_leaderboard(
    pool: &SqlitePool,
    scan: &ScanRecord,
    f: &AnalyticsFilter,
) -> Result<StickerListResponse, AppError> {
    let meta = load_sticker_meta(pool, &scan.id).await?;
    let mut qb = QueryBuilder::<Sqlite>::new(
        r#"
        SELECT s.sticker_id, COALESCE(SUM(s.occurrences), 0), COUNT(DISTINCT s.message_id), COUNT(DISTINCT s.author_id)
        FROM sticker_usage s WHERE s.scan_id = 
        "#,
    );
    qb.push_bind(&f.scan_id);
    push_filters(&mut qb, f, "s", FactTable::Sticker);
    qb.push(" GROUP BY s.sticker_id");
    let aggs: Vec<(String, i64, i64, i64)> = qb.build_query_as().fetch_all(pool).await?;

    let mut rows: Vec<StickerRow> = aggs
        .into_iter()
        .map(|(sticker_id, count, messages, unique_users)| {
            let (name, format_type, source, in_guild) = match meta.get(&sticker_id) {
                Some(m) => (m.name.clone(), m.format_type, m.source.clone(), m.in_guild),
                None => (
                    format!("sticker-{sticker_id}"),
                    1,
                    "other".to_string(),
                    false,
                ),
            };
            StickerRow {
                sticker_id,
                name,
                format_type,
                source,
                in_guild,
                count,
                messages,
                unique_users,
                share: 0.0,
            }
        })
        .collect();

    let scope_count: i64 = rows.iter().map(|r| r.count).sum();
    for row in &mut rows {
        row.share = if scope_count > 0 {
            row.count as f64 / scope_count as f64
        } else {
            0.0
        };
    }

    if let Some(q) = &f.q {
        let needle = q.to_lowercase();
        rows.retain(|r| like_contains(&r.name, &needle) || like_contains(&r.sticker_id, &needle));
    }

    let dir = f.sort_dir;
    let name_key = |row: &StickerRow| row.name.to_lowercase();
    match f.sort.as_deref().unwrap_or("count") {
        "messages" => rows.sort_by(|a, b| {
            cmp_dir(a.messages, b.messages, dir)
                .then_with(|| b.count.cmp(&a.count))
                .then_with(|| name_key(a).cmp(&name_key(b)))
        }),
        "unique_users" => rows.sort_by(|a, b| {
            cmp_dir(a.unique_users, b.unique_users, dir)
                .then_with(|| b.count.cmp(&a.count))
                .then_with(|| name_key(a).cmp(&name_key(b)))
        }),
        "source" => rows.sort_by(|a, b| {
            cmp_dir(
                sticker_source_rank(&a.source),
                sticker_source_rank(&b.source),
                dir,
            )
            .then_with(|| b.count.cmp(&a.count))
            .then_with(|| name_key(a).cmp(&name_key(b)))
        }),
        "name" => rows.sort_by(|a, b| {
            cmp_dir(name_key(a), name_key(b), dir).then_with(|| b.count.cmp(&a.count))
        }),
        // Share is proportional to count within a fixed scope, so both sort identically.
        "share" | "count" => rows.sort_by(|a, b| {
            cmp_dir(a.count, b.count, dir).then_with(|| name_key(a).cmp(&name_key(b)))
        }),
        _ => rows.sort_by(|a, b| {
            cmp_dir(a.count, b.count, dir).then_with(|| name_key(a).cmp(&name_key(b)))
        }),
    }

    let total = rows.len() as i64;
    let items: Vec<StickerRow> = rows
        .into_iter()
        .skip(f.offset as usize)
        .take(f.limit as usize)
        .collect();
    Ok(StickerListResponse {
        items,
        total,
        scope_count,
        limit: f.limit,
        offset: f.offset,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct StickerMetaDto {
    pub sticker_id: String,
    pub name: String,
    pub format_type: i64,
    pub source: String,
    pub in_guild: bool,
    pub description: Option<String>,
    pub available: Option<bool>,
}

impl From<&StickerMetaRow> for StickerMetaDto {
    fn from(m: &StickerMetaRow) -> Self {
        Self {
            sticker_id: m.sticker_id.clone(),
            name: m.name.clone(),
            format_type: m.format_type,
            source: m.source.clone(),
            in_guild: m.in_guild,
            description: m.description.clone(),
            available: m.available,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct StickerDetailResponse {
    pub sticker: StickerMetaDto,
    pub count: i64,
    pub messages: i64,
    pub unique_users: i64,
    pub share: f64,
    pub timeseries: Vec<CountPoint>,
    pub top_users: Vec<DetailUserRow>,
    pub channels: Vec<DetailChannelRow>,
}

pub async fn sticker_detail(
    pool: &SqlitePool,
    scan: &ScanRecord,
    f: &AnalyticsFilter,
    sticker_id: &str,
) -> Result<StickerDetailResponse, AppError> {
    sticker_detail_inner(pool, scan, f, sticker_id).await
}

/// Server-inventory sticker detail: like `sticker_detail`, but ignores `emoji_source`
/// (inventory is always server-owned) and only resolves guild-owned inventory stickers.
pub async fn inventory_sticker_detail(
    pool: &SqlitePool,
    scan: &ScanRecord,
    f: &AnalyticsFilter,
    sticker_id: &str,
) -> Result<StickerDetailResponse, AppError> {
    let meta_map = load_sticker_meta(pool, &scan.id).await?;
    let Some(meta) = meta_map.get(sticker_id) else {
        return Err(AppError::NotFound(
            "Sticker not found in this snapshot.".to_string(),
        ));
    };
    if !(meta.in_guild && meta.source == "guild") {
        return Err(AppError::NotFound(
            "Sticker not found in server inventory.".to_string(),
        ));
    }
    let usage_filter = f.without_emoji_source();
    sticker_detail_inner(pool, scan, &usage_filter, sticker_id).await
}

async fn sticker_detail_inner(
    pool: &SqlitePool,
    scan: &ScanRecord,
    f: &AnalyticsFilter,
    sticker_id: &str,
) -> Result<StickerDetailResponse, AppError> {
    let meta_map = load_sticker_meta(pool, &scan.id).await?;
    let Some(meta) = meta_map.get(sticker_id) else {
        return Err(AppError::NotFound(
            "Sticker not found in this snapshot.".to_string(),
        ));
    };
    let day_bounds = snapshot_day_bounds(pool, scan).await?;
    let users = load_user_meta(pool, &scan.id).await?;
    let channels_meta: HashMap<String, ChannelMetaRow> = load_channel_meta(pool, &scan.id)
        .await?
        .into_iter()
        .map(|c| (c.channel_id.clone(), c))
        .collect();

    let mut scope_qb = QueryBuilder::<Sqlite>::new(
        "SELECT COALESCE(SUM(s.occurrences), 0) FROM sticker_usage s WHERE s.scan_id = ",
    );
    scope_qb.push_bind(&f.scan_id);
    push_filters(&mut scope_qb, f, "s", FactTable::Sticker);
    let scope_count: i64 = scope_qb.build_query_scalar().fetch_one(pool).await?;

    let mut agg_qb = QueryBuilder::<Sqlite>::new(
        "SELECT COALESCE(SUM(s.occurrences), 0), COUNT(DISTINCT s.message_id), COUNT(DISTINCT s.author_id) FROM sticker_usage s WHERE s.scan_id = ",
    );
    agg_qb.push_bind(&f.scan_id);
    push_filters(&mut agg_qb, f, "s", FactTable::Sticker);
    agg_qb.push(" AND s.sticker_id = ").push_bind(sticker_id);
    let (count, messages, unique_users): (i64, i64, i64) =
        agg_qb.build_query_as().fetch_one(pool).await?;

    let mut series_qb = QueryBuilder::<Sqlite>::new(
        "SELECT CAST(s.message_ts / 86400000 AS INTEGER) * 86400000 AS bucket, COALESCE(SUM(s.occurrences), 0) FROM sticker_usage s WHERE s.scan_id = ",
    );
    series_qb.push_bind(&f.scan_id);
    push_filters(&mut series_qb, f, "s", FactTable::Sticker);
    series_qb.push(" AND s.sticker_id = ").push_bind(sticker_id);
    series_qb.push(" GROUP BY bucket ORDER BY bucket");
    let series: Vec<(i64, i64)> = series_qb.build_query_as().fetch_all(pool).await?;

    let mut top_qb = QueryBuilder::<Sqlite>::new(
        "SELECT s.author_id, COALESCE(SUM(s.occurrences), 0) AS cnt FROM sticker_usage s WHERE s.scan_id = ",
    );
    top_qb.push_bind(&f.scan_id);
    push_filters(&mut top_qb, f, "s", FactTable::Sticker);
    top_qb.push(" AND s.sticker_id = ").push_bind(sticker_id);
    top_qb.push(" GROUP BY s.author_id ORDER BY cnt DESC, s.author_id LIMIT 10");
    let top_rows: Vec<(String, i64)> = top_qb.build_query_as().fetch_all(pool).await?;
    let top_users = top_rows
        .into_iter()
        .map(|(uid, cnt)| DetailUserRow::from_meta(users.get(&uid), &uid, cnt))
        .collect();

    let mut channel_qb = QueryBuilder::<Sqlite>::new(
        "SELECT s.channel_id, COALESCE(SUM(s.occurrences), 0) AS cnt FROM sticker_usage s WHERE s.scan_id = ",
    );
    channel_qb.push_bind(&f.scan_id);
    push_filters(&mut channel_qb, f, "s", FactTable::Sticker);
    channel_qb
        .push(" AND s.sticker_id = ")
        .push_bind(sticker_id);
    channel_qb.push(" GROUP BY s.channel_id ORDER BY cnt DESC, s.channel_id LIMIT 25");
    let channel_rows: Vec<(String, i64)> = channel_qb.build_query_as().fetch_all(pool).await?;
    let channels = channel_rows
        .into_iter()
        .map(|(channel_id, count)| DetailChannelRow {
            name: channels_meta
                .get(&channel_id)
                .map(|c| c.name.clone())
                .unwrap_or_else(|| format!("channel-{channel_id}")),
            channel_id,
            count,
        })
        .collect();

    Ok(StickerDetailResponse {
        sticker: StickerMetaDto::from(meta),
        count,
        messages,
        unique_users,
        share: if scope_count > 0 {
            count as f64 / scope_count as f64
        } else {
            0.0
        },
        timeseries: zero_fill_days(series, day_bounds),
        top_users,
        channels,
    })
}

// ---------------------------------------------------------------------------
// Members leaderboard
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct MemberUser {
    pub id: String,
    pub username: String,
    pub global_name: Option<String>,
    pub avatar: Option<String>,
    pub is_bot: bool,
    pub is_webhook: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MemberRow {
    pub user: MemberUser,
    pub emoji_occurrences: i64,
    pub emoji_messages: i64,
    pub reaction_adds: i64,
    pub normal_reactions: i64,
    pub super_reactions: i64,
    pub sticker_sends: i64,
    pub total_actions: i64,
    /// Messages this member authored in the active date/channel scope (independent of the
    /// emoji source and reaction kind filters).
    pub messages_sent: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MemberListResponse {
    pub items: Vec<MemberRow>,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
}

fn blank_member_row(meta: Option<&UserMetaRow>, user_id: &str) -> MemberRow {
    let user = match meta {
        Some(u) => MemberUser {
            id: u.user_id.clone(),
            username: u.username.clone(),
            global_name: u.global_name.clone(),
            avatar: u.avatar.clone(),
            is_bot: u.is_bot,
            is_webhook: u.is_webhook,
        },
        None => MemberUser {
            id: user_id.to_string(),
            username: format!("user-{user_id}"),
            global_name: None,
            avatar: None,
            is_bot: false,
            is_webhook: false,
        },
    };
    MemberRow {
        user,
        emoji_occurrences: 0,
        emoji_messages: 0,
        reaction_adds: 0,
        normal_reactions: 0,
        super_reactions: 0,
        sticker_sends: 0,
        total_actions: 0,
        messages_sent: 0,
    }
}

pub async fn member_leaderboard(
    pool: &SqlitePool,
    scan: &ScanRecord,
    f: &AnalyticsFilter,
) -> Result<MemberListResponse, AppError> {
    let users = load_user_meta(pool, &scan.id).await?;
    let mut map: HashMap<String, MemberRow> = HashMap::new();

    let mut emoji_qb = QueryBuilder::<Sqlite>::new(
        "SELECT m.author_id, COALESCE(SUM(m.occurrences), 0) AS cnt, COUNT(DISTINCT m.message_id) AS msgs FROM message_emoji_usage m WHERE m.scan_id = ",
    );
    emoji_qb.push_bind(&f.scan_id);
    push_filters(&mut emoji_qb, f, "m", FactTable::MessageEmoji);
    emoji_qb.push(" GROUP BY m.author_id");
    let emoji_rows: Vec<(String, i64, i64)> = emoji_qb.build_query_as().fetch_all(pool).await?;
    for (uid, cnt, msgs) in emoji_rows {
        let row = map
            .entry(uid.clone())
            .or_insert_with(|| blank_member_row(users.get(&uid), &uid));
        row.emoji_occurrences += cnt;
        row.emoji_messages += msgs;
    }

    let mut sticker_qb = QueryBuilder::<Sqlite>::new(
        "SELECT s.author_id, COALESCE(SUM(s.occurrences), 0) FROM sticker_usage s WHERE s.scan_id = ",
    );
    sticker_qb.push_bind(&f.scan_id);
    push_filters(&mut sticker_qb, f, "s", FactTable::Sticker);
    sticker_qb.push(" GROUP BY s.author_id");
    let sticker_rows: Vec<(String, i64)> = sticker_qb.build_query_as().fetch_all(pool).await?;
    for (uid, cnt) in sticker_rows {
        let row = map
            .entry(uid.clone())
            .or_insert_with(|| blank_member_row(users.get(&uid), &uid));
        row.sticker_sends += cnt;
    }

    let mut reaction_qb = QueryBuilder::<Sqlite>::new(
        r#"
        SELECT r.reactor_id, COUNT(*),
               COALESCE(SUM(CASE WHEN r.reaction_type = 0 THEN 1 ELSE 0 END), 0),
               COALESCE(SUM(CASE WHEN r.reaction_type = 1 THEN 1 ELSE 0 END), 0)
        FROM reaction_reactors r WHERE r.scan_id = 
        "#,
    );
    reaction_qb.push_bind(&f.scan_id);
    push_filters(&mut reaction_qb, f, "r", FactTable::Reaction);
    reaction_qb.push(" GROUP BY r.reactor_id");
    let reaction_rows: Vec<(String, i64, i64, i64)> =
        reaction_qb.build_query_as().fetch_all(pool).await?;
    for (uid, total, normal, burst) in reaction_rows {
        let row = map
            .entry(uid.clone())
            .or_insert_with(|| blank_member_row(users.get(&uid), &uid));
        row.reaction_adds += total;
        row.normal_reactions += normal;
        row.super_reactions += burst;
    }

    // Total messages authored by each active member. Only members already present from
    // emote/reaction/sticker activity are annotated; this is context, not an extra member list.
    let message_filter = f.for_messages();
    let mut message_qb = QueryBuilder::<Sqlite>::new(
        "SELECT msg.author_id, COUNT(*) FROM scan_messages msg WHERE msg.scan_id = ",
    );
    message_qb.push_bind(&f.scan_id);
    push_filters(
        &mut message_qb,
        &message_filter,
        "msg",
        FactTable::MessageEmoji,
    );
    message_qb.push(" GROUP BY msg.author_id");
    let message_rows: Vec<(String, i64)> = message_qb.build_query_as().fetch_all(pool).await?;
    for (uid, count) in message_rows {
        if let Some(row) = map.get_mut(&uid) {
            row.messages_sent = count;
        }
    }

    let mut rows: Vec<MemberRow> = map.into_values().collect();
    for row in &mut rows {
        row.total_actions = row.emoji_occurrences + row.reaction_adds + row.sticker_sends;
    }

    if let Some(q) = &f.q {
        let needle = q.to_lowercase();
        rows.retain(|r| {
            like_contains(&r.user.username, &needle)
                || r.user
                    .global_name
                    .as_deref()
                    .map(|n| like_contains(n, &needle))
                    .unwrap_or(false)
                || like_contains(&r.user.id, &needle)
        });
    }

    let display_key = |r: &MemberRow| {
        r.user
            .global_name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| r.user.username.clone())
            .to_lowercase()
    };
    let dir = f.sort_dir;
    match f.sort.as_deref().unwrap_or("total_actions") {
        "emoji" => rows.sort_by(|a, b| {
            cmp_dir(a.emoji_occurrences, b.emoji_occurrences, dir)
                .then_with(|| b.total_actions.cmp(&a.total_actions))
                .then_with(|| display_key(a).cmp(&display_key(b)))
        }),
        "reactions" => rows.sort_by(|a, b| {
            cmp_dir(a.reaction_adds, b.reaction_adds, dir)
                .then_with(|| b.total_actions.cmp(&a.total_actions))
                .then_with(|| display_key(a).cmp(&display_key(b)))
        }),
        "stickers" => rows.sort_by(|a, b| {
            cmp_dir(a.sticker_sends, b.sticker_sends, dir)
                .then_with(|| b.total_actions.cmp(&a.total_actions))
                .then_with(|| display_key(a).cmp(&display_key(b)))
        }),
        "messages" => rows.sort_by(|a, b| {
            cmp_dir(a.messages_sent, b.messages_sent, dir)
                .then_with(|| b.total_actions.cmp(&a.total_actions))
                .then_with(|| display_key(a).cmp(&display_key(b)))
        }),
        "name" => rows.sort_by(|a, b| {
            cmp_dir(display_key(a), display_key(b), dir)
                .then_with(|| b.total_actions.cmp(&a.total_actions))
                .then_with(|| a.user.id.cmp(&b.user.id))
        }),
        _ => rows.sort_by(|a, b| {
            cmp_dir(a.total_actions, b.total_actions, dir)
                .then_with(|| b.emoji_occurrences.cmp(&a.emoji_occurrences))
                .then_with(|| display_key(a).cmp(&display_key(b)))
        }),
    }

    let total = rows.len() as i64;
    let items: Vec<MemberRow> = rows
        .into_iter()
        .skip(f.offset as usize)
        .take(f.limit as usize)
        .collect();
    Ok(MemberListResponse {
        items,
        total,
        limit: f.limit,
        offset: f.offset,
    })
}

// ---------------------------------------------------------------------------
// Channel breakdown
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct ChannelRow {
    pub channel_id: String,
    pub name: String,
    pub kind: String,
    pub parent_id: Option<String>,
    pub parent_name: Option<String>,
    pub is_thread: bool,
    pub emoji_occurrences: i64,
    pub reaction_adds: i64,
    pub sticker_sends: i64,
    pub total_actions: i64,
    pub unique_members: i64,
    /// Messages sent in this channel in the active date/author scope (independent of the
    /// emoji source and reaction kind filters).
    pub messages_sent: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChannelListResponse {
    pub items: Vec<ChannelRow>,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
}

pub async fn channel_breakdown(
    pool: &SqlitePool,
    scan: &ScanRecord,
    f: &AnalyticsFilter,
) -> Result<ChannelListResponse, AppError> {
    let meta = load_channel_meta(pool, &scan.id).await?;

    let mut emoji_qb = QueryBuilder::<Sqlite>::new(
        "SELECT m.channel_id, COALESCE(SUM(m.occurrences), 0) FROM message_emoji_usage m WHERE m.scan_id = ",
    );
    emoji_qb.push_bind(&f.scan_id);
    push_filters(&mut emoji_qb, f, "m", FactTable::MessageEmoji);
    emoji_qb.push(" GROUP BY m.channel_id");
    let emoji_map: HashMap<String, i64> = emoji_qb
        .build_query_as::<(String, i64)>()
        .fetch_all(pool)
        .await?
        .into_iter()
        .collect();

    let mut sticker_qb = QueryBuilder::<Sqlite>::new(
        "SELECT s.channel_id, COALESCE(SUM(s.occurrences), 0) FROM sticker_usage s WHERE s.scan_id = ",
    );
    sticker_qb.push_bind(&f.scan_id);
    push_filters(&mut sticker_qb, f, "s", FactTable::Sticker);
    sticker_qb.push(" GROUP BY s.channel_id");
    let sticker_map: HashMap<String, i64> = sticker_qb
        .build_query_as::<(String, i64)>()
        .fetch_all(pool)
        .await?
        .into_iter()
        .collect();

    let mut reaction_qb = QueryBuilder::<Sqlite>::new(
        "SELECT r.channel_id, COUNT(*) FROM reaction_reactors r WHERE r.scan_id = ",
    );
    reaction_qb.push_bind(&f.scan_id);
    push_filters(&mut reaction_qb, f, "r", FactTable::Reaction);
    reaction_qb.push(" GROUP BY r.channel_id");
    let reaction_map: HashMap<String, i64> = reaction_qb
        .build_query_as::<(String, i64)>()
        .fetch_all(pool)
        .await?
        .into_iter()
        .collect();

    // Total messages sent per channel (all included messages, not only messages with emote facts).
    let message_filter = f.for_messages();
    let mut message_qb = QueryBuilder::<Sqlite>::new(
        "SELECT msg.channel_id, COUNT(*) FROM scan_messages msg WHERE msg.scan_id = ",
    );
    message_qb.push_bind(&f.scan_id);
    push_filters(
        &mut message_qb,
        &message_filter,
        "msg",
        FactTable::MessageEmoji,
    );
    message_qb.push(" GROUP BY msg.channel_id");
    let message_map: HashMap<String, i64> = message_qb
        .build_query_as::<(String, i64)>()
        .fetch_all(pool)
        .await?
        .into_iter()
        .collect();

    // Distinct users per channel across all usage types.
    let mut users_qb = QueryBuilder::<Sqlite>::new("SELECT channel_id, uid FROM (");
    users_qb
        .push("SELECT m.channel_id AS channel_id, m.author_id AS uid FROM message_emoji_usage m WHERE m.scan_id = ")
        .push_bind(&f.scan_id);
    push_filters(&mut users_qb, f, "m", FactTable::MessageEmoji);
    users_qb
        .push(" UNION SELECT s.channel_id, s.author_id FROM sticker_usage s WHERE s.scan_id = ")
        .push_bind(&f.scan_id);
    push_filters(&mut users_qb, f, "s", FactTable::Sticker);
    users_qb
        .push(
            " UNION SELECT r.channel_id, r.reactor_id FROM reaction_reactors r WHERE r.scan_id = ",
        )
        .push_bind(&f.scan_id);
    push_filters(&mut users_qb, f, "r", FactTable::Reaction);
    users_qb.push(")");
    let mut channel_users: HashMap<String, HashSet<String>> = HashMap::new();
    for (channel_id, uid) in users_qb
        .build_query_as::<(String, String)>()
        .fetch_all(pool)
        .await?
    {
        channel_users.entry(channel_id).or_default().insert(uid);
    }

    let mut rows: Vec<ChannelRow> = meta
        .into_iter()
        .filter(|c| c.status == "done")
        .filter(|c| match &f.channel_ids {
            Some(ids) => ids.iter().any(|id| id == &c.channel_id),
            None => true,
        })
        .map(|c| {
            let emoji_occurrences = emoji_map.get(&c.channel_id).copied().unwrap_or(0);
            let reaction_adds = reaction_map.get(&c.channel_id).copied().unwrap_or(0);
            let sticker_sends = sticker_map.get(&c.channel_id).copied().unwrap_or(0);
            let unique_members = channel_users
                .get(&c.channel_id)
                .map(|set| set.len() as i64)
                .unwrap_or(0);
            let messages_sent = message_map.get(&c.channel_id).copied().unwrap_or(0);
            ChannelRow {
                channel_id: c.channel_id,
                name: c.name,
                kind: c.kind,
                parent_id: c.parent_id,
                parent_name: c.parent_name,
                is_thread: c.is_thread,
                emoji_occurrences,
                reaction_adds,
                sticker_sends,
                total_actions: emoji_occurrences + reaction_adds + sticker_sends,
                unique_members,
                messages_sent,
            }
        })
        .collect();

    if let Some(q) = &f.q {
        let needle = q.to_lowercase();
        rows.retain(|r| like_contains(&r.name, &needle) || like_contains(&r.kind, &needle));
    }

    let name_of = |r: &ChannelRow| r.name.to_lowercase();
    let dir = f.sort_dir;
    match f.sort.as_deref().unwrap_or("total_actions") {
        "emoji" => rows.sort_by(|a, b| {
            cmp_dir(a.emoji_occurrences, b.emoji_occurrences, dir)
                .then_with(|| name_of(a).cmp(&name_of(b)))
        }),
        "reactions" => rows.sort_by(|a, b| {
            cmp_dir(a.reaction_adds, b.reaction_adds, dir).then_with(|| name_of(a).cmp(&name_of(b)))
        }),
        "stickers" => rows.sort_by(|a, b| {
            cmp_dir(a.sticker_sends, b.sticker_sends, dir).then_with(|| name_of(a).cmp(&name_of(b)))
        }),
        "unique_members" => rows.sort_by(|a, b| {
            cmp_dir(a.unique_members, b.unique_members, dir)
                .then_with(|| name_of(a).cmp(&name_of(b)))
        }),
        "messages" => rows.sort_by(|a, b| {
            cmp_dir(a.messages_sent, b.messages_sent, dir)
                .then_with(|| b.total_actions.cmp(&a.total_actions))
                .then_with(|| name_of(a).cmp(&name_of(b)))
        }),
        "name" => rows.sort_by(|a, b| {
            cmp_dir(name_of(a), name_of(b), dir).then_with(|| b.total_actions.cmp(&a.total_actions))
        }),
        _ => rows.sort_by(|a, b| {
            cmp_dir(a.total_actions, b.total_actions, dir).then_with(|| name_of(a).cmp(&name_of(b)))
        }),
    }

    let total = rows.len() as i64;
    let items: Vec<ChannelRow> = rows
        .into_iter()
        .skip(f.offset as usize)
        .take(f.limit as usize)
        .collect();

    Ok(ChannelListResponse {
        items,
        total,
        limit: f.limit,
        offset: f.offset,
    })
}

// ---------------------------------------------------------------------------
// Inventory (unused server emoji and stickers)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct InventoryEmojiRow {
    pub emoji_key: String,
    pub name: Option<String>,
    pub display: String,
    pub custom_emoji_id: Option<String>,
    pub animated: bool,
    pub available: Option<bool>,
    pub message_occurrences: i64,
    pub reaction_adds: i64,
    pub total_uses: i64,
    pub used: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct InventoryStickerRow {
    pub sticker_id: String,
    pub name: String,
    pub format_type: i64,
    pub available: Option<bool>,
    pub sends: i64,
    pub used: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct InventoryResponse {
    pub emojis: Vec<InventoryEmojiRow>,
    pub stickers: Vec<InventoryStickerRow>,
}

pub async fn inventory(
    pool: &SqlitePool,
    scan: &ScanRecord,
    f: &AnalyticsFilter,
) -> Result<InventoryResponse, AppError> {
    let emoji_meta = load_emoji_meta(pool, &scan.id).await?;
    let sticker_meta = load_sticker_meta(pool, &scan.id).await?;
    // The inventory always lists server-owned assets, so the emoji source filter is not
    // applied here: a server emoji is not "unused" merely because the dashboard is scoped to
    // external or Unicode emoji. All other filters (dates, channels, author scope, reaction
    // kind) still shape the usage counts.
    let usage_filter = f.without_emoji_source();

    let mut msg_qb = QueryBuilder::<Sqlite>::new(
        "SELECT m.emoji_key, COALESCE(SUM(m.occurrences), 0) FROM message_emoji_usage m WHERE m.scan_id = ",
    );
    msg_qb.push_bind(&f.scan_id);
    push_filters(&mut msg_qb, &usage_filter, "m", FactTable::MessageEmoji);
    msg_qb.push(" GROUP BY m.emoji_key");
    let message_usage: HashMap<String, i64> = msg_qb
        .build_query_as::<(String, i64)>()
        .fetch_all(pool)
        .await?
        .into_iter()
        .collect();

    let mut react_qb = QueryBuilder::<Sqlite>::new(
        "SELECT r.emoji_key, COUNT(*) FROM reaction_reactors r WHERE r.scan_id = ",
    );
    react_qb.push_bind(&f.scan_id);
    push_filters(&mut react_qb, &usage_filter, "r", FactTable::Reaction);
    react_qb.push(" GROUP BY r.emoji_key");
    let reaction_usage: HashMap<String, i64> = react_qb
        .build_query_as::<(String, i64)>()
        .fetch_all(pool)
        .await?
        .into_iter()
        .collect();

    let mut sticker_qb = QueryBuilder::<Sqlite>::new(
        "SELECT s.sticker_id, COALESCE(SUM(s.occurrences), 0) FROM sticker_usage s WHERE s.scan_id = ",
    );
    sticker_qb.push_bind(&f.scan_id);
    push_filters(&mut sticker_qb, &usage_filter, "s", FactTable::Sticker);
    sticker_qb.push(" GROUP BY s.sticker_id");
    let sticker_usage: HashMap<String, i64> = sticker_qb
        .build_query_as::<(String, i64)>()
        .fetch_all(pool)
        .await?
        .into_iter()
        .collect();

    let mut emojis: Vec<InventoryEmojiRow> = emoji_meta
        .values()
        .filter(|m| m.in_guild && m.source == "guild")
        .map(|m| {
            let message_occurrences = message_usage.get(&m.emoji_key).copied().unwrap_or(0);
            let reaction_adds = reaction_usage.get(&m.emoji_key).copied().unwrap_or(0);
            let total_uses = message_occurrences + reaction_adds;
            InventoryEmojiRow {
                emoji_key: m.emoji_key.clone(),
                name: m.name.clone(),
                display: m.display.clone(),
                custom_emoji_id: m.custom_emoji_id.clone(),
                animated: m.animated,
                available: m.available,
                message_occurrences,
                reaction_adds,
                total_uses,
                used: total_uses > 0,
            }
        })
        .collect();
    emojis.sort_by(|a, b| {
        a.total_uses
            .cmp(&b.total_uses)
            .then_with(|| a.display.to_lowercase().cmp(&b.display.to_lowercase()))
    });

    let mut stickers: Vec<InventoryStickerRow> = sticker_meta
        .values()
        .filter(|m| m.in_guild && m.source == "guild")
        .map(|m| {
            let sends = sticker_usage.get(&m.sticker_id).copied().unwrap_or(0);
            InventoryStickerRow {
                sticker_id: m.sticker_id.clone(),
                name: m.name.clone(),
                format_type: m.format_type,
                available: m.available,
                sends,
                used: sends > 0,
            }
        })
        .collect();
    stickers.sort_by(|a, b| {
        a.sends
            .cmp(&b.sends)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    Ok(InventoryResponse { emojis, stickers })
}
