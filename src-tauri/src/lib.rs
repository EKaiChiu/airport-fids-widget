mod airports;
mod providers;
mod quota;
mod skylink_quota;

use airports::{
    default_user_airports, find_preset, sim_flights_for_airport, sim_morning_bank_for_airport,
    UserAirport,
};
use chrono::NaiveDate;
use quota::{load_quota, save_quota, QuotaState};
use reqwest::Client;
use skylink_quota::{load_skylink_quota, save_skylink_quota, SkylinkQuota};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Monitor, PhysicalPosition, PhysicalSize, Position, Size, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

const DEFAULT_MARGIN_PX: i32 = 16;
const SNAP_THRESHOLD_PX: i32 = 24;
const BASE_LOGICAL_W: f64 = 440.0;
const BASE_LOGICAL_H: f64 = 290.0;
const TOMORROW_COOLDOWN_SECS: u64 = 1800; // 30 min cooldown after failed/empty tomorrow top-up
const WINDOW_REFRESH_COOLDOWN_SECS: u64 = 1200; // 20 min cooldown when refreshing a stale time window

fn default_size_preset() -> String {
    "medium".to_string()
}

fn clamp_scale_percent(scale: u16) -> u16 {
    scale.clamp(75, 150)
}

fn scale_percent_for_preset(preset: &str) -> u16 {
    match preset {
        "small" => 85,
        "large" => 120,
        _ => 100,
    }
}

fn preset_for_scale_percent(scale: u16) -> &'static str {
    match scale {
        85 => "small",
        100 => "medium",
        120 => "large",
        _ => "custom",
    }
}

fn logical_size_for_scale(scale_percent: u16) -> (f64, f64) {
    let s = clamp_scale_percent(scale_percent) as f64 / 100.0;
    ((BASE_LOGICAL_W * s).round(), (BASE_LOGICAL_H * s).round())
}

fn normalize_theme(t: &str) -> String {
    match t {
        "hnd" | "fra" | "oled" => t.to_string(),
        _ => "hkg".to_string(),
    }
}

fn normalize_logo_style(s: &str) -> String {
    match s {
        "mono" | "hidden" => s.to_string(),
        _ => "official".to_string(),
    }
}

fn normalize_sort_mode(s: &str) -> String {
    if s == "chronological" {
        "chronological".to_string()
    } else {
        "active_priority".to_string()
    }
}

fn normalize_toast_motion(s: &str) -> String {
    if s == "marquee" {
        "marquee".to_string()
    } else {
        "pause".to_string()
    }
}

fn clamp_bg_opacity(v: f32) -> f32 {
    if v.is_finite() { v.clamp(0.60, 1.00) } else { 0.90 }
}

fn clamp_edge_margin(v: u16) -> u16 {
    v.min(32)
}

fn clamp_flip_interval(v: u16) -> u16 {
    v.clamp(3, 30)
}

fn clamp_codeshare_interval(v: u16) -> u16 {
    if v == 0 { 0 } else { v.clamp(2, 15) }
}

fn clamp_toast_sweep(v: f32) -> f32 {
    if v.is_finite() { v.clamp(2.0, 12.0) } else { 4.0 }
}

fn clamp_toast_pause(v: f32) -> f32 {
    if v.is_finite() { v.clamp(1.0, 6.0) } else { 2.5 }
}

/// Physical work area rectangle (rcWork) and exact effective scale factor of a monitor.
#[derive(Debug, Clone, Copy)]
struct MonitorMetrics {
    work_left: i32,
    work_top: i32,
    work_right: i32,
    work_bottom: i32,
    scale: f64,
}

#[cfg(target_os = "windows")]
fn win32_monitor_metrics_for_point(px: i32, py: i32, fallback_scale: f64) -> Option<MonitorMetrics> {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct POINT {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct RECT {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct MONITORINFO {
        cb_size: u32,
        rc_monitor: RECT,
        rc_work: RECT,
        dw_flags: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn MonitorFromPoint(pt: POINT, dw_flags: u32) -> isize;
        fn GetMonitorInfoW(h_monitor: isize, lpmi: *mut MONITORINFO) -> i32;
    }

    #[link(name = "shcore")]
    extern "system" {
        fn GetDpiForMonitor(h_monitor: isize, dpi_type: i32, dpi_x: *mut u32, dpi_y: *mut u32) -> i32;
    }

    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    const MDT_EFFECTIVE_DPI: i32 = 0;

    unsafe {
        let hmon = MonitorFromPoint(POINT { x: px, y: py }, MONITOR_DEFAULTTONEAREST);
        if hmon == 0 {
            return None;
        }
        let mut mi = MONITORINFO {
            cb_size: std::mem::size_of::<MONITORINFO>() as u32,
            rc_monitor: RECT { left: 0, top: 0, right: 0, bottom: 0 },
            rc_work: RECT { left: 0, top: 0, right: 0, bottom: 0 },
            dw_flags: 0,
        };
        if GetMonitorInfoW(hmon, &mut mi as *mut MONITORINFO) == 0 {
            return None;
        }

        let mut dpi_x: u32 = 0;
        let mut dpi_y: u32 = 0;
        let scale = if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) == 0 && dpi_x > 0 {
            dpi_x as f64 / 96.0
        } else {
            fallback_scale
        };

        Some(MonitorMetrics {
            work_left: mi.rc_work.left,
            work_top: mi.rc_work.top,
            work_right: mi.rc_work.right,
            work_bottom: mi.rc_work.bottom,
            scale,
        })
    }
}

fn monitor_metrics(monitor: &Monitor) -> MonitorMetrics {
    let pos = monitor.position();
    let sz = monitor.size();
    let cx = pos.x + (sz.width as i32) / 2;
    let cy = pos.y + (sz.height as i32) / 2;

    #[cfg(target_os = "windows")]
    if let Some(m) = win32_monitor_metrics_for_point(cx, cy, monitor.scale_factor()) {
        return m;
    }

    let work = monitor.work_area();
    MonitorMetrics {
        work_left: work.position.x,
        work_top: work.position.y,
        work_right: work.position.x + work.size.width as i32,
        work_bottom: work.position.y + work.size.height as i32,
        scale: monitor.scale_factor(),
    }
}

#[cfg(target_os = "windows")]
fn win32_set_window_bounds(window: &WebviewWindow, x: i32, y: i32, w: u32, h: u32) {
    #[link(name = "user32")]
    extern "system" {
        fn SetWindowPos(
            hwnd: isize,
            hwnd_insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> i32;
    }
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_NOOWNERZORDER: u32 = 0x0200;

    if let Ok(hwnd) = window.hwnd() {
        unsafe {
            let _ = SetWindowPos(
                hwnd.0 as isize,
                0,
                x,
                y,
                w as i32,
                h as i32,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_lang_mode() -> String {
    "auto".to_string()
}

fn default_theme() -> String {
    "hkg".to_string()
}

fn default_theme_layout() -> String {
    "classic".to_string()
}

fn default_rotate_interval() -> u16 {
    30
}

fn normalize_theme_layout(s: &str) -> String {
    match s {
        "split-flap" | "atc" => s.to_string(),
        _ => "classic".to_string(),
    }
}

fn clamp_rotate_interval(v: u16) -> u16 {
    match v {
        0..=22 => 15,
        23..=45 => 30,
        _ => 60,
    }
}

fn default_bg_opacity() -> f32 {
    0.90
}

fn default_scale_sentinel() -> u16 {
    0 // migrated from legacy size_preset in load_config
}

fn default_edge_margin() -> u16 {
    DEFAULT_MARGIN_PX as u16
}

fn default_logo_style() -> String {
    "official".to_string()
}

fn default_flip_interval() -> u16 {
    7
}

fn default_codeshare_interval() -> u16 {
    4
}

fn default_sort_mode() -> String {
    "active_priority".to_string()
}

fn default_toast_motion() -> String {
    "pause".to_string()
}

fn default_toast_sweep() -> f32 {
    4.0
}

fn default_toast_pause() -> f32 {
    2.5
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToastStatuses {
    #[serde(default = "default_true")]
    pub boarding: bool,
    #[serde(default = "default_true")]
    pub final_call: bool,
    #[serde(default = "default_true")]
    pub gate_closed: bool,
    #[serde(default = "default_true")]
    pub departed: bool,
}

impl Default for ToastStatuses {
    fn default() -> Self {
        Self {
            boarding: true,
            final_call: true,
            gate_closed: true,
            departed: true,
        }
    }
}

fn default_airport_name_en() -> String {
    "HONG KONG INT'L AIRPORT".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub airport_code: String,
    pub airport_name: String,
    #[serde(default = "default_airport_name_en")]
    pub airport_name_en: String,
    pub mode: String, // "departures" | "arrivals"
    #[serde(default = "default_lang_mode")]
    pub lang_mode: String, // "auto" | "zh" | "en" (main board flight text ONLY)
    #[serde(default = "default_lang_mode")]
    pub ui_lang: String, // "auto" | "zh" | "en" (tray menu & Settings window ONLY)
    #[serde(default = "default_true")]
    pub status_alerts: bool, // floating top status-change alert banner master switch
    #[serde(default)]
    pub hover_auto_hide: bool, // temporarily hide main board when mouse hovers (only when locked)
    #[serde(default = "default_true")]
    pub fullscreen_auto_sleep: bool, // freeze animations/timers when a fullscreen app is active
    #[serde(default)]
    pub auto_rotate_cached: bool, // rotate ONLY across locally cached airports (zero extra API cost)
    #[serde(default = "default_rotate_interval")]
    pub auto_rotate_interval_sec: u16, // 15 | 30 | 60
    #[serde(default = "default_theme")]
    pub theme: String, // "hkg" | "hnd" | "fra" | "oled"
    #[serde(default = "default_theme_layout")]
    pub theme_layout: String, // "classic" | "split-flap" | "atc"
    #[serde(default = "default_bg_opacity")]
    pub bg_opacity: f32, // 0.60..=1.00
    #[serde(default)]
    pub solid_background: bool, // disable Acrylic and use opaque lightbox
    #[serde(default = "default_scale_sentinel")]
    pub scale_percent: u16, // 75..=150 (migrated from sizePreset if 0)
    #[serde(default = "default_edge_margin")]
    pub edge_margin_px: u16, // 0..=32
    #[serde(default = "default_logo_style")]
    pub alliance_logo_style: String, // "official" | "mono" | "hidden"
    #[serde(default = "default_flip_interval")]
    pub bilingual_flip_interval_sec: u16, // 3..=30
    #[serde(default = "default_codeshare_interval")]
    pub codeshare_interval_sec: u16, // 0 (off) or 2..=15
    #[serde(default = "default_sort_mode")]
    pub flight_sort_mode: String, // "active_priority" | "chronological"
    #[serde(default)]
    pub toast_statuses: ToastStatuses,
    #[serde(default = "default_toast_motion")]
    pub toast_motion_mode: String, // "pause" | "marquee"
    #[serde(default = "default_toast_sweep")]
    pub toast_sweep_sec: f32, // 2.0..=12.0
    #[serde(default = "default_toast_pause")]
    pub toast_pause_sec: f32, // 1.0..=6.0
    #[serde(default = "default_size_preset")]
    pub size_preset: String, // "small" | "medium" | "large" | "custom"
    #[serde(default)]
    pub always_on_top: bool,
    #[serde(default = "default_true")]
    pub locked: bool,
    pub corner: String, // "top_left" | "top_right" | "bottom_left" | "bottom_right"
    #[serde(default)]
    pub monitor_name: Option<String>,
    #[serde(default)]
    pub monitor_index: Option<usize>,
    pub x: Option<i32>,
    pub y: Option<i32>,
    #[serde(default)]
    pub api_url: Option<String>,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub variflight_mcp_key: String,
    #[serde(default)]
    pub skylink_api_key: String,
    #[serde(default = "default_user_airports")]
    pub airports: Vec<UserAirport>,
    #[serde(default)]
    pub autostart: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            airport_code: "HKG".to_string(),
            airport_name: "香港国际机场".to_string(),
            airport_name_en: "HONG KONG INT'L AIRPORT".to_string(),
            mode: "departures".to_string(),
            lang_mode: "auto".to_string(),
            ui_lang: "auto".to_string(),
            status_alerts: true,
            hover_auto_hide: false,
            fullscreen_auto_sleep: true,
            auto_rotate_cached: false,
            auto_rotate_interval_sec: 30,
            theme: "hkg".to_string(),
            theme_layout: "classic".to_string(),
            bg_opacity: 0.90,
            solid_background: false,
            scale_percent: 100,
            edge_margin_px: DEFAULT_MARGIN_PX as u16,
            alliance_logo_style: "official".to_string(),
            bilingual_flip_interval_sec: 7,
            codeshare_interval_sec: 4,
            flight_sort_mode: "active_priority".to_string(),
            toast_statuses: ToastStatuses::default(),
            toast_motion_mode: "pause".to_string(),
            toast_sweep_sec: 4.0,
            toast_pause_sec: 2.5,
            size_preset: "medium".to_string(),
            always_on_top: false,
            locked: true,
            corner: "bottom_right".to_string(),
            monitor_name: None,
            monitor_index: None,
            x: None,
            y: None,
            api_url: None,
            api_key: None,
            variflight_mcp_key: String::new(),
            skylink_api_key: String::new(),
            airports: default_user_airports(),
            autostart: false,
        }
    }
}

fn sanitize_user_airports(list: Vec<UserAirport>) -> Vec<UserAirport> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for ap in list {
        let code: String = ap
            .code
            .trim()
            .chars()
            .filter(|c| c.is_ascii_alphabetic())
            .collect::<String>()
            .to_ascii_uppercase();
        if code.len() != 3 || !seen.insert(code.clone()) {
            continue;
        }
        let name_zh = {
            let t = ap.name_zh.trim();
            if code == "SZX" && (t.is_empty() || t == "深圳") {
                "深圳宝安国际机场".to_string()
            } else if t.is_empty() {
                code.clone()
            } else {
                t.to_string()
            }
        };
        let name_en = {
            let t = ap.name_en.trim();
            if t.is_empty() { code.clone() } else { t.to_ascii_uppercase() }
        };
        let icao = ap
            .icao
            .and_then(|s| {
                let clean: String = s
                    .trim()
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric())
                    .collect::<String>()
                    .to_ascii_uppercase();
                if clean.len() == 4 { Some(clean) } else { None }
            })
            .or_else(|| providers::skylink::iata_to_icao_opt(&code).map(|s| s.to_string()));
        out.push(UserAirport {
            code,
            name_zh,
            name_en,
            icao,
        });
    }
    if out.is_empty() {
        default_user_airports()
    } else {
        out
    }
}

fn find_user_airport(cfg: &AppConfig, code: &str) -> Option<(String, String, Option<String>)> {
    if let Some(ap) = cfg.airports.iter().find(|p| p.code.eq_ignore_ascii_case(code)) {
        return Some((ap.name_zh.clone(), ap.name_en.clone(), ap.icao.clone()));
    }
    find_preset(code).map(|p| (p.name_zh.to_string(), p.name_en.to_string(), None))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlightItem {
    pub time: String,
    pub airline: String,
    pub color: String,
    pub flight_no: String,
    #[serde(default)]
    pub flight_nos: Vec<String>,
    pub dest: String,
    #[serde(default)]
    pub dest_en: String,
    pub terminal: String,
    pub gate: String,
    pub status: String, // "boarding" | "delayed" | "cancelled" | "scheduled" | "est" | "none"
    pub status_text: String,
    #[serde(default)]
    pub status_text_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlightsCacheSnapshot {
    pub airport_code: String,
    pub mode: String,
    pub updated_at: u64,
    pub items: Vec<FlightItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlightsResponse {
    pub items: Vec<FlightItem>,
    pub source: String, // "live" | "cache" | "mock"
    pub updated_at: u64,
    pub notice: Option<String>,
}

pub struct AppState {
    pub config: Mutex<AppConfig>,
    pub quota: Mutex<QuotaState>,
    pub skylink_quota: Mutex<SkylinkQuota>,
    pub http_client: Client,
    pub flights_cache: RwLock<HashMap<String, FlightsCacheSnapshot>>,
    pub inflight_keys: Mutex<HashSet<String>>,
    pub tomorrow_cooldown: Mutex<HashMap<String, u64>>,
    pub window_refresh_cooldown: Mutex<HashMap<String, u64>>,
    pub show_item: Mutex<Option<MenuItem<tauri::Wry>>>,
    pub refresh_item: Mutex<Option<MenuItem<tauri::Wry>>>,
    pub settings_item: Mutex<Option<MenuItem<tauri::Wry>>>,
    pub quit_item: Mutex<Option<MenuItem<tauri::Wry>>>,
    pub layout_submenu: Mutex<Option<Submenu<tauri::Wry>>>,
    pub size_submenu: Mutex<Option<Submenu<tauri::Wry>>>,
    pub monitor_submenu: Mutex<Option<Submenu<tauri::Wry>>>,
    pub corner_submenu: Mutex<Option<Submenu<tauri::Wry>>>,
    pub corner_tl_item: Mutex<Option<MenuItem<tauri::Wry>>>,
    pub corner_tr_item: Mutex<Option<MenuItem<tauri::Wry>>>,
    pub corner_bl_item: Mutex<Option<MenuItem<tauri::Wry>>>,
    pub corner_br_item: Mutex<Option<MenuItem<tauri::Wry>>>,
    pub pin_item: Mutex<Option<CheckMenuItem<tauri::Wry>>>,
    pub lock_item: Mutex<Option<CheckMenuItem<tauri::Wry>>>,
    pub size_small_item: Mutex<Option<CheckMenuItem<tauri::Wry>>>,
    pub size_medium_item: Mutex<Option<CheckMenuItem<tauri::Wry>>>,
    pub size_large_item: Mutex<Option<CheckMenuItem<tauri::Wry>>>,
    pub airport_items: Mutex<Vec<(String, CheckMenuItem<tauri::Wry>)>>,
    pub airport_submenu: Mutex<Option<Submenu<tauri::Wry>>>,
    pub monitor_items: Mutex<Vec<(usize, Option<String>, CheckMenuItem<tauri::Wry>)>>,
    pub repositioning: AtomicBool,
    pub hidden_by_hover: Arc<AtomicBool>,
    pub hover_watcher_running: Arc<AtomicBool>,
    pub fullscreen_sleep_enabled: Arc<AtomicBool>,
    pub fullscreen_watcher_running: Arc<AtomicBool>,
    pub is_fullscreen_sleeping: Arc<AtomicBool>,
}

/// RAII guard preventing concurrent duplicate upstream requests for the same (code, mode, date).
struct InflightGuard {
    app: AppHandle,
    key: String,
}

impl Drop for InflightGuard {
    fn drop(&mut self) {
        if let Ok(mut set) = self.app.state::<AppState>().inflight_keys.lock() {
            set.remove(&self.key);
        }
    }
}

fn try_acquire_inflight(app: &AppHandle, key: &str) -> Option<InflightGuard> {
    let state = app.state::<AppState>();
    let mut set = state.inflight_keys.lock().ok()?;
    if set.contains(key) {
        return None;
    }
    set.insert(key.to_string());
    Some(InflightGuard {
        app: app.clone(),
        key: key.to_string(),
    })
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn config_dir(app: &AppHandle) -> PathBuf {
    let dir = app
        .path()
        .app_config_dir()
        .unwrap_or_else(|_| PathBuf::from("."));
    let _ = fs::create_dir_all(&dir);
    dir
}

fn config_path(app: &AppHandle) -> PathBuf {
    config_dir(app).join("config.json")
}

fn load_config(app: &AppHandle) -> AppConfig {
    let path = config_path(app);
    if let Ok(raw) = fs::read_to_string(path) {
        if let Ok(cfg) = serde_json::from_str::<AppConfig>(&raw) {
            return cfg;
        }
    }
    AppConfig::default()
}

fn save_config(app: &AppHandle, cfg: &AppConfig) {
    let path = config_path(app);
    let tmp = path.with_extension("json.tmp");
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        if fs::write(&tmp, json).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }
}

fn quota_file_path(app: &AppHandle) -> PathBuf {
    config_dir(app).join("quota.json")
}

fn skylink_quota_file_path(app: &AppHandle) -> PathBuf {
    config_dir(app).join("skylink_quota.json")
}

fn is_window_in_cooldown(app: &AppHandle, key: &str, now_ts: u64) -> bool {
    app.state::<AppState>()
        .window_refresh_cooldown
        .lock()
        .ok()
        .and_then(|m| m.get(key).copied())
        .map(|until| now_ts < until)
        .unwrap_or(false)
}

fn mark_window_cooldown(app: &AppHandle, key: &str, now_ts: u64) {
    if let Ok(mut m) = app.state::<AppState>().window_refresh_cooldown.lock() {
        m.insert(key.to_string(), now_ts + WINDOW_REFRESH_COOLDOWN_SECS);
    }
}

/// Detect whether a cached snapshot's rolling time window no longer covers the current hour
/// (e.g. a 01:28 AM SkyLink pull holding only 02:00~08:05 accessed at 12:49 PM).
fn is_cache_window_stale(
    cached_items: &[FlightItem],
    visible_count: usize,
    now_min: i32,
) -> bool {
    if !(8 * 60..22 * 60).contains(&now_min) {
        return false;
    }
    if visible_count >= 2 {
        return false;
    }
    // Check max passenger flight scheduled time in cache
    let max_sched = cached_items
        .iter()
        .filter(|it| !providers::is_cargo_airline(&it.flight_no))
        .filter_map(|it| providers::parse_hhmm_minutes(&it.time))
        .max();
    match max_sched {
        Some(max_t) => visible_count == 0 || max_t + 60 < now_min,
        None => true,
    }
}

/// Check if a stale fallback snapshot is worth showing vs falling back smoothly to SIM.
fn is_stale_usable(items: &[FlightItem], airport_code: &str, now_min: i32) -> bool {
    if items.is_empty() {
        return false;
    }
    let is_regional = airport_code.eq_ignore_ascii_case("JNG");
    if !is_regional && (8 * 60..22 * 60).contains(&now_min) {
        items.len() >= 2
    } else {
        true
    }
}

fn is_tomorrow_in_cooldown(app: &AppHandle, key: &str, now_ts: u64) -> bool {
    app.state::<AppState>()
        .tomorrow_cooldown
        .lock()
        .ok()
        .and_then(|m| m.get(key).copied())
        .map(|until| now_ts < until)
        .unwrap_or(false)
}

fn mark_tomorrow_cooldown(app: &AppHandle, key: &str, now_ts: u64) {
    if let Ok(mut m) = app.state::<AppState>().tomorrow_cooldown.lock() {
        m.insert(key.to_string(), now_ts + TOMORROW_COOLDOWN_SECS);
    }
}

fn clear_tomorrow_cooldown(app: &AppHandle, key: &str) {
    if let Ok(mut m) = app.state::<AppState>().tomorrow_cooldown.lock() {
        m.remove(key);
    }
}

async fn resolve_tomorrow_topup(
    app: &AppHandle,
    airport_code: &str,
    mode: &str,
    tomorrow_date: &str,
    is_free: bool,
    skylink_key: &str,
    api_url: Option<&str>,
    api_key: Option<&str>,
) -> Vec<FlightItem> {
    // 1. Reuse tomorrow's in-memory hot cache if already fetched (becomes today's cache after 00:00!)
    if let Some(cached) = load_live_cache(app, airport_code, mode, tomorrow_date) {
        if !cached.items.is_empty() {
            return cached.items;
        }
    }

    let tmr_key = cache_key(airport_code, mode, tomorrow_date);
    let now_ts = unix_now();
    if is_tomorrow_in_cooldown(app, &tmr_key, now_ts) {
        return sim_morning_bank_for_airport(airport_code, mode);
    }

    // 2. Try fetching tomorrow once with in-flight dedup (free trio or SkyLink with quota check)
    if let Some(_guard) = try_acquire_inflight(app, &tmr_key) {
        let client = app.state::<AppState>().http_client.clone();
        if is_free {
            if let Ok(items) = providers::fetch_flights_live_for_date_with_client(
                &client,
                airport_code,
                mode,
                tomorrow_date,
                true,
                api_url,
                api_key,
            )
            .await
            {
                if !items.is_empty() {
                    clear_tomorrow_cooldown(app, &tmr_key);
                    save_live_cache(app, airport_code, mode, tomorrow_date, &items);
                    return items;
                }
            }
            mark_tomorrow_cooldown(app, &tmr_key, now_ts);
        } else if !skylink_key.trim().is_empty() {
            let sl_path = skylink_quota_file_path(app);
            let mut sl_q = load_skylink_quota(&sl_path);
            if sl_q.can_spend_at(now_ts).is_ok() {
                let icao_opt = app
                    .state::<AppState>()
                    .config
                    .lock()
                    .ok()
                    .and_then(|c| find_user_airport(&c, airport_code).and_then(|(_, _, ic)| ic));
                match providers::skylink::fetch_skylink_board(
                    &client,
                    skylink_key,
                    airport_code,
                    mode,
                    Some(tomorrow_date),
                    icao_opt.as_deref(),
                )
                .await
                {
                    Ok(res) => {
                        let rl = res.rate_limit;
                        sl_q.apply_headers(rl.limit, rl.remaining, rl.reset_secs, now_ts);
                        save_skylink_quota(&sl_path, &sl_q);
                        if let Ok(mut guard) = app.state::<AppState>().skylink_quota.lock() {
                            *guard = sl_q.clone();
                        };
                        if !res.items.is_empty() {
                            clear_tomorrow_cooldown(app, &tmr_key);
                            save_live_cache(app, airport_code, mode, tomorrow_date, &res.items);
                            return res.items;
                        }
                    }
                    Err(providers::skylink::SkyLinkFetchError::RateLimited(rl)) => {
                        sl_q.apply_rate_limited(rl.limit, rl.remaining, rl.reset_secs, now_ts);
                        save_skylink_quota(&sl_path, &sl_q);
                        if let Ok(mut guard) = app.state::<AppState>().skylink_quota.lock() {
                            *guard = sl_q.clone();
                        };
                    }
                    Err(_) => {}
                }
                mark_tomorrow_cooldown(app, &tmr_key, now_ts);
            }
        }
    }

    // 3. Silent fallback: local morning SIM bank (< 12:00) so night view is never blank
    sim_morning_bank_for_airport(airport_code, mode)
}

async fn compose_display_items(
    app: &AppHandle,
    airport_code: &str,
    mode: &str,
    today_items: &[FlightItem],
    tomorrow_date: &str,
    now_min: i32,
    is_free: bool,
    skylink_key: &str,
    api_url: Option<&str>,
    api_key: Option<&str>,
    sort_mode: &str,
) -> Vec<FlightItem> {
    let remaining = providers::count_remaining_today(today_items, mode, now_min);
    if remaining < 8 && now_min >= 18 * 60 {
        let tmr = resolve_tomorrow_topup(
            app,
            airport_code,
            mode,
            tomorrow_date,
            is_free,
            skylink_key,
            api_url,
            api_key,
        )
        .await;
        providers::apply_state_machine_and_slice(today_items, Some(&tmr), mode, 8, now_min, sort_mode)
    } else {
        providers::apply_state_machine_and_slice(today_items, None, mode, 8, now_min, sort_mode)
    }
}

async fn try_fetch_skylink_and_cache(
    app: &AppHandle,
    airport_code: &str,
    normalized_mode: &str,
    today_date: &str,
    skylink_key: &str,
) -> Option<(u64, Vec<FlightItem>)> {
    try_fetch_skylink_inner(app, airport_code, normalized_mode, today_date, skylink_key, false).await
}

async fn try_fetch_skylink_inner(
    app: &AppHandle,
    airport_code: &str,
    normalized_mode: &str,
    today_date: &str,
    skylink_key: &str,
    bypass_exhausted_guard: bool,
) -> Option<(u64, Vec<FlightItem>)> {
    if skylink_key.trim().is_empty() {
        return None;
    }
    let sl_path = skylink_quota_file_path(app);
    let mut sl_q = load_skylink_quota(&sl_path);
    let now_ts = unix_now();
    // Respect active HTTP 429 cooldown always; manual refresh may re-verify a stale `remaining: 0`.
    if sl_q.is_rate_limited(now_ts) || (!bypass_exhausted_guard && sl_q.can_spend_at(now_ts).is_err()) {
        return None;
    }
    let client = app.state::<AppState>().http_client.clone();
    let icao_opt = app
        .state::<AppState>()
        .config
        .lock()
        .ok()
        .and_then(|c| find_user_airport(&c, airport_code).and_then(|(_, _, ic)| ic));
    match providers::skylink::fetch_skylink_board(
        &client,
        skylink_key,
        airport_code,
        normalized_mode,
        None,
        icao_opt.as_deref(),
    )
    .await
    {
        Ok(res) => {
            let rl = res.rate_limit;
            sl_q.apply_headers(rl.limit, rl.remaining, rl.reset_secs, now_ts);
            save_skylink_quota(&sl_path, &sl_q);
            if let Ok(mut guard) = app.state::<AppState>().skylink_quota.lock() {
                *guard = sl_q.clone();
            };
            let ts = save_live_cache(app, airport_code, normalized_mode, today_date, &res.items);
            Some((ts, res.items))
        }
        Err(providers::skylink::SkyLinkFetchError::RateLimited(rl)) => {
            sl_q.apply_rate_limited(rl.limit, rl.remaining, rl.reset_secs, now_ts);
            save_skylink_quota(&sl_path, &sl_q);
            if let Ok(mut guard) = app.state::<AppState>().skylink_quota.lock() {
                *guard = sl_q.clone();
            };
            None
        }
        Err(_) => None,
    }
}

async fn try_fetch_variflight_and_cache(
    app: &AppHandle,
    airport_code: &str,
    normalized_mode: &str,
    today_date: &str,
    vf_key: &str,
) -> Option<(u64, Vec<FlightItem>)> {
    if vf_key.trim().is_empty() {
        return None;
    }
    let q_path = quota_file_path(app);
    let mut q = load_quota(&q_path);
    if q.can_spend().is_err() {
        return None;
    }
    let client = app.state::<AppState>().http_client.clone();
    let full_day_items = providers::variflight::fetch_airport_board_once(
        &client,
        vf_key,
        airport_code,
        normalized_mode,
    )
    .await
    .ok()?;
    q.record_spend();
    save_quota(&q_path, &q);
    if let Ok(mut guard) = app.state::<AppState>().quota.lock() {
        *guard = q.clone();
    };
    let ts = save_live_cache(
        app,
        airport_code,
        normalized_mode,
        today_date,
        &full_day_items,
    );
    Some((ts, full_day_items))
}

#[tauri::command]
async fn fetch_flights(
    app: AppHandle,
    airport_code: String,
    mode: String,
    force: Option<bool>,
    use_variflight: Option<bool>,
    cache_only: Option<bool>,
) -> FlightsResponse {
    let normalized_mode = if mode == "arrivals" {
        "arrivals"
    } else {
        "departures"
    };
    let force_refresh = force.unwrap_or(false);
    let explicit_vf = use_variflight.unwrap_or(false);
    let is_cache_only = cache_only.unwrap_or(false);
    let now = unix_now();
    // Single Local::now() snapshot ensures consistent date + minutes across midnight rollover
    let (today_date, tomorrow_date, now_min) = providers::snapshot_local_time();
    let is_free = providers::is_free_direct_airport(&airport_code);

    let (api_url, api_key, vf_key, skylink_key, sort_mode) = app
        .state::<AppState>()
        .config
        .lock()
        .map(|c| {
            (
                c.api_url.clone(),
                c.api_key.clone(),
                c.variflight_mcp_key.clone(),
                c.skylink_api_key.clone(),
                normalize_sort_mode(&c.flight_sort_mode),
            )
        })
        .unwrap_or((None, None, String::new(), String::new(), "active_priority".to_string()));

    // Hard guarantee for multi-airport rotation: NEVER touch any upstream API when cache_only is true!
    if is_cache_only {
        if let Some(cached) = load_live_cache(&app, &airport_code, normalized_mode, &today_date) {
            let items = providers::apply_state_machine_and_slice(
                &cached.items,
                None,
                normalized_mode,
                8,
                now_min,
                &sort_mode,
            );
            return FlightsResponse {
                items,
                source: "live".to_string(),
                updated_at: cached.updated_at,
                notice: None,
            };
        }
        return FlightsResponse {
            items: Vec::new(),
            source: "cache".to_string(),
            updated_at: now,
            notice: Some("NO_CACHE".to_string()),
        };
    }
    let has_custom_api = api_url
        .as_deref()
        .map(|u| !u.trim().is_empty())
        .unwrap_or(false);
    let has_skylink_key = !skylink_key.trim().is_empty();

    // Standard 00:00 calendar day IN-MEMORY cache-first (with rolling time-window staleness guard)
    let req_key = cache_key(&airport_code, normalized_mode, &today_date);
    let mut cached_today_opt: Option<FlightsCacheSnapshot> = None;
    let mut need_window_refresh = false;

    if !force_refresh {
        if let Some(cached) = load_live_cache(&app, &airport_code, normalized_mode, &today_date) {
            let items = compose_display_items(
                &app,
                &airport_code,
                normalized_mode,
                &cached.items,
                &tomorrow_date,
                now_min,
                is_free,
                &skylink_key,
                api_url.as_deref(),
                api_key.as_deref(),
                &sort_mode,
            )
            .await;

            if is_cache_window_stale(&cached.items, items.len(), now_min)
                && !is_window_in_cooldown(&app, &req_key, now)
                && (is_free || has_custom_api || has_skylink_key)
            {
                // Window expired (e.g. morning SkyLink/Avinex pull accessed at noon): mark cooldown and merge-refresh!
                mark_window_cooldown(&app, &req_key, now);
                cached_today_opt = Some(cached);
                need_window_refresh = true;
            } else if !items.is_empty() || !is_cache_window_stale(&cached.items, items.len(), now_min) {
                return FlightsResponse {
                    items,
                    source: "live".to_string(),
                    updated_at: cached.updated_at,
                    notice: None,
                };
            } else {
                // Cooldown active & window completely empty: avoid blank screen during daytime
                let sim_today = sim_flights_for_airport(&airport_code, normalized_mode);
                let sim_items = compose_display_items(
                    &app,
                    &airport_code,
                    normalized_mode,
                    &sim_today,
                    &tomorrow_date,
                    now_min,
                    false,
                    "",
                    None,
                    None,
                    &sort_mode,
                )
                .await;
                return FlightsResponse {
                    items: sim_items,
                    source: "sim".to_string(),
                    updated_at: now,
                    notice: Some("SIM".to_string()),
                };
            }
        }
    }

    // In-flight dedup per (code, mode, date): never double-spend quota on concurrent calls
    let Some(_guard) = try_acquire_inflight(&app, &req_key) else {
        if let Some(stale) = load_stale_cache(&app, &airport_code, normalized_mode) {
            let items = providers::apply_state_machine_and_slice(
                &stale.items,
                None,
                normalized_mode,
                8,
                now_min,
                &sort_mode,
            );
            if is_stale_usable(&items, &airport_code, now_min) {
                return FlightsResponse {
                    items,
                    source: "cache".to_string(),
                    updated_at: stale.updated_at,
                    notice: Some("CACHE".to_string()),
                };
            }
        }
        let sim_today = sim_flights_for_airport(&airport_code, normalized_mode);
        let items = providers::apply_state_machine_and_slice(
            &sim_today,
            None,
            normalized_mode,
            8,
            now_min,
            &sort_mode,
        );
        return FlightsResponse {
            items,
            source: "sim".to_string(),
            updated_at: now,
            notice: Some("SIM".to_string()),
        };
    };

    // 1. Free direct feeds (HKG / PVG / SHA) or custom commercial API
    if (is_free || has_custom_api) && !explicit_vf {
        let client = app.state::<AppState>().http_client.clone();
        return match providers::fetch_flights_live_for_date_with_client(
            &client,
            &airport_code,
            normalized_mode,
            &today_date,
            false,
            api_url.as_deref(),
            api_key.as_deref(),
        )
        .await
        {
            Ok(today_items) => {
                let ts = save_live_cache(
                    &app,
                    &airport_code,
                    normalized_mode,
                    &today_date,
                    &today_items,
                );
                // Re-read merged items from hot cache so earlier daytime flights aren't lost
                let merged = load_live_cache(&app, &airport_code, normalized_mode, &today_date)
                    .map(|c| c.items)
                    .unwrap_or(today_items);
                let items = compose_display_items(
                    &app,
                    &airport_code,
                    normalized_mode,
                    &merged,
                    &tomorrow_date,
                    now_min,
                    is_free,
                    &skylink_key,
                    api_url.as_deref(),
                    api_key.as_deref(),
                    &sort_mode,
                )
                .await;
                FlightsResponse {
                    items,
                    source: "live".to_string(),
                    updated_at: ts,
                    notice: None,
                }
            }
            Err(reason) => {
                if let Some(stale) = load_stale_cache(&app, &airport_code, normalized_mode) {
                    let items = compose_display_items(
                        &app,
                        &airport_code,
                        normalized_mode,
                        &stale.items,
                        &tomorrow_date,
                        now_min,
                        is_free,
                        &skylink_key,
                        api_url.as_deref(),
                        api_key.as_deref(),
                        &sort_mode,
                    )
                    .await;
                    if is_stale_usable(&items, &airport_code, now_min) {
                        return FlightsResponse {
                            items,
                            source: "cache".to_string(),
                            updated_at: stale.updated_at,
                            notice: Some(format!("CACHE ({})", reason)),
                        };
                    }
                }
                let sim_today = sim_flights_for_airport(&airport_code, normalized_mode);
                let items = compose_display_items(
                    &app,
                    &airport_code,
                    normalized_mode,
                    &sim_today,
                    &tomorrow_date,
                    now_min,
                    is_free,
                    &skylink_key,
                    api_url.as_deref(),
                    api_key.as_deref(),
                    &sort_mode,
                )
                .await;
                FlightsResponse {
                    items,
                    source: "sim".to_string(),
                    updated_at: now,
                    notice: Some("SIM".to_string()),
                }
            }
        };
    }

    // 2. Mainland 7 airports:
    //    - Explicit tray "vf_pull": call VariFlight MCP only.
    //    - Normal load / window refresh / tray "refresh": prefer SkyLink FIRST (preserves codeshares!).
    if explicit_vf {
        if let Some((ts, vf_items)) =
            try_fetch_variflight_and_cache(&app, &airport_code, normalized_mode, &today_date, &vf_key)
                .await
        {
            let merged = load_live_cache(&app, &airport_code, normalized_mode, &today_date)
                .map(|c| c.items)
                .unwrap_or(vf_items);
            let items = compose_display_items(
                &app,
                &airport_code,
                normalized_mode,
                &merged,
                &tomorrow_date,
                now_min,
                false,
                &skylink_key,
                None,
                None,
                &sort_mode,
            )
            .await;
            return FlightsResponse {
                items,
                source: "live".to_string(),
                updated_at: ts,
                notice: None,
            };
        }
    } else {
        if has_skylink_key {
            if let Some((ts, sl_items)) = try_fetch_skylink_and_cache(
                &app,
                &airport_code,
                normalized_mode,
                &today_date,
                &skylink_key,
            )
            .await
            {
                let merged = load_live_cache(&app, &airport_code, normalized_mode, &today_date)
                    .map(|c| c.items)
                    .unwrap_or(sl_items);
                let items = compose_display_items(
                    &app,
                    &airport_code,
                    normalized_mode,
                    &merged,
                    &tomorrow_date,
                    now_min,
                    false,
                    &skylink_key,
                    None,
                    None,
                    &sort_mode,
                )
                .await;
                return FlightsResponse {
                    items,
                    source: "live".to_string(),
                    updated_at: ts,
                    notice: None,
                };
            }
        }
        // Only fall back to VariFlight during manual force refresh if SkyLink was unavailable
        if force_refresh && !need_window_refresh {
            if let Some((ts, vf_items)) = try_fetch_variflight_and_cache(
                &app,
                &airport_code,
                normalized_mode,
                &today_date,
                &vf_key,
            )
            .await
            {
                let merged = load_live_cache(&app, &airport_code, normalized_mode, &today_date)
                    .map(|c| c.items)
                    .unwrap_or(vf_items);
                let items = compose_display_items(
                    &app,
                    &airport_code,
                    normalized_mode,
                    &merged,
                    &tomorrow_date,
                    now_min,
                    false,
                    &skylink_key,
                    None,
                    None,
                    &sort_mode,
                )
                .await;
                return FlightsResponse {
                    items,
                    source: "live".to_string(),
                    updated_at: ts,
                    notice: None,
                };
            }
        }
    }

    // 3. Fallback chain: usable stale cache -> smooth SIM fallback (never barren/ghost CACHE!)
    if let Some(stale) = cached_today_opt.or_else(|| load_stale_cache(&app, &airport_code, normalized_mode)) {
        let items = compose_display_items(
            &app,
            &airport_code,
            normalized_mode,
            &stale.items,
            &tomorrow_date,
            now_min,
            false,
            if force_refresh { &skylink_key } else { "" },
            None,
            None,
            &sort_mode,
        )
        .await;
        if is_stale_usable(&items, &airport_code, now_min) {
            return FlightsResponse {
                items,
                source: "cache".to_string(),
                updated_at: stale.updated_at,
                notice: Some("CACHE".to_string()),
            };
        }
    }

    let sim_today = sim_flights_for_airport(&airport_code, normalized_mode);
    let items = compose_display_items(
        &app,
        &airport_code,
        normalized_mode,
        &sim_today,
        &tomorrow_date,
        now_min,
        false,
        "",
        None,
        None,
        &sort_mode,
    )
    .await;
    FlightsResponse {
        items,
        source: "sim".to_string(),
        updated_at: now,
        notice: Some("SIM".to_string()),
    }
}

fn cache_file_path(app: &AppHandle) -> PathBuf {
    config_dir(app).join("flights_cache.json")
}

fn cache_key(airport_code: &str, mode: &str, op_date: &str) -> String {
    let safe_code = airport_code
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase();
    let safe_mode = if mode == "arrivals" {
        "arrivals"
    } else {
        "departures"
    };
    format!("{}_{}_{}", safe_code, safe_mode, op_date)
}

/// Remove obsolete undated keys and entries older than `today - 1 day` (keeps yesterday/today/tomorrow).
fn prune_cache_map(map: &mut HashMap<String, FlightsCacheSnapshot>, today_iso: &str) -> usize {
    let before = map.len();
    let min_keep_date = NaiveDate::parse_from_str(today_iso, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.pred_opt());

    map.retain(|k, _| {
        let Some(date_part) = k.rsplit('_').next() else {
            return false;
        };
        let Ok(entry_date) = NaiveDate::parse_from_str(date_part, "%Y-%m-%d") else {
            return false; // drop legacy undated keys like "CAN_arrivals"
        };
        match min_keep_date {
            Some(min_d) => entry_date >= min_d,
            None => true,
        }
    });

    before.saturating_sub(map.len())
}

fn persist_cache_atomic(app: &AppHandle, map: &HashMap<String, FlightsCacheSnapshot>) {
    let target = cache_file_path(app);
    let tmp = target.with_extension("json.tmp");
    if let Ok(json) = serde_json::to_string(map) {
        if fs::write(&tmp, json).is_ok() {
            let _ = fs::rename(&tmp, &target);
        }
    }
}

fn load_cache_from_disk(app: &AppHandle) -> HashMap<String, FlightsCacheSnapshot> {
    if let Ok(raw) = fs::read_to_string(cache_file_path(app)) {
        if let Ok(map) = serde_json::from_str::<HashMap<String, FlightsCacheSnapshot>>(&raw) {
            return map;
        }
    }
    HashMap::new()
}

fn cleanup_legacy_cache_files(app: &AppHandle) {
    let dir = config_dir(app);
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let is_legacy = (name.starts_with("fids_v3_")
                || name.starts_with("flights_cache_FOC_")
                || name.starts_with("hkg_flights_v2_"))
                && name.ends_with(".json");
            if is_legacy {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

/// Merge/upsert incoming flight window into existing same-day cache (filtering pure cargo airlines),
/// so rolling 6-hour pulls enrich the day instead of wiping out earlier flights.
fn merge_flight_lists(existing: &[FlightItem], incoming: &[FlightItem]) -> Vec<FlightItem> {
    let mut by_key: HashMap<(String, String), FlightItem> = HashMap::new();
    let norm_key = |it: &FlightItem| -> (String, String) {
        let fno: String = it
            .flight_no
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_ascii_uppercase();
        (it.time.trim().to_string(), fno)
    };

    for it in existing {
        if !providers::is_cargo_airline(&it.flight_no) {
            by_key.insert(norm_key(it), it.clone());
        }
    }
    for it in incoming {
        if !providers::is_cargo_airline(&it.flight_no) {
            by_key.insert(norm_key(it), it.clone());
        }
    }

    let mut merged: Vec<FlightItem> = by_key.into_values().collect();
    merged.sort_by(|a, b| a.time.cmp(&b.time).then_with(|| a.flight_no.cmp(&b.flight_no)));
    merged
}

fn save_live_cache(
    app: &AppHandle,
    airport_code: &str,
    mode: &str,
    op_date: &str,
    items: &[FlightItem],
) -> u64 {
    let ts = unix_now();
    let (today_iso, _, _) = providers::snapshot_local_time();
    let key = cache_key(airport_code, mode, op_date);
    let cloned = {
        let state = app.state::<AppState>();
        let out = if let Ok(mut map) = state.flights_cache.write() {
            let merged_items = match map.get(&key) {
                Some(prev) => merge_flight_lists(&prev.items, items),
                None => merge_flight_lists(&[], items),
            };
            map.insert(
                key,
                FlightsCacheSnapshot {
                    airport_code: airport_code.to_uppercase(),
                    mode: mode.to_string(),
                    updated_at: ts,
                    items: merged_items,
                },
            );
            prune_cache_map(&mut map, &today_iso);
            Some(map.clone())
        } else {
            None
        };
        out
    };
    if let Some(map_to_save) = cloned {
        persist_cache_atomic(app, &map_to_save);
    }
    ts
}

fn load_live_cache(
    app: &AppHandle,
    airport_code: &str,
    mode: &str,
    op_date: &str,
) -> Option<FlightsCacheSnapshot> {
    let key = cache_key(airport_code, mode, op_date);
    app.state::<AppState>()
        .flights_cache
        .read()
        .ok()
        .and_then(|map| map.get(&key).cloned())
}

/// Find the most recent cached snapshot for this airport+mode across recent days.
fn load_stale_cache(app: &AppHandle, airport_code: &str, mode: &str) -> Option<FlightsCacheSnapshot> {
    let safe_code = airport_code
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase();
    let safe_mode = if mode == "arrivals" {
        "arrivals"
    } else {
        "departures"
    };
    let prefix = format!("{}_{}_", safe_code, safe_mode);
    app.state::<AppState>()
        .flights_cache
        .read()
        .ok()
        .and_then(|map| {
            map.iter()
                .filter(|(k, _)| k.starts_with(&prefix))
                .max_by_key(|(_, v)| v.updated_at)
                .map(|(_, v)| v.clone())
        })
}

fn monitors_match(a: &Monitor, b: &Monitor) -> bool {
    a.position() == b.position() && a.size() == b.size() && a.name() == b.name()
}

fn resolve_monitor_by_index_or_config(
    window: &WebviewWindow,
    target_index: Option<usize>,
    target_name: Option<&str>,
) -> Option<(usize, Monitor)> {
    let monitors = window.available_monitors().ok()?;
    if monitors.is_empty() {
        return None;
    }

    if let Some(name) = target_name {
        if let Some((idx, m)) = monitors
            .iter()
            .enumerate()
            .find(|(_, m)| m.name().map(|n| n.as_str()) == Some(name))
        {
            return Some((idx, m.clone()));
        }
    }

    if let Some(idx) = target_index {
        if let Some(m) = monitors.get(idx) {
            return Some((idx, m.clone()));
        }
    }

    if let Ok(Some(primary)) = window.primary_monitor() {
        if let Some((idx, m)) = monitors
            .iter()
            .enumerate()
            .find(|(_, m)| monitors_match(m, &primary))
        {
            return Some((idx, m.clone()));
        }
        return Some((0, primary));
    }

    Some((0, monitors[0].clone()))
}

fn calc_dock_geometry(
    monitor: &Monitor,
    scale_percent: u16,
    corner: &str,
    logical_margin: u16,
) -> (u32, u32, i32, i32, f64) {
    let m = monitor_metrics(monitor);
    let (logical_w, logical_h) = logical_size_for_scale(scale_percent);
    let work_w = (m.work_right - m.work_left).max(200) as u32;
    let work_h = (m.work_bottom - m.work_top).max(150) as u32;
    let phys_w = ((logical_w * m.scale).round() as u32).min(work_w);
    let phys_h = ((logical_h * m.scale).round() as u32).min(work_h);
    let margin = (clamp_edge_margin(logical_margin) as f64 * m.scale).round() as i32;

    let left = m.work_left + margin;
    let top = m.work_top + margin;
    let right = m.work_right - phys_w as i32 - margin;
    let bottom = m.work_bottom - phys_h as i32 - margin;

    let (x, y) = match corner {
        "top_left" => (left, top),
        "top_right" => (right, top),
        "bottom_left" => (left, bottom),
        _ => (right, bottom),
    };

    // Clamp strictly inside rcWork on mixed-DPI setups
    let max_x = (m.work_right - phys_w as i32).max(m.work_left);
    let max_y = (m.work_bottom - phys_h as i32).max(m.work_top);

    (
        phys_w,
        phys_h,
        x.clamp(m.work_left, max_x),
        y.clamp(m.work_top, max_y),
        m.scale,
    )
}

fn update_monitor_menu_checks(app: &AppHandle, active_index: usize) {
    let state = app.state::<AppState>();
    if let Ok(items) = state.monitor_items.lock() {
        for (idx, _, item) in items.iter() {
            let _ = item.set_checked(*idx == active_index);
        }
    };
}

fn update_size_menu_checks(app: &AppHandle, preset: &str) {
    let state = app.state::<AppState>();
    if let Ok(g) = state.size_small_item.lock() {
        if let Some(i) = g.as_ref() {
            let _ = i.set_checked(preset == "small");
        }
    }
    if let Ok(g) = state.size_medium_item.lock() {
        if let Some(i) = g.as_ref() {
            let _ = i.set_checked(preset == "medium");
        }
    }
    if let Ok(g) = state.size_large_item.lock() {
        if let Some(i) = g.as_ref() {
            let _ = i.set_checked(preset == "large");
        }
    };
}

fn is_point_inside_any_monitor(window: &WebviewWindow, x: i32, y: i32) -> bool {
    let Ok(monitors) = window.available_monitors() else {
        return false;
    };
    monitors.iter().any(|m| {
        let mm = monitor_metrics(m);
        x >= mm.work_left && x < mm.work_right && y >= mm.work_top && y < mm.work_bottom
    })
}

fn dock_on_monitor(
    app: &AppHandle,
    window: &WebviewWindow,
    monitor_index: usize,
    monitor: &Monitor,
    corner: &str,
) -> (i32, i32) {
    let (scale_pct, edge_margin) = app
        .state::<AppState>()
        .config
        .lock()
        .map(|c| (clamp_scale_percent(c.scale_percent), clamp_edge_margin(c.edge_margin_px)))
        .unwrap_or((100, DEFAULT_MARGIN_PX as u16));

    let (phys_w, phys_h, x, y, _scale) =
        calc_dock_geometry(monitor, scale_pct, corner, edge_margin);

    let state = app.state::<AppState>();
    state.repositioning.store(true, Ordering::SeqCst);

    // Step 1: Move window into target monitor region to trigger Windows DPI context switch
    let _ = window.set_position(Position::Physical(PhysicalPosition { x, y }));

    // Step 2: Explicitly apply exact target physical size via both Win32 & Tauri
    #[cfg(target_os = "windows")]
    win32_set_window_bounds(window, x, y, phys_w, phys_h);
    let _ = window.set_size(Size::Physical(PhysicalSize {
        width: phys_w,
        height: phys_h,
    }));

    // Step 3: Second calibration pass to neutralize WM_DPICHANGED auto-scaling/offset
    let _ = window.set_position(Position::Physical(PhysicalPosition { x, y }));
    #[cfg(target_os = "windows")]
    win32_set_window_bounds(window, x, y, phys_w, phys_h);

    state.repositioning.store(false, Ordering::SeqCst);

    let m_name = monitor.name().cloned();
    update_monitor_menu_checks(app, monitor_index);

    if let Ok(mut cfg) = state.config.lock() {
        cfg.corner = corner.to_string();
        cfg.monitor_index = Some(monitor_index);
        cfg.monitor_name = m_name;
        cfg.x = Some(x);
        cfg.y = Some(y);
        save_config(app, &cfg);
        let _ = app.emit("config-updated", cfg.clone());
    };
    (x, y)
}

fn apply_size_preset_internal(app: &AppHandle, preset: &str) {
    let normalized = match preset {
        "small" => "small",
        "large" => "large",
        _ => "medium",
    };
    let scale_pct = scale_percent_for_preset(normalized);

    {
        let state = app.state::<AppState>();
        if let Ok(mut cfg) = state.config.lock() {
            cfg.size_preset = normalized.to_string();
            cfg.scale_percent = scale_pct;
            save_config(app, &cfg);
            let _ = app.emit("config-updated", cfg.clone());
        };
    }

    update_size_menu_checks(app, normalized);
    apply_scale_and_dock_internal(app);
}

fn apply_scale_and_dock_internal(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let (corner, scale_pct, edge_margin, m_idx, m_name) = app
            .state::<AppState>()
            .config
            .lock()
            .map(|c| {
                (
                    c.corner.clone(),
                    clamp_scale_percent(c.scale_percent),
                    clamp_edge_margin(c.edge_margin_px),
                    c.monitor_index,
                    c.monitor_name.clone(),
                )
            })
            .unwrap_or_else(|_| ("bottom_right".to_string(), 100, DEFAULT_MARGIN_PX as u16, None, None));

        if corner == "custom" {
            if let Some((_, m)) = resolve_monitor_by_index_or_config(&window, m_idx, m_name.as_deref()) {
                let mm = monitor_metrics(&m);
                let (lw, lh) = logical_size_for_scale(scale_pct);
                let work_w = (mm.work_right - mm.work_left).max(200) as u32;
                let work_h = (mm.work_bottom - mm.work_top).max(150) as u32;
                let w = ((lw * mm.scale).round() as u32).min(work_w);
                let h = ((lh * mm.scale).round() as u32).min(work_h);
                if let Ok(pos) = window.outer_position() {
                    let max_x = (mm.work_right - w as i32).max(mm.work_left);
                    let max_y = (mm.work_bottom - h as i32).max(mm.work_top);
                    let cx = pos.x.clamp(mm.work_left, max_x);
                    let cy = pos.y.clamp(mm.work_top, max_y);
                    let state = app.state::<AppState>();
                    state.repositioning.store(true, Ordering::SeqCst);
                    #[cfg(target_os = "windows")]
                    win32_set_window_bounds(&window, cx, cy, w, h);
                    let _ = window.set_size(Size::Physical(PhysicalSize { width: w, height: h }));
                    let _ = window.set_position(Position::Physical(PhysicalPosition { x: cx, y: cy }));
                    state.repositioning.store(false, Ordering::SeqCst);
                }
            }
        } else {
            let _ = edge_margin;
            apply_corner_dock(app, &window, &corner);
        }
    }
}

fn apply_window_layer(app: &AppHandle, always_on_top: bool) {
    if let Some(window) = app.get_webview_window("main") {
        if always_on_top {
            let _ = window.set_always_on_bottom(false);
            let _ = window.set_always_on_top(true);
        } else {
            let _ = window.set_always_on_top(false);
            let _ = window.set_always_on_bottom(true);
        }
    }

    let state = app.state::<AppState>();
    if let Ok(guard) = state.pin_item.lock() {
        if let Some(item) = guard.as_ref() {
            let _ = item.set_checked(always_on_top);
        }
    }
    if let Ok(mut cfg) = state.config.lock() {
        cfg.always_on_top = always_on_top;
        save_config(app, &cfg);
        let _ = app.emit("config-updated", cfg.clone());
    };
}

fn apply_locked_internal(app: &AppHandle, locked: bool) {
    let state = app.state::<AppState>();
    if let Ok(guard) = state.lock_item.lock() {
        if let Some(item) = guard.as_ref() {
            let _ = item.set_checked(locked);
        }
    }
    if let Ok(mut cfg) = state.config.lock() {
        cfg.locked = locked;
        save_config(app, &cfg);
        let _ = app.emit("config-updated", cfg.clone());
    };
    if !locked {
        restore_hover_hidden_window(app);
    }
}

fn apply_lang_mode_internal(app: &AppHandle, mode: &str) {
    let normalized = match mode {
        "zh" => "zh",
        "en" => "en",
        _ => "auto",
    };

    let state = app.state::<AppState>();
    if let Ok(mut cfg) = state.config.lock() {
        cfg.lang_mode = normalized.to_string();
        save_config(app, &cfg);
        let _ = app.emit("config-updated", cfg.clone());
    };
    refresh_tray_labels(app);
}

fn apply_airport_internal(app: &AppHandle, code: &str) {
    let upper = code.trim().to_uppercase();
    let state = app.state::<AppState>();
    let (name_zh, name_en) = state
        .config
        .lock()
        .ok()
        .and_then(|c| find_user_airport(&c, &upper).map(|(zh, en, _)| (zh, en)))
        .unwrap_or_else(|| (format!("{} 机场", upper), format!("{} AIRPORT", upper)));

    if let Ok(items) = state.airport_items.lock() {
        for (item_code, item) in items.iter() {
            let _ = item.set_checked(item_code.eq_ignore_ascii_case(&upper));
        }
    }
    if let Ok(mut cfg) = state.config.lock() {
        cfg.airport_code = upper;
        cfg.airport_name = name_zh;
        cfg.airport_name_en = name_en;
        save_config(app, &cfg);
        let _ = app.emit("config-updated", cfg.clone());
    };
    refresh_tray_labels(app);
}

fn rebuild_airport_menu(app: &AppHandle, airports: &[UserAirport], active_code: &str) {
    let state = app.state::<AppState>();
    let submenu_opt = state.airport_submenu.lock().ok().and_then(|g| g.clone());
    let Some(submenu) = submenu_opt else {
        return;
    };
    if let Ok(existing) = submenu.items() {
        for item in existing {
            let _ = submenu.remove(&item);
        }
    }
    let mut new_items = Vec::new();
    for ap in airports {
        let id = format!("ap_{}", ap.code.to_lowercase());
        let label = format!("{} · {}", ap.code, ap.name_zh);
        if let Ok(item) = CheckMenuItem::with_id(
            app,
            id,
            label,
            true,
            active_code.eq_ignore_ascii_case(&ap.code),
            None::<&str>,
        ) {
            let _ = submenu.append(&item);
            new_items.push((ap.code.clone(), item));
        }
    }
    if let Ok(mut guard) = state.airport_items.lock() {
        *guard = new_items;
    };
}

fn apply_corner_dock(app: &AppHandle, window: &WebviewWindow, corner: &str) -> Option<(i32, i32)> {
    let (target_idx, target_name) = app
        .state::<AppState>()
        .config
        .lock()
        .map(|c| (c.monitor_index, c.monitor_name.clone()))
        .unwrap_or((None, None));
    let (idx, monitor) =
        resolve_monitor_by_index_or_config(window, target_idx, target_name.as_deref())?;
    Some(dock_on_monitor(app, window, idx, &monitor, corner))
}

fn switch_to_monitor_index(app: &AppHandle, index: usize) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let Ok(monitors) = window.available_monitors() else {
        return;
    };
    let Some(monitor) = monitors.get(index) else {
        return;
    };
    let corner = app
        .state::<AppState>()
        .config
        .lock()
        .map(|c| c.corner.clone())
        .unwrap_or_else(|_| "bottom_right".to_string());
    dock_on_monitor(app, &window, index, monitor, &corner);
}

fn snap_window_to_edge_and_persist(app: &AppHandle, window: &WebviewWindow) {
    let Some(pos) = window.outer_position().ok() else {
        return;
    };
    let Some(win_size) = window.outer_size().ok() else {
        return;
    };
    let Some(monitor) = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten())
    else {
        return;
    };

    let mm = monitor_metrics(&monitor);
    let min_x = mm.work_left;
    let min_y = mm.work_top;
    let max_x = mm.work_right - win_size.width as i32;
    let max_y = mm.work_bottom - win_size.height as i32;

    let mut nx = pos.x;
    let mut ny = pos.y;

    if (pos.x - min_x).abs() < SNAP_THRESHOLD_PX {
        nx = min_x;
    } else if (pos.x - max_x).abs() < SNAP_THRESHOLD_PX {
        nx = max_x;
    }

    if (pos.y - min_y).abs() < SNAP_THRESHOLD_PX {
        ny = min_y;
    } else if (pos.y - max_y).abs() < SNAP_THRESHOLD_PX {
        ny = max_y;
    }

    if nx != pos.x || ny != pos.y {
        let _ = window.set_position(Position::Physical(PhysicalPosition { x: nx, y: ny }));
    }

    let current_idx = window
        .available_monitors()
        .ok()
        .and_then(|list| list.iter().position(|m| monitors_match(m, &monitor)));
    if let Some(idx) = current_idx {
        update_monitor_menu_checks(app, idx);
    }

    let state = app.state::<AppState>();
    let (scale_pct, edge_margin) = state
        .config
        .lock()
        .map(|c| (clamp_scale_percent(c.scale_percent), clamp_edge_margin(c.edge_margin_px)))
        .unwrap_or((100, DEFAULT_MARGIN_PX as u16));
    // Detect whether user snapped to one of the 4 dock corners or dropped at a custom spot
    let snapped_corner = ["top_left", "top_right", "bottom_left", "bottom_right"]
        .into_iter()
        .find(|c| {
            let (_, _, cx, cy, _) = calc_dock_geometry(&monitor, scale_pct, c, edge_margin);
            (nx - cx).abs() <= 4 && (ny - cy).abs() <= 4
        })
        .unwrap_or("custom");

    if let Ok(mut cfg) = state.config.lock() {
        cfg.corner = snapped_corner.to_string();
        cfg.x = Some(nx);
        cfg.y = Some(ny);
        if let Some(idx) = current_idx {
            cfg.monitor_index = Some(idx);
            cfg.monitor_name = monitor.name().cloned();
        }
        save_config(app, &cfg);
    };
}

fn set_mode_internal(app: &AppHandle, mode: &str) {
    let normalized = if mode == "arrivals" {
        "arrivals".to_string()
    } else {
        "departures".to_string()
    };
    let state = app.state::<AppState>();
    if let Ok(mut cfg) = state.config.lock() {
        cfg.mode = normalized;
        save_config(app, &cfg);
        let _ = app.emit("config-updated", cfg.clone());
    };
}

fn set_autostart_internal(app: &AppHandle, enabled: bool) {
    let autolaunch = app.autolaunch();
    let res = if enabled {
        autolaunch.enable()
    } else {
        autolaunch.disable()
    };
    let actual = if res.is_ok() {
        enabled
    } else {
        autolaunch.is_enabled().unwrap_or(false)
    };
    let state = app.state::<AppState>();
    if let Ok(mut cfg) = state.config.lock() {
        cfg.autostart = actual;
        save_config(app, &cfg);
        let _ = app.emit("config-updated", cfg.clone());
    };
}

/// Eliminate Windows 11 forced 1px border & rounded-corner halo using DWM + Win32 style flags,
/// plus subtle Acrylic vibrancy.
fn try_apply_vibrancy(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "dwmapi")]
        extern "system" {
            fn DwmSetWindowAttribute(
                hwnd: isize,
                dw_attribute: u32,
                pv_attribute: *const u32,
                cb_attribute: u32,
            ) -> i32;
        }

        #[link(name = "user32")]
        extern "system" {
            fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
            fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
            fn SetWindowPos(
                hwnd: isize,
                hwnd_insert_after: isize,
                x: i32,
                y: i32,
                cx: i32,
                cy: i32,
                u_flags: u32,
            ) -> i32;
        }

        const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
        const DWMWCP_DONOTROUND: u32 = 1;
        const DWMWA_BORDER_COLOR: u32 = 34;
        const DWMWA_COLOR_NONE: u32 = 0xFFFFFFFE;

        const GWL_STYLE: i32 = -16;
        const WS_BORDER: isize = 0x0080_0000;
        const WS_THICKFRAME: isize = 0x0004_0000;
        const SWP_NOMOVE: u32 = 0x0002;
        const SWP_NOSIZE: u32 = 0x0001;
        const SWP_NOZORDER: u32 = 0x0004;
        const SWP_NOACTIVATE: u32 = 0x0010;
        const SWP_FRAMECHANGED: u32 = 0x0020;

        if let Ok(hwnd) = window.hwnd() {
            let h = hwnd.0 as isize;
            unsafe {
                // 1. Prevent Win11 forced large rounded corners
                let corner_pref: u32 = DWMWCP_DONOTROUND;
                let _ = DwmSetWindowAttribute(
                    h,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    &corner_pref as *const u32,
                    std::mem::size_of::<u32>() as u32,
                );

                // 2. Disable Win11 automatic 1px light/white border on borderless windows
                let border_color: u32 = DWMWA_COLOR_NONE;
                let _ = DwmSetWindowAttribute(
                    h,
                    DWMWA_BORDER_COLOR,
                    &border_color as *const u32,
                    std::mem::size_of::<u32>() as u32,
                );

                // 3. Strip WS_BORDER & WS_THICKFRAME native frame styles
                let style = GetWindowLongPtrW(h, GWL_STYLE);
                let cleaned = style & !(WS_BORDER | WS_THICKFRAME);
                if cleaned != style {
                    let _ = SetWindowLongPtrW(h, GWL_STYLE, cleaned);
                    let _ = SetWindowPos(
                        h,
                        0,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                    );
                }
            }
        }

        apply_surface_vibrancy(window, false);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

fn apply_surface_vibrancy(window: &WebviewWindow, solid_background: bool) {
    #[cfg(target_os = "windows")]
    {
        if solid_background {
            let _ = window_vibrancy::clear_acrylic(window);
        } else {
            let _ = window_vibrancy::apply_acrylic(window, Some((5, 11, 24, 150)));
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, solid_background);
    }
}

fn system_prefers_zh() -> bool {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetUserDefaultUILanguage() -> u16;
        }
        let lang_id = unsafe { GetUserDefaultUILanguage() };
        // Primary language ID 0x04 == LANG_CHINESE
        (lang_id & 0x03FF) == 0x04
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

fn tray_uses_zh(lang_mode: &str) -> bool {
    match lang_mode {
        "en" => false,
        "zh" => true,
        _ => system_prefers_zh(),
    }
}

fn refresh_tray_labels(app: &AppHandle) {
    let state = app.state::<AppState>();
    let (airport_code, ui_lang) = state
        .config
        .lock()
        .map(|c| (c.airport_code.clone(), c.ui_lang.clone()))
        .unwrap_or_else(|_| ("HKG".to_string(), "auto".to_string()));
    let zh = tray_uses_zh(&ui_lang);
    let hidden_by_hover = state.hidden_by_hover.load(Ordering::SeqCst);
    let visible = hidden_by_hover
        || app
            .get_webview_window("main")
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(true);

    let show_label = match (visible, zh) {
        (true, true) => "隐藏看板",
        (true, false) => "Hide Board",
        (false, true) => "显示看板",
        (false, false) => "Show Board",
    };
    let ap_label = if zh {
        format!("切换机场 ({})", airport_code)
    } else {
        format!("Switch Airport ({})", airport_code)
    };

    if let Ok(g) = state.show_item.lock() {
        if let Some(i) = g.as_ref() {
            let _ = i.set_text(show_label);
        }
    }
    if let Ok(g) = state.refresh_item.lock() {
        if let Some(i) = g.as_ref() {
            let _ = i.set_text(if zh { "立即刷新数据" } else { "Refresh Now" });
        }
    }
    if let Ok(g) = state.airport_submenu.lock() {
        if let Some(s) = g.as_ref() {
            let _ = s.set_text(&ap_label);
        }
    }
    if let Ok(g) = state.layout_submenu.lock() {
        if let Some(s) = g.as_ref() {
            let _ = s.set_text(if zh { "大小与位置" } else { "Layout && Display" });
        }
    }
    if let Ok(g) = state.size_submenu.lock() {
        if let Some(s) = g.as_ref() {
            let _ = s.set_text(if zh { "窗口大小" } else { "Window Size" });
        }
    }
    if let Ok(g) = state.size_small_item.lock() {
        if let Some(i) = g.as_ref() {
            let _ = i.set_text(if zh { "小号 (380 × 250)" } else { "Small (380 × 250)" });
        }
    }
    if let Ok(g) = state.size_medium_item.lock() {
        if let Some(i) = g.as_ref() {
            let _ = i.set_text(if zh { "标准 (440 × 290)" } else { "Medium (440 × 290)" });
        }
    }
    if let Ok(g) = state.size_large_item.lock() {
        if let Some(i) = g.as_ref() {
            let _ = i.set_text(if zh { "大号 (520 × 340)" } else { "Large (520 × 340)" });
        }
    }
    if let Ok(g) = state.monitor_submenu.lock() {
        if let Some(s) = g.as_ref() {
            let _ = s.set_text(if zh { "切换屏幕" } else { "Monitor" });
        }
    }
    if let Ok(g) = state.corner_submenu.lock() {
        if let Some(s) = g.as_ref() {
            let _ = s.set_text(if zh { "切换角落" } else { "Corner" });
        }
    }
    if let Ok(g) = state.corner_tl_item.lock() {
        if let Some(i) = g.as_ref() {
            let _ = i.set_text(if zh { "左上角" } else { "Top Left" });
        }
    }
    if let Ok(g) = state.corner_tr_item.lock() {
        if let Some(i) = g.as_ref() {
            let _ = i.set_text(if zh { "右上角" } else { "Top Right" });
        }
    }
    if let Ok(g) = state.corner_bl_item.lock() {
        if let Some(i) = g.as_ref() {
            let _ = i.set_text(if zh { "左下角" } else { "Bottom Left" });
        }
    }
    if let Ok(g) = state.corner_br_item.lock() {
        if let Some(i) = g.as_ref() {
            let _ = i.set_text(if zh { "右下角" } else { "Bottom Right" });
        }
    }
    if let Ok(g) = state.lock_item.lock() {
        if let Some(i) = g.as_ref() {
            let _ = i.set_text(if zh { "锁定位置" } else { "Lock Position" });
        }
    }
    if let Ok(g) = state.pin_item.lock() {
        if let Some(i) = g.as_ref() {
            let _ = i.set_text(if zh { "置顶显示" } else { "Always on Top" });
        }
    }
    if let Ok(g) = state.settings_item.lock() {
        if let Some(i) = g.as_ref() {
            let _ = i.set_text(if zh { "偏好设置..." } else { "Settings..." });
        }
    }
    if let Ok(g) = state.quit_item.lock() {
        if let Some(i) = g.as_ref() {
            let _ = i.set_text(if zh { "退出" } else { "Quit" });
        }
    }
    if let Some(tray) = app.tray_by_id("fids-tray") {
        let _ = tray.set_tooltip(Some(format!("Airport FIDS · {}", airport_code)));
    }
}

fn toggle_main_window_visibility(app: &AppHandle) {
    let state = app.state::<AppState>();
    let was_hover_hidden = state.hidden_by_hover.swap(false, Ordering::SeqCst);
    if let Some(w) = app.get_webview_window("main") {
        if was_hover_hidden {
            // Tray label showed "Hide Board" during hover dodge, so complete manual hide cleanly.
            let _ = w.hide();
        } else if w.is_visible().unwrap_or(false) {
            let _ = w.hide();
        } else {
            let _ = w.show();
            let _ = w.unminimize();
        }
    }
    refresh_tray_labels(app);
}

#[cfg(target_os = "windows")]
fn win32_show_window(hwnd: isize, cmd_show: i32) {
    #[link(name = "user32")]
    extern "system" {
        fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
    }
    unsafe {
        let _ = ShowWindow(hwnd, cmd_show);
    }
}

fn restore_hover_hidden_window(app: &AppHandle) {
    let state = app.state::<AppState>();
    if !state.hidden_by_hover.swap(false, Ordering::SeqCst) {
        return;
    }
    #[cfg(target_os = "windows")]
    if let Some(w) = app.get_webview_window("main") {
        if let Ok(hwnd) = w.hwnd() {
            const SW_SHOWNOACTIVATE: i32 = 4;
            win32_show_window(hwnd.0 as isize, SW_SHOWNOACTIVATE);
        }
    }
    refresh_tray_labels(app);
}

#[tauri::command]
fn trigger_hover_hide(app: AppHandle) -> bool {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        return false;
    }

    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct RECT {
            left: i32,
            top: i32,
            right: i32,
            bottom: i32,
        }

        #[repr(C)]
        #[derive(Clone, Copy)]
        struct POINT {
            x: i32,
            y: i32,
        }

        #[link(name = "user32")]
        extern "system" {
            fn GetAsyncKeyState(v_key: i32) -> i16;
            fn GetWindowRect(hwnd: isize, lp_rect: *mut RECT) -> i32;
            fn GetCursorPos(lp_point: *mut POINT) -> i32;
        }

        const VK_MENU: i32 = 0x12; // Alt key
        const SW_HIDE: i32 = 0;
        const SW_SHOWNOACTIVATE: i32 = 4;
        const HYSTERESIS_PX: i32 = 8;
        const EXIT_DEBOUNCE_MS: u128 = 250;
        const POLL_INTERVAL_MS: u64 = 120;

        let state = app.state::<AppState>();
        let (enabled, locked) = state
            .config
            .lock()
            .map(|c| (c.hover_auto_hide, c.locked))
            .unwrap_or((false, true));
        if !enabled || !locked {
            return false;
        }
        if state.hidden_by_hover.load(Ordering::SeqCst) {
            return false;
        }

        let Some(win) = app.get_webview_window("main") else {
            return false;
        };
        // Ignore if manually hidden via tray.
        if !win.is_visible().unwrap_or(false) {
            return false;
        }

        // Allow normal interaction while Alt key is held down.
        let alt_down = unsafe { GetAsyncKeyState(VK_MENU) < 0 };
        if alt_down {
            return false;
        }

        let Ok(hwnd_raw) = win.hwnd() else {
            return false;
        };
        let hwnd = hwnd_raw.0 as isize;

        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if unsafe { GetWindowRect(hwnd, &mut rect as *mut RECT) } == 0 {
            return false;
        }

        if state
            .hover_watcher_running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return false;
        }

        let expanded = RECT {
            left: rect.left - HYSTERESIS_PX,
            top: rect.top - HYSTERESIS_PX,
            right: rect.right + HYSTERESIS_PX,
            bottom: rect.bottom + HYSTERESIS_PX,
        };

        state.hidden_by_hover.store(true, Ordering::SeqCst);
        win32_show_window(hwnd, SW_HIDE);

        let hidden_flag = Arc::clone(&state.hidden_by_hover);
        let running_flag = Arc::clone(&state.hover_watcher_running);
        let app_handle = app.clone();

        std::thread::spawn(move || {
            let mut outside_since: Option<std::time::Instant> = None;

            loop {
                std::thread::sleep(std::time::Duration::from_millis(POLL_INTERVAL_MS));

                // Stop immediately if tray toggle or settings restore already cleared the flag.
                if !hidden_flag.load(Ordering::SeqCst) {
                    break;
                }

                // Restore immediately if user disabled hoverAutoHide or unlocked the widget.
                let still_active = app_handle
                    .state::<AppState>()
                    .config
                    .lock()
                    .map(|c| c.hover_auto_hide && c.locked)
                    .unwrap_or(false);
                if !still_active {
                    if hidden_flag.swap(false, Ordering::SeqCst) {
                        win32_show_window(hwnd, SW_SHOWNOACTIVATE);
                        refresh_tray_labels(&app_handle);
                    }
                    break;
                }

                let mut pt = POINT { x: 0, y: 0 };
                let ok = unsafe { GetCursorPos(&mut pt as *mut POINT) };
                if ok == 0 {
                    continue;
                }

                let is_outside = pt.x < expanded.left
                    || pt.x > expanded.right
                    || pt.y < expanded.top
                    || pt.y > expanded.bottom;

                if is_outside {
                    let start = *outside_since.get_or_insert_with(std::time::Instant::now);
                    if start.elapsed().as_millis() >= EXIT_DEBOUNCE_MS {
                        if hidden_flag.swap(false, Ordering::SeqCst) {
                            win32_show_window(hwnd, SW_SHOWNOACTIVATE);
                            refresh_tray_labels(&app_handle);
                        }
                        break;
                    }
                } else {
                    outside_since = None;
                }
            }

            running_flag.store(false, Ordering::SeqCst);
        });
        true
    }
}

/// Embedded high-contrast 64×64 PNG rendered from `icons/tray-icon.svg` (reuses Material Icons flight_takeoff).
fn load_tray_icon() -> Image<'static> {
    Image::from_bytes(include_bytes!("../icons/tray-64.png"))
        .expect("embedded icons/tray-64.png must be valid PNG")
}

#[tauri::command]
fn get_config(state: State<'_, AppState>) -> AppConfig {
    state.config.lock().map(|c| c.clone()).unwrap_or_default()
}

#[tauri::command]
fn set_mode(app: AppHandle, mode: String) -> AppConfig {
    set_mode_internal(&app, &mode);
    app.state::<AppState>()
        .config
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default()
}

#[tauri::command]
fn set_lang_mode(app: AppHandle, lang_mode: String) -> AppConfig {
    apply_lang_mode_internal(&app, &lang_mode);
    app.state::<AppState>()
        .config
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default()
}

#[tauri::command]
fn set_airport(app: AppHandle, code: String) -> AppConfig {
    apply_airport_internal(&app, &code);
    app.state::<AppState>()
        .config
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default()
}

#[tauri::command]
fn set_always_on_top(app: AppHandle, enabled: bool) -> AppConfig {
    apply_window_layer(&app, enabled);
    app.state::<AppState>()
        .config
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default()
}

#[tauri::command]
fn set_locked(app: AppHandle, locked: bool) -> AppConfig {
    apply_locked_internal(&app, locked);
    app.state::<AppState>()
        .config
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default()
}

#[tauri::command]
fn snap_to_corner(app: AppHandle, corner: String) -> AppConfig {
    if let Some(window) = app.get_webview_window("main") {
        apply_corner_dock(&app, &window, &corner);
    }
    app.state::<AppState>()
        .config
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default()
}

#[tauri::command]
fn set_size_preset(app: AppHandle, preset: String) -> AppConfig {
    apply_size_preset_internal(&app, &preset);
    app.state::<AppState>()
        .config
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default()
}

#[tauri::command]
fn switch_monitor(app: AppHandle, index: usize) -> AppConfig {
    switch_to_monitor_index(&app, index);
    app.state::<AppState>()
        .config
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default()
}

#[tauri::command]
fn snap_if_near_edge(app: AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        snap_window_to_edge_and_persist(&app, &window);
    }
}

#[tauri::command]
fn set_autostart(app: AppHandle, enabled: bool) -> AppConfig {
    set_autostart_internal(&app, enabled);
    app.state::<AppState>()
        .config
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSnapshot {
    pub config: AppConfig,
    pub skylink_quota: SkylinkQuota,
    pub variflight_quota: QuotaState,
    pub config_dir: String,
    pub cache_size_bytes: u64,
    pub system_prefers_zh: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSavePayload {
    pub airport_code: String,
    pub mode: String,
    pub lang_mode: String,
    #[serde(default = "default_lang_mode")]
    pub ui_lang: String,
    #[serde(default = "default_true")]
    pub status_alerts: bool,
    #[serde(default)]
    pub hover_auto_hide: bool,
    #[serde(default = "default_true")]
    pub fullscreen_auto_sleep: bool,
    #[serde(default)]
    pub auto_rotate_cached: bool,
    #[serde(default = "default_rotate_interval")]
    pub auto_rotate_interval_sec: u16,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_theme_layout")]
    pub theme_layout: String,
    #[serde(default = "default_bg_opacity")]
    pub bg_opacity: f32,
    #[serde(default)]
    pub solid_background: bool,
    #[serde(default = "default_scale_sentinel")]
    pub scale_percent: u16,
    #[serde(default = "default_edge_margin")]
    pub edge_margin_px: u16,
    #[serde(default = "default_logo_style")]
    pub alliance_logo_style: String,
    #[serde(default = "default_flip_interval")]
    pub bilingual_flip_interval_sec: u16,
    #[serde(default = "default_codeshare_interval")]
    pub codeshare_interval_sec: u16,
    #[serde(default = "default_sort_mode")]
    pub flight_sort_mode: String,
    #[serde(default)]
    pub toast_statuses: ToastStatuses,
    #[serde(default = "default_toast_motion")]
    pub toast_motion_mode: String,
    #[serde(default = "default_toast_sweep")]
    pub toast_sweep_sec: f32,
    #[serde(default = "default_toast_pause")]
    pub toast_pause_sec: f32,
    pub size_preset: String,
    pub always_on_top: bool,
    pub locked: bool,
    pub autostart: bool,
    pub skylink_api_key: String,
    pub variflight_mcp_key: String,
    pub api_url: String,
    pub api_key: String,
    #[serde(default)]
    pub airports: Option<Vec<UserAirport>>,
}

#[cfg(target_os = "windows")]
fn apply_dark_titlebar(window: &WebviewWindow) {
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            dw_attribute: u32,
            pv_attribute: *const u32,
            cb_attribute: u32,
        ) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
        fn SetWindowPos(
            hwnd: isize,
            hwnd_insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> i32;
    }

    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_CAPTION_COLOR: u32 = 35;
    const DWMWA_TEXT_COLOR: u32 = 36;
    // COLORREF is 0x00BBGGRR: #06132b -> R=0x06, G=0x13, B=0x2B
    const CAPTION_BG_NAVY: u32 = 0x002B_1306;
    const CAPTION_TEXT_LIGHT: u32 = 0x00F5_F0EC;
    const GWL_STYLE: i32 = -16;
    const WS_MAXIMIZEBOX: isize = 0x0001_0000;
    const WS_THICKFRAME: isize = 0x0004_0000;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_FRAMECHANGED: u32 = 0x0020;

    if let Ok(hwnd) = window.hwnd() {
        let h = hwnd.0 as isize;
        unsafe {
            let dark: u32 = 1;
            let _ = DwmSetWindowAttribute(
                h,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const u32,
                std::mem::size_of::<u32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                h,
                DWMWA_CAPTION_COLOR,
                &CAPTION_BG_NAVY as *const u32,
                std::mem::size_of::<u32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                h,
                DWMWA_TEXT_COLOR,
                &CAPTION_TEXT_LIGHT as *const u32,
                std::mem::size_of::<u32>() as u32,
            );
            // Strip WS_MAXIMIZEBOX & WS_THICKFRAME so Windows removes the grayed-out square button
            let style = GetWindowLongPtrW(h, GWL_STYLE);
            let cleaned = style & !(WS_MAXIMIZEBOX | WS_THICKFRAME);
            if cleaned != style {
                let _ = SetWindowLongPtrW(h, GWL_STYLE, cleaned);
                let _ = SetWindowPos(
                    h,
                    0,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
    }
}

fn build_settings_snapshot(app: &AppHandle) -> SettingsSnapshot {
    let cfg = app
        .state::<AppState>()
        .config
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();
    let mut sl_q = load_skylink_quota(&skylink_quota_file_path(app));
    sl_q.normalize_for_now();
    let mut vf_q = load_quota(&quota_file_path(app));
    vf_q.normalize_for_now();
    if let Ok(mut g) = app.state::<AppState>().skylink_quota.lock() {
        *g = sl_q.clone();
    };
    if let Ok(mut g) = app.state::<AppState>().quota.lock() {
        *g = vf_q.clone();
    };
    let cache_size_bytes = fs::metadata(cache_file_path(app))
        .map(|m| m.len())
        .unwrap_or(0);
    SettingsSnapshot {
        config: cfg,
        skylink_quota: sl_q,
        variflight_quota: vf_q,
        config_dir: config_dir(app).to_string_lossy().to_string(),
        cache_size_bytes,
        system_prefers_zh: system_prefers_zh(),
    }
}

#[tauri::command]
fn reset_skylink_quota(app: AppHandle) -> SettingsSnapshot {
    let mut sl_q = SkylinkQuota::default();
    sl_q.used = 0;
    let path = skylink_quota_file_path(&app);
    save_skylink_quota(&path, &sl_q);
    if let Ok(mut g) = app.state::<AppState>().skylink_quota.lock() {
        *g = sl_q;
    };
    build_settings_snapshot(&app)
}

/// Refreshes real SkyLink quota headers and main board data in a single request (no double billing).
#[tauri::command]
async fn manual_refresh_skylink_quota(app: AppHandle) -> Result<SettingsSnapshot, String> {
    let (active_code, mode, skylink_key, probe_fallback) = app
        .state::<AppState>()
        .config
        .lock()
        .map(|c| {
            let fallback = c
                .airports
                .iter()
                .map(|a| a.code.clone())
                .find(|code| !providers::is_free_direct_airport(code))
                .unwrap_or_else(|| "PEK".to_string());
            (
                c.airport_code.clone(),
                c.mode.clone(),
                c.skylink_api_key.clone(),
                fallback,
            )
        })
        .unwrap_or_else(|_| ("HKG".into(), "departures".into(), String::new(), "PEK".into()));

    if skylink_key.trim().is_empty() {
        let _ = app.emit(
            "refresh-requested",
            serde_json::json!({ "force": true, "useVariflight": false }),
        );
        return Ok(build_settings_snapshot(&app));
    }

    let (today_date, _, _) = providers::snapshot_local_time();
    let target_code = if !providers::is_free_direct_airport(&active_code) {
        active_code.clone()
    } else {
        probe_fallback
    };

    let _ = try_fetch_skylink_inner(&app, &target_code, &mode, &today_date, &skylink_key, true).await;

    // Notify main board to pick up cached data immediately (force only if active airport is free direct)
    let is_active_free = providers::is_free_direct_airport(&active_code);
    let _ = app.emit(
        "refresh-requested",
        serde_json::json!({ "force": is_active_free, "useVariflight": false }),
    );

    Ok(build_settings_snapshot(&app))
}

/// Lazy-create the standalone Settings window; closing it truly destroys WebView2 (0 MB idle).
fn open_settings_window(app: &AppHandle) {
    if let Some(existing) = app.get_webview_window("settings") {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return;
    }

    let ui_lang = app
        .state::<AppState>()
        .config
        .lock()
        .map(|c| c.ui_lang.clone())
        .unwrap_or_else(|_| "auto".to_string());
    let title = if tray_uses_zh(&ui_lang) {
        "偏好设置 · Airport FIDS"
    } else {
        "Settings · Airport FIDS"
    };

    // Compute compact height clamped safely inside primary monitor work area
    let max_h = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| {
            let mm = monitor_metrics(&m);
            ((mm.work_bottom - mm.work_top) as f64 / mm.scale - 48.0).max(360.0)
        })
        .unwrap_or(440.0);
    let win_h = 490.0_f64.min(max_h);

    if let Ok(win) = WebviewWindowBuilder::new(
        app,
        "settings",
        WebviewUrl::App("index.html".into()),
    )
    .title(title)
    .inner_size(540.0, win_h)
    .resizable(false)
    .maximizable(false)
    .minimizable(true)
    .decorations(true)
    .transparent(false)
    .shadow(true)
    .skip_taskbar(false)
    .center()
    .initialization_script("window.location.hash = '#settings';")
    .build()
    {
        #[cfg(target_os = "windows")]
        {
            apply_dark_titlebar(&win);
            let _ = win.set_maximizable(false);
            let _ = win.set_resizable(false);
            apply_dark_titlebar(&win);
        }
    }
}

#[tauri::command]
fn get_settings_snapshot(app: AppHandle) -> SettingsSnapshot {
    build_settings_snapshot(&app)
}

#[tauri::command]
fn save_settings(app: AppHandle, payload: SettingsSavePayload) -> SettingsSnapshot {
    // Capture previous values to detect what needs live side-effects (never log keys!)
    let (prev_sky_key, prev_scale, prev_margin, prev_solid, prev_sort, prev_top, prev_locked, prev_autostart, prev_fs_sleep) = app
        .state::<AppState>()
        .config
        .lock()
        .map(|c| {
            (
                c.skylink_api_key.clone(),
                clamp_scale_percent(c.scale_percent),
                clamp_edge_margin(c.edge_margin_px),
                c.solid_background,
                normalize_sort_mode(&c.flight_sort_mode),
                c.always_on_top,
                c.locked,
                c.autostart,
                c.fullscreen_auto_sleep,
            )
        })
        .unwrap_or((String::new(), 100, DEFAULT_MARGIN_PX as u16, false, "active_priority".into(), false, true, false, true));

    let sanitized_airports = payload.airports.map(sanitize_user_airports);
    let mut upper_code = payload.airport_code.trim().to_ascii_uppercase();
    if let Some(ref list) = sanitized_airports {
        if !list.iter().any(|p| p.code.eq_ignore_ascii_case(&upper_code)) {
            upper_code = list[0].code.clone();
        }
    }
    let (name_zh, name_en) = if let Some(ref list) = sanitized_airports {
        if let Some(ap) = list.iter().find(|p| p.code.eq_ignore_ascii_case(&upper_code)) {
            (ap.name_zh.clone(), ap.name_en.clone())
        } else {
            (format!("{} 机场", upper_code), format!("{} AIRPORT", upper_code))
        }
    } else if let Some(preset) = find_preset(&upper_code) {
        (preset.name_zh.to_string(), preset.name_en.to_string())
    } else {
        (format!("{} 机场", upper_code), format!("{} AIRPORT", upper_code))
    };
    let norm_mode = if payload.mode == "arrivals" {
        "arrivals".to_string()
    } else {
        "departures".to_string()
    };
    let norm_lang = match payload.lang_mode.as_str() {
        "zh" | "en" => payload.lang_mode.clone(),
        _ => "auto".to_string(),
    };
    let norm_ui_lang = match payload.ui_lang.as_str() {
        "zh" | "en" => payload.ui_lang.clone(),
        _ => "auto".to_string(),
    };
    let norm_theme = normalize_theme(&payload.theme);
    let norm_layout = normalize_theme_layout(&payload.theme_layout);
    let norm_rotate_sec = clamp_rotate_interval(payload.auto_rotate_interval_sec);
    let norm_opacity = clamp_bg_opacity(payload.bg_opacity);
    let norm_scale = if payload.scale_percent == 0 {
        scale_percent_for_preset(&payload.size_preset)
    } else {
        clamp_scale_percent(payload.scale_percent)
    };
    let norm_size = preset_for_scale_percent(norm_scale).to_string();
    let norm_margin = clamp_edge_margin(payload.edge_margin_px);
    let norm_logo_style = normalize_logo_style(&payload.alliance_logo_style);
    let norm_flip_sec = clamp_flip_interval(payload.bilingual_flip_interval_sec);
    let norm_cs_sec = clamp_codeshare_interval(payload.codeshare_interval_sec);
    let norm_sort = normalize_sort_mode(&payload.flight_sort_mode);
    let norm_toast_motion = normalize_toast_motion(&payload.toast_motion_mode);
    let norm_toast_sweep = clamp_toast_sweep(payload.toast_sweep_sec);
    let norm_toast_pause = clamp_toast_pause(payload.toast_pause_sec);
    let new_sky_key = payload.skylink_api_key.trim().to_string();
    let new_vf_key = payload.variflight_mcp_key.trim().to_string();
    let new_api_url = {
        let t = payload.api_url.trim();
        if t.is_empty() { None } else { Some(t.to_string()) }
    };
    let new_api_key = {
        let t = payload.api_key.trim();
        if t.is_empty() { None } else { Some(t.to_string()) }
    };
    let skylink_key_changed = new_sky_key != prev_sky_key.trim() && !new_sky_key.is_empty();

    let updated_cfg = {
        let state = app.state::<AppState>();
        let out = if let Ok(mut cfg) = state.config.lock() {
            cfg.airport_code = upper_code.clone();
            cfg.airport_name = name_zh;
            cfg.airport_name_en = name_en;
            cfg.mode = norm_mode;
            cfg.lang_mode = norm_lang.clone();
            cfg.ui_lang = norm_ui_lang.clone();
            cfg.status_alerts = payload.status_alerts;
            cfg.hover_auto_hide = payload.hover_auto_hide;
            cfg.fullscreen_auto_sleep = payload.fullscreen_auto_sleep;
            cfg.auto_rotate_cached = payload.auto_rotate_cached;
            cfg.auto_rotate_interval_sec = norm_rotate_sec;
            cfg.theme = norm_theme;
            cfg.theme_layout = norm_layout;
            cfg.bg_opacity = norm_opacity;
            cfg.solid_background = payload.solid_background;
            cfg.scale_percent = norm_scale;
            cfg.edge_margin_px = norm_margin;
            cfg.alliance_logo_style = norm_logo_style;
            cfg.bilingual_flip_interval_sec = norm_flip_sec;
            cfg.codeshare_interval_sec = norm_cs_sec;
            cfg.flight_sort_mode = norm_sort.clone();
            cfg.toast_statuses = payload.toast_statuses;
            cfg.toast_motion_mode = norm_toast_motion;
            cfg.toast_sweep_sec = norm_toast_sweep;
            cfg.toast_pause_sec = norm_toast_pause;
            cfg.size_preset = norm_size.clone();
            cfg.always_on_top = payload.always_on_top;
            cfg.locked = payload.locked;
            cfg.skylink_api_key = new_sky_key;
            cfg.variflight_mcp_key = new_vf_key;
            cfg.api_url = new_api_url;
            cfg.api_key = new_api_key;
            if let Some(list) = sanitized_airports.clone() {
                cfg.airports = list;
            }
            save_config(&app, &cfg);
            Some(cfg.clone())
        } else {
            None
        };
        out
    };

    // Rebuild tray airport submenu dynamically if list changed
    if let Some(list) = sanitized_airports {
        rebuild_airport_menu(&app, &list, &upper_code);
    } else if let Ok(items) = app.state::<AppState>().airport_items.lock() {
        for (item_code, item) in items.iter() {
            let _ = item.set_checked(item_code.eq_ignore_ascii_case(&upper_code));
        }
    };
    apply_lang_mode_internal(&app, &norm_lang);
    update_size_menu_checks(&app, &norm_size);
    if norm_scale != prev_scale || norm_margin != prev_margin {
        apply_scale_and_dock_internal(&app);
    }
    if payload.solid_background != prev_solid {
        if let Some(w) = app.get_webview_window("main") {
            apply_surface_vibrancy(&w, payload.solid_background);
        }
    }
    if payload.always_on_top != prev_top {
        apply_window_layer(&app, payload.always_on_top);
    }
    if payload.locked != prev_locked {
        apply_locked_internal(&app, payload.locked);
    }
    if !payload.hover_auto_hide || !payload.locked {
        restore_hover_hidden_window(&app);
    }
    if payload.autostart != prev_autostart {
        set_autostart_internal(&app, payload.autostart);
    }
    if payload.fullscreen_auto_sleep != prev_fs_sleep {
        apply_fullscreen_sleep_enabled(&app, payload.fullscreen_auto_sleep);
    }
    if let Some(cfg) = updated_cfg {
        let _ = app.emit("config-updated", cfg);
    }
    if norm_sort != prev_sort {
        // Instant zero-API re-slice from in-memory hot cache
        let _ = app.emit(
            "refresh-requested",
            serde_json::json!({ "force": false, "useVariflight": false }),
        );
    }
    if skylink_key_changed {
        // Clear negative cooldowns and wake main board ONLY if it isn't already LIVE
        if let Ok(mut m) = app.state::<AppState>().window_refresh_cooldown.lock() {
            m.clear();
        };
        let _ = app.emit(
            "refresh-requested",
            serde_json::json!({ "force": false, "useVariflight": false, "onlyIfNotLive": true }),
        );
    }

    if let Some(win) = app.get_webview_window("settings") {
        let title = if tray_uses_zh(&norm_ui_lang) {
            "偏好设置 · Airport FIDS"
        } else {
            "Settings · Airport FIDS"
        };
        let _ = win.set_title(title);
    }
    refresh_tray_labels(&app);
    build_settings_snapshot(&app)
}

#[tauri::command]
fn test_status_alert(app: AppHandle) {
    let _ = app.emit("status-alert-test", true);
}

#[tauri::command]
fn open_repo_url() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer.exe")
            .arg("https://github.com/YOUR_USERNAME/airport-fids-widget")
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn clear_flights_cache(app: AppHandle) -> Result<(), String> {
    {
        let state = app.state::<AppState>();
        if let Ok(mut map) = state.flights_cache.write() {
            map.clear();
        };
        if let Ok(mut m) = state.tomorrow_cooldown.lock() {
            m.clear();
        };
        if let Ok(mut m) = state.window_refresh_cooldown.lock() {
            m.clear();
        };
    }
    let path = cache_file_path(&app);
    let tmp = path.with_extension("json.tmp");
    let _ = fs::remove_file(&tmp);
    let _ = fs::write(&path, "{}");

    let _ = app.emit(
        "refresh-requested",
        serde_json::json!({ "force": true, "useVariflight": false }),
    );
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AirportLookupResult {
    pub name_zh: String,
    pub name_en: String,
    pub icao: Option<String>,
}

#[tauri::command]
fn lookup_airport_name(iata: String) -> Option<AirportLookupResult> {
    let (name_zh, name_en) = providers::airport_dict::lookup_airport_pair(&iata)?;
    let icao = providers::skylink::iata_to_icao_opt(&iata).map(|s| s.to_string());
    Some(AirportLookupResult {
        name_zh,
        name_en,
        icao,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AirportSearchResult {
    pub code: String,
    pub icao: Option<String>,
    pub name_zh: String,
    pub name_en: String,
}

#[tauri::command]
fn search_airports_by_code(query: String) -> Vec<AirportSearchResult> {
    providers::airport_dict::search_by_code(&query)
        .into_iter()
        .map(|(code, icao, name_zh, name_en)| AirportSearchResult {
            code,
            icao,
            name_zh,
            name_en,
        })
        .collect()
}

#[tauri::command]
fn get_cached_airports(app: AppHandle, mode: String) -> Vec<String> {
    let normalized_mode = if mode == "arrivals" {
        "arrivals"
    } else {
        "departures"
    };
    let (today_date, _, _) = providers::snapshot_local_time();
    let state = app.state::<AppState>();
    let codes: Vec<String> = state
        .config
        .lock()
        .map(|c| c.airports.iter().map(|a| a.code.to_uppercase()).collect())
        .unwrap_or_default();
    let Ok(cache) = state.flights_cache.read() else {
        return Vec::new();
    };
    codes
        .into_iter()
        .filter(|code| {
            let k = cache_key(code, normalized_mode, &today_date);
            cache.get(&k).map(|s| !s.items.is_empty()).unwrap_or(false)
        })
        .collect()
}

fn apply_fullscreen_sleep_enabled(app: &AppHandle, enabled: bool) {
    let state = app.state::<AppState>();
    state.fullscreen_sleep_enabled.store(enabled, Ordering::SeqCst);
    if !enabled {
        if state.is_fullscreen_sleeping.swap(false, Ordering::SeqCst) {
            let _ = app.emit("fullscreen-sleep-changed", false);
        }
        return;
    }
    start_fullscreen_watcher(app);
}

#[cfg(target_os = "windows")]
fn is_other_app_fullscreen(app: &AppHandle) -> bool {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct RECT {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct MONITORINFO {
        cb_size: u32,
        rc_monitor: RECT,
        rc_work: RECT,
        dw_flags: u32,
    }

    #[link(name = "shell32")]
    extern "system" {
        fn SHQueryUserNotificationState(pquns: *mut i32) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> isize;
        fn GetWindowRect(hwnd: isize, lp_rect: *mut RECT) -> i32;
        fn GetClassNameW(hwnd: isize, lp_class_name: *mut u16, n_max_count: i32) -> i32;
        fn MonitorFromWindow(hwnd: isize, dw_flags: u32) -> isize;
        fn GetMonitorInfoW(h_monitor: isize, lpmi: *mut MONITORINFO) -> i32;
    }

    const QUNS_RUNNING_D3D_FULL_SCREEN: i32 = 3;
    const QUNS_PRESENTATION_MODE: i32 = 4;
    const MONITOR_DEFAULTTONEAREST: u32 = 2;

    unsafe {
        // 1. Primary Windows notification state check (games, D3D exclusive, presentations)
        let mut quns: i32 = 0;
        if SHQueryUserNotificationState(&mut quns as *mut i32) == 0
            && (quns == QUNS_RUNNING_D3D_FULL_SCREEN || quns == QUNS_PRESENTATION_MODE)
        {
            return true;
        }

        // 2. Fallback: borderless fullscreen foreground window covering its monitor
        let fg = GetForegroundWindow();
        if fg == 0 {
            return false;
        }

        // Exclude our own windows
        if let Some(m) = app.get_webview_window("main") {
            if let Ok(h) = m.hwnd() {
                if h.0 as isize == fg {
                    return false;
                }
            }
        }
        if let Some(s) = app.get_webview_window("settings") {
            if let Ok(h) = s.hwnd() {
                if h.0 as isize == fg {
                    return false;
                }
            }
        }

        // Exclude Windows desktop/shell windows
        let mut class_buf = [0u16; 64];
        let len = GetClassNameW(fg, class_buf.as_mut_ptr(), class_buf.len() as i32);
        if len > 0 {
            let cls = String::from_utf16_lossy(&class_buf[..len as usize]);
            if matches!(
                cls.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            ) {
                return false;
            }
        }

        let mut wr = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(fg, &mut wr as *mut RECT) == 0 {
            return false;
        }

        let hmon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        if hmon == 0 {
            return false;
        }
        let mut mi = MONITORINFO {
            cb_size: std::mem::size_of::<MONITORINFO>() as u32,
            rc_monitor: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            rc_work: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            dw_flags: 0,
        };
        if GetMonitorInfoW(hmon, &mut mi as *mut MONITORINFO) == 0 {
            return false;
        }

        wr.left <= mi.rc_monitor.left + 2
            && wr.top <= mi.rc_monitor.top + 2
            && wr.right >= mi.rc_monitor.right - 2
            && wr.bottom >= mi.rc_monitor.bottom - 2
    }
}

fn start_fullscreen_watcher(app: &AppHandle) {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        return;
    }

    #[cfg(target_os = "windows")]
    {
        let state = app.state::<AppState>();
        if state
            .fullscreen_watcher_running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        let enabled_flag = Arc::clone(&state.fullscreen_sleep_enabled);
        let running_flag = Arc::clone(&state.fullscreen_watcher_running);
        let sleeping_flag = Arc::clone(&state.is_fullscreen_sleeping);
        let app_handle = app.clone();

        std::thread::spawn(move || {
            let mut candidate: Option<bool> = None;
            let mut streak: u8 = 0;

            loop {
                if !enabled_flag.load(Ordering::SeqCst) {
                    if sleeping_flag.swap(false, Ordering::SeqCst) {
                        let _ = app_handle.emit("fullscreen-sleep-changed", false);
                    }
                    break;
                }

                let detected = is_other_app_fullscreen(&app_handle);
                if candidate == Some(detected) {
                    streak = streak.saturating_add(1);
                } else {
                    candidate = Some(detected);
                    streak = 1;
                }

                // 2 consecutive consistent readings (~4s) to eliminate transient flicker
                if streak >= 2 {
                    let prev = sleeping_flag.load(Ordering::SeqCst);
                    if detected != prev {
                        sleeping_flag.store(detected, Ordering::SeqCst);
                        let _ = app_handle.emit("fullscreen-sleep-changed", detected);
                    }
                }

                std::thread::sleep(std::time::Duration::from_millis(2000));
            }

            running_flag.store(false, Ordering::SeqCst);
        });
    }
}

#[tauri::command]
fn open_config_dir(app: AppHandle) -> Result<(), String> {
    let dir = config_dir(&app);
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer.exe")
            .arg(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = dir;
    }
    Ok(())
}

fn setup_tray(app: &AppHandle, initial_cfg: &AppConfig) -> tauri::Result<()> {
    let zh = tray_uses_zh(&initial_cfg.ui_lang);
    let initially_visible = app
        .get_webview_window("main")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(true);

    // Group 1: High-frequency actions
    let toggle_show = MenuItem::with_id(
        app,
        "toggle_show",
        match (initially_visible, zh) {
            (true, true) => "隐藏看板",
            (true, false) => "Hide Board",
            (false, true) => "显示看板",
            (false, false) => "Show Board",
        },
        true,
        None::<&str>,
    )?;
    let refresh_item = MenuItem::with_id(
        app,
        "refresh",
        if zh { "立即刷新数据" } else { "Refresh Now" },
        true,
        None::<&str>,
    )?;

    // Group 2: Board & window quick controls
    let mut airport_check_items: Vec<(String, CheckMenuItem<tauri::Wry>)> = Vec::new();
    let airport_menu = Submenu::new(
        app,
        if zh {
            format!("切换机场 ({})", initial_cfg.airport_code)
        } else {
            format!("Switch Airport ({})", initial_cfg.airport_code)
        },
        true,
    )?;
    for ap in &initial_cfg.airports {
        let id = format!("ap_{}", ap.code.to_lowercase());
        let label = format!("{} · {}", ap.code, ap.name_zh);
        let item = CheckMenuItem::with_id(
            app,
            id,
            label,
            true,
            initial_cfg.airport_code.eq_ignore_ascii_case(&ap.code),
            None::<&str>,
        )?;
        airport_menu.append(&item)?;
        airport_check_items.push((ap.code.clone(), item));
    }

    let size_small = CheckMenuItem::with_id(
        app,
        "size_small",
        if zh { "小号 (380 × 250)" } else { "Small (380 × 250)" },
        true,
        initial_cfg.size_preset == "small",
        None::<&str>,
    )?;
    let size_medium = CheckMenuItem::with_id(
        app,
        "size_medium",
        if zh { "标准 (440 × 290)" } else { "Medium (440 × 290)" },
        true,
        initial_cfg.size_preset == "medium",
        None::<&str>,
    )?;
    let size_large = CheckMenuItem::with_id(
        app,
        "size_large",
        if zh { "大号 (520 × 340)" } else { "Large (520 × 340)" },
        true,
        initial_cfg.size_preset == "large",
        None::<&str>,
    )?;
    let size_menu = Submenu::with_items(
        app,
        if zh { "窗口大小" } else { "Window Size" },
        true,
        &[&size_small, &size_medium, &size_large],
    )?;

    // Dynamically enumerate all connected monitors for tray switching
    let monitor_menu = Submenu::new(app, if zh { "切换屏幕" } else { "Monitor" }, true)?;
    let mut monitor_check_items: Vec<(usize, Option<String>, CheckMenuItem<tauri::Wry>)> = Vec::new();
    if let Some(window) = app.get_webview_window("main") {
        let primary = window.primary_monitor().ok().flatten();
        let active_idx = resolve_monitor_by_index_or_config(
            &window,
            initial_cfg.monitor_index,
            initial_cfg.monitor_name.as_deref(),
        )
        .map(|(i, _)| i)
        .unwrap_or(0);

        if let Ok(monitors) = window.available_monitors() {
            for (idx, m) in monitors.iter().enumerate() {
                let is_primary = primary
                    .as_ref()
                    .map(|p| monitors_match(p, m))
                    .unwrap_or(idx == 0);
                let sz = m.size();
                let label = if is_primary {
                    format!("屏幕 {} (主屏 {}×{})", idx + 1, sz.width, sz.height)
                } else {
                    format!("屏幕 {} ({}×{})", idx + 1, sz.width, sz.height)
                };
                let id = format!("mon_{}", idx);
                let item = CheckMenuItem::with_id(
                    app,
                    id,
                    label,
                    true,
                    idx == active_idx,
                    None::<&str>,
                )?;
                monitor_menu.append(&item)?;
                monitor_check_items.push((idx, m.name().cloned(), item));
            }
        }
    }

    let c_tl = MenuItem::with_id(app, "corner_tl", if zh { "左上角" } else { "Top Left" }, true, None::<&str>)?;
    let c_tr = MenuItem::with_id(app, "corner_tr", if zh { "右上角" } else { "Top Right" }, true, None::<&str>)?;
    let c_bl = MenuItem::with_id(app, "corner_bl", if zh { "左下角" } else { "Bottom Left" }, true, None::<&str>)?;
    let c_br = MenuItem::with_id(app, "corner_br", if zh { "右下角" } else { "Bottom Right" }, true, None::<&str>)?;
    let corner_menu = Submenu::with_items(
        app,
        if zh { "切换角落" } else { "Corner" },
        true,
        &[&c_tl, &c_tr, &c_bl, &c_br],
    )?;

    let window_ctrl_menu = Submenu::with_items(
        app,
        if zh { "大小与位置" } else { "Layout && Display" },
        true,
        &[&size_menu, &monitor_menu, &corner_menu],
    )?;

    let lock_item = CheckMenuItem::with_id(
        app,
        "toggle_lock",
        if zh { "锁定位置" } else { "Lock Position" },
        true,
        initial_cfg.locked,
        None::<&str>,
    )?;
    let pin_item = CheckMenuItem::with_id(
        app,
        "toggle_top",
        if zh { "置顶显示" } else { "Always on Top" },
        true,
        initial_cfg.always_on_top,
        None::<&str>,
    )?;

    // Group 3: Settings entry
    let open_settings_item = MenuItem::with_id(
        app,
        "open_settings",
        if zh { "偏好设置..." } else { "Settings..." },
        true,
        None::<&str>,
    )?;

    // Group 4: Quit
    let quit_item = MenuItem::with_id(app, "quit", if zh { "退出" } else { "Quit" }, true, None::<&str>)?;

    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let sep3 = PredefinedMenuItem::separator(app)?;

    let menu = Menu::with_items(
        app,
        &[
            &toggle_show,
            &refresh_item,
            &sep1,
            &airport_menu,
            &window_ctrl_menu,
            &lock_item,
            &pin_item,
            &sep2,
            &open_settings_item,
            &sep3,
            &quit_item,
        ],
    )?;

    let state = app.state::<AppState>();
    if let Ok(mut g) = state.show_item.lock() { *g = Some(toggle_show); }
    if let Ok(mut g) = state.refresh_item.lock() { *g = Some(refresh_item); }
    if let Ok(mut g) = state.settings_item.lock() { *g = Some(open_settings_item); }
    if let Ok(mut g) = state.quit_item.lock() { *g = Some(quit_item); }
    if let Ok(mut g) = state.layout_submenu.lock() { *g = Some(window_ctrl_menu); }
    if let Ok(mut g) = state.size_submenu.lock() { *g = Some(size_menu); }
    if let Ok(mut g) = state.monitor_submenu.lock() { *g = Some(monitor_menu); }
    if let Ok(mut g) = state.corner_submenu.lock() { *g = Some(corner_menu); }
    if let Ok(mut g) = state.corner_tl_item.lock() { *g = Some(c_tl); }
    if let Ok(mut g) = state.corner_tr_item.lock() { *g = Some(c_tr); }
    if let Ok(mut g) = state.corner_bl_item.lock() { *g = Some(c_bl); }
    if let Ok(mut g) = state.corner_br_item.lock() { *g = Some(c_br); }
    if let Ok(mut guard) = state.lock_item.lock() {
        *guard = Some(lock_item);
    }
    if let Ok(mut guard) = state.pin_item.lock() {
        *guard = Some(pin_item);
    }
    if let Ok(mut guard) = state.size_small_item.lock() {
        *guard = Some(size_small);
    }
    if let Ok(mut guard) = state.size_medium_item.lock() {
        *guard = Some(size_medium);
    }
    if let Ok(mut guard) = state.size_large_item.lock() {
        *guard = Some(size_large);
    }
    if let Ok(mut guard) = state.airport_items.lock() {
        *guard = airport_check_items;
    }
    if let Ok(mut guard) = state.airport_submenu.lock() {
        *guard = Some(airport_menu.clone());
    }
    if let Ok(mut guard) = state.monitor_items.lock() {
        *guard = monitor_check_items;
    }

    TrayIconBuilder::with_id("fids-tray")
        .icon(load_tray_icon())
        .tooltip(format!("Airport FIDS · {}", initial_cfg.airport_code))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let id = event.id.as_ref();
            if let Some(code) = id.strip_prefix("ap_") {
                apply_airport_internal(app, code);
                return;
            }
            if let Some(idx_str) = id.strip_prefix("mon_") {
                if let Ok(idx) = idx_str.parse::<usize>() {
                    switch_to_monitor_index(app, idx);
                }
                return;
            }
            match id {
                "toggle_show" => toggle_main_window_visibility(app),
                "refresh" => {
                    let _ = app.emit(
                        "refresh-requested",
                        serde_json::json!({ "force": true, "useVariflight": false }),
                    );
                }
                "size_small" => apply_size_preset_internal(app, "small"),
                "size_medium" => apply_size_preset_internal(app, "medium"),
                "size_large" => apply_size_preset_internal(app, "large"),
                "corner_tl" => {
                    if let Some(w) = app.get_webview_window("main") {
                        apply_corner_dock(app, &w, "top_left");
                    }
                }
                "corner_tr" => {
                    if let Some(w) = app.get_webview_window("main") {
                        apply_corner_dock(app, &w, "top_right");
                    }
                }
                "corner_bl" => {
                    if let Some(w) = app.get_webview_window("main") {
                        apply_corner_dock(app, &w, "bottom_left");
                    }
                }
                "corner_br" => {
                    if let Some(w) = app.get_webview_window("main") {
                        apply_corner_dock(app, &w, "bottom_right");
                    }
                }
                "toggle_lock" => {
                    let next = !app
                        .state::<AppState>()
                        .config
                        .lock()
                        .map(|c| c.locked)
                        .unwrap_or(true);
                    apply_locked_internal(app, next);
                }
                "toggle_top" => {
                    let next = !app
                        .state::<AppState>()
                        .config
                        .lock()
                        .map(|c| c.always_on_top)
                        .unwrap_or(false);
                    apply_window_layer(app, next);
                }
                "open_settings" => open_settings_window(app),
                "quit" => {
                    app.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_main_window_visibility(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .manage(AppState {
            config: Mutex::new(AppConfig::default()),
            quota: Mutex::new(QuotaState::default()),
            skylink_quota: Mutex::new(SkylinkQuota::default()),
            http_client: providers::build_http_client().unwrap_or_else(|_| Client::new()),
            flights_cache: RwLock::new(HashMap::new()),
            inflight_keys: Mutex::new(HashSet::new()),
            tomorrow_cooldown: Mutex::new(HashMap::new()),
            window_refresh_cooldown: Mutex::new(HashMap::new()),
            show_item: Mutex::new(None),
            refresh_item: Mutex::new(None),
            settings_item: Mutex::new(None),
            quit_item: Mutex::new(None),
            layout_submenu: Mutex::new(None),
            size_submenu: Mutex::new(None),
            monitor_submenu: Mutex::new(None),
            corner_submenu: Mutex::new(None),
            corner_tl_item: Mutex::new(None),
            corner_tr_item: Mutex::new(None),
            corner_bl_item: Mutex::new(None),
            corner_br_item: Mutex::new(None),
            pin_item: Mutex::new(None),
            lock_item: Mutex::new(None),
            size_small_item: Mutex::new(None),
            size_medium_item: Mutex::new(None),
            size_large_item: Mutex::new(None),
            airport_items: Mutex::new(Vec::new()),
            airport_submenu: Mutex::new(None),
            monitor_items: Mutex::new(Vec::new()),
            repositioning: AtomicBool::new(false),
            hidden_by_hover: Arc::new(AtomicBool::new(false)),
            hover_watcher_running: Arc::new(AtomicBool::new(false)),
            fullscreen_sleep_enabled: Arc::new(AtomicBool::new(true)),
            fullscreen_watcher_running: Arc::new(AtomicBool::new(false)),
            is_fullscreen_sleeping: Arc::new(AtomicBool::new(false)),
        })
        .setup(|app| {
            let handle = app.handle();
            let mut cfg = load_config(handle);
            // Migrate legacy sizePreset -> scalePercent smoothly and clamp all values
            if cfg.scale_percent == 0 {
                cfg.scale_percent = scale_percent_for_preset(&cfg.size_preset);
            } else {
                cfg.scale_percent = clamp_scale_percent(cfg.scale_percent);
            }
            cfg.size_preset = preset_for_scale_percent(cfg.scale_percent).to_string();
            cfg.theme = normalize_theme(&cfg.theme);
            cfg.theme_layout = normalize_theme_layout(&cfg.theme_layout);
            cfg.auto_rotate_interval_sec = clamp_rotate_interval(cfg.auto_rotate_interval_sec);
            cfg.bg_opacity = clamp_bg_opacity(cfg.bg_opacity);
            cfg.edge_margin_px = clamp_edge_margin(cfg.edge_margin_px);
            cfg.alliance_logo_style = normalize_logo_style(&cfg.alliance_logo_style);
            cfg.bilingual_flip_interval_sec = clamp_flip_interval(cfg.bilingual_flip_interval_sec);
            cfg.codeshare_interval_sec = clamp_codeshare_interval(cfg.codeshare_interval_sec);
            cfg.flight_sort_mode = normalize_sort_mode(&cfg.flight_sort_mode);
            cfg.toast_motion_mode = normalize_toast_motion(&cfg.toast_motion_mode);
            cfg.toast_sweep_sec = clamp_toast_sweep(cfg.toast_sweep_sec);
            cfg.toast_pause_sec = clamp_toast_pause(cfg.toast_pause_sec);
            cfg.airports = sanitize_user_airports(cfg.airports);
            cfg.autostart = handle.autolaunch().is_enabled().unwrap_or(cfg.autostart);
            save_config(handle, &cfg);

            // Clean legacy cache files once at startup, load & prune hot cache into memory
            cleanup_legacy_cache_files(handle);
            let (today_iso, _, _) = providers::snapshot_local_time();
            let mut cache_map = load_cache_from_disk(handle);
            let removed = prune_cache_map(&mut cache_map, &today_iso);
            if removed > 0 {
                persist_cache_atomic(handle, &cache_map);
            }
            if let Ok(mut c_guard) = app.state::<AppState>().flights_cache.write() {
                *c_guard = cache_map;
            };

            let quota_state = load_quota(&quota_file_path(handle));
            if let Ok(mut q_guard) = app.state::<AppState>().quota.lock() {
                *q_guard = quota_state;
            };
            let sl_quota_state = load_skylink_quota(&skylink_quota_file_path(handle));
            if let Ok(mut sl_guard) = app.state::<AppState>().skylink_quota.lock() {
                *sl_guard = sl_quota_state;
            };

            if let Ok(mut guard) = app.state::<AppState>().config.lock() {
                *guard = cfg.clone();
            };

            if let Some(window) = app.get_webview_window("main") {
                try_apply_vibrancy(&window);
                if cfg.solid_background {
                    apply_surface_vibrancy(&window, true);
                }

                // Default to embedded desktop-bottom layer (never covers browser/IDE)
                apply_window_layer(handle, cfg.always_on_top);

                // Restore custom dragged position strictly when corner == "custom" and valid;
                // otherwise dock cleanly to the configured corner on target monitor.
                let saved_pos_valid = matches!(
                    (cfg.x, cfg.y),
                    (Some(x), Some(y)) if is_point_inside_any_monitor(&window, x, y)
                );

                if cfg.corner == "custom" && saved_pos_valid {
                    if let (Some(x), Some(y)) = (cfg.x, cfg.y) {
                        if let Some((idx, m)) = resolve_monitor_by_index_or_config(
                            &window,
                            cfg.monitor_index,
                            cfg.monitor_name.as_deref(),
                        ) {
                            let mm = monitor_metrics(&m);
                            let (lw, lh) = logical_size_for_scale(cfg.scale_percent);
                            let work_w = (mm.work_right - mm.work_left).max(200) as u32;
                            let work_h = (mm.work_bottom - mm.work_top).max(150) as u32;
                            let w = ((lw * mm.scale).round() as u32).min(work_w);
                            let h = ((lh * mm.scale).round() as u32).min(work_h);
                            let max_x = (mm.work_right - w as i32).max(mm.work_left);
                            let max_y = (mm.work_bottom - h as i32).max(mm.work_top);
                            let cx = x.clamp(mm.work_left, max_x);
                            let cy = y.clamp(mm.work_top, max_y);
                            let _ = window.set_position(Position::Physical(PhysicalPosition { x: cx, y: cy }));
                            #[cfg(target_os = "windows")]
                            win32_set_window_bounds(&window, cx, cy, w, h);
                            let _ = window.set_size(Size::Physical(PhysicalSize { width: w, height: h }));
                            let _ = window.set_position(Position::Physical(PhysicalPosition { x: cx, y: cy }));
                            update_monitor_menu_checks(handle, idx);
                        }
                    }
                } else {
                    apply_corner_dock(handle, &window, &cfg.corner);
                }
            }

            let fresh_cfg = app
                .state::<AppState>()
                .config
                .lock()
                .map(|c| c.clone())
                .unwrap_or(cfg);
            setup_tray(handle, &fresh_cfg)?;
            apply_fullscreen_sleep_enabled(handle, fresh_cfg.fullscreen_auto_sleep);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::ScaleFactorChanged { scale_factor, .. } = event {
                let app = window.app_handle();
                let state = app.state::<AppState>();
                if state.repositioning.load(Ordering::SeqCst) {
                    return;
                }
                if let Some(wv) = app.get_webview_window(window.label()) {
                    let (scale_pct, edge_margin, corner, m_idx, m_name) = state
                        .config
                        .lock()
                        .map(|c| {
                            (
                                clamp_scale_percent(c.scale_percent),
                                clamp_edge_margin(c.edge_margin_px),
                                c.corner.clone(),
                                c.monitor_index,
                                c.monitor_name.clone(),
                            )
                        })
                        .unwrap_or_else(|_| (100, DEFAULT_MARGIN_PX as u16, "bottom_right".into(), None, None));
                    let (lw, lh) = logical_size_for_scale(scale_pct);
                    let phys_w = (lw * *scale_factor).round() as u32;
                    let phys_h = (lh * *scale_factor).round() as u32;

                    state.repositioning.store(true, Ordering::SeqCst);
                    if let Some((_, m)) = resolve_monitor_by_index_or_config(&wv, m_idx, m_name.as_deref()) {
                        let (_, _, x, y, _) = calc_dock_geometry(&m, scale_pct, &corner, edge_margin);
                        #[cfg(target_os = "windows")]
                        win32_set_window_bounds(&wv, x, y, phys_w, phys_h);
                        let _ = wv.set_size(Size::Physical(PhysicalSize { width: phys_w, height: phys_h }));
                        let _ = wv.set_position(Position::Physical(PhysicalPosition { x, y }));
                    } else {
                        let _ = wv.set_size(Size::Physical(PhysicalSize { width: phys_w, height: phys_h }));
                    }
                    state.repositioning.store(false, Ordering::SeqCst);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            set_mode,
            set_lang_mode,
            set_airport,
            set_size_preset,
            set_always_on_top,
            set_locked,
            snap_to_corner,
            switch_monitor,
            snap_if_near_edge,
            set_autostart,
            get_settings_snapshot,
            save_settings,
            clear_flights_cache,
            reset_skylink_quota,
            manual_refresh_skylink_quota,
            open_config_dir,
            lookup_airport_name,
            search_airports_by_code,
            get_cached_airports,
            test_status_alert,
            open_repo_url,
            trigger_hover_hide,
            fetch_flights
        ])
        .run(tauri::generate_context!())
        .expect("error while running HKG FIDS widget");
}
