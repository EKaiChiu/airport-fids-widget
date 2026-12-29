export type FlightStatus =
  | 'boarding'
  | 'final_call'
  | 'gate_closed'
  | 'departed'
  | 'landing'
  | 'arrived'
  | 'delayed'
  | 'cancelled'
  | 'scheduled'
  | 'est'
  | 'none';
export type BoardMode = 'departures' | 'arrivals';
export type LangMode = 'auto' | 'zh' | 'en';
export type SizePreset = 'small' | 'medium' | 'large' | 'custom';
export type ThemeId = 'hkg' | 'hnd' | 'fra' | 'oled';
export type ThemeLayout = 'classic' | 'split-flap' | 'atc';
export type AllianceLogoStyle = 'official' | 'mono' | 'hidden';

export interface AirportSearchResult {
  code: string;
  icao?: string | null;
  nameZh: string;
  nameEn: string;
}
export type FlightSortMode = 'active_priority' | 'chronological';
export type ToastMotionMode = 'pause' | 'marquee';

export interface ToastStatuses {
  boarding: boolean;
  finalCall: boolean;
  gateClosed: boolean;
  departed: boolean;
}
export type DisplayLang = 'zh' | 'en';
export type CornerPosition = 'top_left' | 'top_right' | 'bottom_left' | 'bottom_right';

export interface FlightItem {
  time: string;
  airline: string;
  color: string;
  flightNo: string;
  flightNos?: string[];
  dest: string;
  destEn: string;
  terminal: string;
  gate: string;
  status: FlightStatus;
  statusText: string;
  statusTextEn: string;
}

export interface FlightsResponse {
  items: FlightItem[];
  source: 'live' | 'cache' | 'sim' | 'mock';
  updatedAt: number;
  notice?: string | null;
}

export interface UserAirport {
  code: string;
  nameZh: string;
  nameEn: string;
  icao?: string | null;
}

export interface AppConfig {
  airportCode: string;
  airportName: string;
  airportNameEn: string;
  mode: BoardMode;
  langMode: LangMode;
  uiLang?: LangMode;
  statusAlerts?: boolean;
  hoverAutoHide?: boolean;
  fullscreenAutoSleep?: boolean;
  autoRotateCached?: boolean;
  autoRotateIntervalSec?: number;
  theme?: ThemeId;
  themeLayout?: ThemeLayout;
  bgOpacity?: number;
  solidBackground?: boolean;
  scalePercent?: number;
  edgeMarginPx?: number;
  allianceLogoStyle?: AllianceLogoStyle;
  bilingualFlipIntervalSec?: number;
  codeshareIntervalSec?: number;
  flightSortMode?: FlightSortMode;
  toastStatuses?: ToastStatuses;
  toastMotionMode?: ToastMotionMode;
  toastSweepSec?: number;
  toastPauseSec?: number;
  sizePreset?: SizePreset;
  alwaysOnTop: boolean;
  locked: boolean;
  corner: CornerPosition;
  x?: number | null;
  y?: number | null;
  apiUrl?: string | null;
  apiKey?: string | null;
  variflightMcpKey?: string;
  skylinkApiKey?: string;
  airports?: UserAirport[];
  autostart: boolean;
}

export interface SkylinkQuotaInfo {
  month: string;
  used: number;
  monthlyLimit: number;
  limit?: number | null;
  remaining?: number | null;
  resetAt?: number | null;
  rateLimitedUntil?: number | null;
  syncedAt?: number | null;
}

export interface VariflightQuotaInfo {
  month: string;
  used: number;
  monthlyLimit: number;
  dailyDate: string;
  dailyUsed: number;
  dailyLimit: number;
}

export interface SettingsSnapshot {
  config: AppConfig;
  skylinkQuota: SkylinkQuotaInfo;
  variflightQuota: VariflightQuotaInfo;
  configDir: string;
  cacheSizeBytes?: number;
  systemPrefersZh: boolean;
}

export interface SettingsSavePayload {
  airportCode: string;
  mode: BoardMode;
  langMode: LangMode;
  uiLang: LangMode;
  statusAlerts: boolean;
  hoverAutoHide: boolean;
  fullscreenAutoSleep: boolean;
  autoRotateCached: boolean;
  autoRotateIntervalSec: number;
  theme: ThemeId;
  themeLayout: ThemeLayout;
  bgOpacity: number;
  solidBackground: boolean;
  scalePercent: number;
  edgeMarginPx: number;
  allianceLogoStyle: AllianceLogoStyle;
  bilingualFlipIntervalSec: number;
  codeshareIntervalSec: number;
  flightSortMode: FlightSortMode;
  toastStatuses: ToastStatuses;
  toastMotionMode: ToastMotionMode;
  toastSweepSec: number;
  toastPauseSec: number;
  sizePreset: SizePreset;
  alwaysOnTop: boolean;
  locked: boolean;
  autostart: boolean;
  skylinkApiKey: string;
  variflightMcpKey: string;
  apiUrl: string;
  apiKey: string;
  airports: UserAirport[];
}
