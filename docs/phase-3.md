# Phase 3 · 硬件与固件边界

> 本文记录阶段设计。现行构建、归档、安装包校验和输出路径以 [Phase 5 交付手册](phase-5.md)为准。

下文记录 Phase 3 的接口和构建方式。当前小屏引擎、设备特性与验收见 [Phase 4](phase-4.md)。

现役构建仍选用原厂 5.15。Linux 驱动在设备构建中启用。固件选择由接入端显式指定，不根据断线、字段缺失或机型字符串自动切换。7.3.9 仅有离线只读投影，未接入设备控制或安装流程。

```text
u60-screen-515 ──→ hal-device                    设备 I/O 与内存面板
       ├────────→ adapter-firmware ──→ core-protocol
       └───────────────────────────→ core-protocol
```

## 硬件

- [hal-device](../hal-device/src/lib.rs) 的 `Display::with_surface` 在一次会话内借用一份面板映射。`Surface` 校验 320×480 RGB565 布局和行距。`Rect` 使用物理坐标，右、下边界不包含在更新区内。预旋转帧直接写入映射，只提交脏区。Slint 接管时整帧重绘一次，不重复旋转。
- `InputSource` 处理触控校准、丢事件取消及电源键。按下不足 900 ms 后松开算短按，持续 1500 ms 只触发一次长按，中间区间不触发。`WakePolicy` 屏蔽息屏期间的触控，电源键唤醒后，原来的手指须先离屏。`Backlight` 控制亮度。退出时驱动释放触控、恢复背光及原显示状态。
- 默认 `MockHal` 提供缓冲区、脏区记录、输入、模拟时间和亮度。测试无需访问设备节点。Slint 事件分发、动画节拍、锁屏和关机确认留在小屏。C 绘图与帧 ABI 没有移入这两个 MIT 库。

## 固件与页面

[DeviceAdapter](../adapter-firmware/src/lib.rs) 只产出共享的 `Snapshot` 和 `CapabilitySet`。连接、会话、Bearer 鉴权、轮询、确认和提交仍由原调用方负责。`./xtask capabilities` 输出[能力矩阵 v1](../adapter-firmware/src/capability.rs)，覆盖 27 组、85 个入口。

| 来源 | 三个本地入口以外的能力 | 数据与限制 |
| --- | --- | --- |
| 原厂 5.15 | 77 个原有 6060 接入，5 个按响应判定 | `Stock515` 借用已检查时效的主题。`agent` 只表示可交给原处理器，实际写入仍受鉴权、字段、确认和回读限制 |
| Mwrt 7.3.9 | 4 个只读，78 个未开放 | `Mwrt739::read` 只投影信号、实时流量、系统资源与电池。不推断日月流量、聚合载波或控制能力 |
| Mock | 7 个动态演示，75 个静态目录预览 | 四个遥测页加快捷控制、移动模式和省电。演示期间不轮询、不接收实时样本、不下发写请求 |

三个本地入口为屏幕偏好、屏幕锁和操作历史。未知标识拒绝访问。7.3.9 字段对照 `Mwrt-Mu5250` 的 `rootfs-overlay/usr/sbin/u60-modemd`（`0b84da62`）。校验 `ok`、秒级时间戳和注册状态，按共享主题时效丢弃过期值。`rx_bps` 和 `tx_bps` 除以 8 转为字节每秒，累计字节不换算。只提取白名单字段，不保留原始响应。

- STC 同时检查参数与状态。UPnP 兼容三个键。QoS 识别固件开关。VPN 只展示有合法读数的字段。域名过滤区分空对象和空规则表。
- 明确不支持时显示原说明。通信、鉴权或格式异常单独处理。确认后先重读相应配置，变化或失联会撤销未发送的写请求。域名删除只核对一次规则与开关。
- 充电扩展和旧版表单分开判定，禁止用过时表单跨接口写入。性能及带宽模式提交前复查支持状态。

## 离线验收

从仓库根目录运行。依赖、隔离与可信归档说明见 [Phase 1](phase-1.md) 和 [Phase 2](phase-2.md)。

```bash
python3 -IB -X utf8 xtask check
cargo test --offline --locked -p hal-device --lib
cargo test --offline --locked -p hal-device -p adapter-firmware --all-features --lib
./xtask capabilities
./xtask gate p3 --lab --sdk "$U60_SDK"
```

完整验收分别计数三库、原有服务、M9 和小屏。ARM64 保留原 99 项名称并另查 10 项接入测试。截图和原生场景与 Phase 1 的原始 120 + 28 份摘要逐项比较。跨端契约继续使用 Phase 2 的合成样本。仿真不能证明实机帧时、RSS 或物理触控表现。

设备构建临时使用 `.u60-work/screen-source/`。入口清单只重定位同级库，使用相对链接引用实际源码、资源和锁文件，保持传递依赖关系。工具检查 Cargo 产物的清单来源，并清理本次创建的工作区。已有同名目录不会覆盖。同一检出不能同时运行两次设备构建。

修改能力时先核实响应和可写条件，再更新适配层、正反例及目录映射。用 `cargo run --locked --offline -p adapter-firmware --example manifest` 审阅三列差异。`contracts.json` 中的 `capabilities_v1` 固定按键排序、无空白 JSON 的 SHA-256。历史 M9 用[归档点](../archive/README.md)的工作区和锁文件重建，日常变更无需更新其清单。不得通过重录屏幕基线消除差异。

## 打包与回退

```bash
./xtask gate p3 --lab --sdk "$U60_SDK" --base "$M7_DIR" \
  --previous "$P2_DIR" --previous-init-sha256 "$TRUSTED_P2_INIT_SHA256"
./xtask verify "$OUTPUT/pair" --sha256 "$TRUSTED_MANIFEST_SHA256"
```

`P2_DIR` 是已验证的 Phase 2 安装内容。安装包和回滚包只针对原厂 5.15 小屏，均保存在仓库外。回滚到 Phase 2 需要前版内容和独立摘要，首次从 M7 迁移才省略两项前版参数。源码回退时整体恢复 Phase 2，包括锁文件、M9 清单和构建工具。命令不会部署、发布或切换设备系统。
