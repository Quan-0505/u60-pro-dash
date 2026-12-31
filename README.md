<div align="center">

# U60 Pro · 5.15 小屏、路由器管理与独立仪表盘框架

**中兴 U60 Pro（MU5250 / SDXPINN）原厂 OpenWrt 23.05.4（Linux 5.15）全栈定制项目**

融合版 320×480 原生小屏（`u60-screen-515`） · 6060 管理面板（`u60-web` / `zte-agent`） · 只读观测端（`observatory/`）

[![Target](https://img.shields.io/badge/target-aarch64--musl-805ad5?style=flat-square)](u60-screen-515)
[![System](https://img.shields.io/badge/OpenWrt-23.05.4%20%C2%B7%20Linux%205.15-0b5?style=flat-square)](#设备与运行环境)
[![UI](https://img.shields.io/badge/UI-Slint%201.18%20%2B%20Native%20RGB565-2379f4?style=flat-square)](u60-screen-515)
[![Tests](https://img.shields.io/badge/ARM64%20tests-99%20baseline-10b981?style=flat-square)](u60-screen-515)

<br>

<img src="u60-screen-515/docs/lockscreen-bento.png" width="240" alt="U60 Pro 5.15 融合版小屏方案 C 四宫格 Bento 锁屏实机渲染效果" />

</div>

---

## 项目概览

现役目标为 **中兴 U60 Pro（MU5250）B 槽原厂 5.15**。开发小屏直接修改 `u60-screen-515/`。6060 管理端与桌面观测端共用状态契约，各自保留原有权限。

使用四个 Rust 库开发其他设备，请从[独立框架示例](docs/framework.md)开始。构建、整体验收和本地回退包见 [Phase 5 交付手册](docs/phase-5.md)。旧实现仅在[历史对照](archive/README.md)中使用。

| 目录 | 角色 | 说明 |
| --- | --- | --- |
| [`core-protocol/`](core-protocol/) | **共享契约** | 设备、射频、流量、供电、三地互联及 M5/M7 只读投影，见 [Phase 2 手册](docs/phase-2.md) |
| [`hal-device/`](hal-device/) | **硬件抽象** | DRM RGB565、触控、电源键、背光和内存模拟面板 |
| [`adapter-firmware/`](adapter-firmware/) | **固件适配** | 原厂 5.15、Mwrt 7.3.9 只读投影与 Mock 的 85 项能力声明，见 [Phase 3 手册](docs/phase-3.md) |
| [`screen-engine/`](screen-engine/) | **小屏引擎** | 注册表、导航、覆盖层、主题和预旋转合成，见 [Phase 4 手册](docs/phase-4.md) |
| [`u60-screen-515/`](u60-screen-515/) | **现役融合版小屏（推荐入口）** | 依赖上面四个同级库的 5.15 融合版小屏源码（7.3.9 风格原生 C 绘图引擎 + 预旋转 RGB565 直推快路径 + Slint 二三级页面 + 方案 C 四宫格真实动态锁屏），以 99 项 ARM64 单测为保留基线 |
| [`zte-agent/`](zte-agent/) · [`u60-web/`](u60-web/) | **6060 管理端** | 本地管理服务与 React/Vite 界面，保留鉴权和写入确认 |
| [`observatory/`](observatory/) | **独立观测端** | 桌面控制台、只读采样和历史回放。离线演示使用合成样本 |
| [`xtask`](xtask) · [`tools/deploy-kit/`](tools/deploy-kit/) | **构建与验收** | 框架导出、ARM64 双后端回归、成对打包与离线校验 |
| [`archive/`](archive/) | **历史索引** | 保留旧小屏、分进程栈和旧网页的版本、校验值与恢复方式 |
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

从保留基线提交的 Git 工作树运行。快速检查使用 Python 3.11+、Git、Node.js 24 和 POSIX sh，不需要连接设备。

```sh
python3 -IB -X utf8 xtask check
node observatory/console/tests/run.cjs
python3 -IB -X utf8 observatory/tests/retention.py
```

在[准备好缓存和工具链的 Linux 环境](docs/phase-5.md)选择入口。`framework` 只导出和测试四个共享库。`gate` 同时验收整套应用。`release` 在完整验收后另外生成带摘要的本地安装包与回滚包。

```sh
./xtask framework
./xtask gate p5 --lab --sdk "$U60_SDK"
```

上述流程不部署、不连接真机、不创建标签或上传 Release。快速检查和 CI 结果不代替完整设备验收。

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
- 独立框架使用 [MIT](LICENSE)。历史面板适配和解锁脚本的许可及来源见[归档说明](archive/README.md)。

> 设备备份、日志、凭据、订阅、真实设备号、SDK 与安装包留在仓库外。提交前按[维护约定](FORK.md)检查差异。
