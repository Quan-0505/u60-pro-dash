# U60 Pro (MU5250) · OpenWrt 25.12.7 + Vantage Theme + DaedNext

<p>
  <a href="#简体中文"><img src="https://img.shields.io/badge/%E8%AF%AD%E8%A8%80-%E7%AE%80%E4%BD%93%E4%B8%AD%E6%96%87-2563eb?style=for-the-badge" alt="简体中文" /></a>
  <a href="#english"><img src="https://img.shields.io/badge/Language-English-0b7f6c?style=for-the-badge" alt="English" /></a>
  <a href="./daednext/README.md"><img src="https://img.shields.io/badge/DaedNext-v3.3.0_ARM64-8db20f?style=for-the-badge" alt="DaedNext Guide" /></a>
  <a href="./LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0--or--later-64748b?style=for-the-badge" alt="License" /></a>
</p>

[简体中文](#简体中文) · [English](#english) · [DaedNext 部署指南](./daednext/README.md) · [appdpi 部署指南](./appdpi/README.md) · [定制说明](./custom/README.md)

---

## WebUI Preview / 管理后台预览

### Desktop Management Console (Vantage Theme) / 桌面端管理后台（Vantage 新主题）

<p align="center">
  <img src="./docs/images/pc-overview.png" width="100%" alt="U60 Pro Desktop WebUI — Vantage Light Dashboard Overview" />
</p>
<p align="center">
  <img src="./docs/images/pc-modem-night.png" width="100%" alt="U60 Pro Desktop WebUI — Vantage Dark 5G Baseband Overview" />
</p>

### Mobile Responsive Console (Vantage Theme) / 手机端响应式控制台（Vantage 新主题）

<table>
  <tr>
    <td width="33.3%" align="center">
      <img src="./docs/images/mobile-home.png" width="100%" alt="Mobile Vantage Dashboard Overview" /><br />
      <sub><b>Dashboard · 实时拓扑与状态总览</b></sub>
    </td>
    <td width="33.3%" align="center">
      <img src="./docs/images/mobile-signaling.png" width="100%" alt="Mobile 3GPP RRC/NAS Live Signaling" /><br />
      <sub><b>3GPP 空口 RRC / NAS 实时信令</b></sub>
    </td>
    <td width="33.3%" align="center">
      <img src="./docs/images/mobile-wifi7-night.png" width="100%" alt="Mobile Wi-Fi 7 Vantage Dark Theme" /><br />
      <sub><b>Wi-Fi 7 · 深色主题无线配置</b></sub>
    </td>
  </tr>
</table>

---

## 简体中文

面向 **ZTE U60 Pro (`MU5250` · 高通骁龙 X75 `SDX75` + FastConnect 7800 `WCN7850`)** 的主线 **Linux `7.3.9`** + **OpenWrt `25.12.7`** 双槽位纯源码固件工程（定制版本 `OpenWrt 25.12.7 -20261222-r1`），搭配 **Vantage 浅/深色管理主题** 与 **[DaedNext (`v3.3.0`) 原生 Rust eBPF 透明代理集成](./daednext/README.md)**。

> [!IMPORTANT]
> **纯源码分发说明**：本仓库**仅分发纯源码工程、补丁与通用部署脚本**，不包含任何预编译二进制程序、固件镜像、个人数据库、账号密码或节点订阅信息。使用前请先从您本人的设备提取无线校准文件并在 Linux 环境自行编译。

> [!WARNING]
> **底包兼容性与刷机风险提示**：
> - 主力开发与验证基于 **`V1.0.0B31`** 原厂固件底包，并已适配 `B27` / `B28` 等同代 `V1.0.0` 底包；刷写底层 `boot` 分区存在**变砖风险**，请确认具备 Fastboot / 9008 救砖能力后自行承担风险。

### 核心特性与定制亮点

- **主线 Linux `7.3.9` + OpenWrt `25.12.7`**：定制 `SDX75` 设备树、PCIe Gen3、MPSS remoteproc、Type-C USB 3.1 双角色（`CDC-NCM` / 外接网卡 / 18W 反向快充）、`s2idle` 离电深度睡眠与基带温控策略。
- **IPAv6.0 + Wi-Fi 7 WDI3 硬件加速**：打通主线 `ipa` DDR 硬件 NAT 与 `ath12k` WDI3 零拷贝卸载，支持 IPv4 NAT + IPv6 `nf_flowtable` 双栈加速，以及 2.4G / 5G / **6 GHz `320 MHz` (`EHT320`)** AP 并发。
- **5G 基带深度协同与全栈语音**：原生 `AF_QIPCRTR` 双栈驻网、载波聚合与 3GPP RRC/NAS 信令解码、锁频/锁小区、双卡 IMEI 读取、5G VoNR / VoLTE 通话与 `lpac` eSIM 写卡管理。
- **清爽定制与 Vantage 新主题**：版本统一为 `OpenWrt 25.12.7 -20261222-r1`，移除外部品牌域名与链接，默认使用本机管理地址 `http://192.168.0.1`；桌面端与手机端统一采用 Vantage 浅/深色响应式界面。
- **内置 DaedNext (`v3.3.0`) 部署套件**：详见 [daednext/README.md](./daednext/README.md)，提供 8 份锁定 SHA-256 补丁（含 `sipa-rawip` RAW-IP 适配与 4 项 `kdae` 后端优化）、ARM64 交叉编译脚本、一键部署脚本与 **`状态 → Rust DAED`** 可展开二级菜单 / 无侧栏 `?embed=1` 内嵌页。
- **内置 appdpi 应用识别部署套件**：详见 [appdpi/README.md](./appdpi/README.md)，直接引用 [appdpi/appdpi](https://github.com/appdpi/appdpi) 上游纯 C 源码交叉编译打包，默认只读采集不干扰 `daed` / 防火墙，在 **`状态 → 应用识别`** 提供完整 10 页流量与设备分析视图。
- **A/B 双槽位共存与物理 Reset (`GPIO 93`) 防砖**：A 槽完整保留原厂系统（长按电源键可互切），B 槽运行 OpenWrt `7.3.9` 并带 EL2 Gunyah 60 秒硬件看门狗、90 秒自检守护及开机按住 Reset 孔直入 Fastboot 救援机制。

### 快速开始

#### 1. 从源码编译固件并刷入双槽位（Linux 构建机，Ubuntu 22.04/24.04，可用空间 ≥ 60 GB）

```bash
sudo apt update
sudo apt install -y build-essential clang lld llvm flex bison gawk gettext \
  git curl wget rsync unzip xz-utils file python3 python3-distutils-extra \
  python3-setuptools libncurses-dev libssl-dev zlib1g-dev swig golang-go

git clone https://github.com/Quan-0505/u60-pro-dash.git
cd u60-pro-dash

# 从本人处于原厂系统的 U60 Pro 提取无线校准文件
./scripts/extract-stock-firmware.sh root@192.168.0.1

# 一键全源码构建
./scripts/build-from-source.sh
```

构建完成后将 `release/u60-install.sh` 与 `release/mwrt-u60pro-7.3.9-installer.tar.gz` 上传至原厂系统 `/tmp/` 执行：

```sh
sh /tmp/u60-install.sh --file /tmp/mwrt-u60pro-7.3.9-installer.tar.gz
```

#### 2. 在 U60 Pro 上部署 DaedNext (`v3.3.0`)

完整说明（含源码自编译与 APK 混合部署）见 **[daednext/README.md](./daednext/README.md)**：

```bash
# 在 Linux 编译机从源码打整合包
cd daednext
bash scripts/build-u60pro.sh ./release

# 上传到 U60 Pro 并一键安装
scp release/daednext-u60pro-v3.3.0-bundle.tar.gz install-u60pro.sh root@192.168.0.1:/tmp/
ssh root@192.168.0.1 'sh /tmp/install-u60pro.sh --bundle /tmp/daednext-u60pro-v3.3.0-bundle.tar.gz'
```

安装后强刷浏览器访问 `http://192.168.0.1` → **`状态 → Rust DAED`**（或独立访问 `http://192.168.0.1:2023`）。

### 访问入口与救砖速查

| 入口 | 默认地址 / 命令 | 说明 |
| :--- | :--- | :--- |
| **管理后台（Vantage）** | `http://192.168.0.1` | 用户名 `root`，桌面与手机自适应 |
| **Rust DAED 控制台** | `http://192.168.0.1` → `状态 → Rust DAED` | 或直连 `http://192.168.0.1:2023` |
| **Web VoNR 电话** | `https://192.168.0.1/cgi-bin/luci/admin/modem/voice` | 需 HTTPS 访问麦克风 |
| **SSH 终端** | `ssh root@192.168.0.1` | 端口 `22` |

- **双系统切换**：小屏长按电源键切换，或 SSH 执行 `/data/openwrt-custom/bin/u60-bootctl {stock|mwrt} && reboot`。
- **无损卸载**：在原厂系统执行 `sh /tmp/u60-install.sh --uninstall --purge`。
- **分区提示**：A 槽 `mmcblk0p42` 在 Fastboot 中分区名为 **`boot`**（无 `_a` 后缀），B 槽 `mmcblk0p43` 为 `boot_b`。自动备份位于 `/data/openwrt-custom/state/stock-boot-{a,b}-orig.img.gz`。
- **Fastboot 紧急救援**：开机瞬间按住 Reset 孔约 1 秒进入 Fastboot，优先用 `fastboot boot stock_boot_a.img` 临时引导回原厂系统。

### 仓库目录结构

```text
├── kernel-7.3.9/          # 主线 Linux 7.3.9 核心补丁、DTS、IPA/WDI3/屏幕/电源/音频驱动与签名工具
├── boot-dual-slot/        # A/B 槽位控制 (u60-bootctl)、原厂菜单挂载与安装器模板
├── rootfs-overlay/        # OpenWrt 25.12.7 rootfs 覆盖层、管理视图与主题资源
├── native-screen/         # 320x480 60 FPS DRM/KMS 触屏 UI 与启动画面
├── daednext/              # DaedNext v3.3.0 补丁锁、ARM64 编译脚本、Vantage LuCI 无侧栏内嵌页与一键部署
├── appdpi/                # appdpi 纯 C 应用识别引擎源码拉取、ARM64 编译打包与只读安全部署套件
├── custom/                # 清爽化定制脚本与说明
├── src/                   # QMI WWAN、信令解码、VoNR/SIP、eUICC LPA 与 Slot A 引导补丁源码
├── configs/               # OpenWrt 25.12.7 构建配置
├── patches/               # OpenWrt procd / lpac 补丁
├── scripts/               # 固件提取、全源码编译与打包脚本
└── tests/                 # 自动化回归测试
```

---

## English

A pure-source **Mainline Linux `7.3.9`** + **OpenWrt `25.12.7`** dual-slot firmware project for the **ZTE U60 Pro (`MU5250` · Qualcomm Snapdragon X75 `SDX75` + FastConnect 7800 `WCN7850`)**, customized as `OpenWrt 25.12.7 -20261222-r1` with the **Vantage light/dark theme** and an integrated **[DaedNext (`v3.3.0`) native Rust eBPF transparent proxy kit](./daednext/README.md)**.

> [!IMPORTANT]
> **Source-Only Distribution**: This repository distributes **pure source code, patches, and generic deployment scripts only** — no prebuilt binaries, firmware images, device databases, credentials, or subscription links are included. Extract factory wireless calibration blobs from your own device and compile locally on Linux.

> [!WARNING]
> **Compatibility & Brick Risk Disclaimer**:
> - Primarily developed and verified on **`V1.0.0B31`** Stock firmware, with compatibility adaptations for `B27` / `B28` and other `V1.0.0` revisions. Flashing `boot` partitions carries inherent **brick risks** — ensure you have Fastboot / EDL recovery capability and proceed at your own risk.

### Key Features

- **Mainline Linux `7.3.9` + OpenWrt `25.12.7`**: Custom `SDX75` DTS, PCIe Gen3, MPSS remoteproc, Type-C USB 3.1 dual-role (`CDC-NCM` / USB tethering / 18W reverse charging), `s2idle` deep sleep, and QMI baseband thermal throttling.
- **IPAv6.0 + Wi-Fi 7 WDI3 Hardware Offload**: Native mainline `ipa` DDR hardware NAT and `ath12k` WDI3 hardware rings with dual-stack IPv4 NAT + IPv6 `nf_flowtable` offload, plus 2.4G / 5G / **6 GHz `320 MHz` (`EHT320`)** AP concurrency.
- **Deep 5G Baseband & Voice Stack**: Native `AF_QIPCRTR` dual-stack sessions, NR/LTE carrier aggregation & 3GPP RRC/NAS signaling decoder, band/PCI locking, dual-SIM IMEI readout, 5G VoNR / VoLTE calls, and `lpac` eSIM management.
- **Clean Customization & Vantage Theme**: Version branded as `OpenWrt 25.12.7 -20261222-r1`, external branding domains/links removed, local IP entry `http://192.168.0.1`, unified Vantage light/dark responsive UI across desktop and mobile.
- **DaedNext (`v3.3.0`) Integration Kit**: See [daednext/README.md](./daednext/README.md) — 8 SHA-256-locked patches (including `sipa-rawip` and 4 backend optimizations from `kdae`), ARM64 cross-build script, one-command installer, and a sidebar-free `?embed=1` embedded LuCI submenu at **`Status -> Rust DAED`**.
- **appdpi Application Identification Kit**: See [appdpi/README.md](./appdpi/README.md) — builds the pure-C engine, rulepacks, and 10-page LuCI panel directly from pinned [appdpi/appdpi](https://github.com/appdpi/appdpi) upstream source with safe read-only defaults.
- **A/B Dual-Slot Coexistence & `GPIO 93` Fastboot Rescue**: Slot A keeps untouched Stock OS (long-press Power button to switch); Slot B runs OpenWrt `7.3.9` with an EL2 Gunyah 60s watchdog, 90s health supervisor, and pre-kernel Reset-pinhole Fastboot entry.

### Quick Start

#### 1. Compile & Flash the Dual-Slot Firmware (Linux, Ubuntu 22.04/24.04, ≥ 60 GB free disk)

```bash
sudo apt update
sudo apt install -y build-essential clang lld llvm flex bison gawk gettext \
  git curl wget rsync unzip xz-utils file python3 python3-distutils-extra \
  python3-setuptools libncurses-dev libssl-dev zlib1g-dev swig golang-go

git clone https://github.com/Quan-0505/u60-pro-dash.git
cd u60-pro-dash

# Extract proprietary wireless calibration blobs from your own Stock OS U60 Pro
./scripts/extract-stock-firmware.sh root@192.168.0.1

# Build end-to-end from source
./scripts/build-from-source.sh
```

Copy `release/u60-install.sh` and `release/mwrt-u60pro-7.3.9-installer.tar.gz` to `/tmp/` on Stock OS and run:

```sh
sh /tmp/u60-install.sh --file /tmp/mwrt-u60pro-7.3.9-installer.tar.gz
```

#### 2. Deploy DaedNext (`v3.3.0`) to U60 Pro

Full instructions (source build & APK overlay install) are in **[daednext/README.md](./daednext/README.md)**:

```bash
# Build offline bundle on a Linux host
cd daednext
bash scripts/build-u60pro.sh ./release

# Upload and install on U60 Pro
scp release/daednext-u60pro-v3.3.0-bundle.tar.gz install-u60pro.sh root@192.168.0.1:/tmp/
ssh root@192.168.0.1 'sh /tmp/install-u60pro.sh --bundle /tmp/daednext-u60pro-v3.3.0-bundle.tar.gz'
```

Open `http://192.168.0.1` -> **`Status -> Rust DAED`** (hard refresh `Ctrl+F5` if needed), or visit `http://192.168.0.1:2023`.

### Access & Recovery Reference

| Entry | Default URL / Command | Notes |
| :--- | :--- | :--- |
| **WebUI (Vantage)** | `http://192.168.0.1` | User `root`, responsive desktop & mobile |
| **Rust DAED Console** | `http://192.168.0.1` -> `Status -> Rust DAED` | Or standalone `http://192.168.0.1:2023` |
| **Web VoNR Phone** | `https://192.168.0.1/cgi-bin/luci/admin/modem/voice` | HTTPS required for microphone access |
| **SSH Terminal** | `ssh root@192.168.0.1` | Port `22` |

- **Dual-OS Switching**: Long-press the Power button on the touchscreen, or run `/data/openwrt-custom/bin/u60-bootctl {stock|mwrt} && reboot`.
- **Lossless Uninstall**: `sh /tmp/u60-install.sh --uninstall --purge` (from Stock OS).
- **Partition Note**: Slot A (`mmcblk0p42`) is named **`boot`** (no `_a` suffix) in Fastboot; Slot B (`mmcblk0p43`) is `boot_b`. Verified backups are stored at `/data/openwrt-custom/state/stock-boot-{a,b}-orig.img.gz`.
- **Fastboot Rescue**: Hold the physical Reset pinhole (`GPIO 93`) for ~1s during boot to enter Fastboot, then prefer `fastboot boot stock_boot_a.img` to boot Stock OS in RAM.

### Repository Structure

```text
├── kernel-7.3.9/          # Mainline Linux 7.3.9 patch, DTS, IPA/WDI3/display/power/audio drivers & signer
├── boot-dual-slot/        # A/B slot controller (u60-bootctl), Stock hooks & installer template
├── rootfs-overlay/        # OpenWrt 25.12.7 rootfs overlay, management views & theme assets
├── native-screen/         # 320x480 60 FPS DRM/KMS touchscreen UI & bootsplash
├── daednext/              # DaedNext v3.3.0 patchset, ARM64 build script, sidebar-free LuCI embed & installer
├── appdpi/                # appdpi pure-C DPI source fetcher, ARM64 build bundler & read-only installer
├── custom/                # Branding cleanup overlay & notes
├── src/                   # QMI WWAN, signaling, VoNR/SIP, eUICC LPA & Slot A patcher sources
├── configs/               # OpenWrt 25.12.7 build configurations
├── patches/               # OpenWrt procd / lpac patches
├── scripts/               # Firmware extractor, source build & packager scripts
└── tests/                 # Automated regression test suite
```

---

## 致谢 / Acknowledgements

感谢以下开源项目与作者的贡献 / Thanks to the following upstream projects and authors:

- **[Jack-bin183/Mwrt-Mu5250](https://github.com/Jack-bin183/Mwrt-Mu5250)** — U60 Pro (`MU5250`) 主线 Linux `7.3.9`、IPAv6.0/WDI3、5G 基带与双槽位纯源码上游 / Primary pure-source upstream for U60 Pro (`MU5250`)
- **[Jack-bin183/openwrt-Mu5250](https://github.com/Jack-bin183/openwrt-Mu5250)** — U60 Pro 用户态 OpenWrt 方案 / Userspace OpenWrt approach for U60 Pro
- **[ksong008/DaedNext](https://github.com/ksong008/DaedNext)** & **[ksong008/DaeNext](https://github.com/ksong008/DaeNext)** — DaedNext WebUI 与原生 Rust eBPF 引擎 / DaedNext WebUI & native Rust eBPF engine
- **[appdpi/appdpi](https://github.com/appdpi/appdpi)** — 纯 C 设备级应用识别与流量统计引擎及 LuCI 面板（MIT） / Pure-C DPI & traffic stats engine and LuCI panel (MIT)
- **[daeuniverse/dae](https://github.com/daeuniverse/dae)** & **[olicesx/dae (kdae)](https://github.com/olicesx/dae/tree/kdae)** — 原版 `dae` 架构与 `kdae` 后端优化 / Original `dae` architecture & `kdae` backend optimizations
- **[Quan-0505/rust-daed](https://github.com/Quan-0505/rust-daed)** — 锁定补丁集与多平台构建打包规范 / Locked patchset & multi-target packaging pipeline
- **[OpenWrt](https://github.com/openwrt/openwrt)** & **[Linux Kernel](https://www.kernel.org/)** — 底层开源路由与内核生态 / Core router OS & kernel ecosystem
- **[Loyalsoldier/v2ray-rules-dat](https://github.com/Loyalsoldier/v2ray-rules-dat)** — `geoip.dat` / `geosite.dat` 分流规则库 / Geodata rulesets
- **Vantage LuCI Theme** — 现代浅/深色响应式控制台主题 / Modern responsive light/dark LuCI theme

---

## License

Released under the **[GPL-3.0-or-later](./LICENSE)** license.
