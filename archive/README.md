# 历史实现与对照基线

归档点为 Phase 4 提交 `a3a8306852eb4da181bfd99a5bb1b21ba7db67af`。仓库通过 Git 保存原始文件及执行位，当前分支只维护[校验索引](phase4.json)和[恢复工具](../tools/deploy-kit/history.py)。恢复时保留该提交及其父级。仅下载当前分支的源码压缩包无法重建历史。

| Phase 4 路径 | 现役入口或取回位置 |
| --- | --- |
| `u60-screen-515/` | [原厂 5.15 小屏](../u60-screen-515/)，继续使用自己的锁文件和原生绘图库 |
| `u60-screen/` | M9 基线，归档中的 `legacy/u60-screen/` |
| `refactor/console/`、`observer/`、`portal/`、`tests/retention.py` | 迁到 [observatory](../observatory/)，只读权限和测试样本不变 |
| `refactor/base.sha256`、`patches/`、`overlay/`、`prepare.py` | 仅保留在 `legacy/refactor/`，重建参考树时使用该版本的全部输入 |
| `u60-web/`、`zte-agent/` | 现役 6060 前端与服务。保留服务内兼容页面的浏览器回归 |
| `web/` | 旧项目展示站和 WebUSB 工具，取自 `legacy/web/` |
| `setup.sh`、`deploy.sh`、`dash.sh`、`scripts/dash/`、`scripts/release/`、`scripts/sync-upstream.sh`、旧发布工作流 | 仅供追溯。设备候选统一由 [xtask](../xtask) 生成 |
| `scripts/tests/` | 现役网关测试仍在根目录。原脚本套件从 `legacy/` 执行 |
| `mobile/`、`design/`、`euicc/`、`shared/` | 继续保留，独立 Rust 框架包不收录这些应用和资料 |

## 离线恢复与复用

在包含归档提交且未裁剪基线的工作树根目录执行。选择仓库外尚不存在的空目标路径，父目录应已存在。

```sh
git cat-file -e a3a8306852eb4da181bfd99a5bb1b21ba7db67af^{commit}
./xtask archive ../u60-history
./xtask test --lab --history ../u60-history
```

1. 工具从固定 Git 树取回完整快照 `legacy/`，对文件名和内容计算 SHA-256。另核对当时的拼装脚本、补丁和输入清单。
2. 只在这个副本中生成 `m9/` 与 `lab/`。普通树沿用 [Phase 1 的 m9_tree](../tools/deploy-kit/baseline/contracts.json)，隔离测试树使用 [Phase 4 的 lab](phase4.json)。目录或内容不符就停止。
3. `--history` 每次重新核验三棵树，在临时副本内运行。没有预制目录时完整测试会临时恢复一次。日常开发、`check`、`framework`、`build` 与 `visual` 不依赖旧拼装脚本。
4. 如需研究原始工作区，可执行 `git worktree add --detach ../u60-phase4 a3a8306852eb4da181bfd99a5bb1b21ba7db67af`。不要把旧树叠加到现役目录。归档里包含旧部署工具，不应在设备上执行。

## 来源与许可

保留 [MIT 许可](../LICENSE)、[第三方说明](../THIRD_PARTY_NOTICES.md)和[原生小屏许可说明](../u60-screen-515/THIRD_PARTY.md)。归档中 `legacy/refactor/overlay/zte-agent/src/m3/panel/` 含来自 [21stware/bowel](https://github.com/21stware/bowel) 的适配及地图数据，原目录保留 PolyForm Noncommercial License 1.0.0 全文 `LICENSE.txt` 和声明。该目录不进入四库框架或小屏安装包。

Required Notice: Copyright (c) 2026 Oboo Cheng
