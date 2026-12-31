# 原生小屏开发

现役小屏位于 `u60-screen-515/`。根目录的四个共享库提供状态、能力、硬件与页面引擎。本目录保留独立 Cargo 工作区、5.15 业务页面、Slint 视图和原生 C 后端。19 组共 85 个入口，按 [assets/catalog.json](assets/catalog.json) 注册。

## 交互边界

[融合版](README.md)使用动态 Bento 锁屏、上滑解锁与预旋转 180° 合成。仅电源键可以唤醒息屏。锁屏与密码、长按菜单、下拉控制中心的输入优先级见 [Phase 4](../docs/phase-4.md)。控制中心关闭后要返回原子页，并保留编辑状态。普通桌面演示只能验证共享页面，不能代替原生界面和手势测试。

### 经典界面的锁屏与密码

启动、熄屏和手动锁屏后，屏幕进入**只读状态看板**：网络制式、上下行网速、信号强度和电量仍然可见，数据与主页共用同一模型。设置、短信和其他操作入口受锁定状态约束。

长按「长按解锁」至少 1 秒后松开；移出按钮会取消。默认仅用长按防误触。在「设备 → 锁屏与密码」可开启可选的 **6–12 位数字密码**，需要输入两次确认；修改或关闭时必须验证现有密码。开启后，长按只进入数字键盘，正确验证后才能操作。触摸唤醒只亮屏，保持锁定。

密码以独立随机盐的 Argon2id 校验值保存（19 MiB、2 次迭代、1 lane），不保存明文，不写日志，也不发送到网络。密码输入在 Rust 内存里处理，界面只持有掩码；哈希计算在工作线程完成。连续 5 次错误后等待 30 秒，之后递增到最多 5 分钟。尝试计数在开始校验前持久化，重启程序后保留；验证结果未能保存、配置损坏或验证被取消时不放行。

私有文件位于外观文件同级的 `.screen-private/screen-lock.private.json`（目录 0700、文件 0600），设备端对应 `/data/local/tmp/u60-native-screen/.screen-private/`。修改外观不会清除密码。

这是**自定义屏幕程序的操作锁**。试运行结束后原厂 UI 按原厂规则工作；该锁不修改原厂界面、网页后台认证、ADB 或 SSH，也不防御已有 root 权限的管理员。忘记密码时，可在已授权的 root 终端结束试运行后，将该私有文件移出原位置，再运行程序重新设置；程序不会自动清除损坏的密码配置。

## 在电脑上运行

需要 Rust 1.92 或更新版本、Cargo，以及 Linux 桌面的 X11 或 Wayland 运行库。默认使用 Winit + 软件渲染，不依赖 GPU 加速。命令均从仓库根目录执行：

```bash
bash u60-screen-515/native.sh preview
```

窗口逻辑尺寸固定为 320×480；桌面系统可能按显示缩放比例放大。左右方向键切换一级导航，Escape 返回，空格熄屏/唤醒，鼠标拖动滚动。外观默认保存在被 Git 忽略的 `u60-screen-515/appearance.json`。

```bash
# 指定初始页面和浅色；也可在界面内切换
bash u60-screen-515/native.sh preview --page screen-prefs --light

# 不需要图形桌面的截图；使用与设备一致的 RGB565 软件渲染
bash u60-screen-515/native.sh snapshot /tmp/u60.png --light --page tailscale-network
```

`--page` 支持 `overview`、`network-menu`、`apps`、`device-settings`、分类 ID 及功能 ID；完整列表在 `assets/catalog.json`。例如 `wifi2`、`nr-bands`、`wireguard`、`agent-update`、`screen-lock`。`--screenshot /tmp/lock.png --page lock` 输出锁屏。离屏演示截图可以展示未设密码的页面；提供了密码配置时仍保留锁屏。设备运行无法使用截图模式绕过锁定。

## 构建设备程序

设备管理端使用 6060。离线测试只读合成样本，不运行真实连接命令。旧的后台接入和 ADB 试用步骤保存在[历史快照](../archive/README.md)的 `legacy/u60-screen-515/NATIVE.md`，不能用于当前安装。

### Tailscale 连通性检测

「应用 → Tailscale 网络」独立显示服务状态、目标路由、目标 TCP 服务和热点转发规则。在「检测目标」输入 `IP:端口` 或 `[IPv6]:端口`；留空关闭检测。初始目标为空，不绑定任何网段或使用地点。设置只保存在本机偏好文件，不随源码发布。

仅当该页面亮屏解锁且 Tailscale 已连接时，每 30 秒检测一次；结果 60 秒后过期。锁屏/熄屏取消进行中的检测。程序先检查实际路由，再将 TCP socket 绑定到 `tailscale0`，防止路由变化后从蜂窝网络探测目标。检测不改变路由或防火墙，不向目标发送应用层数据。

「热点转发规则已配置」要求 IP 转发开启、当前 LAN 网段匹配，以及本项目管理的转发/回程/NAT 规则齐全。兼容旧部署的规则标记。这只能确认规则存在；**U60 的 TCP 连接成功也不能替代热点客户端的实际访问测试**。桌面经隧道读取 agent 状态时，不从电脑代替设备探测，会提示到机身屏幕检测。

也可在设备终端配置或检查，不接管显示（示例目标需替换）：

```sh
/data/local/tmp/u60-native-screen/u60-screen --prefs /data/local/tmp/u60-native-screen/appearance.json --set-probe-target 10.20.0.10:443
/data/local/tmp/u60-native-screen/u60-screen --check-target 10.20.0.10:443
```

终端配置应在屏幕程序退出时执行，避免运行中的旧偏好覆盖它。检查只输出路由、TCP、转发规则和耗时，不输出目标地址或后台凭证；IPv6 需按设备实际路由配置使用，目前配套网关部署工具只配置 IPv4 子网。

### 交叉编译

```sh
./xtask build --sdk "$U60_SDK"
./xtask build --backend slint --sdk "$U60_SDK"
./xtask visual --sdk "$U60_SDK"
```

默认设备组合为 `device-hal` 和 `native-rgb565`。软件版本仅作对照。`native/build.sh` 由构建入口调用，`service/trial515.sh` 由打包工具按候选程序和回退材料生成。请勿手工回填摘要。安装与回滚的输出及校验方式见[交付手册](../docs/phase-5.md)。

## 代码分工

| 位置 | 职责 |
| --- | --- |
| [硬件层](../hal-device/) 与 [设备循环](src/device/) | DRM、输入、背光、息屏与电源键 |
| [适配器](../adapter-firmware/) 与 [业务页面](src/features/) | 固件能力、降级说明、表单处理和确认动作 |
| [引擎](../screen-engine/) 与 [应用](src/app/) | 注册、导航、覆盖层、主题和业务状态 |
| [原生后端](src/backend.rs) 与 [帧契约](frame.schema) | 仅在选择原生绘图路径时链接 C 库 |
| [Slint 视图](ui/) 与 [交互逻辑](src/view.rs) | 主题、输入和二三级界面 |

## 验证与部署边界

```sh
bash u60-screen-515/native.sh test
./xtask gate p5 --lab --sdk "$U60_SDK"
```

离线验收对照屏幕用例名、帧摘要、注册顺序、五语演示与启动演练。界面、硬件或服务变更都需要记录验证范围。离线结果不能替代实测性能和功耗。
