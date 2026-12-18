use std::collections::{HashMap, HashSet};

use tokio_util::sync::CancellationToken;

use crate::db::now_ms;
use crate::discord::models::{
    CHANNEL_GUILD_ANNOUNCEMENT, CHANNEL_GUILD_CATEGORY, CHANNEL_GUILD_FORUM, CHANNEL_GUILD_MEDIA,
    CHANNEL_GUILD_TEXT, DiscordChannel, DiscordEmoji, DiscordSticker, channel_kind_name,
    is_message_root_channel, is_thread, is_thread_container,
};
use crate::state::AppState;

use super::ScanRecord;

#[derive(Debug, Clone)]
struct ChannelPlan {
    channel_id: String,
    name: String,
    kind: String,
    parent_id: Option<String>,
    parent_name: Option<String>,
    is_thread: bool,
    position: i64,
}

#[derive(Debug, Clone)]
struct ParentInfo {
    id: String,
    name: String,
}

struct Warning {
    channel_id: Option<String>,
    code: &'static str,
    message: String,
}

fn add_warning(
    warnings: &mut Vec<Warning>,
    channel_id: Option<&str>,
    code: &'static str,
    message: String,
) {
    warnings.push(Warning {
        channel_id: channel_id.map(ToOwned::to_owned),
        code,
        message,
    });
}

fn can_have_threads(kind: i64) -> bool {
    matches!(
        kind,
        CHANNEL_GUILD_TEXT | CHANNEL_GUILD_ANNOUNCEMENT | CHANNEL_GUILD_FORUM | CHANNEL_GUILD_MEDIA
    )
}

fn plan_for_thread(
    thread: &DiscordChannel,
    fallback_parent_id: Option<&str>,
    parents: &HashMap<String, ParentInfo>,
    seen: &mut HashSet<String>,
    plans: &mut Vec<ChannelPlan>,
) {
    if !is_thread(thread.kind) || seen.contains(&thread.id) {
        return;
    }
    let parent_id = thread
        .parent_id
        .as_deref()
        .or(fallback_parent_id)
        .map(ToOwned::to_owned);
    let Some(parent_id) = parent_id else { return };
    let Some(parent) = parents.get(&parent_id) else {
        return;
    };
    seen.insert(thread.id.clone());
    let position = plans.len() as i64;
    plans.push(ChannelPlan {
        channel_id: thread.id.clone(),
        name: thread
            .name
            .clone()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| format!("thread-{}", thread.id)),
        kind: "thread".to_string(),
        parent_id: Some(parent_id),
        parent_name: Some(parent.name.clone()),
        is_thread: true,
        position,
    });
}

pub async fn discover_and_store(
    state: &AppState,
    scan: &ScanRecord,
    token: &CancellationToken,
) -> anyhow::Result<()> {
    if token.is_cancelled() {
        return Ok(());
    }
    let options = scan.options()?;
    let selected: Option<HashSet<String>> = match &options.channel_ids {
        Some(ids) => {
            if ids.is_empty() {
                anyhow::bail!("No channels were selected for this scan.");
            }
            Some(ids.iter().cloned().collect())
        }
        None => None,
    };

    let guild_channels = state
        .discord
        .get_guild_channels(&scan.guild_id)
        .await
        .map_err(|e| anyhow::anyhow!("Could not load server channels: {}", e.summary()))?;

    let categories: HashMap<String, String> = guild_channels
        .iter()
        .filter(|c| c.kind == CHANNEL_GUILD_CATEGORY)
        .map(|c| {
            (
                c.id.clone(),
                c.name.clone().unwrap_or_else(|| "Category".to_string()),
            )
        })
        .collect();

    let accessible_root_ids: HashSet<String> = guild_channels
        .iter()
        .filter(|c| is_message_root_channel(c.kind))
        .map(|c| c.id.clone())
        .collect();

    let mut warnings: Vec<Warning> = Vec::new();
    if let Some(selected) = &selected {
        let missing = selected
            .iter()
            .filter(|id| !accessible_root_ids.contains(*id))
            .count();
        if missing > 0 {
            add_warning(
                &mut warnings,
                None,
                "scope_channels_unavailable",
                format!(
                    "{missing} selected channel(s) are not accessible to the bot and were skipped."
                ),
            );
        }
    }

    let mut plans: Vec<ChannelPlan> = Vec::new();
    let mut parents: HashMap<String, ParentInfo> = HashMap::new();
    let mut seen_threads: HashSet<String> = HashSet::new();

    for channel in guild_channels
        .iter()
        .filter(|c| is_message_root_channel(c.kind))
    {
        if let Some(selected) = &selected
            && !selected.contains(&channel.id)
        {
            continue;
        }
        let name = channel
            .name
            .clone()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| format!("channel-{}", channel.id));
        let category_name = channel
            .parent_id
            .as_ref()
            .and_then(|id| categories.get(id).cloned());

        if can_have_threads(channel.kind) {
            parents.insert(
                channel.id.clone(),
                ParentInfo {
                    id: channel.id.clone(),
                    name: name.clone(),
                },
            );
        }

        if is_thread_container(channel.kind) {
            // Forums and media channels only hold threads; they have no messages of their own.
            continue;
        }

        let position = plans.len() as i64;
        plans.push(ChannelPlan {
            channel_id: channel.id.clone(),
            name,
            kind: channel_kind_name(channel.kind).to_string(),
            parent_id: channel.parent_id.clone(),
            parent_name: category_name,
            is_thread: false,
            position,
        });
    }

    let mut thread_order: Vec<ParentInfo> = parents.values().cloned().collect();
    thread_order.sort_by(|a, b| a.id.cmp(&b.id));

    if options.include_threads && !token.is_cancelled() {
        // Active threads (public, announcement, and private threads the bot can view).
        match state.discord.get_active_threads(&scan.guild_id).await {
            Ok(active) => {
                for thread in &active.threads {
                    plan_for_thread(thread, None, &parents, &mut seen_threads, &mut plans);
                }
            }
            Err(err) => add_warning(
                &mut warnings,
                None,
                "active_threads_unavailable",
                format!("Could not list active threads: {}", err.summary()),
            ),
        }

        // Archived public threads under each selected parent channel.
        for parent in &thread_order {
            if token.is_cancelled() {
                break;
            }
            let mut before: Option<String> = None;
            let mut pages = 0usize;
            loop {
                pages += 1;
                if pages > 1000 {
                    add_warning(
                        &mut warnings,
                        Some(&parent.id),
                        "archived_threads_truncated",
                        format!(
                            "Archived thread listing for #{} exceeded 1000 pages and was truncated.",
                            parent.name
                        ),
                    );
                    break;
                }
                match state
                    .discord
                    .get_archived_public_threads(&parent.id, before.as_deref())
                    .await
                {
                    Ok(page) => {
                        let page_len = page.threads.len();
                        let next_before = page
                            .threads
                            .last()
                            .and_then(|t| t.thread_metadata.as_ref())
                            .and_then(|m| m.archive_timestamp.clone());
                        for thread in &page.threads {
                            plan_for_thread(
                                thread,
                                Some(&parent.id),
                                &parents,
                                &mut seen_threads,
                                &mut plans,
                            );
                        }
                        if !page.has_more || page_len == 0 {
                            break;
                        }
                        match next_before {
                            Some(next) if before.as_deref() != Some(next.as_str()) => {
                                before = Some(next);
                            }
                            _ => break,
                        }
                    }
                    Err(err) => {
                        // Some channel types (or missing history permissions) cannot list archived threads.
                        add_warning(
                            &mut warnings,
                            Some(&parent.id),
                            "archived_threads_unavailable",
                            format!(
                                "Could not list archived public threads in #{}: {}",
                                parent.name,
                                err.summary()
                            ),
                        );
                        break;
                    }
                }
            }
        }
    }

    if token.is_cancelled() {
        return Ok(());
    }
    if plans.is_empty() {
        anyhow::bail!("No accessible message channels or threads matched this scan.");
    }

    // Inventories are helpful for unused emoji/sticker detection, but failure is non-fatal.
    let emojis: Vec<DiscordEmoji> = match state.discord.get_guild_emojis(&scan.guild_id).await {
        Ok(e) => e,
        Err(err) => {
            add_warning(
                &mut warnings,
                None,
                "emoji_inventory_unavailable",
                format!(
                    "Could not load the server emoji inventory: {}",
                    err.summary()
                ),
            );
            Vec::new()
        }
    };
    let stickers: Vec<DiscordSticker> = match state.discord.get_guild_stickers(&scan.guild_id).await
    {
        Ok(s) => s,
        Err(err) => {
            add_warning(
                &mut warnings,
                None,
                "sticker_inventory_unavailable",
                format!(
                    "Could not load the server sticker inventory: {}",
                    err.summary()
                ),
            );
            Vec::new()
        }
    };

    if token.is_cancelled() {
        return Ok(());
    }

    let _lock = state.scan_write_lock.lock().await;
    let now = now_ms();
    let mut tx = state.db.begin().await?;

    for emoji in &emojis {
        let (Some(id), Some(name)) = (emoji.id.as_deref(), emoji.name.as_deref()) else {
            continue;
        };
        if id.is_empty() || name.is_empty() {
            continue;
        }
        let key = format!("custom:{id}");
        sqlx::query(
            r#"
            INSERT OR IGNORE INTO scan_emojis
                (scan_id, emoji_key, kind, custom_emoji_id, name, display, animated, source, in_guild, available)
            VALUES (?, ?, 'custom', ?, ?, ?, ?, 'guild', 1, ?)
            "#,
        )
        .bind(&scan.id)
        .bind(&key)
        .bind(id)
        .bind(name)
        .bind(name)
        .bind(emoji.animated.unwrap_or(false))
        .bind(emoji.available)
        .execute(&mut *tx)
        .await?;
    }

    for sticker in &stickers {
        if sticker.id.is_empty() {
            continue;
        }
        let name = if sticker.name.trim().is_empty() {
            format!("sticker-{}", sticker.id)
        } else {
            sticker.name.clone()
        };
        sqlx::query(
            r#"
            INSERT OR IGNORE INTO scan_stickers
                (scan_id, sticker_id, name, format_type, source, in_guild, description, available)
            VALUES (?, ?, ?, ?, 'guild', 1, ?, ?)
            "#,
        )
        .bind(&scan.id)
        .bind(&sticker.id)
        .bind(&name)
        .bind(sticker.format_type.unwrap_or(1))
        .bind(&sticker.description)
        .bind(sticker.available)
        .execute(&mut *tx)
        .await?;
    }

    for plan in &plans {
        sqlx::query(
            r#"
            INSERT INTO scan_channels
                (scan_id, channel_id, name, kind, parent_id, parent_name, is_thread, position, status)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'pending')
            ON CONFLICT(scan_id, channel_id) DO NOTHING
            "#,
        )
        .bind(&scan.id)
        .bind(&plan.channel_id)
        .bind(&plan.name)
        .bind(&plan.kind)
        .bind(&plan.parent_id)
        .bind(&plan.parent_name)
        .bind(plan.is_thread)
        .bind(plan.position)
        .execute(&mut *tx)
        .await?;
    }

    for warning in &warnings {
        sqlx::query(
            "INSERT INTO scan_warnings (scan_id, channel_id, code, message, created_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&scan.id)
        .bind(&warning.channel_id)
        .bind(warning.code)
        .bind(&warning.message)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    }

    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM scan_channels WHERE scan_id = ?")
        .bind(&scan.id)
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query("UPDATE scans SET channels_total = ? WHERE id = ?")
        .bind(total)
        .bind(&scan.id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    tracing::info!(
        scan_id = %scan.id,
        channels = total,
        inventory_emojis = emojis.len(),
        inventory_stickers = stickers.len(),
        warnings = warnings.len(),
        "scan discovery completed"
    );
    Ok(())
}
