use crate::providers::{build_flight_nos, format_flight_no, parse_hhmm_minutes, resolve_dest_zh};
use crate::FlightItem;
use reqwest::Client;
use serde_json::{json, Value};

pub const VARIFLIGHT_MCP_URL: &str = "https://c-gw.variflight.com/chat_message/mcp/api";

/// Extract JSON-RPC payload from either plain JSON or SSE (`data: {...}`) responses.
fn parse_mcp_body(raw: &str) -> Result<Value, String> {
    let trimmed = raw.trim();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        return serde_json::from_str::<Value>(trimmed).map_err(|e| format!("mcp_json: {}", e));
    }

    let mut last_json: Option<Value> = None;
    for line in trimmed.lines() {
        if let Some(rest) = line.strip_prefix("data:") {
            let payload = rest.trim();
            if payload.is_empty() || payload == "[DONE]" {
                continue;
            }
            if let Ok(v) = serde_json::from_str::<Value>(payload) {
                last_json = Some(v);
            }
        }
    }
    last_json.ok_or_else(|| "mcp_empty_sse_payload".to_string())
}

async fn mcp_post(
    client: &Client,
    api_key: &str,
    session_id: Option<&str>,
    body: Value,
) -> Result<(Option<String>, Value), String> {
    let mut req = client
        .post(VARIFLIGHT_MCP_URL)
        .header("Authorization", format!("Bearer {}", api_key.trim()))
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream");

    if let Some(sid) = session_id {
        if !sid.is_empty() {
            req = req.header("Mcp-Session-Id", sid);
        }
    }

    let resp = req
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("vf_req: {}", e))?;

    let new_sid = resp
        .headers()
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| format!("vf_read: {}", e))?;

    if !status.is_success() {
        return Err(format!("vf_http_{}", status.as_u16()));
    }

    let parsed = parse_mcp_body(&text)?;
    if let Some(err) = parsed.get("error") {
        let msg = err
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("mcp_rpc_error");
        return Err(format!("vf_rpc: {}", msg));
    }
    Ok((new_sid, parsed))
}

fn translate_vf_status(
    status_raw: &str,
    plan_hhmm: &str,
    est_hhmm: &str,
    act_hhmm: &str,
    is_arrival: bool,
) -> (String, String, String) {
    let s = status_raw.trim();
    if s.contains("取消") {
        return ("cancelled".into(), "取消".into(), "CANCELLED".into());
    }
    if s.contains("延误") {
        return ("delayed".into(), "延误".into(), "DELAYED".into());
    }
    if s.contains("登机结束") {
        return ("boarding".into(), "登机结束".into(), "GATE CLOSED".into());
    }
    if s.contains("正在登机") || s.contains("催促") {
        return ("boarding".into(), "正在登机".into(), "BOARDING".into());
    }
    if s.contains("到达") {
        return ("boarding".into(), "已到达".into(), "ARRIVED".into());
    }
    if s.contains("起飞") || (!is_arrival && !act_hhmm.trim().is_empty()) {
        return (
            "scheduled".into(),
            if act_hhmm.trim().is_empty() {
                "已起飞".into()
            } else {
                format!("已起飞 {}", act_hhmm.trim())
            },
            if act_hhmm.trim().is_empty() {
                "DEPARTED".into()
            } else {
                format!("Dep {}", act_hhmm.trim())
            },
        );
    }
    let est = est_hhmm.trim();
    if !est.is_empty() && est != plan_hhmm.trim() {
        return (
            "est".into(),
            format!("预计 {}", est),
            format!("Est at {}", est),
        );
    }
    ("scheduled".into(), "准点".into(), "ON TIME".into())
}

fn get_str(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn parse_board_items(result: &Value, is_arrival: bool) -> Vec<FlightItem> {
    // 1. Prefer structuredContent.items directly (feeyo-ai-agent-mcp-api standard)
    let items_val: Option<&Vec<Value>> = result
        .get("structuredContent")
        .and_then(|sc| sc.get("items"))
        .and_then(|it| it.as_array());

    let fallback_items: Vec<Value>;
    let rows: &[Value] = if let Some(arr) = items_val {
        arr.as_slice()
    } else {
        let parsed = result
            .get("content")
            .and_then(|c| c.as_array())
            .and_then(|arr| {
                arr.iter().find_map(|entry| {
                    let txt = entry.get("text")?.as_str()?;
                    let idx = txt.find('{')?;
                    serde_json::from_str::<Value>(&txt[idx..]).ok()
                })
            });
        fallback_items = parsed
            .and_then(|v| v.get("items").and_then(|x| x.as_array()).cloned())
            .unwrap_or_default();
        fallback_items.as_slice()
    };

    let mut out = Vec::new();
    for r in rows {
        let fnum_raw = get_str(r, "flightNumber");
        if fnum_raw.is_empty() {
            continue;
        }
        let plan_hhmm = if is_arrival {
            get_str(r, "arrPlanHour")
        } else {
            get_str(r, "depPlanHour")
        };
        let Some(t_min) = parse_hhmm_minutes(&plan_hhmm) else {
            continue;
        };
        let hhmm = format!("{:02}:{:02}", t_min / 60, t_min % 60);

        let est_hhmm = if is_arrival {
            get_str(r, "arrEstHour")
        } else {
            get_str(r, "depEstHour")
        };
        let act_hhmm = if is_arrival {
            get_str(r, "arrActHour")
        } else {
            get_str(r, "depActHour")
        };

        let iata = if is_arrival {
            get_str(r, "departureCode")
        } else {
            get_str(r, "arrivalCode")
        }
        .to_ascii_uppercase();

        let city_raw = if is_arrival {
            get_str(r, "departure")
        } else {
            get_str(r, "arrival")
        };
        let dest_zh = resolve_dest_zh(&iata, &city_raw);
        let dest_en = if !iata.is_empty() {
            iata
        } else {
            dest_zh.clone()
        };

        let terminal_raw = if is_arrival {
            get_str(r, "arrTerminal")
        } else {
            get_str(r, "depTerminal")
        };
        let terminal = if terminal_raw.is_empty()
            || terminal_raw == "--"
            || terminal_raw.eq_ignore_ascii_case("null")
        {
            "T1".to_string()
        } else {
            terminal_raw
        };

        let status_raw = get_str(r, "flightStatus");
        let (status, status_zh, status_en) =
            translate_vf_status(&status_raw, &hhmm, &est_hhmm, &act_hhmm, is_arrival);

        let flight_nos = build_flight_nos(&fnum_raw, Vec::new());
        let primary_no = flight_nos
            .first()
            .cloned()
            .unwrap_or_else(|| format_flight_no(&fnum_raw));

        out.push(FlightItem {
            time: hhmm,
            airline: get_str(r, "airlineCode"),
            color: "#3b82f6".to_string(),
            flight_no: primary_no,
            flight_nos,
            dest: dest_zh,
            dest_en,
            terminal,
            gate: "--".to_string(),
            status,
            status_text: status_zh,
            status_text_en: status_en,
        });
    }
    out
}

/// Calls VariFlight's verified single-airport live board tool `getAirportFlightBoard`
/// (`local`: IATA code, `out`: "0" departures / "1" arrivals) — exactly 1 credit per call.
pub async fn fetch_airport_board_once(
    client: &Client,
    api_key: &str,
    airport_code: &str,
    mode: &str,
) -> Result<Vec<FlightItem>, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("missing_variflight_key".to_string());
    }

    let (sid, _init) = mcp_post(
        client,
        key,
        None,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "airport-fids-widget", "version": "0.1.0" }
            }
        }),
    )
    .await?;

    let is_arrival = mode == "arrivals";
    let (_, call_resp) = mcp_post(
        client,
        key,
        sid.as_deref(),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "getAirportFlightBoard",
                "arguments": {
                    "local": airport_code.trim().to_ascii_uppercase(),
                    "out": if is_arrival { "1" } else { "0" }
                }
            }
        }),
    )
    .await?;

    let result = call_resp.get("result").cloned().unwrap_or(Value::Null);
    if result.get("isError").and_then(|v| v.as_bool()) == Some(true) {
        return Err("vf_tool_error".to_string());
    }

    let items = parse_board_items(&result, is_arrival);
    if items.is_empty() {
        return Err("vf_empty_result".to_string());
    }
    Ok(items)
}
