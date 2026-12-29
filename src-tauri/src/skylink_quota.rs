use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const DEFAULT_SKYLINK_LIMIT: u32 = 950; // Fallback safety buffer when no upstream headers exist
pub const DEFAULT_429_COOLDOWN_SECS: u64 = 600; // 10 min cooldown if quota truly exhausted without Reset
pub const BURST_429_COOLDOWN_SECS: u64 = 60; // Short backoff for burst/per-second 429 when remaining > 0

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkylinkQuota {
    pub month: String,
    pub used: u32,
    pub monthly_limit: u32,
    #[serde(default)]
    pub limit: Option<u32>,
    #[serde(default)]
    pub remaining: Option<u32>,
    #[serde(default)]
    pub reset_at: Option<u64>, // absolute Unix timestamp (seconds) for quota window reset
    #[serde(default)]
    pub rate_limited_until: Option<u64>, // absolute Unix timestamp for active HTTP 429 cooldown
    #[serde(default)]
    pub synced_at: Option<u64>,
}

impl Default for SkylinkQuota {
    fn default() -> Self {
        Self {
            month: Local::now().format("%Y-%m").to_string(),
            used: 0,
            monthly_limit: DEFAULT_SKYLINK_LIMIT,
            limit: None,
            remaining: None,
            reset_at: None,
            rate_limited_until: None,
            synced_at: None,
        }
    }
}

impl SkylinkQuota {
    pub fn normalize_for_now(&mut self) -> bool {
        let cur_month = Local::now().format("%Y-%m").to_string();
        let mut changed = false;
        if self.month != cur_month {
            self.month = cur_month;
            self.used = 0;
            changed = true;
        }
        if self.monthly_limit == 0 {
            self.monthly_limit = DEFAULT_SKYLINK_LIMIT;
            changed = true;
        }
        changed
    }

    pub fn is_rate_limited(&self, now_unix: u64) -> bool {
        self.rate_limited_until
            .map(|until| now_unix < until)
            .unwrap_or(false)
    }

    pub fn can_spend_at(&self, now_unix: u64) -> Result<(), String> {
        if let Some(until) = self.rate_limited_until {
            if now_unix < until {
                return Err(format!("skylink_429_cooldown_{}s", until - now_unix));
            }
        }
        if let Some(rem) = self.remaining {
            if rem == 0 {
                if let Some(reset_at) = self.reset_at {
                    if now_unix < reset_at {
                        return Err(format!("skylink_exhausted_{}s", reset_at - now_unix));
                    }
                }
            }
            return Ok(());
        }
        if self.used >= self.monthly_limit {
            return Err(format!("skylink_limit_{}/{}", self.used, self.monthly_limit));
        }
        Ok(())
    }

    pub fn record_spend(&mut self) {
        self.used = self.used.saturating_add(1);
    }

    /// Updates quota strictly from valid upstream headers without ever overwriting with guessed zeros.
    pub fn apply_headers(
        &mut self,
        limit: Option<u32>,
        remaining: Option<u32>,
        reset_secs: Option<u64>,
        now_unix: u64,
    ) {
        self.rate_limited_until = None;
        let any = limit.is_some() || remaining.is_some() || reset_secs.is_some();
        if !any {
            self.record_spend();
            return;
        }
        if let Some(l) = limit {
            self.limit = Some(l);
        }
        if let Some(r) = remaining {
            self.remaining = Some(r);
        }
        if let Some(secs) = reset_secs {
            self.reset_at = Some(now_unix.saturating_add(secs));
        }
        if let (Some(l), Some(r)) = (self.limit, self.remaining) {
            self.used = l.saturating_sub(r);
        }
        self.synced_at = Some(now_unix);
    }

    /// Handles HTTP 429 cleanly: preserves real `remaining` unless header explicitly reports `0`.
    pub fn apply_rate_limited(
        &mut self,
        limit: Option<u32>,
        remaining: Option<u32>,
        reset_secs: Option<u64>,
        now_unix: u64,
    ) {
        if let Some(l) = limit {
            self.limit = Some(l);
        }
        if let Some(r) = remaining {
            self.remaining = Some(r);
        }
        if let (Some(l), Some(r)) = (self.limit, self.remaining) {
            self.used = l.saturating_sub(r);
        }
        let truly_exhausted = remaining == Some(0);
        if truly_exhausted {
            let secs = reset_secs.unwrap_or(DEFAULT_429_COOLDOWN_SECS);
            let until = now_unix.saturating_add(secs);
            self.reset_at = Some(until);
            self.rate_limited_until = Some(until);
        } else {
            // Burst/per-second 429 while account still has remaining quota: short backoff only!
            let cooldown = reset_secs
                .map(|s| s.clamp(15, BURST_429_COOLDOWN_SECS))
                .unwrap_or(BURST_429_COOLDOWN_SECS);
            if let Some(secs) = reset_secs {
                self.reset_at = Some(now_unix.saturating_add(secs));
            }
            self.rate_limited_until = Some(now_unix.saturating_add(cooldown));
        }
        self.synced_at = Some(now_unix);
    }
}

pub fn load_skylink_quota(path: &Path) -> SkylinkQuota {
    let mut state = fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<SkylinkQuota>(raw.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default();
    if state.normalize_for_now() {
        save_skylink_quota(path, &state);
    }
    state
}

pub fn save_skylink_quota(path: &Path, state: &SkylinkQuota) {
    if let Ok(json) = serde_json::to_string_pretty(state) {
        let _ = fs::write(path, json);
    }
}
