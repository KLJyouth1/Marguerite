# Mallow 桌宠化设计稿（2026-11-30）

> 状态：已合入 `muse-bridge`（2026-11-30）：鲸鱼娘桌宠已移除，Mallow 独占；
> 默认开启已接线（启动即显示 168×208，见 §6.2/§6.3）。未在真实桌面跑过；Rust 未编译。
> 基准：`muse-bridge` 头 `cca0734`；娃娃本体 `DollCompanion.vue`
> （已在桥上）与复盘 `REVIEW.md`。
> 决策变更记录：REVIEW.md 决定 9 原写“桌宠化不做”；2026-11-29 21:08
> Noah 下达 2 小时期限时明确决定“Mallow 桌宠化”，本次设计以 Noah
> 的最新决定为准，决定 9 的“不做”就此作废。2026-11-29 22:48 Noah
> 再拍板：鲸鱼娘桌宠不留、Mallow 桌宠默认开、168×208 尺寸合适；
> 本批按此执行，§1.3 与 §10 已同步。

## 0. 一句话

Mallow 从 ModesView / 聊天页里的一枚常驻娃娃，变成一扇独立的桌面小窗：
常驻、可拖、按模式换装、只说真话——没有真实 Agent 事件时就是待机，
绝不凭空表演“工作中”。

## 1. 定位

### 1.1 是什么

- 一扇独立 Tauri 窗口（label `mallow-pet`），168×208，里面只装一件事：
  `DollCompanion.vue` 的 Mallow + 一行状态文字 + 一个右键菜单。
- 常驻：主窗口最小化 / 切到别的模式，桌宠都在；主窗口关进托盘，桌宠
  不跟着退出（除非用户在菜单里隐藏它）。
- 不是聊天窗口、不是任务面板、不是第二个主窗口：点娃娃是打开主窗口
  聊天页的快捷方式，聊天本身仍在主窗口里。

### 1.2 不是什么

- 不做 Live2D / VRM / 3D 升级（REVIEW.md §4：Mallow 先做到 SVG 七态 +
  常驻 + 跟随 + 按键/状态有反应 + 可换装；Brain–Actor 分离后再换 Actor）。
- 不做语音打断与实时语音对话。
- 不做 QoderWake 式数字员工账号，不代发消息、不替用户操作别的软件。
- 不复制任何竞品的桌宠形象、文案与代码：Mallow 是 Marguerite 自己的
  原创圆形奶油色娃娃，纯 SVG/CSS；菜单文案全部现写，不搬别家措辞。

### 1.3 与既有桌宠悬浮窗的关系——已移除（2026-11-30）

桥上 batch-9 的 `lib.rs` 曾有一套桌宠悬浮窗（360×420，WebGL 2.5D，
pet.* RPC 全套契约），与本批的 Mallow（168×208，纯 SVG/CSS，
4 个只管窗口本身的 Tauri 命令）并存过一段时间。

决定（2026-11-29 22:48，Noah 拍板）：**鲸鱼娘桌宠不留，Mallow 独占**。
本批已干净移除既有桌宠悬浮窗：`lib.rs` 里的窗口命令与状态机、托盘入口、
capability 权限条目、前端视图 / 组件 / 路由 / i18n 键全部删除；
Mallow 的命令、权限、存储键自始另起前缀（`mallow_pet_*` /
`allow-mallow-pet-*` / `marguerite.mallow-pet.*`），与已移除的
既有实现无任何共用。唯一留下的后端是 core 里的 pet.* RPC 状态机——
前端调用方已全部删除，它是无调用方的死后端，待 Windows 本机
`cargo check` 通过后再删（见 §9）。

### 1.4 备选方案（为什么选独立窗口）

- (a) 独立小窗口（选）：系统级常驻、置顶、贴边、托盘恢复都是窗口
  能力，主窗口最小化也不消失；与任务悬浮球同一模式，合入
  成本最低。
- (b) 主窗口内嵌一个可拖浮层：实现最快，但主窗口一关就没了，
  “常驻”不成立。
- (c) 系统托盘图标 + 气泡：常驻但没有娃娃本体，失去了 Mallow
  是“角色”的意义。
- 代价：多一扇窗口就多一份窗口管理（显隐、焦点、关闭拦截、
  allowlist），且 Windows 上建窗有同步死锁红线（见 §5）。

## 2. 窗口行为

### 2.1 基本属性

| 属性 | 值 | 说明 |
|---|---|---|
| label | `mallow-pet` | 唯一桌宠窗口 label |
| 尺寸 | 168×208 | 娃娃 120px + 状态文字 + 边距；不可缩放（`resizable: false`） |
| 标题 | `Mallow` | |
| 无框 | `decorations: false` | 没有标题栏，拖拽区就是娃娃本身 |
| 透明 | `transparent: true` | 窗口底透明，只有娃娃与状态胶囊可见 |
| 置顶 | `always_on_top: true` | 常驻的意义；`show` 后重申一次置顶 |
| 任务栏 | `skip_taskbar: true` | 不在任务栏占位 |
| 初始可见 | `visible: false`（静态声明时）/ 建窗即显（运行时建窗） | 二选一，见 §5.3 |
| 首次点击 | `acceptFirstMouse: true` | 点一下就能拖 / 开聊天，不用先激活窗口 |

### 2.2 位置

- 缺省：主显示器工作区右下角，留 24px 边距（避开任务栏），纯函数
  `mallow_pet_default_position`（Rust 侧可单测）。
- 用户拖过的位置持久化（见 §4），下次启动回到上次的位置。
- 贴边：拖拽松手时离某条边 ≤16px 就吸过去（`snapPetPosition`，
  前端纯函数，可单测）；位置始终夹在视口内（`clampPetPosition`），
  窗口不许一半跑出屏幕。
- 多显示器：只用主显示器工作区算缺省位置；用户拖到副屏后记住的
  位置原样恢复（位置是绝对坐标，不重新算）。

### 2.3 拖拽

- 首选原生拖拽：娃娃区 `mousedown` → 调 `getCurrentWindow().startDragging()`。
  窗口跟着鼠标走，不需要 JS 算位置。调用经 `window.__TAURI__` 探测，
  不 import `@tauri-apps/api`（harness 与浏览器预览里没有它）。
- 兜底 JS 拖拽：无 Tauri 环境（浏览器预览、测试）或原生拖拽调用失败时，
  `useMallowPet` 的 `beginDrag / updateDrag / endDrag` 接手：按指针
  偏移算位置，松手时贴边 + 写偏好。JS 拖拽只在 floating 模式下移动
  根节点，native 模式下根节点铺满窗口、不参与定位。
- 拖拽期间不触发“单击开聊天”：`mousedown` 开始拖拽、`click` 才开聊天；
  右键 `mousedown`（button !== 0）不开始拖拽。

### 2.4 隐藏 / 恢复

两层，缺一不可（测试与闭环各验各的）：

| 层 | 机制 | 恢复入口 |
|---|---|---|
| Vue 显隐 | `visible` ref；`hidePet()` 置 false 并写偏好 | 组件暴露的 `restorePet()`；宿主调 |
| 原生窗口显隐 | `mallow_pet_hide` / `mallow_pet_show` / `mallow_pet_toggle`（Rust） | 托盘右键菜单“显示 Mallow”调 `mallow_pet_show`（幂等，已存在则 show + 置前） |

- 隐藏是幂等的：窗口不存在时 `mallow_pet_hide` 静默成功，不报错。
- 关闭拦截：`should_hide_instead_of_close` 只拦 `main`（batch-9 已有），
  **不要**把 `mallow-pet` 加进去——用户点关闭就是想关掉这扇浮窗，
  拦下来会变成“关不掉的浮窗”。
- 恢复后状态：恢复的是窗口，不是任务状态。恢复时娃娃显示当前
  `dollState`（有真实事件就显示事件状态，没有就待机），不补发
  隐藏期间的事件。

### 2.5 勿扰模式

- 开关在右键菜单里，状态进偏好（`dnd`）。
- 开勿扰立即静止：清掉 done/celebrating 的 dwell 计时、娃娃回待机、
  动画全停（CSS `:deep` 停掉 DollCompanion 内部动画）。
- 勿扰期间真实事件直接丢弃、不排队、不补发：勿扰结束不会凭空补一个
  过期的 working 出来（诚实规则，见 §3）。
- 勿扰不是“隐身”：窗口还在，只是静止 + 只显示“待机（勿扰中）”。

## 3. 状态映射规则（只认真实事件）

### 3.1 事件 → 娃娃状态

宿主（主窗口 / 网关）把真实任务流喂给桌宠：`MallowPetAgentEvent`，
`type` 只能是以下 7 种；其它一律忽略（`applied: false`，
`reason: 'unknown-event-ignored'`），不抛错、不改状态。

| 事件 type | 娃娃状态 | 备注 |
|---|---|---|
| `agent-listening` | listening（倾听） | 真实语音 / 输入监听进行中 |
| `agent-thinking` | thinking（思考） | 模型推理中 |
| `agent-working` | working（工作中） | 工具调用 / 生成执行中 |
| `agent-done` | done（完成） | 真实完成；停留 4 秒后回待机（dwell 只是表情停留） |
| `agent-error` | error（出错） | 真实失败；**粘性**，一直停到下一个真实事件或用户点“知道了” |
| `agent-celebrated` | celebrating（庆祝） | 只有宿主显式发庆祝事件才庆祝；停留 3 秒后回待机 |
| `agent-idle` | idle（待机） | 空闲 |

### 3.2 硬规则（测试逐条覆盖）

1. **无事件 = 待机**：桌宠启动、恢复、事件流断开时都是 idle，不会
   自己变成 thinking / working / done。
2. **不知道的事件 = 不存在**：类型不在表里就忽略，`lastEvent` 不记它。
3. **done / celebrating 不续杯**：dwell 到期回 idle；dwell 期间来了新
   事件，旧计时器清掉，新状态不受旧计时器影响（不会把 working
   误写回 idle）。
4. **error 不自动好**：时间过去多久都还是 error；只有下一个真实事件
   或用户手动“知道了”才能清掉。清掉是清展示，不是伪造“任务好了”。
5. **勿扰丢弃**：DND 期间事件不进 `lastEvent`、不排队、不补发。
6. **celebrating 不自动触发**：任务完成只发 `agent-done`；想庆祝，
   宿主必须另发 `agent-celebrated`。完成 ≠ 庆祝，桌宠不替宿主决定
   什么值得庆祝。
7. **状态文字只说已发生的**：状态胶囊显示 `Mallow：工作中` 这类
   文案；`error` 时加一行“出错了，点我打开聊天看看”，不编造
   错误原因（`message` 有原文才透传，没有就不写）。

### 3.3 事件来源（待接线，见 §6）

今天没有一条真实事件流接到桌宠：主窗口的任务事件（ModesView /
ChatView / useAgentControl）还没有喂给 `mallow-pet` 窗口的通道。
在接线完成前，桌宠**诚实地一直待机**——这是正确行为，不是 bug。
接线方案见 §6.1，闭环检查见 CLOSED-LOOP.md（L-02 标“待接线”）。

## 4. 交互

### 4.1 单击娃娃 → 打开聊天

- 发 `open-chat` 事件；宿主应调 `mallow_pet_open_chat`（显示并聚焦
  主窗口）。桌宠窗口本身不承载聊天。
- 单击不改娃娃状态（working 时点一下不会把它点回 idle）。
- 键盘可达：娃娃区是 `role="button"`，Enter / Space 同样开聊天；
  有可见焦点环。

### 4.2 右键菜单

右键（`contextmenu`，已 `preventDefault`）打开自定义菜单；Esc 关闭；
菜单项全部是原生 `<button>`，键盘可达。

| 菜单项 | 行为 |
|---|---|
| 打开聊天 | 同 §4.1 |
| 换装：视频 / 编程 / 办公 / 主页 | `setMode` + 发 `mode-change`；当前模式打 ✓；换装即 DollCompanion 的 mode 切换（琥珀贝雷帽 / 薄荷耳机 / 墨蓝领结 / 雏菊发夹），220–300ms 渐变由 DollCompanion 自带 |
| 勿扰模式：开 / 关 | `setDnd` + 发 `dnd-change` |
| 知道了，清除出错状态 | 只在 error 时出现；`clearError()` |
| 隐藏 Mallow | `hidePet()` + 发 `hide`；宿主调 `mallow_pet_hide` 关原生窗口 |

### 4.3 模式切换换装

- 模式事实来源是宿主：主窗口切模式 → `mode` prop 变化 → 桌宠跟随
  换装（`watch`）。
- 菜单里手动换装 → 发 `mode-change`，宿主应同步主窗口模式
  （否则下次宿主模式变化会把桌宠换回来——这是“宿主说了算”的
  正确行为，不是 bug）。
- 独立 pet 窗口（宿主不传 mode）时，桌宠用自己记住的偏好模式。

### 4.4 偏好（localStorage）

单键 JSON，键名：**`marguerite.mallow-pet.prefs.v1`**。

```json
{ "visible": true, "position": { "x": 1728, "y": 848 }, "mode": "home", "dnd": false }
```

- `visible`：上次是否隐藏；`position`：上次拖拽位置（null = 用缺省右下角）；
  `mode`：记住的模式；`dnd`：勿扰开关。
- 读偏好逐项校验：坏 JSON / 字段类型非法 / 模式不在四种里 → 该项回
  默认值，不抛错、不丢其它项。写偏好失败（存储不可用）静默跳过，
  桌宠仍能用，只是下次不记得。
- 注意：这是**前端偏好**，不是授权、不是用量、不是任务状态；
  里面没有任何密钥与个人信息。

## 5. Tauri 侧

### 5.1 命令（`gui/src-tauri/src/mallow_pet.rs`，未编译）

| 命令 | 作用 |
|---|---|
| `mallow_pet_show`（async） | 建窗 / 显示（幂等） |
| `mallow_pet_hide` | 隐藏（幂等，不存在静默成功） |
| `mallow_pet_toggle`（async） | 托盘切换 |
| `mallow_pet_open_chat` | 显示并聚焦主窗口；主窗口不存在返回 Err |

- 建窗命令必须是 `async fn`：同步命令在 Windows 上建 WebView 会死锁
  （WebView2 已知问题；batch-9 的 `task_overlay_create` 就是前车之鉴，
  本批命令只建窗、不做同步阻塞操作）。
- 失败返回 `Err(String)`，不谎报成功；`created` 只表示是否新建，
  `visible` 才是命令完成后的真实可见状态。
- Mallow 是纯 SVG/CSS，无 WebGL：不需要 `reset_background`
  与 QA 故障注入命令。

### 5.2 窗口配置（`tauri.conf.json` 片段）

见 `gui/src-tauri/tauri.conf.json.pet-window-snippet.json`：
label `mallow-pet`，168×208，无框、透明、置顶、不进任务栏、
不可缩放、`visible: false`、`acceptFirstMouse: true`、URL `/mallow-pet`。

### 5.3 二选一（不可两处都建窗）

- 首选运行时建窗（`mallow_pet_show` 里的 `WebviewWindowBuilder`），
  与任务悬浮球同一模式；此时 `tauri.conf.json` 里**不要**
  再声明 `mallow-pet` 窗口。
- 备选静态声明（§5.2 的片段）；选这条路时删掉 Builder 分支，只留
  “已存在则 show”。
- 两处都建会报 label 重复，启动即错。

### 5.4 capability allowlist（见 `capabilities/mallow-pet-capability-snippet.md`）

- `windows` 加 `"mallow-pet"`；权限加 9 条 `core:window:allow-*`
  （show/hide/set-position/outer-position/start-dragging/
  set-always-on-top/set-focus/set-ignore-cursor-events）与 4 条
  `allow-mallow-pet-*`（与 `MALLOW_PET_COMMANDS` 逐条对齐）。
- 没有给 Mallow 加文件读写、子进程、网络、剪贴板权限。
- 合入时三处同步：`lib.rs`（模块 + invoke_handler，见
  `lib-rs-integration-snippet.txt`）+ `build.rs`（命令清单）+
  `capabilities/default.json`。缺一处，release 下报 ACL 拒绝
  （dev 下不拦，所以 dev 跑得通不等于 release 行）。

## 6. 宿主接线（合并时做，不在本批代码里）

### 6.1 真实事件流（L-02，待接线）

- 主窗口在任务状态变化时（thinking / working / done / error，
  以 ChatView / ModesView / useAgentControl 的真实状态为准）向
  `mallow-pet` 窗口发事件：首选 Tauri `emit_to("mallow-pet", "mallow-pet-agent-event", event)`，
  pet 窗口内 `listen` 后调 `applyAgentEvent`；备选主窗口直接调
  前端事件总线（同源时）。
- 在此之前桌宠诚实待机；**不许**为了“让桌宠动起来”在 pet 窗口里
  写定时器假装 thinking / working（那是 REVIEW.md §8 点名的
  “娃娃闪 done”式说谎）。

### 6.2 路由（已接线，2026-11-30）

- webui 路由 `/mallow-pet`：宿主壳 `MallowPetView.vue` 全屏只挂
  `MallowPetWindow.vue`（无导航、无主窗口外壳），供 `mallow_pet_show`
  的 URL 加载；`App.vue` 的无壳路由名单与 `base.css` 的无壳样式
  已同步改成 `mallow-pet`。宿主把娃娃的 `open-chat` / `hide` 翻译成
  `mallow_pet_open_chat` / `mallow_pet_hide`；窗口重新可见时在
  `visibilitychange` 里调子组件的 `restorePet()`，避免托盘恢复后
  留下一个空窗口（原生窗口显隐与 Vue 的 `visible` 是两层状态）。

### 6.3 托盘与主窗口入口（托盘已接线，2026-11-30）

- 托盘菜单“显示 / 隐藏 Mallow”已接线，调 `mallow_pet_toggle` /
  `mallow_pet_hide`（沿用原桌宠托盘项的位置与快捷键 CmdOrCtrl+Shift+P）。
  启动默认开：主窗口挂载时读偏好（`visible` 缺省 `true`），为开且在
  桌面壳里就调 `mallow_pet_show` 建窗 / 置前（幂等）；用户在桌宠
  右键菜单里隐藏后，偏好记为关，下次启动不再自动出现，托盘可手动恢复。
- 桌宠 `open-chat` 事件 → 宿主调 `mallow_pet_open_chat`（显示并聚焦主窗口）。
- 待补：主窗口设置页的“Mallow 桌宠”开关（目前开关入口是托盘 +
  桌宠右键菜单，设置页尚未落地）。

## 7. 性能与可达性

- **低 CPU**：娃娃是静态 SVG + CSS 动画，无 canvas、无 WebGL、
  无 `requestAnimationFrame`、无轮询；唯一计时器是 done/celebrating
  的 dwell（一次性的 `setTimeout`，到期即清）。事件驱动，不到事件不做事。
- **勿扰即静止**：DND 时全部动画停掉；`prefers-reduced-motion` 时
  同样全停（DollCompanion 自带 + 本窗口 CSS 兜底）。
- **可达性**：娃娃区 `role="button"` + aria-label（含当前状态）；
  状态文字 `aria-live="polite"`；菜单全键盘可达、Esc 关闭；
  焦点可见；error 不用刺眼红色（DollCompanion 的 error 是柔和
  下垂 + “Need a hand?”，本窗口中文提示同样温和）。
- **不打扰**：桌宠不弹通知、不抢焦点（`open-chat` 是用户点的才聚焦
  主窗口）；勿扰期间连状态变化都不表演。

## 8. 文件清单（本批 staged，未推送）

| 文件 | 说明 |
|---|---|
| `mallow-pet-design-2026-11-30.md`（本文件） | 设计稿 |
| `webui/src/composables/useMallowPet.ts` | 状态机、拖拽数学、偏好读写 |
| `webui/src/components/marguerite/MallowPetWindow.vue` | 窗口外壳，复用 DollCompanion.vue |
| `webui/src/composables/useMallowPet.test.ts` | vitest（状态机） |
| `webui/src/components/marguerite/MallowPetWindow.test.ts` | vitest（组件） |
| `gui/src-tauri/src/mallow_pet.rs` | 4 个 Tauri 命令 + 3 个 Rust 单测（未编译） |
| `gui/src-tauri/tauri.conf.json.pet-window-snippet.json` | 窗口配置片段 |
| `gui/src-tauri/capabilities/mallow-pet-capability-snippet.md` | allowlist 补法 |
| `gui/src-tauri/lib-rs-integration-snippet.txt` | lib.rs 合入步骤 |
| `CLOSED-LOOP.md` | 闭环检查 |
| `README.md` | 本批说明与复跑方法 |

复用、不重画：娃娃本体 0 行新画，全部来自已在桥上的
`DollCompanion.vue`（七态 + 四模式换装 + 呼吸 2.4s + 减弱动效）。

## 9. 诚实边界（写进任何汇报前必须先写这段）

- 没有在真实桌面跑过：窗口行为（置顶、透明、无框、原生拖拽、
  托盘恢复）只在 jsdom harness 里验了 JS 兜底逻辑，原生路径
  须 Windows 真机验证。
- Rust 未编译：`mallow_pet.rs` 的 3 个 `#[cfg(test)]` 单测没跑过；
  `lib.rs` 本批改动（模块声明、命令注册、托盘、allowlist 同步）
  也没编译过；`cargo check` / `cargo test` 须在 Windows 上跑。
- 事件流未接线：今天桌宠只会待机；`agent-*` 事件的真实来源
  （ChatView / ModesView / useAgentControl）还没喂进来。
- 路由与托盘已接线（2026-11-30）：`/mallow-pet` 路由、托盘恢复、
  启动默认开都在；设置页的“Mallow 桌宠”开关待补。
- core 的 pet.* RPC 状态机仍在仓库里，是无调用方的死后端：
  前端调用方已全部删除，待 Windows 本机 `cargo check` 通过后再删，
  删时须同步删 `methods.rs` 的分发、`gateway/pet.rs`、`workbench/pet.rs`
  与相关单测（`pet_v2` 是否依赖 `pet` 的类型须先核实）。
- `lib.rs` 的 async 死锁回归锁只覆盖 `lib.rs` 本身：Mallow 的
  `mallow_pet_show` / `mallow_pet_toggle` 定义在单独的 `mallow_pet.rs`
  里，须在 Windows 上以 `cargo test mallow_pet` + 代码审查拿住这两条仍是 async。
- 仓库级门禁一次没跑过：本批数字全部是独立 harness 的 <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->
  （vitest + vue-tsc），不是仓库级 `npm run typecheck` / 全量门禁。

## 10. 待 Noah 定夺（1–3 已定，2026-11-29 22:48）

1. ~~鲸鱼娘桌宠去留~~ **已定：不留，Mallow 独占**。既有桌宠悬浮窗
   已于 2026-11-30 干净移除（见 §1.3）。
2. ~~桌宠默认开还是默认关~~ **已定：默认开**（`visible: true`，首次启动即
   在右下角出现；`App.vue` 启动时调 `mallow_pet_show`）。若 Noah 要改默认关，
   改 `DEFAULT_MALLOW_PET_PREFERENCES.visible` 与 `App.vue` 的调用点即可。
3. ~~尺寸 168×208 是否合适~~ **已定：合适，不改**。娃娃 120px；想要更大 / 更小
   只改 `MALLOW_PET_W/H` 与 DollCompanion 的 `size`，不用重画。
4. 勿扰是否默认开：本批默认关（待 Noah 定夺）。
