use crate::providers::{
    build_flight_nos, extract_codeshare_tokens, format_flight_no, parse_hhmm_minutes,
    resolve_dest_zh,
};
use crate::FlightItem;
use chrono::{DateTime, Local};
use reqwest::header::HeaderMap;
use reqwest::Client;
use serde_json::Value;

pub const SKYLINK_DIRECT_BASE: &str = "https://data.skylinkapi.com/v3.1";
pub const SKYLINK_RAPIDAPI_BASE: &str = "https://skylink-api.p.rapidapi.com/v3";

#[derive(Debug, Clone, Copy, Default)]
pub struct SkyLinkRateLimit {
    pub limit: Option<u32>,
    pub remaining: Option<u32>,
    pub reset_secs: Option<u64>,
}

#[derive(Debug)]
pub struct SkyLinkFetchResult {
    pub items: Vec<FlightItem>,
    pub rate_limit: SkyLinkRateLimit,
}

#[derive(Debug)]
pub enum SkyLinkFetchError {
    RateLimited(SkyLinkRateLimit),
    #[allow(dead_code)]
    Other(String),
}

fn parse_header_u32(headers: &HeaderMap, names: &[&str]) -> Option<u32> {
    for name in names {
        if let Some(val) = headers.get(*name).and_then(|v| v.to_str().ok()) {
            let trimmed = val.trim();
            if let Ok(n) = trimmed.parse::<u32>() {
                return Some(n);
            }
        }
    }
    None
}

fn parse_header_u64(headers: &HeaderMap, names: &[&str]) -> Option<u64> {
    for name in names {
        if let Some(val) = headers.get(*name).and_then(|v| v.to_str().ok()) {
            let trimmed = val.trim();
            if let Ok(n) = trimmed.parse::<u64>() {
                return Some(n);
            }
        }
    }
    None
}

/// Case-insensitively parses SkyLink direct (`X-Ratelimit-*`) and RapidAPI (`X-Ratelimit-Requests-*`) headers.
fn parse_rate_limit_headers(headers: &HeaderMap) -> SkyLinkRateLimit {
    SkyLinkRateLimit {
        limit: parse_header_u32(
            headers,
            &["x-ratelimit-limit", "x-ratelimit-requests-limit"],
        ),
        remaining: parse_header_u32(
            headers,
            &["x-ratelimit-remaining", "x-ratelimit-requests-remaining"],
        ),
        reset_secs: parse_header_u64(
            headers,
            &["x-ratelimit-reset", "x-ratelimit-requests-reset"],
        ),
    }
}

/// Map common IATA airport codes to ICAO codes for SkyLink schedules API.
/// Returns `None` for unlisted global airports so we fall back to `?iata=` instead of misrouting to ZBAA.
pub fn iata_to_icao_opt(code: &str) -> Option<&'static str> {
    match code.trim().to_ascii_uppercase().as_str() {
        "PEK" => Some("ZBAA"),
        "PKX" => Some("ZBAD"),
        "CAN" => Some("ZGGG"),
        "TNA" => Some("ZSJN"),
        "TAO" => Some("ZSQD"),
        "DLC" => Some("ZYTL"),
        "JNG" => Some("ZSJG"),
        "HKG" => Some("VHHH"),
        "PVG" => Some("ZSPD"),
        "SHA" => Some("ZSSS"),
        "SZX" => Some("ZGSZ"),
        "CTU" => Some("ZUUU"),
        "TFU" => Some("ZUTF"),
        "CKG" => Some("ZUCK"),
        "KMG" => Some("ZPPP"),
        "XIY" => Some("ZLXY"),
        "HGH" => Some("ZSHC"),
        "NKG" => Some("ZSNJ"),
        "WUH" => Some("ZHHH"),
        "CSX" => Some("ZGHA"),
        "XMN" => Some("ZSAM"),
        "FOC" => Some("ZSFZ"),
        "CGO" => Some("ZHCC"),
        "SHE" => Some("ZYTX"),
        "HRB" => Some("ZYHB"),
        "CGQ" => Some("ZYCC"),
        "TSN" => Some("ZBTJ"),
        "HAK" => Some("ZJHK"),
        "SYX" => Some("ZJSY"),
        "URC" => Some("ZWWW"),
        "LHW" => Some("ZLLL"),
        "NNG" => Some("ZGNN"),
        "KWE" => Some("ZUGY"),
        "KHN" => Some("ZSCN"),
        "HFE" => Some("ZSOF"),
        "TYN" => Some("ZBYN"),
        "WEF" => Some("ZSWF"),
        "YNT" => Some("ZSYT"),
        "WEH" => Some("ZSWH"),
        "LYI" => Some("ZSLY"),
        "MFM" => Some("VMMC"),
        "TPE" => Some("RCTP"),
        "TSA" => Some("RCSS"),
        "KHH" => Some("RCKH"),
        "NRT" => Some("RJAA"),
        "HND" => Some("RJTT"),
        "KIX" => Some("RJBB"),
        "ICN" => Some("RKSI"),
        "GMP" => Some("RKSS"),
        "SIN" => Some("WSSS"),
        "KUL" => Some("WMKK"),
        "BKK" => Some("VTBS"),
        "MNL" => Some("RPLL"),
        "DXB" => Some("OMDB"),
        "DOH" => Some("OTHH"),
        "IST" => Some("LTFM"),
        "LHR" => Some("EGLL"),
        "CDG" => Some("LFPG"),
        "AMS" => Some("EHAM"),
        "FRA" => Some("EDDF"),
        "MUC" => Some("EDDM"),
        "SYD" => Some("YSSY"),
        "MEL" => Some("YMML"),
        "AKL" => Some("NZAA"),
        "LAX" => Some("KLAX"),
        "SFO" => Some("KSFO"),
        "JFK" => Some("KJFK"),
        "SEA" => Some("KSEA"),
        "YVR" => Some("CYVR"),
        "YYZ" => Some("CYYZ"),
        _ => None,
    }
}

/// Reverse lookup from 4-letter ICAO code to 3-letter IATA code for exact ICAO search.
pub fn icao_to_iata_opt(icao: &str) -> Option<&'static str> {
    match icao.trim().to_ascii_uppercase().as_str() {
        "ZBAA" => Some("PEK"),
        "ZBAD" => Some("PKX"),
        "ZGGG" => Some("CAN"),
        "ZSJN" => Some("TNA"),
        "ZSQD" => Some("TAO"),
        "ZYTL" => Some("DLC"),
        "ZSJG" => Some("JNG"),
        "VHHH" => Some("HKG"),
        "ZSPD" => Some("PVG"),
        "ZSSS" => Some("SHA"),
        "ZGSZ" => Some("SZX"),
        "ZUUU" => Some("CTU"),
        "ZUTF" => Some("TFU"),
        "ZUCK" => Some("CKG"),
        "ZPPP" => Some("KMG"),
        "ZLXY" => Some("XIY"),
        "ZSHC" => Some("HGH"),
        "ZSNJ" => Some("NKG"),
        "ZHHH" => Some("WUH"),
        "ZGHA" => Some("CSX"),
        "ZSAM" => Some("XMN"),
        "ZSFZ" => Some("FOC"),
        "ZHCC" => Some("CGO"),
        "ZYTX" => Some("SHE"),
        "ZYHB" => Some("HRB"),
        "ZYCC" => Some("CGQ"),
        "ZBTJ" => Some("TSN"),
        "ZJHK" => Some("HAK"),
        "ZJSY" => Some("SYX"),
        "ZWWW" => Some("URC"),
        "ZLLL" => Some("LHW"),
        "ZGNN" => Some("NNG"),
        "ZUGY" => Some("KWE"),
        "ZSCN" => Some("KHN"),
        "ZSOF" => Some("HFE"),
        "ZBYN" => Some("TYN"),
        "ZSWF" => Some("WEF"),
        "ZSYT" => Some("YNT"),
        "ZSWH" => Some("WEH"),
        "ZSLY" => Some("LYI"),
        "VMMC" => Some("MFM"),
        "RCTP" => Some("TPE"),
        "RCSS" => Some("TSA"),
        "RCKH" => Some("KHH"),
        "RJAA" => Some("NRT"),
        "RJTT" => Some("HND"),
        "RJBB" => Some("KIX"),
        "RKSI" => Some("ICN"),
        "RKSS" => Some("GMP"),
        "WSSS" => Some("SIN"),
        "WMKK" => Some("KUL"),
        "VTBS" => Some("BKK"),
        "RPLL" => Some("MNL"),
        "OMDB" => Some("DXB"),
        "OTHH" => Some("DOH"),
        "LTFM" => Some("IST"),
        "EGLL" => Some("LHR"),
        "LFPG" => Some("CDG"),
        "EHAM" => Some("AMS"),
        "EDDF" => Some("FRA"),
        "EDDM" => Some("MUC"),
        "YSSY" => Some("SYD"),
        "YMML" => Some("MEL"),
        "NZAA" => Some("AKL"),
        "KLAX" => Some("LAX"),
        "KSFO" => Some("SFO"),
        "KJFK" => Some("JFK"),
        "KSEA" => Some("SEA"),
        "CYVR" => Some("YVR"),
        "CYYZ" => Some("YYZ"),
        _ => None,
    }
}

fn get_str(v: &Value, keys: &[&str]) -> String {
    for k in keys {
        if let Some(s) = v.get(*k).and_then(|x| x.as_str()) {
            let t = s.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
    }
    String::new()
}

fn parse_time_field(raw: &str) -> Option<(i32, String)> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if s.contains('T') {
        if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
            let local = dt.with_timezone(&Local);
            let hhmm = local.format("%H:%M").to_string();
            let mins = parse_hhmm_minutes(&hhmm)?;
            return Some((mins, hhmm));
        }
    }
    let mins = parse_hhmm_minutes(s)?;
    Some((mins, format!("{:02}:{:02}", mins / 60, mins % 60)))
}

fn normalize_terminal(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() || t == "--" || t.eq_ignore_ascii_case("null") {
        "T1".to_string()
    } else if t.starts_with('T') || t.starts_with('t') || t.starts_with('S') || t.starts_with('s') {
        t.to_ascii_uppercase()
    } else {
        format!("T{}", t.to_ascii_uppercase())
    }
}

fn map_skylink_status(status_raw: &str, is_arrival: bool) -> (String, String, String) {
    let s = status_raw.trim();
    let u = s.to_ascii_uppercase();

    if u.contains("CANCEL") {
        return ("cancelled".into(), "取消".into(), "CANCELLED".into());
    }
    if u.contains("BOARD") {
        return ("boarding".into(), "正在登机".into(), "BOARDING".into());
    }
    if u.contains("LAND") || u.contains("ARRIV") {
        let hhmm = s
            .split_whitespace()
            .find(|tok| tok.contains(':'))
            .unwrap_or("");
        return (
            "boarding".into(),
            if hhmm.is_empty() {
                "已到达".into()
            } else {
                format!("已到达 {}", hhmm)
            },
            if hhmm.is_empty() {
                "ARRIVED".into()
            } else {
                format!("Arr {}", hhmm)
            },
        );
    }
    if u.contains("DEPART") {
        let hhmm = s
            .split_whitespace()
            .find(|tok| tok.contains(':'))
            .unwrap_or("");
        return (
            "scheduled".into(),
            if hhmm.is_empty() {
                "已起飞".into()
            } else {
                format!("已起飞 {}", hhmm)
            },
            if hhmm.is_empty() {
                "DEPARTED".into()
            } else {
                format!("Dep {}", hhmm)
            },
        );
    }
    if u.starts_with("ESTIMATED") || u.starts_with("EST") {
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
    if u.contains("DELAY") {
        return ("delayed".into(), "延误".into(), "DELAYED".into());
    }
    if u.contains("SCHED") || s.is_empty() {
        return ("scheduled".into(), "准点".into(), "ON TIME".into());
    }
    if is_arrival {
        ("scheduled".into(), "准点".into(), s.to_string())
    } else {
        ("scheduled".into(), s.to_string(), s.to_string())
    }
}

/// Convert "YYYY-MM-DD" to SkyLink's "DD-MM-YYYY" date parameter.
fn yyyy_mm_dd_to_dd_mm_yyyy(iso: &str) -> Option<String> {
    let mut parts = iso.split('-');
    let y = parts.next()?;
    let m = parts.next()?;
    let d = parts.next()?;
    Some(format!("{}-{}-{}", d, m, y))
}

/// Fetches airport departures/arrivals from SkyLink API v3.1 (verified HTTP 200 JSON).
/// When `target_date_opt` is `Some("YYYY-MM-DD")` (for tomorrow pre-fetch), appends `&date=DD-MM-YYYY`.
pub async fn fetch_skylink_board(
    client: &Client,
    api_key: &str,
    airport_code: &str,
    mode: &str,
    target_date_opt: Option<&str>,
    icao_override: Option<&str>,
) -> Result<SkyLinkFetchResult, SkyLinkFetchError> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err(SkyLinkFetchError::Other("missing_skylink_key".to_string()));
    }

    let is_arrival = mode == "arrivals";
    let path = if is_arrival {
        "schedules/arrivals"
    } else {
        "schedules/departures"
    };
    let clean_override = icao_override
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| s.len() == 4 && s.chars().all(|c| c.is_ascii_alphanumeric()));
    let query_param = if let Some(icao) = clean_override {
        format!("icao={}", icao)
    } else if let Some(icao) = iata_to_icao_opt(airport_code) {
        format!("icao={}", icao)
    } else {
        format!("iata={}", airport_code.trim().to_ascii_uppercase())
    };
    let date_qs = target_date_opt
        .and_then(yyyy_mm_dd_to_dd_mm_yyyy)
        .map(|d| format!("&date={}", d))
        .unwrap_or_default();

    let direct_url = format!("{}/{}?{}{}", SKYLINK_DIRECT_BASE, path, query_param, date_qs);
    let direct_resp = client
        .get(&direct_url)
        .header("x-api-key", key)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| SkyLinkFetchError::Other(format!("skylink_req: {}", e)))?;

    let resp = if direct_resp.status().is_success() {
        direct_resp
    } else if direct_resp.status().as_u16() == 429 {
        let rl = parse_rate_limit_headers(direct_resp.headers());
        return Err(SkyLinkFetchError::RateLimited(rl));
    } else if direct_resp.status().as_u16() == 401 || direct_resp.status().as_u16() == 403 {
        let rapid_url = format!("{}/{}?{}{}", SKYLINK_RAPIDAPI_BASE, path, query_param, date_qs);
        let r = client
            .get(&rapid_url)
            .header("x-rapidapi-key", key)
            .header("x-rapidapi-host", "skylink-api.p.rapidapi.com")
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| SkyLinkFetchError::Other(format!("skylink_rapid_req: {}", e)))?;
        if r.status().as_u16() == 429 {
            let rl = parse_rate_limit_headers(r.headers());
            return Err(SkyLinkFetchError::RateLimited(rl));
        }
        if !r.status().is_success() {
            return Err(SkyLinkFetchError::Other(format!(
                "skylink_http_{}",
                r.status().as_u16()
            )));
        }
        r
    } else {
        return Err(SkyLinkFetchError::Other(format!(
            "skylink_http_{}",
            direct_resp.status().as_u16()
        )));
    };

    let rate_limit = parse_rate_limit_headers(resp.headers());

    let body: Value = resp
        .json()
        .await
        .map_err(|e| SkyLinkFetchError::Other(format!("skylink_json: {}", e)))?;

    let flights = body
        .get("flights")
        .and_then(|v| v.as_array())
        .ok_or_else(|| SkyLinkFetchError::Other("skylink_missing_flights".to_string()))?;

    let mut candidates: Vec<(i32, FlightItem)> = Vec::new();
    for f in flights {
        // Real v3.1 schema uses PascalCase: Flight, Time, IATA, Destination/Origin, Airline, Status
        let fnum = get_str(f, &["Flight", "flight_number", "flightNumber"]);
        if fnum.is_empty() {
            continue;
        }
        let raw_time = get_str(f, &["Time", "scheduled_time", "scheduledTime"]);
        let Some((t_min, sched_hhmm)) = parse_time_field(&raw_time) else {
            continue;
        };

        let iata = get_str(
            f,
            if is_arrival {
                &["IATA", "origin_iata", "destination_iata"]
            } else {
                &["IATA", "destination_iata", "origin_iata"]
            },
        )
        .to_ascii_uppercase();

        let fallback_city = get_str(
            f,
            if is_arrival {
                &["Origin", "origin_city", "Destination"]
            } else {
                &["Destination", "destination_city", "Origin"]
            },
        );

        let dest_zh = resolve_dest_zh(&iata, &fallback_city);
        let dest_en = if !iata.is_empty() {
            iata
        } else {
            fallback_city
        };

        let status_raw = get_str(f, &["Status", "status"]);
        let (status, status_zh, status_en) = map_skylink_status(&status_raw, is_arrival);

        let terminal_raw = get_str(f, &["Terminal", "terminal"]);
        let gate_raw = get_str(f, &["Gate", "gate"]);
        let airline_raw = f
            .get("Airline")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .or_else(|| {
                f.get("airline")
                    .and_then(|a| a.get("iata").or_else(|| a.get("name")))
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
            })
            .unwrap_or_default();

        let mut share_codes = Vec::new();
        for key in ["Codeshares", "codeshares", "codeshare", "shareFlights"] {
            if let Some(val) = f.get(key) {
                match val {
                    Value::Array(arr) => {
                        for entry in arr {
                            if let Some(s) = entry.as_str() {
                                share_codes.extend(extract_codeshare_tokens(s));
                            } else {
                                let code = get_str(
                                    entry,
                                    &["Flight", "flight_number", "flightNumber", "no"],
                                );
                                if !code.is_empty() {
                                    share_codes.push(code);
                                }
                            }
                        }
                    }
                    Value::String(s) => {
                        share_codes.extend(extract_codeshare_tokens(s));
                    }
                    _ => {}
                }
            }
        }
        let flight_nos = build_flight_nos(&fnum, share_codes);
        let primary_no = flight_nos
            .first()
            .cloned()
            .unwrap_or_else(|| format_flight_no(&fnum));

        candidates.push((
            t_min,
            FlightItem {
                time: sched_hhmm,
                airline: airline_raw,
                color: "#3b82f6".to_string(),
                flight_no: primary_no,
                flight_nos,
                dest: dest_zh,
                dest_en,
                terminal: normalize_terminal(&terminal_raw),
                gate: if gate_raw.is_empty() {
                    "--".to_string()
                } else {
                    gate_raw
                },
                status,
                status_text: status_zh,
                status_text_en: status_en,
            },
        ));
    }

    let full_day: Vec<FlightItem> = candidates.into_iter().map(|(_, f)| f).collect();
    if full_day.is_empty() {
        return Err(SkyLinkFetchError::Other("skylink_empty_op_day".to_string()));
    }
    Ok(SkyLinkFetchResult {
        items: full_day,
        rate_limit,
    })
}
