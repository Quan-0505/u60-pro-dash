# Phase 5 · 独立框架与 5.15 本地交付

[独立框架](framework.md)供其他应用使用。[5.15 小屏](../u60-screen-515/)继续采用预旋转 RGB565 与 Slint 组合。管理端和[只读观测端](../observatory/)保留各自的进程、鉴权和写入边界。所有命令从仓库根目录执行，不连接路由器。

## 选择入口

| 命令 | 输出和检查范围 |
| --- | --- |
| `./xtask check` | 帧 ABI、目录、五语资源、浏览器契约、变更扫描、发布与回退负例 |
| `./xtask generate` | 由源文件重新生成帧绑定、语言资源、目录与契约派生文件。随后检查 Git 差异，原图和测试基线保持只读 |
| `./xtask capabilities` | 三套能力矩阵，按 [Phase 3 契约](phase-3.md)核对 |
| `./xtask framework` | 四个 MIT 库组成的独立源码包。解压到仓库外测试，然后运行模拟屏与协议对照 |
| `./xtask archive ../u60-history` | 从[归档点](../archive/README.md)恢复旧树一次，与开发构建隔离 |
| `./xtask test --lab` | 宿主机、6060、观测端、启动演练和归档兼容测试 |
| `./xtask visual --sdk "$U60_SDK"` | 两套 ARM64 测试、页面清单、固定时钟截图和 RGB 场景 |
| `./xtask build --sdk "$U60_SDK"` | 5.15 原生设备程序。增加 `--backend slint` 可单独编译经典软件界面进行对照 |
| `./xtask gate p5 --lab --sdk "$U60_SDK"` | 合并前的完整离线验收，包括独立包、主机、浏览器、ARM64 组件和双构建演示回放 |
| `./xtask release --sdk "$U60_SDK" --base "$M7_DIR" …` | 强制完整验收，另生成私有安装与回滚目录，无上传和部署步骤 |

旧阶段名 `p1` 至 `p4` 仅标记报告。离线回归统一使用当前工具。复现当时行为请检出相应历史提交。省略 `--lab` 的普通测试不含完整的隔离浏览器、M9 实验组与成品回放。

## 环境与输入

- 使用包含 `40fbad3` 和 `a3a8306` 的 Git 检出。保留前者用于变更扫描，后者用于恢复历史。快速检查需要 Python 3.11+、Git、Node.js 24 和 POSIX sh。Windows 可运行 `python -IB -X utf8 xtask check`，完整测试使用 Linux。
- 框架导出与打包要求干净工作树。离线准备好锁文件对应的 Cargo 和 npm 缓存。自定义 `CARGO_TARGET_DIR`、工具链、检出目录和输入材料均放在 `/tmp` 外。浏览器测试需要 Chromium、WebKit、Playwright 和系统库，普通用户须能读取它们。另需 BusyBox、SQLite 3、binutils 与 ARM64 QEMU 用户态工具。SDK 布局见 [环境清单](phase-1.md#直接运行)。
- 完整测试在可信的、允许创建挂载和网络命名空间的 Linux 测试环境中以 root 执行。仅启用回环，使用独立的 `/tmp`，部署脚本测试另行隔离进程。启动测试使用合成服务和临时根目录。项目没有下载或更新依赖的步骤。
- `test`、`gate`、`release` 可传 `--history "$HISTORY"`。每次先核验外部归档，再复制到临时目录。省略时从固定提交临时恢复。小屏源码、框架导出和翻译生成不经过旧补丁。
- 对照外部代理时可加入 `--proxy-fixtures "$SAMPLES"`，会强制启用 `--lab`。目录里准备 `geoip.dat`、`geosite.dat` 和 ARM64 `mihomo`，须符合[固定样本摘要](../tools/deploy-kit/baseline/proxy.json)。仅在隔离环境运行配置检查。报告的 `proxy` 项分别记录现役与 M9 的补测以及剩余未执行项。缺少此参数时保留每套服务的 8 项明确忽略。不得用私有日志、订阅或在线请求补齐。
- [只读 CI](../.github/workflows/check.yml)检查再生成、共享库、独立包、归档可恢复性和合成观测数据。完整 SDK 与私有材料只在可信编译机上使用。

## 生成交付物

只需要框架时运行 `./xtask framework`，取输出目录下的 `u60-framework-0.1.0.tar.gz` 和 `report.json` 中的 `framework.sha256`。包内含独立工作区、裁剪后的锁文件、许可、文档、测试样本与 `SHA256SUMS`。仅收录审核过的源码，依赖版本和摘要必须来自主锁文件。无需原仓库、M9、SDK 或设备即可[验证与使用](framework.md)。

需要本地安装与回滚时，从可信的独立记录取得上次 `pair/manifest.json` 的 SHA-256。`M7_DIR` 提供原始 `u60-native-dash` 和 `display.sh`。下例一次运行生成并验证所有产物，环境变量指向仓库外的材料。

```sh
export U60_TEST_BROWSER_CHANNEL=chromium
./xtask release --sdk "$U60_SDK" --history "$HISTORY" \
  --proxy-fixtures "$SAMPLES" --base "$M7_DIR" \
  --previous-pair "$PREVIOUS_PAIR" --previous-sha256 "$TRUSTED_MANIFEST_SHA256"
```

从 M7 首次迁移时同时省略两个 `--previous-*` 参数。若只有已验证的上一版散件，改用 [Phase 1 的输入方式](phase-1.md#生成安装包与回滚包)。`--base` 和上一版材料不得放入工作树。

- 程序更新时，生成的试用脚本与启动脚本绑定新程序、显示脚本和真实上一版。二进制相同且可信旧包与重新生成的所有成员和版本信息完全一致时，保留原回退目标并报告 `identical-rebuild`。同槽冲突、材料不符或构建时源码变动会停止打包。
- 以最终 `PASS` 给出的 `delivery/report.json` 所在目录为准。只有临时目录内所有校验成功才整体移入 `delivery/`。目录只含框架包、`u60-screen`、`demo.sha256`、`report.json`、`SHA256SUMS` 和 `pair/`。后者包含安装包、回滚包、清单和独立校验表。6060、观测组件与 M9 仅做编译和兼容验证，不随小屏安装。
- 单独保存输出的 `Delivery SHA-256` 和 `Manifest SHA-256`，依次用于整个目录与成对归档。校验值证明与可信记录一致，不提供签名身份。请勿把启动材料、校验记录、工作目录或安装包加入 Git。

```sh
./xtask verify-release "$DELIVERY" --sha256 "$TRUSTED_REPORT_SHA256"
./xtask verify "$DELIVERY/pair" --sha256 "$TRUSTED_MANIFEST_SHA256"
```

## 变更验收

1. 四库按 SemVer 同步版本。首个独立源码包为 `0.1.0`。补丁版本修复兼容问题，功能迭代升次版本。1.0 前的不兼容变更须升次版本并记录迁移办法。帧 ABI、页面清单、能力和安装清单分别版本化。
2. 固定 19 组、85 个功能入口、三份有序页面注册摘要及原 99 项 ARM64 用例名。核对默认原生构建与纯 Slint 的静态库选择，原生专用测试始终保留在设备构建中。
3. 原生构建核对 120 张 PNG 与 28 个 RGB 场景，纯 Slint 另对照 109 张共享截图。[演示摘要](../tools/deploy-kit/baseline/demo.json)来自 Phase 4 独立回放。108 个演示入口 × 5 种语言 × 2 种主题 × 2 个方向，在两套 ARM64 成品上分别输出 2,160 张截图。逐对比较同一演示路径并与旧摘要核对。演示不替代真实原生手势、锁屏和覆盖层测试。
4. 退回旧代码时以完整提交为单位，在独立工作树复核。设备部署另行确认当前系统、槽位、启动信任和[回退条件](phase-1.md#回滚边界)。`device: not-run` 表示仅离线通过，物理触控、充电直供、实际合成耗时及常驻内存仍需实机测量。
