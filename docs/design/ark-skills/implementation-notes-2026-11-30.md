# 协作方舟落地记录（2026-11-30）

> 阶段 1–3 落地完成记录：Skill 定义 → 本地 Markdown 日志模板 → 两端进度面板。
> 阶段 4（联调与验证）不在本次范围。设计稿原文：
> `docs/design/collaboration-ark-2026-11-30.md`、
> `docs/design/collaboration-ark-landing-plan-2026-11-30.md`、
> `docs/design/personas-pain-points-2026-11-30.md`。
> 落地计划顺序不可颠倒：阶段 0 文档 → 阶段 1 Skill 定义（pack 契约）→
> 阶段 2 桌面端面板 → 阶段 3 App 端辅面板 → 阶段 4 联调（未做）。

## 做了什么

### 阶段 1：5 个 Skill（pack 契约）

- `webui/src/capabilities/packs/ark.ts`（新增）：`ARK_PACKS`，5 个包全部
  `status: 'declared'`、`domain: 'ark'`，单动作（`decide` / `specify` / `build` /
  `verify` / `accept`）。每个包有输入、输出、检查点（设计稿原文，每 Skill 4 条）、
  AI 任务、人决策点；`blockers` 两条（packs.execute 执行器未接线，阶段 4 联调；
  本地 ark/ 文件读写链路未接线）；`degradation.mode: 'explicit-fail'`；
  `permissions.approval: 'ask'`。
- `webui/src/capabilities/packs/schema.ts`（改）：domain 联合类型加 `'ark'`；
  `CapabilityPack` 加三个可选字段 `aiTasks` / `outputs` / `humanDecisions`
  （承载设计稿要求的 AI 任务、输出、人决策点）。
- `webui/src/capabilities/packs/registry.ts`（改）：仅加 `import { ARK_PACKS }`
  与在 `CAPABILITY_PACKS` 开头展开 `...ARK_PACKS`。
- `webui/src/capabilities/packs/packs.test.ts`（改）：断言改为
  4 wired / 8 declared，declared 列表含 5 个 ark id。
- `webui/src/capabilities/packs/ark.test.ts`（新增，10 个测试）：顺序、
  `validatePack`、注册、declared、检查点原文、人决策点、AI 任务与输出、输入、
  explicit-fail、意图解析且不抢已有包意图。
- `webui/src/locales/*.json`（六份全改）：`packs.ark`（field 四键）与
  `packs.arkDirection/arkRequirements/arkDevelop/arkTest/arkAccept`
  （name/desc/action/degraded/blocker.executor/blocker.files）六语种齐全；
  `arkPanel.*` 76 键六语种齐全。仅新增键，桥上原有内容逐字节无损
  （indent=2 parse+dump 后 diff 仅见新增行与追加块后的闭合括号移位）。
  zh-Hans 的 `arkPanel.mallow` 写成 `Mallow 娃娃`（专名 Mallow 在中文里保留原名
  并加“娃娃”二字），否则与英文值完全相同会触发 `check-i18n.mjs` 的英文泄漏检查。

### 阶段 0/1：文档与模板（`docs/design/ark-skills/`）

- `README.md`：Skill 定义索引（5 个 Skill 的输入/AI 任务/人决策点/输出/检查点，
  与设计稿 §2–§6 一一对应）、文件结构、花圃对接指向 `skillhub-interface.md`、
  诚实边界 §9（7 条）。
- `staleness-rules.md`：烂尾预警唯一真源——7 天提醒 / 14 天警告 / 30 天风险；
  断点续做摘要五项结构；周报结构；选救规则（停滞项目中进度最高，相同取停滞最少，
  无停滞写“本周无停滞项目，不用救”）；Mallow 状态映射表。
- `skillhub-interface.md`：只留接口（提交物 `skill.json` + README + templates；
  `id` 为 `<原 pack id>-template`；花圃须提供的回接口；明确不做的事）。
  花圃本身是 P2 线的活，这里不做。
- `templates/` 共 8 份（落地计划说 7 份 + inbox，实为 8 个文件）：
  `01-direction.md`、`02-requirements.md`、`03-tasks.md`、`04-test-report.md`、
  `05-acceptance.md`、`worklog.md`、`half-done.md`、`inbox.md`。
  模板格式与解析器对齐：worklog 用 `- 字段：值` 行 + `## YYYY-MM-DD` 日段；
  03-tasks 用表头 `编号 | 任务 | 优先级 | 状态 | 预计用时 | 对应需求 | 负责人`。

### 阶段 2：桌面端面板（Coding 模式主面板）

- `webui/src/components/marguerite/ArkPanel.vue`（新增）：三视图（总览/单项目/日志）。
  宿主 prop 快照优先，否则用户自选文件经 FileReader 真实读取解析；
  空状态诚实说明（自动发现 ark/ 目录未接线，选中文件前一直是空的）；
  只读渲染，写回日志未接线（面板明示改 worklog.md 后重新选文件）；
  不调任何后端接口（桌面端没有通用读文件命令，也没有 ark 后端）。
  文案全部走 `useI18n()` + `t('arkPanel.*')`，模板硬编码中文 0 行。
- `webui/src/components/marguerite/ark/arkMarkdown.ts`（新增）：纯函数解析器（无 I/O），
  含 `parseTasks`、`parseWorklog`、`buildProjectSnapshot`、`stalenessTier`、
  `mallowStateFor`、`buildResumeSummary`、`buildWeeklyReport`、`groupArkFiles`、
  `todayItems`、`DEFAULT_THRESHOLDS = { remindDays: 7, warnDays: 14, riskDays: 30 }`。
  关键诚实规则：单任务进行中超过 7 天判 warn（首次出现日期取自日志，取不到不触发，
  不编造）；`lastActive` 取 worklog“最后更新”，缺失取最新 `## 日期`，都没有则未知
  （`idleDays: null`，档位 ok，不编造）；断点续做摘要缺项返回 `''`，由面板渲染
  本地化“未记录”文案，不在解析器里写死中文；验收结论细分 Mallow 态
  （通过→庆祝、有条件通过→完成、不通过→出错；已放弃/已暂缓不映射 Mallow，
  只显示项目状态）。
- `webui/src/components/marguerite/ark/arkMarkdown.test.ts`（新增，17 个测试）：
  阈值边界 6/7/13/14/29/30、单任务超 7 天、空日志不编造日期、任务表/日志解析、
  快照、Mallow 映射、摘要、周报只救一个、分组与忽略文件、今日事项。
- `webui/src/components/marguerite/ArkPanel.test.ts`（新增，8 个测试）：空状态、
  宿主快照渲染、单项目视图与摘要、日志只读、文件读取、未识别文件报错；
  另有“locale files”段：导入六份真实 locale JSON，断言面板所需全部
  `arkPanel.*` 键与 `packs.ark*` 键六语种齐全。挂载用
  `createI18n({ legacy: false, locale: 'zh-Hans', fallbackLocale: 'en', messages })`
  内联最小 messages（McpCatalog.test.ts 的既成模式）。
- `webui/src/components/marguerite/CodingWorkspace.vue`（改，仅两处）：
  `import ArkPanel` + 终端后加 `<ArkPanel data-testid="ark-panel-section" />` 分区。
  改动新增硬编码中文 0 行（原有 12 行命中是桥上已有的过期基线问题，见“遗留”）。

### 阶段 3：App 端辅面板（只读总览）

- `workbench/frontend/src/lib/ark.ts`（新增）：App 端同规则精简实现（解析、档位、
  快照、分组）+ 灵感速记队列（`INBOX_QUEUE_KEY = 'marguerite.ark.inbox.queue.v1'`，
  localStorage；`addInboxNote` / `inboxQueueToMarkdown` 输出 inbox.md 格式行）。
- `workbench/frontend/src/features/ArkPanel.tsx`（新增）：只读总览 + 提醒 + 灵感速记
  （FileReader 读自选文件；未同步条数显示；“复制为 inbox.md”+“标记已同步”手动清空；
  明确写“没有自动同步”）；不调后端接口。
- `workbench/frontend/src/registry.ts`（改，仅三处）：`PanelId` 加 `'ark'`；
  `PANELS` 加方舟面板（`label: '方舟'`，`icon: 'route'`，`group: 'create'`）；
  `panelRegistry` 加 `ark: ArkPanel`。`App.tsx` 无需改动（直接渲染
  `panelRegistry[activePanel]`），未列入推送。

## 跑通的链路

- 桌面端：宿主 prop 快照 → 面板渲染（卡片/档位徽章/今日事项/周报/半成品区）→
  打开单项目（阶段流水线/任务看板/断点续做摘要）→ 切换日志视图（只读渲染 +
  写回未接线说明）。自选文件链路：`<input type="file">` → FileReader →
  `groupArkFiles` → `buildProjectSnapshot` → 渲染；非方舟文件报错并明示，
  不静默丢弃。
- App 端：自选文件 → 解析 → 只读总览 + 档位提醒；灵感速记 → localStorage 队列 →
  复制为 inbox.md 格式 → 手动标记已同步清空。
- Pack 链路：`ARK_PACKS` → `validatePack` 通过 → `registry` 注册 →
  `store.useCapabilityPacks().run()` 对 declared 包返回 `PACK_NOT_WIRED` +
  待接线清单（不假装执行，执行器在阶段 4 联调）。
- i18n 链路：`check-i18n.mjs` 校验通过——六语种全量 key parity、无英文泄漏；
  面板模板硬编码中文 0 行。

## 测试结果（独立试验台，非仓库级）

- 桌面端 vitest：**51/51 通过**（`arkMarkdown.test.ts` 17、`ark.test.ts` 10、
  `packs.test.ts` 16、`ArkPanel.test.ts` 8）。`tsc --noEmit`（strict）0 报错；
  SFC 解析（`@vue/compiler-sfc`）`ArkPanel.vue` 与改动版 `CodingWorkspace.vue`
  均为 0 错误。试验台：vitest 4.1.12、vue 3.5、`@vue/test-utils`、jsdom 26、
  vue-i18n 9.14.5；`npm install` 须加 `--legacy-peer-deps`。
  注意：jsdom 26 的 `File` 没有 `.text()`（真实 Chromium/Tauri 有），两端面板
  均改用 `FileReader` 读文本；测试里 FileReader 回调 + Vue 重渲染需多轮事件循环，
  用轮询 `waitFor`（最多 2 秒）等待。
- App 端试验台：`src/lib/ark.test.ts` **6/6 通过**（档位边界、快照、分组、日期、
  收件箱队列 round-trip、存储键）；`ArkPanel.tsx` + `lib/ark.ts` 的
  `tsc --noEmit`（react-jsx、strict）0 报错。

## 诚实边界与遗留（未编译、未在真机看过、待 Windows / 待 Noah）

1. **未编译、未在真机看过**：仓库级 `typecheck` / `vue-tsc` / 架构守卫、
   `npm run build` 均未跑、不能在本环境跑，须在 Windows 本机完整检出上跑；
   15 态 Mallow 映射只在代码层，未目视验收。
2. **packs.execute 执行器与检查点自动判定待阶段 4 联调**：5 个 ark 包全部
   `declared`，`run()` 返回 `PACK_NOT_WIRED`；检查点目前是定义文本，
   自动判定逻辑未实现。
3. **提醒发送通道未接通**：烂尾预警只在面板内显示档位与周报，没有推送/通知通道；
   发送通道设计与接线不在本次范围。
4. **两端同步机制未设计**：桌面端与 App 端各自读本地文件，没有同步机制；
   App 端灵感速记只存本机 localStorage，须用户手动复制为 inbox.md 再同步。
5. **CJK 棘轮基线已过期（桥上前置问题，非本次新增）**：
   `webui/scripts/i18n-cjk-baseline.json`（2026-11-14 生成）是旧快照，
   桥上 `CodingWorkspace.vue` 12 行、`ModesView.vue` 15 行命中均不在基线内，
   仓库级 `check-i18n.mjs` 的 CJK 部分在桥上已是红的。本次新增文件
   `ArkPanel.vue` 为 0 行，`CodingWorkspace.vue` 改动新增 0 行。
   基线更新须由仓库方在完整检出上跑 `--update-baseline` 重新锁定，
   本次未动基线文件。
6. **ja/fr/de/es 译文为人工翻译，待母语者复核**：`arkPanel.*` 76 键与
   `packs.ark*` 键的日/法/德/西译文由本任务人工撰写，未经母语者复核；
   键齐全性已由测试与 `check-i18n.mjs` 校验通过，语义准确性未验证。
7. **Mallow 15 态与 7 态映射说明**：面板的 Mallow 映射只用 6 个状态
   （工作中/完成/庆祝/出错/思考/未接信号），对应设计稿 staleness-rules 的映射表；
   Mallow 15 态升级（2026-11-30 推送，提交 bc78600）中的其余状态
   （环顾、歪头疑惑、打盹、被摸眯眼笑、得意蹦跳、害羞、打招呼、专注聆听）
   未接入面板，接入方式待阶段 4 或后续任务决定。
8. 本任务未动 `master`，未改 API 契约，未改版本号，未写任何密钥。
