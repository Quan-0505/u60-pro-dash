# U60 Pro 5.15 融合版原生小屏（`u60-screen-515`）

本目录是中兴 U60 Pro（MU5250）原厂 OpenWrt 23.05.4（Linux `5.15.170-perf`）的**现役小屏源码**，将 7.3.9 风格原生 C 绘图引擎与 5.15 Slint 应用深度融合，兼顾丝滑高帧交互与完整的 5.15 业务管理能力。

<p align="center">
  <img src="docs/lockscreen-bento.png" width="240" alt="方案 C 2x2 四宫格 Bento 真实状态锁屏" />
</p>

## 目录结构

| 路径 | 说明 |
| --- | --- |
| [`../screen-engine/`](../screen-engine/) | 无硬件依赖的页面、手势、导航、主题和 RGB565 合成策略 |
| `src/` · `ui/` | Rust + Slint 主程序。`features/registry.rs` 绑定页面，`vantage.rs` 提供图层，`backend.rs` 隔离原生调用，`power_ext.rs` 提供充电保护等扩展 |
| `native/` | 7.3.9 风格 320×480 原生 C 绘图引擎（`bridge.c`、`cover.inc`、`home.inc`、`radio.inc`、`drawing.inc`、`gfx.c` 等），遵循 GPL-3.0-or-later |
| `frame.schema` · `schema.py` | 生成 C（`native/frame.h`）与 Rust（`src/frame.rs`）字节对齐 ABI 的单一声明 |
| `supplement/` | 由 `./xtask generate` 合并生成的语言资源。特性和外观定义沿用仓库共享源 |
| `service/` | 设备端可回退部署与校验脚本（`generate.py`、`trial515.sh`、`boot-radio.sh`） |
| `vendor/` | 启用像素提示的 `i-slint-renderer-software` 补丁包 |

## 核心交互与功能

- **锁屏（方案 C 四宫格 Bento）**：居中时钟、三进度环（CPU / 5G 频段带宽 / 本月流量）、2×2 四宫格实时状态卡片（实时下行速率、5G/4G RSRP 与带宽、Mihomo 代理与三地 WG/TS 真实状态灯、在线终端数 / 机身温度 / 供电模式），底部上滑解锁；息屏仅电源键亮屏。
- **主页 3 页轮播**：左右滑动切换「信号 / 概览 / Wi-Fi」，点击卡片进入对应详情页，上滑进入全部管理。
- **顶部下拉控制中心**：数据、飞行、反充、深色/浅色一键切换、设置、实时亮度滑条、Mihomo 代理组、三地互联、四套壁纸轮换（地球 / 极光 / 曜石 / 凝霜），以及「经典界面」切换入口。
- **管理详情页**：
  - **电池详情**：充电保护策略与自定义 80% 充电上限直供置顶，读数居中，趋势图置底；
  - **服务小区 / 载波聚合**：展示聚合状态、总带宽、PCC 主载波与 SCC 辅载波完整射频指标及蜂窝 IP/小区信息；
  - **流量与套餐**：支持按 GB 步进调整月度额度并换算字节下发；
  - **电源菜单**：长按电源键弹出关机/重启确认层；
  - **Mihomo 鉴权**：自动从本机配置文件读取 `secret` 以 Bearer Token 访问本地 `9090` 控制接口。
- **零残影高帧直推**：主页、下拉栏与锁屏滑动走 180° 预旋转 RGB565 直推显存快路径，软件合成 `< 0.6 ms`，规避 Slint 整帧重绘开销，进程常驻内存约 `19 MiB`。

## 构建和验收

从仓库根目录运行。锁屏、主界面和控制中心使用现役 C 绘图与 RGB565 路径，二三级页面保留 Slint。上面的耗时和内存属于历史记录，离线验收只报告可复现的功能与画面对比。

```bash
python3 -IB -X utf8 xtask check
./xtask visual --sdk "$U60_SDK"
./xtask build --sdk "$U60_SDK"
```

- [Phase 4 手册](../docs/phase-4.md) 说明页面注册方式、手势和双后端回归。纯 Slint 构建只供经典界面验证。
- `frame.schema` 定义 v1 帧。生成的 `frame-v1.json`、`native/frame.h`、`src/frame.rs` 必须同步。新布局要先评审版本。
- 页面目录以 `assets/catalog.json` 为准。修改源数据后运行 `./xtask generate`，再检查差异。该命令不更新金样摘要。
- `bash u60-screen-515/native.sh preview` 与 `snapshot` 使用本目录的桌面实现。旧 ADB 试用脚本对应 M9，5.15 入口会拒绝误调用。
- `service/trial515.sh` 是模板。只有通过 [完整构建与回滚流程](../docs/phase-5.md) 生成的脚本才含对应二进制、既有启动文件和回退路径的摘要。

## 许可说明

- 本目录 Rust / Slint 业务逻辑继承自 [locez/u60-pro-dash](https://github.com/locez/u60-pro-dash)（MIT）；
- `native/` 绘图层及其移植接口采用 **GPL-3.0-or-later**（完整协议见 [`COPYING`](COPYING)），第三方组件详情见 [`THIRD_PARTY.md`](THIRD_PARTY.md)。
