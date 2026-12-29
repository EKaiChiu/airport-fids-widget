<div align="center">

# Airport FIDS Widget

[简体中文](./README.md) | [English](./README_EN.md)

经典机场航显风格的桌面边角航班看板挂件，小巧、清晰、不打扰工作。

[![Version](https://img.shields.io/badge/version-1.0.0-00b4ff?style=flat-square)](./package.json)
[![License: MIT](https://img.shields.io/badge/license-MIT-e2d810?style=flat-square)](./LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11-0d2569?style=flat-square)](https://tauri.app/)

</div>

---

## 界面预览

![主看板预览](./docs/screenshots/main-board.png)

<p align="center">
  <img src="./docs/screenshots/settings.png" alt="偏好设置预览" width="49%" />
  <img src="./docs/screenshots/tray-menu.png" alt="托盘菜单预览" width="49%" />
</p>

---

## 为什么做这个

- **开箱即用**：内置 `HKG`、`PVG`、`SHA` 免 Key 实时航班源，打开就能看。
- **省心省资源**：基于 Tauri v2 + Rust，常驻内存约 `30 MB`，设置窗口关闭即释放。
- **不打扰桌面**：默认贴靠桌面底层、不占任务栏；支持鼠标移入自动隐藏和全屏应用自动休眠。

---

## 特色功能

- **色板 × 版式骨架**：内置 `HKG`、`HND`、`FRA`、`OLED` 四套色板，搭配 `经典`、`翻牌`、`电报` 三套版式，可自由调节透明度、纯实底、缩放（`75%–150%`）和联盟徽标样式。
- **5,300+ 离线机场代码搜索**：输入 3 位 IATA 匹配机场与城市码组（如 `SHA` 同时匹配虹桥与浦东），输入 4 位 ICAO 精确命中（如 `ZGSZ` → 深圳宝安）。
- **SkyLink 真实额度表**：配置 API Key 后可解锁更多全球机场，设置页实时同步云端剩余额度与重置倒计时，并在限流时自动冷却保护。
- **双语言解耦**：看板文字语言与软件界面语言（托盘 / 设置）独立设置，看纯英文航显也能保留母语操作界面。
- **多机场轮播（仅限已缓存）**：可按 `15s / 30s / 60s` 自动轮换本地已缓存机场，不额外消耗 API 额度。

---

## 快速开始

### 方式一：直接下载（推荐）

前往 [Releases](https://github.com/YOUR_USERNAME/airport-fids-widget/releases) 下载对应文件：

- **安装包**：`Airport FIDS_1.0.0_x64-setup.exe`
- **绿色免安装版**：`airport-fids-widget.exe`

> 提示：香港 `HKG`、上海浦东 `PVG`、上海虹桥 `SHA` 无需配置 Key 即可直接显示实时航班；如需查看其他机场，可在 **托盘 → 偏好设置... → 数据源** 填入自己的 SkyLink API Key。

### 方式二：本地构建

环境要求：Windows 10/11 (x64)、Node.js 18+、Rust Toolchain。

```bash
npm install
npm run tauri dev                  # 开发运行
npm run tauri build -- --bundles nsis  # 打包 Release 安装包与 exe
```

---

## 数据与隐私

所有配置、缓存与额度记录仅保存在本机目录，不会上传至任何第三方服务器：

```text
%APPDATA%\com.flightdata.fids-widget\
```

> **安全提醒**：请勿将包含个人 API Key 的 `config.json`、`.env` 或 `*.key` 文件提交到公开仓库。

---

## 更多文档

想了解缓存策略、状态推算、全屏检测与多屏 DPI 适配等底层细节，请查阅 [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md)。

## 开源协议

基于 [MIT License](./LICENSE) 开源。
