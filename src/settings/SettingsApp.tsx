import { useEffect, useMemo, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  defaultAirportsList,
  formatAirportOptionLabel,
  sortAirportsStable,
} from '../data/airports';
import {
  AirportSearchResult,
  AllianceLogoStyle,
  BoardMode,
  FlightSortMode,
  LangMode,
  SettingsSavePayload,
  SettingsSnapshot,
  SizePreset,
  ThemeId,
  ThemeLayout,
  ToastMotionMode,
  ToastStatuses,
  UserAirport,
} from '../types/flight';
import starAllianceIcon from '../assets/alliances/star-alliance.svg';
import './settings.css';

type SettingsTab = 'general' | 'appearance' | 'display' | 'airports' | 'api' | 'about';

const DEFAULT_TOAST_STATUSES: ToastStatuses = {
  boarding: true,
  finalCall: true,
  gateClosed: true,
  departed: true,
};

const THEME_PREVIEWS: Record<
  ThemeId,
  {
    topBg: string;
    topFg: string;
    rowRgb: string;
    text: string;
    terBg: string;
    terFg: string;
    badgeBg: string;
    swatches: [string, string, string];
  }
> = {
  hkg: {
    topBg: '#e2d422',
    topFg: '#050b18',
    rowRgb: '13, 37, 105',
    text: '#f0f4ff',
    terBg: '#00b4ff',
    terFg: '#04122b',
    badgeBg: '#00d964',
    swatches: ['#0d2569', '#e2d422', '#00b4ff'],
  },
  hnd: {
    topBg: '#ff9500',
    topFg: '#140c00',
    rowRgb: '22, 24, 29',
    text: '#f5f5f7',
    terBg: '#2a2f3a',
    terFg: '#ffb340',
    badgeBg: '#30d158',
    swatches: ['#16181d', '#ff9500', '#30d158'],
  },
  fra: {
    topBg: '#ffd100',
    topFg: '#14171c',
    rowRgb: '31, 36, 43',
    text: '#f1f5f9',
    terBg: '#4a5568',
    terFg: '#f8fafc',
    badgeBg: '#22c55e',
    swatches: ['#1f242b', '#ffd100', '#94a3b8'],
  },
  oled: {
    topBg: '#facc15',
    topFg: '#000000',
    rowRgb: '10, 10, 10',
    text: '#ffffff',
    terBg: '#1f1f1f',
    terFg: '#facc15',
    badgeBg: '#00e676',
    swatches: ['#000000', '#facc15', '#ffffff'],
  },
};

function RefreshIcon({ spinning }: { spinning: boolean }) {
  return (
    <svg
      className={`refresh-icon ${spinning ? 'is-spinning' : ''}`}
      width="11"
      height="11"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="2.3"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d="M21 12a9 9 0 1 1-2.64-6.36" />
      <polyline points="21 3 21 9 15 9" />
    </svg>
  );
}

function AirportSelect({
  airports,
  value,
  lang,
  onChange,
}: {
  airports: UserAirport[];
  value: string;
  lang: 'zh' | 'en';
  onChange: (code: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const wrapRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [open]);

  const sorted = useMemo(() => sortAirportsStable(airports), [airports]);
  const current = sorted.find((a) => a.code.toUpperCase() === value.toUpperCase()) ?? sorted[0];

  return (
    <div ref={wrapRef} className="custom-select-wrap">
      <button
        type="button"
        className={`custom-select-trigger ${open ? 'is-open' : ''}`}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
      >
        <span className="custom-select-value">
          {current ? formatAirportOptionLabel(current, lang) : value}
        </span>
        <svg
          className="custom-select-chevron"
          width="11"
          height="11"
          viewBox="0 0 12 12"
          fill="none"
          aria-hidden="true"
        >
          <path
            d="M2.5 4.2L6 7.8L9.5 4.2"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
      </button>

      {open && (
        <div className="custom-select-menu" role="listbox">
          {sorted.map((ap) => {
            const active = ap.code.toUpperCase() === value.toUpperCase();
            return (
              <button
                key={ap.code}
                type="button"
                role="option"
                aria-selected={active}
                className={`custom-select-option ${active ? 'is-active' : ''}`}
                onClick={() => {
                  onChange(ap.code);
                  setOpen(false);
                }}
              >
                {formatAirportOptionLabel(ap, lang)}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}

function EyeIcon({ visible }: { visible: boolean }) {
  return visible ? (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
      <path d="M17.94 17.94A10.94 10.94 0 0 1 12 20c-7 0-11-8-11-8a21.86 21.86 0 0 1 5.06-5.94" />
      <path d="M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a21.86 21.86 0 0 1-2.16 3.19" />
      <path d="M14.12 14.12a3 3 0 1 1-4.24-4.24" />
      <line x1="1" y1="1" x2="23" y2="23" />
    </svg>
  ) : (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
      <path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z" />
      <circle cx="12" cy="12" r="3" />
    </svg>
  );
}

function GitHubIcon() {
  return (
    <svg width="13" height="13" viewBox="0 0 24 24" fill="currentColor">
      <path d="M12 2C6.477 2 2 6.484 2 12.017c0 4.425 2.865 8.18 6.839 9.504.5.092.682-.217.682-.483 0-.237-.008-.868-.013-1.703-2.782.605-3.369-1.343-3.369-1.343-.454-1.158-1.11-1.466-1.11-1.466-.908-.62.069-.608.069-.608 1.003.07 1.53 1.032 1.53 1.032.892 1.53 2.341 1.088 2.91.832.092-.647.35-1.088.636-1.338-2.22-.253-4.555-1.113-4.555-4.951 0-1.093.39-1.988 1.029-2.688-.103-.253-.446-1.272.098-2.65 0 0 .84-.27 2.75 1.026A9.564 9.564 0 0 1 12 6.844a9.59 9.59 0 0 1 2.504.337c1.909-1.296 2.747-1.027 2.747-1.027.546 1.379.202 2.398.1 2.651.64.7 1.028 1.595 1.028 2.688 0 3.848-2.339 4.695-4.566 4.943.359.309.678.92.678 1.855 0 1.338-.012 2.419-.012 2.747 0 .268.18.58.688.482A10.02 10.02 0 0 0 22 12.017C22 6.484 17.522 2 12 2z" />
    </svg>
  );
}

function canonicalFormKey(f: SettingsSavePayload): string {
  return JSON.stringify({
    airportCode: f.airportCode.trim().toUpperCase(),
    mode: f.mode,
    langMode: f.langMode,
    uiLang: f.uiLang,
    statusAlerts: Boolean(f.statusAlerts),
    hoverAutoHide: Boolean(f.hoverAutoHide),
    fullscreenAutoSleep: Boolean(f.fullscreenAutoSleep),
    autoRotateCached: Boolean(f.autoRotateCached),
    autoRotateIntervalSec: Math.round(f.autoRotateIntervalSec),
    theme: f.theme,
    themeLayout: f.themeLayout,
    bgOpacity: Number(f.bgOpacity.toFixed(2)),
    solidBackground: Boolean(f.solidBackground),
    scalePercent: Math.round(f.scalePercent),
    edgeMarginPx: Math.round(f.edgeMarginPx),
    allianceLogoStyle: f.allianceLogoStyle,
    bilingualFlipIntervalSec: Math.round(f.bilingualFlipIntervalSec),
    codeshareIntervalSec: Math.round(f.codeshareIntervalSec),
    flightSortMode: f.flightSortMode,
    toastStatuses: {
      boarding: Boolean(f.toastStatuses.boarding),
      finalCall: Boolean(f.toastStatuses.finalCall),
      gateClosed: Boolean(f.toastStatuses.gateClosed),
      departed: Boolean(f.toastStatuses.departed),
    },
    toastMotionMode: f.toastMotionMode,
    toastSweepSec: Number(f.toastSweepSec.toFixed(1)),
    toastPauseSec: Number(f.toastPauseSec.toFixed(1)),
    sizePreset: f.sizePreset,
    alwaysOnTop: Boolean(f.alwaysOnTop),
    locked: Boolean(f.locked),
    autostart: Boolean(f.autostart),
    skylinkApiKey: f.skylinkApiKey.trim(),
    variflightMcpKey: f.variflightMcpKey.trim(),
    apiUrl: f.apiUrl.trim(),
    apiKey: f.apiKey.trim(),
    airports: f.airports.map((a) => ({
      code: a.code.trim().toUpperCase(),
      nameZh: a.nameZh.trim(),
      nameEn: a.nameEn.trim(),
      icao: (a.icao || '').trim().toUpperCase(),
    })),
  });
}

function formatResetCountdown(resetAt: number | null | undefined, nowSec: number, zh: boolean): string | null {
  if (!resetAt) return null;
  const diff = resetAt - nowSec;
  if (diff <= 0) return zh ? '待刷新' : 'Pending';
  const hrs = Math.floor(diff / 3600);
  const mins = Math.floor((diff % 3600) / 60);
  if (hrs > 0) {
    return zh ? `${hrs}h ${mins}m 后重置` : `Resets in ${hrs}h ${mins}m`;
  }
  const safeMins = Math.max(1, mins);
  return zh ? `${safeMins}m 后重置` : `Resets in ${safeMins}m`;
}

function remainingFillClass(remaining: number, limit: number): string {
  const ratio = limit > 0 ? remaining / limit : 0;
  if (remaining <= 0) return 'quota-fill is-danger';
  if (ratio <= 0.2) return 'quota-fill is-warn';
  return 'quota-fill';
}

function presetForScale(scale: number): SizePreset {
  if (scale === 85) return 'small';
  if (scale === 100) return 'medium';
  if (scale === 120) return 'large';
  return 'custom';
}

const MASKED_CONFIG_PATH = '%APPDATA%\\com.flightdata.fids-widget';

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 KB';
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  return kb < 1024 ? `${kb.toFixed(kb < 10 ? 1 : 0)} KB` : `${(kb / 1024).toFixed(2)} MB`;
}

const I18N = {
  zh: {
    title: '偏好设置',
    subtitle: 'AIRPORT CONSOLE',
    loading: '正在读取本地配置...',
    tabs: {
      general: '常规',
      appearance: '外观',
      display: '显示',
      airports: '机场',
      api: '数据源',
      about: '关于',
    },
    langSection: '语言设置',
    boardLang: '看板语言',
    boardLangAuto: '自动双语 3D',
    boardLangZh: '仅中文',
    boardLangEn: '仅英文',
    uiLang: '界面语言',
    uiLangAuto: '跟随系统',
    uiLangZh: '简体中文',
    uiLangEn: 'English',
    displaySection: '看板与窗口',
    defaultAirport: '默认机场',
    defaultMode: '默认模式',
    dep: '出发',
    arr: '到达',
    windowLayer: '窗口层级',
    layerBottom: '贴底',
    layerTop: '置顶',
    lockPos: '锁定位置',
    autostart: '开机自启',
    hoverAutoHide: '鼠标移入自动隐藏',
    fullscreenAutoSleep: '全屏应用自动休眠',
    autoRotateCached: '多机场轮播（仅限已缓存）',
    themeSection: '机场皮肤与版式',
    layoutLabel: '版式骨架',
    layouts: {
      classic: '经典',
      'split-flap': '翻牌',
      atc: '电报',
    },
    themes: {
      hkg: { name: '香港 HKG', desc: '深海蓝 · 亮黄 · 天青' },
      hnd: { name: '东京羽田 HND', desc: '深炭黑 · 琥珀橙 · 荧光绿' },
      fra: { name: '法兰克福 FRA', desc: '哑光黑灰 · 工业黄 · 灰白' },
      oled: { name: '纯黑 OLED', desc: '纯黑高对比 · 亮黄 · 纯白' },
    },
    materialSection: '材质、缩放与徽标',
    solidBg: '纯实底（关闭毛玻璃）',
    bgOpacity: '背景不透明度',
    scaleLabel: '窗口缩放',
    scaleSmall: '小 85%',
    scaleMed: '中 100%',
    scaleLarge: '大 120%',
    edgeMargin: '边缘留白',
    logoStyle: '联盟徽标',
    logoOfficial: '官方彩标',
    logoMono: '扁平单色',
    logoHidden: '隐藏',
    resetAppearance: '恢复默认',
    rhythmSection: '翻页与排序',
    flipInterval: '3D 双语翻页间隔',
    codeshareInterval: '共享代码滑移间隔',
    offLabel: '关闭',
    sortMode: '列表排序',
    sortActive: '活跃登机优先',
    sortChrono: '严格按时间序',
    toastSection: '顶部播报条',
    testAlert: '测试播报',
    toastStatuses: {
      boarding: '开始登机',
      finalCall: '催促登机',
      gateClosed: '登机结束',
      departed: '已起飞',
    },
    toastMotion: '动画轨迹',
    motionPause: '居中微停',
    motionMarquee: '匀速走马灯',
    toastSweep: '滑动时长',
    toastPause: '停留时长',
    airportsTitle: (n: number) => `机场管理 (${n})`,
    resetAirports: '恢复默认',
    addAirportTitle: '代码搜索添加',
    codeSearchPh: '输入 3 位 IATA (如 SHA) 或 4 位 ICAO (如 ZGSZ)',
    alreadyAdded: '已添加',
    noCodeMatch: '无匹配机场',
    sourcesTitle: '数据源',
    skylinkPh: '填写 SkyLink API Key',
    localRemaining: (r: number, l: number) => `本地统计 · 剩余 ${r} / ${l}`,
    remainingLabel: (r: number, l: number) => `剩余 ${r} / ${l}`,
    rateLimitedLabel: '已限流',
    rateLimitedWithRem: (r: number, l: number) => `已限流 · 剩余 ${r} / ${l}`,
    refreshQuota: '手动刷新',
    refreshingQuota: '刷新中...',
    quotaRefreshed: '✓ 额度已同步',
    resetQuota: '↺ 重置',
    quotaResetOk: '✓ 已重置本地计数',
    aboutTitle: '关于',
    maintTitle: '维护',
    github: 'GitHub',
    clearCache: (sz: string) => `立即清除航班缓存 (${sz})`,
    openConfig: '打开配置目录',
    copyPath: '复制',
    copiedPath: '✓ 已复制',
    synced: '✓ 已同步',
    unsaved: '● 未保存',
    savedToast: '✓ 已生效',
    cacheCleared: '✓ 缓存已清空',
    testSent: '✓ 已发送测试播报',
    saveError: '保存失败',
    loadError: '读取失败',
    clearError: '清理失败',
    openDirError: '无法打开目录',
    openRepoError: '无法打开链接',
    saving: '保存中...',
    saveBtn: '保存并应用',
    defaultZhSuffix: '机场',
    defaultEnSuffix: 'AIRPORT',
  },
  en: {
    title: 'Preferences',
    subtitle: 'AIRPORT CONSOLE',
    loading: 'Loading...',
    tabs: {
      general: 'General',
      appearance: 'Theme',
      display: 'Display',
      airports: 'Airports',
      api: 'API',
      about: 'About',
    },
    langSection: 'Language',
    boardLang: 'Board Language',
    boardLangAuto: 'Auto 3D',
    boardLangZh: '中文',
    boardLangEn: 'English',
    uiLang: 'UI Language',
    uiLangAuto: 'System',
    uiLangZh: '简体中文',
    uiLangEn: 'English',
    displaySection: 'Board & Window',
    defaultAirport: 'Default Airport',
    defaultMode: 'Default Mode',
    dep: 'Departures',
    arr: 'Arrivals',
    windowLayer: 'Window Layer',
    layerBottom: 'Bottom',
    layerTop: 'On Top',
    lockPos: 'Lock Position',
    autostart: 'Launch at Startup',
    hoverAutoHide: 'Auto-Hide on Hover',
    fullscreenAutoSleep: 'Pause in Fullscreen',
    autoRotateCached: 'Rotate Cached Airports',
    themeSection: 'Theme & Layout',
    layoutLabel: 'Layout',
    layouts: {
      classic: 'Classic',
      'split-flap': 'Split-Flap',
      atc: 'ATC',
    },
    themes: {
      hkg: { name: 'Hong Kong HKG', desc: 'Navy · Yellow · Cyan' },
      hnd: { name: 'Tokyo Haneda HND', desc: 'Charcoal · Amber · Green' },
      fra: { name: 'Frankfurt FRA', desc: 'Matte Slate · Yellow · Gray' },
      oled: { name: 'Pure Black OLED', desc: 'True Black · Yellow · White' },
    },
    materialSection: 'Surface, Scale & Logos',
    solidBg: 'Solid Background',
    bgOpacity: 'Opacity',
    scaleLabel: 'Window Scale',
    scaleSmall: 'S 85%',
    scaleMed: 'M 100%',
    scaleLarge: 'L 120%',
    edgeMargin: 'Edge Margin',
    logoStyle: 'Alliance Logos',
    logoOfficial: 'Official',
    logoMono: 'Mono',
    logoHidden: 'Hidden',
    resetAppearance: 'Reset',
    rhythmSection: 'Timing & Sort',
    flipInterval: '3D Flip Interval',
    codeshareInterval: 'Codeshare Interval',
    offLabel: 'Off',
    sortMode: 'Sort Mode',
    sortActive: 'Active Priority',
    sortChrono: 'Chronological',
    toastSection: 'Top Ticker',
    testAlert: 'Test',
    toastStatuses: {
      boarding: 'Boarding',
      finalCall: 'Final Call',
      gateClosed: 'Closed',
      departed: 'Departed',
    },
    toastMotion: 'Motion',
    motionPause: 'Center Pause',
    motionMarquee: 'Marquee',
    toastSweep: 'Sweep',
    toastPause: 'Pause',
    airportsTitle: (n: number) => `Airports (${n})`,
    resetAirports: 'Reset',
    addAirportTitle: 'Search by Code',
    codeSearchPh: '3-letter IATA (e.g. SHA) or 4-letter ICAO (e.g. ZGSZ)',
    alreadyAdded: 'Added',
    noCodeMatch: 'No match',
    sourcesTitle: 'Data Source',
    skylinkPh: 'Enter SkyLink API Key',
    localRemaining: (r: number, l: number) => `Local · Remaining ${r} / ${l}`,
    remainingLabel: (r: number, l: number) => `Remaining ${r} / ${l}`,
    rateLimitedLabel: 'Rate Limited',
    rateLimitedWithRem: (r: number, l: number) => `Rate Limited · ${r} / ${l}`,
    refreshQuota: 'Refresh',
    refreshingQuota: 'Refreshing...',
    quotaRefreshed: '✓ Quota synced',
    resetQuota: '↺ Reset',
    quotaResetOk: '✓ Local counter reset',
    aboutTitle: 'About',
    maintTitle: 'Maintenance',
    github: 'GitHub',
    clearCache: (sz: string) => `Clear Cache (${sz})`,
    openConfig: 'Open Folder',
    copyPath: 'Copy',
    copiedPath: '✓ Copied',
    synced: '✓ Synced',
    unsaved: '● Unsaved',
    savedToast: '✓ Applied',
    cacheCleared: '✓ Cache cleared',
    testSent: '✓ Test alert sent',
    saveError: 'Save failed',
    loadError: 'Load failed',
    clearError: 'Clear failed',
    openDirError: 'Open failed',
    openRepoError: 'Open failed',
    saving: 'Saving...',
    saveBtn: 'Save & Apply',
    defaultZhSuffix: '机场',
    defaultEnSuffix: 'AIRPORT',
  },
} as const;

export default function SettingsApp() {
  const [tab, setTab] = useState<SettingsTab>('general');
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [refreshingQuota, setRefreshingQuota] = useState(false);
  const [systemPrefersZh, setSystemPrefersZh] = useState(true);
  const [showSkyKey, setShowSkyKey] = useState(false);

  const [statusMsg, setStatusMsg] = useState<{ text: string; isError: boolean } | null>(null);
  const [cacheSizeBytes, setCacheSizeBytes] = useState(0);
  const [nowSec, setNowSec] = useState(() => Math.floor(Date.now() / 1000));
  const [slQuota, setSlQuota] = useState<{
    month: string;
    used: number;
    monthlyLimit: number;
    limit?: number | null;
    remaining?: number | null;
    resetAt?: number | null;
    rateLimitedUntil?: number | null;
    syncedAt?: number | null;
  }>({ month: '', used: 0, monthlyLimit: 950 });

  const initialForm: SettingsSavePayload = {
    airportCode: 'HKG',
    mode: 'departures',
    langMode: 'auto',
    uiLang: 'auto',
    statusAlerts: true,
    hoverAutoHide: false,
    fullscreenAutoSleep: true,
    autoRotateCached: false,
    autoRotateIntervalSec: 30,
    theme: 'hkg',
    themeLayout: 'classic',
    bgOpacity: 0.9,
    solidBackground: false,
    scalePercent: 100,
    edgeMarginPx: 16,
    allianceLogoStyle: 'official',
    bilingualFlipIntervalSec: 7,
    codeshareIntervalSec: 4,
    flightSortMode: 'active_priority',
    toastStatuses: DEFAULT_TOAST_STATUSES,
    toastMotionMode: 'pause',
    toastSweepSec: 4.0,
    toastPauseSec: 2.5,
    sizePreset: 'medium',
    alwaysOnTop: false,
    locked: true,
    autostart: false,
    skylinkApiKey: '',
    variflightMcpKey: '',
    apiUrl: '',
    apiKey: '',
    airports: defaultAirportsList(),
  };

  const [form, setForm] = useState<SettingsSavePayload>(initialForm);
  const [savedFormKey, setSavedFormKey] = useState<string | null>(null);
  const [codeQuery, setCodeQuery] = useState('');
  const [codeResults, setCodeResults] = useState<AirportSearchResult[]>([]);

  const uiIsZh = form.uiLang === 'auto' ? systemPrefersZh : form.uiLang === 'zh';
  const airportPickerLang: 'zh' | 'en' = form.langMode === 'en' ? 'en' : uiIsZh ? 'zh' : 'en';
  const t = uiIsZh ? I18N.zh : I18N.en;

  const isDirty = useMemo(
    () => !loading && savedFormKey !== null && canonicalFormKey(form) !== savedFormKey,
    [form, loading, savedFormKey],
  );

  const showToast = (text: string, isError = false) => {
    setStatusMsg({ text, isError });
    window.setTimeout(() => {
      setStatusMsg((cur) => (cur?.text === text ? null : cur));
    }, 2000);
  };

  const mapSnapshotToForm = (snap: SettingsSnapshot): SettingsSavePayload => {
    const loadedAirports =
      snap.config.airports && snap.config.airports.length > 0
        ? snap.config.airports
        : defaultAirportsList();
    const scale = snap.config.scalePercent || 100;
    return {
      airportCode: snap.config.airportCode,
      mode: snap.config.mode,
      langMode: snap.config.langMode,
      uiLang: snap.config.uiLang || 'auto',
      statusAlerts: snap.config.statusAlerts ?? true,
      hoverAutoHide: snap.config.hoverAutoHide ?? false,
      fullscreenAutoSleep: snap.config.fullscreenAutoSleep ?? true,
      autoRotateCached: snap.config.autoRotateCached ?? false,
      autoRotateIntervalSec: snap.config.autoRotateIntervalSec ?? 30,
      theme: snap.config.theme || 'hkg',
      themeLayout: snap.config.themeLayout || 'classic',
      bgOpacity: Number((snap.config.bgOpacity ?? 0.9).toFixed(2)),
      solidBackground: Boolean(snap.config.solidBackground),
      scalePercent: scale,
      edgeMarginPx: snap.config.edgeMarginPx ?? 16,
      allianceLogoStyle: snap.config.allianceLogoStyle || 'official',
      bilingualFlipIntervalSec: snap.config.bilingualFlipIntervalSec ?? 7,
      codeshareIntervalSec: snap.config.codeshareIntervalSec ?? 4,
      flightSortMode: snap.config.flightSortMode || 'active_priority',
      toastStatuses: snap.config.toastStatuses
        ? { ...DEFAULT_TOAST_STATUSES, ...snap.config.toastStatuses }
        : DEFAULT_TOAST_STATUSES,
      toastMotionMode: snap.config.toastMotionMode || 'pause',
      toastSweepSec: Number((snap.config.toastSweepSec ?? 4.0).toFixed(1)),
      toastPauseSec: Number((snap.config.toastPauseSec ?? 2.5).toFixed(1)),
      sizePreset: snap.config.sizePreset || presetForScale(scale),
      alwaysOnTop: snap.config.alwaysOnTop,
      locked: snap.config.locked,
      autostart: snap.config.autostart,
      skylinkApiKey: snap.config.skylinkApiKey || '',
      variflightMcpKey: snap.config.variflightMcpKey || '',
      apiUrl: snap.config.apiUrl || '',
      apiKey: snap.config.apiKey || '',
      airports: loadedAirports,
    };
  };

  useEffect(() => {
    const load = async () => {
      try {
        const snap = await invoke<SettingsSnapshot>('get_settings_snapshot');
        setCacheSizeBytes(snap.cacheSizeBytes ?? 0);
        setSlQuota(snap.skylinkQuota);
        setSystemPrefersZh(Boolean(snap.systemPrefersZh));
        const nextForm = mapSnapshotToForm(snap);
        setForm(nextForm);
        setSavedFormKey(canonicalFormKey(nextForm));
      } catch {
        showToast(I18N.zh.loadError, true);
      } finally {
        setLoading(false);
      }
    };
    void load();
  }, []);

  const handleCodeQueryChange = (raw: string) => {
    const clean = raw.replace(/[^a-zA-Z]/g, '').toUpperCase().slice(0, 4);
    setCodeQuery(clean);
    if (clean.length === 3 || clean.length === 4) {
      void invoke<AirportSearchResult[]>('search_airports_by_code', { query: clean })
        .then((list) => {
          setCodeResults(list || []);
        })
        .catch(() => {
          setCodeResults([]);
        });
    } else {
      setCodeResults([]);
    }
  };

  const handleSelectSearchResult = (res: AirportSearchResult) => {
    const upper = res.code.toUpperCase();
    if (form.airports.some((a) => a.code.toUpperCase() === upper)) return;
    const item: UserAirport = {
      code: upper,
      nameZh: res.nameZh || `${upper} ${t.defaultZhSuffix}`,
      nameEn: (res.nameEn || `${upper} ${t.defaultEnSuffix}`).toUpperCase(),
      icao: res.icao ? res.icao.toUpperCase() : undefined,
    };
    setForm((f) => ({ ...f, airports: sortAirportsStable([...f.airports, item]) }));
    setCodeQuery('');
    setCodeResults([]);
  };

  const handleRemoveAirport = (code: string) => {
    setForm((f) => {
      if (f.airports.length <= 1) return f;
      const next = sortAirportsStable(f.airports.filter((a) => a.code !== code));
      const nextActive = f.airportCode === code ? next[0].code : f.airportCode;
      return { ...f, airports: next, airportCode: nextActive };
    });
  };

  const handleResetAirports = () => {
    const defaults = sortAirportsStable(defaultAirportsList());
    setForm((f) => ({
      ...f,
      airports: defaults,
      airportCode: defaults.some((a) => a.code === f.airportCode) ? f.airportCode : defaults[0].code,
    }));
    setCodeQuery('');
    setCodeResults([]);
  };

  const handleResetAppearance = () => {
    setForm((f) => ({
      ...f,
      theme: 'hkg',
      themeLayout: 'classic',
      bgOpacity: 0.9,
      solidBackground: false,
      scalePercent: 100,
      sizePreset: 'medium',
      edgeMarginPx: 16,
      allianceLogoStyle: 'official',
    }));
  };

  const handleSave = async () => {
    setSaving(true);
    try {
      const snap = await invoke<SettingsSnapshot>('save_settings', { payload: form });
      setSlQuota(snap.skylinkQuota);
      setCacheSizeBytes(snap.cacheSizeBytes ?? 0);
      setSystemPrefersZh(Boolean(snap.systemPrefersZh));
      const synced = mapSnapshotToForm(snap);
      setForm(synced);
      setSavedFormKey(canonicalFormKey(synced));
      const savedIsZh = synced.uiLang === 'auto' ? snap.systemPrefersZh : synced.uiLang === 'zh';
      showToast(savedIsZh ? I18N.zh.savedToast : I18N.en.savedToast);
    } catch {
      showToast(t.saveError, true);
    } finally {
      setSaving(false);
    }
  };

  const handleTestAlert = async () => {
    try {
      await invoke('test_status_alert');
      showToast(t.testSent);
    } catch {
      showToast(t.saveError, true);
    }
  };

  const handleClearCache = async () => {
    try {
      await invoke('clear_flights_cache');
      setCacheSizeBytes(0);
      showToast(t.cacheCleared);
    } catch {
      showToast(t.clearError, true);
    }
  };

  const handleResetQuota = async () => {
    try {
      const snap = await invoke<SettingsSnapshot>('reset_skylink_quota');
      setSlQuota(snap.skylinkQuota);
      showToast(t.quotaResetOk);
    } catch {
      showToast(t.saveError, true);
    }
  };

  const handleManualRefreshQuota = async () => {
    if (refreshingQuota) return;
    setRefreshingQuota(true);
    try {
      const snap = await invoke<SettingsSnapshot>('manual_refresh_skylink_quota');
      setSlQuota(snap.skylinkQuota);
      setCacheSizeBytes(snap.cacheSizeBytes ?? 0);
      showToast(t.quotaRefreshed);
    } catch {
      showToast(t.saveError, true);
    } finally {
      setRefreshingQuota(false);
    }
  };

  const handleCopyMaskedPath = async () => {
    try {
      await navigator.clipboard.writeText(MASKED_CONFIG_PATH);
      showToast(t.copiedPath);
    } catch {
      showToast(t.openDirError, true);
    }
  };

  const handleOpenConfigDir = async () => {
    try {
      await invoke('open_config_dir');
    } catch {
      showToast(t.openDirError, true);
    }
  };

  const handleOpenRepo = async () => {
    try {
      await invoke('open_repo_url');
    } catch {
      showToast(t.openRepoError, true);
    }
  };

  useEffect(() => {
    const id = window.setInterval(() => {
      setNowSec(Math.floor(Date.now() / 1000));
    }, 30000);
    return () => window.clearInterval(id);
  }, []);

  const hasUpstreamQuota =
    typeof slQuota.limit === 'number' &&
    slQuota.limit > 0 &&
    typeof slQuota.remaining === 'number';
  const slRemaining = hasUpstreamQuota ? Math.max(0, slQuota.remaining!) : Math.max(0, slQuota.monthlyLimit - slQuota.used);
  const slTotal = hasUpstreamQuota ? slQuota.limit! : slQuota.monthlyLimit;
  const slRemainPct = Math.min(100, slTotal > 0 ? (slRemaining / slTotal) * 100 : 0);
  const isRateLimited =
    typeof slQuota.rateLimitedUntil === 'number' && slQuota.rateLimitedUntil > nowSec;
  const resetText = isRateLimited
    ? formatResetCountdown(slQuota.rateLimitedUntil, nowSec, uiIsZh)
    : hasUpstreamQuota
      ? formatResetCountdown(slQuota.resetAt, nowSec, uiIsZh)
      : null;

  const previewTheme = THEME_PREVIEWS[form.theme] || THEME_PREVIEWS.hkg;
  const previewAlpha = form.solidBackground ? 1 : form.bgOpacity;

  return (
    <div className="settings-shell">
      <header className="settings-header">
        <div className="settings-header-title">
          <span className="settings-badge">FIDS</span>
          <h1>{t.title}</h1>
        </div>
        <span className="settings-header-sub">{t.subtitle}</span>
      </header>

      <nav className="settings-tabs" role="tablist">
        {(['general', 'appearance', 'display', 'airports', 'api', 'about'] as SettingsTab[]).map(
          (key) => (
            <button
              key={key}
              type="button"
              role="tab"
              aria-selected={tab === key}
              className={`tab-btn ${tab === key ? 'is-active' : ''}`}
              onClick={() => setTab(key)}
            >
              {t.tabs[key]}
            </button>
          ),
        )}
      </nav>

      <main className="settings-body">
        {loading ? (
          <div className="loading-state">{t.loading}</div>
        ) : (
          <>
            {/* Tab 1: General */}
            {tab === 'general' && (
              <>
                <section className="panel-section">
                  <div className="panel-section-head">
                    <span className="panel-section-title">{t.langSection}</span>
                  </div>
                  <div className="two-col-grid">
                    <div className="field-group">
                      <span className="field-label-row">{t.boardLang}</span>
                      <div className="seg-group">
                        {(
                          [
                            ['auto', t.boardLangAuto],
                            ['zh', t.boardLangZh],
                            ['en', t.boardLangEn],
                          ] as Array<[LangMode, string]>
                        ).map(([val, label]) => (
                          <button
                            key={val}
                            type="button"
                            className={`seg-btn ${form.langMode === val ? 'is-active' : ''}`}
                            onClick={() => setForm((f) => ({ ...f, langMode: val }))}
                          >
                            {label}
                          </button>
                        ))}
                      </div>
                    </div>

                    <div className="field-group">
                      <span className="field-label-row">{t.uiLang}</span>
                      <div className="seg-group">
                        {(
                          [
                            ['auto', t.uiLangAuto],
                            ['zh', t.uiLangZh],
                            ['en', t.uiLangEn],
                          ] as Array<[LangMode, string]>
                        ).map(([val, label]) => (
                          <button
                            key={val}
                            type="button"
                            className={`seg-btn ${form.uiLang === val ? 'is-active' : ''}`}
                            onClick={() => setForm((f) => ({ ...f, uiLang: val }))}
                          >
                            {label}
                          </button>
                        ))}
                      </div>
                    </div>
                  </div>
                </section>

                <section className="panel-section">
                  <div className="panel-section-head">
                    <span className="panel-section-title">{t.displaySection}</span>
                  </div>

                  <div className="two-col-grid">
                    <div className="field-group">
                      <span className="field-label-row">{t.defaultAirport}</span>
                      <AirportSelect
                        airports={form.airports}
                        value={form.airportCode}
                        lang={airportPickerLang}
                        onChange={(code) => setForm((f) => ({ ...f, airportCode: code }))}
                      />
                    </div>

                    <div className="field-group">
                      <span className="field-label-row">{t.defaultMode}</span>
                      <div className="seg-group">
                        {(['departures', 'arrivals'] as BoardMode[]).map((m) => (
                          <button
                            key={m}
                            type="button"
                            className={`seg-btn ${form.mode === m ? 'is-active' : ''}`}
                            onClick={() => setForm((f) => ({ ...f, mode: m }))}
                          >
                            {m === 'departures' ? t.dep : t.arr}
                          </button>
                        ))}
                      </div>
                    </div>
                  </div>

                  <hr className="section-divider" />

                  <div className="toggle-list">
                    <div className="switch-row">
                      <span>{t.lockPos}</span>
                      <button
                        type="button"
                        role="switch"
                        aria-checked={form.locked}
                        className={`switch-btn ${form.locked ? 'is-on' : ''}`}
                        onClick={() => setForm((f) => ({ ...f, locked: !f.locked }))}
                      >
                        <span className="switch-thumb" />
                      </button>
                    </div>

                    <div className="switch-row">
                      <span>{t.hoverAutoHide}</span>
                      <button
                        type="button"
                        role="switch"
                        aria-checked={form.hoverAutoHide}
                        className={`switch-btn ${form.hoverAutoHide ? 'is-on' : ''}`}
                        onClick={() =>
                          setForm((f) => ({ ...f, hoverAutoHide: !f.hoverAutoHide }))
                        }
                      >
                        <span className="switch-thumb" />
                      </button>
                    </div>

                    <div className="switch-row">
                      <span>{t.fullscreenAutoSleep}</span>
                      <button
                        type="button"
                        role="switch"
                        aria-checked={form.fullscreenAutoSleep}
                        className={`switch-btn ${form.fullscreenAutoSleep ? 'is-on' : ''}`}
                        onClick={() =>
                          setForm((f) => ({
                            ...f,
                            fullscreenAutoSleep: !f.fullscreenAutoSleep,
                          }))
                        }
                      >
                        <span className="switch-thumb" />
                      </button>
                    </div>

                    <div className="switch-row">
                      <span>{t.autoRotateCached}</span>
                      <div className="switch-row-actions">
                        <div className="quick-chip-group">
                          {([15, 30, 60] as const).map((sec) => (
                            <button
                              key={sec}
                              type="button"
                              disabled={!form.autoRotateCached}
                              className={`quick-chip-btn ${
                                form.autoRotateIntervalSec === sec ? 'is-active' : ''
                              }`}
                              onClick={() =>
                                setForm((f) => ({ ...f, autoRotateIntervalSec: sec }))
                              }
                            >
                              {sec}s
                            </button>
                          ))}
                        </div>
                        <button
                          type="button"
                          role="switch"
                          aria-checked={form.autoRotateCached}
                          className={`switch-btn ${form.autoRotateCached ? 'is-on' : ''}`}
                          onClick={() =>
                            setForm((f) => ({
                              ...f,
                              autoRotateCached: !f.autoRotateCached,
                            }))
                          }
                        >
                          <span className="switch-thumb" />
                        </button>
                      </div>
                    </div>

                    <div className="switch-row">
                      <span>{t.autostart}</span>
                      <button
                        type="button"
                        role="switch"
                        aria-checked={form.autostart}
                        className={`switch-btn ${form.autostart ? 'is-on' : ''}`}
                        onClick={() => setForm((f) => ({ ...f, autostart: !f.autostart }))}
                      >
                        <span className="switch-thumb" />
                      </button>
                    </div>
                  </div>
                </section>
              </>
            )}

            {/* Tab 2: Appearance */}
            {tab === 'appearance' && (
              <>
                <div className="theme-preview-bar">
                  <div
                    className="preview-top"
                    style={{ background: previewTheme.topBg, color: previewTheme.topFg }}
                  >
                    <span>DEP</span>
                    <span>{t.themes[form.theme].name}</span>
                    <span>LIVE</span>
                  </div>
                  <div
                    className="preview-row"
                    style={{
                      background: `rgba(${previewTheme.rowRgb}, ${previewAlpha})`,
                      color: previewTheme.text,
                    }}
                  >
                    <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                      <span>18:30</span>
                      {form.allianceLogoStyle !== 'hidden' && (
                        <img
                          src={starAllianceIcon}
                          alt=""
                          width={12}
                          height={12}
                          className={form.allianceLogoStyle === 'mono' ? 'preview-mono' : ''}
                        />
                      )}
                      <span>CA 1312</span>
                    </span>
                    <span
                      className="preview-ter"
                      style={{ background: previewTheme.terBg, color: previewTheme.terFg }}
                    >
                      T3
                    </span>
                    <span>{uiIsZh ? '北京首都' : 'BEIJING'}</span>
                    <span
                      className="preview-status"
                      style={{ background: previewTheme.badgeBg }}
                    >
                      {uiIsZh ? '正在登机' : 'BOARDING'}
                    </span>
                  </div>
                </div>

                <section className="panel-section">
                  <div className="panel-section-head">
                    <span className="panel-section-title">{t.themeSection}</span>
                  </div>
                  <div className="theme-grid">
                    {(['hkg', 'hnd', 'fra', 'oled'] as ThemeId[]).map((id) => (
                      <button
                        key={id}
                        type="button"
                        className={`theme-card ${form.theme === id ? 'is-active' : ''}`}
                        onClick={() => setForm((f) => ({ ...f, theme: id }))}
                      >
                        <span className="theme-swatches">
                          {THEME_PREVIEWS[id].swatches.map((color, idx) => (
                            <span
                              key={idx}
                              className="swatch-dot"
                              style={{ background: color }}
                            />
                          ))}
                        </span>
                        <span className="theme-card-meta">
                          <span className="theme-card-name">{t.themes[id].name}</span>
                          <span className="theme-card-desc">{t.themes[id].desc}</span>
                        </span>
                      </button>
                    ))}
                  </div>
                  <div className="field-group">
                    <span className="field-label-row">{t.layoutLabel}</span>
                    <div className="seg-group">
                      {(['classic', 'split-flap', 'atc'] as ThemeLayout[]).map((ly) => (
                        <button
                          key={ly}
                          type="button"
                          className={`seg-btn ${form.themeLayout === ly ? 'is-active' : ''}`}
                          onClick={() => setForm((f) => ({ ...f, themeLayout: ly }))}
                        >
                          {t.layouts[ly]}
                        </button>
                      ))}
                    </div>
                  </div>
                </section>

                <section className="panel-section">
                  <div className="panel-section-head">
                    <span className="panel-section-title">{t.materialSection}</span>
                    <button
                      type="button"
                      className="mini-link-btn"
                      onClick={handleResetAppearance}
                    >
                      {t.resetAppearance}
                    </button>
                  </div>

                  <div className="switch-row">
                    <span>{t.solidBg}</span>
                    <button
                      type="button"
                      role="switch"
                      aria-checked={form.solidBackground}
                      className={`switch-btn ${form.solidBackground ? 'is-on' : ''}`}
                      onClick={() =>
                        setForm((f) => ({ ...f, solidBackground: !f.solidBackground }))
                      }
                    >
                      <span className="switch-thumb" />
                    </button>
                  </div>

                  <div className={`field-group ${form.solidBackground ? 'is-disabled' : ''}`}>
                    <div className="field-label-row">
                      <span>{t.bgOpacity}</span>
                      <span className="field-val">
                        {form.solidBackground ? '100%' : `${Math.round(form.bgOpacity * 100)}%`}
                      </span>
                    </div>
                    <input
                      type="range"
                      className="fids-range"
                      min={60}
                      max={100}
                      step={1}
                      disabled={form.solidBackground}
                      value={form.solidBackground ? 100 : Math.round(form.bgOpacity * 100)}
                      onChange={(e) =>
                        setForm((f) => ({
                          ...f,
                          bgOpacity: Number(e.target.value) / 100,
                        }))
                      }
                    />
                  </div>

                  <div className="field-group">
                    <div className="field-label-row">
                      <span>{t.scaleLabel}</span>
                      <span className="field-val">{form.scalePercent}%</span>
                    </div>
                    <div className="slider-row">
                      <input
                        type="range"
                        className="fids-range"
                        min={75}
                        max={150}
                        step={1}
                        value={form.scalePercent}
                        onChange={(e) => {
                          const v = Number(e.target.value);
                          setForm((f) => ({
                            ...f,
                            scalePercent: v,
                            sizePreset: presetForScale(v),
                          }));
                        }}
                      />
                      <div className="quick-chip-group">
                        {(
                          [
                            [85, t.scaleSmall],
                            [100, t.scaleMed],
                            [120, t.scaleLarge],
                          ] as Array<[number, string]>
                        ).map(([val, label]) => (
                          <button
                            key={val}
                            type="button"
                            className={`quick-chip-btn ${form.scalePercent === val ? 'is-active' : ''}`}
                            onClick={() =>
                              setForm((f) => ({
                                ...f,
                                scalePercent: val,
                                sizePreset: presetForScale(val),
                              }))
                            }
                          >
                            {label}
                          </button>
                        ))}
                      </div>
                    </div>
                  </div>

                  <div className="two-col-grid">
                    <div className="field-group">
                      <div className="field-label-row">
                        <span>{t.edgeMargin}</span>
                        <span className="field-val">{form.edgeMarginPx}px</span>
                      </div>
                      <input
                        type="range"
                        className="fids-range"
                        min={0}
                        max={32}
                        step={1}
                        value={form.edgeMarginPx}
                        onChange={(e) =>
                          setForm((f) => ({ ...f, edgeMarginPx: Number(e.target.value) }))
                        }
                      />
                    </div>

                    <div className="field-group">
                      <span className="field-label-row">{t.logoStyle}</span>
                      <div className="seg-group">
                        {(
                          [
                            ['official', t.logoOfficial],
                            ['mono', t.logoMono],
                            ['hidden', t.logoHidden],
                          ] as Array<[AllianceLogoStyle, string]>
                        ).map(([val, label]) => (
                          <button
                            key={val}
                            type="button"
                            className={`seg-btn ${form.allianceLogoStyle === val ? 'is-active' : ''}`}
                            onClick={() => setForm((f) => ({ ...f, allianceLogoStyle: val }))}
                          >
                            {label}
                          </button>
                        ))}
                      </div>
                    </div>
                  </div>

                  <div className="field-group">
                    <span className="field-label-row">{t.windowLayer}</span>
                    <div className="seg-group">
                      <button
                        type="button"
                        className={`seg-btn ${!form.alwaysOnTop ? 'is-active' : ''}`}
                        onClick={() => setForm((f) => ({ ...f, alwaysOnTop: false }))}
                      >
                        {t.layerBottom}
                      </button>
                      <button
                        type="button"
                        className={`seg-btn ${form.alwaysOnTop ? 'is-active' : ''}`}
                        onClick={() => setForm((f) => ({ ...f, alwaysOnTop: true }))}
                      >
                        {t.layerTop}
                      </button>
                    </div>
                  </div>
                </section>
              </>
            )}

            {/* Tab 3: Display Rhythm & Ticker */}
            {tab === 'display' && (
              <>
                <section className="panel-section">
                  <div className="panel-section-head">
                    <span className="panel-section-title">{t.rhythmSection}</span>
                  </div>

                  <div className={`field-group ${form.langMode !== 'auto' ? 'is-disabled' : ''}`}>
                    <div className="field-label-row">
                      <span>{t.flipInterval}</span>
                      <span className="field-val">{form.bilingualFlipIntervalSec}s</span>
                    </div>
                    <input
                      type="range"
                      className="fids-range"
                      min={3}
                      max={30}
                      step={1}
                      disabled={form.langMode !== 'auto'}
                      value={form.bilingualFlipIntervalSec}
                      onChange={(e) =>
                        setForm((f) => ({
                          ...f,
                          bilingualFlipIntervalSec: Number(e.target.value),
                        }))
                      }
                    />
                  </div>

                  <div className="field-group">
                    <div className="field-label-row">
                      <span>{t.codeshareInterval}</span>
                      <span className="field-val">
                        {form.codeshareIntervalSec === 0
                          ? t.offLabel
                          : `${form.codeshareIntervalSec}s`}
                      </span>
                    </div>
                    <input
                      type="range"
                      className="fids-range"
                      min={1}
                      max={15}
                      step={1}
                      value={form.codeshareIntervalSec === 0 ? 1 : form.codeshareIntervalSec}
                      onChange={(e) => {
                        const v = Number(e.target.value);
                        setForm((f) => ({ ...f, codeshareIntervalSec: v <= 1 ? 0 : v }));
                      }}
                    />
                  </div>

                  <div className="field-group">
                    <span className="field-label-row">{t.sortMode}</span>
                    <div className="seg-group">
                      {(
                        [
                          ['active_priority', t.sortActive],
                          ['chronological', t.sortChrono],
                        ] as Array<[FlightSortMode, string]>
                      ).map(([val, label]) => (
                        <button
                          key={val}
                          type="button"
                          className={`seg-btn ${form.flightSortMode === val ? 'is-active' : ''}`}
                          onClick={() => setForm((f) => ({ ...f, flightSortMode: val }))}
                        >
                          {label}
                        </button>
                      ))}
                    </div>
                  </div>
                </section>

                <section className="panel-section">
                  <div className="panel-section-head">
                    <span className="panel-section-title">{t.toastSection}</span>
                    <div className="switch-row-actions">
                      <button
                        type="button"
                        className="inline-test-btn"
                        onClick={() => void handleTestAlert()}
                      >
                        {t.testAlert}
                      </button>
                      <button
                        type="button"
                        role="switch"
                        aria-checked={form.statusAlerts}
                        className={`switch-btn ${form.statusAlerts ? 'is-on' : ''}`}
                        onClick={() => setForm((f) => ({ ...f, statusAlerts: !f.statusAlerts }))}
                      >
                        <span className="switch-thumb" />
                      </button>
                    </div>
                  </div>

                  <div className={`field-group ${!form.statusAlerts ? 'is-disabled' : ''}`}>
                    <div className="status-check-grid">
                      {(
                        [
                          ['boarding', t.toastStatuses.boarding, '#00d964'],
                          ['finalCall', t.toastStatuses.finalCall, '#facc15'],
                          ['gateClosed', t.toastStatuses.gateClosed, '#f97316'],
                          ['departed', t.toastStatuses.departed, '#38bdf8'],
                        ] as Array<[keyof ToastStatuses, string, string]>
                      ).map(([key, label, color]) => {
                        const on = form.toastStatuses[key];
                        return (
                          <button
                            key={key}
                            type="button"
                            disabled={!form.statusAlerts}
                            className={`status-chip ${on ? 'is-on' : ''}`}
                            style={{ '--chip-color': color } as React.CSSProperties}
                            onClick={() =>
                              setForm((f) => ({
                                ...f,
                                toastStatuses: { ...f.toastStatuses, [key]: !f.toastStatuses[key] },
                              }))
                            }
                          >
                            <span className="status-chip-dot" />
                            <span>{label}</span>
                          </button>
                        );
                      })}
                    </div>
                  </div>

                  <div className={`field-group ${!form.statusAlerts ? 'is-disabled' : ''}`}>
                    <span className="field-label-row">{t.toastMotion}</span>
                    <div className="seg-group">
                      {(
                        [
                          ['pause', t.motionPause],
                          ['marquee', t.motionMarquee],
                        ] as Array<[ToastMotionMode, string]>
                      ).map(([val, label]) => (
                        <button
                          key={val}
                          type="button"
                          disabled={!form.statusAlerts}
                          className={`seg-btn ${form.toastMotionMode === val ? 'is-active' : ''}`}
                          onClick={() => setForm((f) => ({ ...f, toastMotionMode: val }))}
                        >
                          {label}
                        </button>
                      ))}
                    </div>
                  </div>

                  <div className="two-col-grid">
                    <div className={`field-group ${!form.statusAlerts ? 'is-disabled' : ''}`}>
                      <div className="field-label-row">
                        <span>{t.toastSweep}</span>
                        <span className="field-val">{form.toastSweepSec.toFixed(1)}s</span>
                      </div>
                      <input
                        type="range"
                        className="fids-range"
                        min={2.0}
                        max={12.0}
                        step={0.5}
                        disabled={!form.statusAlerts}
                        value={form.toastSweepSec}
                        onChange={(e) =>
                          setForm((f) => ({ ...f, toastSweepSec: Number(e.target.value) }))
                        }
                      />
                    </div>

                    <div
                      className={`field-group ${
                        !form.statusAlerts || form.toastMotionMode === 'marquee' ? 'is-disabled' : ''
                      }`}
                    >
                      <div className="field-label-row">
                        <span>{t.toastPause}</span>
                        <span className="field-val">
                          {form.toastMotionMode === 'marquee'
                            ? '-'
                            : `${form.toastPauseSec.toFixed(1)}s`}
                        </span>
                      </div>
                      <input
                        type="range"
                        className="fids-range"
                        min={1.0}
                        max={6.0}
                        step={0.5}
                        disabled={!form.statusAlerts || form.toastMotionMode === 'marquee'}
                        value={form.toastPauseSec}
                        onChange={(e) =>
                          setForm((f) => ({ ...f, toastPauseSec: Number(e.target.value) }))
                        }
                      />
                    </div>
                  </div>
                </section>
              </>
            )}

            {/* Tab 4: Airports */}
            {tab === 'airports' && (
              <>
                <section className="panel-section">
                  <div className="panel-section-head">
                    <span className="panel-section-title">
                      {t.airportsTitle(form.airports.length)}
                    </span>
                    <button
                      type="button"
                      className="mini-link-btn"
                      onClick={handleResetAirports}
                    >
                      {t.resetAirports}
                    </button>
                  </div>

                  <div className="airport-chip-grid">
                    {sortAirportsStable(form.airports).map((ap) => (
                      <div key={ap.code} className="airport-chip">
                        <span className="airport-chip-code">{ap.code}</span>
                        <span className="airport-chip-name">
                          {formatAirportOptionLabel(ap, airportPickerLang).replace(/^[A-Z]{3}\s*·\s*/, '')}
                        </span>
                        {ap.icao && <span className="airport-chip-icao">{ap.icao}</span>}
                        <button
                          type="button"
                          className="airport-chip-del"
                          aria-label={`Delete ${ap.code}`}
                          disabled={form.airports.length <= 1}
                          onClick={() => handleRemoveAirport(ap.code)}
                        >
                          ×
                        </button>
                      </div>
                    ))}
                  </div>
                </section>

                <section className="panel-section">
                  <div className="panel-section-head">
                    <span className="panel-section-title">{t.addAirportTitle}</span>
                  </div>

                  <div className="code-search-wrap">
                    <input
                      className="text-input"
                      type="text"
                      maxLength={4}
                      placeholder={t.codeSearchPh}
                      value={codeQuery}
                      onChange={(e) => handleCodeQueryChange(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter' && codeResults.length > 0) {
                          const firstFree = codeResults.find(
                            (r) =>
                              !form.airports.some(
                                (a) => a.code.toUpperCase() === r.code.toUpperCase(),
                              ),
                          );
                          if (firstFree) handleSelectSearchResult(firstFree);
                        }
                      }}
                    />
                    {(codeQuery.length === 3 || codeQuery.length === 4) && (
                      <div className="code-search-dropdown" role="listbox">
                        {codeResults.length === 0 ? (
                          <div className="code-search-empty">{t.noCodeMatch}</div>
                        ) : (
                          codeResults.map((res) => {
                            const added = form.airports.some(
                              (a) => a.code.toUpperCase() === res.code.toUpperCase(),
                            );
                            return (
                              <button
                                key={res.code}
                                type="button"
                                role="option"
                                aria-selected={added}
                                disabled={added}
                                className="code-search-item"
                                onClick={() => handleSelectSearchResult(res)}
                              >
                                <span className="code-search-main">
                                  <span className="code-search-codes">
                                    {res.code}
                                    {res.icao ? ` / ${res.icao}` : ''}
                                  </span>
                                  <span>
                                    · {res.nameZh} · {res.nameEn}
                                  </span>
                                </span>
                                {added && (
                                  <span className="code-search-badge">{t.alreadyAdded}</span>
                                )}
                              </button>
                            );
                          })
                        )}
                      </div>
                    )}
                  </div>
                </section>
              </>
            )}

            {/* Tab 5: Data Source (SkyLink only, tight top spacing, discreet manual refresh) */}
            {tab === 'api' && (
              <section className="panel-section data-card">
                <div className="panel-section-head">
                  <span className="panel-section-title">{t.sourcesTitle}</span>
                  <div className="quota-actions-right">
                    <button
                      type="button"
                      className="refresh-quota-btn"
                      disabled={refreshingQuota}
                      onClick={() => void handleManualRefreshQuota()}
                    >
                      <RefreshIcon spinning={refreshingQuota} />
                      <span>{refreshingQuota ? t.refreshingQuota : t.refreshQuota}</span>
                    </button>
                  </div>
                </div>

                <div className="field-group">
                  <div className="field-label-row">
                    <span>SkyLink API Key</span>
                  </div>
                  <div className="secret-input-wrap">
                    <input
                      className="text-input"
                      type={showSkyKey ? 'text' : 'password'}
                      value={form.skylinkApiKey}
                      placeholder={t.skylinkPh}
                      onChange={(e) => setForm((f) => ({ ...f, skylinkApiKey: e.target.value }))}
                    />
                    <button
                      type="button"
                      className="eye-btn"
                      aria-label="Toggle SkyLink API Key visibility"
                      onClick={() => setShowSkyKey((v) => !v)}
                    >
                      <EyeIcon visible={showSkyKey} />
                    </button>
                  </div>
                  <div className="quota-block">
                    <div className="quota-meta">
                      <span className="quota-meta-left">
                        <span className={isRateLimited ? 'quota-status-limited' : ''}>
                          {isRateLimited
                            ? hasUpstreamQuota
                              ? t.rateLimitedWithRem(slRemaining, slTotal)
                              : t.rateLimitedLabel
                            : hasUpstreamQuota
                              ? t.remainingLabel(slRemaining, slTotal)
                              : t.localRemaining(slRemaining, slTotal)}
                        </span>
                        <button
                          type="button"
                          className="quota-reset-btn"
                          onClick={() => void handleResetQuota()}
                        >
                          {t.resetQuota}
                        </button>
                      </span>
                      <span className="quota-reset-text">
                        {resetText ?? `${slRemainPct.toFixed(0)}%`}
                      </span>
                    </div>
                    <div className="quota-track">
                      <div
                        className={
                          isRateLimited
                            ? 'quota-fill is-danger'
                            : remainingFillClass(slRemaining, slTotal)
                        }
                        style={{ width: `${slRemainPct}%` }}
                      />
                    </div>
                  </div>
                </div>
              </section>
            )}

            {/* Tab 6: About & Maintenance */}
            {tab === 'about' && (
              <div className="data-tab-stack">
                <section className="panel-section data-card">
                  <div className="panel-section-head">
                    <span className="panel-section-title">{t.aboutTitle}</span>
                  </div>
                  <div className="about-compact-bar">
                    <div className="about-title-row">
                      <span className="about-name">Airport FIDS Widget</span>
                      <span className="about-ver">v1.0.0 · MIT</span>
                    </div>
                    <button
                      type="button"
                      className="github-btn"
                      onClick={() => void handleOpenRepo()}
                    >
                      <GitHubIcon />
                      <span>{t.github}</span>
                    </button>
                  </div>
                </section>

                <section className="panel-section data-card">
                  <div className="panel-section-head">
                    <span className="panel-section-title">{t.maintTitle}</span>
                  </div>
                  <div className="action-row">
                    <button
                      type="button"
                      className="ghost-btn is-amber"
                      onClick={() => void handleClearCache()}
                    >
                      {t.clearCache(formatBytes(cacheSizeBytes))}
                    </button>
                    <button
                      type="button"
                      className="ghost-btn"
                      onClick={() => void handleOpenConfigDir()}
                    >
                      {t.openConfig}
                    </button>
                  </div>
                  <div className="masked-path-row">
                    <span className="masked-path-text">{MASKED_CONFIG_PATH}</span>
                    <button
                      type="button"
                      className="copy-path-btn"
                      onClick={() => void handleCopyMaskedPath()}
                    >
                      {t.copyPath}
                    </button>
                  </div>
                </section>
              </div>
            )}
          </>
        )}
      </main>

      <footer className="settings-footer">
        <span
          className={`footer-status ${
            statusMsg?.isError
              ? 'is-error'
              : statusMsg
                ? ''
                : isDirty
                  ? 'is-dirty'
                  : 'is-synced'
          }`}
        >
          {statusMsg ? statusMsg.text : isDirty ? t.unsaved : t.synced}
        </span>
        <button
          type="button"
          className={`save-btn ${isDirty ? 'is-dirty' : ''}`}
          disabled={loading || saving}
          onClick={() => void handleSave()}
        >
          {saving ? t.saving : t.saveBtn}
        </button>
      </footer>
    </div>
  );
}
