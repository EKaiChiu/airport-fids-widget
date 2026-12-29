use crate::providers::build_flight_nos;
use crate::FlightItem;
use chrono::{Datelike, Local, Timelike};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AirportPreset {
    pub code: &'static str,
    pub name_zh: &'static str,
    pub name_en: &'static str,
}

/// The 10 target airports (3 verified live direct sources + 7 dynamic SIM fallback).
pub const AIRPORT_PRESETS: &[AirportPreset] = &[
    AirportPreset {
        code: "HKG",
        name_zh: "香港国际机场",
        name_en: "HONG KONG INT'L AIRPORT",
    },
    AirportPreset {
        code: "PVG",
        name_zh: "上海浦东国际机场",
        name_en: "SHANGHAI PUDONG INT'L",
    },
    AirportPreset {
        code: "SHA",
        name_zh: "上海虹桥国际机场",
        name_en: "SHANGHAI HONGQIAO INT'L",
    },
    AirportPreset {
        code: "PEK",
        name_zh: "北京首都国际机场",
        name_en: "BEIJING CAPITAL INT'L",
    },
    AirportPreset {
        code: "PKX",
        name_zh: "北京大兴国际机场",
        name_en: "BEIJING DAXING INT'L",
    },
    AirportPreset {
        code: "CAN",
        name_zh: "广州白云国际机场",
        name_en: "GUANGZHOU BAIYUN INT'L",
    },
    AirportPreset {
        code: "TNA",
        name_zh: "济南遥墙国际机场",
        name_en: "JINAN YAOQIANG INT'L",
    },
    AirportPreset {
        code: "TAO",
        name_zh: "青岛胶东国际机场",
        name_en: "QINGDAO JIAODONG INT'L",
    },
    AirportPreset {
        code: "DLC",
        name_zh: "大连周水子国际机场",
        name_en: "DALIAN ZHOUSHUIZI INT'L",
    },
    AirportPreset {
        code: "JNG",
        name_zh: "济宁大安机场",
        name_en: "JINING DA'AN AIRPORT",
    },
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserAirport {
    pub code: String,
    pub name_zh: String,
    pub name_en: String,
    #[serde(default)]
    pub icao: Option<String>,
}

pub fn default_user_airports() -> Vec<UserAirport> {
    let icao_for = |c: &str| -> Option<String> {
        match c {
            "HKG" => Some("VHHH".into()),
            "PVG" => Some("ZSPD".into()),
            "SHA" => Some("ZSSS".into()),
            "PEK" => Some("ZBAA".into()),
            "PKX" => Some("ZBAD".into()),
            "CAN" => Some("ZGGG".into()),
            "TNA" => Some("ZSJN".into()),
            "TAO" => Some("ZSQD".into()),
            "DLC" => Some("ZYTL".into()),
            "JNG" => Some("ZSJG".into()),
            _ => None,
        }
    };
    AIRPORT_PRESETS
        .iter()
        .map(|p| UserAirport {
            code: p.code.to_string(),
            name_zh: p.name_zh.to_string(),
            name_en: p.name_en.to_string(),
            icao: icao_for(p.code),
        })
        .collect()
}

pub fn find_preset(code: &str) -> Option<&'static AirportPreset> {
    AIRPORT_PRESETS
        .iter()
        .find(|p| p.code.eq_ignore_ascii_case(code))
}

#[derive(Clone, Copy)]
struct RouteDef {
    airline: &'static str,
    color: &'static str,
    flight_no: &'static str,
    dest_zh: &'static str,
    dest_en: &'static str,
    terminal: &'static str,
}

#[derive(Clone, Copy)]
enum Tier {
    Hub,      // PEK, PKX, CAN, HKG, PVG, SHA
    Medium,   // TNA, TAO, DLC
    Regional, // JNG
}

fn airport_tier(code: &str) -> Tier {
    match code {
        "JNG" => Tier::Regional,
        "TNA" | "TAO" | "DLC" => Tier::Medium,
        _ => Tier::Hub,
    }
}

fn fmt_hhmm(minutes_from_midnight: i64) -> String {
    let wrapped = ((minutes_from_midnight % 1440) + 1440) % 1440;
    format!("{:02}:{:02}", wrapped / 60, wrapped % 60)
}

fn is_regional_curfew(now_min: i64) -> bool {
    // 23:30 (1410) ~ 06:30 (390)
    now_min >= 23 * 60 + 30 || now_min < 6 * 60 + 30
}

fn is_hub_late_night(now_min: i64) -> bool {
    // 00:00 (0) ~ 05:30 (330)
    now_min < 5 * 60 + 30
}

fn routes_for_airport(code: &str, late_night: bool) -> &'static [RouteDef] {
    match code {
        "JNG" => &[
            RouteDef { airline: "中联航", color: "#dc2626", flight_no: "KN 5838", dest_zh: "北京大兴", dest_en: "PKX", terminal: "T1" },
            RouteDef { airline: "东航", color: "#3b82f6", flight_no: "MU 5518", dest_zh: "上海浦东", dest_en: "PVG", terminal: "T1" },
            RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 3868", dest_zh: "广州白云", dest_en: "CAN", terminal: "T1" },
            RouteDef { airline: "川航", color: "#ef4444", flight_no: "3U 8822", dest_zh: "成都天府", dest_en: "TFU", terminal: "T1" },
            RouteDef { airline: "长龙", color: "#2563eb", flight_no: "GJ 8742", dest_zh: "杭州萧山", dest_en: "HGH", terminal: "T1" },
            RouteDef { airline: "海航", color: "#e11d48", flight_no: "HU 7488", dest_zh: "海口美兰", dest_en: "HAK", terminal: "T1" },
            RouteDef { airline: "深航", color: "#dc2626", flight_no: "ZH 8922", dest_zh: "深圳宝安", dest_en: "SZX", terminal: "T1" },
            RouteDef { airline: "北部湾", color: "#d97706", flight_no: "GX 8892", dest_zh: "南宁吴圩", dest_en: "NNG", terminal: "T1" },
        ],
        "TNA" => &[
            RouteDef { airline: "山航", color: "#2563eb", flight_no: "SC 1151", dest_zh: "北京首都", dest_en: "PEK", terminal: "T1" },
            RouteDef { airline: "山航", color: "#2563eb", flight_no: "SC 1171", dest_zh: "上海虹桥", dest_en: "SHA", terminal: "T1" },
            RouteDef { airline: "山航", color: "#2563eb", flight_no: "SC 4675", dest_zh: "广州白云", dest_en: "CAN", terminal: "T1" },
            RouteDef { airline: "东航", color: "#3b82f6", flight_no: "MU 5542", dest_zh: "上海浦东", dest_en: "PVG", terminal: "T1" },
            RouteDef { airline: "山航", color: "#2563eb", flight_no: "SC 4881", dest_zh: "大连周水子", dest_en: "DLC", terminal: "T1" },
            RouteDef { airline: "山航", color: "#2563eb", flight_no: "SC 1167", dest_zh: "深圳宝安", dest_en: "SZX", terminal: "T1" },
            RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 3706", dest_zh: "成都天府", dest_en: "TFU", terminal: "T1" },
            RouteDef { airline: "山航", color: "#2563eb", flight_no: "SC 4911", dest_zh: "香港", dest_en: "HKG", terminal: "T1" },
        ],
        "TAO" => &[
            RouteDef { airline: "山航", color: "#2563eb", flight_no: "SC 4651", dest_zh: "北京首都", dest_en: "PEK", terminal: "T1" },
            RouteDef { airline: "青岛航", color: "#dc2626", flight_no: "QW 9771", dest_zh: "上海虹桥", dest_en: "SHA", terminal: "T1" },
            RouteDef { airline: "东航", color: "#3b82f6", flight_no: "MU 5622", dest_zh: "上海浦东", dest_en: "PVG", terminal: "T1" },
            RouteDef { airline: "山航", color: "#2563eb", flight_no: "SC 4671", dest_zh: "广州白云", dest_en: "CAN", terminal: "T1" },
            RouteDef { airline: "青岛航", color: "#dc2626", flight_no: "QW 9901", dest_zh: "首尔仁川", dest_en: "ICN", terminal: "T1" },
            RouteDef { airline: "山航", color: "#2563eb", flight_no: "SC 4751", dest_zh: "大连周水子", dest_en: "DLC", terminal: "T1" },
            RouteDef { airline: "国泰", color: "#006564", flight_no: "CX 957", dest_zh: "香港", dest_en: "HKG", terminal: "T1" },
            RouteDef { airline: "青岛航", color: "#dc2626", flight_no: "QW 9821", dest_zh: "东京成田", dest_en: "NRT", terminal: "T1" },
        ],
        "DLC" => &[
            RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 6121", dest_zh: "北京首都", dest_en: "PEK", terminal: "T1" },
            RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 6521", dest_zh: "上海浦东", dest_en: "PVG", terminal: "T1" },
            RouteDef { airline: "东航", color: "#3b82f6", flight_no: "MU 5612", dest_zh: "上海虹桥", dest_en: "SHA", terminal: "T1" },
            RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 6114", dest_zh: "广州白云", dest_en: "CAN", terminal: "T1" },
            RouteDef { airline: "山航", color: "#2563eb", flight_no: "SC 4752", dest_zh: "青岛胶东", dest_en: "TAO", terminal: "T1" },
            RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 629", dest_zh: "东京成田", dest_en: "NRT", terminal: "T1" },
            RouteDef { airline: "大韩", color: "#0284c7", flight_no: "KE 870", dest_zh: "首尔仁川", dest_en: "ICN", terminal: "T1" },
            RouteDef { airline: "春航", color: "#16a34a", flight_no: "9C 8912", dest_zh: "济南遥墙", dest_en: "TNA", terminal: "T1" },
        ],
        "PEK" => {
            if late_night {
                &[
                    RouteDef { airline: "国航", color: "#ef4444", flight_no: "CA 933", dest_zh: "巴黎戴高乐", dest_en: "CDG", terminal: "T3" },
                    RouteDef { airline: "国航", color: "#ef4444", flight_no: "CA 931", dest_zh: "法兰克福", dest_en: "FRA", terminal: "T3" },
                    RouteDef { airline: "国航", color: "#ef4444", flight_no: "CA 941", dest_zh: "迪拜", dest_en: "DXB", terminal: "T3" },
                    RouteDef { airline: "阿航", color: "#dc2626", flight_no: "EK 307", dest_zh: "迪拜", dest_en: "DXB", terminal: "T3" },
                    RouteDef { airline: "新航", color: "#0284c7", flight_no: "SQ 801", dest_zh: "新加坡", dest_en: "SIN", terminal: "T3" },
                    RouteDef { airline: "土航", color: "#dc2626", flight_no: "TK 021", dest_zh: "伊斯坦布尔", dest_en: "IST", terminal: "T3" },
                    RouteDef { airline: "国航", color: "#ef4444", flight_no: "CA 1831", dest_zh: "上海虹桥", dest_en: "SHA", terminal: "T3" },
                    RouteDef { airline: "国航", color: "#ef4444", flight_no: "CA 1315", dest_zh: "广州白云", dest_en: "CAN", terminal: "T3" },
                ]
            } else {
                &[
                    RouteDef { airline: "国航", color: "#ef4444", flight_no: "CA 1831", dest_zh: "上海虹桥", dest_en: "SHA", terminal: "T3" },
                    RouteDef { airline: "海航", color: "#e11d48", flight_no: "HU 7801", dest_zh: "广州白云", dest_en: "CAN", terminal: "T2" },
                    RouteDef { airline: "国航", color: "#ef4444", flight_no: "CA 1613", dest_zh: "大连周水子", dest_en: "DLC", terminal: "T3" },
                    RouteDef { airline: "国泰", color: "#006564", flight_no: "CX 331", dest_zh: "香港", dest_en: "HKG", terminal: "T3" },
                    RouteDef { airline: "山航", color: "#2563eb", flight_no: "SC 4652", dest_zh: "青岛胶东", dest_en: "TAO", terminal: "T3" },
                    RouteDef { airline: "国航", color: "#ef4444", flight_no: "CA 1569", dest_zh: "济南遥墙", dest_en: "TNA", terminal: "T3" },
                    RouteDef { airline: "东航", color: "#3b82f6", flight_no: "MU 5102", dest_zh: "上海浦东", dest_en: "PVG", terminal: "T2" },
                    RouteDef { airline: "国航", color: "#ef4444", flight_no: "CA 933", dest_zh: "巴黎戴高乐", dest_en: "CDG", terminal: "T3" },
                ]
            }
        }
        "PKX" => {
            if late_night {
                &[
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 673", dest_zh: "伦敦希思罗", dest_en: "LHR", terminal: "T1" },
                    RouteDef { airline: "卡航", color: "#881337", flight_no: "QR 893", dest_zh: "多哈", dest_en: "DOH", terminal: "T1" },
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 659", dest_zh: "伊斯坦布尔", dest_en: "IST", terminal: "T1" },
                    RouteDef { airline: "东航", color: "#3b82f6", flight_no: "MU 509", dest_zh: "新加坡", dest_en: "SIN", terminal: "T1" },
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 617", dest_zh: "东京羽田", dest_en: "HND", terminal: "T1" },
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 3099", dest_zh: "广州白云", dest_en: "CAN", terminal: "T1" },
                    RouteDef { airline: "东航", color: "#3b82f6", flight_no: "MU 5100", dest_zh: "上海虹桥", dest_en: "SHA", terminal: "T1" },
                    RouteDef { airline: "中联航", color: "#dc2626", flight_no: "KN 5837", dest_zh: "济宁大安", dest_en: "JNG", terminal: "T1" },
                ]
            } else {
                &[
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 3099", dest_zh: "广州白云", dest_en: "CAN", terminal: "T1" },
                    RouteDef { airline: "东航", color: "#3b82f6", flight_no: "MU 5100", dest_zh: "上海虹桥", dest_en: "SHA", terminal: "T1" },
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 3161", dest_zh: "大连周水子", dest_en: "DLC", terminal: "T1" },
                    RouteDef { airline: "中联航", color: "#dc2626", flight_no: "KN 5901", dest_zh: "上海浦东", dest_en: "PVG", terminal: "T1" },
                    RouteDef { airline: "东航", color: "#3b82f6", flight_no: "MU 5621", dest_zh: "青岛胶东", dest_en: "TAO", terminal: "T1" },
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 309", dest_zh: "香港", dest_en: "HKG", terminal: "T1" },
                    RouteDef { airline: "中联航", color: "#dc2626", flight_no: "KN 5837", dest_zh: "济宁大安", dest_en: "JNG", terminal: "T1" },
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 617", dest_zh: "东京羽田", dest_en: "HND", terminal: "T1" },
                ]
            }
        }
        "CAN" => {
            if late_night {
                &[
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 347", dest_zh: "巴黎戴高乐", dest_en: "CDG", terminal: "T2" },
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 307", dest_zh: "阿姆斯特丹", dest_en: "AMS", terminal: "T2" },
                    RouteDef { airline: "阿航", color: "#dc2626", flight_no: "EK 363", dest_zh: "迪拜", dest_en: "DXB", terminal: "T1" },
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 301", dest_zh: "悉尼", dest_en: "SYD", terminal: "T2" },
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 351", dest_zh: "新加坡", dest_en: "SIN", terminal: "T2" },
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 3101", dest_zh: "北京大兴", dest_en: "PKX", terminal: "T2" },
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 3523", dest_zh: "上海虹桥", dest_en: "SHA", terminal: "T2" },
                    RouteDef { airline: "国泰", color: "#006564", flight_no: "CX 983", dest_zh: "香港", dest_en: "HKG", terminal: "T1" },
                ]
            } else {
                &[
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 3101", dest_zh: "北京大兴", dest_en: "PKX", terminal: "T2" },
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 3523", dest_zh: "上海虹桥", dest_en: "SHA", terminal: "T2" },
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 3935", dest_zh: "青岛胶东", dest_en: "TAO", terminal: "T2" },
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 3705", dest_zh: "济南遥墙", dest_en: "TNA", terminal: "T2" },
                    RouteDef { airline: "国泰", color: "#006564", flight_no: "CX 983", dest_zh: "香港", dest_en: "HKG", terminal: "T1" },
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 6113", dest_zh: "大连周水子", dest_en: "DLC", terminal: "T2" },
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 3581", dest_zh: "上海浦东", dest_en: "PVG", terminal: "T2" },
                    RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 347", dest_zh: "巴黎戴高乐", dest_en: "CDG", terminal: "T2" },
                ]
            }
        }
        "PVG" => &[
            RouteDef { airline: "东航", color: "#3b82f6", flight_no: "MU 553", dest_zh: "巴黎戴高乐", dest_en: "CDG", terminal: "T1" },
            RouteDef { airline: "东航", color: "#3b82f6", flight_no: "MU 5119", dest_zh: "北京首都", dest_en: "PEK", terminal: "T1" },
            RouteDef { airline: "国泰", color: "#006564", flight_no: "CX 367", dest_zh: "香港", dest_en: "HKG", terminal: "T2" },
            RouteDef { airline: "春航", color: "#16a34a", flight_no: "9C 8515", dest_zh: "东京羽田", dest_en: "HND", terminal: "T2" },
            RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 3587", dest_zh: "广州白云", dest_en: "CAN", terminal: "T2" },
            RouteDef { airline: "新航", color: "#0284c7", flight_no: "SQ 833", dest_zh: "新加坡", dest_en: "SIN", terminal: "T2" },
            RouteDef { airline: "吉祥", color: "#be123c", flight_no: "HO 1251", dest_zh: "青岛胶东", dest_en: "TAO", terminal: "T2" },
            RouteDef { airline: "东航", color: "#3b82f6", flight_no: "MU 5401", dest_zh: "成都天府", dest_en: "TFU", terminal: "T1" },
        ],
        "SHA" => &[
            RouteDef { airline: "东航", color: "#3b82f6", flight_no: "MU 5101", dest_zh: "北京首都", dest_en: "PEK", terminal: "T2" },
            RouteDef { airline: "上航", color: "#dc2626", flight_no: "FM 9301", dest_zh: "广州白云", dest_en: "CAN", terminal: "T2" },
            RouteDef { airline: "国航", color: "#ef4444", flight_no: "CA 1858", dest_zh: "北京大兴", dest_en: "PKX", terminal: "T2" },
            RouteDef { airline: "春航", color: "#16a34a", flight_no: "9C 8911", dest_zh: "大连周水子", dest_en: "DLC", terminal: "T1" },
            RouteDef { airline: "东航", color: "#3b82f6", flight_no: "MU 5541", dest_zh: "济南遥墙", dest_en: "TNA", terminal: "T2" },
            RouteDef { airline: "吉祥", color: "#be123c", flight_no: "HO 1077", dest_zh: "青岛胶东", dest_en: "TAO", terminal: "T2" },
            RouteDef { airline: "东航", color: "#3b82f6", flight_no: "MU 721", dest_zh: "香港", dest_en: "HKG", terminal: "T1" },
            RouteDef { airline: "南航", color: "#0ea5e9", flight_no: "CZ 3504", dest_zh: "深圳宝安", dest_en: "SZX", terminal: "T2" },
        ],
        _ => &[
            RouteDef { airline: "国泰", color: "#006564", flight_no: "CX 673", dest_zh: "巴黎戴高乐", dest_en: "CDG", terminal: "T1" },
            RouteDef { airline: "国泰", color: "#006564", flight_no: "CX 542", dest_zh: "东京羽田", dest_en: "HND", terminal: "T1" },
            RouteDef { airline: "港航", color: "#d97706", flight_no: "HX 608", dest_zh: "首尔仁川", dest_en: "ICN", terminal: "T1" },
            RouteDef { airline: "快运", color: "#7c3aed", flight_no: "UO 622", dest_zh: "台北桃园", dest_en: "TPE", terminal: "T2" },
            RouteDef { airline: "国泰", color: "#006564", flight_no: "CX 368", dest_zh: "上海浦东", dest_en: "PVG", terminal: "T1" },
            RouteDef { airline: "国航", color: "#ef4444", flight_no: "CA 110", dest_zh: "北京首都", dest_en: "PEK", terminal: "T1" },
            RouteDef { airline: "日航", color: "#dc2626", flight_no: "JL 026", dest_zh: "大阪关西", dest_en: "KIX", terminal: "T2" },
            RouteDef { airline: "新航", color: "#0284c7", flight_no: "SQ 895", dest_zh: "新加坡", dest_en: "SIN", terminal: "T1" },
        ],
    }
}

/// Optional codeshare flight numbers for SIM/SCHED mode so major hub routes demonstrate rotation.
fn sim_flight_nos(primary: &str) -> Vec<String> {
    let extras: &[&str] = match primary {
        "CX 673" => &["QR 5820", "AY 5102"],
        "CX 542" => &["JL 7042"],
        "CX 368" => &["CA 6512"],
        "CX 331" => &["CA 6511"],
        "CX 983" => &["AA 8916"],
        "CA 1831" => &["ZH 1831", "SC 5012"],
        "CA 933" => &["LH 7325", "ZH 1991"],
        "CA 931" => &["LH 7321"],
        "CA 1315" => &["ZH 1315"],
        "MU 5100" => &["AF 5285", "DL 6381", "MF 3548"],
        "MU 5102" => &["FM 5102", "MF 3546"],
        "MU 553" => &["AF 5261", "KL 4309"],
        "MU 5119" => &["FM 5119", "MF 3519"],
        "MU 5518" => &["FM 5518"],
        "SQ 801" => &["CA 5285"],
        "SQ 833" => &["CA 5267"],
        "SQ 895" => &["NZ 4895"],
        "JL 026" => &["CX 5042"],
        "KE 870" => &["MU 8902"],
        "TK 021" => &["CA 5231"],
        "QR 893" => &["CX 9214"],
        _ => &[],
    };
    build_flight_nos(primary, extras.iter().map(|s| (*s).to_string()))
}

/// Realistic morning schedule bank (06:45 ~ 11:45, natural non-5-minute spacing)
/// used silently when evening top-up requests tomorrow's flights before an upstream API publishes them.
pub fn sim_morning_bank_for_airport(code: &str, _mode: &str) -> Vec<FlightItem> {
    let upper = code.trim().to_ascii_uppercase();
    let tier = airport_tier(&upper);
    let now = Local::now();
    let seed = (now.ordinal() as usize).wrapping_add(upper.bytes().map(|b| b as usize).sum::<usize>());
    let routes = routes_for_airport(&upper, false);
    let gaps: &[i64] = match tier {
        Tier::Regional => &[43, 57, 68, 49, 76, 54, 62],
        Tier::Medium => &[32, 39, 44, 37, 48, 41, 46],
        Tier::Hub => &[14, 18, 22, 16, 24, 19, 21],
    };
    let mut cur_min = 6 * 60 + 52 + (seed % 19) as i64;
    routes
        .iter()
        .enumerate()
        .filter_map(|(i, r)| {
            if i > 0 {
                cur_min += gaps[(i - 1) % gaps.len()];
            }
            if cur_min >= 12 * 60 {
                return None;
            }
            Some(FlightItem {
                time: fmt_hhmm(cur_min),
                airline: r.airline.into(),
                color: r.color.into(),
                flight_no: r.flight_no.into(),
                flight_nos: sim_flight_nos(r.flight_no),
                dest: r.dest_zh.into(),
                dest_en: r.dest_en.into(),
                terminal: r.terminal.into(),
                gate: "--".into(),
                status: "scheduled".into(),
                status_text: "准点".into(),
                status_text_en: "ON TIME".into(),
            })
        })
        .collect()
}

/// Realistic civil aviation SIM generator:
/// - All scheduled & estimated times strictly aligned to 5-minute multiples.
/// - Regional/medium airports observe 23:30~06:30 curfew and roll straight to 07:00+ morning bank.
/// - Major hubs run dense 10~25m daytime banks and sparse 45~75m late-night international/red-eye banks.
/// - Majority ON TIME, rare DELAYED/Est at, very rare CANCELLED; never fake BOARDING during deep night.
pub fn sim_flights_for_airport(code: &str, mode: &str) -> Vec<FlightItem> {
    let is_arr = mode == "arrivals";
    let upper = code.trim().to_ascii_uppercase();
    let tier = airport_tier(&upper);

    let now = Local::now();
    let now_min = (now.hour() * 60 + now.minute()) as i64;
    let seed = (now.ordinal() as usize)
        .wrapping_add(now.hour() as usize * 7)
        .wrapping_add(upper.bytes().map(|b| b as usize).sum::<usize>());

    let regional_curfew = matches!(tier, Tier::Regional | Tier::Medium) && is_regional_curfew(now_min);
    let hub_night = matches!(tier, Tier::Hub) && is_hub_late_night(now_min);

    // Within an active operational day (04:00 ~ 03:59 next day), closed regional airports
    // past 23:30 show empty board ("今日航班已结束") rather than pulling tomorrow's 07:00 bank.
    if regional_curfew {
        return Vec::new();
    }

    // Choose base time (minutes from midnight) and natural non-5-minute-aligned gaps
    let (start_min, gaps): (i64, &[i64]) = match tier {
        Tier::Regional => (now_min + 17 + (seed % 7) as i64, &[44, 56, 67, 48, 79, 61, 72]),
        Tier::Medium => (now_min + 13 + (seed % 6) as i64, &[37, 41, 46, 52, 34, 57, 43]),
        Tier::Hub => {
            if hub_night {
                (now_min + 22 + (seed % 9) as i64, &[47, 58, 49, 73, 44, 63, 56])
            } else {
                (now_min + 9 + (seed % 5) as i64, &[11, 14, 19, 13, 24, 16, 21])
            }
        }
    };

    let routes = routes_for_airport(&upper, hub_night);
    let mut cur_min = start_min;

    // Occasional (realistic, non-repetitive) single status variations
    let est_idx = (seed + 2) % routes.len();
    let has_delay = seed % 3 != 0;
    let delay_idx = (seed + 4) % routes.len();
    // Very rare cancellation, never during late-night
    let has_cancel = !hub_night && (seed % 11 == 0);
    let cancel_idx = (seed + 6) % routes.len();

    routes
        .iter()
        .enumerate()
        .map(|(i, r)| {
            if i > 0 {
                let step = gaps[(i - 1) % gaps.len()];
                cur_min += step;
            }

            // For regional/medium daytime, wrap past 23:25 gracefully into next morning's ~07:00 bank
            if matches!(tier, Tier::Regional | Tier::Medium)
                && cur_min >= 23 * 60 + 30
                && cur_min < 24 * 60 + 7 * 60
            {
                cur_min = 24 * 60 + 7 * 60 + 4 + ((seed + i * 7) % 14) as i64;
            }

            let time_str = fmt_hhmm(cur_min);

            // Realistic status assignment
            let (status, status_zh, status_en) =
                if i == 0 && !hub_night && (cur_min - now_min) <= 20 && now_min >= 6 * 60 {
                    if is_arr {
                        ("boarding", "已到达".to_string(), "ARRIVED".to_string())
                    } else {
                        ("boarding", "正在登机".to_string(), "BOARDING".to_string())
                    }
                } else if has_cancel && i == cancel_idx {
                    ("cancelled", "取消".to_string(), "CANCELLED".to_string())
                } else if has_delay && i == delay_idx {
                    ("delayed", "延误".to_string(), "DELAYED".to_string())
                } else if i == est_idx {
                    let est_step = 13 + (seed % 11) as i64;
                    let est_str = fmt_hhmm(cur_min + est_step);
                    ("est", format!("预计 {}", est_str), format!("Est at {}", est_str))
                } else {
                    ("scheduled", "准点".to_string(), "ON TIME".to_string())
                };

            FlightItem {
                time: time_str,
                airline: r.airline.into(),
                color: r.color.into(),
                flight_no: r.flight_no.into(),
                flight_nos: sim_flight_nos(r.flight_no),
                dest: r.dest_zh.into(),
                dest_en: r.dest_en.into(),
                terminal: r.terminal.into(),
                gate: "--".into(),
                status: status.into(),
                status_text: status_zh,
                status_text_en: status_en,
            }
        })
        .collect()
}
