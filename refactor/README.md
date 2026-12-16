# U60 Pro 分进程版 · M9

M9 在桌面加入整机 TCP 重传对照、时段定位和回放优化。6060 保留 M8 的前后时段对照，小屏与只读发布器沿用 M7 的接口。可以直接运行[离线测试](console/tests/run.cjs)查看合成场景的结果，无需路由器、SSH 账户或实机记录。

**使用范围**　这套源码用于开发和复现。它需要独立的管理进程、受限的本地通信通道和设备端授权。原来的单程序安装脚本不能启动这套组合。不要将编出的单个文件覆盖到正在使用的路由器上。

## 用户界面

| 入口 | 行为 |
| --- | --- |
| 小屏状态页 | 「性能」左边可切换浅色和深色。手动选择后退出跟随模式，保留其余外观设置。锁屏、休眠和输入密码时不响应切换 |
| 小屏「三地互联」 | 显示当前主备状态、最近一次有证据的切换、路径连续未变的观测时间。缺少记录或快照不同步时隐藏不可靠的结论 |
| 桌面「重传对照」 | 按北京时间选定一分钟，比较前后相同距离的分钟，核对信号、速率、重传与接口计数 |
| 桌面「故障回放」 | 双向定位中心分钟。拖动光标复用底图，打开回放复用现有归档，手动刷新仍会重新读取 |
| 桌面「故障分析」 | 分列当前读数与历史线索，标明各来源的时间。可回放对应分钟、定位时间线或展开丢弃计数依据 |
| 6060 已登录概览 | 按读取周期及状态过期时间更新。离开概览、锁定或切到后台后停止状态卡定时器并清除显示 |
| 两端「前后时段对照」 | 切换 1、6、24、48 小时窗口，比较同一位置的路径记录。切换时段不追加请求 |
| 桌面「线路回顾」 | 从时间格、切换或丢弃记录进入分钟回放。遇到观测中断，连续时长重新计算 |

对端重试只能解释一部分接口计数，不能据此确认某个对端关机。网关探测成功也无法证明登录、消息收发或业务配额正常。界面分别显示路径、最近下行和目标响应。

### 重传对照与离线示例

[分钟模型](console/ui/quality.js)按时间配对，前后各取 5、7、10、20、30 或 60 分钟。中心分钟和未结束的分钟不计入。任一侧缺样、计数中断、无发送量或计数不可核实时，跳过整对。展开「逐对核查」可以查看原始段数和排除原因。每侧的重传占比按重传总段数除以发送总段数计算。该指标覆盖整机 TCP 流量，无法用来推算某个连接的丢包率或代理速度。

[对照界面](console/ui/qualityPanel.js)按重传总段数选出最多三个互不重叠的连续 5 分钟时段。点击排行定位到中点，进入故障回放核对事件，再返回原时间。刷新时保留固定的时间点。过期记录不会移到相邻时间。48 小时的回放范围包括当前分钟，排行最多采用 2,879 个已结束分钟。

在仓库根目录用 Node.js 生成[独立示例](console/demo.cjs)。输出路径应在仓库外，文件须尚不存在。用浏览器打开生成的 HTML 即可操作图表。示例完全使用合成数据，不读本机配置或实机归档，不发出网络请求。

```sh
node refactor/console/demo.cjs ../u60-m9-demo.html
```

### 如何解读线路的前后时段

[比较模块](console/ui/compare.js)将每条线路画成 60 格，按前后各 30 格配对。当前末格可能还没写完，因此排除这一整对。其他位置只比较两段都完整且路径明确的格，每站最多 29 对。一个格内曾观测到备用路径，就计作一格含备用。这个数不能换算成业务中断时长。

例如只留存了最近 18 小时，选择 24 小时时，前段最早的 6 小时缺少记录。后段相应位置的转备仍会出现在时间线上，但不参与比较。切到 48 小时时两段没有可比位置，界面显示「缺少成对记录」。可在[网页样本](console/tests/portal-fixture.cjs)中查看这一场景。

桌面隐藏时暂停轮询和重绘，已有空闲锁仍计时。返回时合并刷新，忽略隐藏前未返回的旧结果。6060 状态卡原有的两类读取周期分别为 10 秒和 30 秒，回顾继续复用已有摘要。

## 快速验证

在仓库根目录执行。Node.js 24 可直接运行 10 组测试，Python 3.10 及以上可单独验证归档覆盖与轮换。两条命令均使用合成样本。

```sh
node refactor/console/tests/run.cjs
python3 -I -B -X utf8 refactor/tests/retention.py
```

加上 7 组浏览器测试后共 17 组。浏览器测试使用本机已安装的 Chromium、Chrome 或 Edge 以及 Playwright。依赖可以使用仓库 `u60-web` 的安装结果。以下命令假定 npm 缓存已准备好。测试覆盖桌面 320 到 1440 像素的 17 种宽度、故障回放、键盘导航、锁定恢复、网页的四种时段和 6 种宽度，以及虚拟时钟下页面隐藏和并发返回。M9 增加 14 种宽度下的对照交互测试、4 种回放范围共 192 个光标位置与完整重绘的比较、独立示例的离线测试。

```sh
(cd u60-web && npm ci --offline --no-audit --no-fund)
node refactor/console/tests/run.cjs --browser
```

[只读桌面入口](console/View-U60.cmd)和[管理入口](console/Open-U60.cmd)供已有兼容设备环境的 Windows 用户使用。设置 `U60_SSH_HOST` 为本机 OpenSSH 中已配置并信任的主机别名，用户和密钥留在 SSH 配置中。入口会核验设备上的 M4.2 桥接脚本摘要。缺少兼容桥接、设备授权或可信主机记录时应停止。离线测试不需要设置这个变量。

## 重建源码

使用 Python 3.10 或更高版本和 Git。以下命令从仓库根目录开始，输出目录须在仓库外且尚不存在。

```sh
python3 -I -B -X utf8 refactor/prepare.py ../u60-m9
cd ../u60-m9
python3 -I -B -X utf8 scripts/i18n/build.py --check
```

[生成脚本](prepare.py)核对[基础文件清单](base.sha256)，在临时目录应用[差异](patches/)，加入[新增源码](overlay/)，将同一份状态模型交给三个读取端，再生成五种语言的资源。全部成功后才创建输出目录。清单与本次提交的基础源码配套，基础文件不匹配时请检出同一版本的完整仓库。

[网页源文件](portal/)在组装时嵌入管理界面。网页和桌面直接使用同一份 [JS](console/ui/compare.js) 与 [CSS](console/ui/compare.css)，无需下载第三方脚本。只改比较逻辑时请修改这两个文件并重新生成。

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

## 48 小时归档核验

[轮换测试](tests/rolling.rs)随 `--lab` 加入读取器测试。它生成两轮分段覆盖，检查部分写入、重复读取、间断、容量上限和时钟回退。原始边界允许额外保留一个分钟点，界面最多展示 2,880 分钟。

[离线核验工具](observer/retention.py)可单独读取本地汇总 JSON，不会连接设备。[样本生成函数](tests/retention.py)定义了字段和单位，文件应保留在仓库之外。两个观察时刻之间至少要有一次旧槽位被新分段复用。

```sh
python3 -I -B -X utf8 refactor/observer/retention.py --input ../first.json --require full
python3 -I -B -X utf8 refactor/observer/retention.py --input ../second.json --previous ../first.json --require rolling
```

第一次检查只能证明窗口覆盖。两次时间连续、发布器启动标记一致、两个窗口都完整且最早分钟向前移动，并确认实际覆盖了旧槽位，工具才会将 `rolling` 字段标为 `observed`。退出码 3 表示尚无足够证据，2 表示参数或输入无效。模拟记录无法证明设备的自然运行时间。

## 模块与边界

| 目录 | 内容 |
| --- | --- |
| [核心与网页](overlay/zte-agent/src/) | M2 管理核心与非特权 6060 进程、M3 面板会话和业务响应分类 |
| [只读摘要](observer/mirror/src/) | 保留历史写入器，读取已有归档并复用未变化的分段。核对文件身份、时钟和数据新鲜度 |
| [监测与事件](observer/) | M4 历史、M4.1 对端计数、M4.2 采样和事件记录、三地路径判断函数 |
| [小屏](overlay/u60-screen/src/) | 使用与网页相同的状态模型，只有本机鉴权成功且界面可见时才读取 |
| [桌面](console/) | 事件归并、健康判断、路径信息、会话复用、丢弃分析、当前与历史故障线索、M9 重传对照与回放定位 |
| [概览卡片](portal/) | 登录后的状态、时段对照、数据新鲜度和可见性调度 |

公开版使用示例地址与 `UNPROVISIONED_` 开头的部署占位符。占位符无法通过真实设备文件的摘要校验。部署所需的本机身份、选路执行环境、启动事务、实际备份、订阅、设备快照和日志均留在本地。离线 2,880 分钟测试验证窗口算法，不代表设备连续运行了 48 小时。

## 第三方内容

原生界面与管理核心基于 [locez/u60-pro-dash](https://github.com/locez/u60-pro-dash)，参见[仓库许可证](../LICENSE)和[第三方说明](../THIRD_PARTY_NOTICES.md)。

[面板适配](overlay/zte-agent/src/m3/panel/)包含来自 [21stware/bowel](https://github.com/21stware/bowel) 的设计衍生内容及地图数据，随附 [PolyForm Noncommercial License 1.0.0 条款](overlay/zte-agent/src/m3/panel/LICENSE.txt)。使用和分发该部分时请一并保留许可文本与原始声明。

Required Notice: Copyright (c) 2026 Oboo Cheng
