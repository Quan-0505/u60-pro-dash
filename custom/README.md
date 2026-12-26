# U60 Pro 定制 OpenWrt 分支说明

本仓库基于上游开源仓库 [Jack-bin183/Mwrt-Mu5250](https://github.com/Jack-bin183/Mwrt-Mu5250)（基线提交 `1bfe091`），仅对**用户可见版本文字、管理域名与外部品牌链接**做清爽化定制，并保留所有内部 CSS 类名、DOM ID、`localStorage` 键名、自定义事件与内核/驱动结构不变。

## 一、核心定制改动

1. **固件版本后缀**：
   - `rootfs-overlay/usr/share/ucode/luci/version.uc`：
     `export const revision = '-20261222-r1', branch = 'OpenWrt 25.12.7';`
   - 概览页显示为：`OpenWrt 25.12.7 r33553-be3d18fc70 / OpenWrt 25.12.7 -20261222-r1`
   - `rootfs-overlay/usr/sbin/u60-modemd`：`openwrt_version` 改为 `'OpenWrt 25.12.7 -20261222-r1'`
2. **移除 `mwrt.me` 本地域名与自动回写**：
   - `rootfs-overlay/www/luci-static/resources/view/status/include/15_u60.js`：`管理域名 mwrt.me` → `管理地址 192.168.0.1`
   - `rootfs-overlay/www/luci-static/resources/view/u60/screen.js`：`mwrt.me · 192.168.0.1` → `192.168.0.1`
   - `rootfs-overlay/etc/config/dhcp`、`rootfs-overlay/etc/hosts`：移除 `mwrt.me` 映射
   - `rootfs-overlay/etc/hotplug.d/iface/25-u60-wifi-lan`：移除接口变更时自动回写 `mwrt.me` 的逻辑
   - `boot-dual-slot/u60-install.sh.in`：移除刷机时写入 `mwrt.me` 的段落
3. **前端视图与主题去品牌/外链**：
   - `kmods.js`：双槽位描述改为 `OpenWrt 25.12.7 主线系统`
   - `repeater.js`：默认 fallback SSID 改为 `U60Pro_5G`
   - `themes/mwrt/{header,sysauth}.ut`、`www/luci-static/mwrt/css/cascade.css`：移除品牌字样与外部链接（保留「移动版」与「退出」）
   - `www/u60/{index.html,manifest.webmanifest,app.js}`：统一改为 `OpenWrt` / `U60 Pro` 并移除外部链接

## 二、常用操作

### 1. 幂等同步到真机（带自动备份）
```powershell
powershell -ExecutionPolicy Bypass -File .\custom\apply-overlay.ps1 -Device 192.168.0.1
```
原始文件自动备份到真机 `/data/backup/custom-overlay-orig/` 与仓库上级目录 `..\branding-backup\`。

### 2. 回滚真机
将 `/data/backup/custom-overlay-orig/` 中对应文件按原路径拷回，并执行：
```sh
rm -rf /tmp/luci-indexcache* /tmp/luci-modulecache/
/etc/init.d/rpcd reload
/etc/init.d/dnsmasq reload
```

### 3. 同步上游更新与源码重编
```powershell
git fetch upstream
git rebase upstream/main
```
在 Linux 编译机上使用 `scripts/build-from-source.sh` 构建完整镜像。
