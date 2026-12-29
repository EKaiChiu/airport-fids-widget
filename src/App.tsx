import { CSSProperties, useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  AppConfig,
  BoardMode,
  DisplayLang,
  FlightItem,
  FlightsResponse,
  ToastMotionMode,
  ToastStatuses,
} from './types/flight';
import { getLocalMockFlights } from './data/mockFlights';
import { AIRPORT_PRESETS, findAirportPreset, shortAirportLabel } from './data/airports';
import { FlipText } from './components/FlipText';
import { FlightCodeCell } from './components/FlightCodeCell';
import './styles/fids.css';

const MAX_VISIBLE_ROWS = 8;
const ALERT_GAP_MS = 300;
const ALERT_QUEUE_MAX = 4;

const DEFAULT_TOAST_STATUSES: ToastStatuses = {
  boarding: true,
  finalCall: true,
  gateClosed: true,
  departed: true,
};

type AlertKind = 'boarding' | 'final_call' | 'gate_closed' | 'departed' | 'delayed' | 'cancelled';
interface AlertItem {
  id: number;
  kind: AlertKind;
  text: string;
}

const DEFAULT_CONFIG: AppConfig = {
  airportCode: 'HKG',
  airportName: '香港国际机场',
  airportNameEn: "HONG KONG INT'L AIRPORT",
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
  alwaysOnTop: false,
  locked: true,
  corner: 'bottom_right',
  autostart: false,
};

function isTauriEnv(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

function formatDate(date: Date): string {
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, '0');
  const d = String(date.getDate()).padStart(2, '0');
  return `${y}/${m}/${d}`;
}

function formatTimeSec(date: Date): string {
  const hh = String(date.getHours()).padStart(2, '0');
  const mm = String(date.getMinutes()).padStart(2, '0');
  const ss = String(date.getSeconds()).padStart(2, '0');
  return `${hh}:${mm}:${ss}`;
}

function statusClass(status: FlightItem['status']): string {
  switch (status) {
    case 'boarding':
      return 'status-boarding';
    case 'final_call':
      return 'status-final_call';
    case 'gate_closed':
      return 'status-gate_closed';
    case 'departed':
      return 'status-departed';
    case 'landing':
      return 'status-landing';
    case 'arrived':
      return 'status-arrived';
    case 'delayed':
      return 'status-delayed';
    case 'cancelled':
      return 'status-cancelled';
    case 'est':
      return 'status-est';
    case 'none':
      return 'status-none';
    default:
      return 'status-scheduled';
  }
}

function TakeoffIcon() {
  // Official Google Material Icons: ic:baseline-flight-takeoff
  return (
    <svg className="mode-iso-icon" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M2.5 19h19v2h-19zm19.57-9.36c-.21-.8-1.04-1.28-1.84-1.06L14.92 10l-6.9-6.43l-1.93.51l4.14 7.17l-4.97 1.33l-1.97-1.54l-1.45.39l2.59 4.49s7.12-1.9 16.57-4.43c.81-.23 1.28-1.05 1.07-1.85" />
    </svg>
  );
}

function LandingIcon() {
  // Official Google Material Icons: ic:baseline-flight-land
  return (
    <svg className="mode-iso-icon" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M2.5 19h19v2h-19zm16.84-3.15c.8.21 1.62-.26 1.84-1.06c.21-.8-.26-1.62-1.06-1.84l-5.31-1.42l-2.76-9.02L10.12 2v8.28L5.15 8.95l-.93-2.32l-1.45-.39v5.17z" />
    </svg>
  );
}

interface RefreshPayload {
  force?: boolean;
  useVariflight?: boolean;
  onlyIfNotLive?: boolean;
}

/** Isolated 1-second clock component so ticking never re-renders the 8-row flight board. */
function InfoBarClock({ dataSource }: { dataSource: 'live' | 'cache' | 'sim' }) {
  const [now, setNow] = useState<Date>(() => new Date());

  useEffect(() => {
    const timer = window.setInterval(() => {
      setNow(new Date());
    }, 1000);
    return () => window.clearInterval(timer);
  }, []);

  return (
    <div className="hkg-infobar">
      <span className="info-date">{formatDate(now)}</span>
      <div className="info-right">
        <span className="info-clock">{formatTimeSec(now)}</span>
        <span
          className={`info-live ${
            dataSource === 'cache' ? 'is-cache' : dataSource === 'sim' ? 'is-sim' : ''
          }`}
        >
          {dataSource === 'live' ? 'LIVE' : dataSource === 'cache' ? 'CACHE' : 'SIM'}
        </span>
      </div>
    </div>
  );
}

/** Web Animations API top-bar LED ticker supporting smooth center-pause and uniform marquee. */
function TopAlertTicker({
  alert,
  motionMode,
  sweepSec,
  pauseSec,
  onSkip,
  onFinish,
}: {
  alert: AlertItem;
  motionMode: ToastMotionMode;
  sweepSec: number;
  pauseSec: number;
  onSkip: () => void;
  onFinish: () => void;
}) {
  const trackRef = useRef<HTMLDivElement | null>(null);
  const finishRef = useRef(onFinish);
  finishRef.current = onFinish;

  useEffect(() => {
    const el = trackRef.current;
    if (!el) return;

    const clampedSweepMs = Math.max(2, Math.min(12, sweepSec)) * 1000;
    const clampedPauseMs = Math.max(1, Math.min(6, pauseSec)) * 1000;

    let anim: Animation;
    if (motionMode === 'marquee') {
      anim = el.animate(
        [
          { transform: 'translateX(100%)' },
          { transform: 'translateX(-100%)' },
        ],
        {
          duration: clampedSweepMs,
          easing: 'linear',
          fill: 'forwards',
        },
      );
    } else {
      const inMs = clampedSweepMs / 2;
      const outMs = clampedSweepMs / 2;
      const totalMs = inMs + clampedPauseMs + outMs;
      const pauseStart = inMs / totalMs;
      const pauseEnd = (inMs + clampedPauseMs) / totalMs;

      anim = el.animate(
        [
          {
            transform: 'translateX(100%)',
            offset: 0,
            easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
          },
          {
            transform: 'translateX(0%)',
            offset: pauseStart,
            easing: 'linear',
          },
          {
            transform: 'translateX(0%)',
            offset: pauseEnd,
            easing: 'cubic-bezier(0.55, 0, 0.85, 0.35)',
          },
          {
            transform: 'translateX(-100%)',
            offset: 1,
          },
        ],
        {
          duration: totalMs,
          fill: 'forwards',
        },
      );
    }

    let cancelled = false;
    anim.onfinish = () => {
      if (!cancelled) {
        finishRef.current();
      }
    };

    return () => {
      cancelled = true;
      anim.cancel();
    };
  }, [alert.id, motionMode, sweepSec, pauseSec]);

  return (
    <div
      className={`status-alert-banner is-${alert.kind}`}
      role="status"
      aria-live="polite"
      onClick={onSkip}
    >
      <div ref={trackRef} className="status-alert-track">
        <span className="status-alert-dot" />
        <span className="status-alert-text">{alert.text}</span>
      </div>
    </div>
  );
}

export default function App() {
  const [config, setConfig] = useState<AppConfig>(DEFAULT_CONFIG);
  const [booted, setBooted] = useState(false);
  const [flights, setFlights] = useState<FlightItem[]>(() =>
    isTauriEnv() ? [] : getLocalMockFlights('departures').slice(0, MAX_VISIBLE_ROWS),
  );
  const [autoLang, setAutoLang] = useState<DisplayLang>('en');
  const [dataSource, setDataSource] = useState<'live' | 'cache' | 'sim'>('sim');
  const [airportMenuOpen, setAirportMenuOpen] = useState(false);
  const [isSleeping, setIsSleeping] = useState(false);
  const [activeAlert, setActiveAlert] = useState<AlertItem | null>(null);
  const activeAlertRef = useRef<AlertItem | null>(null);
  const alertQueueRef = useRef<AlertItem[]>([]);
  const alertSeqRef = useRef(0);
  const alertGapTimerRef = useRef<number | null>(null);
  const hoverHideTimerRef = useRef<number | null>(null);
  const airportMenuOpenRef = useRef(false);
  const hoverAutoHideRef = useRef(false);
  const lockedRef = useRef(true);
  const isSleepingRef = useRef(false);
  const skipNextAutoFetchRef = useRef(false);
  const toastStatusesRef = useRef<ToastStatuses>(DEFAULT_TOAST_STATUSES);
  activeAlertRef.current = activeAlert;
  airportMenuOpenRef.current = airportMenuOpen;
  hoverAutoHideRef.current = Boolean(config.hoverAutoHide);
  lockedRef.current = config.locked;
  isSleepingRef.current = isSleeping;
  toastStatusesRef.current = config.toastStatuses || DEFAULT_TOAST_STATUSES;
  const prevStatusMapRef = useRef<Map<string, FlightItem['status']>>(new Map());
  const isHoveredRef = useRef(false);
  const reqIdRef = useRef(0);
  const dataSourceRef = useRef<'live' | 'cache' | 'sim'>('sim');
  const statusAlertsRef = useRef(true);
  const effectiveLangRef = useRef<DisplayLang>('en');
  dataSourceRef.current = dataSource;
  statusAlertsRef.current = config.statusAlerts !== false;
  const bannerPressRef = useRef<{ x: number; y: number; active: boolean; dragged: boolean }>({
    x: 0,
    y: 0,
    active: false,
    dragged: false,
  });

  const effectiveLang: DisplayLang =
    config.langMode === 'auto' ? autoLang : config.langMode;
  effectiveLangRef.current = effectiveLang;

  const playNextAlert = useCallback(() => {
    if (alertGapTimerRef.current !== null) {
      window.clearTimeout(alertGapTimerRef.current);
      alertGapTimerRef.current = null;
    }

    const next = alertQueueRef.current.shift() ?? null;
    activeAlertRef.current = next;
    setActiveAlert(next);
  }, []);

  const advanceAfterAlert = useCallback(() => {
    activeAlertRef.current = null;
    setActiveAlert(null);
    if (alertQueueRef.current.length > 0 && alertGapTimerRef.current === null) {
      alertGapTimerRef.current = window.setTimeout(() => {
        alertGapTimerRef.current = null;
        playNextAlert();
      }, ALERT_GAP_MS);
    }
  }, [playNextAlert]);

  const isAlertKindAllowed = useCallback((kind: AlertKind): boolean => {
    if (!statusAlertsRef.current) return false;
    const st = toastStatusesRef.current;
    switch (kind) {
      case 'boarding':
        return st.boarding;
      case 'final_call':
        return st.finalCall;
      case 'gate_closed':
        return st.gateClosed;
      case 'departed':
        return st.departed;
      default:
        return true;
    }
  }, []);

  const enqueueAlert = useCallback(
    (kind: AlertKind, text: string, bypassFilter = false) => {
      if (!bypassFilter && !isAlertKindAllowed(kind)) return;
      alertQueueRef.current.push({
        id: ++alertSeqRef.current,
        kind,
        text,
      });
      while (alertQueueRef.current.length > ALERT_QUEUE_MAX) {
        alertQueueRef.current.shift();
      }
      if (!isSleepingRef.current && !activeAlertRef.current && alertGapTimerRef.current === null) {
        playNextAlert();
      }
    },
    [isAlertKindAllowed, playNextAlert],
  );

  useEffect(() => {
    return () => {
      if (alertGapTimerRef.current !== null) {
        window.clearTimeout(alertGapTimerRef.current);
      }
      if (hoverHideTimerRef.current !== null) {
        window.clearTimeout(hoverHideTimerRef.current);
      }
    };
  }, []);

  useEffect(() => {
    if (airportMenuOpen || !config.hoverAutoHide || !config.locked) {
      if (hoverHideTimerRef.current !== null) {
        window.clearTimeout(hoverHideTimerRef.current);
        hoverHideTimerRef.current = null;
      }
    }
  }, [airportMenuOpen, config.hoverAutoHide, config.locked]);

  const loadFlights = useCallback(
    async (
      airportCode: string,
      mode: BoardMode,
      force = false,
      useVariflight = false,
      cacheOnly = false,
    ) => {
      const reqId = ++reqIdRef.current;

      if (!isTauriEnv()) {
        if (reqId !== reqIdRef.current) return;
        setFlights(getLocalMockFlights(mode).slice(0, MAX_VISIBLE_ROWS));
        setDataSource('sim');
        return;
      }

      try {
        const res = await invoke<FlightsResponse>('fetch_flights', {
          airportCode,
          mode,
          force,
          useVariflight,
          cacheOnly,
        });
        if (reqId !== reqIdRef.current) return;
        const nextItems = res.items.slice(0, MAX_VISIBLE_ROWS);
        // Enqueue top LED ticker alerts ONLY on real status transitions
        if (statusAlertsRef.current && prevStatusMapRef.current.size > 0) {
          for (const it of nextItems) {
            const key = `${airportCode}:${mode}:${it.flightNo}:${it.time}`;
            const oldSt = prevStatusMapRef.current.get(key);
            if (
              oldSt &&
              oldSt !== it.status &&
              (it.status === 'boarding' ||
                it.status === 'final_call' ||
                it.status === 'gate_closed' ||
                it.status === 'departed' ||
                it.status === 'cancelled' ||
                it.status === 'delayed')
            ) {
              const lang = effectiveLangRef.current;
              const dest = lang === 'zh' ? it.dest : it.destEn || it.dest;
              const stTxt = lang === 'zh' ? it.statusText : it.statusTextEn || it.statusText;
              enqueueAlert(it.status, `${it.flightNo} · ${dest} · ${stTxt}`);
            }
          }
        }
        const nextMap = new Map<string, FlightItem['status']>();
        for (const it of nextItems) {
          nextMap.set(`${airportCode}:${mode}:${it.flightNo}:${it.time}`, it.status);
        }
        prevStatusMapRef.current = nextMap;

        setFlights(nextItems);
        setDataSource(res.source === 'live' ? 'live' : res.source === 'cache' ? 'cache' : 'sim');
      } catch {
        if (reqId !== reqIdRef.current) return;
        setFlights(getLocalMockFlights(mode).slice(0, MAX_VISIBLE_ROWS));
        setDataSource('sim');
      }
    },
    [enqueueAlert],
  );

  // 7-second bilingual auto-flip with hover smart pause (and blur reset guard)
  useEffect(() => {
    const resetHover = () => {
      isHoveredRef.current = false;
    };
    window.addEventListener('blur', resetHover);
    return () => window.removeEventListener('blur', resetHover);
  }, []);

  useEffect(() => {
    if (config.langMode !== 'auto' || isSleeping) return;
    const ms = Math.max(3, Math.min(30, config.bilingualFlipIntervalSec ?? 7)) * 1000;
    const timer = window.setInterval(() => {
      if (isHoveredRef.current || isSleepingRef.current) return;
      setAutoLang((prev) => (prev === 'en' ? 'zh' : 'en'));
    }, ms);
    return () => window.clearInterval(timer);
  }, [config.langMode, config.bilingualFlipIntervalSec, isSleeping]);

  // Multi-airport auto-rotation across LOCALLY CACHED airports ONLY (zero upstream API cost)
  useEffect(() => {
    if (!booted || !isTauriEnv() || !config.autoRotateCached || isSleeping) return;
    const intervalMs = Math.max(15, Math.min(60, config.autoRotateIntervalSec ?? 30)) * 1000;

    const timer = window.setInterval(() => {
      if (isHoveredRef.current || airportMenuOpenRef.current || isSleepingRef.current) return;
      void (async () => {
        try {
          const cachedCodes = await invoke<string[]>('get_cached_airports', {
            mode: config.mode,
          });
          if (cachedCodes.length < 2) return;
          const idx = cachedCodes.findIndex(
            (c) => c.toUpperCase() === config.airportCode.toUpperCase(),
          );
          const nextCode = cachedCodes[(idx + 1) % cachedCodes.length];
          const list =
            config.airports && config.airports.length > 0 ? config.airports : AIRPORT_PRESETS;
          const ap =
            list.find((p) => p.code.toUpperCase() === nextCode.toUpperCase()) ||
            findAirportPreset(nextCode);
          if (!ap) return;
          skipNextAutoFetchRef.current = true;
          setConfig((prev) => ({
            ...prev,
            airportCode: ap.code,
            airportName: ap.nameZh,
            airportNameEn: ap.nameEn,
          }));
          void loadFlights(ap.code, config.mode, false, false, true);
        } catch {
          // Silent skip — never trigger upstream network requests during rotation
        }
      })();
    }, intervalMs);

    return () => window.clearInterval(timer);
  }, [
    booted,
    config.autoRotateCached,
    config.autoRotateIntervalSec,
    config.airportCode,
    config.airports,
    config.mode,
    isSleeping,
    loadFlights,
  ]);

  // Initial config + Tauri event listeners (wait for config before first fetch_flights)
  useEffect(() => {
    let active = true;
    const unlisteners: Array<() => void> = [];

    const boot = async () => {
      if (!isTauriEnv()) {
        setBooted(true);
        return;
      }

      try {
        const cfg = await invoke<AppConfig>('get_config');
        if (!active) return;
        setConfig(cfg);
        setBooted(true);

        const unCfg = await listen<AppConfig>('config-updated', (event) => {
          if (!active) return;
          setConfig(event.payload);
        });
        const unRefresh = await listen<boolean | RefreshPayload>('refresh-requested', (event) => {
          if (!active) return;
          const p = event.payload;
          const onlyIfNotLive =
            typeof p === 'object' && p !== null ? Boolean(p.onlyIfNotLive) : false;
          if (onlyIfNotLive && dataSourceRef.current === 'live') {
            return;
          }
          const forcePull = typeof p === 'boolean' ? p : Boolean(p?.force);
          const useVf = typeof p === 'object' && p !== null ? Boolean(p.useVariflight) : false;
          setConfig((prev) => {
            void loadFlights(prev.airportCode, prev.mode, forcePull, useVf);
            return prev;
          });
        });

        const unTestAlert = await listen('status-alert-test', () => {
          if (!active) return;
          const lang = effectiveLangRef.current;
          enqueueAlert(
            'final_call',
            lang === 'zh' ? 'CX 673 · 巴黎 · 催促登机' : 'CX 673 · PARIS · FINAL CALL',
            true,
          );
        });

        const unFsSleep = await listen<boolean>('fullscreen-sleep-changed', (event) => {
          if (!active) return;
          const sleeping = Boolean(event.payload);
          setIsSleeping(sleeping);
          if (!sleeping && !activeAlertRef.current && alertQueueRef.current.length > 0) {
            playNextAlert();
          }
        });

        unlisteners.push(unCfg, unRefresh, unTestAlert, unFsSleep);
      } catch {
        if (active) setBooted(true);
      }
    };

    void boot();

    return () => {
      active = false;
      unlisteners.forEach((fn) => fn());
    };
  }, [enqueueAlert, loadFlights]);

  useEffect(() => {
    if (!booted) return;
    if (skipNextAutoFetchRef.current) {
      skipNextAutoFetchRef.current = false;
      return;
    }
    void loadFlights(config.airportCode, config.mode, false, false, false);
  }, [booted, config.airportCode, config.mode, loadFlights]);

  useEffect(() => {
    if (!booted) return;
    // Zero background network polling! Every 45s we simply ask Rust to re-slice
    // the in-memory hot cache and advance the civil aviation state machine.
    const localTickTimer = window.setInterval(() => {
      void loadFlights(config.airportCode, config.mode, false, false);
    }, 45000);
    return () => window.clearInterval(localTickTimer);
  }, [booted, config.airportCode, config.mode, loadFlights]);

  // Close airport dropdown on Escape key
  useEffect(() => {
    if (!airportMenuOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setAirportMenuOpen(false);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [airportMenuOpen]);

  const handleSetMode = async (nextMode: BoardMode) => {
    setAirportMenuOpen(false);
    if (nextMode === config.mode) return;
    if (!isTauriEnv()) {
      setConfig((prev) => ({ ...prev, mode: nextMode }));
      return;
    }
    const updated = await invoke<AppConfig>('set_mode', { mode: nextMode });
    setConfig(updated);
  };

  const airportList =
    config.airports && config.airports.length > 0 ? config.airports : AIRPORT_PRESETS;

  const handleSelectAirport = async (code: string) => {
    setAirportMenuOpen(false);
    if (code.toUpperCase() === config.airportCode.toUpperCase()) return;
    if (!isTauriEnv()) {
      const preset =
        airportList.find((p) => p.code.toUpperCase() === code.toUpperCase()) ||
        findAirportPreset(code);
      if (preset) {
        setConfig((prev) => ({
          ...prev,
          airportCode: preset.code,
          airportName: preset.nameZh,
          airportNameEn: preset.nameEn,
        }));
      }
      return;
    }
    const updated = await invoke<AppConfig>('set_airport', { code });
    setConfig(updated);
  };

  const handleBannerPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    bannerPressRef.current = { x: e.clientX, y: e.clientY, active: true, dragged: false };
    e.currentTarget.setPointerCapture(e.pointerId);
  };

  const handleBannerPointerMove = async (e: React.PointerEvent<HTMLDivElement>) => {
    const st = bannerPressRef.current;
    if (!st.active || st.dragged) return;
    const dist = Math.hypot(e.clientX - st.x, e.clientY - st.y);
    if (dist < 4) return;

    st.dragged = true;
    setAirportMenuOpen(false);
    if (config.locked || !isTauriEnv()) return;

    try {
      st.active = false;
      e.currentTarget.releasePointerCapture(e.pointerId);
      await getCurrentWindow().startDragging();
      await invoke('snap_if_near_edge');
    } catch {
      // Ignore drag cancellation errors
    }
  };

  const handleBannerPointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    const st = bannerPressRef.current;
    if (!st.active) return;
    const dist = Math.hypot(e.clientX - st.x, e.clientY - st.y);
    st.active = false;
    try {
      e.currentTarget.releasePointerCapture(e.pointerId);
    } catch {
      // Ignore capture errors
    }
    if (!st.dragged && dist < 4) {
      setAirportMenuOpen((open) => !open);
    }
  };

  const handleBannerPointerCancel = () => {
    bannerPressRef.current.active = false;
  };

  const handleHeaderMouseDown = async (e: React.MouseEvent<HTMLElement>) => {
    if (e.button !== 0 || e.detail >= 2 || config.locked) return;
    const target = e.target as HTMLElement;
    if (target.closest('button') || target.closest('.top-airport-banner')) return;
    if (!isTauriEnv()) return;

    try {
      await getCurrentWindow().startDragging();
      await invoke('snap_if_near_edge');
    } catch {
      // Ignore drag cancellation errors
    }
  };

  const isDep = config.mode === 'departures';
  const activeTheme = config.theme || 'hkg';
  const activeLayout = config.themeLayout || 'classic';
  const activeLogoStyle = config.allianceLogoStyle || 'official';
  const effectiveOpacity = config.solidBackground
    ? 1
    : Math.max(0.6, Math.min(1, config.bgOpacity ?? 0.9));
  const shellStyle = { '--bg-opacity': effectiveOpacity } as CSSProperties;

  return (
    <div
      data-theme={activeTheme}
      data-layout={activeLayout}
      data-sleeping={isSleeping ? 'true' : 'false'}
      data-logo-style={activeLogoStyle}
      style={shellStyle}
      className={`hkg-shell ${config.solidBackground ? 'is-solid' : ''}`}
      onMouseEnter={() => {
        isHoveredRef.current = true;
        if (hoverHideTimerRef.current !== null) {
          window.clearTimeout(hoverHideTimerRef.current);
          hoverHideTimerRef.current = null;
        }
        if (
          isTauriEnv() &&
          hoverAutoHideRef.current &&
          lockedRef.current &&
          !airportMenuOpenRef.current
        ) {
          hoverHideTimerRef.current = window.setTimeout(() => {
            hoverHideTimerRef.current = null;
            if (
              isHoveredRef.current &&
              hoverAutoHideRef.current &&
              lockedRef.current &&
              !airportMenuOpenRef.current
            ) {
              void invoke<boolean>('trigger_hover_hide')
                .then((didHide) => {
                  if (didHide) {
                    // Reset hover flag because SW_HIDE may skip WebView2 mouseleave
                    isHoveredRef.current = false;
                  }
                })
                .catch(() => {});
            }
          }, 180);
        }
      }}
      onMouseLeave={() => {
        isHoveredRef.current = false;
        if (hoverHideTimerRef.current !== null) {
          window.clearTimeout(hoverHideTimerRef.current);
          hoverHideTimerRef.current = null;
        }
      }}
    >
      {/* Layer 1: Top 3-segment bar (28px) */}
      <header
        className={`hkg-topbar ${config.locked ? '' : 'is-unlocked'}`}
        onMouseDown={handleHeaderMouseDown}
      >
        <button
          type="button"
          className={`top-mode-btn is-dep ${isDep ? 'is-active' : ''}`}
          aria-label="出发"
          onClick={() => handleSetMode('departures')}
        >
          <TakeoffIcon />
        </button>

        <div
          className={`top-airport-banner ${airportMenuOpen ? 'is-open' : ''}`}
          role="button"
          tabIndex={0}
          aria-haspopup="listbox"
          aria-expanded={airportMenuOpen}
          aria-label="选择机场"
          onPointerDown={handleBannerPointerDown}
          onPointerMove={handleBannerPointerMove}
          onPointerUp={handleBannerPointerUp}
          onPointerCancel={handleBannerPointerCancel}
          onKeyDown={(e) => {
            if (e.key === 'Enter' || e.key === ' ') {
              e.preventDefault();
              setAirportMenuOpen((open) => !open);
            }
          }}
        >
          <FlipText
            zh={config.airportName}
            en={config.airportNameEn}
            lang={effectiveLang}
            rowIndex={0}
          />
          <svg
            className={`banner-chevron ${airportMenuOpen ? 'is-open' : ''}`}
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
        </div>

        <button
          type="button"
          className={`top-mode-btn is-arr ${!isDep ? 'is-active' : ''}`}
          aria-label="到达"
          onClick={() => handleSetMode('arrivals')}
        >
          <LandingIcon />
        </button>
      </header>

      {/* Solid opaque top-bar LED ticker overlay (WAAPI driven, covers topbar only) */}
      {activeAlert && (
        <TopAlertTicker
          alert={activeAlert}
          motionMode={config.toastMotionMode || 'pause'}
          sweepSec={config.toastSweepSec ?? 4.0}
          pauseSec={config.toastPauseSec ?? 2.5}
          onSkip={advanceAfterAlert}
          onFinish={advanceAfterAlert}
        />
      )}

      {/* Layer 2: Isolated 1s clock + data source badge */}
      <InfoBarClock dataSource={dataSource} />

      {/* Layer 3: Compact 5-column header (18px, NO GATE column) */}
      <div className="hkg-colhead">
        <div className="col-time">
          <FlipText zh="时间" en="TIME" lang={effectiveLang} rowIndex={0} />
        </div>
        <div className="col-flight">
          <FlipText zh="航班" en="FLIGHT" lang={effectiveLang} rowIndex={0} />
        </div>
        <div className="col-ter">
          <FlipText zh="航站楼" en="TER" lang={effectiveLang} rowIndex={0} />
        </div>
        <div className="col-dest">
          <FlipText
            zh={isDep ? '目的地' : '出发地'}
            en={isDep ? 'DESTINATION' : 'ORIGIN'}
            lang={effectiveLang}
            rowIndex={0}
          />
        </div>
        <div className="col-status">
          <FlipText zh="状态" en="STATUS" lang={effectiveLang} rowIndex={0} />
        </div>
      </div>

      {/* Layer 4: High-density 8-row locked equal-height flight board */}
      <main className="hkg-rows">
        {Array.from({ length: MAX_VISIBLE_ROWS }, (_, idx) => {
          const item = flights[idx];
          const zebra = idx % 2 === 0 ? 'is-odd' : 'is-even';
          if (!item) {
            return (
              <div key={`empty-${idx}`} className={`hkg-row is-empty ${zebra}`}>
                <div className="col-time" />
                <div className="col-flight" />
                <div className="col-ter" />
                <div className="col-dest" />
                <div className="col-status" />
              </div>
            );
          }

          const rawTer = item.terminal?.trim();
          const displayTer =
            !rawTer || rawTer === '--' || rawTer.toLowerCase() === 'null' ? 'T1' : rawTer;

          return (
            <div
              key={`row-${idx}`}
              className={`hkg-row ${zebra}`}
              style={{ animationDelay: `${idx * 30}ms` }}
            >
              {/* Static anchors: time & cyan TER band; FLIGHT adds alliance icon & codeshare slide */}
              <div className="col-time">{item.time}</div>
              <div className="col-flight">
                <FlightCodeCell
                  flightNo={item.flightNo}
                  flightNos={item.flightNos}
                  intervalSec={config.codeshareIntervalSec ?? 4}
                  logoStyle={activeLogoStyle}
                  paused={isSleeping}
                />
              </div>
              <div className="col-ter">{displayTer}</div>

              {/* 3D Slot-Flip bilingual cells */}
              <div className="col-dest">
                <FlipText
                  zh={item.dest}
                  en={item.destEn || item.dest}
                  lang={effectiveLang}
                  rowIndex={idx + 1}
                />
              </div>
              <div className={`col-status ${statusClass(item.status)}`}>
                <FlipText
                  zh={item.statusText}
                  en={item.statusTextEn || item.statusText}
                  lang={effectiveLang}
                  rowIndex={idx + 1}
                />
              </div>
            </div>
          );
        })}

        {flights.length === 0 && (
          <div className="hkg-empty-overlay">
            <FlipText
              zh="今日航班已结束"
              en="NO MORE FLIGHTS TODAY"
              lang={effectiveLang}
              rowIndex={0}
            />
          </div>
        )}
      </main>

      {/* In-window FIDS airport dropdown picker (2 cols × 5 rows, zero clipping/scroll) */}
      {airportMenuOpen && (
        <>
          <div
            className="airport-menu-backdrop"
            onClick={() => setAirportMenuOpen(false)}
          />
          <div className="airport-menu-panel" role="listbox" aria-label="机场列表">
            {airportList.map((ap) => {
              const active = ap.code.toUpperCase() === config.airportCode.toUpperCase();
              return (
                <button
                  key={ap.code}
                  type="button"
                  role="option"
                  aria-selected={active}
                  className={`airport-menu-item ${active ? 'is-active' : ''}`}
                  onClick={() => void handleSelectAirport(ap.code)}
                >
                  <span className="ap-code">{ap.code}</span>
                  <span className="ap-name">
                    {shortAirportLabel(ap, effectiveLang)}
                  </span>
                </button>
              );
            })}
          </div>
        </>
      )}
    </div>
  );
}
