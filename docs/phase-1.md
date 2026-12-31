# Phase 1 · 5.15 离线验收与可回退构建

> 本文记录阶段设计。现行构建、归档、安装包校验和输出路径以 [Phase 5 交付手册](phase-5.md)为准。

基线为 [Quan-0505/u60-pro-dash 的 40fbad3](https://github.com/Quan-0505/u60-pro-dash/commit/40fbad347ee2da8fc652a9939d79cba57f53a8dd)。本阶段锁定现役原厂 5.15 B 槽的功能、画面与可部署产物。工具不连接路由器，不发布版本。真机验收单独记录。

## 开发边界

| 路径 | 当前职责 | 演进方式 |
| --- | --- | --- |
| `u60-screen-515/` | 现役小屏，独立 Cargo 工作区 | 在此保留 5.15 的交互、Slint 和 C 快路径 |
| `u60-screen/`、`refactor/` | M9 参考实现与分进程重建 | 冻结拼装结果，新增 5.15 功能无需再写补丁 |
| `zte-agent/`、`euicc/`、`u60-web/` | 根工作区与 6060 管理端 | 既有写操作鉴权保留在服务侧 |
| `observatory/console/`、`observatory/portal/` | 只读观测端 | 与管理端共用数据语义，保持独立入口 |
| `web/`、`design/` | 旧界面与产品定义 | 只用于参考和契约核对 |
| `xtask`、`tools/deploy-kit/` | 校验、测试、归档 | 使用 Python 标准库编排现有工具，不加入设备运行时 |

下一阶段再从现有快照、页面和只读投影提取共享契约，随后拆分 HAL、适配器、页面与渲染后端。Phase 1 不改变访问权限、轮询与分流策略。当前现役二进制仍含 GPL-3.0-or-later 绘图代码，来源见 [小屏许可说明](../u60-screen-515/README.md#许可说明)。

## 直接运行

从包含基线提交的完整 Git 检出执行。轻量检查需要 Python 3.11+、Git、Node.js 和 POSIX sh。Windows 可用 Git for Windows 提供的 sh。

```bash
python3 -IB -X utf8 xtask check
node observatory/console/tests/run.cjs
python3 -IB -X utf8 observatory/tests/retention.py
```

完整检查使用隔离 Linux 编译环境。所有依赖事先缓存，检出、SDK 和缓存目录须放在 `/tmp` 之外。请使用干净的独立工作树，`npm ci` 会重建依赖，Web 构建会写入忽略的 dist。

- Rust 满足现有 Cargo 清单，安装 `aarch64-unknown-linux-musl` 标准库、QEMU 用户态 ARM64、C 编译环境、BusyBox、util-linux、iproute2 和 `/usr/bin/sqlite3`。Rust 测试使用 `--locked --offline`。
- Node.js 24、锁文件对应的 npm 缓存、Playwright Chromium 和 WebKit 及系统依赖。浏览器测试在非特权身份下运行，确保该身份可读相应的浏览器与依赖目录。
- 交叉工具链目录由 `--sdk`、`U60_SDK`、兼容变量 `WORK` 或仓库下忽略的 `.u60-sdk/` 指定。需要唯一的 `openwrt/staging_dir/toolchain-aarch64_generic_gcc-*_musl/bin/`、`openwrt/staging_dir/target-aarch64_generic_musl/usr/lib/libz.a` 以及 `freetype-musl/{include/freetype2,lib/libfreetype.a}`。分开放置可用 `STAGING_DIR` 和 `U60_FREETYPE`，显式 `--sdk` 优先。
- `--lab` 需要在可信、可创建挂载和网络命名空间的 Linux 测试环境内以 root 运行。工具只在新命名空间内启用回环和临时 tmpfs，已预先隔离的环境可直接复用。启动演练只在临时 chroot 内运行合成服务。权限不足会阻止完整验收。

```bash
export U60_TEST_BROWSER_CHANNEL=chromium
./xtask gate p1 --lab --sdk "$U60_SDK"
```

| 命令 | 作用 |
| --- | --- |
| `./xtask generate` | 再生成帧绑定、预览和五语派生资源，保留金样与页面源目录 |
| `./xtask check` | 校验接口、私密信息与变更体积、打包负例、冻结输入。M9 重建已迁到 `xtask archive` |
| `./xtask test --lab` | 增加宿主机、启动演练、控制台、两套 Web、浏览器预览与隔离触控测试 |
| `./xtask visual` | 用 QEMU 运行原始 ARM64 测试，比较独立截图程序和原生画面 |
| `./xtask build` | 生成静态 ARM64 屏幕程序，不代表完整验收 |
| `./xtask gate p1 --lab` | 顺序完成上述校验、测试与构建，有可信基线时同时打包 |
| `./xtask release --lab --base …` | 完整构建并强制生成本地成对归档，无发布步骤 |

不带 `--lab` 时不含扩展触控、归档轮换、旧管理页和预览套件。每次构建独立写入 `.u60-work/<运行目录>/`，只有成功完成才生成 `report.json`。报告标明源码摘要、编译器、静态库摘要、测试结果与设备验收状态。构建前后源文件变化会令流程失败。

## 如何保持原有体验

1. `u60-screen-515/assets/catalog.json` 是现役 19 组、85 个入口的事实源。预览从现役数据补齐新增条目，不再从旧预览反写设备目录。五语词表由 `locales/screen.json` 的 1,782 个共享词条与 `u60-screen-515/locale-additions.json` 的 66 个增补词条合成，重复或缺失会失败。
2. `frame.schema` 生成 C/Rust 布局和 `frame-v1.json`。v1 有 43 个字段、1,316 字节、4 字节对齐。编译期检查每个字段的偏移，链接符号同时包含版本和完整布局摘要。同长度字段互换也会被发现。
3. `tools/deploy-kit/baseline/` 保存 99 个原始 ARM64 测试名、120 张 PNG 与 28 个 RGB 场景的 SHA-256。固定时间仅链接到画面程序。QEMU 以仓库字体替代三种设备字体。原生场景另逐像素比较 RGB565 和 RGB 输出。历史测试服从原有外部依赖限制，根服务和 M9 各有相同的 8 项明确忽略项，新增忽略会失败。
4. Phase 1 当时核对 471 份 M9 输入和 541 份文件。Phase 5 已按[历史归档](../archive/README.md)固定 Phase 4 快照，使用其中的 508 份输入重建两套各 574 份文件的参考树。相对原版，仅预览导出器、eSIM 操作去重逻辑和六份浏览器测试有变化。6060 检查实际生产包的只读状态页，旧写编辑器另在临时副本验证。29 组旧管理页测试不含截图生成器与需额外第三方仪表盘的可选脚本。
5. [只读 CI](../.github/workflows/check.yml) 运行快速检查和生成一致性校验。完整 ARM64、浏览器和私有归档在可信编译环境验收。变更扫描只对基线之后的新内容生效，不能代替人工检查历史和待发布文件。
6. ARM64 编译时把检出目录、Cargo 缓存和目标目录映射到固定的虚拟路径。若正式程序中仍含这些本机路径，构建会失败。复建时在另一份干净检出中更换 `CARGO_HOME` 与 `CARGO_TARGET_DIR`，保持工具链、SDK、编译参数与依赖一致，比较两份报告的 `binary_sha256`。更换编译器或 SDK 后必须重新验收。

基准由原提交独立构建。原 C 测试驱动的非法页号从 5 修正为 7，覆盖范围扩到 0–6，原始绘图库未改。新增功能需要独立审查契约和金样变更，`generate` 不会自动接受新摘要。

## 生成安装包与回滚包

私有输入放在仓库外。`M7_DIR` 中必须包含已知原始 `u60-native-dash` 和 `display.sh`。从现役 5.15 升级还需提供上一版可信安装材料，其中包含 `u60-native-dash`、`display.sh`、`screen-candidate` 和 `m7-init`。上一版启动脚本摘要来自独立可信记录。不能用待验文件自己算出的值代替。

```bash
./xtask release --lab --sdk "$U60_SDK" --base "$M7_DIR" \
  --previous "$PREVIOUS_DIR" --previous-init-sha256 "$TRUSTED_PREVIOUS_SHA256"
./xtask verify "$OUTPUT/pair" --sha256 "$TRUSTED_MANIFEST_SHA256"
```

仅从 M7 首次迁移时同时省略两个 previous 参数。`OUTPUT` 对应当前命令最终打印的 `delivery/report.json` 所在目录。`pair/` 包含 `install.tar.gz`、`rollback.tar.gz`、`manifest.json` 和 `SHA256SUMS`。单独保留构建时打印的清单摘要。校验器检查归档、成员白名单、权限、大小和摘要，不解包到设备。摘要不提供签名身份，归档与私有启动材料均不得提交或发布。

## 回滚边界

- 试用模板不能直接执行。生成的脚本只接受匹配的机型、B 槽、内核、原服务和二进制组合。候选按程序摘要分目录，保持原有偏好、旧小屏和 M7 副本。重试保留已停用的完整旧候选。
- 试用绑定本次启动 ID。首次提交画面、心跳持续更新及人工交互确认缺一不可。预留 300 次两秒检查，确认后再检查心跳、撤销标记和回退材料。超时、失活或取消时恢复前版，原版不可用时尝试 M7。试用期间发生重启时，原启动 ID 不再有效。
- `restore-previous` 选择前版，`restore-m7` 选择可信 M7。若候选的回滚副本缺失，可从已验证的独立回滚包使用 `restore-archive`。它只在已知上一版目录补齐缺失的程序和显示脚本，保留不匹配的现存文件并中止。没有完整 M7 服务时不得试装。
- 真机需另行核对当前版本、槽位、原始信任摘要和回退条件。手动验收包括仅电源键亮屏、长按菜单、任意子页下拉无损返回、锁屏四宫格、深浅主题、充电上限直供、载波聚合、Mihomo 鉴权、固件降级页与三地状态。预旋转 180° RGB565 单帧合成低于 0.6 ms、常驻 RSS 不超过 20 MiB 都以实机测量为准。
