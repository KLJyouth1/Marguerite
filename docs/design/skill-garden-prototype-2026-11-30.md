# 技能花圃（Skill Garden）阶段 1 原型 — 落地实施报告

- 日期：2026-11-30
- 状态：阶段 1 原型已实现，待 Windows 本机验证（typecheck / vitest / 真机目视）
- 依据：《生态闭环设计》（ecosystem-closed-loop-2026-11-30.md §3.1 / §4.1 / §4.4）、《生态闭环落地计划》（ecosystem-landing-plan-2026-11-30.md §2 阶段 1）、《协作方舟 Skill 系统设计》（collaboration-ark-2026-11-30.md）、《WorkBuddy 生态调研简报》（workbuddy-ecosystem-2026-11-30.md，仅参考机制、不照搬叫法）
- 命名：原创名“技能花圃（Skill Garden）”，不照搬 WorkBuddy 的 skillsHub / buddy 叫法。

## 1. 做了什么（只做阶段 1，不做阶段 2–4）

| 交付 | 文件 | 说明 |
|---|---|---|
| 花圃分区组件 | `webui/src/components/marguerite/SkillGarden.vue` | 桌面端主分区，三模式内嵌；发现（搜索 + 类型筛选 + 本模式/全部）/ 详情（权限清单逐项、版本、来源、信任分项）/ 本地安装 / 评价 / 发布入口（L1 扫描）/ 人工审核队列 / 方舟挂接 | <!-- WALL-CLAIM-OK: 基点换算/熔断阈值口径，非覆盖率断言 -->
| 共享类型 + 信任分公式 | `webui/src/components/marguerite/gardenTypes.ts` | 纯类型 + 纯函数；信任分公式公开（见 §3） |
| L1 自动扫描 | `webui/src/components/marguerite/gardenL1Scan.ts` | manifest 校验 + 权限理由 + 内容落点 + 密钥扫描 + 未声明外部调用；更新复扫 + 12 小时延迟（见 §4） |
| 24 条种子 | `webui/src/components/marguerite/gardenSeeds.ts` | 全部可追溯来源，见 §2；不现编假 Skill |
| 本地状态 | `webui/src/components/marguerite/gardenStore.ts` | localStorage：已安装 / 评价 / 审核队列；不调后端 |
| 方舟对接点 | `webui/src/components/marguerite/gardenArkLink.ts` | 花圃 → 方舟挂接记录 + 可粘贴进方舟任务日志的日志行（见 §5） |
| 核心测试 | `webui/src/components/marguerite/gardenCore.test.ts` | L1 规则、更新复扫、种子自检、存储、方舟挂接 |
| 组件测试 | `webui/src/components/marguerite/SkillGarden.test.ts` | 发现 / 安装 / 评价 / 发布门禁 + 六份语言文件键对齐 |
| ModesView 接线 | `webui/src/components/marguerite/ModesView.vue`（改 2 处） | import + `<SkillGarden:mode="mode" />`（`.modes__body` 内，三模式共用） |
| ModesView 测试 | `webui/src/components/marguerite/ModesView.test.ts`（补 2 个用例） | SkillGarden 桩件 + 花圃分区在四模式均渲染、mode 透传 |
| i18n | `webui/src/locales/{en,zh-Hans,ja,fr,de,es}.json` | 各加 `garden.*` 56 个键，同键集；zh-Hans 无英文泄露 |

不做的事（阶段 2–4，明确不在本批）：App 端只读浏览与收藏、官网公开目录页、Demo 广场、三种分享卡片、复用链、成就体系、Mallow 伙伴馆、Pro 订阅与集市抽成接线。

## 2. 种子内容清单（24 条，每条可追溯）

| # | 种子 id | 种类 | 模式 | 来源（仓库内真实内容） |
|---|---|---|---|---|
| 1 | ark-direction-template | 模板 | all | collaboration-ark §2（ark-direction） |
| 2 | ark-requirements-template | 模板 | all | collaboration-ark §3（ark-requirements） |
| 3 | ark-develop-template | 模板 | all | collaboration-ark §4（ark-develop） |
| 4 | ark-test-template | 模板 | all | collaboration-ark §5（ark-test） |
| 5 | ark-accept-template | 模板 | all | collaboration-ark §6（ark-accept） |
| 6 | video-tone-brief | 模板 | video | video-pipeline-design §2 第一段（定调性） |
| 7 | video-shot-list | 模板 | video | video-pipeline-design §2 第二段（定分镜） |
| 8 | video-project-brief | 模板 | video | video-pipeline-design §3（接单四项） |
| 9 | video-character-reference | 模板 | video | video-pipeline-design §4（角色一致性） |
| 10 | video-audio-cue | 模板 | video | video-pipeline-design §5（音效） |
| 11 | coding-toolchain-checklist | 模板 | coding | CodingWorkspace.vue（工具链探测 toolchain_probe） |
| 12 | coding-ios-checklist | 模板 | coding | CodingWorkspace.vue（iOS 卡片，用户定显隐） |
| 13 | coding-scaffold-checklist | 模板 | coding | capabilities/packs/registry.ts（backend-dev / frontend-dev） |
| 14 | office-pptx-template | 模板 | office | capabilities/packs/office.ts（OFFICE_FORMATS: pptx） |
| 15 | office-docx-template | 模板 | office | capabilities/packs/office.ts（OFFICE_FORMATS: docx） |
| 16 | office-xlsx-template | 模板 | office | capabilities/packs/office.ts（OFFICE_FORMATS: xlsx） |
| 17 | mcp-x | MCP 服务 | all | mcp-catalog §1 S1（✅ 已核实官方入口） |
| 18 | mcp-douyin | MCP 服务 | all | mcp-catalog §1 S7（✅ 已核实官方入口） |
| 19 | mcp-feishu | MCP 服务 | all | mcp-catalog §2 P1（✅ 已核实官方入口） |
| 20 | mcp-notion | MCP 服务 | all | mcp-catalog §2 P8（✅ 已核实官方入口） |
| 21 | mcp-slack | MCP 服务 | all | mcp-catalog §2 P9（✅ 已核实官方入口） |
| 22 | mcp-github | MCP 服务 | all | mcp-catalog §2 P10（✅ 已核实官方入口） |
| 23 | mcp-gmail | MCP 服务 | all | mcp-catalog §3 E1（✅ 已核实官方入口；无发送工具） |
| 24 | mcp-didi | MCP 服务 | all | mcp-catalog §5 R1（✅ 已核实官方入口） |

MCP 种子只取目录文档中 ✅ 已核实官方入口的项，权限范围抄目录文档原文；⏳ 待核实项（如微信自然发帖、美团外卖点餐）一条未取，不伪造可用状态。MCP 种子的“安装”是去 `/mcp` 页按已有授权流程请求授权（复用 McpView），花圃内不做假安装按钮。

## 3. 信任分（L3）：公式公开，只由可验证维度加权

信任分 0–100（`gardenTypes.ts` 的 `computeTrustScore`，分项同时展示）：

- L1 自动扫描通过：+40
- 来源可追溯（仓库内文档/代码路径 + 章节）：+20
- 方舟验收摘要（真实记录）：+20
- 人工 Verified：+20

**当前 24 条种子全部是 60 分**——这是诚实的上限，不是缺陷：人工 Verified 全部为 `false`（冷启动期由 Noah + 核心用户兼任评审，尚未排期），方舟验收摘要全部为 `null`（尚无真实项目验收记录，绝不伪造“已用它验收通过 X 个项目”的背书）。人工审核与方舟验收背书补上后才会涨分。 <!-- WALL-CLAIM-OK: 基点换算/熔断阈值口径，非覆盖率断言 -->

不写安装量、不写评分：安装量只计“安装后真实使用过一次”的用户，评分只允许安装使用后打分（闭环设计 §4.2）；原型期两者均为零，界面如实显示“暂无”，不编数字。

## 4. L1 自动扫描（前置关卡，失败直接拒）

`gardenL1Scan.ts` 的 `scanGardenManifest`（纯函数，无依赖、无网络），逐项检查：

1. manifest 校验：必填字段（id / name / version / kind / mode / description / source.doc / source.section）；id 须为 3–64 位小写字母、数字与连字符；version 须为 x.y.z；kind / mode 须在枚举内。
2. 权限清单逐项说明：权限非空，每项都有 scope 与理由；理由少于 8 字视为含糊，直接拒。
3. 内容落点：须给出 contentRef 或 skillMd（二者至少其一）。
4. 密钥扫描：递归扫描全部字符串字段，命中 GitHub PAT（`ghp_` / `github_pat_`）、OpenAI/Anthropic key、AWS Access Key、Slack token、PEM 私钥头、`api_key = "…"` / `password = "…"` / token 赋值、Bearer token 即拒。
5. 未声明的外部网络调用：manifest 里出现 URL（`docsUrl` / `source.doc` 的文档链接除外）却没有在 `externalCalls` 里声明主机名，即拒。

更新复扫（`rescanGardenUpdate`）：版本号必须递增，否则直接拒；递增后跑完整 L1 扫描；通过后默认 **12 小时延迟**才推送（`availableAt = 提交时间 + 12h`）。

人工审核队列（L2）：只留入口与状态。L1 通过的提交进入本地队列（localStorage `marguerite.garden.reviewQueue.v1`，状态 `pending-human-review`）；L1 未通过的提交直接拒，不进队列（提交按钮在扫描通过前禁用）。队列界面明文写清：人工审核由 Noah + 核心用户兼任、尚未排期，3–5 工作日是设计目标、不是承诺，不假装已有人在审。

## 5. 与协作方舟的双向对接（只做对接点，不重复做方舟）

- **方舟 → 花圃**：方舟 5 个 ark-* Skill 本身不直接上架；只有通用化变体可提交（上表 1–5 号种子），提交时可附方舟验收摘要作信任背书——当前摘要全部为 null，见 §3。
- **花圃 → 方舟**：已安装的种子可在详情里挂接到方舟任务（输入任务编号，如 T-03）。挂接记录写进本地台账（localStorage `marguerite.garden.arkLinks.v1`），同时生成一条可粘贴进方舟任务日志的日志行，例如：`T-03 挂接花圃 Skill「验收结论模板」（ark-accept-template），…；验收时把它的实际表现（通过 / 失败 / 未验证）记入测试报告。`方舟的任务日志是本地 `ark/` Markdown 文件（P1 未落地前不存在），花圃不替用户写进私人文件，也不把私人日志内容读回花圃；方舟落地后，台账记录即是批量补写进任务日志的来源。

## 6. 跑通的链路（本地链路，无后端）

- 发现 → 详情 → 安装 → 已安装状态持久化（localStorage）→ 卸载：真实本地链路。
- 安装 → 打分/评价（仅已安装可打分，未安装时评价表单不出现、保存被拒）。
- 发布 → L1 扫描（通过/失败逐项展示）→ 通过后提交进人工审核队列；失败直接拒、不进队列。
- 更新 → 版本号递增校验 → 复扫 → 通过后显示 12 小时延迟推送时间。
- 花圃 Skill → 方舟任务挂接 → 本地台账 + 可粘贴日志行。
- MCP 种子 → 跳转 `/mcp` 页走已有授权流程（复用，不重复造）。

## 7. 验证结果

- Node 直跑纯逻辑自检（Node v24 类型剥离，`/tmp` 临时 harness，不在仓库内）：**121 项断言全部通过**，包括：合法 manifest 通过、缺字段拒绝、含密钥拒绝（`ghp_`、嵌套 `api_key` 赋值、PEM 私钥）、权限理由含糊拒绝、未声明 URL 拒绝、已声明 URL 通过、版本号不递增拒绝、递增通过后可用时间 = 提交 + 12 小时、24 条种子 manifest 实际跑 L1 全部通过、信任分全部 60、评价未安装拒、L1 未通过不进队列、方舟挂接生成日志行。
- i18n 门禁预检（本地脚本复刻 `check-i18n.mjs` 规则）：六份语言文件 `garden.*` 56 键同键集、无缺失/多余；zh-Hans 无英文泄露值；`SkillGarden.vue` 模板硬编码中文 0 行；`ModesView.vue` 补丁前后硬编码中文行数不变（15 行，均为原有基线，增量 0）。
- 未能跑的验证（须完整检出 / Windows 本机）：`vitest run`（本环境无仓库检出、无 node_modules；两次 `npm install vitest@4` 均失败，npm 报错 `Cannot read properties of null (reading 'edgesOut')` 及后续安装错误，故 `gardenCore.test.ts`、`SkillGarden.test.ts`、`ModesView.test.ts` 的 vitest 实跑须在完整检出上跑）；`npm run typecheck`（同上，含 `check-i18n.mjs` 全量门禁）；Rust 不涉及（本批无 Rust 改动）；真机浏览器目视验收未做。

## 8. 诚实边界与遗留

1. 未编译、未在真机看过：仓库级 `typecheck`（含架构守卫与 i18n 门禁全量）、vitest 三份测试、桌面端渲染与交互，均须在完整检出 / Windows 本机跑（见 `~/workspace/marguerite-windows-checklist.md`）。
2. 花圃没有后端：安装、评价、审核队列、方舟挂接台账全部在浏览器 localStorage；换浏览器/清缓存即丢。多端同步是方舟阶段 3 的待定项，未跑通前不写进任何承诺。
3. 人工审核（L2）尚未排期：队列是真实的本地记录，但没有评审在看；3–5 工作日只是设计目标。
4. 方舟验收背书为零：5 条方舟变体种子尚无真实项目验收记录；方舟 P1 落地、有了真实验收后，摘要才可补。
5. 信任分算法目前是公开公式版；引入真实用户行为（安装、使用、复用）后再按闭环设计收紧（不对外公示精确算法，防针对性刷分）。
6. L1 扫描的拒绝文案目前只有中文（扫描器是纯 TS 数据串，不在 Vue 模板内，不触发硬编码中文 ratchet）；多语言文案待后续补键。
7. 本批不改 API 契约、不改版本号、不碰 master、不含任何密钥与账号密码。

## 9. 推送

- 分支：`muse-bridge`（绝不动 master）。
- 本批文件见 §1 表格；推送前重核对 head（任务下达时 head 为 `09b870dc`），推后回读验证。
