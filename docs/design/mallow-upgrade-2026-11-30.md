# Mallow 升级（2026-11-30）

> Noah 2026-11-30 00:20 下令：现在就升级 Mallow——像 Muse 那样按状态改变动态形象，更丰富、更活灵活现、极具养成感。
> 本次升级三层：① 状态与微表情（7 态 → 15 态）；② 更活的动效；③ 养成感（全部本地）。
> 红线：状态只接真实信号，绝不伪造；形象保持原创；不碰后端/打包/版本号/API 契约。

## 1. 15 态状态表

旧 7 态的 props/事件/对外接口全部保留，只加不改。`DollState`（桌面端）与 `MallowAppState`（App 端）同为以下 15 态。

| 状态 | 触发条件（真实事件） | 桌面端表情 / 动效 | App 端表情 / 动效 |
|---|---|---|---|
| `idle` 待机 | 无任务 | 微笑，腮红 0.65；慢 bob，呼吸 0.5 | 微笑，腮红 0.65；`.cs-breathe` 呼吸 |
| `listening` 倾听 | 用户正在说话/输入 | 眉微抬、耳竖起；柔和 pulse | 双耳竖起（-5px、±8°）+ 1.8s 脉冲 |
| `thinking` 思考 | Agent 真的在算 | 眉内倾 4°、头左倾 7°、小嘴；思考圆点漂移 | 头倾 -7° + 橙色三点漂移 |
| `working` 工作中 | Agent 真的在执行 | 眼开合 0.75、平嘴；进度环旋转 + bob | 窄眼 ry7；呼吸 + 进度环旋转 |
| `done` 完成 | 任务真的完成了 | 闭眼笑弧、大笑嘴、腮红 0.85；弹跳 + 花瓣 burst 一次 | 闭眼微笑；弹性 bounce + 花瓣 burst |
| `error` 出错 | 真实错误事件 | 眉内倾 8°、下垂嘴、下沉 4°；文案 "Need a hand?" | 窄眼 ry6.5、嘴角下垂、下沉 4px；不用 alarm 色 |
| `celebrating` 庆祝 | 真实里程碑/完成大事 | 眉抬、眼睁大、张嘴笑；小跳 + 星星闪烁 + 花瓣 burst | 睁大眼 ry10.5、张开笑；小跳 + 金色星星 burst |
| `looking` 环顾 | 空闲一段时间（真实空闲时长） | 眉微抬、小嘴、头倾 3°；眼睛左右环顾 3.2s | 瞳孔同向右移；头部缓摆 1°↔4° |
| `puzzled` 歪头疑惑 | 无法理解的输入（真实事件） | 眉内倾 10°、波浪嘴、头左倾 9° | 一大一小不对称眼、左平右挑眉、波浪嘴 |
| `dozing` 打盹 | 久置无操作 / 深夜打开 | 眉微垂、眼睑下垂闭合、打哈欠小嘴；慢速下沉 4.8s + "z Z" 飘浮 | 睡眼 ∪ 形睑线、小嘴；4.8s 慢呼吸 + "z/Z" 上飘 |
| `petted` 被摸眯眼笑 | 真实点击娃娃 | 闭眼笑弧、大笑嘴、腮红 1.0；squash & stretch 轻挤压脉动 | 闭眼开心笑、大微笑、腮红 0.9；squish + 爱心上飘 |
| `proud` 得意蹦跳 | 任务完成得漂亮（真实完成事件） | 眉抬、眼睁大、张嘴笑、头倾 -3°；弹跳 + 星星闪烁 | 双眉扬起、自信歪笑、抬头 -2°、上移 2px |
| `shy` 害羞 | 被频繁摸摸 / 首次被夸（真实互动） | 眉内倾 6°、小嘴、腮红 1.0、头倾 6°；缩小 0.98 | 瞳孔下移、眉内端微扬、小嘴、腮红 1.0；轻摆 |
| `greeting` 打招呼 | 窗口打开时本地时钟 6–10 点 | 眉抬、眼睁大、张嘴笑；左右摇摆 wave ±4° | 睁大眼、张开笑；挥手摆 ±4° + 金色星星 |
| `attentive` 专注聆听 | 用户长句输入/语音持续（真实信号） | 眉抬、眼睁最大 1.15、双耳竖起；慢 pulse | 睁大眼、高光更大、平直眉、平直短线嘴；前倾 1px、scale 1.02、稳住不动 |

**两端交叉核对**：8 个新态的表情意图两端一致（同一视觉语言），实现细节按平台适配（Vue SVG vs React SVG），无分叉。`resolveMallowChatState` 仍是纯函数，只返回真实信号态（旧 7 态），绝不返回新表达态。

**触发规则（诚实）**：`thinking / working / done / error` 必须对应真实 Agent 事件；`petted / greeting / dozing` 只能由真实点击、真实时钟、真实空闲时长触发；`listening / celebrating` 等表达态也只能由真实事件触发。组件本身不产生任何状态，只渲染父组件传进来的 `state`。非法状态值运行时回落到 `idle`（`isDollState` 守卫）。

> 勘误（2026-12-01，B-04）：上表 15 态的“触发条件”列是设计意图，不是已接线事实。2026-11-30 闭环审计（lane-A）通读三宿主后确认：实际可达 10 态（idle / listening / thinking / working / done / error / celebrating / dozing / petted / greeting）；`looking`（环顾）、`puzzled`（歪头疑惑）、`proud`（得意蹦跳）、`shy`（害羞）、`attentive`（专注聆听）5 态只有定义与渲染配方，三宿主（ModesView、桌宠 MallowPetWindow、聊天页）均无触发源。对外口径改为“15 态已定义、10 态由真实信号可达，其余 5 态已定义但暂无触发源”；接上真实信号前不得称“15 态可用”。组件侧见 `DollCompanion.vue` 的 `DOLL_STATE_REACHABILITY`。

## 2. 微表情层（桌面端 DollCompanion）

每态一套参数，SVG 经 CSS 变量渲染，眉毛/嘴型/腮红/眼睛开合可独立组合：

| 参数 | 含义 | 范围 |
|---|---|---|
| `browLift` | 眉毛抬高 px | -2～4 |
| `browTilt` | 眉毛内倾度数 | 0～10 |
| `eyeOpen` | 眼睛开合 scaleY | 0（闭合）～1.15（睁大） |
| `mouth` | 嘴型（9 种：smile / big-smile / open-smile / flat / think / soft-frown / wavy / tiny / yawn） | 各态映射到一条 SVG 路径 |
| `blush` | 腮红不透明度 | 0.4～1.0 |
| `headTilt` | 头倾斜度数 | -9～6 |
| `breatheAmp` | 呼吸幅度 | 0.25～1.0 |

关键值：`puzzled` 眉倾 10° + 头倾 -9°；`error` 眉倾 8°、腮红最低 0.4；`petted` / `shy` 腮红 1.0；`attentive` 眼睛 1.15 最睁；`celebrating` 呼吸幅度 1.0。随机眨眼：JS 定时器，每 2.5–6 秒一次，时长 120–180ms（App 端 140ms），非机械循环；闭眼态/小尺寸/reduced-motion 下不眨眼。`ariaLabel` 的 `Record<DollState, string>` 覆盖全部 15 态。 <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->

## 3. 动效清单

- 状态过渡：200–350ms CSS transition/关键帧插值（桌面端 200–350ms，App 端 280ms），不硬切；`done`→`idle`、`petted`→上一态自然回落。
- 弹性形变（squash & stretch）：done 弹跳、celebrating 小跳、petted 轻挤压；桌宠拖动时 squash（`scale(0.96, 0.9)`），松开 160ms 回弹。
- 二层动作：贝雷帽/耳机/领结/花夹跟身体晃（同呼吸节奏、滞后半拍；App 端 0.12s 滞后）。
- 粒子：花瓣、星星；`done`/`celebrating` 时小花瓣/星星 burst 各一次（不常驻）；dozing 的 "z"、petted 的爱心循环上飘。
- 入场/退场：淡入 + 轻微上浮（桌面端 350ms，App 端 320ms）。
- 全部只用 CSS/SVG，不引新依赖；全部在 `prefers-reduced-motion` 下停掉（JS `matchMedia` + CSS 媒体查询 + `.doll--reduced-motion` 类三重；App 端双路）；小尺寸（<44px）只渲染静态帧。

## 4. 养成系统（核心，全部本地）

存储：`localStorage`，键 `marguerite.mallow.growth.v1`（webui；App 端同理）。只记次数与天数，不记对话/任务内容；**不上传、不联网**。非法/缺失数据一律回落默认值，不抛错；写失败静默。

### 4.1 阶段（雏菊成长）

| 阶段 | 条件 |
|---|---|
| `seed` 种子（初始） | 默认 |
| `sprout` 发芽 | 亲密度 ≥30 **或** 连续 3 天 |
| `bloom` 开花 | 亲密度 ≥100 **且** 连续 7 天 |

亲密度来源（常量）：被摸 +2、完成任务 +5、每日首次访问 +3。`progress`（0–1）：seed→sprout 取两条进度较大者；sprout→bloom 取两条进度平均值；bloom 为 1。

### 4.2 里程碑（陪伴奖励，非内购）

| 条件 | 解锁装扮 |
|---|---|
| 摸摸 10 次 | `daisy-crown` 雏菊冠 |
| 连续 3 天 | `star-pin` 星星别针 |
| 完成 20 个任务 | `golden-ribbon` 金丝带 |
| 到达 bloom | `cloud-cape` 云朵披风 |

解锁只增不减、去重、按固定顺序输出；读入旧存档时按真实计数补齐应得装扮（不伪造，只认计数）。装扮经 `outfit` prop 传给 DollCompanion（最新解锁的一件；未解锁时不传），与 mode 默认装扮可叠加。

### 4.3 日常互动与连续天数

- 打招呼：窗口打开时本地时钟 6–10 点 → `greeting` 2 秒；`greetingForHour`：6–10 `morning`、11–17 `afternoon`、18–22 `evening`、23–5 `late-night`，非法小时返回 `null`。
- 深夜提醒：23–5 点打开 → `dozing`（粘性，直到下一个真实事件）+ “夜深了，早点休息”一句，本次打开只显示一次，可点“知道了”关掉；勿扰时静默。
- 摸摸头：真实点击娃娃 → `petted` 1.5 秒 + `recordPat()`，然后回落到进入前状态；桌宠点娃娃后仍按原行为打开聊天（聚焦主窗口）；拖动后松开的那次 click 不算摸头（位移 >4px 抑制，≤4px 仍算点击）。
- 连续天数：按本地日期 `YYYY-MM-DD` 计算；首次 streak=1；隔 1 天 +1；同一天重复不计；断档（≥2 天）从 1 重计；跨月、跨年不断档（UTC 午夜换算，避开夏令时）。

### 4.4 成长 UI

`MallowGrowthBadge.vue`：小徽章（当前阶段：一颗小雏菊图标 + 阶段名）+ 细成长条（progress），props `{ stage, progress }`，纯展示、不读 storage，克制不打扰，放在桌宠窗口角落。

### 4.5 API（`useMallowGrowth.ts`）

`MALLOW_GROWTH_STORAGE_KEY`、`MallowGrowthStage`、`MallowOutfit`、`MallowGrowthState { affection, pats, tasksDone, streakDays, lastActiveDay, unlockedOutfits }`、`loadMallowGrowth / saveMallowGrowth / stageFor / greetingForHour / shouldRemindRest / useMallowGrowth`（返回 `{ state, stage, progress, recordPat, recordTaskDone, recordVisit }`）。`load/save` 与 `useMallowGrowth` 接受可选注入参数（`storage`、`now`，仅供测试）；`saveMallowGrowth` 返回 `boolean`。未提供任何减少亲密度的 API（无重置接口）。

## 5. 改动文件（15 个）

| 文件 | 改动 |
|---|---|
| `webui/src/components/marguerite/DollCompanion.vue` | 518 → 1030 行：15 态、微表情层、动效、outfit prop |
| `webui/src/components/marguerite/DollCompanion.test.ts` | 旧版测试保留在原路径（206 行，27 测试）：CSS 守卫测试改用 `?raw` 导入源码；reduced-motion mock 改置 `window.matchMedia` 并等一个 tick；其余断言一字未动 |
| `webui/src/components/marguerite/DollCompanion.upgrade.test.ts` | 新建，292 行，56 测试（升级版 15 态契约） |
| `webui/src/composables/useMallowGrowth.ts` | 新建，335 行：养成系统 |
| `webui/src/composables/useMallowGrowth.test.ts` | 新建，415 行，35 测试 |
| `webui/src/components/marguerite/MallowGrowthBadge.vue` | 新建，138 行：成长徽章 |
| `webui/src/components/marguerite/MallowPetWindow.vue` | 396 → 542 行：摸摸头、拖动、打招呼、深夜提醒、养成接线 |
| `webui/src/components/marguerite/MallowPetWindow.test.ts` | 旧版测试保留在原路径（188 行，13 测试）：未知事件测试把假时钟钉在下午、点击测试按新行为改为“petted + 仍开聊天”；其余断言一字未动 |
| `webui/src/components/marguerite/MallowPetWindow.upgrade.test.ts` | 新建，227 行，11 测试 |
| `webui/src/composables/useMallowPet.ts` | 404 → 531 行：15 态 labels、短暂表达态机制、pat/greet/rest、时段纯函数；总协调员补一条守卫——打招呼/深夜休息只在待机时生效，绝不遮住真实状态 |
| `webui/src/composables/useMallowPet.upgrade.test.ts` | 新建，224 行，16 测试 |
| `webui/src/views/chat/useMallowChatState.ts` | 121 → 158 行：resolver 一字未动，新增 `pat()` 1.5 秒覆盖 |
| `webui/src/views/chat/useMallowChatState.upgrade.test.ts` | 新建，171 行，8 测试 |
| `workbench/frontend/src/components/ui/MallowApp.tsx` | 150 → 862 行：React 镜像 15 态 + 动效 |
| `docs/design/mallow-upgrade-2026-11-30.md` | 本文档 |

测试文件合并策略（总协调员定）：新版测试不覆盖旧版测试——新版进 `*.upgrade.test.ts`（仓库已有先例 `CodingWorkspace.toolchain.test.ts`），旧版测试留在原路径继续跑；只有 2 个旧测试按**已决定的新行为**更新了断言（点击摸头、早上打招呼），其余旧断言一字未动。

未碰：`tokens.ts`（未改任何色值）、后端、打包、版本号、API 契约；Mallow 自身旧文件（DollCompanion 旧 7 态接口）保持兼容。

## 6. 验证

- vitest scratch harness（总协调员独立重跑，修复后连续两次）：`mallow-upgrade-harness` **166/166**（7 个文件：DollCompanion 升级版 56 + 旧版 27、MallowPetWindow 升级版 11 + 旧版 13、useMallowGrowth 35、useMallowPet 升级版 16、useMallowChatState 升级版 8）；`mallow-growth-harness` **37/37**（useMallowGrowth 35 + 徽章冒烟 2）。**合计 166 + 37，全部通过，无抖动**。
- 测试中发现并修复两个真 bug：① sprout→bloom 的 progress 最初取两条进度较小者，会导致只凭连续天数进阶时进度被打回 0，已改为平均值；② `isMallowLateNightHour(-1)` 因 `hour <= 5` 误判为真，已补 0–23 范围守卫。
- 总协调员验收旧版测试时发现 20 个失败，逐一查明并修复（无一处是“把测试改绿了事”，每处都先定位到实现/测试的真实原因）：
  1. **打招呼遮住真实状态（真 bug，已修实现）**：`MallowPetWindow` 的 `onMounted` 先喂真实事件、再无条件打招呼，早上打开时 error 会被 greeting 盖住 2 秒。修复：`greetIfMorning` / `restIfLateNight` 只在当前为待机时才生效。
  2. **模板首行 HTML 注释（实现小修）**：VTU 把注释当作挂载根节点，`wrapper.attributes()` / `classes()` 读不到东西（15 个旧测试）。修复：注释移到 `<script setup>` 顶部，模板以 `.doll` 元素开头。
  3. **嘴型类名改名（实现小修）**：新版 `done` 的嘴是 `mouth-big-smile`，旧测试要的是 `mouth-smile`。修复：微笑变体（smile / big-smile / open-smile）都额外带 `mouth-smile` 别名类。
  4. **CSS 守卫测试的读源码方式（测试修，harness 产物）**：`new URL(..., import.meta.url)` 在 Vite 模块运行器里抛错（`import.meta.url` 不是 `file:`）。修复：改用 `?raw` 导入源码文本；SFC 本身确实含 `@media (prefers-reduced-motion: reduce)` 与 `animation: none`。
  5. **旧版 MallowPetWindow 2 个测试按新行为更新（测试修，行为是已决定的）**：未知事件测试把假时钟钉在下午（早上打招呼是预期行为）；点击测试改为“petted 1.5 秒后回落 + 仍发出 open-chat”。
  6. **旧版 reduced-motion mock（测试修，harness 产物）**：旧 mock 只 stub 了全局 `matchMedia`，新版组件读的是 `window.matchMedia`（happy-dom 里两者不同）；且组件在 `onMounted` 里读，断言要等一个 tick。修复：两个都置上 + `await wrapper.vm.$nextTick()`。首帧动效本来就由 CSS 的 `@media (prefers-reduced-motion)` 守住，JS 类晚一个 tick 不影响。
- App 端 tsc（scratch 拷贝对照，Worker 2）：基线 20 个报错（全部在 `src/api/client.ts`，已知基线），改后 20 个报错逐字节相同，**本次引入 0 个新错误**。总协调员的后续改动（DollCompanion 的 `mouthClasses` 计算属性、useMallowPet 的两条布尔守卫、测试文件）未再跑 vue-tsc——harness 里没有 vue-tsc，且仓库级 typecheck 本来就须在完整检出上跑（见 §7）。
- 桌面端两态对照：8 个新态的表情意图两端一致，实现细节按平台适配，无分叉。

## 7. 诚实边界与遗留

- 未跑：仓库级 `npm run typecheck` / 架构守卫 / `vite build` / `cargo` / `package_workbench.py`——须在完整检出与 Windows 本机上跑；真机视觉效果（15 态表情、眨眼节奏、burst 粒子、配饰二层晃动、squash 幅度、Tauri 拖拽）待 Windows 本机目视验收。
- 设置页 Mallow 开关待补（与鲸鱼移除同一遗留）：目前只能经托盘恢复。
- `transition: d`（嘴型路径插值）只在 Chromium 系平滑过渡，其他渲染器下为硬切，可接受。
- 点击桌宠娃娃仍打开聊天（只追加摸头，未取消原行为）；如需“只摸头、不开聊天”，改一行即可。
- core pet.* RPC 死后端与本次无关（鲸鱼移除的遗留，待 Windows cargo check 通过后再删）。
