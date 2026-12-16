# U60 Pro 分进程版 · M7

这里保存从管理核心拆分到 M7 线路回顾的源码和离线测试。仓库根目录保留默认安装方式。只想查看界面行为时，可以直接运行[桌面回归测试](console/tests/run.cjs)，无需路由器、SSH 账户或实机记录。

**使用范围**　这套源码用于开发和复现。它需要独立的管理进程、受限的本地通信通道和设备端授权。原来的单程序安装脚本不能启动这套组合。不要将编出的单个文件覆盖到正在使用的路由器上。

## 用户界面

| 入口 | 行为 |
| --- | --- |
| 小屏状态页 | 「性能」左边可切换浅色和深色。手动选择后退出跟随模式，保留其余外观设置。锁屏、休眠和输入密码时不响应切换 |
| 小屏「三地互联」 | 显示当前主备状态、最近一次有证据的切换、路径连续未变的观测时间。缺少记录或快照不同步时隐藏不可靠的结论 |
| 6060 已登录概览 | 1、6、24、48 小时使用同一份摘要。切换时段在本地完成。锁定后清除显示 |
| 桌面「线路回顾」 | 从时间格、切换或丢弃记录进入分钟回放。遇到观测中断，连续时长重新计算 |

对端重试只能解释一部分接口计数，不能据此确认某个对端关机。网关探测成功也无法证明登录、消息收发或业务配额正常。界面分别显示路径、最近下行和目标响应。

## 快速验证

在仓库根目录执行。Node.js 24 可直接运行前八组测试，不会发起 SSH 连接。

```sh
node refactor/console/tests/run.cjs
```

可选的第九组测试使用本机已安装的 Chromium、Chrome 或 Edge，以及 Playwright。依赖可以使用仓库 `u60-web` 的安装结果。以下命令假定 npm 缓存已准备好。浏览器测试只加载内存中的合成记录，覆盖 320 到 1440 像素的 17 种宽度、回放、键盘操作、锁定和故障恢复。

```sh
(cd u60-web && npm ci --offline --no-audit --no-fund)
node refactor/console/tests/run.cjs --browser
```

[只读桌面入口](console/View-U60.cmd)和[管理入口](console/Open-U60.cmd)供已有兼容设备环境的 Windows 用户使用。设置 `U60_SSH_HOST` 为本机 OpenSSH 中已配置并信任的主机别名，用户和密钥留在 SSH 配置中。入口会核验设备上的 M4.2 桥接脚本摘要。缺少兼容桥接、设备授权或可信主机记录时应停止。离线测试不需要设置这个变量。

## 重建源码

使用 Python 3.10 或更高版本和 Git。以下命令从仓库根目录开始，输出目录须在仓库外且尚不存在。

```sh
python3 -I -B -X utf8 refactor/prepare.py ../u60-m7
cd ../u60-m7
python3 -I -B -X utf8 scripts/i18n/build.py --check
```

[生成脚本](prepare.py)核对[基础文件清单](base.sha256)，在临时目录应用[差异](patches/)，加入[新增源码](overlay/)，将同一份状态模型交给三个读取端，再生成五种语言的资源。全部成功后才创建输出目录。清单与本次提交的基础源码配套，基础文件不匹配时请检出同一版本的完整仓库。

## 编译及测试

下面的命令在新生成的目录中执行。使用 Linux、Rust 工具链、Node.js 24，以及已缓存的 Cargo 和 npm 依赖。运行网页和核心测试时应使用独立的 Linux 测试环境，允许本地回环通信。部分数据库测试依赖 SQLite 命令行工具。

```sh
(cd u60-web && npm ci --offline --no-audit --no-fund && npm test && npm run build)
cargo test --locked --offline -p zte-agent --bin u60-web
cargo test --locked --offline -p zte-agent --bin zte-agent
(cd u60-screen && cargo test --locked --offline -- --test-threads=1)
for crate in insight peers watch mirror
do
  (cd "observer/$crate" && cargo test --locked --offline) || exit 1
done
rustc --edition 2021 --test observer/mesh/decision.rs -o mesh-tests
./mesh-tests
```

交叉编译需要预先安装 `aarch64-unknown-linux-musl` 标准库和 `aarch64-linux-musl-gcc`。网页资源由前面的 npm 步骤生成，Rust 构建会检查输入和输出的校验和。

```sh
export CC_aarch64_unknown_linux_musl=aarch64-linux-musl-gcc
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=aarch64-linux-musl-gcc
target=aarch64-unknown-linux-musl
cargo build --release --locked --offline --target "$target" -p zte-agent --bins
(cd u60-screen && cargo build --release --locked --offline --target "$target" --no-default-features --features device)
(cd observer/mirror && cargo build --release --locked --offline --target "$target")
```

如需复现额外的触控、鉴权和归档轮换测试，另选新目录执行 `prepare.py --lab`。这些测试用[隔离样本](tests/)生成临时数据，要求独立的 Linux 挂载与网络命名空间、单独挂载的空白 `/tmp` tmpfs、回环接口，以及设置测试文件所有者的权限。设置环境变量 `M5_LAB=isolated-linux` 和 `M5_SCREEN_OUTPUT` 指向已创建的临时输出目录，在其中运行上面的小屏和 mirror 测试。普通源码生成不加载这些样本。

## 模块与边界

| 目录 | 内容 |
| --- | --- |
| [核心与网页](overlay/zte-agent/src/) | M2 管理核心与非特权 6060 进程、M3 面板会话和业务响应分类 |
| [只读摘要](observer/mirror/src/) | 保留历史写入器，读取已有归档并复用未变化的分段。核对文件身份、时钟和数据新鲜度 |
| [监测与事件](observer/) | M4 历史、M4.1 对端计数、M4.2 采样和事件记录、三地路径判断函数 |
| [小屏](overlay/u60-screen/src/) | 使用与网页相同的状态模型，只有本机鉴权成功且界面可见时才读取 |
| [桌面](console/) | M4.3 事件归并、M1.2 健康判断、M3.1 路径信息、M5 权限、M6 会话复用和 M6.5 丢弃分析 |

公开版使用示例地址与 `UNPROVISIONED_` 开头的部署占位符。占位符无法通过真实设备文件的摘要校验。部署所需的本机身份、选路执行环境、启动事务、实际备份、订阅、设备快照和日志均留在本地。离线 2,880 分钟测试验证窗口算法，不代表设备连续运行了 48 小时。

## 第三方内容

原生界面与管理核心基于 [locez/u60-pro-dash](https://github.com/locez/u60-pro-dash)，参见[仓库许可证](../LICENSE)和[第三方说明](../THIRD_PARTY_NOTICES.md)。

[面板适配](overlay/zte-agent/src/m3/panel/)包含来自 [21stware/bowel](https://github.com/21stware/bowel) 的设计衍生内容及地图数据，随附 [PolyForm Noncommercial License 1.0.0 条款](overlay/zte-agent/src/m3/panel/LICENSE.txt)。使用和分发该部分时请一并保留许可文本与原始声明。

Required Notice: Copyright (c) 2026 Oboo Cheng
