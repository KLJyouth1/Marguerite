# 桌宠状态视频动态头像与三端动效升级设计（2026-12-15）

> 配套审计：[`audit/pet-motion-research-2026-12-15.md`](../../audit/pet-motion-research-2026-12-15.md)（现状证据、缺口 G1–G12、许可证表）。
> 用户要求原文：「状态视频直接替换宠物、按状态循环播放、无任何暂停/切换按键、系统按状态自动渐渐切换（看起来就是动态头像）」，并借鉴 TikTok 灵感报告（2026-12-14，280 行）里的「洗牌网格 FLIP」「弧形轨道」「灵动岛式状态岛」「Mallow 吊牌」等机制，改进桌面端 / APP / 官网的视觉与动效。
> 范围与写入纪律：本文只给规格与切片，**不直接改** `webui/src/**`、`website/**`、`server/**`、`core/**`、`mobile/**`、`scripts/**`。下文“文件落点”是实现会话的落点建议，不是本次已改。
> 设计原则：
> 1. **真实事件驱动**：状态只能来自真实 agent / app 事件与真实本地时钟 / 真实点击；不发明状态、不用随机定时器、不为无生产者的状态编造触发（沿用 `DollCompanion.vue:261-277` 与 `useMallowPet.ts:414-430`）。
> 2. **零控件只属于动态头像**：桌宠 / APP 动态头像不出现播放、暂停、切段、切态按键；官网背景视频按 WCAG 2.2.2 必须保留暂停按钮（`website/index.html:110-112,148-158`），**不套用零控件**。
> 3. **单一真源**：交叉淡化时长、状态→片名映射、动效时长/缓动、prefers-reduced-motion 判定各只有一个真源；跨端要同值或明确登记。
> 4. **降级如实**：视频放不出来回落既有 SVG / poster，不谎称在播；reduced-motion 停播且不丢状态。
> 5. **受保护资产只增不改**：官网开屏 `splash.mp4`、hero 四段视频、开发故事、页脚雏菊（报告 `183`；`docs/design/website-authority.md:11,22`）不得移除/替换；桌面端 v3 素材 `webui/public/assets/mallow/states-v3/`（44 段 mp4，只读）不删不改。

---

## 0. 现状一句话

- 桌面端桌宠已用 v3 状态视频（`MallowPetWindow.vue:57-64` 传 `video`；`DollCompanion.vue:175-206` 双槽、无 controls；`mallowVideo.ts:81` 400ms 单一真源；`:471-487` reduce 停播；`:459-463` 失败回落 SVG），真实事件也已通过 `MallowPetView.vue:38-40` 接入；**缺口在**：换源不等新片就绪（`:509` 先翻槽，`:514` 后 load）、旧槽不暂停、DND/隐藏不停播、失败粘性、5 态无真实源、7 片未接线、视频态看不到养成装扮、跨端 400/500/700 漂移。
- APP 是**独立展示位**而非替换页头（`MallowScreen.kt:94,128-130`），固定 5.2s 轮播（`MallowDynamicStage.kt:292-307`），700ms 淡入（`:104`，`Theme.kt:185`），仅 5 支 W 版片（`:84-90`），APK 5 段 <6MB 硬约束（`MallowDynamicStageTest.kt:108-130`）。
- 官网 hero 已有成熟双 video“就绪后再切”实现（`main.js:868-940`），四类 TikTok 机制基本为零，景深视差有 CSS 无 HTML 挂载（`motion2.css:70-72`；`data-m2-depth` 0 处）。
- 聊天 turn 卡片以 enter/leave 与微交互为主，无 FLIP move（`ChatArtifactList.vue:699-728`）；无状态岛 / 弧形 / 吊牌实现。

---

## 1. 状态视频「动态头像」行为规范

### 1.1 角色与范围

- **主形象**：`MallowPetWindow`（桌面桌宠）与 APP 的 Mallow 动态头像（建议替换 `MallowScreen.kt:94` 的页头 `MallowAvatar`，见 P1-3）。
- **调用方式**：`DollCompanion` 的 `video` 属性仍由调用方显式声明且默认 `false`（`DollCompanion.vue:411-418`），避免其余 5 个调用点（BrowserControlPanel / DeviceControlBar / PhoneControlPanel / CompanionPanel / ChatView）行为突变；桌宠窗口已显式传 `video`（`MallowPetWindow.vue:63`）。
- **媒体约束**：`<video muted loop playsinline preload="metadata"`，**不得带 `controls`**；`aria-hidden="true"`；`pointer-events: none`；容器圆角 `var(--radius-md)` + `overflow: hidden`（沿用 `DollCompanion.vue:721-728`）；尺寸由 `size` 决定（桌宠 120）。
- **禁止项**：不新增状态、不新增片名、不新增触发源、不新增 RPC、不出现任何播放/暂停/进度/音量/全屏/上一段/下一段按钮，不出现任何手动切态按键/菜单项（`.trae/specs/replace-pet-with-state-video-2026-12-14/spec.md:74-88`）。现有条件菜单 `clear-error`（`MallowPetWindow.vue:94-102`）是“知道了”式清除错误展示（`useMallowPet.ts:432-440`），保留但需在测试注释中写明它不改变播放状态、不提供任意切态。

### 1.2 状态机（桌宠侧）

真源：`useMallowPet.ts`（状态值 `DollState` 15 态见 `DollCompanion.vue:231-246`；事件→状态表 `useMallowPet.ts:124-132`；短暂态与 dwell `:349-405`；DND `:451-460`）。

```text
            真实 agent / 网关事件（MallowPetView → useMallowPetAgentFeed → agentEvent）
                         │
                         ▼
   idle ◄── dwell 到期 ── done(4s) / celebrating(3s)
    ▲  │                    ▲
    │  ├─ agent-thinking ─► thinking
    │  ├─ agent-working  ─► working
    │  ├─ agent-error    ─► error（粘性；菜单 clear-error 或新真实事件离开）
    │  ├─ agent-done     ─► done（4s 后回 idle）
    │  ├─ agent-celebrated► celebrating（3s 后回 idle）
    │  ├─ agent-listening► listening（仅当有真实事件生产者；当前 feed 未映射）
    │  └─ agent-idle     ─► idle
    ├─ 真实点击（摸摸头）─► petted（1.5s 后回进入前状态；DND 时忽略）
    ├─ 真实本地时钟 6–10 点且当前 idle 打开窗口 ─► greeting（2s 后回 idle）
    └─ 真实本地时钟 23–5 点且当前 idle 打开窗口 ─► dozing（粘性，直到下一个真实事件）
```

- **无生产者状态**：`looking / puzzled / proud / shy / attentive` 保持 `reachable: false`（`DollCompanion.vue:269-276`），**不得**用定时器/随机数/打开次数触发；`farewell / leisure / look-up-info / reading / research / waiting / warm-up` 7 片不接线（`mallowVideo.ts:13-14`）。
- **真实事件补全**：`listening` 若接入须先在 `RpcEventMap` 有真实事件并在 `useMallowPetAgentFeed.ts` 明确映射；`celebrating` 同理（当前 `agent-celebrated` 无 feed 生产者）。未接前保持不可达。
- **隐藏/DND/可见性**：DND 时状态回 idle（`useMallowPet.ts:451-460`），视频必须同步 `pause()`；页面不可见（`document.visibilityState !== 'visible'`）时暂停，恢复可见时 `restorePet()` + 重新 `play()`（若非 reduce）；**不改状态**。DND 语义应覆盖“视频静止”，不只是 CSS 动画（现状 `MallowPetWindow.vue:506-511` 只杀 CSS）。
- **快速连变**：状态在交叉淡化窗口内再次变化时，取消未完成的切换，保留当前可见槽继续播放，直到新片就绪再切换；不排队、不闪烁。

### 1.3 交叉淡化时长单一真源（跨端）

- **唯一真源**：`webui/src/components/marguerite/mallowVideo.ts:81` 的 `MALLOW_VIDEO_CROSSFADE_MS`。建议值维持 **400ms**（与桌面现有测试 `DollCompanion.video.test.ts:125-134`、真机读数 400ms 一致；报告/官网文档里的 500ms 与 APP 700ms 属漂移）。
- **桌面实现**：`DollCompanion.vue:569-570` 注入 `--doll-video-crossfade`，CSS `:737` 只读变量；**不得**再出现第二个数字。当前 `DollCompanion.video.test.ts:125-134` 已钉。
- **跨端登记**：在 `brand/spec/motion-tokens.json` 新增一条 `stage.crossfade`（例如 `--motion-stage-crossfade: 400ms`）或在注册表 `groups` 中登记，并让 website / mobile 引用同一值；移动端 `MallowStageSpec.FADE_MS`（`MallowDynamicStage.kt:104`）改为读新令牌，不再借用 `MotionHop=700`（`Theme.kt:185`）；官网 `bca/mallow-states/integration.html:39` 与 `docs/design/2026-12-11-three-mode-shells.md:95` 的 500ms 改为 400ms。**注意**：`check-webui-motion.mjs` 只扫 webui/src，website/mobile 需各自守卫或扩展；改注册表前先确认门禁边界（`motion-tokens.json` 的 `boundary.notCovered` 当前不含 website/mobile）。
- **APP 停留时长**：`DWELL_MS`（`MallowDynamicStage.kt:101`）只用于“同一状态的轮播节拍”；若按 §1.6 改成“状态变化触发切换”，停留改为“新状态最短显示 4s，防止抖动”，不再是固定循环节拍；数值从既有 `MotionDrift` 或新登记令牌取，不写裸数（`Theme.kt` 注释要求）。

### 1.4 双槽切换协议（桌面）

目标：不闪黑、不重排、旧槽不空转、失败不粘性。

```text
当前：visible = slot A (opacity 1, playing)，slot B (opacity 0, 无 src 或已暂停)
状态变化 S0 → S1：
  1. 计算 srcNext = mallowVideoUrl(S1, gender)；null → 不渲染 video，回落 SVG（保留 SVG 兜底路径）。
  2. 若 srcNext === 当前可见槽 src → 什么都不做（不重新加载、不交叉）。
  3. 在不可见槽 B：设置 src=srcNext，load()；不要改 A 的 src。
  4. 等 B 就绪：优先 `loadeddata`（首帧可解码）或 `canplay`；超时（建议 1500ms，取自既有令牌或登记）则：
       - 保留 A 继续显示（不翻槽、不闪黑）；B 继续在后台加载；若最终 error 则仅记录该片失败，不整体回退。
  5. 就绪且仍未过期（状态仍为 S1）→ 调用 B.play()（非 reduce），成功后翻 activeSlot = B。
  6. CSS 交叉淡化：B opacity 0→1，A opacity 1→0，时长 400ms（`--doll-video-crossfade`）。
  7. 过渡结束（transitionend 或 400ms 定时器）→ A.pause()，A.removeAttribute('src')（释放解码），A.load()；A 的 src 置空。
  8. 若期间状态又变 → 丢弃本次待切换，回到步骤 1 用最新状态重算；若 B 已翻为可见而新目标又变，B 作为当前可见槽保留，下一槽用 A。
```

- **首帧**：初始加载必须等首帧就绪再显示 video（或在 poster 之上淡入），避免挂载瞬间空盒；桌宠 120px 尺寸可在 `poster` 缺失时用首帧就绪门兜底。
- **preload 策略**：可见槽 `preload="auto"`；不可见槽/预取只 `preload="metadata"` 或 `none`，仅在需要切换时设 src 并 load（当前两槽都 `preload="auto"`，`DollCompanion.vue:188,201`）。**不预取全部 44 段**（35.5 MB）。
- **内存上限**：同一时刻最多 2 个 `<video>` 持有 src/解码（当前设计双槽已满足）；切换完成必须清旧槽 src；组件卸载/隐藏/离屏时 pause + 清空；若未来在列表中出现多个动态头像，需全局最多同时播放 1 个（小尺寸调用点默认不开视频）。
- **错误处理**：`@error` 绑定到具体槽；只把“当前可见槽的当前 src”加载失败视为该片不可用；记录失败片集合，若当前状态片失败则回退 SVG（仅该状态），下一次状态变化仍可尝试新片；不设永久 `videoFailed`（替代 `DollCompanion.vue:460` 的粘性）。
- **播放被拒**：`play()` 拒绝只回退当前状态的视频显示，不整体粘性；reduced-motion 下不 play（见 §1.5）。
- **测试守卫（建议新增/调整，由实现会话落）**：
  - 换源时可见槽 src 不变（已有，`DollCompanion.video.test.ts:104-124`）；
  - 新槽未触发 `loadeddata/canplay` 前 `activeSlot` 不翻转；触发后才翻；
  - 切换完成后旧槽 `paused === true` 且 src 为空；
  - 隐藏/DND 时 `video.pause()` 被调用；恢复时 `play()`；
  - 隐藏槽 error 不影响可见槽；当前槽 error 回退 SVG，换状态后可恢复；
  - `preload` 不出现两个 `auto`（或按新策略断言）；
  - 400ms 单一真源（已有）。
- **真机取证**：沿用 tasks 5.2 的 CDP 方法，读 `controls:false`、`currentSrc`、`paused`、`readyState`、`transitionDuration` 与切换中间帧截图。

### 1.5 reduced-motion 回退

- **判定单一真源**：桌面 `DollCompanion.vue:425-449` 已合并 OS `prefers-reduced-motion` 与 `useMotionPreference`（`html[data-motion='reduced']`）；APP 用 `rememberReduceMotion()`（`Theme.kt:258-263`，系统动画缩放 0 或应用内开关，只能再减少不能恢复）；官网用 `matchMedia('(prefers-reduced-motion: reduce)')`（`motion.js:7-8`、`motion2.js:12-13`）。
- **桌面 reduce 行为**：
  - 不 `autoplay`、不调用 `play()`、显式 `pause()`（已有 `DollCompanion.vue:471-479`）；
  - 仍按真实状态切换片源（状态形象不退回“无状态”）；切换用**瞬切**（`transition: none`，`DollCompanion.vue:745-747`），不交叉淡化；
  - 静态呈现：优先使用**独立 poster 资产**（每个状态的 `-w/-m.jpg` 首帧），避免依赖 video 首帧解码；当前 assets 只有 mp4（`webui/public/assets/mallow/states-v3/` 无 jpg），且 website 已有 3 张 jpg 但非全量。**建议 P0 为 15 态 × w/m 生成 30 张首帧 jpg（1080→240px 即可，体积可控）**，或至少用 `<video preload="metadata">` 首帧 + 占位底色兜底；最终方案需与用户确认（原 spec 待拍板 3 选了“首帧，不引入 poster 资产”，本设计建议升级为 poster，理由：reduce 慢加载时首帧不可靠）。若不新增资产，则在 video `loadeddata` 前显示 SVG 兜底（不显示空盒）。
  - 恢复为 full 时：`play()` 当前片；若失败按 §1.4 错误处理。
- **APP reduce 行为**：`MallowDynamicStage.kt:164-175` 已做 0 视频层 + poster 静态图；保持；页面进入后台/不可见时应释放/暂停 MediaPlayer（当前未找到生命周期处理，需补）。
- **官网**：hero video 在 reduce 下 `display:none` 且用 poster（`styles.css:1462,1471`）；新增的弧形/FLIP/吊牌/视差全部在 `prefers-reduced-motion: reduce` 下退化为静态布局（无位移/缩放/循环），数据仍完整可读（参考 `motion2.js:150-155` 撤变量）。

### 1.6 APP 动态舞台修正（目标）

- **替换页头**：`MallowScreen.kt:94` 的 `MallowAvatar(84.dp, …)` 改为 `MallowDynamicStage(signal = rememberMallowStageSignal(model))`（或在其上叠加动态舞台），把 `MallowAvatar` 保留给列表/解锁预览/降级静态（`MallowDynamicStage.kt:47-48` 既有分工）。若因体积约束无法替换，则明确保留“独立展示位”口径，不宣称替换。
- **状态变化驱动切换**：去掉 `MallowDynamicStage.kt:292-307` 的固定 `while(true)` 轮播；改为 `LaunchedEffect(targetClip, ready)`：当 `targetClip` 变化且视频就绪时切到目标片，同一状态保持循环播放；设最短显示 4s（避免状态抖动频繁切换），且新状态优先级高于最短显示（真实状态变化立即让位）。状态不变不重复交叉。
- **时长**：`FADE_MS` 改读统一 400ms 令牌（§1.3）；`DWELL_MS` 只作最短显示/抖动保护，取既有 `MotionDrift`（5200）或新登记令牌，不裸数。
- **体积**：保持 5 支 W 版片（`MallowDynamicStage.kt:84-90`）与 `res/raw/*.mp4 < 6,000,000 B` 测试约束（`MallowDynamicStageTest.kt:108-130`）；若扩到更多状态，需先做小分辨率/低码率转码或按需下载（需用户拍板，新增资产）。
- **生命周期**：`LifecycleEventObserver` / `LocalLifecycleOwner` 在 `ON_PAUSE` 暂停/释放 MediaPlayer，`ON_RESUME` 恢复；或沿用 `MallowDynamicStage` 的 `DisposableEffect` 释放（已有 `:428-434`）。
- **零控件**：保持测试 `stageCarriesNoPlaybackControls` / `stageSourceDeclaresNoControls…`（`MallowDynamicStageTest.kt`）。

### 1.7 零控件与可访问性

- 桌面：`<video>` 无 `controls`（已有 `DollCompanion.vue:180-205`）；娃娃容器 `role="img"` + `aria-label`（`DollCompanion.vue:11-12,606-625`）；桌宠外层 `role="button"` 的拖拽区用于真实点击摸头/开聊天（`MallowPetWindow.vue:46-56`），不是播放控件；菜单只有 open-chat / dnd / clear-error（条件）/ hide（`:87-106`）。
- APP：舞台无 clickable/Button/Text（测试 `MallowDynamicStageTest.kt` 的 `stageCarriesNoPlaybackControls`）；`MallowAvatar` 等装饰 `contentDescription = null`。
- 官网：**不套用零控件**；hero 暂停按钮与计数必须保留（`website/index.html:148-158`），任何新动效不得阻止键盘焦点/触屏滚动（`website-authority.md:61` 禁拦截 touch/wheel、`NATIVE_SCROLL`）。

### 1.8 无闪烁验收清单

1. 首次显示：首帧就绪后才显示 video，无空盒/黑框（或 poster 先显）。
2. 切换：新片 `loadeddata/canplay` 后才翻 opacity；中间帧截图新旧槽 opacity 之和 ≈ 1（当前 400ms 交叉已有真机证据，但就绪门未做）。
3. 旧槽：切换完成 `paused && !src`。
4. 连续状态变化：不排队、不闪回旧状态；最新状态最终可见。
5. 隐藏/DND：video.paused === true；恢复后恢复播放（非 reduce）。
6. reduce：无 autoplay/play、无过渡；仍显示当前状态的静态帧（poster 或 SVG 兜底）。
7. 失败：仅当前片失败回退 SVG；下一次状态变化可再试；不永久粘性。
8. 不重排：容器尺寸恒定（`doll-video-stack` 与 SVG 同尺寸 `DollCompanion.vue:175-179`）。

---

## 2. Mallow 养成与情绪反馈（真实事件驱动）

### 2.1 现状

- 养成真源：`useMallowGrowth.ts`（键 `marguerite.mallow.growth.v1`，`:15`；只记次数/天数，不记内容，`:3`）；`recordPat/recordTaskDone/recordVisit`（`:300-330`）；阶段 seed/sprout/bloom（`:42-56`）；四件装扮。
- 桌宠接线：mount 时 `recordVisit()`；真实 click `recordPat()`；真实 done 时 `recordTaskDone()`（`MallowPetWindow.vue:213-216,225-236,262`）。
- 情绪表达：petted/greeting/dozing/done/celebrating/error 全部由真实事件或真实本地时钟触发（`useMallowPet.ts:349-430`）。
- 缺口：视频接管后 `outfit` 不显示（`DollCompanion.vue:717-719`；视频无 outfit/mode 变体）；解锁无瞬间反馈；APP 侧有独立 `MallowGrowth`（`MallowScreen.kt:80-85,111-126`）但动态舞台不读装扮。

### 2.2 目标

1. **不发明情绪**：所有状态/情绪只来自真实事件（agent 事件、真实点击、真实本地时钟、真实任务完成）；无生产者不显示、不轮询、不随机（沿用 `DollCompanion.vue:261-277`）。
2. **养成反馈可见**：
   - 桌宠：`MallowGrowthBadge` 常驻（已有 `MallowPetWindow.vue:83-85`）；当 `recordPat/recordTaskDone/recordVisit` 使 `stage` 升级或解锁新装扮时，触发一次**真实事件驱动**的轻量反馈（例如徽章一次 120ms 放大/光晕，或 `celebrating` 只在任务完成时已有；不新增状态）。视频态无法显示 outfit，则用徽章/阶段文案表达，**不假装视频显示装扮**；若用户要求装扮可见，需另立项目（视频变体素材成本高）。
   - APP：`MallowDynamicStage` 与 `MallowGrowth` 同屏（`MallowScreen.kt:111-130`），解锁反馈由现有 `MallowGrowthCard` 承担；动态舞台不重复造情绪。
3. **里程碑文案诚实**：阶段/解锁文案沿用 `MALLOW_GROWTH_STAGE_LABELS`（`useMallowGrowth.ts:58-62`）与既有阈值，不写未验证数字。
4. **事件覆盖补全（仅真实源）**：
   - `listening`：需要网关/会话侧真实“用户正在说话/输入”事件（RpcEventMap 真实存在）才接入 `useMallowPetAgentFeed.ts`；否则保持不可达。
   - `celebrating`：需要真实里程碑事件（如 `agent-celebrated` 的网关事件）；未接入前不伪造。
   - 接入前先在 `useMallowPetAgentFeed.test.ts` 加“只订阅真实事件名、未知忽略”的用例，再改映射。
5. **DND 与养成**：DND 时事件丢弃、不记录（`useMallowPet.ts:418-420`；`pat()` 返回 false，`:370-374`）；视频 pause；恢复后不补发。

### 2.3 验收

- 单测：真实 done → `recordTaskDone` 恰一次（回合去重 `useMallowPetAgentFeed.ts:87-96`）；DND 时不记录；点击拖动不误记（`MallowPetWindow.vue:255-259`）；reduce 下仍记录（记录与动效无关）。
- 真机：桌宠打开记录一次访问；任务完成时娃娃切 done 片并徽章不变/按设计变化；解锁阶段时徽章/文案反映真实数据；不出现随机情绪。

---

## 3. 三端可复用动效机制词典（含许可证）

> 来源：TikTok 灵感报告（2026-12-14）§1、§2、§4、§5。每条含：机制名 / 公式与数据流 / 适用信息结构 / 三端落点 / 成本档 / 许可证结论。成本档沿用报告：S=半天内，M=1–3 天，L=一周级（含验收）。

### 3.1 弧形轨道（Arc Track）

- **机制**：定义弧线 path，`path.getPointAtLength(t·L)` 取坐标，或 CSS `offset-path: path(...)` + `offset-distance` 定位；悬停项 scale(1.15) 抬升 z-index，其余 `opacity/brightness` 变暗；轨道用虚线/渐变描边；卡片层 HTML 绝对定位叠加真实图文。每帧只写 transform/opacity，不触发布局（报告 `27-29`）。
- **公式**：位置 = 路径点（弧长参数化）；状态 = `{activeIndex, hoverIndex}`；非活动项 `opacity 0.55–0.7`，活动项 `scale 1.12–1.18`；指针 `pointerenter` 更新 `activeIndex`（移动端用滑动位置/居中索引）。
- **适用**：主次聚焦（官网三模式主推位、桌面工具选择器扇形、APP 横滑聚焦）。
- **落点建议**：官网首页新增“三模式”展示区（**不触碰**现有 hero/splash/四视频/页脚）；桌面 `ModesView.vue` 顶部模式切换器旁（不替换现有布局）；APP `Modes.kt` 的页面切换（当前是 fadeIn+slideIn，`Modes.kt:121`）。
- **成本**：官网 M；桌面 M；APP M。
- **许可证**：公式通用可自研；Codrops demo 默认 MIT（保留声明，素材除外；报告 `25,30`）；Motion 核心 MIT（报告 `30,137`）。**建议自研 CSS/SVG，不引入依赖。**

### 3.2 洗牌网格 FLIP（Shuffle Grid）

- **机制**：点击“换一批”立即重排数组位置；用 FLIP：First 记录每项位置 → Last 重排后测新位置 → Invert 用 transform 送回原位 → Play 移除 transform 加 transition；React 用 Motion `layout`；原生用 GSAP Flip 或自研 `getBoundingClientRect` 几十行（报告 `32-35`）。
- **公式**：`dx = first.left - last.left`，`dy = first.top - last.top`；`transform: translate(dx,dy)` → 下一帧 `transform: none` + `transition: transform var(--dur-enter) var(--ease-out)`；时长/缓动用既有令牌（webui `--dur-enter 280ms` / `--ease-out`，`foundation.css:196,253`；APP `MotionEnter=300`，`Theme.kt:181`）；只动 transform/opacity。
- **适用**：同级重排（技能/MCP/模板目录“换一批”、BCA 实验卡、APP 推荐卡）。
- **落点建议**：桌面 `SkillsView.vue` / `McpCatalog.vue` 列表（当前无“换一批”，需真实数据可重排；无数据不造）；APP `MallowScreen.kt` 动态/日记列表或推荐卡；官网 `bca.html` 的 project 列表（当前无洗牌，需真实多卡）。
- **成本**：S–M（通用 hook 一次，三端复用）。
- **许可证**：自研零风险；Motion MIT 可用；GSAP Flip 2025 起免费含商用但专有（非 MIT），**不引入依赖**（报告 `35,136`）。

### 3.3 灵动岛式状态岛（Status Island）

- **机制**：常驻小岛显示当前任务/步骤计数/状态色；点击展开过程留痕时间线；形态借鉴灵动岛，**不仿冒系统组件、不用苹果商标素材**（报告 `104,152`）。四色状态语言沿用 v6（`docs/design/2026-12-11-three-mode-shells.md` 的模式识别层 `--mode-accent`）。
- **公式**：状态 = `{runningCount, currentTaskLabel, stepIndex/stepTotal, connection}`；展开/收起用高度/宽度过渡（只动 transform/opacity 或 grid-template-rows，避免触发布局抖动）；计数变化用数字滚动（`motion2.js` 已有数字滚动实现可参考，报告 `123`）；reduced-motion 下直接显隐、不滚动。
- **适用**：过程留痕产品化（桌面常驻小岛、APP 内任务悬浮岛）。
- **落点建议**：
  - 桌面：复用既有 `task-overlay`（120×120 透明窗口，`gui/src-tauri/src/lib.rs:861-867`；`TaskOverlayView.vue:53-75`）或新建 `webui/src/components/shell/StatusIsland.vue` 挂在 `TopbarStatusBand.vue` 旁；**不新建 Tauri 窗口 label 优先复用**（`lib.rs:1021-1031` 注释说明复用理由）；展开内容只用真实任务/审批/连接数据（`TopbarStatusBand.vue` 已有 `runningCount`/`approvalCount`/`connection`）。
  - APP：`MallowScreen.kt` 或 `TodayDashboard.kt` 顶部；状态色用既有 `Mq`（`Theme.kt`）；点击展开时间线用真实 `model.tasks` / `model.rpc` 数据（`MallowScreen.kt:151-157` 已有动态列表，不造数据）。
- **成本**：桌面 M–L（若新建组件+窗口）；APP M–L；官网不需要（无任务上下文）。
- **许可证**：形态思路可借，Nusa 本体不抄、苹果品牌素材不用（报告 `104,152`）；自研零许可证风险。

### 3.4 Mallow 吊牌（Lanyard）

- **机制**：挂绳吊牌摆动，点击翻面（二维码/口号）；自研轻量版：单摆/弹簧阻尼积分 `ω += (-k·sinθ - c·ω)·dt` + SVG 贝塞尔挂绳，零 WebGL 零物理引擎；翻面用 CSS 3D transform（报告 `116`）。
- **公式**：`θ'' = -k·sinθ - c·θ'`，每帧 `dt` 积分（rAF，`dt` 钳制）；指针拖拽改变 `θ` 初始角/角速度；松手惯性衰减；静止阈值后停 rAF；`prefers-reduced-motion` 不启动（静态吊牌）；触屏点击翻面。
- **适用**：身份物件（官网下载区/开发故事、桌面桌宠挂件、APP 个人页）。
- **落点建议**：官网 `download.html` 或 `index.html` 下载区（不碰受保护视频）；桌面桌宠窗口角落/菜单（与状态联动只接真实事件，不接“思考/工作/完成”之外的伪状态）；APP 个人页（P2）。
- **成本**：M（自研 2.5D）。
- **许可证**：**不搬 React Bits Lanyard 源码**（MIT + Commons Clause：可商用进产品但不得出售/再许可/再分发组件本身；公开仓原样包含源码边界未核实，报告 `113,133`）；Vercel Ship 工牌只借思路（报告 `115,135`）。自研零风险。**若未来采用 React Bits，必须保留版权与许可声明、不单独宣传/分发组件、先做许可证评审。**

### 3.5 深度视差（Depth Parallax）

- **机制**：单张静帧 + 深度图，鼠标移动以 `±8°` 克制幅度做分层位移（报告 `94,97`）；原画质感零损失，不动视频文件；离线预计算深度图，运行时零推理。
- **公式**：归一化指针 `(nx, ny)` → 每层 `translate3d(nx * depth_i * amp, ny * depth_i * amp, 0)`；只写 CSS 变量（参考 `motion2.js:66-79` 的 `--px/--py` 与 `motion2.css:70-72` 的 `.m2-depth`/`.m2-depth--far`）；rAF 节流；reduced-motion 不写变量。
- **适用**：品牌画面增强（官网小屋/雏菊静帧），不做门面。
- **落点建议**：官网 `index.html` 的某个静帧区（**不替换** hero 视频）；先补 `data-m2-depth` 挂载点或新建组件；深度图用 **Depth Anything V2 Small（Apache 2.0）** 离线生成并随站发布；Base/Large（CC-BY-NC）禁用（报告 `97,141`）。桌面编程模式深色氛围可选（P2，默认关）。
- **成本**：M（1–2 天）。
- **许可证**：DA V2 Small Apache 2.0 可商用（保留声明）；MiDaS MIT 但停更；不用 Base/Large；原视频文件不动（报告 `97,141`）。

### 3.6 其他可复用小机制（报告 §2.2）

| 机制 | 实现要点 | 许可证 | 落点/成本 |
|---|---|---|---|
| 标签指示条滑动 | 测 `offsetLeft/Width` 后 transform 过渡，或 Motion `layoutId`；role=tablist + 键盘导航 | 自研 / Motion MIT | 桌面/官网 BCA 标签（S） |
| 打字机副标题 | 纯 CSS `steps(n)` + `ch` + 光标；多句自研 JS；reduced-motion 显示全文 | **typed.js GPL-3.0 禁用**（报告 `124,139`） | 官网 hero 副标（S） |
| 数字滚动 | 进入视口从 0 缓动到终值；无 JS 显示终值；只放可核实数字 | 自研；参考 `motion2.js:42` | 官网/APP（S） |
| 面具揭示（换装揭示） | 两层同图 + `clip-path: circle(var(--r) at var(--mx) var(--my))`；rAF lerp；触屏点击；reduced-motion | 自研 CSS；Codrops MIT | 官网 Mallow 形象区（S–M），内容换自有 Mallow（报告 `122,148`） |
| 百分比真实进度 | 只对应可数工作量；真实就绪即结束；硬超时；不做假进度 | 自研；诚实原则 | 桌面/APP（S，P2） |
| 星空底 CSS | box-shadow 星野，1–2px + 长串偏移；只动 opacity/transform | 自研 | 官网 BCA/实验页（S，P2） |

---

## 4. 可验收切片（P0 / P1 / P2）

> 每项含：文件落点、验收判据、成本、许可证结论、依赖/风险。**P0 为“用户原话的直接要求 + 现有缺陷修复”**；P1 为三端机制落地；P2 为增强。所有实现由其他会话按各自写入范围执行，本设计只给判据。

### P0（先做，直接满足“动态头像”与一致性）

#### P0-1 桌宠视频就绪门 + 旧槽暂停 + 生命周期（桌面）

- **文件落点**：`webui/src/components/marguerite/DollCompanion.vue`（`:175-206` 模板、`:451-535` 脚本、`:712-747` CSS）；测试 `DollCompanion.video.test.ts`；`MallowPetWindow.vue`（DND 时传 paused / 或由 DollCompanion 读 `document.visibilityState` 与 prop）。
- **改动要点**：按 §1.4 重写 `applyVideoSrc`（就绪门、超时保留旧帧、旧槽 pause+清 src、错误按槽/按片）；`preload` 改为可见 auto / 不可见 metadata；增加 `paused`（DND）与 visibilitychange 监听；删除粘性 `videoFailed` 或改为按片失败。
- **验收判据**：
  1. `DollCompanion.video.test.ts` 新增用例全绿：未 `loadeddata` 不翻 activeSlot；切换后旧槽 paused 且 src 空；隐藏槽 error 不影响可见槽；当前槽 error 回退 SVG 且换状态可恢复；visibility/DND 时 pause、恢复时 play（非 reduce）。
  2. 原有 `DollCompanion.video.test.ts` 9 条与 `MallowPetWindow.test.ts` 19 条不回归（用 `npx vitest run src/components/marguerite src/views/MallowPetView.test.ts` 取退出码）。
  3. 真机 CDP：idle→petted→idle 切换中间帧无空帧；`paused` 状态符合预期；`controls:false`。
- **成本**：M（1–2 天，含测试与真机）。
- **许可证**：无新依赖；自研。
- **风险**：jsdom 对 `loadeddata`/`play()` 的桩需按现有测试风格模拟；WebView2 自动播放策略需真机复核。

#### P0-2 跨端交叉淡化单一真源 + 文档/资产口径统一

- **文件落点**：`webui/src/components/marguerite/mallowVideo.ts:81`（保持 400ms 真源）；`brand/spec/motion-tokens.json`（新增 stage 交叉淡化登记）；`docs/design/2026-12-11-three-mode-shells.md:95`（500→400）；`website/bca/mallow-states/integration.html:39`（500→400）与 `spec.html:39,51`（核对 48 段/体积口径）；`webui/public/assets/mallow/states-v3/README.md:1,21`（6 段/400ms 与实况 44 段不符）；`.trae/specs/replace-pet-with-state-video-2026-12-14/tasks.md:132`（“生产零调用点”已过期，更新为 `MallowPetView.vue:38-40` 已接线）。
- **验收判据**：
  1. 全仓（webui/website/mobile/docs）grep `500ms` 与 Mallow stage 相关处只剩统一 400ms（或登记的唯一值）；`brand/spec/motion-tokens.json` 登记生效且 `check-webui-motion.mjs` 通过。
  2. 资产事实表一致：状态 15（DollState）vs 已发布 22 片 vs webui 44 段 vs website 48 段，差异原因写明（webui 缺 sad/surprised 4 段）；README/官网/文档不再互相矛盾。
  3. `python scripts/check-design-authority.py`、`npm run check:architecture` 通过（若实现会话修改 webui）。
- **成本**：S（半天）。
- **许可证**：无。
- **风险**：`motion-tokens.json` 注册表有门禁对账，新增条目需按现有格式并跑守卫；website/mobile 不在 webui 守卫范围，需各自文档/测试同步。

#### P0-3 APP 动态舞台改为状态驱动 + 页头替换决策落地

- **文件落点**：`mobile/android/src/main/java/app/marguerite/phone/ui/MallowDynamicStage.kt:292-307`（去掉固定 while 轮播，改 `LaunchedEffect(targetClip)`）；`:84-108`（FADE 读统一令牌，DWELL 改最短显示）；`MallowScreen.kt:94,128-130`（页头替换或明确保留展示位口径）；测试 `MallowDynamicStageTest.kt`。
- **验收判据**：
  1. 状态不变时不再每 5.2s 重复交叉（测试可用 `writesWhileAdvancing` 或动画写入计数对比）；状态变化时 ≤1 个 dwell 内完成切换（新片就绪后立即淡入，最短显示 4s 防止抖动）。
  2. FADE 值与桌面 400ms 一致（若采用统一令牌）；`res/raw` 仍 5 段且 <6,000,000 B（`MallowDynamicStageTest.kt:108-130` 不回归）。
  3. 页头：若替换，`MallowScreen.kt:94` 改为 `MallowDynamicStage` 且 `MallowAvatar` 仍用于列表/预览；若保留展示位，更新文案明确“未替换页头”。
  4. `check-mobile-unit-tests` 与 `check-mobile-artifact` 通过（由移动端会话跑）。
- **成本**：M（1–2 天）。
- **许可证**：无新依赖（只用框架 TextureView + MediaPlayer）。
- **风险**：Compose 测试对 `LaunchedEffect` 时钟的依赖需按现有 `compose.mainClock` 模式写；后台暂停需 Lifecycle 依赖（若未引入需确认）。

#### P0-4 reduced-motion 静态帧可靠化（poster 或 SVG 兜底）

- **文件落点**：`DollCompanion.vue:180-205`（reduce 时 `poster` 或首帧就绪前不显示 video）；`webui/public/assets/mallow/states-v3/` 新增首帧 jpg（若拍板新增资产；只增不改，不删 mp4）；或降级方案：`loadeddata` 前保留 SVG。
- **验收判据**：
  1. reduce + 慢网/无缓存时，桌宠不出现空盒/黑框（截图或 DOM 断言 video 未就绪时不显示）。
  2. reduce 下状态变化仍切换静态帧（poster 对应状态或 SVG 表情）；不 autoplay/不 play。
  3. 若新增 poster：每状态 × w/m 均有文件，体积增量可控（建议 240px jpg，单张 <30 KB，总 <1 MB），并在资产清单/README 登记。
- **成本**：S（无 poster 用 SVG 兜底）或 M（生成 30 张 poster）。
- **许可证**：poster 来自既有 v3 素材首帧，不新增生成模型；沿用既有素材授权（需确认，本次未核实）。
- **风险**：原 spec 待拍板 3 曾选“首帧，不引入 poster”；本项需用户/主会话确认升级。

### P1（三端机制落地，可复用件）

#### P1-1 洗牌网格 FLIP 通用件（桌面 + APP + 官网）

- **文件落点**：新建 `webui/src/composables/useFlipGrid.ts`（或 `utils/flip.ts`）并接入 `SkillsView.vue` / `McpCatalog.vue` 的列表（仅在真实可重排数据上启用）；APP 在 `MallowScreen.kt` 的列表或 `TodayDashboard.kt` 卡片；官网 `bca.html` 的 project 列表（需真实多卡）；样式令牌复用 `--dur-enter`/`--ease-out`（`foundation.css:196,253`），移动用 `MotionEnter`（`Theme.kt:181`）。
- **验收判据**：
  1. 点击“换一批”/重排按钮后，元素位置重排且用 transform 过渡（无布局跳变）；FLIP 前后 First/Last 差值计算正确（单测：给定 rect 序列断言 transform 初值与清除时机）。
  2. 不引入 gsap/motion 依赖；reduced-motion 下直接重排无动画；键盘可达（按钮可聚焦、Enter 触发）。
  3. 真实数据为空时不显示按钮（不造假数据）；列表项 `key` 稳定，不丢焦点。
- **成本**：M（通用件 + 三处接入）。
- **许可证**：自研；Motion MIT 可选不引入；GSAP 专有不用。
- **风险**：Skills/Mcp 列表当前是筛选+数据加载，需确认“换一批”不改变真实筛选语义；若仅客户端随机重排，需明确是展示顺序变化而非数据变化。

#### P1-2 弧形轨道（官网三模式展示 + 桌面/APP 聚焦）

- **文件落点**：官网 `website/index.html` 新增 section（不碰 hero/splash/视频/页脚）；新 CSS 放 `website/styles.css` 或独立文件并在页面引入；桌面 `ModesView.vue` 模式切换器（现有三模式卡/切换器，`:24` 附近）或 `shells/*Shell.vue`；APP `Modes.kt:121` 的页面过渡改为弧形/横滑聚焦（P1，移动端以滑动位置代替悬停）。
- **验收判据**：
  1. 悬停/焦点一项放大（scale 1.12–1.18）且其余变暗；键盘左右可移动焦点；触屏可滑动；`prefers-reduced-motion: reduce` 下无位移/缩放（直接显示全部卡）。
  2. 只写 transform/opacity（或 `offset-distance`）；不引入 canvas/WebGL；不拦截 touch/wheel（官网 `website-authority.md:61`）。
  3. 官网 `verify.sh --website` 通过（含外观/移动/离线证据；实现后刷新证据）；不删 hero 暂停按钮。
  4. 桌面 `npm run check:architecture`（动效/颜色/圆角守卫）通过；新时长用令牌。
- **成本**：M（官网 + 桌面；APP 另 M）。
- **许可证**：自研 SVG/CSS；Codrops MIT（若参考代码保留声明）；Motion MIT 不引入。
- **风险**：官网三模式内容需真实文案（不得编造数据）；当前官网无三模式区，需要内容/产品确认文案与链接。

#### P1-3 状态岛（桌面常驻 + APP 任务悬浮岛）

- **文件落点**：桌面优先复用 `task-overlay`（`TaskOverlayView.vue`）扩展或新建 `webui/src/components/shell/StatusIsland.vue` 挂 `TopbarStatusBand.vue` 旁（只读真实 `runningCount/approvalCount/connection`，`TopbarStatusBand.vue:100-130` props）；APP `MallowScreen.kt` / `TodayDashboard.kt` 顶部状态岛（读真实 `model.tasks`、`model.rpc` 状态，`MallowDynamicStage.kt:199-224` 已有真实事实映射可参考）。
- **验收判据**：
  1. 显示当前任务/步骤计数/状态色，数据来自真实 store；未知/断连显示“—”，不伪装在线（沿用 `TopbarStatusBand.vue` 的 `MISSING_VALUE` 口径）。
  2. 点击展开/收起用 transform/opacity 或 grid 过渡；键盘可达（role=button、Enter/Space）；reduced-motion 直接显隐。
  3. 不仿冒系统组件：自有命名（需产品定名，避开苹果商标），不用苹果素材；桌面不新增 Tauri label（优先复用 task-overlay，`lib.rs:1021-1031` 说明复用原因）。
  4. 真机/单测：展开后展示真实任务列表/留痕；无数据时为空态文案，不造数据。
- **成本**：桌面 M–L；APP M–L。
- **许可证**：自研；形态思路可借（报告 `104,152`）。
- **风险**：`task-overlay` 窗口 120×120 放不下展开时间线（菜单已受窗口裁切，`TaskOverlayView.vue:13-18` 注释）；需设计“原地小岛 / 点击跳主窗口”或新建窗口并过权限/位置门禁，成本偏 L。

#### P1-4 Mallow 吊牌（自研单摆 2.5D，官网 + 桌面/APP）

- **文件落点**：新建 `website/assets/mallow/lanyard.js` 或内联模块 + `download.html` 下载区（或开发故事区，不碰受保护视频）；桌面 `MallowPetWindow.vue` 角落挂件或菜单（与真实状态联动）；APP 个人页（P2）。
- **验收判据**：
  1. 指针拖拽摆动、松手惯性衰减、静止后停止 rAF；点击翻面（CSS 3D transform）；触屏可点。
  2. `prefers-reduced-motion: reduce` 下不启动摆动（静态吊牌）；不引入 WebGL/物理引擎/第三方组件。
  3. 官网 `verify.sh --website` 通过；桌面无新依赖、无新窗口；不改变受保护视频/开屏。
  4. 若展示二维码/下载入口，链接真实可用（不造假）。
- **成本**：M（官网；桌面另 M）。
- **许可证**：自研；**不搬 React Bits Lanyard**（Commons Clause）；只借形态。
- **风险**：官网下载区涉及转化/二维码，需真实下载地址与隐私口径；桌宠挂件不能引入“可点却无响应”控件。

#### P1-5 深度视差（官网静帧增强）

- **文件落点**：`website/index.html` 某静帧区（不替换 hero 视频）；`website/motion2.js:66-79` 的 `data-m2-depth` 机制补挂载点（当前 0 处）或新组件；深度图离线用 Depth Anything V2 Small 生成并放 `website/assets/...`；`website/THIRD_PARTY_NOTICES.md` 补声明（若分发深度图/模型产物需按 Apache 2.0 要求）。
- **验收判据**：
  1. 指针移动产生克制视差（±8° 等效位移），rAF 节流；离屏/后台不写变量（`motion2.js:31,141` 已有逻辑）；reduced-motion 不写变量（`:150-155`）。
  2. 原画/视频文件零改动（git diff 不含 `website/assets/video/*` 与开屏）；移动端禁用或静态。
  3. `verify.sh --website` 通过；LCP/CLS 不退化（官网门禁有离线/外观证据要求）。
- **成本**：M（1–2 天，含深度图生成与调参）。
- **许可证**：DA V2 Small Apache 2.0；Base/Large CC-BY-NC 禁用；MiDaS MIT 停更；原视频不动。
- **风险**：需要静帧源（从品牌视频截帧 vs 另备同风格插画）需用户拍板（报告 `253`）；官网“原开屏与视频视觉保留”约束下，新增区不得抢首屏。

### P2（增强/氛围）

#### P2-1 官网标签指示条 / 打字机副标 / 换装揭示 / 数字卡 / 星空底

- **落点**：`website/bca.html` 或 `docs.html` 的标签切换（指示条 transform）；`index.html` hero 副标（自研打字机，不用 typed.js）；Mallow 形象区（clip-path 换装揭示，自有 Mallow 素材）；数字卡只放可核实数字（守卫数、模式数、状态数）；星空底用于 BCA/实验页。
- **验收**：`verify.sh --website` 通过；reduced-motion 全文/静态；无假数字；无 typed.js/GSAP 依赖。
- **成本**：S–M；**许可证**：自研；typed.js 禁用。

#### P2-2 桌面/APP 数字滚动与真实百分比进度

- **落点**：模型加载/项目打开/导出渲染的真实计数（桌面）；APP 首次加载/任务进度（已有真实阶段处）；只报真实进度，硬超时；不写假百分比。
- **验收**：进度与真实完成数一致；reduced-motion 直接显示终值；无数据时不显示进度。
- **成本**：S；**许可证**：自研。

#### P2-3 桌宠/APP 可选氛围底（星空底、CSS 版）

- **落点**：桌面编程模式深色主题可选（默认关）；APP 不加（省电）；官网 BCA 页（已有 `bca.css`，不碰首页）。
- **验收**：默认关、开启后只动 opacity/transform；reduced-motion 关；离屏暂停；不影响对比度。
- **成本**：S；**许可证**：自研。

#### P2-4 APP 个人页 Mallow 吊牌（与官网共用单摆组件思路）

- **落点**：`MallowScreen.kt` 个人页或 `Profile.kt`；翻面二维码分享（真实链接）。
- **验收**：触屏点击翻面、摆动可停；reduce 静态；APK 体积不增资源或仅增小图；`check-mobile-unit-tests` 通过。
- **成本**：M；**许可证**：自研（不搬 React Bits）。

---

## 5. 许可证红线（施工前必读）

| 红线 | 结论 | 依据 |
|---|---|---|
| typed.js | **禁用**（GPL-3.0 + 商业双授权，闭源勿搬）；打字机自研 | 报告 `124,139` |
| React Bits Lanyard | **不搬源码**（MIT + Commons Clause：可商用进产品、保留声明，但不得出售/再许可/再分发组件本身；公开仓原样包含源码边界未核实）；吊牌自研单摆 2.5D | 报告 `113,133` |
| Aceternity UI | 非 MIT；不引入；其“可商用进终端产品、禁再分发/模板出售”口径也不满足开源仓库分发 | 报告 `114,134` |
| GSAP（含 Flip/Draggable/Inertia） | 免费商用但专有 Standard "No Charge"，非 MIT；禁做与 Webflow 竞争的无代码动画工具；**本项目不引入**，FLIP 自研 | 报告 `35,136` |
| Motion | MIT 可用；优先自研，若引入需在依赖审计/第三方声明登记 | 报告 `30,137` |
| Codrops demo / CodePen Pen | 默认 MIT，保留版权与许可声明，素材除外；不从付费库复制 | 报告 `25,30,138` |
| Depth Anything V2 | **只用 Small（Apache 2.0）**；Base/Large CC-BY-NC 禁商用；MiDaS MIT 但停更 | 报告 `97,141` |
| Spotify embed | 默认不做；若做须自有歌单并核商用条款 | 报告 `127,140` |
| 品牌/素材 IP | 不用蜘蛛侠/漫威、Air Jordan（Nike 商标与产品摄影）、他人歌单等素材；Mallow 只用自有；不仿冒苹果灵动岛/不用苹果商标素材；不抄 Nusa 本体 | 报告 `104,146-155` |
| 既有依赖 | three.js MIT（`website/THIRD_PARTY_NOTICES.md`）；webui 无 gsap/motion/typed.js；新增依赖前过 `verify.sh --webui` 依赖审计与 `website/THIRD_PARTY_NOTICES.md` 登记 | `webui/package.json`；`website/THIRD_PARTY_NOTICES.md` |
| 既有状态视频资产 | 44 段（webui）/48 段（website）为仓库已发布素材；本次只读沿用；新增 poster/深度图等衍生资产需保留来源与许可说明 | 审计 §8 风险 2 |

---

## 6. 三端分工与依赖（给主会话的协调清单）

| 切片 | 归属会话 | 依赖 | 不可触碰 |
|---|---|---|---|
| P0-1 | webui（DollCompanion/MallowPetWindow 测试） | 无 | 其他 5 个调用点行为不变；不改 core/server |
| P0-2 | 文档 + 设计令牌（可能跨 webui/website/mobile 文档） | 与 P0-1 协调 400ms 值 | 不改受保护视频；`brand/spec/motion-tokens.json` 改动需过守卫 |
| P0-3 | mobile | 无 | 5 段 <6MB 约束；不新增依赖（除非 Lifecycle 已有） |
| P0-4 | webui + 资产（若新增 poster） | 用户拍板（原 spec 待拍板 3） | 只增不删 mp4；不改既有 v3 素材 |
| P1-1 | webui + mobile + website（共用设计，分端实现） | P0-2 令牌 | 不引入 gsap/motion；真实数据 |
| P1-2 | website + webui + mobile | 官网内容确认三模式文案 | 不碰 hero/splash/视频/页脚暂停；不拦截 touch/wheel |
| P1-3 | webui（task-overlay/StatusIsland）+ mobile | 命名需产品定（避苹果商标） | 不新增 Tauri label 优先复用；真实计数 |
| P1-4 | website + webui + mobile（P2） | 下载区/二维码真实链接 | 不搬 React Bits；不碰受保护视频 |
| P1-5 | website + 资产（DA V2 Small 离线） | 静帧源拍板；Apache 声明 | 不碰 `website/assets/video/*` 与开屏 |
| P2-* | 各自 | P0/P1 完成后 | 默认关/可关、省电、真实数据 |

- **门禁**：webui 改完跑 `cd webui && npx vitest run src/components/marguerite src/views/MallowPetView.test.ts`、`npm run check:architecture`、`npx vue-tsc --noEmit`；mobile 跑 `check-mobile-unit-tests` / `check-mobile-artifact`；website 跑 `bash scripts/verify.sh --website`；最终主会话跑 `bash scripts/verify.sh --clean --all` 取全绿证据（本设计不替代门禁，也不声称已验证）。

---

## 7. 未决问题（需用户/主会话拍板）

1. **P0-4 poster 资产**：是否新增 30 张首帧 jpg（约 <1 MB）以替代“reduce 用 video 首帧”？（原 spec 待拍板 3 选了不新增；本设计建议新增。）
2. **APP 页头是否替换**：`MallowScreen.kt:94` 的 `MallowAvatar` 换成 `MallowDynamicStage`，还是保留“独立展示位”并改口径？体积/布局/测试影响需 mobile 会话评估。
3. **状态岛命名与落点**：桌面先做还是 APP 先做？叫什么（避开苹果商标表达）？桌面是否复用 `task-overlay` 窗口（120×120 放不下展开时间线）还是新建窗口/组件？
4. **官网三模式展示文案与内容**：当前官网无三模式区（grep 0），P1-2 需要产品给真实文案/链接；受保护视频不动。
5. **深度视差静帧源**：从品牌视频截帧还是另备同风格插画（报告 `253`）；放首页视频下方还是开发故事区。
6. **Mallow 吊牌是否上官网/桌面**：优先自研 2.5D（本设计默认），React Bits 真 3D 不做（Commons Clause 边界未核实）。
7. **状态视频资产补齐**：webui 缺 sad/surprised 4 段（website 有 48 段）；是否补齐 webui 或明确只用 44 段口径。
8. **clear-error 菜单项**：保留为“知道了”式清除（本设计推荐）还是按“零切换”字面移除？需产品确认。
9. **“无任何按键”的边界**：桌宠现有菜单（open-chat / dnd / hide）不是播放/切态控件，用户原话“无任何暂停/切换按键”按字面只禁播放/切态；若要求连菜单也去掉需另议。

---

## 8. 验收总表（实现后由主会话核）

| 编号 | 验收项 | 方式 | 预期 |
|---|---|---|---|
| A1 | 桌宠视频无 controls、无播放/切态按钮 | vitest + 真机 CDP | `controls:false`，菜单无切态项 |
| A2 | 新片就绪前不翻槽；旧槽切换后暂停清 src | vitest 新用例 + 真机中间帧 | 无空帧/黑帧；`paused===true` |
| A3 | 隐藏/DND pause、恢复 play | vitest + 真机 | 生命周期正确 |
| A4 | 400ms 单一真源（webui/website/mobile/docs） | grep + 守卫 + 测试 | 一处改全端变 |
| A5 | reduced-motion 停播且静态帧可靠 | vitest + 真机/截图 | 不 autoplay；无空盒 |
| A6 | 失败如实回落 SVG、可恢复 | vitest | 当前槽 error→SVG，换状态可重试 |
| A7 | 真实事件驱动（无伪状态） | 测试/代码审查 | 5 态仍不可达；无随机定时器 |
| A8 | APP 状态变化触发切换、不固定轮播 | Gradle 测试 | 无 5.2s 重复交叉；页头口径一致 |
| A9 | FLIP 洗牌（三端） | 单测 + 真机 | 无布局跳变；reduce 静态；无 gsap/motion |
| A10 | 弧形轨道（官网/桌面/APP） | 真机截图 + 官网门禁 | 悬停聚焦/键盘/触屏；不碰受保护视频 |
| A11 | 状态岛（桌面/APP） | 单测 + 真机 | 真实计数/留痕；键盘可达；不仿冒 |
| A12 | 吊牌（官网/桌面） | 真机 + 门禁 | 单摆可停；reduce 静态；无 React Bits 源码 |
| A13 | 深度视差（官网） | 真机 + 门禁 | ±8° 克制；离屏/后台/reduce 停；原视频零改动 |
| A14 | 许可证 | 依赖树 + NOTICES | 无 typed.js/GSAP/React Bits/Aceternity/DA V2 Base/Large |
| A15 | 全量门禁 | `bash scripts/verify.sh --clean --all` | 全绿 exit 0（实现会话取证） |

---

## 9. 参考与证据

- 审计：[audit/pet-motion-research-2026-12-15.md](../../audit/pet-motion-research-2026-12-15.md)
- TikTok 灵感报告（2026-12-14）：`E:\DeepSeek\dsh-canary\dsh-home\attachments\v1\files\79\79fd7cb0a99f06abfea908231c277ad4240ce3745143720e50f483dfb439803c\tiktok-web-inspiration-2026-12-14.md`（§1 机制拆解、§2 许可证、§4 提示词工程、§5 四线映射、§7 待拍板）
- 既有规格：`.trae/specs/replace-pet-with-state-video-2026-12-14/spec.md`、`tasks.md`（任务 5.3 全量门禁仍为 `[ ]`；`tasks.md:132` 的“零调用点”已因 `MallowPetView.vue:38-40` 过期）
- 既有设计：`docs/design/2026-12-11-three-mode-shells.md:95`（500ms 漂移）；`docs/design/2026-12-05-background-desktop-and-canvas-agents.md`（UTF-8 可读，不涉及本主题，已读并排除）
- 代码证据：见审计 §10 索引。
