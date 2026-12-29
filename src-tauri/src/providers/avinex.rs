use crate::providers::{
    build_flight_nos, extract_codeshare_tokens, parse_hhmm_minutes, resolve_dest_zh,
};
use crate::FlightItem;
use chrono::{Local, Timelike};
use reqwest::Client;
use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Deserialize)]
struct AvinexResp {
    #[serde(default)]
    success: bool,
    data: Option<AvinexData>,
}

#[derive(Debug, Deserialize)]
struct AvinexData {
    #[serde(rename = "flightList", default)]
    flight_list: String,
}

fn compact_terminal(raw: &str, airport_code: &str) -> String {
    if raw.contains("T1") {
        "T1".into()
    } else if raw.contains("T2") {
        "T2".into()
    } else if raw.contains("S1") {
        "S1".into()
    } else if raw.contains("S2") {
        "S2".into()
    } else if airport_code == "SHA" {
        "T2".into()
    } else {
        "T1".into()
    }
}

fn translate_avinex_status(
    status_raw: &str,
    est_raw: &str,
    act_raw: &str,
    is_arrival: bool,
) -> (String, String, String) {
    let s = status_raw.trim();
    if s.contains("取消") {
        return ("cancelled".into(), "取消".into(), "CANCELLED".into());
    }
    if s.contains("延误") {
        return ("delayed".into(), "延误".into(), "DELAYED".into());
    }
    if s.contains("登机") {
        return ("boarding".into(), "正在登机".into(), "BOARDING".into());
    }
    if s.contains("到达") || (is_arrival && !act_raw.trim().is_empty()) {
        return ("boarding".into(), "已到达".into(), "ARRIVED".into());
    }
    if s.contains("起飞") || (!is_arrival && !act_raw.trim().is_empty()) {
        let hhmm = act_raw.split_whitespace().nth(1).unwrap_or("");
        let short = if hhmm.len() >= 5 { &hhmm[..5] } else { hhmm };
        return (
            "scheduled".into(),
            if short.is_empty() { "已起飞".into() } else { format!("已起飞 {}", short) },
            if short.is_empty() { "DEPARTED".into() } else { format!("Dep {}", short) },
        );
    }
    let est = est_raw.trim();
    if !est.is_empty() {
        let hhmm = est.split_whitespace().nth(1).unwrap_or(est);
        let short = if hhmm.len() >= 5 { &hhmm[..5] } else { hhmm };
        return (
            "est".into(),
            format!("预计 {}", short),
            format!("Est at {}", short),
        );
    }
    if !s.is_empty() {
        return ("scheduled".into(), s.to_string(), "ON TIME".into());
    }
    ("scheduled".into(), "准点".into(), "ON TIME".into())
}

async fn fetch_direction(
    client: &Client,
    airport_code: &str,
    direction: &str,
    time_days: &str,
    is_arrival: bool,
) -> Result<Vec<(i32, FlightItem)>, String> {
    let time_span = if time_days == "0" {
        let start_h = Local::now().hour().saturating_sub(1);
        format!("{:02}:00-23:59", start_h)
    } else {
        "00:00-23:59".to_string()
    };

    let params = [
        ("action", "GetData"),
        ("currentPage", "1"),
        ("pageSize", "40"),
        ("flightType", "1"),
        ("direction", direction),
        ("airCities", ""),
        ("airCities2", airport_code),
        ("airCompanies", ""),
        ("timeDays", time_days),
        ("timeSpan", time_span.as_str()),
        ("flightNum", ""),
    ];

    let resp = client
        .post("https://www.avinex.com/AvinexApi/OldFlightHandler.aspx")
        .header("Referer", "https://www.avinex.com/flights/index.html")
        .header("Origin", "https://www.avinex.com")
        .header("Accept", "application/json, text/plain, */*")
        .header("Accept-Language", "zh-CN,zh;q=0.9,en;q=0.8")
        .form(&params)
        .send()
        .await
        .map_err(|e| format!("avinex_req: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("avinex_http_{}", resp.status()));
    }

    let parsed: AvinexResp = resp
        .json()
        .await
        .map_err(|e| format!("avinex_json: {}", e))?;
    if !parsed.success {
        return Err("avinex_success_false".to_string());
    }
    let raw_list = parsed
        .data
        .map(|d| d.flight_list)
        .unwrap_or_default();
    if raw_list.trim().is_empty() {
        return Ok(Vec::new());
    }

    let rows: Vec<Value> = serde_json::from_str(&raw_list)
        .map_err(|e| format!("avinex_inner_json: {}", e))?;

    let mut out = Vec::new();
    for row in rows {
        let flight_no = row
            .get("主航班号")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if flight_no.is_empty() {
            continue;
        }

        let plan_time = row
            .get("具体时间")
            .or_else(|| row.get("显示计划时间"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let Some(t_min) = parse_hhmm_minutes(plan_time) else {
            continue;
        };

        let iata_key = if is_arrival { "出发地代号" } else { "目的地代号" };
        let name_key = if is_arrival { "出发地" } else { "目的地" };
        let iata = row
            .get(iata_key)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_ascii_uppercase();
        let zh_raw = row
            .get(name_key)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let zh_clean = zh_raw.replace(' ', "");
        let dest_zh = resolve_dest_zh(&iata, &zh_clean);
        let dest_en = if !iata.is_empty() { iata } else { dest_zh.clone() };

        let terminal_raw = row
            .get("候机楼")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let status_raw = row.get("状态").and_then(|v| v.as_str()).unwrap_or("");
        let est_raw = row
            .get(if is_arrival { "预计到达时间" } else { "预计出发时间" })
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let act_raw = row
            .get(if is_arrival { "实际到达时间" } else { "实际出发时间" })
            .and_then(|v| v.as_str())
            .unwrap_or("");

        let (status, status_zh, status_en) =
            translate_avinex_status(status_raw, est_raw, act_raw, is_arrival);

        let mut share_tokens = Vec::new();
        for key in ["子航班号", "共享航班号", "codeshare", "shareFlights"] {
            if let Some(raw_share) = row.get(key).and_then(|v| v.as_str()) {
                share_tokens.extend(extract_codeshare_tokens(raw_share));
            }
        }
        let flight_nos = build_flight_nos(flight_no, share_tokens);
        let display_no = flight_nos
            .first()
            .cloned()
            .unwrap_or_else(|| flight_no.to_string());

        out.push((
            t_min,
            FlightItem {
                time: plan_time.to_string(),
                airline: row
                    .get("航空公司")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                color: "#3b82f6".to_string(),
                flight_no: display_no,
                flight_nos,
                dest: dest_zh,
                dest_en,
                terminal: compact_terminal(terminal_raw, airport_code),
                gate: "--".to_string(),
                status,
                status_text: status_zh,
                status_text_en: status_en,
            },
        ));
    }

    Ok(out)
}

/// Official Shanghai Airport Group (Avinex) endpoint covering PVG and SHA (`timeDays`: "0"=today, "1"=tomorrow).
pub async fn fetch_avinex_date(
    client: &Client,
    airport_code: &str,
    mode: &str,
    time_days: &str,
) -> Result<Vec<FlightItem>, String> {
    let is_arrival = mode == "arrivals";
    let dir_dom = if is_arrival { "2" } else { "1" };
    let dir_int = if is_arrival { "4" } else { "3" };

    let mut combined = fetch_direction(client, airport_code, dir_dom, time_days, is_arrival).await?;
    if let Ok(mut int_rows) = fetch_direction(client, airport_code, dir_int, time_days, is_arrival).await {
        combined.append(&mut int_rows);
    }

    let full_day: Vec<FlightItem> = combined.into_iter().map(|(_, f)| f).collect();
    if full_day.is_empty() {
        return Err("avinex_empty_day".to_string());
    }
    Ok(full_day)
}
