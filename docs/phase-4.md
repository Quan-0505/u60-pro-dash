# Phase 4 · 小屏引擎

> 本文记录阶段设计。现行构建、归档、安装包校验和输出路径以 [Phase 5 交付手册](phase-5.md)为准。

5.15 继续使用融合版。页面、壁纸、字体、翻译、触控热区和帧 v1 沿用既有基线。新库 [screen-engine](../screen-engine/src/lib.rs) 只接收状态和事件，不打开设备、网络或文件。业务代码与 Slint 控件仍在 [u60-screen-515](../u60-screen-515/)。

```text
u60-screen-515
├── screen-engine ──→ adapter-firmware ──→ core-protocol
├── hal-device
├── adapter-firmware、core-protocol
├── Slint 软件绘制与事件循环
└── backend.rs ──→ 帧 v1 ──→ native/（仅原生设备构建）
```

## 入口和事件

| 职责 | 实现与约束 |
| --- | --- |
| 页面注册 | [Page 和 Registry](../screen-engine/src/registry.rs) 校验目录、分类、能力和父级链。5.15 的 [PAGES](../u60-screen-515/src/features/registry.rs) 绑定业务处理函数。查找页面时无需依次试跑各模块的读取请求。 |
| 刷新与写入 | 每页声明进入读取、事件订阅、定时轮询、任务跟踪或本地模式。手动刷新、编辑后提交的动作和断网风险确认也在此声明。任务进度、编辑暂停、二次确认、口令和提交前的固件能力复查保留在业务控制器。 |
| 导航 | [Navigation](../screen-engine/src/navigation.rs) 管理三个根页、兼容别名、返回栈和滑动方向。刷新标题、重载偏好、重复打开当前页均不增加返回层级。 |
| 下拉控制中心 | [Deck](../screen-engine/src/gesture.rs) 保存轮播位置。下拉和收起不重建底页。子页从控制中心进入快捷页，返回时恢复原子页。首页快捷入口保留原来的返回控制中心行为。 |
| 锁屏与弹窗 | [Layers](../screen-engine/src/overlay.rs) 根据安全控制器当前状态裁决输入。密码校验和保存仍由安全控制器处理。物理触控不能点亮息屏，电源键判定由 [HAL](phase-3.md) 负责。 |
| 主题 | [theme](../screen-engine/src/theme.rs) 管理五种语言标识、强调色对比度、深浅模式、跟随系统及四套壁纸的循环。偏好写盘、嵌入字体、词表和 Slint 调色板留在应用。 |

### 新增功能页

1. 按 [能力约定](phase-3.md) 声明三个配置下的访问方式，更新源目录与翻译，运行 `./xtask generate`。目录决定菜单顺序，注册表决定处理方式。
2. 在 `PAGES` 增加一项。常规页面复用某个处理族的 `reads`、`page` 和可选 `plan`。例如 `page("traffic", "traffic-data", Feature(&STATUS), Poll(30)).topics(&["traffic"])`。无需写操作的处理族将 `plan` 设为 `None`。新业务可在同一文件增加处理族，无需改导航或通用事件分发。
3. 默认操作需要显式触发。仅为有明确动作的表单声明 `.on_edit(...)`。打开飞行模式或修改 LAN 地址仍需确认。首页 `wifi-home` 是独立的 30 秒只读任务，不是菜单入口。
4. 增加正常、拒绝和返回路径测试。审阅 `pages-arm64.json` 的有序条目，包括分类、能力、请求键及路径、主题订阅、刷新方式和自动动作。与前版逐项对照后才能评审新的 `registry_v1`。摘要使用按对象键排序、无空白的 UTF-8 JSON，保留数组顺序。不要用新截图覆盖旧基线。

## 两个后端

[FastCompositor](../screen-engine/src/compositor.rs) 接收场景、物理缓冲、行距和方向。返回更新的物理行区间、画面未变或交回 Slint。快路径在接收新图时原地预旋转一次。滑动时只写必要行。密码、弹窗、普通子页、非 180° 或不匹配的行距交给 Slint，切回时重新合成完整画面。更换显示映射时须重置缓存。

| 入口 | 用途 |
| --- | --- |
| Cargo 默认 `desktop` | 主机 Slint 预览，运行引擎和页面测试无需设备或原生 C 绘图库 |
| `./xtask build --backend slint --sdk "$U60_SDK"` | ARM64 `device-hal`，使用经典 Slint 界面。不编译或链接项目的原生绘图库，仅供验证 |
| `./xtask build --sdk "$U60_SDK"` | ARM64 `device` 继续启用 `native-rgb565` 与 `device-hal`，保留 Bento、轮播和控制中心。完整验收与打包固定使用这个组合 |

[backend.rs](../u60-screen-515/src/backend.rs) 负责调用原生符号。构建检查 Cargo 选择的特性、构建脚本输出与实际声明的静态库。符号携带帧版本及布局摘要，v1 为 43 字段、1,316 字节。引擎库为 MIT，原生 C 代码保留 GPL-3.0-or-later。Slint 和其他依赖的说明见 [THIRD_PARTY.md](../u60-screen-515/THIRD_PARTY.md)。

## 离线验收与回退

环境准备见 [Phase 1](phase-1.md)。在仓库根运行，完整验收使用隔离 Linux 编译机。

```bash
python3 -IB -X utf8 xtask check
cargo test --offline --locked -p screen-engine --lib
./xtask gate p4 --lab --sdk "$U60_SDK"
```

- 宿主机检查五种语言的 85 个入口和父级返回。两套 ARM64 测试按名称核对，原生保留原 99 项、Phase 3 新增的 10 项及本阶段的接入测试。纯 Slint 仅排除两项依赖原生画面的手势测试。主机与两套 ARM64 的页面摘要必须一致。
- 原生构建核对原 120 张 PNG 和 28 个 RGB 场景。纯 Slint 构建另行对照其中 109 张 Slint PNG。两套构建共享原始金样。截屏测试固定墙钟，手势仍用单调时钟。
- `xtask gate` 的阶段名只标记报告。验收仍包括服务、6060、M9、桌面观测、三种固件能力和启动演练。离线结果不证明实机合成时间、常驻内存、物理触控或充电直供效果。

需要生成回滚至 Phase 3 的成对归档时，保持可信材料在仓库外，改用下列命令。

```bash
./xtask gate p4 --lab --sdk "$U60_SDK" --base "$M7_DIR" \
  --previous "$P3_DIR" --previous-init-sha256 "$TRUSTED_P3_INIT_SHA256"
./xtask verify "$OUTPUT/pair" --sha256 "$TRUSTED_MANIFEST_SHA256"
```

`P3_DIR` 提供已验证的上一版 5.15 内容，前版启动摘要独立取得。源码回退时一起恢复 Phase 3 的两个锁文件、M9 清单、构建工具与小屏代码。以上命令只生成或验证本地文件，不执行安装。
