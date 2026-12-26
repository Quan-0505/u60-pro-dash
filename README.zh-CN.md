# U60 Pro (MU5250) · OpenWrt 25.12.7 + Vantage 主题 + DaedNext

<p>
  <a href="./README.md"><img src="https://img.shields.io/badge/Bilingual-README.md-2563eb?style=for-the-badge" alt="Bilingual README" /></a>
  <a href="./daednext/README.md"><img src="https://img.shields.io/badge/DaedNext-v3.3.0_ARM64-8db20f?style=for-the-badge" alt="DaedNext 部署指南" /></a>
  <a href="./LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0--or--later-64748b?style=for-the-badge" alt="License" /></a>
</p>

本文为简体中文说明；完整中英双语版见 [README.md](./README.md)，DaedNext 部署文档见 [daednext/README.md](./daednext/README.md)，appdpi 部署文档见 [appdpi/README.md](./appdpi/README.md)。

## 管理后台预览

### 桌面端管理后台（Vantage 新主题）

<p align="center">
  <img src="./docs/images/pc-overview.png" width="100%" alt="U60 Pro 桌面端管理后台 — Vantage 浅色仪表盘概览" />
</p>
<p align="center">
  <img src="./docs/images/pc-modem-night.png" width="100%" alt="U60 Pro 桌面端管理后台 — Vantage 深色 5G 基带状态总览" />
</p>

### 手机端响应式控制台（Vantage 新主题）

<table>
  <tr>
    <td width="33.3%" align="center">
      <img src="./docs/images/mobile-home.png" width="100%" alt="手机端 Vantage 仪表盘概览" /><br />
      <sub><b>仪表盘 · 实时拓扑与状态总览</b></sub>
    </td>
    <td width="33.3%" align="center">
      <img src="./docs/images/mobile-signaling.png" width="100%" alt="手机端 3GPP RRC/NAS 实时信令解码" /><br />
      <sub><b>3GPP 空口 RRC / NAS 实时信令</b></sub>
    </td>
    <td width="33.3%" align="center">
      <img src="./docs/images/mobile-wifi7-night.png" width="100%" alt="手机端 Wi-Fi 7 Vantage 深色主题" /><br />
      <sub><b>Wi-Fi 7 · 深色主题无线配置</b></sub>
    </td>
  </tr>
</table>

---

## 快速开始

### 1. 编译完整双槽位固件

```bash
git clone https://github.com/Quan-0505/u60-pro-dash.git
cd u60-pro-dash
./scripts/extract-stock-firmware.sh root@192.168.0.1
./scripts/build-from-source.sh
```

### 2. 部署 DaedNext (`v3.3.0`) 到 U60 Pro

详见 [daednext/README.md](./daednext/README.md)：

```bash
cd daednext
bash scripts/build-u60pro.sh ./release
scp release/daednext-u60pro-v3.3.0-bundle.tar.gz install-u60pro.sh root@192.168.0.1:/tmp/
ssh root@192.168.0.1 'sh /tmp/install-u60pro.sh --bundle /tmp/daednext-u60pro-v3.3.0-bundle.tar.gz'
```

安装后访问 `http://192.168.0.1` → **`状态 → Rust DAED`**（或直连 `http://192.168.0.1:2023`）。

### 3. 构建与部署 appdpi 应用识别套件

直接引用 [appdpi/appdpi](https://github.com/appdpi/appdpi) 上游纯 C 源码，详见 [appdpi/README.md](./appdpi/README.md)：

```bash
OPENWRT_DIR=/path/to/openwrt bash appdpi/scripts/build-u60pro.sh ./appdpi/release
scp appdpi/release/appdpi-u60pro-*-bundle.tar.gz appdpi/install-u60pro.sh root@192.168.0.1:/tmp/
ssh root@192.168.0.1 'sh /tmp/install-u60pro.sh --bundle /tmp/appdpi-u60pro-*-bundle.tar.gz'
```

安装后访问 `http://192.168.0.1` → **`状态 → 应用识别`**（默认只读采集，不干扰 `daed` 或防火墙）。

---

## 致谢（上游项目）

- **[Jack-bin183/Mwrt-Mu5250](https://github.com/Jack-bin183/Mwrt-Mu5250)** — 本仓库核心上游，提供 U60 Pro (`MU5250`) 主线 Linux `7.3.9`、IPAv6.0/WDI3、5G 基带与双槽位纯源码工程
- **[Jack-bin183/openwrt-Mu5250](https://github.com/Jack-bin183/openwrt-Mu5250)** — U60 Pro 用户态 OpenWrt 方案
- **[ksong008/DaedNext](https://github.com/ksong008/DaedNext)** & **[ksong008/DaeNext](https://github.com/ksong008/DaeNext)** — DaedNext WebUI 与原生 Rust eBPF 引擎
- **[appdpi/appdpi](https://github.com/appdpi/appdpi)** — 纯 C 设备级应用识别与流量统计引擎及 LuCI 面板（MIT）
- **[daeuniverse/dae](https://github.com/daeuniverse/dae)** & **[olicesx/dae (kdae)](https://github.com/olicesx/dae/tree/kdae)** — 原版 `dae` 架构与 `kdae` 后端优化补丁来源
- **[Quan-0505/rust-daed](https://github.com/Quan-0505/rust-daed)** — 锁定补丁集与多平台构建打包规范
- **[OpenWrt](https://github.com/openwrt/openwrt)** & **[Linux Kernel](https://www.kernel.org/)** — 底层开源路由与内核生态
- **[Loyalsoldier/v2ray-rules-dat](https://github.com/Loyalsoldier/v2ray-rules-dat)** — `geoip.dat` / `geosite.dat` 分流规则库
- **Vantage LuCI Theme** — 现代浅/深色响应式控制台主题

## 许可协议

基于 **[GPL-3.0-or-later](./LICENSE)** 开源发布。
