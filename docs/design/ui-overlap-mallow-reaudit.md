# Mallow 桌宠遮挡重审（2026-12-02）

底本：`docs/design/ui-overlap-audit.md`（2026-11-11／12，10 项问题）。
桥头：`65fcadec`（`65fcadec22756d277df9b1914b62604ba27c2a6e`，`muse-bridge`）。
审计对象：`webui/src/components/marguerite/MallowPetWindow.vue`（Mallow 是否压住控件）。
方法：桥上文件逐行读码审计（本批未跑 dev server、未跑 Playwright、未在真机看过；
所有“无遮挡”结论指代码层面可判定的部分，OS 级实例需真机实测，见末节）。

## 结论先行

- **未发现真实遮挡实例，本批不做代码修复。** 旧审计的桌宠遮挡（#2 气泡拦截 MCP
  Refresh、#9 桌宠压住健康报告卡）是页内 DOM 重叠；旧页内桌宠组件已不存在，
  Mallow 从不在主窗口 DOM 里挂载，两项由架构关闭，无法复现。
- **旧 24px 规则不可复用。** 其载体 `components/pet/petOcclusion.ts` 与
  `components/pet/DesktopPet.vue` 在桥上均不存在（`webui/src/components/pet/`
  目录 404）；现存栈（MallowPetWindow.vue、useMallowPet.ts、mallow_pet.rs）里
  没有任何净空／遮挡判定。文件里唯一的“24px”是菜单阴影模糊值，与控件净空无关。
- **OS 级重叠机制真实存在，但属桌宠固有行为，不是可修的缺陷。** Mallow 是
  168×208 的独立置顶窗口（always_on_top），绘出的区域会拦截落在其上的点击；
  用户可拖走或隐藏（已有缓解）；跨窗的 24px 规则无法移植（DOM 检查跨不了窗口，
  需 IPC 方案设计，另立一批）。缺省矩形是否正好压住某个控件，取决于主窗口
  几何，未实测，不宣称。
- **另发现一处真实缺陷（不在本批修复范围）：原生窗口里右键菜单不可见。**
  菜单横跨 174..362px，而原生窗口宽 168px，整个菜单在可视区之外。见查 7 与修复建议。

## 逐项检查

### 查 1 — 旧 24px 规则载体是否存在

- `webui/src/components/pet/`：get_file_contents 返回“路径不存在”（目录不在桥上）。
- `petOcclusion.ts`（`PET_CLICKABLE_SELECTORS`、`PET_CONTROL_CLEARANCE = 24`、
  `petViolatesControlClearance()`）与 `DesktopPet.vue`（`evaluateParking()`、
  `petClientRect()` 并气泡外框）：随旧组件一起消失，桥上无此二文件。
- 结论：旧规则无载体，不可复用；“24px 净空由停放判定强制”这条链路在新栈里不存在。

### 查 2 — MallowPetWindow.vue 有无净空／遮挡判定

全文件逐行读过（SHA `7348966e`，约 560 行）：无 `elementFromPoint`、无 keep-out、
无 parking／clearance／occlusion 相关代码；无任何“压住控件则隐藏”的逻辑。
文件里唯一的“24px”是样式 `:498` 菜单阴影 `box-shadow: 0 8px 24px rgba(0,0,0,0.18)`
（模糊半径，不是净空）。
另两处 24px 含义不同，均不是控件净空：

| 位置 | 24px 的含义 |
|---|---|
| `useMallowPet.ts:34` `MALLOW_PET_EDGE_MARGIN_PX = 24` | 缺省位置离**屏幕边** 24px（`:227-228`） |
| `mallow_pet.rs:69` `x + ww - w - 24.0` | 同上，Rust 侧缺省位置离工作区边 24px |

### 查 3 — 挂载拓扑：Mallow 在不在主窗口 DOM 里

- `webui/src/App.vue`（2897 行）全文检索：`MallowPetWindow` 0 处。主窗口不挂桌宠。
- 唯一挂载：`webui/src/views/MallowPetView.vue:15`，在路由 `/mallow-pet` 下全屏挂
  `MallowPetWindow`（`.mallow-pet-view` 为 `100%×100%`、背景透明，`:60-63`）。
  该路由由 `webui/src/router/desktopRoutes.ts` 注册，仅 `platform.capabilities.isDesktop`
  时生效；App.vue 的无壳路由名单里有 `mallow-pet`。
- 主窗口只在启动时调命令建窗：App.vue `:2536-2545`，偏好 visible 且在桌面壳里时
  `invoke('mallow_pet_show')`（幂等）；并排除全部无壳浮窗自身。
- 结论：Mallow 只活在独立桌宠窗口里，从不在任何业务页的 DOM 里。

### 查 4 — 旧 #2／#9 能否复现

- #2（1024×768，MCP Refresh 被气泡拦截）：新组件**没有气泡元素**。旧 `.pet-bubble`
  不存在；状态是窗内一条小 pill（`.pet-status`，`:440` 附近），不伸出窗口。
  无气泡可拦截任何按钮。
- #9（1024×768，桌宠压住“健康报告”卡片）：那是页内 DOM 重叠；现主窗口 DOM 里
  没有桌宠元素，无从重叠。
- 结论：两项由架构关闭，不是“修掉了判定逻辑”；复测对象已不存在。

### 查 5 — 原生窗口几何（OS 级）

`gui/src-tauri/src/mallow_pet.rs`（SHA `2bdd1441`，文件头自述**未编译**）：

| 项 | 读数 |
|---|---|
| 窗口 | label `mallow-pet`，URL `/mallow-pet` |
| 尺寸 | `inner_size(168, 208)`（`:112`） |
| 透明／边框 | `transparent(true)`、`.decorations(false)`（`:114-115`） |
| 置顶 | `.always_on_top(true)`（`:116`）；已存在时 show 后再 `set_always_on_top(true)`（`:81`、`:151`） |
| 其他 | `skip_taskbar(true)`、`.resizable(false)`（`:118-119`） |
| 缺省位置 | 工作区右下角离边 24px（`:69`）；无显示器信息回退 `(640, 480)`（`:70`） |

组件侧原生模式（MallowPetWindow.vue `:392-393`）：根节点 `position: absolute; inset: 0`，
铺满整个原生窗口。浮动模式（`:378-388`）：`position: fixed`、168×208、`z-index: 9999`。

结论：这是一扇 168×208 的常驻置顶窗。绘出的区域（娃娃 120×120、状态 pill、
提示行、成长徽章、菜单）会拦截落在其上的点击；透明像素是否把点击透传到下层窗口，
是 Windows WebView2 的平台行为，代码无法判定，待真机实测。缺省矩形落在屏幕右下角；
主窗口最大化时该区域的主窗口内容会被盖住，但是否正好是某个可点击控件，取决于
页面与主窗口几何，本次未实测，不宣称。

### 查 6 — 浮动模式（浏览器预览／测试）

- `position: fixed` + `z-index: 9999`，JS 拖拽可放到视口内任意位置；
  只有视口夹取（`clampPetPosition`，useMallowPet.ts `:233-236`）与 16px 吸边
  （`snapPetPosition`，`:242-249`），无控件避让。
- 按组件头注释，浮动模式只用于“浏览器预览／测试（jsdom）”；生产页不挂载（查 3）。
- 风险登记：若将来有业务页在页内挂载该组件，遮挡风险会原样回来且无防护；
  届时须另做页内避让，本批不预写。

### 查 7 — 右键菜单在原生窗口里不可见（本次审计发现的真实缺陷）

`.pet-menu`（MallowPetWindow.vue `:487-499`）：

```css
.pet-menu {
  position: absolute;
  top: 8px;
  left: calc(100% + 6px);   /* :489 */
  min-width: 188px;
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.18);   /* :498 */
  z-index: 10000;   /* :499 */
}
```

- 包含块是根节点（原生模式 168px 宽）：菜单左缘在 174px，横跨 **174..362px**；
  原生窗口可视区只有 0..168px，**整个菜单在可视区之外**；纵向约 260px 也超过窗口高 208px。
- 无任何开菜单时扩窗的代码（mallow_pet.rs 无 resize 调用；组件层无窗口尺寸调用）。
- 测试未覆盖：`MallowPetWindow.test.ts`（196 行）只断言菜单 DOM 存在／开合／各按钮行为，
  jsdom 测不出布局；0 处 occlusion／clearance／z-index／几何断言。
- 影响：原生模式（生产模式）下右键看不到菜单，菜单里的“打开聊天／换装／勿扰／隐藏”
  在桌宠本体上不可达（托盘入口不受影响）。**这不是遮挡，是反向缺陷（自身不可见），
  不在本批“只修真实遮挡”的范围，不在此批改；修复建议见下。**
- 浮动模式（预览）下菜单在页内正常显示，此时它会盖住桌宠右侧的页面内容——
  但那是用户右键唤出的临时菜单，且浮动模式非生产，不计为遮挡问题。

### 查 8 — 稿内 #1／#3／#5／#6／#8 修复复核（`webui/src/styles/shell-a11y.css`，442 行）

| 稿内项 | 复核结果 |
|---|---|
| #1 模式切换器点不到 | `pointer-events: auto` ×1（`.mode-badge-wrap` 规则在） |
| #3 图标轨折叠按钮越界 | `.sidebar-brand` 改纵向两行规则在 |
| #5 84px 双倍间距 | `margin-block-start: 0` ×1（`.control-stage > *` 规则在） |
| #6 一级块间距漂移 | 同上（去子块自带 margin 的规则在） |
| #8 BGM 热区重叠 6px | `.bgm-caret { margin-left: 0 }`、`.bgm-menu-wrap` 规则在 |

#4／#7 稿内自述已修（顶栏安全区策略、版本读数不渲染），#10 为观察项；本批未重做。

### 查 9 — 测试覆盖

`MallowPetWindow.test.ts`（196 行）：覆盖渲染与真实事件映射、右键菜单开合与各按钮、
JS 兜底拖拽与贴边、勿扰静止。0 处遮挡／净空／几何断言；菜单位置无断言。

## 修复判定：不做代码修复

- 无真实遮挡实例：DOM 类遮挡已由架构关闭（查 3、查 4）；OS 级重叠是桌宠固有行为，
  已有用户侧缓解（拖走：原生 `startDragging`；隐藏：菜单／托盘，偏好持久化；
  勿扰只停动画，不移动位置，不缓解遮挡），且无诚实的最小修复可用——
  缺省位置换到别处只是把重叠换个地方；跨窗 24px 规则需要主窗口经 IPC 上报控件
  矩形，是方案级设计，不是本批一行修复。
- 因此本批只出本审计结论文档，不改任何组件代码。

## 菜单缺陷的修复建议（供跟进批，不在本批实施）

- 首选：菜单改窗内面板——在 168×208 窗口内渲染（例如娃娃下方覆层），宽 ≤156px，
  高随内容滚动或折叠；浮动模式保持现有右侧展开（页内空间足够）。
- 备选：开菜单时 Rust 侧临时扩窗（`set_size` 到菜单尺寸，关菜单恢复 168×208），
  需处理扩窗方向（右缘贴屏时向左扩）与多显示器。
- 不建议：只把 `left` 改成向左开——左开同样出窗（窗口左侧无空间），修不好。
- 跟进批须补：菜单几何单测（native／floating 两模式断言菜单矩形在可视区内）+
  真机目视（右键菜单可见、可点）。

## 仍待 Windows（真机）

1. 目视：主窗口最大化 1440×900 时，桌宠缺省矩形（屏右下角）压住主窗口哪个区域，
   有无可点击控件；拖动主窗口／改变尺寸后是否仍有控件被压。
2. 透明像素点击透传：Windows WebView2 下，点桌宠窗口透明处是否落到下层窗口。
3. 右键菜单原生可见性确认（查 7 的目视验证）。
4. 拖拽／隐藏／托盘恢复／勿扰全流程。
5. `isDesktop` 能力位：真机上 `/mallow-pet` 路由是否注册。若为 false，悬浮窗加载
   `/mallow-pet` 会落到 NotFound（168×208 置顶窗里显示“未找到 + 整条侧栏”，
   见 `webui/src/router/index.ts:29-34` 注释的 2026-10-23 缺陷模式）。
6. `mallow_pet.rs` 未编译：先 `cargo check`／`cargo test`，再谈接线与真机建窗验证。
