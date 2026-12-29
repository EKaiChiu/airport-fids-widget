import { UserAirport } from '../types/flight';

export interface AirportPreset extends UserAirport {
  shortZh: string;
  shortEn: string;
}

export const AIRPORT_PRESETS: AirportPreset[] = [
  { code: 'HKG', nameZh: '香港国际机场', nameEn: "HONG KONG INT'L AIRPORT", icao: 'VHHH', shortZh: '香港国际', shortEn: 'HONG KONG' },
  { code: 'PVG', nameZh: '上海浦东国际机场', nameEn: "SHANGHAI PUDONG INT'L", icao: 'ZSPD', shortZh: '上海浦东', shortEn: 'PUDONG' },
  { code: 'SHA', nameZh: '上海虹桥国际机场', nameEn: "SHANGHAI HONGQIAO INT'L", icao: 'ZSSS', shortZh: '上海虹桥', shortEn: 'HONGQIAO' },
  { code: 'PEK', nameZh: '北京首都国际机场', nameEn: "BEIJING CAPITAL INT'L", icao: 'ZBAA', shortZh: '北京首都', shortEn: 'CAPITAL' },
  { code: 'PKX', nameZh: '北京大兴国际机场', nameEn: "BEIJING DAXING INT'L", icao: 'ZBAD', shortZh: '北京大兴', shortEn: 'DAXING' },
  { code: 'CAN', nameZh: '广州白云国际机场', nameEn: "GUANGZHOU BAIYUN INT'L", icao: 'ZGGG', shortZh: '广州白云', shortEn: 'BAIYUN' },
  { code: 'TNA', nameZh: '济南遥墙国际机场', nameEn: "JINAN YAOQIANG INT'L", icao: 'ZSJN', shortZh: '济南遥墙', shortEn: 'JINAN' },
  { code: 'TAO', nameZh: '青岛胶东国际机场', nameEn: "QINGDAO JIAODONG INT'L", icao: 'ZSQD', shortZh: '青岛胶东', shortEn: 'QINGDAO' },
  { code: 'DLC', nameZh: '大连周水子国际机场', nameEn: "DALIAN ZHOUSHUIZI INT'L", icao: 'ZYTL', shortZh: '大连周水子', shortEn: 'DALIAN' },
  { code: 'JNG', nameZh: '济宁大安机场', nameEn: "JINING DA'AN AIRPORT", icao: 'ZSJG', shortZh: '济宁大安', shortEn: 'JINING' },
];

const EXTRA_SHORT_ZH: Record<string, string> = {
  SZX: '深圳宝安',
  CTU: '成都双流',
  TFU: '成都天府',
  CKG: '重庆江北',
  KMG: '昆明长水',
  XIY: '西安咸阳',
  HGH: '杭州萧山',
  NKG: '南京禄口',
  XMN: '厦门高崎',
  FOC: '福州长乐',
  WUH: '武汉天河',
  CSX: '长沙黄花',
  CGO: '郑州新郑',
  HAK: '海口美兰',
  SYX: '三亚凤凰',
  URC: '乌鲁木齐',
  HRB: '哈尔滨',
  SHE: '沈阳桃仙',
  CGQ: '长春龙嘉',
  TSN: '天津滨海',
  TYN: '太原武宿',
  SJW: '石家庄',
  YNT: '烟台蓬莱',
  WEH: '威海大水泊',
  WEF: '潍坊南苑',
  LYI: '临沂启阳',
};

const PRESET_ORDER = new Map(AIRPORT_PRESETS.map((p, idx) => [p.code, idx]));

export function defaultAirportsList(): UserAirport[] {
  return AIRPORT_PRESETS.map(({ code, nameZh, nameEn, icao }) => ({
    code,
    nameZh,
    nameEn,
    icao,
  }));
}

export function findAirportPreset(code: string): AirportPreset | undefined {
  return AIRPORT_PRESETS.find((p) => p.code.toUpperCase() === code.toUpperCase());
}

/** Stable sort: built-in major hubs first (canonical order), then custom airports by IATA A-Z. */
export function sortAirportsStable(list: UserAirport[]): UserAirport[] {
  return [...list].sort((a, b) => {
    const ca = a.code.toUpperCase();
    const cb = b.code.toUpperCase();
    const oa = PRESET_ORDER.get(ca);
    const ob = PRESET_ORDER.get(cb);
    if (oa !== undefined && ob !== undefined) return oa - ob;
    if (oa !== undefined) return -1;
    if (ob !== undefined) return 1;
    return ca.localeCompare(cb);
  });
}

export function shortAirportLabel(ap: UserAirport, lang: 'zh' | 'en'): string {
  const upper = ap.code.toUpperCase();
  const preset = findAirportPreset(upper);
  if (preset) {
    return lang === 'zh' ? preset.shortZh : preset.shortEn;
  }
  if (lang === 'zh') {
    const cleaned = ap.nameZh.replace(/国际机场|机场$/g, '').trim();
    const canonical = EXTRA_SHORT_ZH[upper];
    if (canonical && (!cleaned || cleaned.length <= 2)) {
      return canonical;
    }
    return cleaned || canonical || upper;
  }
  return (
    ap.nameEn
      .replace(/INTERNATIONAL\s+AIRPORT|INT'L\s+AIRPORT|INT'L|AIRPORT/gi, '')
      .trim() || upper
  );
}

/** Unified formatter for both built-in and custom airports in dropdowns & lists. */
export function formatAirportOptionLabel(ap: UserAirport, lang: 'zh' | 'en'): string {
  return `${ap.code.toUpperCase()} · ${shortAirportLabel(ap, lang)}`;
}
