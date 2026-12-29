# Architecture Overview

This document summarizes internal implementation details kept out of the user-facing [README](../README.md).

## 1. Data Sources & Routing
- **Free direct feeds (`HKG`, `PVG`, `SHA`)**:
  - `HKG`: Hong Kong International Airport official open endpoint (`src-tauri/src/providers/hkg.rs`).
  - `PVG` / `SHA`: Avinex feed with dynamic rolling time window (`src-tauri/src/providers/avinex.rs`).
- **SkyLink API v3.1 (`src-tauri/src/providers/skylink.rs`)**:
  - Used for non-direct and custom airports when `skylinkApiKey` is configured.
  - Preserves codeshare arrays (`flightNos`).
  - Parses `X-Ratelimit-Limit`, `X-Ratelimit-Remaining`, and `X-Ratelimit-Reset` case-insensitively (with RapidAPI `X-Ratelimit-Requests-*` fallback).
  - Decouples `HTTP 429` cooldown (`rateLimitedUntil`) from real remaining quota so burst limits never overwrite valid remaining counts with `0`.
- **Fallback chain**: Usable cached snapshot → realistic schedule simulation (`src-tauri/src/airports.rs`).

## 2. Caching & Local State Machine
- **In-memory hot cache**: `AppState.flights_cache` (`RwLock<HashMap<String, FlightsCacheSnapshot>>`) keyed by `{IATA}_{mode}_{YYYY-MM-DD}`.
- **Persistence**: Atomic write (`flights_cache.json.tmp` → `rename`) with automatic pruning of dates older than 2 days.
- **Slicing & state transitions** (`src-tauri/src/providers/mod.rs`):
  - Evaluates `boarding`, `final_call`, `gate_closed`, `departed`, `landing`, `arrived`, `delayed`, and `cancelled` every 45 seconds purely locally.
  - Supports two modes:
    - `active_priority`: Reserves at most 1 `departed` + 2 `gate_closed` when `>= 5` active flights exist.
    - `chronological`: Strictly orders the first 8 flights in the valid window.
  - Multi-airport rotation invokes `fetch_flights(..., cache_only: true)` so no upstream HTTP request can ever be issued during rotation.

## 3. Global Offline Airport Dictionary
- `src-tauri/src/providers/airports_global.tsv` embeds 5,340 commercial airports via `include_str!` with zero heap string copies (`OnceLock` + `binary_search_by_key`).
- `search_by_code` strictly matches:
  - 3 ASCII letters: IATA airport code + multi-airport city code groups (e.g. `SHA` → `SHA`, `PVG`).
  - 4 ASCII letters: exact ICAO code via `icao_to_iata_opt` (e.g. `ZGSZ` → `SZX`).

## 4. Windows Desktop Integration (`src-tauri/src/lib.rs`)
- **Frameless & dark titlebar**:
  - Main window: `DWMWCP_DONOTROUND`, `DWMWA_BORDER_COLOR = DWMWA_COLOR_NONE`, strips `WS_BORDER | WS_THICKFRAME`, optional Acrylic via `window-vibrancy` toggled live by `solidBackground`.
  - Settings window: lazy-created (`index.html#settings`), destroyed on close, dark titlebar (`DWMWA_USE_IMMERSIVE_DARK_MODE`, `DWMWA_CAPTION_COLOR`), strips `WS_MAXIMIZEBOX | WS_THICKFRAME` with `SWP_FRAMECHANGED`.
- **Mixed-DPI docking**: Reads `rcWork` via `MonitorFromPoint` + `GetMonitorInfoW` and per-monitor scale via `GetDpiForMonitor`, applies double-pass bounds calibration on monitor switches and `ScaleFactorChanged`.
- **Hover auto-hide**: `180ms` frontend debounce → Win32 `GetAsyncKeyState(VK_MENU)` check → `ShowWindow(SW_HIDE)` → temporary `120ms` `GetCursorPos` watcher with `8px` hysteresis margin and `250ms` exit debounce → `ShowWindow(SW_SHOWNOACTIVATE)`.
- **Fullscreen auto-sleep**: Optional `2000ms` watcher using `SHQueryUserNotificationState` (`QUNS_RUNNING_D3D_FULL_SCREEN` / `QUNS_PRESENTATION_MODE`) + `GetForegroundWindow` borderless monitor coverage fallback, 2-sample debounce, emits `fullscreen-sleep-changed`.
- **Frontend rendering**: Root `data-theme`, `data-layout` (`classic` / `split-flap` / `atc`), `data-sleeping` (pauses CSS animations/transitions and JS intervals without hiding the window), isolated `<InfoBarClock />`, WAAPI `<TopAlertTicker />`.
