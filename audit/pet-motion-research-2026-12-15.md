# Mallow 状态视频与动效机制审计（2026-12-15）

> 审计对象：桌面端 Mallow 桌宠 / 状态视频、APP 动态头像展示位、官网动效、聊天 turn 卡片动效，以及 TikTok 灵感报告里的四类机制（弧形轨道、FLIP 洗牌、状态岛、Mallow 吊牌、深度视差）。
> 写入范围：本文件与 `docs/design/2026-12-15-desktop-pet-and-motion-upgrade.md`。本次**未修改** `webui/src/**`、`website/**`、`server/**`、`core/**`、`mobile/**`、`scripts/**`；`git status --short -- <两份目标文档>` 在写入前为空。
> 方法：只做静态实读，未运行 vitest / verify / 真机（其他会话正在改并跑 verify）。以下每条结论都给出 `文件:行`，可直接回读；未读到的内容不写成结论。
> 读过的材料：TikTok 灵感报告全文 280 行；`.trae/specs/replace-pet-with-state-video-2026-12-14/{spec.md,tasks.md}`；`MallowPetWindow.vue`、`DollCompanion.vue`（全 1256 行）、`mallowVideo.ts`、`MallowPetView.vue`、`useMallowPetAgentFeed.ts`、`useMallowPet.ts` 关键段、`useMallowGrowth.ts` 关键段；`MallowDynamicStage.kt`（全 435 行）、`MallowScreen.kt` 关键段、`Theme.kt` 关键段；`website/index.html`、`main.js`、`styles.css`、`motion.js`、`motion2.js`、`motion2.css` 关键段、`website/bca/mallow-states/*`；`chat/turn` 下 25 个 `.vue` 的动效声明抽样；`brand/spec/motion-tokens.json`；`docs/design/2026-12-11-three-mode-shells.md`、`docs/design/2026-12-05-background-desktop-and-canvas-agents.md`（UTF-8 可读，**不是** GBK 乱码，无需跳过；内容为后台电脑操控/无限画布 Agent，不涉及 Mallow 或动效令牌）。

---

## 0. 结论（先看）

1. **桌面桌宠的“状态视频替换 + 循环 + 零播放控件 + 双槽交叉淡化 + 单一真源常量 + reduced-motion 停播 + SVG 如实回落”已经落地**：`MallowPetWindow.vue:57-64` 显式传 `video`；`DollCompanion.vue:175-206` 两槽 `<video muted loop playsinline>` 无 `controls`；`mallowVideo.ts:81` 的 `MALLOW_VIDEO_CROSSFADE_MS = 400` 由 `DollCompanion.vue:570` 注入 `--doll-video-crossfade`，`:737` 只读该变量；`DollCompanion.vue:471-487` 在 `reducedMotion` 下 `pause()`；`DollCompanion.vue:459-463` 失败时 `activeVideoSrc` 为 null、模板 `v-if="activeVideoSrc"` 移除 video，SVG 保留。
2. **“系统按状态自动渐渐切换”在桌面端现在是半满足，不是全满足**：
   - **换源未等新片就绪**：`applyVideoSrc` 在 `nextTick` 后先 `activeSlot.value = nextSlot`（`DollCompanion.vue:509`），再 `el.load()`（`:514`）与 `play()`（`:480`）；新槽在首帧可解码之前就进入 opacity 过渡，慢盘/冷启动时交叉淡化中间可能露出空帧。
   - **旧槽从不暂停**：换源只改不可见槽的 `src`，旧槽没有 `pause()`；首次切换后两路 `<video>` 会一直播放/循环。两个 video 还都写死 `preload="auto"`（`DollCompanion.vue:188,201`）。
   - **隐藏/DND 不停播**：`MallowPetView.vue:63-66` 在 `visibilitychange` 只做 `restorePet()`；`MallowPetWindow.vue:506-511` 的勿扰只杀 CSS animation/transition，不调用 `video.pause()`。页面隐藏或勿扰时视频仍解码。
   - **失败粘性**：`videoFailed`（`DollCompanion.vue:460`）一次置 true 后本次挂载不再恢复；两个槽共用 `@error`（`:191,204`），隐藏槽的偶发错误也会让整个视频层永久回退 SVG。
   - **真实事件已接线，但只覆盖 4 类**：`MallowPetView.vue:38-40,80` 已订阅网关事件（这比 `tasks.md:132` 的“生产零调用点”新，tasks 的“已知未修”已过期）；`useMallowPetAgentFeed.ts:28-34,123-136` 只映射 `thinking / streaming / tool_calling / tool_use / running` 与 `turn_end / task_group.done / failed`，没有 `listening`、`celebrating` 的真实生产者；`DollCompanion.vue:261-277` 仍标 5 态 `reachable: false`，`mallowVideo.ts:13-14` 仍有 7 段已发布但无状态接线的片。
3. **跨端值已经漂移**：桌面实现 400ms（`mallowVideo.ts:81`），`docs/design/2026-12-11-three-mode-shells.md:95` 与官网 `website/bca/mallow-states/integration.html:39` 写 500ms，APP `MallowDynamicStage.kt:101-104` 复用 `MotionDrift=5200` / `MotionHop=700`（`Theme.kt:185,194`）。`brand/spec/motion-tokens.json` 的 `boundary.notCovered` 明确不含 website 与 mobile，当前没有跨端 stage 时长令牌。
4. **APP 的 Mallow 动态舞台不是“替换”，是“另开一个展示位”**：`MallowScreen.kt:94` 页头仍是 `MallowAvatar`，`:128-130` 另放 `MallowDynamicStage`；舞台内部 `MallowDynamicStage.kt:292-307` 是 `while(true)` 每 `DWELL_MS` 固定轮播一次（即使状态没变也会再交叉一次），状态变化最多要等一个 5.2s 周期才被看见。它只打包 5 支 W 版片（`MallowDynamicStage.kt:84-90`），测试钉死 `res/raw/*.mp4 < 6,000,000 B`（`MallowDynamicStageTest.kt:108-130`），当前 5 支合计约 4.75 MB，余量不足以直接塞入全部 44/48 支。
5. **官网已有成熟的“双 video 交叉淡化 + 就绪后再切”实现，可作为桌宠就绪门的参考**：`website/main.js:868-881` 预载下一段、`:883-940` 等 `playing`/`timeupdate` 才 `swapIn`，`website/styles.css:1410` 过渡 1100ms；首屏暂停按钮是 WCAG 2.2.2 的明确要求（`website/index.html:110-112,148-158`），**不能把“零控件”套到官网背景视频上**。官网四类 TikTok 机制目前基本为零：无 `offset-path`/弧形轨道、无 FLIP 洗牌、无状态岛、无吊牌；`motion2.css:70-72` 有 `.m2-depth` 但 HTML 里 `data-m2-depth` 出现 0 次，机制是“有样式没接线”。
6. **许可证现状无违规**：`webui/package.json` 没有 `gsap` / `motion` / `typed.js`；现有 three.js 为 MIT（`website/THIRD_PARTY_NOTICES.md`）。后续若加动效库，红线见 §8。
7. **本次不声称任何“修复完成”**：两份文档只做审计与设计，验收需由实现会话按 `scripts/verify.sh --clean --all` 及对应 vitest / Gradle / website 门禁取证。

---

## 1. 桌面端现状

### 1.1 桌宠窗口与视频接线

| 事实 | 证据 |
|---|---|
| 桌宠窗口显式开启视频，尺寸 120 | `webui/src/components/marguerite/MallowPetWindow.vue:57-64`（`:size="120" video`） |
| 桌宠窗口 168×208，Tauri label `mallow-pet` | `gui/src-tauri/src/mallow_pet.rs:46-47`；`:32` `MALLOW_PET_LABEL` |
| 桌宠窗口 URL 必须是 `/control/mallow-pet`（裸路径会 308 落到控制台首页） | `gui/src-tauri/src/mallow_pet.rs:39-43` |
| 7 个 `DollCompanion` 调用点中只有 2 个开视频：桌宠（120）与 ModesView（96） | `MallowPetWindow.vue:57`、`ModesView.vue:24`；未传的：`BrowserControlPanel.vue:67`、`DeviceControlBar.vue:74`、`PhoneControlPanel.vue:64`、`CompanionPanel.vue:47`（state="idle"）、`ChatView.vue:42`（36px） |
| `video` 默认仍为 false（其余调用点不突变） | `DollCompanion.vue:411-418`（`:416 video: false`） |
| 状态→片名覆盖 `DollState` 15 态，已发布 22 个片名 | `mallowVideo.ts:39-55`（`STATE_TO_CLIP`）、`:58-63`（`AVAILABLE_CLIPS`） |
| 片源基址是相对路径 `assets/mallow/states-v3/`，经 `<base href="/control/">` 解析 | `mallowVideo.ts:65-74`；`webui/public/assets/mallow/states-v3/` 实测 44 段 mp4 + README，共 35,563,333 B |
| 15 态中 5 态无真实触发源 | `DollCompanion.vue:261-277`（looking / puzzled / proud / shy / attentive 标 `reachable: false`） |
| 7 段已发布但无状态接线 | `mallowVideo.ts:13-14`（farewell / leisure / look-up-info / reading / research / waiting / warm-up） |
| 视频接管后隐藏 SVG，圆角容器 | `DollCompanion.vue:717-719`（`.doll--video .doll-svg{display:none}`）、`:721-728`（`border-radius: var(--radius-md); overflow:hidden`） |

### 1.2 双槽切换、交叉淡化与 reduced-motion

| 事实 | 证据 |
|---|---|
| 两个 `<video>` 叠放，属性 `muted loop playsinline preload="auto"`、`:autoplay="!reducedMotion"`、无 `controls` | `DollCompanion.vue:175-206`（`:185-191`、`:197-204`） |
| 交叉淡化时长唯一真源在 `mallowVideo.ts:81`（400ms），注入 CSS 变量 | `DollCompanion.vue:569-570`；CSS 只读变量：`:737` `transition: opacity var(--doll-video-crossfade) var(--ease-out)` |
| 换源流程：只改不可见槽 src → `nextTick` → `activeSlot` 翻转 → `load()` → `syncVideoPlayback()` | `DollCompanion.vue:495-516`；`:509` 先翻槽，`:514` 后 load，`:480` play |
| 旧槽在换源后未 pause、未清 src；两个槽共用 `preload="auto"` | `DollCompanion.vue:495-516` 全段无 `pause()`；`:188,201` |
| 播放失败/加载失败回落 SVG，但 `videoFailed` 本次挂载内粘性 | `DollCompanion.vue:459-463,471-493`；`:460` `videoFailed`，`:489-493` `onVideoError` |
| `reducedMotion` 同时读 OS `prefers-reduced-motion` 与应用内 `useMotionPreference` | `DollCompanion.vue:425-449`（`osReducedMotion` + `appMotion.reduced`） |
| reduce 下不 autoplay、不 play、显式 pause；CSS 过渡关闭 | `DollCompanion.vue:471-479`；`:189,202`；`:745-747` |
| reduce 下没有 poster 资产，video 无 `poster` 属性；静帧依赖首帧解码 | `DollCompanion.vue:180-205`（无 poster）；`webui/public/assets/mallow/states-v3/` 只有 mp4 与 README，无 jpg |
| 状态快速连变时没有去抖/最短停留；异步回调用 `activeSlot.value !== nextSlot` 防止旧 load 覆盖 | `DollCompanion.vue:510-515`；无 debounce |

### 1.3 状态机、真实事件与零控件

| 事实 | 证据 |
|---|---|
| 桌宠状态机在 `useMallowPet`：事件→状态表 7 类事件；短暂表达态（petted 1.5s、greeting 2s）；done 4s、celebrating 3s 后回 idle；dozing 粘性；DND 丢弃事件 | `useMallowPet.ts:35-41`（常量）、`:124-132`（EVENT_TO_STATE）、`:349-367`（transient）、`:395-405`（dwell）、`:414-430`（applyAgentEvent）、`:451-460`（setDnd） |
| 桌宠视图已订阅真实网关事件并喂给 `MallowPetWindow` 的 `agentEvent` | `webui/src/views/MallowPetView.vue:20`（`:agent-event="agentEvent"`）、`:38-40`（`useMallowPetAgentFeed({ on: rpcStore.on })`）、`:80`（`feed.subscribe()`） |
| 事件翻译只订阅真实事件名；终止事件按回合去重；无 occasion 的 sessions.changed 不判完成 | `useMallowPetAgentFeed.ts:87-96`（terminalArmed / lastTerminalKey）、`:123-136`（turn_start / turn_end）、`:154-162`（订阅列表） |
| 桌宠真实事件映射：`state_change` 的 thinking→thinking；streaming/tool_calling/tool_use/running→working；turn_end+error→error；turn_end 其他→done；`task.running`/`tool_use_start`→working；`task_group.done/failed`→done/error | `useMallowPetAgentFeed.ts:28-34,113-162` |
| 桌宠菜单无换装/切态项；菜单项为 open-chat / dnd / clear-error（仅 error 时）/ hide | `MallowPetWindow.vue:87-106`（`:88`、`:91`、`:94-102`、`:103`） |
| 桌宠 `<video>` 无 controls；娃娃内部无 button（测试守卫） | `MallowPetWindow.test.ts:135-153`；`DollCompanion.video.test.ts:75-95` |
| 桌宠点击=摸摸头（真实点击，petted 1.5s）+ 打开聊天；拖动后那次 click 不算 | `MallowPetWindow.vue:250-264`；`useMallowPet.ts:369-374` |
| “clear-error” 是条件菜单项，把 error→idle；它是“知道了”式清除展示，不是任意切态入口，但严格按“零状态切换”口径需记录为例外 | `MallowPetWindow.vue:94-102`；`useMallowPet.ts:432-440` |
| DND 只杀 CSS 动效，视频仍播放 | `MallowPetWindow.vue:506-511`；`DollCompanion.vue` 无 dnd prop / pause 逻辑 |

### 1.4 Mallow 养成与情绪反馈

| 事实 | 证据 |
|---|---|
| 养成只记次数/天数，localStorage 键 `marguerite.mallow.growth.v1`；阶段 seed/sprout/bloom；四件装扮 | `useMallowGrowth.ts:15`、`:21-39`、`:42-56` |
| 真实计数入口：`recordPat`（摸头）、`recordTaskDone`（真实 done）、`recordVisit`（打开访问） | `useMallowGrowth.ts:300-330` |
| 桌宠接线：mount 时 `recordVisit()`；真实 click `recordPat()`；`feedAgentEvent` 且 outcome.state==='done' 时 `recordTaskDone()` | `MallowPetWindow.vue:213-216,225-236,262` |
| 当前解锁装扮传给 `DollCompanion` 的 `outfit`，但视频接管后 SVG 被隐藏，视频没有 outfit/mode 变体 | `MallowPetWindow.vue:163-169`；`DollCompanion.vue:717-719`；`mallowVideo.ts:84-88`（URL 只由 state+gender 决定） |
| 成长徽章常驻角落，纯展示；无“解锁瞬间”的情绪反馈 | `MallowPetWindow.vue:83-85`；`MallowGrowthBadge.vue`（纯 props 展示） |
| 情绪表达态中，greeting 只真实本地时钟 6–10 点且仅 idle；dozing 只 23–5 点且仅 idle；petted 只真实点击；error/done 只真实事件 | `useMallowPet.ts:376-392`、`:369-374`、`:414-430` |

---

## 2. APP 现状

| 事实 | 证据 |
|---|---|
| Mallow 页头仍是装扮形象 `MallowAvatar`；动态视频是下方独立展示位 | `mobile/android/src/main/java/app/marguerite/phone/ui/MallowScreen.kt:94`、`:128-130` |
| 舞台组件明确声明“独立展示位，不替换装扮形象” | `MallowDynamicStage.kt:45-60` |
| 只打包 5 支 W 版片（idle/greeting/thinking/working/celebrate），无 M、无 error、无 done 单独片 | `MallowDynamicStage.kt:84-90`；`res/raw/` 5 个 mp4 合计约 4.75 MB |
| 信号来源是真实事实（失败/刚完成/等回包/任务运行/首次见面/空闲），优先级确定 | `MallowDynamicStage.kt:134-147`、`:199-224` |
| 失败→IDLE（没有异常态片）；未知→IDLE | `MallowDynamicStage.kt:118-128` |
| 时长令牌：`DWELL_MS=MotionDrift(5200)`、`FADE_MS=MotionHop(700)`，测试要求 4–6s / 0.6–0.9s | `MallowDynamicStage.kt:93-108`；`Theme.kt:185,194`；`MallowDynamicStageTest.kt:101-104,136-150` |
| 轮播循环：`while(true)` → 换不可见层 → 装当前目标片 → `delay(dwellMs)` → 淡入 → 另一层 snap 0；**即使目标未变也每 5.2s 再交叉一次**，状态变化最多延迟一个 dwell | `MallowDynamicStage.kt:292-307` |
| 双 TextureView + MediaPlayer，非不透明合成、surface 销毁释放；零控件（测试钉死） | `MallowDynamicStage.kt:335-434`；`MallowDynamicStageTest.kt`（`stageCarriesNoPlaybackControls`、`videoLayerIsTextureViewPlusMediaPlayerAndNeverSurfaceBased`） |
| reduceMotion 时 0 视频层、保留 poster 静态图；应用内/系统减少动效走 `rememberReduceMotion()` 单一判定 | `MallowDynamicStage.kt:164-175`、`:231-268`；`Theme.kt:258-263` |
| 未找到生命周期/后台暂停逻辑（只按 reduceMotion 停层） | `MallowDynamicStage.kt` 无 Lifecycle/Battery/onPause 相关；`:231-268` 只读 `rememberReduceMotion()` |

---

## 3. 官网现状

| 事实 | 证据 |
|---|---|
| 首屏背景 4 段视频双 video 交叉轮播；默认静音自动播放；`preload="metadata"`/`"none"` | `website/index.html:110-116`（`:114-115`）；`website/main.js:808-815`（CLIPS） |
| 轮播先预载下一段，等 `playing` / `timeupdate` 才 `swapIn`；就绪超时 4s 取消 | `website/main.js:868-881`、`:883-940`、`:815`（`SWAP_READY_TIMEOUT_MS=4000`） |
| 交叉淡化 1100ms（CSS transition），reduced-motion 下隐藏 hero video、用 poster | `website/styles.css:1407-1411`、`:1462`、`:1471` |
| 首屏有暂停/继续按钮与 1/4 计数（WCAG 2.2.2 要求，>5s 自动播放需提供暂停） | `website/index.html:110-112`（注释明确 WCAG）、`:148-158`；`main.js:822-833`（`canPlay()` 受 `userPaused` 控制） |
| 开屏视频（splash）仍在，跳过按钮、减少动效停首帧 | `website/index.html:38-52`；`styles.css`（reduced-motion 规则） |
| 现有动效层：滚动 reveal、悬停导航、离屏暂停、合成层上限 12、数字滚动、磁吸按钮、玻璃高光、景深视差 | `website/motion.js` 头注释；`website/motion2.js:31,42,66,95,141,150` |
| 景深视差 CSS 存在（`.m2-depth`/`.m2-depth--far`，写 `--px/--py`），但 HTML 无 `data-m2-depth` 挂载点（实测 0 处） | `website/motion2.css:70-72`；`website/motion2.js:67`；全站 HTML grep `data-m2-depth` = 0 |
| 官网没有三模式展示区（`三模式`/`video coding office` grep 0）；现有 section 为 numbers / capabilities / matrix / usage / download | `website/index.html:161,192,262,323,351` |
| 官网 Mallow 状态视频资产：48 段 mp4 + 3 张 jpg poster + README（共 52 文件，38,568,055 B）；webui 只有 44 段 mp4（缺 sad/surprised 4 段）+ README | `website/assets/mallow/states-v3/`；`webui/public/assets/mallow/states-v3/` |
| 官网 Mallow 文档声称 48 段、24 态、约 249 MB、500ms 交叉淡化；并列出“薄荷耳机/墨蓝领结/围巾版、四端性别切换 UI”待办 | `website/bca/mallow-states/spec.html:39,51`；`integration.html:39,45-48,56` |
| 官网 Mallow 预览页 `spec.html` 的 3 个预览 video 带 `autoplay muted loop`，未看到 reduced-motion 处理（未核实的风险点） | `website/bca/mallow-states/spec.html:55-57`；本次未查 `bca.css` 是否另有覆盖 |
| 受保护约束：开屏、四支宣传视频、开发故事、页脚雏菊不得移除/改动，只能增强；官网门禁要求在原开屏与视频视觉保留前提下取证 | TikTok 报告 `183` 行；`docs/design/website-authority.md:11,22` |

---

## 4. 聊天 turn 卡片与动效机制现状

| 事实 | 证据 |
|---|---|
| 产物卡用 `<TransitionGroup>` 做 enter/leave，未见 move 类（重排无 FLIP） | `webui/src/components/chat/turn/tray/ChatArtifactList.vue:4,102,115,128`；`:699-728`（enter/leave + reduced-motion `transition:none`） |
| 少数列表已有 move 类：PlanRunRibbon、ToastHost、TurnChangeSetList、apple-modern sidebar-row | `PlanRunRibbon.vue:1457,1507`；`ToastHost.vue:207,224`；`TurnChangeSetList.vue:445`；`styles/apple-modern.css:524` |
| 卡片动效以微交互/展开为主：PlanCard height 过渡、ClarifyCard enter、ActivityDisclosure pulse、VideoArtifactCard skeleton | `PlanCard.vue:678-682`；`ClarifyCard.vue:456`；`ActivityDisclosure.vue:265`；`VideoArtifactCard.vue:395` |
| 未发现 first-party 的 `offset-path` / `getPointAtLength` / `Flip.getState` / `Flip.from` / 吊牌 / 单摆实现 | 全仓 grep（`webui/src`、`website`）0 处；无 gsap/motion/typed.js 依赖（`webui/package.json`） |
| 动效令牌注册表覆盖 webui，不含 website/mobile；无 stage 交叉淡化令牌 | `brand/spec/motion-tokens.json`（`boundary.notCovered` 列出 website 与 mobile；duration 组无 crossfade） |
| 任务悬浮球不是状态岛：120×120 透明窗口、运行中显示数量、长按菜单；TopbarStatusBand 是顶栏状态芯片；`/island` 是 3D 岛屿世界 | `gui/src-tauri/src/lib.rs:861-867`；`webui/src/views/TaskOverlayView.vue:53-75`；`TopbarStatusBand.vue`；`webui/src/components/island/*` |

---

## 5. 用户要求逐条对照

| 用户要求 | 桌面端现状 | 判定 |
|---|---|---|
| 状态视频直接替换宠物 | `MallowPetWindow.vue:57-64` 显式 `video`；视频接管后 SVG `display:none`（`DollCompanion.vue:717-719`）；其余 5 个调用点仍 SVG | 桌宠窗口**满足**；全站头像**未替换**（T0.2 已拍板只改桌宠） |
| 按状态循环播放 | `<video loop>`（`DollCompanion.vue:186,199`）；15 态映射（`mallowVideo.ts:39-55`）；5 态无真实源、7 片未接线 | **基本满足**，有“定义了但不可达”的诚实缺口 |
| 无任何暂停/切换按键 | 桌宠无播放控件、无换装/切态菜单（`MallowPetWindow.vue:87-106`；测试 `MallowPetWindow.test.ts:135-153`）；条件 clear-error 例外（见 §1.3） | **满足**（需把 clear-error 口径写清） |
| 系统按状态自动渐渐切换 | 400ms 交叉淡化 + 双槽；但换源不等就绪、旧槽不暂停、隐藏/DND 不停播、事件只覆盖 4 类；APP 固定 5.2s 轮播 | **半满足**（核心缺陷在就绪门与生命周期） |
| 看起来就是动态头像 | 120px 圆角视频、无 controls、隐藏 SVG；但 1080p 解码 120px、无 poster、状态文字/成长徽章/深夜提醒仍围绕 | **基本满足**，可优化资源与静帧 |
| 借鉴 TikTok 机制改进桌面/APP/官网 | 桌面无 FLIP/状态岛/弧形；APP 无状态岛/FLIP；官网无弧形/FLIP/吊牌/深度视差接线 | **未开始**（本次设计给出词典与切片） |

---

## 6. 缺口清单（按严重度）

| ID | 缺口 | 证据 | 影响/风险 | 建议 |
|---|---|---|---|---|
| G1 | 双槽换源不等新片就绪就翻 activeSlot | `DollCompanion.vue:495-516`（`:509` 先翻槽，`:514` 后 load） | 冷启动/慢盘时 400ms 交叉中可能露空帧/黑帧，违背“无闪烁” | 等 incoming `canplay`/`loadeddata` 或首帧解码后再翻槽；超时保留旧帧继续加载 |
| G2 | 旧槽从不 pause；两槽都 `preload="auto"`；无隐藏/DND/离屏暂停 | `DollCompanion.vue:188,201,495-516`；`MallowPetWindow.vue:506-511`；`MallowPetView.vue:63-66` | 两路 1080p 解码常驻；DND 语义“娃娃静止”被视频打破；耗电/发热/占内存 | 淡出完成后 pause 旧槽；DND/visibility/离屏 pause，恢复时 play；限制同时解码数 |
| G3 | 交叉淡化值跨端漂移（400 / 500 / 700） | `mallowVideo.ts:81`；`docs/design/2026-12-11-three-mode-shells.md:95`；`website/bca/mallow-states/integration.html:39`；`MallowDynamicStage.kt:104`；`Theme.kt:185` | 产品口径不一致，改一处不同步；设计文档与实现互相打脸 | 选一个规范值（建议 400ms）并建立跨端注册/守卫；文档与移动令牌同步 |
| G4 | reduced-motion 下无 poster/首帧保证 | `DollCompanion.vue:180-205` 无 poster；assets 无 jpg；`:475-479` 只 pause | 慢加载时 reduce 用户可能看到空盒/黑帧；测试只断言不 autoplay | 增加 poster 资产（首帧 jpg）或等首帧 ready 再显示 video；保持状态切换 |
| G5 | `videoFailed` 粘性且隐藏槽错误也触发 | `DollCompanion.vue:460,489-493`（两个 video 共用 @error） | 一次偶发解码错误让本次会话永久退回 SVG；无法自愈 | 按槽/按片错误处理；当前槽错误才回退；状态变化可重试一次；记录失败片 |
| G6 | 真实事件覆盖不全；5 态不可达；7 片未接线 | `useMallowPetAgentFeed.ts:28-34,123-136`；`DollCompanion.vue:261-277`；`mallowVideo.ts:13-14` | “按状态切换”只覆盖 thinking/working/done/error；listening/celebrating 等仍是定义态 | 只接真实事件；无生产者就保持不可达，不发明定时器；新增事件先有 RpcEventMap 与测试 |
| G7 | 视频接管后养成装扮不可见 | `MallowPetWindow.vue:163-169`；`DollCompanion.vue:717-719`；`mallowVideo.ts:84-88` | 用户解锁装扮后桌宠外观不变，养成反馈落空 | 明确“视频态只显示成长徽章/阶段”，或另做装扮叠加/视频变体（成本高）；不要假装已显示 |
| G8 | APP 舞台未替换头像；固定 5.2s 轮播；700ms 淡入；仅 5 支 W 片；无后台暂停 | `MallowScreen.kt:94,128-130`；`MallowDynamicStage.kt:84-90,101-104,292-307`；`MallowDynamicStageTest.kt:108-130` | 用户要的“动态头像替换宠物”在 APP 未发生；状态切换有最长 5.2s 延迟；APK 体积余量小 | 状态变化即触发切换（去掉固定 while 轮播或改为“变化触发 + 最短停留”）；页头替换；复用 400ms 令牌；5 片体积约束保留 |
| G9 | 资产/文档口径漂移 | webui 44 mp4 vs website 48 mp4；`webui/public/assets/mallow/states-v3/README.md:1,21`（第一批 6 段/400ms）vs 实际 44 段；`tasks.md:132`（零调用点）已过期 | 文档不可信；审计与实现对不上；新会话按旧文档会误判 | 统一一份事实表：状态数、片名、段数、尺寸、交叉淡化值、性别；README/官网/任务文档同步 |
| G10 | 无 FLIP/弧形/状态岛/吊牌/视差接线 | 全仓 grep 0；`motion2.css:70-72` 有样式无挂载；`ChatArtifactList.vue:699-728` 只有 enter/leave | 与 TikTok 灵感报告目标差距；动效升级无复用件 | 先做机制词典与通用件（见设计 P1）；一次投入三端复用 |
| G11 | 官网保护面与 WCAG 约束 | `website/index.html:110-112,148-158`；`docs/design/website-authority.md:11,22` | 若照搬“零控件”到官网会删掉 WCAG 暂停按钮、触碰受保护视频/开屏，触发官网门禁红 | 官网背景视频保留暂停；零控件只用于动态头像/桌宠；任何官网改动只增不改受保护素材 |
| G12 | 未来动效库许可证风险 | TikTok 报告 `124,139`（typed.js GPL）、`35,136`（GSAP 专有）、`113,133`（React Bits Commons Clause）、`97,141`（DA V2 Base/Large CC-BY-NC） | 直接搬源码/模型可能违反许可证 | 按设计 §2.7 红线执行；优先自研与 MIT/Apache 方案 |

---

## 7. 许可证与合规

| 对象 | 报告结论 | 对本项目的落地结论 | 证据 |
|---|---|---|---|
| typed.js | GPL-3.0 + 商业双授权，非 MIT；闭源商用勿搬 | **禁用**；打字机自研（CSS `steps(n)` + `ch`，几十行），reduced-motion 显示全文 | 报告 `124,139` |
| GSAP（含 Flip/Draggable/Inertia） | 2025-04-29 起 100% 免费含商用，但为专有 Standard "No Charge" 许可证，非 MIT；禁做与 Webflow 竞争的无代码可视化动画工具 | **可用但非首选**；普通产品可商用，保留许可证声明；本项目 FLIP/指示条优先自研，不引入依赖 | 报告 `35,136` |
| React Bits Lanyard | MIT + Commons Clause；可商用进产品，保留声明；**不得出售/再许可/再分发组件本身**；公开仓库原样包含源码边界未核实 | **不直接搬源码**；吊牌用自研单摆 2.5D；若将来用必须保留声明且不单独宣传/分发组件 | 报告 `113,133` |
| Motion（motiondivision/motion） | MIT | **可用**（若需要布局动画）；但本项目可先用自研 FLIP/transform，不增加依赖 | 报告 `30,35,137` |
| Codrops demo / 公开 CodePen Pen | 默认 MIT（保留声明，素材除外）；部分组件也在付费库，搬代码以 Codrops 页面 demo 为准 | **可借鉴/可复制 demo 代码并保留声明**；不要从付费库复制；弧形轨道公式通用，优先自研 | 报告 `25,30,138` |
| Aceternity UI | 非 MIT；可商用进终端产品，禁止再分发源码/做模板出售；未查到挂绳工牌组件 | **不引入**；无挂绳需求证据 | 报告 `114,134` |
| Depth Anything V2 | Small 档 Apache 2.0 可商用；Base/Large 为 CC-BY-NC 禁商用；MiDaS MIT 但停更 | 深度图预计算只用 **Small** 档，离线生成静态深度图，运行时零推理；保留 Apache 2.0 声明；Base/Large 禁用 | 报告 `97,141` |
| Spotify embed | 原样 iframe；完整播放不保证；付费产品内商用未核实 | **默认不做**；若做须 Noah 自有歌单并先核条款 | 报告 `127,140` |
| Vercel Ship 工牌、个人复刻拆解 | 无可复用许可证，只借鉴思路 | 只借“工牌/吊牌”形态，不复制素材/代码 | 报告 `115,135` |
| 现有依赖 | three.js MIT（官网 `THIRD_PARTY_NOTICES.md`）；webui 无 gsap/motion/typed | 现状无违规；新增依赖前先查 `website/THIRD_PARTY_NOTICES.md` 与 webui 依赖审计门禁 | `website/THIRD_PARTY_NOTICES.md`；`webui/package.json` |

---

## 8. 风险与未核实

1. **未运行任何测试/真机**：本次只静态读；`DollCompanion.video.test.ts`、`MallowPetWindow.test.ts`、`MallowDynamicStageTest.kt`、`MallowPetView.test.ts` 的既有结论来自源码注释与测试文件，不代表本次运行结果。实现会话需重新跑并附退出码。
2. **状态视频素材授权**：44/48 段为仓库既有生成素材；本次未核实其生成/授权链，设计默认“只读沿用，不新增素材”。若新增变体（装扮/性别/手机小分辨率）需先确认来源与许可。
3. **官网受保护资产**：开屏 `splash.mp4`、hero 四段、开发故事、页脚雏菊是硬约束（报告 `183`；`website-authority.md:11,22`）；任何官网动效切片都不得改这些文件或删其暂停按钮。
4. **官网门禁**：`--website` 有外观/移动/离线证据与站内链接/价格等检查；本次只给设计，未改官网；实现后须跑 `bash scripts/verify.sh --website` 并刷新证据。
5. **移动端体积**：APK 产物门禁 50–80 MB；`res/raw` 5 段 < 6 MB 是测试硬约束（`MallowDynamicStageTest.kt:108-130`）；把 APP 换成更多状态片前需先做分辨率/码率压缩或选择性打包，不能直接塞 44/48 段。
6. **WebView2 自动播放**：`DollCompanion.vue:480-486` 已对 `play()` rejection 做回落；但“静音自动播放”在真实 WebView2 的策略需真机复核（现有 tasks 5.2 有 CDP 证据，但本次未重跑）。
7. **官网 Mallow 预览的 reduced-motion**：`spec.html:55-57` 的预览 video 带 autoplay loop，本次未读到对应 reduced-motion 处理；实现官网时需检查/补齐。
8. **`clear-error` 菜单项口径**：`MallowPetWindow.vue:94-102` 条件显示，点后 error→idle。它不是播放/任意切态控件，但与“零切换”字面有张力；需产品确认保留（推荐保留，作为错误提示的“知道了”）。
9. **GBK 说明**：`docs/design/2026-12-05-background-desktop-and-canvas-agents.md` 以 UTF-8 正常读取（未乱码），无需跳过；它不含 Mallow/动效要求。`website/README.md` 以默认编码读取曾出现乱码，本次未将其作为证据。

---

## 9. 需其他会话配合（摘要）

- **webui 会话**：修 `DollCompanion.vue` 就绪门/旧槽暂停/生命周期（G1/G2/G5）；对齐 400ms 单一真源（G3）；补真实事件/养成反馈测试（G6/G7）；更新 `tasks.md` 过期“已知未修”与 v3 README 事实（G9）；改完跑 `npx vitest run src/components/marguerite src/views/MallowPetView.test.ts` + `npm run check:architecture` + `vue-tsc`。
- **website 会话**：保留开屏/hero/暂停按钮；只增新机制（弧形/FLIP/吊牌/深度视差）并更新 `integration.html` 500→400、48 段与 webui 44 段的说明；跑 `verify.sh --website`。
- **mobile 会话**：决定是否把 `MallowDynamicStage` 替换页头 `MallowAvatar`；去掉固定 5.2s 循环改为状态驱动；统一 400ms 令牌；保留 5 段体积约束/加后台暂停；跑 `check-mobile-unit-tests` 与产物门禁。
- **设计/文档会话**：把 `docs/design/2026-12-11-three-mode-shells.md:95` 的 500ms 与 `brand/spec/motion-tokens.json` 的 stage 令牌同步（G3/G9）。
- **总门禁**：所有实现完成后由主会话跑 `bash scripts/verify.sh --clean --all` 取全绿证据；本审计不替代该门禁。

---

## 10. 关键证据索引（速查）

- 桌宠接线：`MallowPetWindow.vue:57-64`、`:87-106`、`:213-236`、`:506-511`
- 视频槽/淡化：`DollCompanion.vue:175-206`、`:459-493`、`:495-516`、`:569-570`、`:717-747`
- 映射/常量：`mallowVideo.ts:39-63`、`:74`、`:81`、`:84-88`
- 桌宠视图事件：`MallowPetView.vue:20,38-40,63-66,80`
- 事件翻译：`useMallowPetAgentFeed.ts:28-34,87-96,123-136,154-162`
- 桌宠状态机：`useMallowPet.ts:35-41,124-132,349-367,395-405,414-430,434-440,451-460`
- 养成：`useMallowGrowth.ts:15,300-330`；`MallowPetWindow.vue:154-169`
- 可达性：`DollCompanion.vue:261-277`
- APP：`MallowDynamicStage.kt:45-60,84-108,164-175,199-224,231-268,292-307,335-434`；`MallowScreen.kt:94,128-130`；`Theme.kt:185,194,261`；`MallowDynamicStageTest.kt:101-104,108-130`
- 官网：`website/index.html:110-116,148-158`；`main.js:808-815,868-881,883-940`；`styles.css:1407-1411,1462,1471`；`motion2.js:31,42,66,95,141,150`；`motion2.css:70-72`；`bca/mallow-states/spec.html:39,51`；`integration.html:39,45-48,56`
- 卡片：`ChatArtifactList.vue:4,102,115,128,699-728`；`PlanRunRibbon.vue:1457,1507`；`ToastHost.vue:207,224`；`PlanCard.vue:678-682`；`ClarifyCard.vue:456`；`ActivityDisclosure.vue:265`；`VideoArtifactCard.vue:395`
- 设计规格：`docs/design/2026-12-11-three-mode-shells.md:95`；`docs/design/2026-12-05-background-desktop-and-canvas-agents.md`（UTF-8 可读，无 Mallow 内容）
- 报告：TikTok 灵感报告 `11,35,97,113,124,127,133-142,183`
