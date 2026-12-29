# U60 Pro 5.15 融合版原生小屏（`u60-screen-515`）

本目录是中兴 U60 Pro（MU5250）原厂 OpenWrt 23.05.4（Linux `5.15.170-perf`）当前实机运行的**独立自包含小屏源码**，将 7.3.9 风格原生 C 绘图引擎与 5.15 Slint 应用深度融合，兼顾丝滑高帧交互与完整的 5.15 业务管理能力。

<p align="center">
  <img src="docs/lockscreen-bento.png" width="240" alt="方案 C 2x2 四宫格 Bento 真实状态锁屏" />
</p>

## 目录结构

| 路径 | 说明 |
| --- | --- |
| `src/` · `ui/` | Rust + Slint 主程序（含 `src/vantage.rs` 预旋转 RGB565 合成快路径、`src/power_ext.rs` 充电保护/载波聚合/流量扩展） |
| `native/` | 7.3.9 风格 320×480 原生 C 绘图引擎（`bridge.c`、`cover.inc`、`home.inc`、`radio.inc`、`drawing.inc`、`gfx.c` 等），遵循 GPL-3.0-or-later |
| `frame.schema` · `schema.py` | 生成 C（`native/frame.h`）与 Rust（`src/frame.rs`）字节对齐 ABI 的单一声明 |
| `supplement/` | 自包含所需的本地化词表、特性定义与外观偏好共享源码 |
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

## 从源码构建与单测

### 前置依赖

- Rust 工具链 + `aarch64-unknown-linux-musl` target；
- `WORK` 目录需包含 OpenWrt AArch64 musl 交叉工具链（`openwrt/staging_dir/toolchain-aarch64_generic_gcc-*_musl`、`target-aarch64_generic_musl/usr/lib/libz.a`）及静态 `freetype-musl`；
- 运行 ARM64 单测需要 `qemu-aarch64`（设备端字体由运行环境 `/usr/ui/fonts` 提供，仓库内不包含闭源字体文件）。

### 编译命令

```bash
cd u60-screen-515

# （如修改了 frame.schema）重新生成 C/Rust ABI 头文件
python3 -B schema.py

# 1. 编译原生 C 静态库 native/out/libvantage.a
export WORK=/path/to/aarch64-musl-sdk
bash native/build.sh

# 2. 设置交叉链接器并编译 ARM64 单测二进制
export STAGING_DIR="$WORK/openwrt/staging_dir"
TC_BIN=$(ls -d "$STAGING_DIR"/toolchain-aarch64_generic_gcc-*_musl/bin | head -n 1)
export PATH="${TC_BIN}:${PATH}"
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER="${TC_BIN}/aarch64-openwrt-linux-musl-gcc"
export CC_aarch64_unknown_linux_musl="${TC_BIN}/aarch64-openwrt-linux-musl-gcc"
export AR_aarch64_unknown_linux_musl="${TC_BIN}/aarch64-openwrt-linux-musl-ar"

cargo test --release --target aarch64-unknown-linux-musl --features device --no-run

# 3. 用 qemu-aarch64 运行全量 98 项单测（可设置 U60_TEST_FRAMES 输出页面截图）
TEST_BIN=$(find target/aarch64-unknown-linux-musl/release -maxdepth 2 -type f -executable -name 'u60_screen-*' ! -name '*.d' | head -n 1)
qemu-aarch64 "${TEST_BIN}"

# 4. 编译静态发布二进制
cargo build --release --target aarch64-unknown-linux-musl --features device
```

## 部署与回退

本版本运行在设备独立目录 `/data/u60-screen-515`，不修改原厂分区，也保留 `/data/u60-m7` 原版小屏作为回退基线：

- 使用 `service/generate.py` 基于本机原版启动脚本与新编译二进制生成带 SHA-256 校验的 `display.sh` 与 `u60-native-dash`；
- 通过 `service/trial515.sh trial` 可进行单次启动试用（掉电或超时自动回退），确认后写入目标 SHA-256 持久化；
- 如需随时退回原版 M7 小屏：

```sh
sh /data/u60-screen-515/start/trial515.sh restore-m7
readlink /proc/$(pidof u60-screen)/exe
```

## 许可说明

- 本目录 Rust / Slint 业务逻辑继承自 [locez/u60-pro-dash](https://github.com/locez/u60-pro-dash)（MIT）；
- `native/` 绘图层及其移植接口采用 **GPL-3.0-or-later**（完整协议见 [`COPYING`](COPYING)），第三方组件详情见 [`THIRD_PARTY.md`](THIRD_PARTY.md)。
