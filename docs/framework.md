# U60 仪表盘框架

这是 Rust 2024 工作区，使用 Rust 1.92 或更高版本。无需路由器、OpenWrt SDK、显示服务器、Slint 或原生 C 绘图库。包内保留四个库、模拟屏示例、协议对照样本、两份只读站点判断脚本、依赖锁与 MIT 许可。依赖源码需由使用者的 Cargo 缓存提供。

## 从解压目录运行

先根据交接方独立提供的摘要核对压缩包。解压后在包含 `Cargo.toml` 的目录里执行。第一次准备缓存可在可信网络环境按锁文件执行 `cargo fetch --locked`。

```sh
sha256sum -c SHA256SUMS
cargo test --offline --locked --workspace --all-features --lib
cargo run --offline --locked -p screen-engine --example headless
cargo run --offline --locked -p adapter-firmware --example manifest
```

示例取一帧模拟射频读数，画出信号条，逐像素核对预旋转 180° 的 RGB565 结果，再确认同样的场景不会重复刷新。输出的三格信号来自合成样本。示例全部使用内存屏，不会枚举设备。

| 库 | 可复用的接口 |
| --- | --- |
| `core-protocol` | `telemetry::Snapshot`、M5/M7 投影、历史统计与浏览器适配 |
| `adapter-firmware` | `DeviceAdapter`、`CapabilitySet`、`Stock515`、`Mwrt739` 和 `Mock` |
| `hal-device` | `Display`、`InputSource`、`Backlight`、`MockHal`。在 Linux 上显式启用 `linux` 才构建真实硬件接口 |
| `screen-engine` | 页面注册、导航、覆盖层、手势、主题、`FastCompositor` 与 `Rgb565` |

## 在另一个项目中使用

保持解压后的四个目录相邻。下例假定使用方项目与框架目录并列，版本号以实际压缩包为准。

```toml
[dependencies]
core-protocol = { path = "../u60-framework-0.1.0/core-protocol" }
hal-device = { path = "../u60-framework-0.1.0/hal-device" }
adapter-firmware = { path = "../u60-framework-0.1.0/adapter-firmware" }
screen-engine = { path = "../u60-framework-0.1.0/screen-engine" }
```

从 `screen-engine/examples/headless.rs` 开始接入。现有合成器针对 320×480、紧密排列且旋转的缓冲区，返回 `Skipped` 时由调用方绘制完整软件帧。新机型需要明确声明适配能力。授权、传输、设备写入和业务页面由应用提供。7.3.9 保持只读。

如需对照浏览器，使用 Node.js 24，在 Linux 默认目标目录下运行下列命令。测试会启动本机协议样例进程，输入合成数据。

```sh
cargo build --offline --locked -p core-protocol --example contract
node core-protocol/tests/parity.cjs target/debug/examples/contract
```

原厂 5.15 完整界面和设备安装流程在主仓库单独维护。框架包中没有设备凭据、启动脚本、安装包或原生 GPL 绘图代码。第三方 Rust 依赖沿用各自许可。
