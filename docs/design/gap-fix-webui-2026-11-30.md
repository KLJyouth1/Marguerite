# Marguerite 盘点 A 类 webui/文档批 — 修复记录（A1、A2、A3、A6）

- 日期：2026-11-30（UTC 2026-11-29 18:xx）
- 基准：`muse-bridge` 分支头 `b6b06c4e`（McpCatalog 接线）
- 来源：`~/workspace/marguerite-gap-audit/GAP-AUDIT.md` 的 A1、A2、A3、A6
- 状态：**已完成，已推送（`6d5065fa`，2026-11-30 00:44 UTC）。** 原文“未推送、推送仍需 Noah 一句话”是写稿时的状态，已过时（纠错，2026-11-30，核查头 `e6b8157d`）。
- 语言：全程中文。分支只动 `muse-bridge`，不动 `master`。

## 推送文件清单（17 个文件）

| 文件 | 改动 |
|---|---|
| `webui/src/components/marguerite/README.md` | A1：两处过时表述 |
| `webui/src/components/marguerite/McpCatalog.vue` | A2：硬编码中文抽成 `mcp.catalog.*` 键 |
| `webui/src/components/marguerite/McpCatalog.test.ts` | A2 + A3：i18n 挂载、44 项计数、locale 切换、locale 文件键断言 |
| `webui/src/components/marguerite/mcpCatalogData.ts` | A3：12 条 → 44 条 |
| `webui/src/components/marguerite/ModesView.vue` | A6：localStorage 保存/恢复 |
| `webui/src/components/marguerite/ModesView.test.ts` | A6：持久化测试组（5 个） |
| `webui/src/components/marguerite/modesProjectStorage.ts` | A6：新增，存储键与读写 helper |
| `webui/src/components/marguerite/VideoCanvas.vue` | A6：新增 `project-changed` emit |
| `webui/src/components/marguerite/VideoCanvas.test.ts` | A6：3 个新测试 + 1 处既有类型 cast 补全 |
| `webui/src/views/McpView.test.ts` | A2 + A3 连带更新（mock 下按钮文案变键、12→44 项、社交 2→10 项） |
| `webui/src/locales/en.json` | A2：加 `mcp.catalog`（25 键） |
| `webui/src/locales/zh-Hans.json` | A2：加 `mcp.catalog`（25 键） |
| `webui/src/locales/ja.json` | A2：`mcp.page` 补 3 键 + `mcp.catalog`（25 键） |
| `webui/src/locales/fr.json` | A2：同上 |
| `webui/src/locales/de.json` | A2：同上 |
| `webui/src/locales/es.json` | A2：同上 |
| `docs/design/gap-fix-webui-2026-11-30.md` | 本文件（推送用副本） |

## A1. README 两处过时表述（纯文档）

- `:16`“`ModesView.vue` 尚未注册……这是下一步”→ 改为已接线：`71878a1b`，`/modes/:mode?`，Work 组，`navOrder 37.6`，左侧导航由路由 meta 驱动；补丁版含 `initialMode` prop，`ModesView.test.ts` 11 个测试。
- `:27`“下一步……再做路由接线”→ 改为“路由接线已完成；下一步在完整检出上跑 `npm run typecheck` 与 `npm run test:unit`（仓库级尚未跑过，见 Windows 清单），再做架构守卫”。
- 其余一字未动。

## A2. McpCatalog i18n 补齐

- `mcp.page.catalogTitle / catalogHint / catalogRequestRecorded`：ja/fr/de/es 各补 3 键（翻译 3 条短文案），位置与 en/zh-Hans 一致（`mcp.page` 末尾，`retryCall` 之后）。
  - 注意：四文件里已有的 `catalogTitle` 是另一个 provider 键（ja `"プロバイダーを追加"` 等），与 `mcp.page.catalogTitle` 无关，未动；测试里专门断言了这一点。
- `McpCatalog.vue` 硬编码中文全部抽成 `mcp.catalog.*` 键（25 个：标题、说明、筛选/搜索、汇总、6 个分类标签、3 个地区标签、3 个状态徽标、权限/认证标签、待核实提示、官方文档、请求授权、暂不可连接、空态、页脚），en/zh-Hans/ja/fr/de/es 六文件同步。
  - 组件用 `useI18n()`（与 McpView 同一写法）；缺键有英文 fallback，不会崩。
  - 页脚的 `AUTHORIZATION-FLOW.md` 文件名改用 `{file}` 占位符传入（不再是 `<code>` 元素），文案不变。
  - 服务名 / 描述 / 权限范围仍是中文硬编码（在 `mcpCatalogData.ts` 的数据里，留待后续 i18n，见 A3 说明）。
- 测试（`McpCatalog.test.ts`）：挂载改走 `createI18n`（zh-Hans 默认 + en）；新增“切换 locale 后标题与筛选标签变化”断言；新增 locale 文件块：六文件逐一断言 3 个 `mcp.page` 键 + 25 个 `mcp.catalog` 键齐全。
- 连带更新 `McpView.test.ts`：该文件 mock `vue-i18n` 使 `t()` 返回键本身，且挂载真实 McpCatalog——按钮文案断言改成键（`mcp.catalog.requestAuthorization`、`mcp.catalog.notConnectable`），社交筛选断言改成 `mcp.catalog.categorySocial`。

## A3. 组件数据扩到 44 条

- `mcpCatalogData.ts` 的 `DEFAULT_ITEMS` 从 12 条扩到 44 条，与 `docs/design/mcp-catalog-2026-11-29.md` 逐项一致：社交 S1–S10、办公 P1–P12、邮箱 E1–E4、外卖 F1–F9、出行 R1–R7、内置 L1–L2（含 `local-skill-router`，office 类、内置地区）。
- 计数核对：25 已核实 / 7 指南 / 12 待核实，与文档总表一致。
- 12 项“待核实”全部保持 `status: 'pending'`、无 `docsUrl`、渲染为禁用态，不得写成可连接；测试断言了 12 项待核实全部禁用、无文档链接、无“请求授权”按钮。
- 既有 12 条的 id 与内容未变，只有一处按文档纠正：旧 `instagram` 条目（“Instagram / Facebook（自然发帖）”）改为文档 S3（“Meta — Facebook / Instagram / Threads（自然发帖）”，id `meta-natural`），测试期望同步更新。
- 地区处理：TikTok（美/中）与“其他 IMAP 邮箱”（通用）用 `region: 'global'`，在中美筛选下都出现；Zomato 地区写“美国 / 印度”。
- `docsUrl` 只在文档给出官方入口时才填；待核实项一律不填（与既有 DoorDash/Lyft 做法一致）。百度/腾讯地图的端点去掉 `?ak=<AK>` / `?key=<KEY>` 占位，只留干净端点（Key 放在 `auth` 字段里说明）。

## A6. VideoCanvas 项目持久化（最小方案）

- `VideoCanvas.vue`：新增 `project-changed` emit——`nodes`/`links` 变化时发一份 plain copy 快照（`{ nodes, links }`，与 props 复制同样的“不用 structuredClone”做法）。无 `immediate`：挂载时不发，避免种子项目覆盖已存项目。
- 新增 `modesProjectStorage.ts`：键 `marguerite.modes.project.v1`（注明版本）；`loadStoredProject()`（JSON 非法 / 形状不对 → null，永不抛错）、`saveStoredProject()`（plain copy 写入，存储不可用时静默跳过）。
- `ModesView.vue`：setup 时读一次，传给 VideoCanvas 作 `initialNodes`/`initialLinks`（无存档时传 `undefined`，画布用种子项目）；`project-changed` 触发 300ms 防抖写；卸载时把待写内容同步刷掉，不丢弃。
- 诚实边界：localStorage only——没有云同步、没有文件级持久化（进 workspace 是后续项）；多标签页同时编辑会互相覆盖，不承诺。
- 测试：
  - `VideoCanvas.test.ts` +3：挂载不发 `project-changed`；建连线后发快照；加节点后发快照。
  - `ModesView.test.ts` +5：恢复存档进画布；非法 JSON 回退种子；形状错误回退种子；300ms 防抖写（含 299ms 未写、300ms 已写）；卸载时刷掉待写。
  - 另修一处既有测试的类型 cast 缺失（`regenerateShot` 不在 cast 类型里，vue-tsc 报错；测试行为未变）。

## 未动清单

- 不动 `master`；不碰官网视频与雏菊动效；不提黑色小屋。
- 不动 `sharedRoutes.ts`、McpView.vue、DollCompanion、CodingWorkspace、OfficeStudio。
- 不动 `mcpCatalogData.ts` 以外的数据文件；不改授权流程本身（“请求授权”仍只发事件）。
- locale 文件除新增键外其余字节未动（diff 核对：en/zh-Hans 各 +27 行，ja/fr/de/es 各 +32 行，均为加法与逗号）。
- `tokens.ts` 未改动，不在推送清单里。

## 验证结果（已跑，独立 harness /tmp/gap-webui-harness）

- 环境：Vue 3.5.13、vitest 3.0.5、@vue/test-utils 2.5.1、jsdom、vue-i18n 9.14.5（复用 /tmp/mcp-harness 的 node_modules；DollCompanion/CodingWorkspace/OfficeStudio 仅作 harness 占位，从分支只读取回，未改动）。
- **vitest 58/58 通过**：McpCatalog.test.ts 11、ModesView.test.ts 16、VideoCanvas.test.ts 25、McpView.test.ts 6。用的全部是待推送的精确文件。
- **vue-tsc --noEmit 0 报错**（harness 内文件级，TypeScript 5.6.3、vue-tsc 2.1.10，11 个文件）。
- locale 六文件 JSON 解析通过；`mcp.page` 3 键与 `mcp.catalog` 25 键逐文件核对齐全；`mcpCatalogData.ts` 计数 44 = 25 + 7 + 12，与文档总表一致。
- SFC 编译：三处改动的组件均在 vitest 挂载中正常编译渲染（McpCatalog、ModesView、VideoCanvas）。

## 推送后在完整检出上跑的验证（Windows 清单已涵盖，见 marguerite-windows-checklist.md）

```bash
npm run typecheck
npm run test:unit -- src/components/marguerite/McpCatalog.test.ts src/components/marguerite/ModesView.test.ts src/components/marguerite/VideoCanvas.test.ts src/views/McpView.test.ts
npm run test:unit -- src/components/marguerite/
# 架构守卫（路由未动，本次不触发；locale 与组件改动按仓库约定跑）
```

- 全量门禁 `scripts/verify.sh --clean --release` 仍未跑过（约 65 分钟），不要把本次当作“全绿”。
- McpView.test.ts 依赖的 `vi.mock('vue-i18n')` 与 `@/stores/rpc`、`@/composables/useConfirm` mock 均未动；本次只改了它对 McpCatalog 渲染文案的断言。
