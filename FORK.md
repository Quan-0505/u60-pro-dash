# 维护策略

[Quan-0505/u60-pro-dash](https://github.com/Quan-0505/u60-pro-dash) 独立演进。项目保留 [locez/u60-pro-dash](https://github.com/locez/u60-pro-dash) 与 [OpenU60](https://github.com/jesther-ai/open-u60-pro) 的来源记录。上游改动按需求逐项评审、挑选和测试，同步脚本已随旧实现归档。

## 现役与兼容范围

- 5.15 新功能进入 `u60-screen-515/`。根工作区保留服务端，旧小屏和 M9 拼装层按[历史索引](archive/README.md)复核。
- 6060 管理端和[桌面只读控制台](observatory/)分开交付。共用 [Phase 2 契约](docs/phase-2.md)，保留各自的接入、鉴权和写操作边界。
- 硬件驱动和模拟设备进入 `hal-device/`，固件差异进入 `adapter-firmware/`。新增入口须声明三套能力并通过 [Phase 3 验收](docs/phase-3.md)。
- 页面注册约定、导航、主题、覆盖层和合成策略进入 [screen-engine](docs/phase-4.md)。现役构建保留 Rust/Slint 与 GPL 原生绘图路径，纯 Slint 构建供独立验证。
- 变更须通过 `./xtask check`，设备候选还需通过 [Phase 5 完整验收](docs/phase-5.md) `./xtask gate p5 --lab`。原先的上游安装、OTA 和发布流程不能证明 5.15 组合可用。
- 框架使用 SemVer。四个库和独立包共享 `Cargo.toml` 里的 `workspace.metadata.framework.version`，当前为 `0.1.0`。帧 ABI、能力矩阵和安装清单分别版本化。变更写入 [CHANGELOG.md](CHANGELOG.md)。

## 提交前检查私密数据

```bash
git status --short
git diff --cached --stat
git diff --cached --check
git diff --cached
```

不要提交真实密码、API / Tailscale 令牌、SSH 私钥、Tailscale state、设备备份或导出的启动脚本。`.gitignore` 已忽略常见私密文件和网关构建产物，但它不能识别嵌在源码中的秘密，也不能撤回已跟踪的文件。示例保持虚构，命令使用相对路径，设备日志不直接复制进仓库。

可用 Gitleaks 在本机补充检查，例如推送前扫描 `gitleaks git --redact --log-opts='origin/main..HEAD'`。扫描发现真实秘密时先从待推送的所有提交中移除；不要仅在下一次提交删除它。如果已经公开，应立即撤销或轮换该秘密。

## 历史记录

下列合并记录按当时端口、测试数量及依赖环境归档。现行管理端口为 6060。

### 2026 年 11 月合并

2026-11-06：先将 `feat/native-screen` 合入 `main`（`042b7e1`），再合入上游 `5596b8d`，接收自 `72d75ff` 以来的 23 个提交。保留两次独立 merge 和全部功能提交，便于追踪与后续同步。

本次接入上游的 eSIM 二维码图片导入、蜂窝流量计数、信号与设备温度展示，以及 OTA 安装条件检查、备用槽初始化和恢复改进。合并时保留本 fork 的 2026 管理端口、五种语言、旧版 ADB 执行结果校验，以及成对部署时禁止单独 OTA 更新 agent 的保护。新增界面文案已补齐简体中文、繁体中文、英语、日语和韩语。

检查结果：

- 工作区 Rust 测试 1,227 项通过；8 项依赖外部服务、测试样本或专用环境的测试按原有配置忽略。
- 原生屏幕 69 项 Rust 测试、7 项恢复脚本测试通过；安装、网关与 Git 同步脚本共 43 项测试通过。新安装用例覆盖旧版 ADB 吞掉退出码时的探测失败、备用槽写入失败和正常初始化。
- 29 个 Web 测试脚本通过，包括五语言认证与切换、eSIM 图片导入、更新进度和成对部署保护；另通过 Chrome 移动导航、键盘与横竖屏检查。WebKit 测试因本机缺少其系统依赖而未完成。
- 原生屏幕严格 Clippy 检查通过。agent 的 Clippy 没有比纯上游新增告警；全仓格式检查仍有上游既存差异，在纯 `5596b8d` 上也能复现，没有批量重排上游文件。
- 翻译资源与功能目录校验通过，Gitleaks 对待推送功能历史和合并差异未发现秘密。

成对构建使用 `bash dash.sh build --offline`，产物在 `target/dash/`；设备部署另行执行 `bash dash.sh install --no-build`。同步和构建不会自动安装到设备。

### 此前的上游合并

合入上游 `72d75ff` 后，16 项安装 / 网关保护 / 同步流程测试、12 项 Tailscale 单元测试、ARM64 musl release 构建均通过。该构建的 section 总大小为 6,873,752 字节，gzip（level 9、mtime 0）为 3,323,089 字节。小屏交互与动态配色已在本地 Chrome 验证。

Clippy 完成检查，现有上游代码有告警，本次修改的 Rust 行没有新增诊断。整个仓库的默认 `cargo fmt --all -- --check` 尚不通过；在未修改的上游文件上也能复现格式差异。本次保留上游风格，未对整个仓库批量格式化。

Gitleaks 对本次新增提交和待提交文件的扫描没有发现秘密；另人工检查了个人路径、设备记录、图片和构建产物。真实设备上的备份、登录身份与私密配置不属于推送内容。
