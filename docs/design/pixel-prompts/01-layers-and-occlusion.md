# 图层与遮挡 · 单独成章

> 本章只管一件事：**谁压在谁上面，以及什么情况算遮挡事故**。
> 数值来源：`webui/src/styles/layers.css`、`chat-view.css`、`chat-surface-v2.css`、`base.css`、`components/chat/line/LineDock.vue`，以及 2026-11-11 截图与既有审计。
> 冲突时以 `docs/design/ui-overlap-audit.md` 的实测与顶栏策略为准。

---

## 1. 应用级层级表

| z | 令牌 | 层 | 是否可点击 | 典型对象 |
|---|---|---|---|---|
| 0 | `--layer-content` | 内容 | 是 | 页面主体、消息、卡片 |
| 100 | `--layer-aux` | 辅助轨 | 部分是 | 提示条、状态条、消息悬停工具、底部 tab |
| 400 | `--layer-workbench` | 工作台侧板 | 是 | AppWorkbench overlay |
| 600 | `--layer-pet` | 桌宠 | 是（仅自身） | DesktopPet / PetOverlay |
| 610 | `--layer-pet-menu` | 桌宠菜单 | 是 | 右键菜单、PSI 面板 |
| 700 | `--layer-drawer-scrim` | 抽屉遮罩 | 是（关闭） | 侧栏抽屉遮罩 |
| 710 | `--layer-drawer` | 抽屉 | 是 | 侧栏抽屉 |
| 720 | `--layer-drawer-menu` | 抽屉菜单 | 是 | 图标轨浮出菜单、侧栏提示 |
| 800 | `--layer-modal-scrim` | 弹窗遮罩 | 是（关闭） | 设置 / 分享 / 确认 |
| 810 | `--layer-modal` | 弹窗 | 是 | 对话框 |
| 840 | `--layer-modal-top` | 置顶确认 | 是 | 二次确认、诊断 |
| 860 | `--layer-toast` | 通知 | 否（默认） | ToastHost |
| 870 | `--layer-context-menu` | 右键菜单 | 是 | 行/卡片菜单 |
| 880 | `--layer-tip` | 悬停提示 | 否 | v-tip |
| 2147483000 | `--layer-boot` | 启动 | 否 | Boot / Splash |

规则：
- 应用级浮层**只准**引用上表令牌；组件内部局部 z-index 不在此列，但不得跨出自身 stacking context。
- 抽屉低于弹窗、高于桌宠；桌宠低于抽屉，所以抽屉打开时桌宠不得画在抽屉之上。
- 通知低于右键菜单与提示；提示永远最上（应用级）。

---

## 2. 组件局部层级（只在自身 stacking context 内比较）

| z | 选择器 | 文件:行 | 说明 |
|---|---|---|---|
| 1 | `.chat-thread-shell` | `chat-view.css:297-306` | 高于 ParticleField（0） |
| 5 | `.chat-fork-transition-overlay` | `chat-view.css:383-391` | 分叉状态条 |
| 10 | `.chat--composer-floating .chat-composer-dock` | `chat-view.css:757-763` | 浮动输入停靠 |
| 20 | `.chat-more-actions-menu` | `ChatComposer.vue:1892-1905` | 「更多」菜单 |
| 25 | `.plan-run-dock` | `chat-view.css:791-799` | 计划运行条 |
| 30 | `.chat-slash` / `.chat-session-popover` | `chat-view.css:827-846` / `962-972` | 斜杠菜单 / 会话弹层 |
| 31 | `.chat-generate-panel` | `ChatComposer.vue:1873-1883` | 生成图片/视频面板 |
| 35 | `.plan-questionnaire-dock` | `chat-view.css:770-779` | 计划问卷 |
| 100 | `.msg-ai-actions` / `.msg-user-actions` | `chat-surface-v2.css:271-291` | 消息悬停工具 |

硬约束：
- 菜单/弹层必须锚定在自己的 dock（`.chat-composer-dock`）上，不得锚定聊天容器底部；否则落地页居中时会漂走。
- 输入区浮层向上展开，底部不得超出视口；展开后内容可滚动（`.chat-slash` `max-height:200px`；`.chat-generate-panel` `max-height:min(70vh,640px)`）。

---

## 3. 「谁压在谁上」矩阵

| 上层 ↓ / 下层 → | 消息 | 输入卡 | 进度卡 | 侧栏 | 顶栏 | 右缘浮条 | 桌宠 |
|---|---|---|---|---|---|---|---|
| 输入卡 | 允许（滚动内容从下方穿过，但底部预留 `--composer-dock-h`） | — | 不允许重叠 | 不重叠 | 不重叠 | 让出 56px | 不允许 |
| 进度卡 | 允许（属于消息流） | 不允许重叠 | — | 不重叠 | 不重叠 | 让出 56px | 不允许 |
| 侧栏抽屉 | 覆盖（z=710） | 覆盖 | 覆盖 | — | 覆盖 | 覆盖 | 覆盖 |
| 顶栏 | 不覆盖正文（内容让出安全区） | 不覆盖 | 不覆盖 | 不覆盖 | — | 不覆盖 | 不覆盖 |
| 右缘浮条 | 允许滚动内容从其下穿过 | 不覆盖输入卡控件 | 不覆盖 | 不覆盖 | 不覆盖 | — | 不允许 |
| 桌宠 | **不允许压住任何可点击控件** | 不允许 | 不允许 | 不允许 | 不允许 | 不允许 | — |
| 弹窗 / 抽屉 | 覆盖全部 | 覆盖 | 覆盖 | 覆盖 | 覆盖 | 覆盖 | 覆盖 |

**判定「遮挡事故」的三个条件（满足任一即事故）**：
1. 目标控件的中心点 `elementFromPoint` 返回的不是它自己或其后代。
2. 目标控件的可点击面积被其他层覆盖 ≥1px²，且该层不是它的父级装饰。
3. 用户必须滚动或改变窗口才能点到本应常驻的控件。

---

## 4. 顶栏安全区（引用审计，不另立方案）

- 顶栏：`position:absolute; inset:12px 12px auto 12px; height:36px`（`base.css:1829-1843`）；聊天顶栏为 `position:relative`，高 52/48/40（`base.css:1845-1867`）。
- 内容滚动视口 `margin-block-start:54px`、`padding-block-start:6px`（`ui-overlap-audit.md` §「顶栏策略」）。
- 验收读数（审计修后）：内容视口 top=54、栏下沿=50、clearance=+4、栏带内可见内容=0、被遮挡控件=0。
- 聊天页 `.content--chat` 排除（`marginTop=0`），其自身 `top=56` 为布局值。
- **算没做到**：滚动到底时任何文本/控件进入 y=0..50 的栏带；或为了遮挡而在栏上加不透明底板。

---

## 5. 对话页浮层与滚动内容

### 5.1 浮动输入框的策略冲突（必须记录）

| 来源 | 声明 | 结果 |
|---|---|---|
| `chat-view.css:757-763` | `.chat--composer-floating .chat-composer-dock { position:absolute; bottom:0; z-index:10 }` | 浮动，内容从下方穿过 |
| `chat-surface-v2.css:434-439` | `.chat.chat-surface-v2.chat--composer-floating .chat-composer-dock { position:relative !important; ... }` | **v2 下强制回流**，浮动静止 |

结论：**当前 v2 对话页的「浮动输入」实际是文档流内的输入带**。类名与 `--composer-dock-h` 预留仍在，但 `position` 被 `!important` 改回 `relative`。这是一处代码级不一致，列入 `gaps.md`（G-01），状态「需决策」：要么删掉浮动分支与相关变量，要么让 v2 真正浮动并保留底部让位。

### 5.2 输入带让位

- 浮动分支（若启用）：`.chat-thread` 底部 `padding-bottom: calc(var(--composer-dock-h, 12.5rem) + 0.5rem)`（`chat-view.css:344-346`）。
- 错误卡阅读态：`--error-card-minimal` 时底部预留精确等于 dock 高度，并隐藏 LineDock / 用量条 / 回到最新（`chat-view.css:354-362`）。
- 右缘浮条：`.chat-composer-dock > .ld { margin-inline-end: var(--chat-right-rail-reserve) }` = 56px（`chat-surface-v2.css:449-452`）。
- **算没做到**：最后一条消息被输入卡覆盖；输入卡与进度卡垂直间距 <8px；右缘浮条压住产线条尾部。

---

## 6. 桌宠避让规则

实测实例（来自 `ui-overlap-audit.md`）：

| 视口 | 页面 | 被压对象 | 读数 |
|---|---|---|---|
| 1024×768 | overview | 健康报告卡 | 桌宠 `636..804 × 502..688`，卡片 `110..978 × 621..696`，重叠 11135px² |
| 1024×768 | mcp | Refresh 按钮 | 按钮 `721..821 × 104..140`，命中 `(771,105)` 返回 `div.pet-bubble` |
| 1440×900 | overview | 无 | 桌宠 `1052..1220 × 634..820`，卡片 `325..1375 × 492..566`，重叠 0 |

规则（写进验收，不改 `components/pet/**`）：
1. 桌宠默认位固定在右下安全区；与内容区右缘、底缘各留 ≥24px。
2. 任何可点击控件的矩形与桌宠（含气泡）矩形交集面积必须为 0。测试点取控件四角 + 中心 + 四条边中点，共 9 点。
3. 桌宠允许覆盖纯文本/装饰背景，但一旦覆盖到按钮、链接、输入框、开关，必须自动避让（上移或左移）。
4. 抽屉/弹窗打开时，桌宠不得出现在遮罩之上（z=600 < 700）。
5. **算没做到**：任一命中测试返回 `pet-*`；或避让后桌宠跑出视口。

截图（1920×1080）中桌宠位于画布左侧 `shot(300..460, 220..520)`（粗测，图像边界），与输入卡 `shot(738..1442, 416..920)` 无交集，**本帧不构成事故**。

---

## 7. 右缘浮条与滚动条

截图右缘 `shot(x=1860..1920)` 全高复核：
- 上部：一条纵向滚动条（thumb 约 `8×100px`，下方一个向下三角），不是文字。
- 下部：竖排浮条 `＋ 新增面板` / `▭ 展开面板`，宽约 56px，位于 `shot(y=790..980)`。
- 底部状态带：`↑ Ctrl+J 展开/收起 ×`。

规则：
- 右侧浮条宽 56px，必须参与输入区让位（`--chat-right-rail-reserve`）。
- 滚动条宽：全局 6px（`base.css:108`）；对话转写 10px（`chat-view.css:452-454`），thumb 圆角 5px。
- 滚动条不得覆盖控件；若控件贴右缘，必须留 ≥10px 滚动条槽。
- **算没做到**：浮条压住输入卡/产线条；滚动条 thumb 盖住按钮；浮条在 ≤820px 仍显示并挤压正文（应在该断点隐藏，改由「更多」承载）。

### 7.1 用户指认的「↑ 36px」量距标注

- 用户描述：右侧靠边露出两处「↑ 36px」量距标注。
- 原图复核：对 `shot(1860..1920, 0..1080)` 做 8× 放大，未检出 `36px` 字样；可见对象为上表的滚动条与竖排浮条。
- 判定：**条目保留**（G-02）。两种可能：① 截图来源叠加了审计量距层，未进入应用 DOM；② 低分辨率下把「↑ + 竖排文字」误读为「36px」。
- 待办：请用户确认该标注是否来自截图工具；若是 DOM 内调试层，必须移除或仅在 `?debug=1` 下渲染。

---

## 8. 通知、提示、右键菜单

- Toast：`top:64px`，让开 36px 顶栏 + 12px inset + 间距（`ToastHost.vue:47` 注释）。
- 提示（v-tip）：z=880，必须 `pointer-events:none`；不得拦截点击。
- 右键菜单：z=870，打开时点击外部关闭；不得超出视口，超出时翻转方向。
- **算没做到**：提示层挡住点击；Toast 压住顶栏按钮；右键菜单被视口裁切。

---

## 9. 图层验收脚本（只读）

```js
// 对一个控件做 9 点命中测试
function hitTest(sel) {
  const el = document.querySelector(sel)
  const r = el.getBoundingClientRect()
  const pts = [
    [r.left + r.width / 2, r.top + r.height / 2],
    [r.left + 1, r.top + 1], [r.right - 1, r.top + 1],
    [r.left + 1, r.bottom - 1], [r.right - 1, r.bottom - 1],
    [r.left + r.width / 2, r.top + 1], [r.left + r.width / 2, r.bottom - 1],
    [r.left + 1, r.top + r.height / 2], [r.right - 1, r.top + r.height / 2],
  ]
  return pts.map(([x, y]) => {
    const top = document.elementFromPoint(x, y)
    return top === el || el.contains(top)
  })
}
```

通过条件：9 点全部为 `true`。任一 `false` 即遮挡事故，必须记录「返回元素的选择器 + 坐标」。
