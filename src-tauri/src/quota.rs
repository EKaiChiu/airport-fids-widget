use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const DEFAULT_MONTHLY_LIMIT: u32 = 100;
pub const DEFAULT_DAILY_LIMIT: u32 = 3;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaState {
    pub month: String,
    pub used: u32,
    pub monthly_limit: u32,
    pub daily_date: String,
    pub daily_used: u32,
    pub daily_limit: u32,
}

impl Default for QuotaState {
    fn default() -> Self {
        let now = Local::now();
        Self {
            month: now.format("%Y-%m").to_string(),
            used: 0,
            monthly_limit: DEFAULT_MONTHLY_LIMIT,
            daily_date: now.format("%Y-%m-%d").to_string(),
            daily_used: 0,
            daily_limit: DEFAULT_DAILY_LIMIT,
        }
    }
}

impl QuotaState {
    /// Roll over monthly/daily counters cleanly based on current local date.
    pub fn normalize_for_now(&mut self) -> bool {
        let now = Local::now();
        let cur_month = now.format("%Y-%m").to_string();
        let cur_day = now.format("%Y-%m-%d").to_string();
        let mut changed = false;

        if self.month != cur_month {
            self.month = cur_month;
            self.used = 0;
            changed = true;
        }
        if self.daily_date != cur_day {
            self.daily_date = cur_day;
            self.daily_used = 0;
            changed = true;
        }
        if self.monthly_limit == 0 {
            self.monthly_limit = DEFAULT_MONTHLY_LIMIT;
            changed = true;
        }
        if self.daily_limit == 0 {
            self.daily_limit = DEFAULT_DAILY_LIMIT;
            changed = true;
        }
        changed
    }

    pub fn can_spend(&self) -> Result<(), String> {
        if self.used >= self.monthly_limit {
            return Err(format!("monthly_limit_{}/{}", self.used, self.monthly_limit));
        }
        if self.daily_used >= self.daily_limit {
            return Err(format!("daily_limit_{}/{}", self.daily_used, self.daily_limit));
        }
        Ok(())
    }

    pub fn record_spend(&mut self) {
        self.used = self.used.saturating_add(1);
        self.daily_used = self.daily_used.saturating_add(1);
    }

    pub fn menu_label(&self) -> String {
        format!(
            "拉取真数据 (-1积分) [本月已用 {}/{}]",
            self.used, self.monthly_limit
        )
    }
}

pub fn load_quota(path: &Path) -> QuotaState {
    let mut state = fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<QuotaState>(&raw).ok())
        .unwrap_or_default();
    if state.normalize_for_now() {
        save_quota(path, &state);
    }
    state
}

pub fn save_quota(path: &Path, state: &QuotaState) {
    if let Ok(json) = serde_json::to_string_pretty(state) {
        let _ = fs::write(path, json);
    }
}
