# 为 U60 Pro Dash 贡献代码

先读[维护约定](FORK.md)和[构建手册](docs/phase-5.md)。从本项目保留基线提交的工作树开发。历史实现见[归档](archive/README.md)。

| 要改的内容 | 维护位置 | 最小验证 |
| --- | --- | --- |
| 遥测、数据单位与过期规则 | `core-protocol/` | Rust、浏览器样本对照和 `./xtask framework` |
| 输入、显示、固件差异 | `hal-device/`、`adapter-firmware/` | Mock 与三套能力声明，`./xtask capabilities` |
| 导航、主题、渲染与业务页面 | `screen-engine/`、`u60-screen-515/` | [注册与手势约定](docs/phase-4.md)，双后端画面基线 |
| 6060 管理 | `zte-agent/`、`u60-web/` | 合成会话、读写权限、浏览器和网关测试 |
| 只读观测 | `observatory/` | `node observatory/console/tests/run.cjs`，再做浏览器回归 |

提交前运行 `./xtask check`、`git diff --check` 与 `git diff --cached --check`。修改帧契约、目录或语言源后执行 `./xtask generate` 并审核生成差异。涉及原厂 5.15 的变更须跑 `./xtask gate p5 --lab --sdk "$U60_SDK"`，记录未执行的测试和原因。接口、能力和基准图的变动需要单独评审，避免用待验产物重写基准。

在 [CHANGELOG.md](CHANGELOG.md) 记录兼容性影响、验证和回退办法。示例使用合成数据。请勿提交私有地址、密钥、订阅、真实设备标识、导出配置、运行日志、安装包或依赖缓存。对外分发前还需逐项核对 [第三方许可](THIRD_PARTY_NOTICES.md)。验收流程不会触发部署或发布。
