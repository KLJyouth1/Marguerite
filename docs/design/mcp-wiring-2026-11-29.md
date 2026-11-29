# McpCatalog 接入 McpView — 接线方案（2026-11-29，muse-bridge）

状态：已准备好，**尚未推送**。推送由父级决定。
语言：全程中文。分支只动 `muse-bridge`，不动 `master`。

## 1. 方案：McpView 内新增第 ⑤ 分区（不另开路由、不改导航）

McpView.vue（1116 行，分支头 `71878a1b` 实测读完）目前没有页签，
四个分区纵向堆叠：① 已配置服务器（表格 + 搜索/筛选 + 探测/开关/编辑）、
② 新增/编辑表单（条件渲染）、③ 插件声明的 MCP 进程、④ 工具清单。
左侧导航与路由由 `sharedRoutes.ts` 的 route meta 驱动，与本次无关。

目录以 **第 ⑤ 分区“预置服务目录”** 接在 ④ 工具清单之后，沿用同一个
`.mcp-card` 样式与结构。选择分区而不是页签/独立路由的理由：

- 改动最小：不需要把现有四个分区重构成页签面板，不动路由与导航，
  不触碰服务器列表、探测、开关、插件启停、工具调用的任何一行逻辑。
- 语义对位：目录是“只浏览的发现页”，不是一台服务器；放在运行态分区
  之后，恰好是“先看已配置的、再看还能配什么”的顺序。
- 命名无冲突：McpView 已有一个后端 `catalog`（`mcp.servers.list.catalog`，
  DSN 需求表）与 `McpCatalogEntry` 接口；新组件名 `McpCatalog` 与之不同，
  补丁里用注释写明了两者无关。

## 2. 改动点（7 个文件，完整文件见本目录）

| 文件 | 改动 |
|---|---|
| `webui/src/views/McpView.vue`（补丁版） | 只加 25 行、删 0 行：导入 `McpCatalog`；第 ⑤ 分区（标题 + 说明 + 请求记录提示 + `<McpCatalog @request-authorization="onCatalogAuthorizationRequest" />`）；`catalogNotice` ref 与处理函数。 |
| `webui/src/views/McpView.test.ts`（新增） | 6 个测试：既有分区仍在、目录分区渲染且在工具分区之后、请求授权只记提示（无 RPC 调用、无“已授权”字样）、待核实项禁用、目录筛选在 McpView 内仍工作。 |
| `webui/src/components/marguerite/McpCatalog.vue`（补丁版） | 编译修复，见第 3 节。模板与样式与已推送版一字未动。 |
| `webui/src/components/marguerite/mcpCatalogData.ts`（新增） | 从 McpCatalog.vue 拆出的类型与 `DEFAULT_ITEMS`（12 项，内容逐字不变）。 |
| `webui/src/components/marguerite/McpCatalog.test.ts`（新增） | 7 个测试：默认 12 项与计数（已核实 9 / 指南 0 / 待核实 3）、分类/地区筛选、搜索与空态、待核实项禁用且无文档链接、请求授权只发事件、自定义 `items` prop。 |
| `webui/src/locales/en.json`（补丁版） | 只加 3 个键：`mcp.page.catalogTitle` / `catalogHint` / `catalogRequestRecorded`。其余字节未动。 |
| `webui/src/locales/zh-Hans.json`（补丁版） | 同上，3 个键的中文版。其余字节未动。 |

### 新增 i18n 键（`en.json` 为 schema，`zh-Hans.json` 同步）

- `catalogTitle`：en "Preconfigured service catalog" / zh "预置服务目录"
- `catalogHint`：说明目录是 2026-11-29 的核查记录；“已核实”表示找到了官方入口；“待核实”表示没有官方入口——暂不可连接，也绝不会显示为已授权。
- `catalogRequestRecorded`：en "Authorization request for {id} recorded. The authorization flow is not wired yet: nothing was sent to the service and no authorization state changed. See docs/design/mcp-authorization-flow-2026-11-29.md." / zh 对应译文。

ja/fr/de/es 未加：`fallbackLocale` 是 en，缺键会回退到英文，这是仓库既有行为，
不是本次引入的缺口；如需补全，在完整检出上按既有流程逐语言补。

### “请求授权”的诚实行文（未伪造）

- McpCatalog 的“请求授权”按钮只发出 `request-authorization` 事件，
  不执行授权、不发起网络请求——这是已推送组件的原有行为，原样保留。
- McpView 的处理函数 `onCatalogAuthorizationRequest` 只做一件事：
  把 `t('mcp.page.catalogRequestRecorded', { id })` 显示为分区内提示，
  文案明确写着“授权流程尚未接线：未向该服务发送任何请求，授权状态也没有变化”。
- 待核实项的按钮在组件内就是禁用态（`暂不可连接`），接线后仍是禁用态。
- 真正的授权流程（授权卡、分权限勾选、官方授权页跳转、撤销）按
  `docs/design/mcp-authorization-flow-2026-11-29.md` 另行接线，不在本次范围。

## 3. 接线前发现并修复的真缺陷：已推送的 McpCatalog.vue 编译不过

已推送版（`59d1acbc`）的 `<script setup>` 里有两处编译错误，
此前 staging 只做过 parse 检查，没做过 compile，漏掉了：

1. `export const DEFAULT_ITEMS` —— `<script setup>` 不能含 ES module 导出。
2. `withDefaults(defineProps(...), { items: () => DEFAULT_ITEMS })` ——
   `defineProps()` 不能引用本地声明的变量（会被提升到 setup() 之外）。

修复（最小正确做法）：把类型与 `DEFAULT_ITEMS` 原样移到新文件
`mcpCatalogData.ts`（纯数据 + 类型，无 Vue 依赖），组件改为
`import { DEFAULT_ITEMS, type ... } from './mcpCatalogData'`。
模板与样式一字未动，12 项默认数据内容逐字未动（已逐项核对 id）。
这意味着：**此前推送的 McpCatalog.vue 在仓库里是编不过的**，
本次推送必须带上这个修复，否则接线后的页面也编不过。

## 4. 未动清单

- McpView 既有四个分区、全部 RPC 方法（`mcp.servers.list/add/update/remove/setEnabled/probe`、
  `mcp.tools.list`、`plugins.mcp.list/start/stop/call`）、表单、sessionStorage 持久化、
  DSN 待配置逻辑、工具展示预算：**一行未动**（diff 核对：McpView.vue 只加 25 行、删 0 行）。
- `sharedRoutes.ts`、左侧导航、路由：未动（目录在 McpView 内，不需要新路由）。
- 官网、视频、雏菊动效：未动。本次不提黑色小屋。
- `McpCatalog.vue` 的文案、筛选逻辑、状态徽标、默认数据内容：未动。
  唯一例外是第 3 节的编译修复。
- McpCatalog.vue 仍是中文硬编码文案（与已推送版一致），没有改成 i18n：
  i18n 化是后续工作，不在本次范围；McpView 壳子的新文案已走 `t()`。

## 5. 已验证（独立 harness，2026-11-29）

环境：Vue 3.5.13、vitest 3.0.5、@vue/test-utils 2.5.1、jsdom、
vue-i18n 9、TypeScript 5.6.3、vue-tsc 2.1.10；harness 在 `/tmp/mcp-harness`
（Vue/Vitest 均为现装；网关用 mock，Icon/EmptyState/ControlSwitch 用惰性 stub，
McpCatalog 用真实组件）。

- **测试 13/13 通过**：`McpCatalog.test.ts` 7 个 + `McpView.test.ts` 6 个，
  用待推送的精确文件跑的。McpView 测试中断言了“请求授权后 RPC 调用次数为 0”。
- **SFC 编译**：`@vue/compiler-sfc` 的 `compileScript` 对补丁版 McpCatalog.vue
  与 McpView.vue 均通过（修复前 McpCatalog.vue 有上述两处编译错误）。
- **vue-tsc（harness 内，文件级）**：对 `McpCatalog.vue`、`McpView.vue`、
  `mcpCatalogData.ts` 三个文件 0 报错。注意：harness 的 rpc/confirm stub
  是按真实签名手写的泛型版；仓库级 `npm run typecheck` 仍须在完整检出上跑。
- **Diff 核对**：McpView.vue 只加 25 行、删 0 行；McpCatalog.vue 模板+样式与
  已推送版逐字相同；en.json / zh-Hans.json 各只加 3 个键、其余字节未动。

## 6. 推送后验证（完整检出上，记入 Windows 清单）

按 Noah 2026-11-30 的交代：本地验证不卡进度，写成清单最后和安装包一起交。
本次接线对应的清单项：

```bash
npm run typecheck
npm run test:unit -- src/components/marguerite/McpCatalog.test.ts src/views/McpView.test.ts
npm run test:unit -- src/components/marguerite/ src/views/McpView.test.ts
# 再按仓库约定跑架构守卫（McpView / locales 改动触发的那一项）
```

另须人工核对：进 `/mcp` 页面，滚动到底部确认第 ⑤ 分区出现；
点一台已核实服务的“请求授权”，确认只出现诚实提示、页面不跳授权、
服务器列表与探测不受影响；切到英文 locale，确认三个新键回退/显示正常。
全量门禁 `scripts/verify.sh` 仍未跑过，不把这次接线说成“全绿”。

## 7. 推送方式（父级操作）

分支 `muse-bridge`（不动 `master`），基底 `71878a1b`；
用 `github push-files` + NUL 分隔路径清单推 7 个文件，按 snapshot-push 流程
记录同步记录并回读新提交头确认。文件清单：

```
webui/src/views/McpView.vue
webui/src/views/McpView.test.ts
webui/src/components/marguerite/McpCatalog.vue
webui/src/components/marguerite/mcpCatalogData.ts
webui/src/components/marguerite/McpCatalog.test.ts
webui/src/locales/en.json
webui/src/locales/zh-Hans.json
```
