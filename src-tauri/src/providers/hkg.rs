use crate::providers::{build_flight_nos, parse_hhmm_minutes, resolve_dest_zh};
use crate::FlightItem;
use reqwest::Client;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct HkgDay {
    date: String,
    #[serde(default)]
    list: Vec<HkgEntry>,
}

#[derive(Debug, Deserialize)]
struct HkgEntry {
    #[serde(default)]
    time: String,
    #[serde(default)]
    flight: Vec<HkgFlightRef>,
    #[serde(default)]
    status: String,
    #[serde(default)]
    destination: Vec<String>,
    #[serde(default)]
    origin: Vec<String>,
    #[serde(default)]
    terminal: String,
    #[serde(default)]
    gate: String,
}

#[derive(Debug, Deserialize)]
struct HkgFlightRef {
    #[serde(default)]
    no: String,
    #[serde(default)]
    airline: String,
}

fn translate_hkg_status(raw: &str, is_arrival: bool) -> (String, String, String) {
    let s = raw.trim();
    let upper = s.to_ascii_uppercase();

    if s.is_empty() {
        return ("scheduled".into(), "准点".into(), "ON TIME".into());
    }
    if upper.contains("CANCEL") {
        return ("cancelled".into(), "取消".into(), "CANCELLED".into());
    }
    if upper.contains("DELAY") {
        return ("delayed".into(), "延误".into(), "DELAYED".into());
    }
    if upper.contains("BOARDING") {
        return ("boarding".into(), "正在登机".into(), "BOARDING".into());
    }
    if upper.contains("FINAL CALL") {
        return ("boarding".into(), "最后召集".into(), "FINAL CALL".into());
    }
    if upper.contains("GATE OPEN") {
        return ("boarding".into(), "登机口开".into(), "GATE OPEN".into());
    }
    if upper.contains("GATE CLOSED") {
        return ("scheduled".into(), "已关闸".into(), "GATE CLOSED".into());
    }
    if upper.contains("AT GATE") || upper.contains("LANDED") {
        return ("boarding".into(), "已到达".into(), "ARRIVED".into());
    }
    if upper.starts_with("DEP ") {
        let time = s.split_whitespace().nth(1).unwrap_or("");
        return (
            "scheduled".into(),
            if time.is_empty() { "已起飞".into() } else { format!("已起飞 {}", time) },
            s.to_string(),
        );
    }
    if upper.starts_with("EST ") || upper.starts_with("EST AT") {
        let hhmm = s
            .split_whitespace()
            .find(|tok| tok.contains(':'))
            .unwrap_or("");
        if !hhmm.is_empty() {
            return (
                "est".into(),
                format!("预计 {}", hhmm),
                format!("Est at {}", hhmm),
            );
        }
        return ("est".into(), "预计变更".into(), s.to_string());
    }
    if is_arrival && upper.contains("ARRIV") {
        return ("boarding".into(), "已到达".into(), "ARRIVED".into());
    }

    ("scheduled".into(), s.to_string(), s.to_string())
}

/// Official Hong Kong International Airport open flightinfo REST endpoint (standard calendar day).
pub async fn fetch_hkg_date(
    client: &Client,
    mode: &str,
    target_date: &str,
) -> Result<Vec<FlightItem>, String> {
    let is_arrival = mode == "arrivals";
    let url = format!(
        "https://www.hongkongairport.com/flightinfo-rest/rest/flights/past?date={}&lang=en&cargo=false&arrival={}",
        target_date,
        if is_arrival { "true" } else { "false" }
    );

    let resp = client
        .get(&url)
        .header("Referer", "https://www.hongkongairport.com/")
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("hkg_req: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("hkg_http_{}", resp.status()));
    }

    let days: Vec<HkgDay> = resp
        .json()
        .await
        .map_err(|e| format!("hkg_json: {}", e))?;

    // Standard 00:00~23:59 calendar day filter
    let day = days
        .iter()
        .find(|d| d.date == target_date)
        .ok_or_else(|| "hkg_date_not_published".to_string())?;

    let mut full_day: Vec<FlightItem> = Vec::new();
    for entry in &day.list {
        let Some(primary) = entry.flight.first() else {
            continue;
        };
        let flight_no = primary.no.trim();
        if flight_no.is_empty() {
            continue;
        }
        if parse_hhmm_minutes(&entry.time).is_none() {
            continue;
        }

        let iata = if is_arrival {
            entry.origin.first().map(|s| s.as_str()).unwrap_or("--")
        } else {
            entry.destination.first().map(|s| s.as_str()).unwrap_or("--")
        };
        let dest_zh = resolve_dest_zh(iata, iata);
        let dest_en = iata.to_ascii_uppercase();

        let (status, status_zh, status_en) = translate_hkg_status(&entry.status, is_arrival);
        let ter_raw = entry.terminal.trim();
        let terminal = if ter_raw.is_empty() || ter_raw == "--" || ter_raw.eq_ignore_ascii_case("null") {
            "T1".to_string()
        } else {
            ter_raw.to_string()
        };

        let extras = entry.flight.iter().skip(1).map(|f| f.no.clone());
        let flight_nos = build_flight_nos(flight_no, extras);
        let primary_display = flight_nos
            .first()
            .cloned()
            .unwrap_or_else(|| flight_no.to_string());

        full_day.push(FlightItem {
            time: entry.time.trim().to_string(),
            airline: primary.airline.trim().to_string(),
            color: "#006564".to_string(),
            flight_no: primary_display,
            flight_nos,
            dest: dest_zh,
            dest_en,
            terminal,
            gate: if entry.gate.trim().is_empty() {
                "--".to_string()
            } else {
                entry.gate.trim().to_string()
            },
            status,
            status_text: status_zh,
            status_text_en: status_en,
        });
    }

    if full_day.is_empty() {
        return Err("hkg_empty_day".to_string());
    }
    Ok(full_day)
}
