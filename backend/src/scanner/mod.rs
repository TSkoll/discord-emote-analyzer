pub mod discovery;
pub mod manager;
pub mod worker;

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use tokio_util::sync::CancellationToken;

use crate::db::now_ms;
use crate::state::AppState;

pub use manager::ScanManager;

const DISCORD_EPOCH_MS: i64 = 1_420_070_400_000;

/// Generate a Discord snowflake for a timestamp in milliseconds. Used as a `before`
/// cursor to skip messages newer than the snapshot cutoff or date filter.
pub fn snowflake_from_ms(ms: i64) -> String {
    if ms <= DISCORD_EPOCH_MS {
        return "0".to_string();
    }
    let value: u128 = ((ms - DISCORD_EPOCH_MS) as u128) << 22;
    value.to_string()
}

#[derive(Debug, Clone, FromRow)]
pub struct ScanRecord {
    pub id: String,
    pub guild_id: String,
    pub guild_name: String,
    pub guild_icon: Option<String>,
    pub created_by_user_id: String,
    pub status: String,
    pub cutoff_at: i64,
    pub date_from: Option<i64>,
    pub date_to: Option<i64>,
    pub include_threads: bool,
    pub channel_ids_json: Option<String>,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
    pub error: Option<String>,
    pub channels_total: i64,
    pub channels_done: i64,
    pub channels_skipped: i64,
    pub channels_failed: i64,
    pub messages_scanned: i64,
    pub messages_included: i64,
    pub emoji_occurrences: i64,
    pub reaction_adds: i64,
    pub stickers_sent: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanOptions {
    pub date_from: Option<i64>,
    pub date_to: Option<i64>,
    pub include_threads: bool,
    pub channel_ids: Option<Vec<String>>,
}

impl ScanRecord {
    pub fn options(&self) -> anyhow::Result<ScanOptions> {
        let channel_ids = match self.channel_ids_json.as_deref() {
            Some(raw) => Some(serde_json::from_str::<Vec<String>>(raw)?),
            None => None,
        };
        Ok(ScanOptions {
            date_from: self.date_from,
            date_to: self.date_to,
            include_threads: self.include_threads,
            channel_ids,
        })
    }

    /// Effective upper timestamp boundary for the scan (inclusive).
    pub fn effective_end_ms(&self) -> i64 {
        match self.date_to {
            Some(date_to) => date_to.min(self.cutoff_at),
            None => self.cutoff_at,
        }
    }
}

pub async fn load_scan(
    pool: &sqlx::SqlitePool,
    scan_id: &str,
) -> Result<Option<ScanRecord>, sqlx::Error> {
    sqlx::query_as::<_, ScanRecord>("SELECT * FROM scans WHERE id = ?")
        .bind(scan_id)
        .fetch_optional(pool)
        .await
}

/// Called once on backend startup: any scan left queued/running by a previous process
/// becomes resumable, and channels that were mid-flight return to the pending queue.
pub async fn recover_interrupted_scans(pool: &sqlx::SqlitePool) -> anyhow::Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        "UPDATE scan_channels SET status = 'pending', error = NULL, skip_reason = NULL, started_at = NULL, finished_at = NULL WHERE status = 'running'",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE scans SET status = 'interrupted', error = NULL, finished_at = NULL WHERE status IN ('queued', 'running')",
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

struct ActiveScanGuard {
    state: AppState,
    scan_id: String,
}

impl Drop for ActiveScanGuard {
    fn drop(&mut self) {
        self.state.scans.release(&self.scan_id);
    }
}

/// Background entry point for a scan. The scan slot must already have been reserved in
/// `state.scans` and `token` is the slot's cancellation token.
pub async fn run_scan(state: AppState, scan_id: String, token: CancellationToken) {
    let _guard = ActiveScanGuard {
        state: state.clone(),
        scan_id: scan_id.clone(),
    };

    if let Err(err) = run_scan_inner(&state, &scan_id, &token).await {
        tracing::error!(scan_id = %scan_id, error = ?err, "scan failed");
        let message = format!("{err:#}");
        let message: String = message.chars().take(500).collect();
        if let Err(mark_err) = mark_scan_failed(&state, &scan_id, &message).await {
            tracing::error!(scan_id = %scan_id, error = ?mark_err, "failed to mark scan as failed");
        }
    } else if !token.is_cancelled() {
        tracing::info!(scan_id = %scan_id, "scan completed");
    }
}

async fn mark_scan_failed(state: &AppState, scan_id: &str, error: &str) -> anyhow::Result<()> {
    let _lock = state.scan_write_lock.lock().await;
    let now = now_ms();
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "UPDATE scan_channels SET status = 'pending', error = NULL, started_at = NULL, finished_at = NULL WHERE scan_id = ? AND status = 'running'",
    )
    .bind(scan_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE scans SET status = 'failed', error = ?, finished_at = ? WHERE id = ?")
        .bind(error)
        .bind(now)
        .bind(scan_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

async fn run_scan_inner(
    state: &AppState,
    scan_id: &str,
    token: &CancellationToken,
) -> anyhow::Result<()> {
    let scan = load_scan(&state.db, scan_id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("scan not found"))?;
    if scan.status == "completed" {
        return Ok(());
    }

    {
        let _lock = state.scan_write_lock.lock().await;
        let now = now_ms();
        let mut tx = state.db.begin().await?;
        sqlx::query(
            "UPDATE scan_channels SET status = 'pending', error = NULL, skip_reason = NULL, started_at = NULL, finished_at = NULL WHERE scan_id = ? AND status = 'running'",
        )
        .bind(scan_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE scans SET status = 'running', started_at = COALESCE(started_at, ?), finished_at = NULL, error = NULL WHERE id = ?",
        )
        .bind(now)
        .bind(scan_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
    }

    let channel_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM scan_channels WHERE scan_id = ?")
            .bind(scan_id)
            .fetch_one(&state.db)
            .await?;

    if channel_count == 0 {
        discovery::discover_and_store(state, &scan, token).await?;
    }

    // Reload: discovery may have updated channels_total, and resumed scans carry current options.
    let scan = load_scan(&state.db, scan_id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("scan not found"))?;

    let pending = worker::load_pending_channels(&state.db, scan_id).await?;
    worker::run_workers(
        Arc::new(state.clone()),
        Arc::new(scan),
        token.clone(),
        pending,
    )
    .await?;

    let _lock = state.scan_write_lock.lock().await;
    let now = now_ms();
    let mut tx = state.db.begin().await?;
    if token.is_cancelled() {
        sqlx::query(
            "UPDATE scan_channels SET status = 'pending', error = NULL, skip_reason = NULL, started_at = NULL, finished_at = NULL WHERE scan_id = ? AND status = 'running'",
        )
        .bind(scan_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE scans SET status = 'cancelled', finished_at = ?, error = NULL WHERE id = ?",
        )
        .bind(now)
        .bind(scan_id)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query(
            "UPDATE scans SET status = 'completed', finished_at = ?, error = NULL WHERE id = ?",
        )
        .bind(now)
        .bind(scan_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snowflake_from_ms_encodes_timestamp() {
        // 2015-01-01T00:00:01Z is exactly 1000 ms after the Discord epoch.
        let id = snowflake_from_ms(DISCORD_EPOCH_MS + 1000);
        assert_eq!(id, (1000u128 << 22).to_string());
        assert_eq!(snowflake_from_ms(0), "0");
    }
}
