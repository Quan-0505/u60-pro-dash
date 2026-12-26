# appdpi for U60 Pro (`MU5250`)

纯源码交叉编译与一键部署套件，直接拉取并锁定上游 **[appdpi/appdpi](https://github.com/appdpi/appdpi)** 源码，适配 U60 Pro（OpenWrt `25.12.7` / `7.3.9-u60pro`）。

Pure-source cross-build and one-click deployment kit pulling pinned upstream source directly from **[appdpi/appdpi](https://github.com/appdpi/appdpi)** for U60 Pro (OpenWrt `25.12.7` / `7.3.9-u60pro`).

---

## 特性 / Features

- **纯 C 引擎，零侵入运行 / Pure-C engine, non-intrusive**：仅依赖 `libpcap` 与 `zlib`，不修改 `tc`、不重置防火墙，可与 `DaedNext` 安全共存。
- **默认只读采集 / Safe read-only default**：覆盖 `etc/init.d/appdpi` 固定 `--block-mode none` 监听 `br-lan`，内存上限默认 `96 MB`、流表 `16384`。
- **完整 LuCI 面板 / Full LuCI panel**：部署后在 **`状态 → 应用识别`**（`Status → 应用识别`）直接提供概览、在线用户、设备详情、流量详情、历史趋势、规则库、策略与通道、流量日志、日志外发与设置 10 个子页。
- **不含预编译二进制 / Source-only kit**：仓库不存放编译产物，所有二进制与规则包均由上游源码实时生成。

## 目录结构 / Layout

```text
appdpi/
├── source/upstream.json        # 锁定 appdpi/appdpi 仓库与 commit
├── scripts/
│   ├── prepare-sources.py      # 拉取并校验锁定源码
│   └── build-u60pro.sh         # 交叉编译 ARM64 musl 二进制并打包离线 bundle
├── overlay/
│   ├── etc/init.d/appdpi       # U60 Pro 只读安全 procd 启动脚本
│   └── etc/config/appdpi       # 默认安全配置（升级保留用户已有配置）
├── install-u60pro.sh           # 一键安装 / 卸载脚本
└── README.md
```

## 从源码构建 / Build from Source

在具备 OpenWrt `aarch64_generic_musl` 工具链（含 `libpcap` 与 `zlib`）的 Linux 编译机上执行：

```bash
OPENWRT_DIR=/path/to/openwrt bash appdpi/scripts/build-u60pro.sh
```

可选环境变量：`APPDPI_REPO`、`APPDPI_REV`（覆盖默认锁定的上游提交）、`WORK_DIR`、`CC`、`TARGET_INC`、`TARGET_LIB`。

构建完成后会在 `appdpi/release/` 下生成：
- `appdpi-u60pro-<rev>-bundle.tar.gz`
- `appdpi-u60pro-<rev>-bundle.tar.gz.sha256`

## 一键部署与卸载 / Install & Uninstall

上传 bundle 与 `install-u60pro.sh` 到 U60 Pro 后执行：

```sh
sh install-u60pro.sh --bundle appdpi-u60pro-<rev>-bundle.tar.gz
```

卸载（保留 `/etc/appdpi/state` 历史记录）：

```sh
sh install-u60pro.sh --uninstall
```

> 说明：如本机未配置 `geoip` 数据库，默认保持关闭；如需启用，将合法 `.dat/.db` 放入 `/etc/appdpi/geoip/` 并在 `/etc/config/appdpi` 中启用 `geoip` 即可。

## 致谢 / Acknowledgements

- **[appdpi/appdpi](https://github.com/appdpi/appdpi)** — 纯 C 应用识别与流量统计引擎、规则库与 LuCI 面板（MIT License）。
