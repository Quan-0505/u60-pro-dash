# Phase 2 · 小屏、6060 与桌面观测端的共享契约

> 本文记录阶段设计。现行构建、归档、安装包校验和输出路径以 [Phase 5 交付手册](phase-5.md)为准。

本阶段在 Phase 1 的本地提交 `d87d5b0` 上提取 [core-protocol](../core-protocol/)。现役小屏、6060、M9 仍分开构建和授权。仓库根目录是构建上下文，单独拷贝小屏、Web 或观测端子目录时会缺少同级共享库。Phase 5 起，已冻结的 M9 使用当时的共享库，现役四库由 `./xtask framework` 单独交付。

## 接入边界

| 数据 | 单一来源 | 使用方式 |
| --- | --- | --- |
| 实时事件及设备状态 | `telemetry::TopicEvent`、`Snapshot` | `zte-agent` 保持 SSE v1 格式。5.15 和 6060 在各自连接上验证 `hello`、序号、错误和初始数据年龄。时间戳、重连、鉴权由各端管理 |
| 射频与载波 | `telemetry::Radio`、`aggregate_carriers` | 共享 4G/5G 选择、信号格和无服务判定。小屏保留载波去重。M4 保留历史采集范围与精度 |
| 流量与供电 | `Traffic`、`Power` | 速率使用 B/s，累计量使用 B。只在显示时转成 Mbps 或 KB/s。供电依据物理连接、OTG、充电及旁路状态判别，充电上限和设备写入仍由原服务管理 |
| M4 观测 | `observer::Sample`、`history` | insight 和 mirror 使用同一套样本及分段聚合。`Snapshot::from_observer` 与浏览器 `observer` 接收已校验的 M4 sample。WAN 字节差除以 1 至 20 秒采样间隔，重置和缺样时速率未知。M4 没有供电与累计计数，保留空值。桌面端将鼠标悬停在采样时间上可核对 CPU 和上下行速率 |
| 三地互联与服务 | `projection::Facts`、`SiteView`、`project` | M5 v1 只读输出按小屏与 Web 分开。检查时钟、新鲜度、三个站点、保护规则、已验证路径和探测。区分 WG 主用、TS 接管、备用异常、双路故障和证据不足。Web 附独立过期时间 |
| M7 回顾 | `review::Report`、`attach` | 检查版本、时间、覆盖范围及与当前快照的对应关系。小屏仅获摘要，Web 接收经校验的报告。桌面历史、确认操作和文件权限保留在原进程 |

`core-protocol` 版本 `0.1.0` 属于库自身，现有 SSE v1、M4、M5 v1、M7 和 RGB565 帧 ABI v1 保持兼容。库只依赖 serde 和 serde_json，不读设备、文件或系统时钟，不包含网络、写操作或绘图库。未新增端口、采样任务和管理权限。原始 SSE 仅服务原鉴权通道，不得转发到 M5 或历史导出。

6060 的概览、信号详情和系统资源页通过 `useTelemetry` 读取共享快照。信号与 CPU 在送达时超过 4 秒即不显示。无服务时忽略同一条记录里残留的频段、主载波和辅载波测量。实时 CPU 为零时显示零，缺失时显示破折号。此策略仅适用于只读展示，设备设置和写入确认仍使用原有接口。

## 如何改动契约

1. 在 `core-protocol/src/` 维护模型和 `policy.rs` 的常数。`xtask generate` 同步浏览器常数、帧绑定和语言资源。`browser.js` 是 6060、M9 只读门户和桌面共用的浏览器适配器，`browser.d.ts` 提供类型。Rust 与浏览器的计算逻辑分别实现，改动时须更新两端及差分样例。
2. 缺失、过期或不可信的值用 `None/null`，实测零保持为零。没有 operating 主题的旧服务与已订阅但读取失败分开处理。连接正常时服务可能省略未变化的读数，按送达年龄检查。接口名、主机、原始诊断和凭据不得加进公共投影。
3. M9 兼容对照使用固定的[历史清单](../archive/README.md)。`tools/deploy-kit/baseline/contracts.json` 记录受保护输入，更新时只调整实际变更项。保持 `arm64.txt`、`frames.sha256`、`scenes.sha256` 和 `frame_v1` 不变。不要用候选输出重录基准来消除差异。

## ARM64 可复现构建

下文记录 Phase 2 做法。当前设备构建见 [Phase 3 验收](phase-3.md)。

小屏沿用自己的 Cargo 工作区和锁文件。Cargo 计算工作区外依赖的编译标识时会带入检出路径。设备构建在忽略的 `native/out/` 中临时创建 `core-protocol` 相对符号链接，使用 Cargo 的 `paths` 指向这份源码，校验编译产物关联的清单后移除链接。失败也会清理本次创建的链接，已有同名文件不会被覆盖。主工作区和宿主机测试保持原路径。

验证时在不同目录、独立的 Cargo 输出和缓存下分别执行完整验收与 `xtask build`。使用同一 SDK、工具版本、前版材料和提交，逐字节比较程序、安装包、回滚包和清单。

## 验证与回退

从仓库根目录运行。快速校验不需要设备，跨端对照需要已缓存的 Rust 依赖和 Node。若使用独立 Cargo 输出目录，传入实际的 contract 可执行文件路径。

```bash
python3 -IB -X utf8 xtask check
node observatory/console/tests/run.cjs
cargo test --offline --locked -p core-protocol --lib
cargo build --offline --locked -p core-protocol --example contract
node core-protocol/tests/parity.cjs target/debug/examples/contract
./xtask gate p2 --lab --sdk "$U60_SDK"
```

差分测试以同一批合成输入比较 Rust 与浏览器的每个字段，同时对照 M5 的小屏、Web 和桌面站点状态。完整验收另跑原有宿主机、浏览器、隔离启动和 QEMU ARM64 套件。新增 18 项共享层测试独立计数，不能替代原有 99 项小屏测试。120 张屏幕图和 28 个原生场景继续逐项比对 Phase 1。

离线依赖、打包及验证方式见 [Phase 1 手册](phase-1.md)。打包时给 `gate p2` 加 `--base`、`--previous` 和 `--previous-init-sha256`，分别指向可信 M7 启动材料、已验收的上一版安装内容及独立核实的启动脚本摘要。安装包与回滚包只覆盖 5.15 小屏。6060 与桌面观测端按各自交付方式更新，不能靠小屏包回滚。源码回退时整组回退共享层、调用方、锁文件和 M9 输入清单。离线报告不证明实际设备的帧时、常驻内存或触控表现。
