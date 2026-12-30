<div align="center">

# U60 Pro · 原厂 5.15 定制小屏与全栈服务

**中兴 U60 Pro（MU5250 / SDXPINN）原厂 OpenWrt 23.05.4（Linux 5.15）全栈定制项目**

融合版 320×480 原生小屏（`u60-screen-515`） · 6060 管理面板（`u60-web` / `zte-agent`） · M7/M8/M9 分进程观测栈（`refactor/`）

[![Target](https://img.shields.io/badge/target-aarch64--musl-805ad5?style=flat-square)](u60-screen-515)
[![System](https://img.shields.io/badge/OpenWrt-23.05.4%20%C2%B7%20Linux%205.15-0b5?style=flat-square)](#-设备与运行环境)
[![UI](https://img.shields.io/badge/UI-Slint%201.18%20%2B%20Native%20RGB565-2379f4?style=flat-square)](u60-screen-515)
[![Tests](https://img.shields.io/badge/ARM64%20tests-99%20baseline-10b981?style=flat-square)](u60-screen-515)

<br>

<img src="u60-screen-515/docs/lockscreen-bento.png" width="240" alt="U60 Pro 5.15 融合版小屏方案 C 四宫格 Bento 锁屏实机渲染效果" />

</div>

---

## 项目概览

本仓库面向 **中兴 U60 Pro（MU5250）原厂 B 槽 5.15 系统**，在保持原厂分区、Wi-Fi 7 与基带驱动稳定不变的前提下，提供整套机身小屏、6060 本地 Web 管理端与 M7/M8/M9 分进程观测服务栈。

| 目录 | 角色 | 说明 |
| --- | --- | --- |
| [`core-protocol/`](core-protocol/) | **共享契约** | 设备、射频、流量、供电、三地互联及 M5/M7 只读投影，见 [Phase 2 手册](docs/phase-2.md) |
| [`hal-device/`](hal-device/) | **硬件抽象** | DRM RGB565、触控、电源键、背光和内存模拟面板 |
| [`adapter-firmware/`](adapter-firmware/) | **固件适配** | 原厂 5.15、Mwrt 7.3.9 只读投影与 Mock 的 85 项能力声明，见 [Phase 3 手册](docs/phase-3.md) |
| [`screen-engine/`](screen-engine/) | **小屏引擎** | 注册表、导航、覆盖层、主题和预旋转合成，见 [Phase 4 手册](docs/phase-4.md) |
| [`u60-screen-515/`](u60-screen-515/) | **现役融合版小屏（推荐入口）** | 依赖上面四个同级库的 5.15 融合版小屏源码（7.3.9 风格原生 C 绘图引擎 + 预旋转 RGB565 直推快路径 + Slint 二三级页面 + 方案 C 四宫格真实动态锁屏），以 99 项 ARM64 单测为保留基线 |
| [`refactor/`](refactor/) | **M7 / M8 / M9 分进程栈** | `u60d`（M2）、非特权 6060 端口 `u60-web`（M8）、只读发布器 `u60-view`（M7）、`u60-sample/journal/insight`（M4/M42）以及桌面网络中心与线路时段对照（M9） |
| [`zte-agent/`](zte-agent/) · [`u60-web/`](u60-web/) | **6060 管理核心与前端** | 本地管理代理与 React/Vite Web 管理面板 |
| [`u60-screen/`](u60-screen/) | **M9 基线小屏** | 供 `refactor/prepare.py` 校验 `base.sha256` 与构建基础分进程版使用 |
| [`euicc/`](euicc/) · [`scripts/`](scripts/) · [`docs/`](docs/) | **eSIM / 脚本 / 文档** | eSIM 库、多语言构建工具与开发文档 |

---

## 现役 5.15 融合版小屏（`u60-screen-515`）核心特性

- **2×2 四宫格 Bento 真实动态锁屏**：
  - 顶部状态栏 + 居中大时钟 + CPU / 5G 频段带宽 / 本月流量三进度环；
  - 四宫格毛玻璃卡片 100% 接入实时数据：**实时下行速率**、**5G/4G 射频 RSRP 品质灯与带宽**、**核心服务真实状态灯**（Mihomo 代理 + 三地互联 WG 主路 / TS 备路自动变色）、**在线终端数 · 机身温度 · 供电模式**（旁路直供 / 充电中 / 反向供电 / 电池供电）；
  - 底部居中上滑箭头与提示，锁屏仅响应电源键亮屏（禁用息屏触摸误触），长按电源键弹出关机/重启菜单。
- **预旋转 180° RGB565 显存直推快路径**：
  - 主页 3 页横滑轮播（信号 / 概览 / Wi-Fi）、顶部下拉快捷控制中心、锁屏上滑解锁直接由 ARM64 预旋转 RGB565 合成器推送 DRM 显存，以往实机记录为单帧软件合成 `< 0.6 ms`、约 31.5 FPS、常驻内存约 `19 MiB`。本次离线重构不重新测定实机性能。
- **7.3.9 风格与 5.15 完整能力融合**：
  - 顶部下拉栏集成数据、飞行、反充、**深色/浅色一键切换**、设置、亮度滑条、Mihomo 代理策略组、三地互联、四套壁纸轮换（地球 / 极光 / 曜石 / 凝霜）及一键切回经典界面；
  - 全部二三级界面完成全汉化与深浅双模统一视觉适配（修复深色模式二维码白边与韩语字形显示）；
  - **电池详情**：保护策略与自定义充电上限（如充至 80% 自动转旁路直供）、回差与充电电流控件置顶，图表置底；
  - **服务小区 / 载波聚合**：完整展示聚合状态、总带宽、PCC 主载波与 SCC 辅载波频段/PCI/ARFCN/带宽/RSRP/RSRQ/SINR/RSSI 及小区与蜂窝 IP 信息；
  - **Mihomo 鉴权与流量套餐**：自动读取本地 `config.yaml` 中的 `secret` 进行 `9090` 端口 Bearer 鉴权；月度流量额度步进与字节换算对齐。
- **零侵占、可回退**：
  - 不改原厂分区、不触碰原厂基带/Wi-Fi 7 驱动；独立运行于 `/data/u60-screen-515`，本地安装包校验版本和摘要，保留上一版及 M7 回退路径。

---

## 快速构建与验证

### 1. 验证现役 5.15 融合版

以 `u60-screen-515/` 为小屏开发入口，`u60-screen/` 保留给 M9 重建。三端共享模型及接入方式见 [Phase 2 手册](docs/phase-2.md)。离线依赖见 [Phase 1](docs/phase-1.md)，双后端验收和回滚流程见 [Phase 4](docs/phase-4.md)，上游关系见 [维护策略](FORK.md)。

```bash
python3 -IB -X utf8 xtask check
./xtask capabilities
./xtask gate p4 --lab --sdk "$U60_SDK"
```

第一条命令校验接口、85 个入口、五语资源、M9 重建和打包保护。第二条校验并输出三套能力声明。第三条在备妥离线依赖的 Linux 编译机上运行宿主机测试、模拟启动、浏览器、QEMU ARM64 和视觉回归，并构建静态程序。结果写入 `.u60-work/`。生成私有安装包与回滚包还需要可信的原始启动文件。所有命令都不会连接设备或发布产物。

### 2. 验证与重建 M9 分进程栈（`refactor/`）

详细说明见 [`refactor/README.md`](refactor/README.md)：

```bash
# 运行离线测试（无需连接路由器）
node refactor/console/tests/run.cjs
python3 -I -B -X utf8 refactor/tests/retention.py

# 重建完整 M9 分进程源码树（输出目录须在仓库外）
python3 -I -B -X utf8 refactor/prepare.py ../u60-m9
```

---

## 设备与运行环境

| 项 | 值 |
| --- | --- |
| 设备 | 中兴 U60 Pro（MU5250，Qualcomm SDXPINN） |
| 系统 | 原厂 OpenWrt 23.05.4 `sdx75/generic`，Linux `5.15.170-perf`（Wi-Fi 7 原生可用） |
| 屏幕 | 320×480 RGB565，DRM `/dev/dri/card0`，旋转 180° |
| 触控 | `sitronix_ts_i2c`，`x=0..319 y=0..479`（仅电源键唤醒） |
| 数据通道 | 本地 HTTP `127.0.0.1:6060` + 只读状态投影（不落盘明文密码） |

---

## 开源许可与致谢

- 原生小屏主体、`zte-agent` 与 `u60-web` 基于 [locez/u60-pro-dash](https://github.com/locez/u60-pro-dash)（MIT），完整第三方清单见 [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) 与 [`README.upstream.md`](README.upstream.md)。
- `u60-screen-515/native/` 中的原生 320×480 绘图引擎与视觉风格移植自 [Jack-bin183/Mwrt-Mu5250](https://github.com/Jack-bin183/Mwrt-Mu5250)，遵循 **GPL-3.0-or-later**（见 [`u60-screen-515/COPYING`](u60-screen-515/COPYING) 与 [`u60-screen-515/THIRD_PARTY.md`](u60-screen-515/THIRD_PARTY.md)）。
- 面板衍生适配组件与解锁脚本致谢分别见 [`refactor/README.md`](refactor/README.md) 与 [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)。

> **隐私声明**：本仓库仅包含脱敏后的源码、资源与合成测试样本，不包含任何设备凭据、订阅链接、节点配置、私钥、真实设备号（IMEI/ICCID）或已编译二进制文件。
