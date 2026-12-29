pub mod airport_dict;
pub mod avinex;
pub mod hkg;
pub mod skylink;
pub mod variflight;

use airport_dict::resolve_dest_en;
pub use airport_dict::resolve_dest_zh;

use crate::FlightItem;
use chrono::{Duration, Local, Timelike};
use reqwest::Client;
use std::time::Duration as StdDuration;

pub const DEFAULT_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

/// Normalize a flight number into compact display form (e.g. "CX673" -> "CX 673", "CCD1135" -> "CCD 1135").
pub fn format_flight_no(raw: &str) -> String {
    let compact: String = raw
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    let bytes = compact.as_bytes();
    if bytes.len() > 2 {
        let prefix_len = if bytes.len() > 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1].is_ascii_alphabetic()
            && bytes[2].is_ascii_alphabetic()
        {
            3
        } else {
            2
        };
        format!("{} {}", &compact[..prefix_len], &compact[prefix_len..])
    } else {
        compact
    }
}

/// Deduplicate and cap `flight_nos`: primary operating flight number first, max 5 total.
pub fn build_flight_nos(primary: &str, extras: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: Vec<String> = Vec::new();

    let mut push_one = |raw: &str| {
        if out.len() >= 5 {
            return;
        }
        let formatted = format_flight_no(raw);
        let key: String = formatted.chars().filter(|c| !c.is_whitespace()).collect();
        if key.is_empty() || seen.contains(&key) {
            return;
        }
        seen.push(key);
        out.push(formatted);
    };

    push_one(primary);
    for ex in extras {
        push_one(&ex);
    }
    out
}

/// Extract codeshare flight numbers from raw text (supports HTML `<li>...</li>`, commas, slashes, spaces).
pub fn extract_codeshare_tokens(raw: &str) -> Vec<String> {
    if raw.trim().is_empty() {
        return Vec::new();
    }
    let mut plain = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => {
                in_tag = true;
                plain.push(' ');
            }
            '>' => {
                in_tag = false;
                plain.push(' ');
            }
            _ if !in_tag => plain.push(ch),
            _ => {}
        }
    }
    plain
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '/' | '|' | '、' | '，'))
        .filter_map(|tok| {
            let t = tok.trim().to_ascii_uppercase();
            if (3..=9).contains(&t.len())
                && t.chars().all(|c| c.is_ascii_alphanumeric())
                && t.chars().take(2).any(|c| c.is_ascii_alphabetic())
                && t.chars().skip(2).any(|c| c.is_ascii_digit())
            {
                Some(t)
            } else {
                None
            }
        })
        .collect()
}

pub fn build_http_client() -> Result<Client, String> {
    Client::builder()
        .timeout(StdDuration::from_secs(10))
        .user_agent(DEFAULT_UA)
        .build()
        .map_err(|e| e.to_string())
}

/// Snapshot current local calendar dates and minutes since midnight from ONE `Local::now()` call.
pub fn snapshot_local_time() -> (String, String, i32) {
    let now = Local::now();
    let today = now.format("%Y-%m-%d").to_string();
    let tomorrow = (now + Duration::days(1)).format("%Y-%m-%d").to_string();
    let now_min = (now.hour() * 60 + now.minute()) as i32;
    (today, tomorrow, now_min)
}

/// Parse "HH:MM" (or "YYYY-MM-DD HH:MM:SS") into minutes since midnight (0..=1439).
pub fn parse_hhmm_minutes(s: &str) -> Option<i32> {
    let trimmed = s.trim();
    let time_part = if let Some(idx) = trimmed.find(' ') {
        &trimmed[idx + 1..]
    } else {
        trimmed
    };
    let mut parts = time_part.split(':');
    let hh = parts.next()?.trim().parse::<i32>().ok()?;
    let mm = parts.next()?.trim().parse::<i32>().ok()?;
    if (0..24).contains(&hh) && (0..60).contains(&mm) {
        Some(hh * 60 + mm)
    } else {
        None
    }
}

/// Extract airline prefix (2-char IATA or 3-char ICAO) and check known pure-cargo carriers.
pub fn is_cargo_airline(flight_no: &str) -> bool {
    let trimmed = flight_no.trim().to_ascii_uppercase();
    let prefix = trimmed.split_whitespace().next().unwrap_or("");
    let code = if prefix.len() <= 3 && !prefix.is_empty() && prefix.chars().all(|c| c.is_ascii_alphanumeric()) {
        prefix
    } else if trimmed.len() >= 2 {
        &trimmed[..2]
    } else {
        return false;
    };
    matches!(
        code,
        "CF" | "O3" | "YG" | "CK" | "HT" | "GI" | "LD" | "RH"
            | "FX" | "5X" | "QY" | "CV" | "PO" | "KZ" | "3V"
            | "7L" | "RU" | "K4" | "GB" | "M3" | "C8"
    )
}

/// Extract an explicit estimated "HH:MM" from status text (e.g. "Est at 23:15" / "预计 23:15").
fn extract_est_hhmm(item: &FlightItem) -> Option<String> {
    if item.status != "est" {
        return None;
    }
    for text in [&item.status_text_en, &item.status_text] {
        if let Some(tok) = text.split_whitespace().find(|t| t.contains(':')) {
            if parse_hhmm_minutes(tok).is_some() {
                return Some(tok.to_string());
            }
        }
    }
    None
}

fn evaluate_single_flight(
    orig: &FlightItem,
    day_offset_min: i32,
    now_min: i32,
    is_arrival: bool,
) -> Option<(i32, FlightItem)> {
    // Filter pure cargo carriers (e.g. China Postal CF, SF O3, YTO YG, FedEx FX, UPS 5X)
    if is_cargo_airline(&orig.flight_no) {
        return None;
    }

    let sched_min = parse_hhmm_minutes(&orig.time)? + day_offset_min;
    // Cross-midnight / dirty Est guard: reject any HH:MM estimate drifting >10h late or <-12h early
    // so e.g. "02:00 Est at 23:06" (previous-day timestamp) can never keep an expired flight alive.
    let raw_est_hhmm = extract_est_hhmm(orig);
    let valid_est: Option<(String, i32)> = raw_est_hhmm.and_then(|est_str| {
        let em = parse_hhmm_minutes(&est_str)? + day_offset_min;
        let drift = em - sched_min;
        if drift > 10 * 60 || drift < -12 * 60 {
            None
        } else {
            Some((est_str, em))
        }
    });
    let est_hhmm = valid_est.as_ref().map(|(s, _)| s.clone());
    let eff_min = valid_est.as_ref().map(|(_, m)| *m).unwrap_or(sched_min);
    let diff = eff_min - now_min;

    if diff < -20 {
        return None;
    }

    let mut item = orig.clone();
    if item.flight_nos.is_empty() && !item.flight_no.is_empty() {
        item.flight_nos = vec![item.flight_no.clone()];
    }
    let ter_trim = item.terminal.trim();
    if ter_trim.is_empty() || ter_trim == "--" || ter_trim.eq_ignore_ascii_case("null") {
        item.terminal = "T1".to_string();
    }
    // Retroactively translate cached ASCII/pinyin city names to Chinese BEFORE expanding dest_en
    let orig_iata = item.dest_en.clone();
    if !item
        .dest
        .chars()
        .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
    {
        item.dest = resolve_dest_zh(&orig_iata, &item.dest);
    }
    // Upgrade 3-letter IATA code in English mode to concise uppercase city name (e.g. BKK -> BANGKOK)
    item.dest_en = resolve_dest_en(&orig_iata);

    // Highest priority lock: CANCELLED is permanent for the entire day
    if orig.status == "cancelled" {
        item.status = "cancelled".into();
        item.status_text = "取消".into();
        item.status_text_en = "CANCELLED".into();
        return Some((eff_min, item));
    }

    if is_arrival {
        if diff > 20 {
            if orig.status == "delayed" {
                item.status = "delayed".into();
                item.status_text = "延误".into();
                item.status_text_en = "DELAYED".into();
            } else if let Some(ref est) = est_hhmm {
                item.status = "est".into();
                item.status_text = format!("预计 {}", est);
                item.status_text_en = format!("Est at {}", est);
            } else {
                item.status = "scheduled".into();
                item.status_text = "准点".into();
                item.status_text_en = "ON TIME".into();
            }
        } else if diff > 0 {
            item.status = "landing".into();
            item.status_text = "即将到达".into();
            item.status_text_en = "LANDING".into();
        } else {
            item.status = "arrived".into();
            item.status_text = "已到达".into();
            item.status_text_en = "ARRIVED".into();
        }
    } else if diff > 40 {
        if orig.status == "delayed" {
            item.status = "delayed".into();
            item.status_text = "延误".into();
            item.status_text_en = "DELAYED".into();
        } else if let Some(ref est) = est_hhmm {
            item.status = "est".into();
            item.status_text = format!("预计 {}", est);
            item.status_text_en = format!("Est at {}", est);
        } else {
            item.status = "scheduled".into();
            item.status_text = "准点".into();
            item.status_text_en = "ON TIME".into();
        }
    } else if diff > 20 {
        item.status = "boarding".into();
        item.status_text = "正在登机".into();
        item.status_text_en = "BOARDING".into();
    } else if diff > 15 {
        item.status = "final_call".into();
        item.status_text = "催促登机".into();
        item.status_text_en = "FINAL CALL".into();
    } else if diff > 0 {
        item.status = "gate_closed".into();
        item.status_text = "登机结束".into();
        item.status_text_en = "GATE CLOSED".into();
    } else {
        item.status = "departed".into();
        item.status_text = "已起飞".into();
        item.status_text_en = "DEPARTED".into();
    }

    Some((eff_min, item))
}

/// Count how many flights from today remain visible (`diff >= -20`).
pub fn count_remaining_today(today_items: &[FlightItem], mode: &str, now_min: i32) -> usize {
    let is_arrival = mode == "arrivals";
    today_items
        .iter()
        .filter(|orig| evaluate_single_flight(orig, 0, now_min, is_arrival).is_some())
        .count()
}

/// Local real-time civil aviation state machine on standard 00:00 calendar day:
/// - Evaluates today's flights (`day_offset = 0`), dropping those >20m past departure/arrival.
/// - During evening (`>= 18:00`) if today has `< limit` flights left, appends tomorrow's
///   morning flights (`< 12:00`, offset `+1440`) so the board stays populated at night.
pub fn apply_state_machine_and_slice(
    today_items: &[FlightItem],
    tomorrow_items: Option<&[FlightItem]>,
    mode: &str,
    limit: usize,
    now_min: i32,
    sort_mode: &str,
) -> Vec<FlightItem> {
    let is_arrival = mode == "arrivals";

    let mut visible: Vec<(i32, FlightItem)> = today_items
        .iter()
        .filter_map(|orig| evaluate_single_flight(orig, 0, now_min, is_arrival))
        .collect();
    visible.sort_by_key(|(t, _)| *t);

    if visible.len() < limit && now_min >= 18 * 60 {
        if let Some(tmr_list) = tomorrow_items {
            let mut tmr_visible: Vec<(i32, FlightItem)> = tmr_list
                .iter()
                .filter(|orig| {
                    parse_hhmm_minutes(&orig.time)
                        .map(|m| m < 12 * 60)
                        .unwrap_or(false)
                })
                .filter_map(|orig| evaluate_single_flight(orig, 1440, now_min, is_arrival))
                .collect();
            tmr_visible.sort_by_key(|(t, _)| *t);
            visible.extend(tmr_visible);
        }
    }

    if sort_mode == "chronological" {
        let mut picked: Vec<(i32, FlightItem)> = visible.into_iter().take(limit).collect();
        picked.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.time.cmp(&b.1.time))
                .then_with(|| a.1.flight_no.cmp(&b.1.flight_no))
        });
        return picked.into_iter().map(|(_, f)| f).collect();
    }

    // Partition ascending candidates into 3 buckets:
    //   departed: DEPARTED / ARRIVED
    //   closed:   GATE CLOSED
    //   active:   FINAL CALL, BOARDING, ON TIME, DELAYED, LANDING, non-expired CANCELLED
    let mut departed: Vec<(i32, FlightItem)> = Vec::new();
    let mut closed: Vec<(i32, FlightItem)> = Vec::new();
    let mut active: Vec<(i32, FlightItem)> = Vec::new();

    for entry in visible {
        match entry.1.status.as_str() {
            "departed" | "arrived" => departed.push(entry),
            "gate_closed" => closed.push(entry),
            _ => active.push(entry),
        }
    }

    let (take_departed, take_closed, take_active) = if active.len() >= 5 {
        // Reserve at most 1 departed + 2 gate-closed so active flights always dominate the board
        let td = departed.len().min(1);
        let tc = closed.len().min(2);
        let ta = limit.saturating_sub(td + tc);
        (td, tc, ta)
    } else {
        // Fewer than 5 active flights: keep all active, then backfill with recent closed, then departed
        let ta = active.len().min(limit);
        let rem = limit.saturating_sub(ta);
        let tc = closed.len().min(rem);
        let td = departed.len().min(rem.saturating_sub(tc));
        (td, tc, ta)
    };

    let dep_start = departed.len().saturating_sub(take_departed);
    let clo_start = closed.len().saturating_sub(take_closed);

    let mut picked: Vec<(i32, FlightItem)> = Vec::with_capacity(limit);
    picked.extend(departed.into_iter().skip(dep_start));
    picked.extend(closed.into_iter().skip(clo_start));
    picked.extend(active.into_iter().take(take_active));
    picked.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.time.cmp(&b.1.time))
            .then_with(|| a.1.flight_no.cmp(&b.1.flight_no))
    });
    picked.into_iter().map(|(_, f)| f).collect()
}

/// Compact bilingual lookup is now maintained in `airport_dict.rs`.
async fn fetch_custom_api(
    client: &Client,
    api_url: &str,
    api_key: Option<&str>,
    airport_code: &str,
    mode: &str,
) -> Result<Vec<FlightItem>, String> {
    let url = api_url
        .replace("{code}", airport_code)
        .replace("{mode}", mode)
        .replace("{key}", api_key.unwrap_or(""));

    let mut req = client.get(&url);
    if let Some(key) = api_key {
        if !key.trim().is_empty() && !api_url.contains("{key}") {
            req = req.header("Authorization", format!("Bearer {}", key.trim()));
        }
    }
    let resp = req.send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("custom_api_http_{}", resp.status()));
    }
    let items: Vec<FlightItem> = resp.json().await.map_err(|e| e.to_string())?;
    if items.is_empty() {
        return Err("custom_api_empty".to_string());
    }
    Ok(items)
}

pub fn is_free_direct_airport(code: &str) -> bool {
    matches!(
        code.trim().to_ascii_uppercase().as_str(),
        "HKG" | "PVG" | "SHA"
    )
}

/// Fetch full standard-calendar-day flight list for `target_date` using shared `reqwest::Client`.
pub async fn fetch_flights_live_for_date_with_client(
    client: &Client,
    airport_code: &str,
    mode: &str,
    target_date: &str,
    is_tomorrow: bool,
    custom_api_url: Option<&str>,
    custom_api_key: Option<&str>,
) -> Result<Vec<FlightItem>, String> {
    if let Some(url) = custom_api_url {
        let trimmed = url.trim();
        if !trimmed.is_empty() && !is_tomorrow {
            return fetch_custom_api(client, trimmed, custom_api_key, airport_code, mode).await;
        }
    }

    let time_days = if is_tomorrow { "1" } else { "0" };
    match airport_code.trim().to_ascii_uppercase().as_str() {
        "HKG" => hkg::fetch_hkg_date(client, mode, target_date).await,
        "PVG" => avinex::fetch_avinex_date(client, "PVG", mode, time_days).await,
        "SHA" => avinex::fetch_avinex_date(client, "SHA", mode, time_days).await,
        _ => Err("requires_skylink_or_manual_pull".to_string()),
    }
}
