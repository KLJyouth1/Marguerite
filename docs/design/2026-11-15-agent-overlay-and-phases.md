# Agent 悬浮层与后续阶段（2026-11-15）

> 本文只写两类内容：**已发生的可验证事实** 与 **明确标注为设计/未实现** 的方案。
> 不做「看起来做完了」的陈述。

## 1. 多指针悬浮层：当前真实状态

### 1.0 关键发现：启动耗时伪装成了“绘制失败”（2026-11-15 补）

实测 `mouse overlay --seconds 3` 的 stderr 心跳：

```
[upgrade-guard] retention_dry_run planned=1（未删除任何目录）
[startup] 已恢复信任 1 条、队列任务 0 条        ← 约 40s 后才出现
[overlay] enter seconds=3
[overlay] first window id=1 hwnd=HWND(0x60c0c36)
[overlay] loop done windows=1
```

即：**前五次“看不见悬浮层”的截图都拍在启动阶段**（引擎每次启动都做约 300MB 数据快照，
即使 `MARGUERITE_UPGRADE_BACKUP_DRY_RUN=1` 仍需 ~40s），而不是绘制代码没跑。
这是两个独立缺陷：

| 缺陷 | 证据 | 影响 |
|---|---|---|
| 启动 ~40s（正常模式） | 上述心跳时间线；`--safe` 只需 **0.1s** | 桌面演示会被误判为“没画出来”；`--safe` 可作为快速验证通道 |
| ~~窗口创建成功但不可见~~ **已修复** | `EnumWindows` 拿到 `vis=True` / `rect=960,194,168,24`；根因是**没分发消息**，BUTTON 从未收到 `WM_PAINT`，标题永不绘制 | 补 `PeekMessage+Translate+Dispatch`（每帧≤64 条）后，8 个气泡全部可见（截图 `.preview/bubbles-final-a.png`） |

### 1.0.1 当前可用形态

`marguerite-core --safe mouse overlay --owners main,expert:design,team:core,sub:7,swarm:4 --seconds 20`

- 每个 agent 一个置顶小窗（168×24），标题为 `id · 所有者`，跟随集群帧移动；
- `WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`：置顶、不抢焦点；**不点击穿透**（气泡必须能接收点击）；
- 自绘：深色底 + 所有者色描边 + 色点 + 白字（`WM_PAINT` + `RoundRect`/`Ellipse`），圆角由 `SetWindowRgn` 与 `RoundRect` 双重保证；
- 交互：点气泡 = 停该 agent；长按 600ms = 全停；`Esc` = 退出。
- 结束时逐窗销毁，进程正常退出（实测 `exited=True`）。

### 1.0.2 自绘胶囊（已实测）

`MargueriteBubble` 自定义窗口类，8 个窗口全部创建成功，截图中可见“深色胶囊 + 色描边 + 色点 + `id · 所有者`”。

实测读数（`--safe`，14s）：

```
windows=9 :: MargueriteBubble|8 · SWARM#4 ... MargueriteBubble|1 · MAIN ; ConsoleWindowClass|...
（在第二个气泡上按下 140ms 后释放）
[overlay] 点击 → 停止 worker=7
after_click=8   exited=True
```

截图：`.preview/capsules-a.png`（8 个气泡）、`.preview/capsules-b.png`（点击后 7 个）。

**仍未做**：悬停展开卡片、按象限点亮屏幕边、托盘与全局热键。

### 1.0.3 状态语义与呼吸（已实测）

| 状态 | 判据 | 画法 |
|---|---|---|
| 运行 | 坐标在 350ms 内变过 | 描边呼吸（0.55–1.0，周期 ~1.6s）+ 色点实心 |
| 静止 | 350ms 未移动 | 描边定在 0.55 + 色点空心环 |

- 呼吸曲线抽成纯函数 `overlay::breath(secs, active)`，由单测 `breath_varies_only_while_active` 锁定（运行必起伏、静止必恒定）；
- 重绘节流：每 3 帧（~50ms）`InvalidateRect` 一次，不空转；
- 新增 `--idle-tail <秒>`：集群跑完后气泡继续停留，既能观察静止态，也让用户来得及点击终止。

实测（`--seconds 3 --idle-tail 5`）：`idle_bubbles=3`（t≈5.8s 仍在），
`[mouse] overlay 开始：3 个指针，3s，跑完再停 5s 供查看`，`exited=True`；
`cargo test -p marguerite-core --lib desktop_automation` → **116 passed / 0 failed**。

截图：`.preview/state-active.png`（描边发亮）、`.preview/idle-zoom.png`（6× 放大：空心环）。

### 1.0.4 库级复用与托盘（2026-11-15 晚，已实测）

`core/src/cli/program.rs` 的 `mouse overlay` 已被 `trae-agent-layer` 下线（exit 2，提示改用桌面端卡片坞），
因此验证改走**库级入口** `core/examples/overlay_demo.rs`（不经 CLI 路由）：

```
bubbles=3 heights=24,24,24
hovered heights=104,24,24          ← 悬停展开生效（24 → 104）
[overlay] 托盘图标已注册（Shell_NotifyIconW=true）
[overlay] 全局热键已注册：Ctrl+Shift+X = 全停
[overlay_demo] ok                 ← 正常退出
```

结论：自绘胶囊、悬停详情、边框闪烁、热键全停、托盘注册**均不依赖 CLI 入口**，卡片坞可直接调 `overlay::run`。

> 踩坑：demo 初次跑时悬停不展开（高度恒 24）——因为虚拟指针每 16ms 都在动，光标停不住。
> 真实集群帧之间有停顿；demo 已加“后 40% 时间落定”阶段，否则该能力无法验证。

> 踩到的坑：`--idle-tail` 首次运行时被 `cli/argv.rs` 的旗标白名单拒绝（`错误: 未知选项`），窗口数为 0。
> 任何新旗标必须同时登记到 `SUBCOMMAND_VALUE_FLAGS`，否则参数进不了 handler。

### 1.1 已实现并验证的部分（引擎侧）

| 能力 | 证据 |
|---|---|
| 原生指针注入（`SetCursorPos` / `SendInput`） | `mouse click --x/--y` 实测点击 7 个控件全部命中（DOM 断言 7/7） |
| 鼠标集群：所有者/轨迹/事件/帧 | `desktop_automation::mouse_cluster` **6/6 单测通过**；`--json` 输出 120 帧 × 8 指针 |
| 集群逐指针点击 | 修复「三击落同一点」缺陷；末帧逐指针 `move→click` |
| 覆盖层命令行 | `mouse overlay --owners … --seconds N`（编译 EXIT=0） |

### 1.2 未达成的部分（必须如实记录）

**悬浮层没有出现在屏幕上。** 三次实测：

1. 第一版（`GetDC` 直绘 + 色键）：进程 exit 0，全屏截图**没有任何箭头/标签**。
2. 第二版（`WM_PAINT` + `InvalidateRect` + 色键）：同样截图无内容。
3. 第三版（系统预定义类 `STATIC` + 32bpp DIB + `UpdateLayeredWindow` 逐像素 alpha）：
   截图仍无内容，且进程在 `seconds=8` 到期后未退出（`WaitForExit(15000)` 返回 false），
   已 `Stop-Process` 终止。
4. 窗口级诊断：`FindWindow` 查不到自注册类窗口（返回 0）；说明“窗口没建出来”
   与“画了但不可见”两种假设在当时都未被排除。

**未证伪的关键点**：`UpdateLayeredWindow` 的返回值被丢弃（`let _ =`），若是它失败，
现象正是“窗口存在但全透明”。下一轮第一件事：把该返回值当错误上抛并打印，
用一句话区分“窗口没建”与“合成失败”——不再盲猜。

**根因假设（未证伪，按优先序）**：

- `RegisterClassW` 失败被忽略（代码里 `let _ =`），随后 `CreateWindowExW` 用未注册类名，
  返回值虽非空但窗口不可见；消息泵对无效窗口持续拿到消息 → 空转；
- 色键透明对 layered window 的 GDI 绘制不生效（需要 per-pixel alpha）。

**下一步（唯一正确路径）**：改用 `UpdateLayeredWindow` + 32bpp DIB：
把图形画进内存 DC（RGB），再把非黑像素的 alpha 置 255，整块提交给合成器；
同时补三件事：`RegisterClassW` 失败必须报错、窗口创建后 `IsWindowVisible` 自检、
覆盖层加看门狗（>N 秒无帧则自杀），避免再次留下空转进程。

## 2. 悬浮窗交互规范（设计，未实现）

### 2.1 形态

- 44px 圆角气泡，2px 所有者色环（MAIN `#ffffff` / EXPERT `#22d3ee` / TEAM `#f472b6` / SUB `#fbbf24` / SWARM `#34d399`）；
- 中央为 worker id，右下 6px 状态点：运行=实心、等待=空心、失败=红色；
- 悬停 160ms 展开 220px 卡片：所有者、当前动作（移动/点击/等待）、已运行时长、`停止` 按钮；
- 默认贴右缘纵向堆叠（间距 8px），可拖拽排序，位置持久化；多显示器跟随指针所在屏。

### 2.2 终止与退出（三层）

| 层级 | 操作 | 行为 |
|---|---|---|
| 单 worker | 卡片「停止」或气泡悬停 `×` | 取消该 worker 的 token，指针立刻停住并淡出 200ms |
| 全部 | 长按任一气泡 600ms，或 `Ctrl+Shift+X` | 停集群、清空覆盖层、气泡按序收起 300ms |
| 进程 | `Esc` 连按两次，或托盘菜单「退出」 | 关闭覆盖层 + 结束 `mouse overlay` 进程；托盘常驻时仅隐藏 |

> 边界：本节为设计规范（未实现，见 §2 标题）；「全部」仅指覆盖层气泡集群的三层终止交互，
> 不覆盖 CLI/TUI 会话终止；表中行为读数为设计目标，未经真机验证。

安全约束：气泡**不抢焦点**（`WS_EX_NOACTIVATE`）；空白区域点击穿透，只有气泡本体可点；
任何终止动作都不弹确认框（停顿比误触更烦），但会在事件流里留一条 `terminated·reason` 记录。

### 2.3 屏幕边框状态闪烁

- 依据指针所在象限点亮对应屏幕边（左/右/上/下），宽度 3px，owner 色 18% 透明度；
- 脉冲 180ms 渐入渐出；**节流 ≤4Hz**（同一 owner 100ms 内合并），避免频闪疲劳；
- 失败：红边双闪 2 次后停在静态红点（不持续闪）；`prefers-reduced-motion` 下只保留静态色点；
- 只闪「有动作」的 owner，空闲 agent 不占用视觉通道。

## 3. 资讯 → Marguerite 落点（优先级由我定）

| 资讯 | 可落地动作 | 优先级 | 验收 |
|---|---|---|---|
| openEuler 融合沙箱 / 思程 / KV Cache / SkillHub | ① Agent 执行隔离档位（workspace 级 + 进程级）② 任务生命周期抽象（running/blocked/rollback）③ 技能包 manifest 标准化 | P1 | 隔离档位可切换且失败可见；技能包缺字段即拒绝加载 |
| Kora 内容索引 | 资产库从「文件名 + 哈希」升级为「内容向量 + 哈希」双索引（已有 `asset_index.py` 可扩展） | P1 | 同一素材按描述可召回；索引缺失时明确报缺 |
| Fable 5.2 分工实验 | 集群按「角色 + 影响域」分层，禁止无边界堆 agent；每层必须有评审/测试/回滚角色 | P0 | 团队运行必须产出角色清单与影响域声明，否则交付判失败 |
| arXiv：快照/分支/记忆淘汰 | ① 任务快照（可恢复）② 记忆淘汰策略（过期/去重/溯源） | P2 | 中断后可恢复；记忆条目带来源与过期时间 |
| UFO2 Host+AppAgent / PiP 隔离 | 桌面自动化改为「Host 总控 + 每应用适配器」，悬浮层归 Host | P2 | 应用适配器可注册；未适配应用明确降级为 UIA 通用 |

## 4. 后续阶段（按依赖排序，逐阶段验收）

| 阶段 | 内容 | 完成判据 |
|---|---|---|
| **P1 悬浮层可见** | `UpdateLayeredWindow` 重写 + 自检 + 看门狗 | 全屏截图能看到 ≥8 个彩色指针与标签；进程可被 Esc/超时终止 |
| P2 悬浮窗交互 | 气泡、停止、长按全停、边框闪烁、托盘 | 7 项交互逐条实测通过 |
| P3 导演台闭环 | 画布/工作流/资产/剧本/场务打通；英文提示词 → `video_gen` 出片 → 质量检验（镜头/时长/构图） | 产出可播放视频 + 检验报告（分辨率/时长/主观缺陷清单） |
| P4 3D 集群 | Blender 多工位（建模/材质/灯光/渲染）+ 集群调度 | 产出 .blend + 渲染图 + 工位日志 |
| P5 商业化产品 | ERP（可上线）、Android APP（人格 + 记忆 + 手机操控）、小程序游戏 | 各自最小可用闭环 + 测试证据 |
| P6 工作台产出 | WPS 动效 PPT / Word（游戏宣发） | 真实 .pptx/.docx + 打开校验 |

> 本轮（2026-11-15）只推进到 **P1 的失败取证 + 设计定稿**；P2–P6 未开始，不做完成声明。
