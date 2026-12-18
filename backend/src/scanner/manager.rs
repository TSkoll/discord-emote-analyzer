use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio_util::sync::CancellationToken;

/// Tracks the single currently active scan in this process. Keeping this in memory is
/// sufficient because the application is designed for one backend instance with SQLite.
#[derive(Clone, Default)]
pub struct ScanManager {
    inner: Arc<Mutex<HashMap<String, CancellationToken>>>,
}

impl ScanManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Atomically reserve the active scan slot. Returns `None` when another scan is active.
    pub fn try_begin(&self, scan_id: &str) -> Option<CancellationToken> {
        let mut guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        if !guard.is_empty() {
            return None;
        }
        let token = CancellationToken::new();
        guard.insert(scan_id.to_string(), token.clone());
        Some(token)
    }

    pub fn release(&self, scan_id: &str) {
        let mut guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        guard.remove(scan_id);
    }

    pub fn cancel(&self, scan_id: &str) -> bool {
        let guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        match guard.get(scan_id) {
            Some(token) => {
                token.cancel();
                true
            }
            None => false,
        }
    }

    pub fn active_scan_id(&self) -> Option<String> {
        let guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        guard.keys().next().cloned()
    }

    pub fn is_active(&self, scan_id: &str) -> bool {
        let guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        guard.contains_key(scan_id)
    }
}
