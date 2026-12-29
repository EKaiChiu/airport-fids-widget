/// Comprehensive Chinese & English airport lookup:
///   Layer 1: curated high-priority domestic/international override table
///   Layer 2: zero-copy `include_str!("airports_global.tsv")` (5,340 commercial airports, binary search)
///   Layer 3: raw API fallback or IATA code

use std::sync::OnceLock;

const GLOBAL_AIRPORTS_TSV: &str = include_str!("airports_global.tsv");

static GLOBAL_AIRPORTS_IDX: OnceLock<Vec<(&'static str, &'static str, &'static str)>> =
    OnceLock::new();

fn global_airports_table() -> &'static [(&'static str, &'static str, &'static str)] {
    GLOBAL_AIRPORTS_IDX
        .get_or_init(|| {
            GLOBAL_AIRPORTS_TSV
                .lines()
                .filter_map(|line| {
                    let mut parts = line.splitn(3, '\t');
                    let code = parts.next()?.trim();
                    let zh = parts.next()?.trim();
                    let en = parts.next()?.trim();
                    if code.len() == 3 {
                        Some((code, zh, en))
                    } else {
                        None
                    }
                })
                .collect()
        })
        .as_slice()
}

/// Zero-allocation binary search in the embedded global TSV (`(zh, en)` slices).
pub fn lookup_global_tsv(code: &str) -> Option<(&'static str, &'static str)> {
    let upper = code.trim().to_ascii_uppercase();
    if upper.len() != 3 || !upper.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let table = global_airports_table();
    let idx = table.binary_search_by_key(&upper.as_str(), |(k, _, _)| *k).ok()?;
    let (_, zh, en) = table[idx];
    Some((zh, en))
}

/// Lookup `(name_zh, name_en)` across Layer 1 curated table and Layer 2 global TSV
/// for the Settings Airport Manager auto-complete IPC.
pub fn lookup_airport_pair(code: &str) -> Option<(String, String)> {
    let upper = code.trim().to_ascii_uppercase();
    if upper.len() != 3 || !upper.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let l1_zh = iata_to_zh(&upper);
    let l1_en = iata_to_en(&upper);
    let l2 = lookup_global_tsv(&upper);

    let zh = l1_zh
        .filter(|s| !s.is_empty())
        .or_else(|| l2.map(|(z, _)| z).filter(|s| !s.is_empty()));
    let en = l1_en
        .filter(|s| !s.is_empty())
        .or_else(|| l2.map(|(_, e)| e).filter(|s| !s.is_empty()));

    match (zh, en) {
        (Some(z), Some(e)) => Some((z.to_string(), e.to_string())),
        (None, Some(e)) => Some((e.to_string(), e.to_string())),
        (Some(z), None) => Some((z.to_string(), upper)),
        (None, None) => None,
    }
}

/// Multi-airport IATA city codes so entering e.g. `SHA` returns both `SHA` and `PVG`.
fn city_code_airports(code: &str) -> &'static [&'static str] {
    match code {
        "SHA" => &["SHA", "PVG"],
        "BJS" | "PEK" => &["PEK", "PKX"],
        "CTU" => &["CTU", "TFU"],
        "TYO" => &["NRT", "HND"],
        "OSA" => &["KIX", "ITM"],
        "SEL" => &["ICN", "GMP"],
        "TPE" => &["TPE", "TSA"],
        "BKK" => &["BKK", "DMK"],
        "LON" => &["LHR", "LGW", "STN", "LTN", "LCY"],
        "PAR" => &["CDG", "ORY"],
        "NYC" => &["JFK", "EWR", "LGA"],
        "CHI" => &["ORD", "MDW"],
        "WAS" => &["IAD", "DCA", "BWI"],
        "MOW" => &["SVO", "DME", "VKO"],
        "IST" => &["IST", "SAW"],
        "MIL" => &["MXP", "LIN"],
        "ROM" => &["FCO", "CIA"],
        _ => &[],
    }
}

/// Strict code-only search:
/// - 3 ASCII letters: exact IATA airport code + IATA city code group (e.g. `SHA` -> `SHA`, `PVG`).
/// - 4 ASCII letters: exact ICAO airport code (e.g. `ZGSZ` -> `SZX`).
pub fn search_by_code(query: &str) -> Vec<(String, Option<String>, String, String)> {
    let clean = query.trim().to_ascii_uppercase();
    if !clean.chars().all(|c| c.is_ascii_alphabetic()) {
        return Vec::new();
    }

    let mut codes: Vec<&'static str> = Vec::new();
    let mut owned_single: Option<String> = None;

    if clean.len() == 3 {
        let group = city_code_airports(&clean);
        if !group.is_empty() {
            codes.extend_from_slice(group);
        } else {
            owned_single = Some(clean);
        }
    } else if clean.len() == 4 {
        if let Some(iata) = crate::providers::skylink::icao_to_iata_opt(&clean) {
            codes.push(iata);
        }
    } else {
        return Vec::new();
    }

    let mut out = Vec::new();
    let iter: Vec<String> = if let Some(s) = owned_single {
        vec![s]
    } else {
        codes.into_iter().map(|s| s.to_string()).collect()
    };

    for iata in iter {
        if let Some((zh, en)) = lookup_airport_pair(&iata) {
            let icao = crate::providers::skylink::iata_to_icao_opt(&iata).map(|s| s.to_string());
            out.push((iata, icao, zh, en));
        }
    }
    out
}

pub fn iata_to_zh(code: &str) -> Option<&'static str> {
    match code.trim().to_ascii_uppercase().as_str() {
        // === 直辖市 & 华北 ===
        "PEK" => Some("北京首都"),
        "PKX" => Some("北京大兴"),
        "TSN" => Some("天津滨海"),
        "SJW" => Some("石家庄"),
        "HDG" => Some("邯郸"),
        "TVS" => Some("唐山"),
        "SHP" => Some("秦皇岛"),
        "BPE" => Some("秦皇岛"),
        "ZQZ" => Some("张家口"),
        "CDE" => Some("承德"),
        "XNT" => Some("邢台"),
        "TYN" => Some("太原"),
        "DAT" => Some("大同"),
        "CIH" => Some("长治"),
        "YCU" => Some("运城"),
        "LLV" => Some("吕梁"),
        "WUT" => Some("五台山"),
        "LFQ" => Some("临汾"),
        "SQZ" => Some("忻州"),
        "HET" => Some("呼和浩特"),
        "BAV" => Some("包头"),
        "DSN" => Some("鄂尔多斯"),
        "CIF" => Some("赤峰"),
        "TGO" => Some("通辽"),
        "HLD" => Some("海拉尔"),
        "NZH" => Some("满洲里"),
        "HLH" => Some("乌兰浩特"),
        "XIL" => Some("锡林浩特"),
        "WUA" => Some("乌海"),
        "RLK" => Some("巴彦淖尔"),
        "ERL" => Some("二连浩特"),
        "YIE" => Some("阿尔山"),
        "NZL" => Some("扎兰屯"),
        "UCB" => Some("乌兰察布"),
        "HTN" => Some("和田"),

        // === 山东及华东 ===
        "PVG" => Some("上海浦东"),
        "SHA" => Some("上海虹桥"),
        "TNA" => Some("济南遥墙"),
        "TAO" => Some("青岛胶东"),
        "YNT" => Some("烟台"),
        "WEH" => Some("威海"),
        "WEF" => Some("潍坊"),
        "JNG" => Some("济宁大安"),
        "LYI" => Some("临沂"),
        "RIZ" => Some("日照"),
        "DOY" => Some("东营"),
        "HZA" => Some("菏泽"),
        "NKG" => Some("南京禄口"),
        "WUX" => Some("无锡"),
        "CZX" => Some("常州"),
        "XUZ" => Some("徐州"),
        "NTG" => Some("南通"),
        "YTY" => Some("扬州"),
        "YNZ" => Some("盐城"),
        "LYG" => Some("连云港"),
        "HIA" => Some("淮安"),
        "HGH" => Some("杭州萧山"),
        "NGB" => Some("宁波"),
        "WNZ" => Some("温州"),
        "YIW" => Some("义乌"),
        "JUZ" => Some("衢州"),
        "HYN" => Some("台州"),
        "HSN" => Some("舟山"),
        "HFE" => Some("合肥新桥"),
        "TXN" => Some("黄山"),
        "FUG" => Some("阜阳"),
        "AQG" => Some("安庆"),
        "JUH" => Some("池州"),
        "WHU" => Some("芜湖"),
        "FOC" => Some("福州长乐"),
        "XMN" => Some("厦门高崎"),
        "JJN" => Some("泉州"),
        "WUS" => Some("武夷山"),
        "SQJ" => Some("三明"),
        "LCX" => Some("连城"),
        "KHN" => Some("南昌"),
        "KOW" => Some("赣州"),
        "JDZ" => Some("景德镇"),
        "JGS" => Some("井冈山"),
        "JIU" => Some("九江"),
        "YIC" => Some("宜春"),
        "SQD" => Some("上饶"),

        // === 东北 ===
        "SHE" => Some("沈阳"),
        "DLC" => Some("大连周水子"),
        "DDG" => Some("丹东"),
        "JNZ" => Some("锦州"),
        "CHG" => Some("朝阳"),
        "AOG" => Some("鞍山"),
        "CGQ" => Some("长春"),
        "YNJ" => Some("延吉"),
        "NBS" => Some("长白山"),
        "TNH" => Some("通化"),
        "YSQ" => Some("松原"),
        "DBC" => Some("白城"),
        "HRB" => Some("哈尔滨"),
        "MDG" => Some("牡丹江"),
        "NDG" => Some("齐齐哈尔"),
        "JMU" => Some("佳木斯"),
        "DQD" => Some("大庆"),
        "JXA" => Some("鸡西"),
        "HEK" => Some("黑河"),
        "LDS" => Some("伊春"),
        "OHE" => Some("漠河"),
        "FYJ" => Some("抚远"),
        "HSF" => Some("绥芬河"),

        // === 华中 & 华南 ===
        "CGO" => Some("郑州"),
        "LYA" => Some("洛阳"),
        "NNY" => Some("南阳"),
        "XAI" => Some("信阳"),
        "AYN" => Some("安阳"),
        "WUH" => Some("武汉"),
        "YIH" => Some("宜昌"),
        "XFN" => Some("襄阳"),
        "ENH" => Some("恩施"),
        "SHS" => Some("荆州"),
        "WDS" => Some("十堰"),
        "EHU" => Some("鄂州"),
        "CSX" => Some("长沙"),
        "DYG" => Some("张家界"),
        "CGD" => Some("常德"),
        "HNY" => Some("衡阳"),
        "HJJ" => Some("怀化"),
        "LLF" => Some("永州"),
        "HCZ" => Some("郴州"),
        "WGN" => Some("邵阳"),
        "CAN" => Some("广州白云"),
        "SZX" => Some("深圳宝安"),
        "ZUH" => Some("珠海"),
        "SWA" => Some("揭阳"),
        "ZHA" => Some("湛江"),
        "MXZ" => Some("梅州"),
        "FUO" => Some("佛山"),
        "HUZ" => Some("惠州"),
        "NNG" => Some("南宁"),
        "KWL" => Some("桂林"),
        "LZH" => Some("柳州"),
        "BHY" => Some("北海"),
        "AEB" => Some("百色"),
        "WUZ" => Some("梧州"),
        "HCJ" => Some("河池"),
        "YLX" => Some("玉林"),
        "HAK" => Some("海口"),
        "SYX" => Some("三亚"),
        "BAR" => Some("博鳌"),

        // === 西南 ===
        "CTU" => Some("成都双流"),
        "TFU" => Some("成都天府"),
        "CKG" => Some("重庆"),
        "WXN" => Some("万州"),
        "JIQ" => Some("黔江"),
        "MIG" => Some("绵阳"),
        "LZO" => Some("泸州"),
        "YBP" => Some("宜宾"),
        "NAO" => Some("南充"),
        "DAX" => Some("达州"),
        "GYS" => Some("广元"),
        "XIC" => Some("西昌"),
        "PZI" => Some("攀枝花"),
        "JZH" => Some("九寨沟"),
        "KGT" => Some("康定"),
        "DCY" => Some("稻城亚丁"),
        "BZX" => Some("巴中"),
        "KWE" => Some("贵阳"),
        "ZYI" => Some("遵义"),
        "WMT" => Some("茅台"),
        "TEN" => Some("铜仁"),
        "ACX" => Some("兴义"),
        "BFJ" => Some("毕节"),
        "AVA" => Some("安顺"),
        "HZH" => Some("黎平"),
        "KJH" => Some("凯里"),
        "KMG" => Some("昆明"),
        "LJG" => Some("丽江"),
        "DLU" => Some("大理"),
        "JHG" => Some("西双版纳"),
        "DIG" => Some("香格里拉"),
        "LUM" => Some("芒市"),
        "TCZ" => Some("腾冲"),
        "BSD" => Some("保山"),
        "ZAT" => Some("昭通"),
        "SYM" => Some("普洱"),
        "LNJ" => Some("临沧"),
        "WNH" => Some("文山"),
        "LXA" => Some("拉萨"),
        "LZY" => Some("林芝"),
        "BPX" => Some("昌都"),
        "RKZ" => Some("日喀则"),
        "NGQ" => Some("阿里"),

        // === 西北 ===
        "XIY" => Some("西安"),
        "UYN" => Some("榆林"),
        "ENY" => Some("延安"),
        "HZG" => Some("汉中"),
        "AKA" => Some("安康"),
        "LHW" => Some("兰州"),
        "DNH" => Some("敦煌"),
        "JGN" => Some("嘉峪关"),
        "THQ" => Some("天水"),
        "IQN" => Some("庆阳"),
        "JIC" => Some("金昌"),
        "YZY" => Some("张掖"),
        "LNL" => Some("陇南"),
        "INC" => Some("银川"),
        "ZHY" => Some("中卫"),
        "GYU" => Some("固原"),
        "XNN" => Some("西宁"),
        "GOQ" => Some("格尔木"),
        "YUS" => Some("玉树"),
        "HXD" => Some("德令哈"),
        "HBQ" => Some("祁连"),
        "HTT" => Some("花土沟"),
        "URC" => Some("乌鲁木齐"),
        "KHG" => Some("喀什"),
        "KRL" => Some("库尔勒"),
        "AKU" => Some("阿克苏"),
        "YIN" => Some("伊宁"),
        "AAT" => Some("阿勒泰"),
        "KRY" => Some("克拉玛依"),
        "HMI" => Some("哈密"),
        "TCG" => Some("塔城"),
        "KCA" => Some("库车"),
        "BPL" => Some("博乐"),
        "KJI" => Some("喀纳斯"),
        "RQA" => Some("若羌"),
        "SHF" => Some("石河子"),
        "TLQ" => Some("吐鲁番"),

        // === 港澳台 ===
        "HKG" => Some("香港"),
        "MFM" => Some("澳门"),
        "TPE" => Some("台北桃园"),
        "TSA" => Some("台北松山"),
        "KHH" => Some("高雄"),
        "RMQ" => Some("台中"),
        "KNH" => Some("金门"),

        // === 国际常用 ===
        "NRT" => Some("东京成田"),
        "HND" => Some("东京羽田"),
        "KIX" => Some("大阪关西"),
        "NGO" => Some("名古屋"),
        "FUK" => Some("福冈"),
        "CTS" => Some("札幌"),
        "OKA" => Some("冲绳"),
        "ICN" => Some("首尔仁川"),
        "GMP" => Some("首尔金浦"),
        "PUS" => Some("釜山"),
        "CJU" => Some("济州"),
        "SIN" => Some("新加坡"),
        "KUL" => Some("吉隆坡"),
        "PEN" => Some("槟城"),
        "BKK" => Some("曼谷素万"),
        "DMK" => Some("曼谷廊曼"),
        "HKT" => Some("普吉"),
        "CNX" => Some("清迈"),
        "MNL" => Some("马尼拉"),
        "CEB" => Some("宿务"),
        "SGN" => Some("胡志明市"),
        "HAN" => Some("河内"),
        "DAD" => Some("岘港"),
        "PNH" => Some("金边"),
        "KTI" => Some("金边"),
        "PQC" => Some("富国岛"),
        "SAI" => Some("暹粒"),
        "RGN" => Some("仰光"),
        "VTE" => Some("万象"),
        "CGK" => Some("雅加达"),
        "DPS" => Some("巴厘岛"),
        "DEL" => Some("新德里"),
        "BOM" => Some("孟买"),
        "BLR" => Some("班加罗尔"),
        "CMB" => Some("科伦坡"),
        "MLE" => Some("马累"),
        "DXB" => Some("迪拜"),
        "AUH" => Some("阿布扎比"),
        "DOH" => Some("多哈"),
        "IST" => Some("伊斯坦布尔"),
        "SVO" => Some("莫斯科"),
        "VVO" => Some("海参崴"),
        "ALA" => Some("阿拉木图"),
        "TAS" => Some("塔什干"),
        "UBN" => Some("乌兰巴托"),
        "LHR" => Some("伦敦希思罗"),
        "LGW" => Some("伦敦盖特"),
        "MAN" => Some("曼彻斯特"),
        "DUB" => Some("都柏林"),
        "CDG" => Some("巴黎戴高乐"),
        "AMS" => Some("阿姆斯特丹"),
        "BRU" => Some("布鲁塞尔"),
        "FRA" => Some("法兰克福"),
        "MUC" => Some("慕尼黑"),
        "ZRH" => Some("苏黎世"),
        "GVA" => Some("日内瓦"),
        "VIE" => Some("维也纳"),
        "FCO" => Some("罗马"),
        "MXP" => Some("米兰"),
        "MAD" => Some("马德里"),
        "BCN" => Some("巴塞罗那"),
        "BEG" => Some("贝尔格莱德"),
        "SYD" => Some("悉尼"),
        "MEL" => Some("墨尔本"),
        "BNE" => Some("布里斯班"),
        "PER" => Some("珀斯"),
        "AKL" => Some("奥克兰"),
        "NAN" => Some("楠迪"),
        "LAX" => Some("洛杉矶"),
        "SFO" => Some("旧金山"),
        "JFK" => Some("纽约肯尼迪"),
        "ORD" => Some("芝加哥"),
        "SEA" => Some("西雅图"),
        "BOS" => Some("波士顿"),
        "YVR" => Some("温哥华"),
        "YYZ" => Some("多伦多"),
        "CAI" => Some("开罗"),
        "JNB" => Some("约翰内斯堡"),
        "ADD" => Some("亚的斯亚贝巴"),
        "IKA" => Some("德黑兰"),
        _ => None,
    }
}

fn match_city_en_normalized(key: &str) -> Option<&'static str> {
    match key {
        "beijing" | "beijingcapital" => Some("北京首都"),
        "beijingdaxing" | "daxing" => Some("北京大兴"),
        "shanghai" | "shanghaipudong" | "pudong" => Some("上海浦东"),
        "shanghaihongqiao" | "hongqiao" => Some("上海虹桥"),
        "tianjin" => Some("天津滨海"),
        "shijiazhuang" => Some("石家庄"),
        "handan" => Some("邯郸"),
        "tangshan" => Some("唐山"),
        "qinhuangdao" => Some("秦皇岛"),
        "zhangjiakou" => Some("张家口"),
        "chengde" => Some("承德"),
        "xingtai" => Some("邢台"),
        "taiyuan" => Some("太原"),
        "datong" => Some("大同"),
        "changzhi" => Some("长治"),
        "yuncheng" => Some("运城"),
        "lvliang" | "luliang" => Some("吕梁"),
        "wutaishan" => Some("五台山"),
        "linfen" => Some("临汾"),
        "xinzhou" => Some("忻州"),
        "hohhot" | "huhehaote" => Some("呼和浩特"),
        "baotou" => Some("包头"),
        "ordos" | "eerduosi" => Some("鄂尔多斯"),
        "chifeng" => Some("赤峰"),
        "tongliao" => Some("通辽"),
        "hailar" | "hulunbuir" => Some("海拉尔"),
        "manzhouli" => Some("满洲里"),
        "ulanhot" => Some("乌兰浩特"),
        "xilinhot" => Some("锡林浩特"),
        "wuhai" => Some("乌海"),
        "bayannur" => Some("巴彦淖尔"),
        "erenhot" => Some("二连浩特"),
        "arxan" => Some("阿尔山"),
        "jinan" => Some("济南遥墙"),
        "qingdao" => Some("青岛胶东"),
        "yantai" => Some("烟台"),
        "weihai" => Some("威海"),
        "weifang" => Some("潍坊"),
        "jining" => Some("济宁大安"),
        "linyi" => Some("临沂"),
        "rizhao" => Some("日照"),
        "dongying" => Some("东营"),
        "heze" => Some("菏泽"),
        "nanjing" => Some("南京禄口"),
        "wuxi" => Some("无锡"),
        "changzhou" => Some("常州"),
        "xuzhou" => Some("徐州"),
        "nantong" => Some("南通"),
        "yangzhou" => Some("扬州"),
        "yancheng" => Some("盐城"),
        "lianyungang" => Some("连云港"),
        "huaian" => Some("淮安"),
        "hangzhou" => Some("杭州萧山"),
        "ningbo" => Some("宁波"),
        "wenzhou" => Some("温州"),
        "yiwu" => Some("义乌"),
        "quzhou" => Some("衢州"),
        "taizhou" => Some("台州"),
        "zhoushan" => Some("舟山"),
        "hefei" => Some("合肥新桥"),
        "huangshan" => Some("黄山"),
        "fuyang" => Some("阜阳"),
        "anqing" => Some("安庆"),
        "chizhou" => Some("池州"),
        "wuhu" => Some("芜湖"),
        "fuzhou" => Some("福州长乐"),
        "xiamen" => Some("厦门高崎"),
        "quanzhou" | "jinjiang" => Some("泉州"),
        "wuyishan" => Some("武夷山"),
        "sanming" => Some("三明"),
        "nanchang" => Some("南昌"),
        "ganzhou" => Some("赣州"),
        "jingdezhen" => Some("景德镇"),
        "jinggangshan" => Some("井冈山"),
        "jiujiang" => Some("九江"),
        "yichun" => Some("宜春"),
        "shangrao" => Some("上饶"),
        "shenyang" => Some("沈阳"),
        "dalian" => Some("大连周水子"),
        "dandong" => Some("丹东"),
        "jinzhou" => Some("锦州"),
        "chaoyang" => Some("朝阳"),
        "anshan" => Some("鞍山"),
        "changchun" => Some("长春"),
        "yanji" => Some("延吉"),
        "changbaishan" => Some("长白山"),
        "tonghua" => Some("通化"),
        "songyuan" => Some("松原"),
        "baicheng" => Some("白城"),
        "harbin" => Some("哈尔滨"),
        "mudanjiang" => Some("牡丹江"),
        "qiqihar" => Some("齐齐哈尔"),
        "jiamusi" => Some("佳木斯"),
        "daqing" => Some("大庆"),
        "jixi" => Some("鸡西"),
        "heihe" => Some("黑河"),
        "mohe" => Some("漠河"),
        "fuyuan" => Some("抚远"),
        "zhengzhou" => Some("郑州"),
        "luoyang" => Some("洛阳"),
        "nanyang" => Some("南阳"),
        "xinyang" => Some("信阳"),
        "anyang" => Some("安阳"),
        "wuhan" => Some("武汉"),
        "yichang" => Some("宜昌"),
        "xiangyang" => Some("襄阳"),
        "enshi" => Some("恩施"),
        "jingzhou" => Some("荆州"),
        "shiyan" => Some("十堰"),
        "ezhou" => Some("鄂州"),
        "changsha" => Some("长沙"),
        "zhangjiajie" => Some("张家界"),
        "changde" => Some("常德"),
        "hengyang" => Some("衡阳"),
        "huaihua" => Some("怀化"),
        "yongzhou" => Some("永州"),
        "chenzhou" => Some("郴州"),
        "shaoyang" => Some("邵阳"),
        "guangzhou" => Some("广州白云"),
        "shenzhen" => Some("深圳"),
        "zhuhai" => Some("珠海"),
        "jieyang" | "shantou" | "chaoshan" => Some("揭阳"),
        "zhanjiang" => Some("湛江"),
        "meizhou" => Some("梅州"),
        "foshan" => Some("佛山"),
        "huizhou" => Some("惠州"),
        "nanning" => Some("南宁"),
        "guilin" => Some("桂林"),
        "liuzhou" => Some("柳州"),
        "beihai" => Some("北海"),
        "baise" => Some("百色"),
        "wuzhou" => Some("梧州"),
        "hechi" => Some("河池"),
        "yulin" => Some("榆林"),
        "haikou" => Some("海口"),
        "sanya" => Some("三亚"),
        "boao" | "qionghai" => Some("博鳌"),
        "chengdu" | "chengdushuangliu" | "shuangliu" => Some("成都双流"),
        "chengdutianfu" | "tianfu" => Some("成都天府"),
        "chongqing" => Some("重庆"),
        "wanzhou" => Some("万州"),
        "qianjiang" => Some("黔江"),
        "mianyang" => Some("绵阳"),
        "luzhou" => Some("泸州"),
        "yibin" => Some("宜宾"),
        "nanchong" => Some("南充"),
        "dazhou" => Some("达州"),
        "guangyuan" => Some("广元"),
        "xichang" => Some("西昌"),
        "panzhihua" => Some("攀枝花"),
        "jiuzhaigou" => Some("九寨沟"),
        "kangding" => Some("康定"),
        "daocheng" => Some("稻城亚丁"),
        "bazhong" => Some("巴中"),
        "guiyang" => Some("贵阳"),
        "zunyi" => Some("遵义"),
        "maotai" => Some("茅台"),
        "tongren" => Some("铜仁"),
        "xingyi" => Some("兴义"),
        "bijie" => Some("毕节"),
        "anshun" => Some("安顺"),
        "liping" => Some("黎平"),
        "kaili" => Some("凯里"),
        "kunming" => Some("昆明"),
        "lijiang" => Some("丽江"),
        "dali" => Some("大理"),
        "xishuangbanna" | "jinghong" => Some("西双版纳"),
        "shangrila" | "diqing" => Some("香格里拉"),
        "mangshi" => Some("芒市"),
        "tengchong" => Some("腾冲"),
        "baoshan" => Some("保山"),
        "zhaotong" => Some("昭通"),
        "puer" => Some("普洱"),
        "lincang" => Some("临沧"),
        "wenshan" => Some("文山"),
        "lhasa" | "lasa" => Some("拉萨"),
        "nyingchi" | "linzhi" => Some("林芝"),
        "qamdo" | "changdu" => Some("昌都"),
        "shigatse" | "rikaze" => Some("日喀则"),
        "ngari" => Some("阿里"),
        "xian" => Some("西安"),
        "yanan" => Some("延安"),
        "hanzhong" => Some("汉中"),
        "ankang" => Some("安康"),
        "lanzhou" => Some("兰州"),
        "dunhuang" => Some("敦煌"),
        "jiayuguan" => Some("嘉峪关"),
        "tianshui" => Some("天水"),
        "qingyang" => Some("庆阳"),
        "jinchang" => Some("金昌"),
        "zhangye" => Some("张掖"),
        "longnan" => Some("陇南"),
        "yinchuan" => Some("银川"),
        "zhongwei" => Some("中卫"),
        "guyuan" => Some("固原"),
        "xining" => Some("西宁"),
        "golmud" | "geermu" => Some("格尔木"),
        "yushu" => Some("玉树"),
        "delingha" => Some("德令哈"),
        "qilian" => Some("祁连"),
        "urumqi" | "wulumuqi" => Some("乌鲁木齐"),
        "kashgar" | "kashi" => Some("喀什"),
        "korla" | "kuerle" => Some("库尔勒"),
        "aksu" | "akesu" => Some("阿克苏"),
        "yining" => Some("伊宁"),
        "altay" | "aletai" => Some("阿勒泰"),
        "karamay" => Some("克拉玛依"),
        "hami" => Some("哈密"),
        "tacheng" => Some("塔城"),
        "kuqa" | "kuche" => Some("库车"),
        "bole" => Some("博乐"),
        "kanas" => Some("喀纳斯"),
        "hotan" | "hetian" => Some("和田"),
        "ruoqiang" => Some("若羌"),
        "shihezi" => Some("石河子"),
        "turpan" => Some("吐鲁番"),
        "hongkong" => Some("香港"),
        "macau" | "macao" => Some("澳门"),
        "taipei" => Some("台北桃园"),
        "kaohsiung" => Some("高雄"),
        "taichung" => Some("台中"),
        "tokyo" => Some("东京"),
        "osaka" => Some("大阪关西"),
        "seoul" => Some("首尔仁川"),
        "singapore" => Some("新加坡"),
        "bangkok" => Some("曼谷"),
        "kualalumpur" => Some("吉隆坡"),
        "manila" => Some("马尼拉"),
        "paris" => Some("巴黎戴高乐"),
        "london" => Some("伦敦希思罗"),
        "frankfurt" => Some("法兰克福"),
        "munich" => Some("慕尼黑"),
        "amsterdam" => Some("阿姆斯特丹"),
        "dubai" => Some("迪拜"),
        "doha" => Some("多哈"),
        "istanbul" => Some("伊斯坦布尔"),
        "sydney" => Some("悉尼"),
        "melbourne" => Some("墨尔本"),
        "auckland" => Some("奥克兰"),
        "losangeles" => Some("洛杉矶"),
        "sanfrancisco" => Some("旧金山"),
        "newyork" => Some("纽约肯尼迪"),
        "seattle" => Some("西雅图"),
        "toronto" => Some("多伦多"),
        "vancouver" => Some("温哥华"),
        "cairo" => Some("开罗"),
        "addisababa" => Some("亚的斯亚贝巴"),
        "tehran" => Some("德黑兰"),
        "milan" => Some("米兰"),
        "madrid" => Some("马德里"),
        "barcelona" => Some("巴塞罗那"),
        "vienna" => Some("维也纳"),
        "dublin" => Some("都柏林"),
        "manchester" => Some("曼彻斯特"),
        "belgrade" => Some("贝尔格莱德"),
        "brussels" => Some("布鲁塞尔"),
        "geneva" => Some("日内瓦"),
        "vladivostok" => Some("海参崴"),
        "almaty" => Some("阿拉木图"),
        "ulaanbaatar" => Some("乌兰巴托"),
        _ => None,
    }
}

/// Case-insensitive English city name -> Chinese name fallback.
/// Handles raw inputs like "weifang", "Weifang", "Taiyuan", "Xi'an", "Yulin - Shanxi", "Weifang Airport".
pub fn city_en_to_zh(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let normalize = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect()
    };

    let full_key = normalize(trimmed);
    if let Some(zh) = match_city_en_normalized(&full_key) {
        return Some(zh);
    }

    // Try stripping region/airport suffixes (e.g. "Yulin - Shanxi", "Weifang Airport", "Chengdu/Tianfu")
    if let Some(head) = trimmed
        .split(['-', '/', ',', '(', '（'])
        .next()
        .map(str::trim)
    {
        let head_key = normalize(head);
        if let Some(zh) = match_city_en_normalized(&head_key) {
            return Some(zh);
        }
        let no_suffix = head_key
            .trim_end_matches("internationalairport")
            .trim_end_matches("intlairport")
            .trim_end_matches("airport");
        if let Some(zh) = match_city_en_normalized(no_suffix) {
            return Some(zh);
        }
    }

    // Finally try first word (e.g. "Weifang Nanyuan" -> "weifang")
    if let Some(first_word) = trimmed.split_whitespace().next() {
        let word_key = normalize(first_word);
        if let Some(zh) = match_city_en_normalized(&word_key) {
            return Some(zh);
        }
    }

    None
}

fn contains_cjk(s: &str) -> bool {
    s.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
}

/// Resolve destination Chinese display name using:
///   1) Layer 1 curated IATA table
///   2) Existing CJK in raw name
///   3) Layer 2 global TSV binary search (falling back to English short name if no Chinese label exists)
///   4) Case-insensitive English city name fallback
///   5) Raw name or IATA code
pub fn resolve_dest_zh(iata: &str, raw_name: &str) -> String {
    if let Some(zh) = iata_to_zh(iata) {
        return zh.to_string();
    }
    let trimmed = raw_name.trim();
    if contains_cjk(trimmed) {
        return trimmed.to_string();
    }
    if let Some((zh, en)) = lookup_global_tsv(iata) {
        if !zh.is_empty() {
            return zh.to_string();
        }
        if let Some(mapped) = city_en_to_zh(trimmed) {
            return mapped.to_string();
        }
        if !en.is_empty() {
            return en.to_string();
        }
    }
    if let Some(zh) = city_en_to_zh(trimmed) {
        return zh.to_string();
    }
    if !trimmed.is_empty() {
        trimmed.to_string()
    } else {
        iata.trim().to_ascii_uppercase()
    }
}

/// Concise uppercase English city short names for FIDS English display mode.
pub fn iata_to_en(code: &str) -> Option<&'static str> {
    match code.trim().to_ascii_uppercase().as_str() {
        // === 港澳台 ===
        "HKG" => Some("HONG KONG"),
        "MFM" => Some("MACAU"),
        "TPE" | "TSA" => Some("TAIPEI"),
        "KHH" => Some("KAOHSIUNG"),
        "RMQ" => Some("TAICHUNG"),
        "KNH" => Some("KINMEN"),

        // === 直辖市 & 华北 ===
        "PEK" => Some("BEIJING"),
        "PKX" => Some("BEIJING DAXING"),
        "TSN" => Some("TIANJIN"),
        "SJW" => Some("SHIJIAZHUANG"),
        "HDG" => Some("HANDAN"),
        "TVS" => Some("TANGSHAN"),
        "SHP" | "BPE" => Some("QINHUANGDAO"),
        "ZQZ" => Some("ZHANGJIAKOU"),
        "CDE" => Some("CHENGDE"),
        "XNT" => Some("XINGTAI"),
        "TYN" => Some("TAIYUAN"),
        "DAT" => Some("DATONG"),
        "CIH" => Some("CHANGZHI"),
        "YCU" => Some("YUNCHENG"),
        "LLV" => Some("LVLIANG"),
        "WUT" => Some("WUTAISHAN"),
        "LFQ" => Some("LINFEN"),
        "SQZ" => Some("XINZHOU"),
        "HET" => Some("HOHHOT"),
        "BAV" => Some("BAOTOU"),
        "DSN" => Some("ORDOS"),
        "CIF" => Some("CHIFENG"),
        "TGO" => Some("TONGLIAO"),
        "HLD" => Some("HAILAR"),
        "NZH" => Some("MANZHOULI"),
        "HLH" => Some("ULANHOT"),
        "XIL" => Some("XILINHOT"),
        "WUA" => Some("WUHAI"),
        "RLK" => Some("BAYANNUR"),
        "ERL" => Some("ERENHOT"),
        "YIE" => Some("ARXAN"),
        "NZL" => Some("ZHALANTUN"),
        "UCB" => Some("ULANQAB"),

        // === 山东及华东 ===
        "PVG" | "SHA" => Some("SHANGHAI"),
        "TNA" => Some("JINAN"),
        "TAO" => Some("QINGDAO"),
        "YNT" => Some("YANTAI"),
        "WEH" => Some("WEIHAI"),
        "WEF" => Some("WEIFANG"),
        "JNG" => Some("JINING"),
        "LYI" => Some("LINYI"),
        "RIZ" => Some("RIZHAO"),
        "DOY" => Some("DONGYING"),
        "HZA" => Some("HEZE"),
        "NKG" => Some("NANJING"),
        "WUX" => Some("WUXI"),
        "CZX" => Some("CHANGZHOU"),
        "XUZ" => Some("XUZHOU"),
        "NTG" => Some("NANTONG"),
        "YTY" => Some("YANGZHOU"),
        "YNZ" => Some("YANCHENG"),
        "LYG" => Some("LIANYUNGANG"),
        "HIA" => Some("HUAI'AN"),
        "HGH" => Some("HANGZHOU"),
        "NGB" => Some("NINGBO"),
        "WNZ" => Some("WENZHOU"),
        "YIW" => Some("YIWU"),
        "JUZ" => Some("QUZHOU"),
        "HYN" => Some("TAIZHOU"),
        "HSN" => Some("ZHOUSHAN"),
        "HFE" => Some("HEFEI"),
        "TXN" => Some("HUANGSHAN"),
        "FUG" => Some("FUYANG"),
        "AQG" => Some("ANQING"),
        "JUH" => Some("CHIZHOU"),
        "WHU" => Some("WUHU"),
        "FOC" => Some("FUZHOU"),
        "XMN" => Some("XIAMEN"),
        "JJN" => Some("QUANZHOU"),
        "WUS" => Some("WUYISHAN"),
        "SQJ" => Some("SANMING"),
        "LCX" => Some("LIANCHENG"),
        "KHN" => Some("NANCHANG"),
        "KOW" => Some("GANZHOU"),
        "JDZ" => Some("JINGDEZHEN"),
        "JGS" => Some("JINGGANGSHAN"),
        "JIU" => Some("JIUJIANG"),
        "YIC" => Some("YICHUN"),
        "SQD" => Some("SHANGRAO"),

        // === 东北 ===
        "SHE" => Some("SHENYANG"),
        "DLC" => Some("DALIAN"),
        "DDG" => Some("DANDONG"),
        "JNZ" => Some("JINZHOU"),
        "CHG" => Some("CHAOYANG"),
        "AOG" => Some("ANSHAN"),
        "CGQ" => Some("CHANGCHUN"),
        "YNJ" => Some("YANJI"),
        "NBS" => Some("CHANGBAISHAN"),
        "TNH" => Some("TONGHUA"),
        "YSQ" => Some("SONGYUAN"),
        "DBC" => Some("BAICHENG"),
        "HRB" => Some("HARBIN"),
        "MDG" => Some("MUDANJIANG"),
        "NDG" => Some("QIQIHAR"),
        "JMU" => Some("JIAMUSI"),
        "DQD" => Some("DAQING"),
        "JXA" => Some("JIXI"),
        "HEK" => Some("HEIHE"),
        "LDS" => Some("YICHUN"),
        "OHE" => Some("MOHE"),
        "FYJ" => Some("FUYUAN"),
        "HSF" => Some("SUIFENHE"),

        // === 华中 & 华南 ===
        "CGO" => Some("ZHENGZHOU"),
        "LYA" => Some("LUOYANG"),
        "NNY" => Some("NANYANG"),
        "XAI" => Some("XINYANG"),
        "AYN" => Some("ANYANG"),
        "WUH" => Some("WUHAN"),
        "YIH" => Some("YICHANG"),
        "XFN" => Some("XIANGYANG"),
        "ENH" => Some("ENSHI"),
        "SHS" => Some("JINGZHOU"),
        "WDS" => Some("SHIYAN"),
        "EHU" => Some("EZHOU"),
        "CSX" => Some("CHANGSHA"),
        "DYG" => Some("ZHANGJIAJIE"),
        "CGD" => Some("CHANGDE"),
        "HNY" => Some("HENGYANG"),
        "HJJ" => Some("HUAIHUA"),
        "LLF" => Some("YONGZHOU"),
        "HCZ" => Some("CHENZHOU"),
        "WGN" => Some("SHAOYANG"),
        "CAN" => Some("GUANGZHOU"),
        "SZX" => Some("SHENZHEN"),
        "ZUH" => Some("ZHUHAI"),
        "SWA" => Some("JIEYANG"),
        "ZHA" => Some("ZHANJIANG"),
        "MXZ" => Some("MEIZHOU"),
        "FUO" => Some("FOSHAN"),
        "HUZ" => Some("HUIZHOU"),
        "NNG" => Some("NANNING"),
        "KWL" => Some("GUILIN"),
        "LZH" => Some("LIUZHOU"),
        "BHY" => Some("BEIHAI"),
        "AEB" => Some("BAISE"),
        "WUZ" => Some("WUZHOU"),
        "HCJ" => Some("HECHI"),
        "YLX" => Some("YULIN"),
        "HAK" => Some("HAIKOU"),
        "SYX" => Some("SANYA"),
        "BAR" => Some("BOAO"),

        // === 西南 ===
        "CTU" => Some("CHENGDU"),
        "TFU" => Some("CHENGDU TIANFU"),
        "CKG" => Some("CHONGQING"),
        "WXN" => Some("WANZHOU"),
        "JIQ" => Some("QIANJIANG"),
        "MIG" => Some("MIANYANG"),
        "LZO" => Some("LUZHOU"),
        "YBP" => Some("YIBIN"),
        "NAO" => Some("NANCHONG"),
        "DAX" => Some("DAZHOU"),
        "GYS" => Some("GUANGYUAN"),
        "XIC" => Some("XICHANG"),
        "PZI" => Some("PANZHIHUA"),
        "JZH" => Some("JIUZHAIGOU"),
        "KGT" => Some("KANGDING"),
        "DCY" => Some("DAOCHENG"),
        "BZX" => Some("BAZHONG"),
        "KWE" => Some("GUIYANG"),
        "ZYI" => Some("ZUNYI"),
        "WMT" => Some("MAOTAI"),
        "TEN" => Some("TONGREN"),
        "ACX" => Some("XINGYI"),
        "BFJ" => Some("BIJIE"),
        "AVA" => Some("ANSHUN"),
        "HZH" => Some("LIPING"),
        "KJH" => Some("KAILI"),
        "KMG" => Some("KUNMING"),
        "LJG" => Some("LIJIANG"),
        "DLU" => Some("DALI"),
        "JHG" => Some("XISHUANGBANNA"),
        "DIG" => Some("SHANGRI-LA"),
        "LUM" => Some("MANGSHI"),
        "TCZ" => Some("TENGCHONG"),
        "BSD" => Some("BAOSHAN"),
        "ZAT" => Some("ZHAOTONG"),
        "SYM" => Some("PU'ER"),
        "LNJ" => Some("LINCANG"),
        "WNH" => Some("WENSHAN"),
        "LXA" => Some("LHASA"),
        "LZY" => Some("NYINGCHI"),
        "BPX" => Some("QAMDO"),
        "RKZ" => Some("SHIGATSE"),
        "NGQ" => Some("NGARI"),

        // === 西北 ===
        "XIY" => Some("XI'AN"),
        "UYN" => Some("YULIN"),
        "ENY" => Some("YAN'AN"),
        "HZG" => Some("HANZHONG"),
        "AKA" => Some("ANKANG"),
        "LHW" => Some("LANZHOU"),
        "DNH" => Some("DUNHUANG"),
        "JGN" => Some("JIAYUGUAN"),
        "THQ" => Some("TIANSHUI"),
        "IQN" => Some("QINGYANG"),
        "JIC" => Some("JINCHANG"),
        "YZY" => Some("ZHANGYE"),
        "LNL" => Some("LONGNAN"),
        "INC" => Some("YINCHUAN"),
        "ZHY" => Some("ZHONGWEI"),
        "GYU" => Some("GUYUAN"),
        "XNN" => Some("XINING"),
        "GOQ" => Some("GOLMUD"),
        "YUS" => Some("YUSHU"),
        "HXD" => Some("DELINGHA"),
        "HBQ" => Some("QILIAN"),
        "HTT" => Some("HUATUGOU"),
        "URC" => Some("URUMQI"),
        "KHG" => Some("KASHGAR"),
        "KRL" => Some("KORLA"),
        "AKU" => Some("AKSU"),
        "YIN" => Some("YINING"),
        "AAT" => Some("ALTAY"),
        "KRY" => Some("KARAMAY"),
        "HMI" => Some("HAMI"),
        "TCG" => Some("TACHENG"),
        "KCA" => Some("KUQA"),
        "BPL" => Some("BOLE"),
        "KJI" => Some("KANAS"),
        "HTN" => Some("HOTAN"),
        "RQA" => Some("RUOQIANG"),
        "SHF" => Some("SHIHEZI"),
        "TLQ" => Some("TURPAN"),

        // === 国际高频 ===
        "NRT" => Some("TOKYO NARITA"),
        "HND" => Some("TOKYO HANEDA"),
        "KIX" => Some("OSAKA KANSAI"),
        "NGO" => Some("NAGOYA"),
        "FUK" => Some("FUKUOKA"),
        "CTS" => Some("SAPPORO"),
        "OKA" => Some("OKINAWA"),
        "ICN" => Some("SEOUL INCHEON"),
        "GMP" => Some("SEOUL GIMPO"),
        "PUS" => Some("BUSAN"),
        "CJU" => Some("JEJU"),
        "SIN" => Some("SINGAPORE"),
        "KUL" => Some("KUALA LUMPUR"),
        "PEN" => Some("PENANG"),
        "BKK" | "DMK" => Some("BANGKOK"),
        "HKT" => Some("PHUKET"),
        "CNX" => Some("CHIANG MAI"),
        "MNL" => Some("MANILA"),
        "CEB" => Some("CEBU"),
        "SGN" => Some("HO CHI MINH"),
        "HAN" => Some("HANOI"),
        "DAD" => Some("DA NANG"),
        "PQC" => Some("PHU QUOC"),
        "PNH" | "KTI" => Some("PHNOM PENH"),
        "SAI" => Some("SIEM REAP"),
        "RGN" => Some("YANGON"),
        "VTE" => Some("VIENTIANE"),
        "CGK" => Some("JAKARTA"),
        "DPS" => Some("BALI"),
        "DEL" => Some("DELHI"),
        "BOM" => Some("MUMBAI"),
        "BLR" => Some("BENGALURU"),
        "CMB" => Some("COLOMBO"),
        "MLE" => Some("MALE"),
        "DXB" => Some("DUBAI"),
        "AUH" => Some("ABU DHABI"),
        "DOH" => Some("DOHA"),
        "IST" => Some("ISTANBUL"),
        "SVO" => Some("MOSCOW"),
        "VVO" => Some("VLADIVOSTOK"),
        "ALA" => Some("ALMATY"),
        "TAS" => Some("TASHKENT"),
        "UBN" => Some("ULAANBAATAR"),
        "LHR" | "LGW" => Some("LONDON"),
        "MAN" => Some("MANCHESTER"),
        "DUB" => Some("DUBLIN"),
        "CDG" => Some("PARIS"),
        "AMS" => Some("AMSTERDAM"),
        "BRU" => Some("BRUSSELS"),
        "FRA" => Some("FRANKFURT"),
        "MUC" => Some("MUNICH"),
        "ZRH" => Some("ZURICH"),
        "GVA" => Some("GENEVA"),
        "VIE" => Some("VIENNA"),
        "FCO" => Some("ROME"),
        "MXP" => Some("MILAN"),
        "MAD" => Some("MADRID"),
        "BCN" => Some("BARCELONA"),
        "BEG" => Some("BELGRADE"),
        "SYD" => Some("SYDNEY"),
        "MEL" => Some("MELBOURNE"),
        "BNE" => Some("BRISBANE"),
        "PER" => Some("PERTH"),
        "AKL" => Some("AUCKLAND"),
        "NAN" => Some("NADI"),
        "LAX" => Some("LOS ANGELES"),
        "SFO" => Some("SAN FRANCISCO"),
        "JFK" => Some("NEW YORK"),
        "ORD" => Some("CHICAGO"),
        "SEA" => Some("SEATTLE"),
        "BOS" => Some("BOSTON"),
        "YVR" => Some("VANCOUVER"),
        "YYZ" => Some("TORONTO"),
        "CAI" => Some("CAIRO"),
        "JNB" => Some("JOHANNESBURG"),
        "ADD" => Some("ADDIS ABABA"),
        "IKA" => Some("TEHRAN"),
        _ => None,
    }
}

/// Upgrade a 3-letter IATA destination code into its concise uppercase English city name,
/// checking Layer 1 curated overrides first, then Layer 2 global TSV binary search.
pub fn resolve_dest_en(code_or_name: &str) -> String {
    let trimmed = code_or_name.trim();
    if trimmed.len() == 3 && trimmed.chars().all(|c| c.is_ascii_alphabetic()) {
        if let Some(en) = iata_to_en(trimmed) {
            return en.to_string();
        }
        if let Some((_, en)) = lookup_global_tsv(trimmed) {
            if !en.is_empty() {
                return en.to_string();
            }
        }
    }
    trimmed.to_ascii_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_global_tsv_sorted_and_key_lookups() {
        let t = global_airports_table();
        assert!(t.len() >= 4000, "expected 4000+ global airports, got {}", t.len());
        for w in t.windows(2) {
            assert!(w[0].0 < w[1].0, "TSV not strictly sorted: {} >= {}", w[0].0, w[1].0);
        }
        assert_eq!(lookup_airport_pair("KTI"), Some(("金边".into(), "PHNOM PENH".into())));
        assert_eq!(lookup_airport_pair("PQC"), Some(("富国岛".into(), "PHU QUOC".into())));
        assert_eq!(lookup_airport_pair("NAN"), Some(("楠迪".into(), "NADI".into())));
        assert_eq!(lookup_airport_pair("TFU"), Some(("成都天府".into(), "CHENGDU TIANFU".into())));
        assert_eq!(lookup_airport_pair("PKX"), Some(("北京大兴".into(), "BEIJING DAXING".into())));
        assert_eq!(lookup_airport_pair("WEF"), Some(("潍坊".into(), "WEIFANG".into())));
        assert_eq!(lookup_airport_pair("TYN"), Some(("太原".into(), "TAIYUAN".into())));
        // Layer 2 global TSV fallbacks (not in Layer 1)
        assert!(lookup_airport_pair("LIS").is_some());
        assert!(lookup_airport_pair("PRG").is_some());
        assert!(lookup_airport_pair("CPH").is_some());
        assert_eq!(resolve_dest_en("NAN"), "NADI");
        assert_eq!(resolve_dest_zh("NAN", "NAN"), "楠迪");
        assert_eq!(resolve_dest_en("PQC"), "PHU QUOC");
        assert_eq!(resolve_dest_zh("PQC", "PQC"), "富国岛");
        assert_eq!(resolve_dest_en("KTI"), "PHNOM PENH");
        assert_eq!(resolve_dest_zh("KTI", "KTI"), "金边");
    }
}
