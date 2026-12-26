# DaedNext (Rust `daed v3.3.0`) for U60 Pro (MU5250)

[简体中文](#简体中文) | [English](#english)

本目录提供面向 **U60 Pro (`MU5250` · Mainline Linux `7.3.9` + OpenWrt `25.12.7`)** 的 **DaedNext (`v3.3.0`) + DaeNext Rust 原生 eBPF 引擎** 纯源码补丁、交叉编译脚本、Vantage 风格 LuCI 内嵌页与一键部署工具。

> 本目录**仅包含纯源码补丁与通用模板**，不包含预编译二进制、个人数据库、账号密码或任何节点订阅信息。

---

## 简体中文

### 核心特性

- **原生 Rust eBPF 数据面**：在 U60 Pro Linux `7.3.9` 内核上直接跑 `tcx` + `netkit` + `cgroup-bpf-link`，兼容高通 `rmnet_data0` RAW-IP 网卡（`sipa-rawip.patch`），并与 `u60-ipa-accel` 硬件流表卸载共存。
- **8 份锁定 SHA-256 补丁**（见 [source/upstream.json](./source/upstream.json)）：
  - 原有 4 份：`sticky-ip-full.patch`、`sipa-rawip.patch`、`bpf-lpm-enomem-retry.patch`、`direct-tcp-traffic-accounting.patch`
  - 新增 4 份源自 `olicesx/dae@kdae` 的后端优化：
    1. `kdae-tls-http-sniffing-reassembly.patch`：`<5B` TLS 记录头、跨记录 ClientHello 重组与 HTTP 方法前缀分片嗅探；
    2. `kdae-dns-tc-tcp-retry.patch`：UDP DNS 截断应答（`TC=1`）自动改走 TCP 重试；
    3. `kdae-routing-param-validation.patch`：严格拦截裸值路由函数里误写的命名参数键；
    4. `kdae-disable-thp.patch`：支持 `DAED_DISABLE_THP=1`（`init.d/daed` 已默认开启），降低小内存常驻 RSS。
- **Vantage 风格 LuCI 内嵌入口**：自动挂载到左侧 **`状态 → Rust DAED`**（`admin/status/daed`，紧跟「应用识别」下方），使用 `luci-mod-system-init` 权限，旧会话刷新即可见；页面顶部带运行状态胶囊、重载配置、刷新与独立打开按钮，自适应浅色/深色主题。
- **无污染 DNS 与一键回切**：示例模板 [u60pro-example.dae](./overlay/usr/share/daed/u60pro-example.dae) 预设 `dns.bind: '127.0.0.1:5353'`，可无缝对接 OpenWrt `dnsmasq`；附带 `/usr/libexec/u60-switch-proxy` 在 `daed` 与 `mihomo` 之间一键切换。

### 方式 A：在 Linux 编译机从源码打包

准备工具：`git`、`python3`、`node`/`pnpm`、`rustup`、`curl`、`tar`、`gcc-aarch64-linux-gnu`、`g++-aarch64-linux-gnu`。

```bash
cd daednext
bash scripts/build-u60pro.sh ./release
```

产出：`release/daednext-u60pro-v3.3.0-bundle.tar.gz`（内含 `daed-arm64` 静态二进制、WebUI、GeoData、`overlay/` 与 `install-u60pro.sh`）。

### 方式 B：一键部署到 U60 Pro

上传整合包到设备后执行：

```bash
scp release/daednext-u60pro-v3.3.0-bundle.tar.gz daednext/install-u60pro.sh root@192.168.0.1:/tmp/
ssh root@192.168.0.1 'sh /tmp/install-u60pro.sh --bundle /tmp/daednext-u60pro-v3.3.0-bundle.tar.gz'
```

也可以使用 `rust-daed-u60pro.apk`（例如来自 `Quan-0505/rust-daed` Release）配合本仓库最新的 LuCI `overlay/`：

```bash
scp rust-daed-u60pro.apk root@192.168.0.1:/tmp/
scp -r daednext/install-u60pro.sh daednext/overlay root@192.168.0.1:/tmp/
ssh root@192.168.0.1 'sh /tmp/install-u60pro.sh --apk /tmp/rust-daed-u60pro.apk'
```

> 可选参数 `--enable-dnsmasq` 会备份 `/etc/config/dhcp` 并让 `dnsmasq` 转发至 `127.0.0.1#5353`。建议先在 WebUI 导入配置并确认 `dns.bind: '127.0.0.1:5353'` 正常工作后，再启用该转发。

### 首次登录与建议配置

1. 打开 `http://192.168.0.1`，强刷（`Ctrl+F5`）后进入 **`状态 → Rust DAED`**（或直接访问 `http://192.168.0.1:2023`）。
2. 首次创建管理员账号并登录。
3. 参考 `/usr/share/daed/u60pro-example.dae` 配置关键项：
   - **Global**：`lan_interface: br-lan`、`wan_interface: rmnet_data0`、`dial_mode: domain++`。
   - **DNS**：`bind: '127.0.0.1:5353'`、`bootstrap: '119.29.29.29:53'`、`geosite:cn -> alidns`、`fallback: googledns`。
   - **Routing**：顶部保留 `pname(tailscaled)`、你的实际 WireGuard/Tailscale UDP 端口、私网及 IPv6 ULA（`fc00::/7`、`fe80::/10`）的 `must_direct` 规则。
4. 导入你的订阅或节点并创建 `proxy` 分组，先做校验预览，再启用运行态。
5. 如需让 LAN 终端通过 `192.168.0.1` 直接拿到无污染 DNS，在 U60 Pro 上执行：
   ```sh
   uci set dhcp.@dnsmasq[0].noresolv='1'
   uci -q delete dhcp.@dnsmasq[0].server
   uci add_list dhcp.@dnsmasq[0].server='127.0.0.1#5353'
   uci commit dhcp && /etc/init.d/dnsmasq restart
   ```

### 卸载与切换

```sh
# 切换查看状态 / 与 mihomo 互切
/usr/libexec/u60-switch-proxy status
/usr/libexec/u60-switch-proxy mihomo

# 卸载 DaedNext（保留 /etc/daed/daed.db 备份）
sh /tmp/install-u60pro.sh --uninstall
```

---

## English

### Highlights

- **Native Rust eBPF dataplane**: Runs `tcx` + `netkit` + `cgroup-bpf-link` on U60 Pro mainline Linux `7.3.9`, with Qualcomm `rmnet_data0` RAW-IP support (`sipa-rawip.patch`) coexisting with `u60-ipa-accel` hardware flowtable offload.
- **8 SHA-256-locked patches** (see [source/upstream.json](./source/upstream.json)):
  - Core patches: `sticky-ip-full.patch`, `sipa-rawip.patch`, `bpf-lpm-enomem-retry.patch`, `direct-tcp-traffic-accounting.patch`.
  - Backend optimizations ported from `olicesx/dae@kdae`: TLS/HTTP split sniffing & ClientHello reassembly, DNS `TC=1` TCP retry, strict routing parameter validation, and `DAED_DISABLE_THP=1` memory control (enabled by default in `init.d/daed`).
- **Vantage-styled embedded LuCI page**: Mounted at **`Status -> Rust DAED`** (`admin/status/daed`, right below AppDPI) using `luci-mod-system-init` ACL so existing sessions see it after a refresh, adapting automatically to Vantage light/dark mode.
- **Leak-free DNS & safe switching**: [u60pro-example.dae](./overlay/usr/share/daed/u60pro-example.dae) binds DNS to `127.0.0.1:5353` for OpenWrt `dnsmasq` forwarding, and `/usr/libexec/u60-switch-proxy` toggles cleanly between `daed` and `mihomo`.

### Option A: Build from Source

On a Linux build host with `git`, `python3`, `node`/`pnpm`, `rustup`, `curl`, `tar`, `gcc-aarch64-linux-gnu`, and `g++-aarch64-linux-gnu`:

```bash
cd daednext
bash scripts/build-u60pro.sh ./release
```

Output: `release/daednext-u60pro-v3.3.0-bundle.tar.gz`.

### Option B: Deploy to U60 Pro

```bash
scp release/daednext-u60pro-v3.3.0-bundle.tar.gz daednext/install-u60pro.sh root@192.168.0.1:/tmp/
ssh root@192.168.0.1 'sh /tmp/install-u60pro.sh --bundle /tmp/daednext-u60pro-v3.3.0-bundle.tar.gz'
```

Or deploy using a `rust-daed-u60pro.apk` package plus the latest `overlay/` from this repo:

```bash
scp rust-daed-u60pro.apk root@192.168.0.1:/tmp/
scp -r daednext/install-u60pro.sh daednext/overlay root@192.168.0.1:/tmp/
ssh root@192.168.0.1 'sh /tmp/install-u60pro.sh --apk /tmp/rust-daed-u60pro.apk'
```

Pass `--enable-dnsmasq` only after you have configured `bind: '127.0.0.1:5353'` in DaedNext.

### First-Run Setup & Uninstall

1. Open `http://192.168.0.1` -> **`Status -> Rust DAED`** (or `http://192.168.0.1:2023`) and create your admin account.
2. Mirror `/usr/share/daed/u60pro-example.dae` for `lan_interface: br-lan`, `wan_interface: rmnet_data0`, `dial_mode: domain++`, `dns.bind: '127.0.0.1:5353'`, and bypass rules for your tunnel ports and private/ULA subnets.
3. Import your own subscriptions/nodes, validate/preview, then start the runtime.
4. Uninstall cleanly (preserving `/etc/daed/daed.db`) with `sh /tmp/install-u60pro.sh --uninstall`.

---

## Upstream Credits / 上游致谢

- [ksong008/DaedNext](https://github.com/ksong008/DaedNext) & [ksong008/DaeNext](https://github.com/ksong008/DaeNext) — DaedNext WebUI & native Rust eBPF engine
- [daeuniverse/dae](https://github.com/daeuniverse/dae) & [olicesx/dae (kdae)](https://github.com/olicesx/dae/tree/kdae) — Original `dae` architecture & `kdae` backend optimizations
- [Quan-0505/rust-daed](https://github.com/Quan-0505/rust-daed) — Patch lockset & multi-target packaging
- [Loyalsoldier/v2ray-rules-dat](https://github.com/Loyalsoldier/v2ray-rules-dat) — `geoip.dat` / `geosite.dat` rulesets
