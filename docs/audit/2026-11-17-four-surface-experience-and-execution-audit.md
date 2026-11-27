# 2026-11-17 四端体验与任务执行阻塞审计（静态只读 + 竞品/OSS 对照）

调查人：软件开发专家团 · 调研员
模式：**只读静态审计**。本轮不修改任何源码/配置/基线/依赖，不 commit，不 clone/安装 OSS，不跑 cargo/verify.sh/npm build，不做真机浏览器交互验证。

---

## 0. 调查目标与范围

**目标**：找出工作台桌面端、官网、个人中心、官网后台、APP 五个面中**影响任务执行与生产**的问题；覆盖 11(+1) 类任务的执行可视化；对照竞品与高星 OSS 给出可采纳方案；定位「处理速度与准确率不高」的可测瓶颈与现有量具。

**交付边界**：
- 本文＝静态侧 + 竞品/OSS 侧。
- 真机运行侧由测试工程师的 `docs/audit/2026-11-17-runtime-interaction-audit.md` 承担。**注意：该文件 `git ls-files` 命中 0（本机未跟踪）**，其中结论本文只引用不复制，并在 §12 标出两条与本审计的冲突点。

**证据档位约定**（每条结论都标）：
- **E2 实测**＝本轮亲自跑过的只读命令输出＋真实退出码（管道不吞退出码，按 AGENTS.md §8 用 `set -o pipefail` 或重定向取码）。
- **E1 静态**＝本文作者亲自 Read/Grep 过的 path:line。
- **E0 推断**＝写明推断链与待验证命令。
- **不可评**＝缺前提，写明缺什么。

---

## 1. 覆盖矩阵（四端 + 11 族）

| 面 | 位置 | 本轮结论 | 档位 |
|---|---|---|---|
| 桌面端 WebUI | `webui/`（Vue3，唯一前端） | 12 任务族逐族过；发现 5 类系统性可视化缺口 + 导航收敛为 4 条 + 事件契约断裂 | E1/E2 |
| 桌壳 | `gui/src-tauri` | 纯壳；bundle targets 仅 `msi`/`nsis` | E1 `tauri.conf.json:74-77` |
| 官网 | `website/` 15 html + 8 js + 4 json + 2 css | 0 文件级死链；**英文站仅 1 个 22 行跳转壳**；两套价目并存；档位表缺设备维度宣称 | E1/E2 |
| 个人中心 | `server/app/account_static/`（430 行） | 30 个接口后端全部有路由；含移动断点与空/错/载态 | E1 |
| 官网后台 | `server/app/admin_static/`（外壳 181 行 + admin.js） | 60+ 接口均有路由；**危险操作确认仅部分覆盖**；单口令鉴权 | E1 |
| **APP** | — | **不存在原生 App**；扫描命中 0，详见 §9-D | **E2** |

| 任务族 | 入口 | 接通 | 执行可视化 | 结果落地 | 档位 |
|---|---|---|---|---|---|
| 3D | `/island`(Extras 折叠)、`/island-game`、`/device-twin` | 有 3D 引擎 + 诚实降级 | 弱（无进度/取消/重试） | 有 | E1 |
| 图片生成 | `/studio` 生成节点 | 通 | 中（有 status/失败码/重试，无百分比） | 有 | E1 |
| 图片编辑分层 | `/design`（DesignLayerTree） | 通 | 弱 | 有 | E1 |
| 设计稿 | `/design` | 通 | 弱 | 有（export.ts） | E1 |
| 鼠标集群(多光标) | `/design` presence | **走轮询非 WS** | 有渲染无实时保证 | — | E1 |
| 无限画布 | `/design` + `/studio` **两套视口实现** | 通 | — | 有 | E1 |
| 工作流 | `/studio` 6 节点线性列表 | **Rust 引擎零消费者** | 极弱（无 DAG） | — | **E2** |
| 导演台 | `/studio` | 通 | **零运行态** | 有 | E1 |
| 场务 | `/studio` tabStage「虚拟场务」 | 通 | **零运行态** | 有 | E1 |
| PPT | `/capabilities-hub` → OfficeWorkbench | 通 | 弱（仅 elapsedMs） | 有 | E1 |
| Word | 同上 | 通 | 弱 | 有 | E1 |
| 电脑操作 | `/computer-use`（无 nav） | 通（含 stop） | 弱 | 有 | E1 |

---

## 2. P0 台账（可直接派施工单）

### P0-1 任务终态事件被静默拍平 —— 全族「面板恒空/状态不更新」共同根因
- **面/位置**：`core/src/gateway/events.rs:61-75`（顶层白名单）↔ `webui/src/composables/useSessionListSubscription.ts:106-117`（订阅点）↔ `pyengine/src/opensquilla/gateway/task_runtime.py:4534` + `pyengine/src/opensquilla/session/models.py:65-71`（发射点）
- **现象**：侧车用 `f"task.{status.value}"` 发终态；`AgentTaskStatus` 实测取值含 `succeeded/failed/cancelled/timeout/abandoned`。白名单**只放行** `sessions.changed / task.queued / task.running / session.epoch_changed` + 6 个 approval 名。故 `task.succeeded/failed/cancelled/timeout` 经 `events.rs:83 → 93` 的兜底臂落为 `session.event.status`。前端逐字订阅的正是 `task.failed` 等四名（已亲自读过 106-117 行）。
- **影响**：任务成功/失败/取消/超时**永不推送**到会话列表与运行态卡片；界面只能靠轮询或用户手动刷新兜底，直接命中用户说的「处理速度慢、看起来没反应」。这是**跨族**阻塞，不是单族缺陷。
- **复现命令**：
  `grep -n "PYENGINE_TOP_LEVEL_EVENTS" -A14 core/src/gateway/events.rs`
  `grep -n "task\.\(failed\|succeeded\|timeout\|cancelled\)" webui/src/composables/useSessionListSubscription.ts`
  `grep -n 'f"task\.{status.value}"' pyengine/src/opensquilla/gateway/task_runtime.py`
- **严重度** Critical｜**工作量** S｜**需用户拍板** 否
- **建议修法**：把 4-5 个终态名补进 `PYENGINE_TOP_LEVEL_EVENTS`；同时见 P0-2 修守卫，否则下次改名仍漏。

### P0-2 跨语言守卫只扫 2 个订阅文件 —— P0-1 反复复发的结构性原因
- **位置**：`core/src/gateway/events.rs:237-243`
- **现象**：`WEBUI_SUBSCRIPTIONS` 由 `include_str!` 拼成，**只含** `useChatRpcSubscriptions.ts` + `useChatApprovals.ts`。注释自己写明「守卫集合必须覆盖所有真实订阅文件」，但 `useSessionListSubscription.ts`、`FleetView.vue`、`useCronJobs.ts`、`useActiveMode.ts` 等订阅点都不在集合内（边界：注释声称「覆盖所有」是目标而非实测结论；实际仅覆盖这 2 个文件，其余订阅点未覆盖）。`grep -n "task\.failed" core/src/gateway/events.rs` **命中 0**。
- **影响**：守卫对「前端订阅了但白名单没有」的缺口方向性失明 ⇒ 债务能长期不报红。
- **严重度** Critical｜**工作量** M｜建议：把守卫改为扫全 `webui/src` 的 `rpc.on('...')` 字面量集合，或至少补齐 include 列表并加自测。

### P0-3 桌面左栏只渲染 4 条硬编码入口，30 条 `nav:'primary'` 路由在侧栏不可见
- **位置**：`webui/src/router/nav.ts:134` `PRIMARY_RAIL_PATHS = ['/sessions','/task','/artifacts','/market']`；`webui/src/App.vue:77`（模板只 `v-for="item in primaryRail"`）；`webui/src/App.vue:922` `const { bottomRoutes, primaryRail } = useNavigation()`
- **实测**：`sharedRoutes.ts` 中带 `nav: 'primary'` 的路由 **34 条**（本轮 grep 列表）。`groupedNav`/`workNav` 的全部消费者只有 `webui/src/components/CommandPalette.vue:101,271,321` —— **App.vue 未取用**。
- **影响**：用户点名的任务族入口 `/studio`(导演台+场务)、`/design`(设计稿/分层/多光标/无限画布)、`/computer-use`(电脑操作)、`/fleet`(模型舰队)、`/island`(3D) **全部无侧栏常驻入口**，只能靠 Cmd+K 命令面板找到。对「用户在使用的交互和功能设计的欠缺」这是最直接的诊断。
- **复现**：`grep -c "nav: 'primary'" webui/src/router/sharedRoutes.ts`；`grep -rn "groupedNav\|workNav" webui/src --include=*.vue`
- **严重度** Critical（可达性）｜**工作量** M｜**需用户拍板** 是（rail 收敛是有意决策，见 primaryRail.test.ts；扩展条目属产品裁决）
- **建议修法**：对照竞品做法（§10：Qoder 0.4.9「侧栏自定义：调整导航入口位置和顺序，不常用的收进『更多』」）把硬编码白名单改成**用户可配置的 rail + 「更多」溢出**，而不是新增第 5、6 条常量。

### P0-4 `/graph` 是完全的导航孤儿（侧栏与命令面板都不出现）
- **位置**：`webui/src/router/sharedRoutes.ts:154` —— `meta: { title:'Graph', icon:'gitBranch', platforms:[...] }`，**既无 `group` 也无 `nav`**。
- **判定链**：`nav.ts:217` `if (meta.group === undefined) continue` ⇒ 不进任何分组；`getWorkNavigationSection`（`nav.ts:162-171`）要求 `meta.nav==='primary'` ⇒ 不取；`PRIMARY_RAIL_PATHS` 不含 ⇒ 不取。CommandPalette 的两个来源（`workNav` + `groupedNav`）因此都拿不到它。
- **影响**：知识图谱页只剩「设置→扩展 CTA 直达」一条路；直接 URL 之外的可达性为 0。
- **严重度** High｜**工作量** S｜建议：补 `group` + `navOrder`，并加一条守卫断言「views 内每个已注册路由必须至少被一个导航面取到」。

### P0-5 「工作流」族：Rust 引擎已实现但零消费者，前端只有 6 节点线性列表
- **实测**：`grep -c "workflow" core/src/gateway/methods.rs` = **0**；`grep -rn "WorkflowEngine" core/src --include=*.rs | grep -v "^core/src/workflow/"` = **空**。`core/src/workflow/mod.rs:1-130` 确有 `WorkflowSpec/WorkflowEngine/fanout_plan` 实现，`WorkflowEngine::new()` 仅出现在模块内自测（约 L292）。
- **前端**：`webui/src/studio/components/StudioWorkflowPanel.vue:21-28,37-44` —— LABEL 固定 6 个 kind（script/shot/prompt/generate/asset/canvas），`<ol>` 线性渲染，**无连线、无增删改、无坐标**。`studio/model.ts:827-831` 与 `pyengine/.../gateway/studio.py`（约 L244）都归一化了 `nodes`/`edges`，但 **edges 无任何 UI 消费者**。
- **台账自证**：`scripts/wiring-baseline.json:5-9` 把 `workflow` 列入 `D_orphan_rust_modules`；`pyengine/.../data/plugin_adaptation.json`（约 L252）明记「旧 Workflow/Ralph 仅测试保留，生产未启用；无 `workflow.*` 公共 RPC」。
- **影响**：用户点名「工作流」并要求可视化，现状是**三态中的「已实现、未接通」**；对外任何「支持工作流编排」的宣称都不成立。
- **严重度** Critical｜**工作量** L｜**需用户拍板** 是（是接通 Rust 引擎、还是采纳 OSS 编排器，见 §11）

### P0-6 多人协作与「鼠标集群」走轮询而非事件通道；design 面另起一套 HTTP 传输
- **位置**：`webui/src/design/sync.ts:2,9,12` —— 注释逐字：「一条 op 提交队列 + 一条长轮询拉取 + 一条 presence 心跳」「presence：变化驱动 + 5s 心跳；全员 presence 按 **2.5s 轮询**（独处时退到 **8s**）」「presence 走轮询而非 WS」（并点名受 `gateway/middleware.py` 的 `RateLimitMiddleware` 影响）。`webui/src/design/api.ts:65-123` 全用裸 `fetch` POST，**不走网关 RPC**。
- **影响**：多光标最坏 2.5-8s 才更新 ⇒ 真机表现为「冻结/落后」（测试工程师 P1-4 的静态解释）。同时 design 是**第二个传输栈**，与 `stores/rpc.ts` 的 WS 重连/排队/`waitForConnection`（L312-336）语义不通，断网与重连行为与其他族不一致。
- **严重度** High｜**工作量** L（统一到 WS）或 S（先放宽 presence 周期 + 明确 UI 提示）

### P0-7 五个旧视图无任何路由指向（双轨与误判风险）
- **实测命令**：对 `find views -name "*.vue"` 逐个 basename 在 `router/*.ts` grep，无引用者：
  `views/ChannelsView.vue`、`views/OverviewView.vue`、`views/SandboxView.vue`、`views/SkillsView.vue`、`views/UsageView.vue`（另 `views/market/MarketProductCard.vue`、`MarketProductDetail.vue` 是 MarketShell 的子组件，非孤儿）。
- **判定**：`/overview`、`/usage` 现由 `OverviewHubView` 承载（`sharedRoutes.ts:108-109`），`/skills`、`/channels` 由 `SkillsChannelsHubView` 承载 —— 旧视图是**未删除的上一代实现**；`SandboxView.vue` 则是彻底孤儿（沙箱能力现由 ApprovalCard/ChatComposerRunMode 承载）。
- **补充规模**：`webui/src/views` 实测 **130 个文件 = 59 .vue + 64 .ts + 7 tmp**（项目经理给的 102 为不同口径；`.tmp` 7 个是应清产物）。
- **严重度** Medium｜**工作量** S｜建议：删除或显式标注为 legacy；加「孤儿视图」守卫。

### P0-8 11 族执行可视化存在**三项系统性缺失**：进度百分比、耗时、统一取消
逐族取证（本人读过的关键行）：

| 族 | 百分比 | 耗时 | 取消 | 证据 |
|---|---|---|---|---|
| 图片生成/studio | 无 | 仅显示 `lastRunAt` 时分秒，非耗时 | 无 | `StudioWorkflowPanel.vue:41-42` |
| 导演台/场务 | 无 | 无 | 无 | `StudioStagePanel.vue` 全篇为相机/DOF/灯光/blocking 参数编辑（约 L111-344），无运行态块 |
| PPT/Word | 无 | **有** | 无 | `OfficeWorkbench.vue:322`（`elapsedMs`）；L19-21/L48-49/L71-72 的「步骤」是**用户操作引导**，非任务进度 |
| 电脑操作 | 无 | 无 | **有** | `ComputerUseView.vue:190`(`desktop.stop`)、L363-385 失败原因含 `VISION_UNAVAILABLE` 专文案 |
| 蜂群/fleet | 无 | 无 | 无 | `FleetView.vue:276,299` 只有 `fleet.list/route`；L312-314 订阅 `models.changed/agent.started/agent.stopped` —— 这三名在 `core/src/events/envelope.rs` 的线名全集（L104-131）中**不存在**，属死订阅，故不会推进度 |
| 设计稿/分层 | 无 | 无 | 无（`NumField.vue` 的 cancel 是输入撤销） | `design/store.ts:871-874` 有版本快照；`DesignParticipants.vue:51-52,126` 有 pause/resume/takeover/terminate |
| 长任务(通用) | 无 | 无 | 以 pause/abandon 代 | `TaskWorkspaceView.vue:169-197`；后端 `long_running.*`/`tasks.checkpoint.*` 已在 `core/src/gateway/methods.rs:622-625` 注册 |

- **影响**：studio 数据模型 `model.ts:247` **已有 `progress` 字段**但界面不渲染 ⇒ 属「有数据、缺 UI」的 S 级修补。长任务侧最完整（断点续跑 5 按钮 + 失败区分），可作为其他族补齐可视化的**参照实现**。
- **严重度** Critical（用户点名的核心诉求）｜**工作量** M（统一一个 `TaskRunPanel` 原语：百分比/耗时/取消/失败原因四槽）

### P0-9 官网档位导出物缺「设备上限」维度，而后端与个人中心都在真实执行它
- **实测**：`website/license-tiers.json` 五个档位对象字段集为 `token_quota/rpm/max_concurrency/allowed_models/asset_visibility/channel_scope/key_limit`（L41-49、L86-98、L137-150、L185-197、L232-244），**均无 `max_devices` / `device_limit_policy`**。
- **对侧**：`server/app/desktop_license.py:244-246` 真实执行 `plan.max_devices` 与 `device_limit_policy`；个人中心 `account_static/index.html:345-347` 渲染「设备上限/超限处置」。
- **影响**：用户在官网看不到、在个人中心突然遇到 ⇒ 购买预期与执行不一致，是最典型的「宣称与实现」落差。
- **严重度** High｜**工作量** S（改 `scripts/gen-website-tiers.py` 生成字段，禁手改）｜**需用户拍板** 否

### P0-10 两套互不一致的价目体系同时公开可访问
- **位置**：`website/license-tiers.json`（tier id：`personal_noncommercial/personal_commercial/professional/small_organization/enterprise`，价 0/39/59/199/null，`token_quota` 量级 0/10/100/500/1000）**vs** `website/pro-catalog.json`（plan code：`free/creator/pro/studio/enterprise`，`monthly_minor` 4900/16900/69900，`token_quota` 5,000,000/25,000,000/120,000,000 —— 见 L31-67，另有 packs 价目 L125-160）。
- **现象**：`pro-catalog.json:2` 自标「已停用……不得作为报价或权益来源」，但文件仍在发布目录、仍含完整价目，**URL 可直接访问**。两套 taxonomy 与**相差 5-6 个数量级的额度**并存。
- **影响**：任何人比价或抓 API 都会拿到两个矛盾答案；也是「官网写了但后端弱」的源头。
- **严重度** High｜**工作量** S｜**需用户拍板** 是（删除该文件 vs 保留为历史对照）

### P0-11 支付宣称与实现落差：后台明写未实现，路由与流程页却都在
- **位置**：`server/app/admin_static/admin.js:1027` 显示 `PAYMENT_NOT_IMPLEMENTED：当前版本未接入微信支付交易，不会创建订单`；而 `server/app/extended.py:406-411` 仍挂 `/api/payments/wechat/orders`、`/api/payments/wechat/notify`；`website/checkout.html`(539 行)、`activate.html`(536 行) 是完整下单/激活流程页，`activate.html:148` 还引导「走一遍**沙箱**下单与支付，支付成功后会显示许可 ID」。
- **判定**：官网文案本身诚实（写明沙箱），**风险在于真支付路由暴露但未接通**，与后台「未实现」互相打脸。
- **严重度** High｜**工作量** M｜**需用户拍板** 是（发布面是否摘除真支付路由）

### P0-12 APP 端不存在 —— 四端闭环缺端
- **E2 扫描命令与命中数**（`git ls-files` 口径，排除未跟踪杂物）：
  `pubspec.yaml` = **0**｜`capacitor.config*.json` = **0**｜`*.podspec` = **0**｜`AndroidManifest.xml` = **0**｜`build.gradle` = **0**｜`Package.swift` = **0**
  `git grep -l -iE "(flutter|react-native|uni-app|capacitor)" -- '*.json' '*.yaml' '*.toml'` = **1**，且命中是 `docs/audit/skill-candidates-rust-fix-2026-11-03.json`（文档，非工程）
  PWA：`git ls-files | grep -iE "manifest\.(web)?manifest$|sw\.js|service-worker|vite-plugin-pwa"` = **0**；`webui/vite.config.ts` 中 `vite-plugin-pwa` = **0** 命中
  `gui/src-tauri/tauri.conf.json:74-77` bundle `targets` = **["msi","nsis"]**（仅 Windows）
- **注意勿误判**：`webui/src/views/MiniappView.vue`（`sharedRoutes.ts:202`，`/miniapp`）**不是本产品 App**，而是「给用户生成微信/抖音/支付宝小程序工程」；其 RPC `miniapp.scaffold/diagnose/fix` 在 `core/src/miniapp/`（`scaffold.rs`/`diagnose.rs`/`mod.rs`）有实现并注册进网关表 —— **已接通，非 UI 壳**。官网对它的表述也正确：`changelog.html:82`。
- **影响**：用户目标含「APP」，现状为**桌面(Windows) + Web 控制台 + 官网 + 个人中心 + 后台**，无移动原生端。这是目标与交付面的差距本身，必须显式收口而非含糊。
- **严重度** High（目标差距）｜**工作量** L｜**需用户拍板** 是（PWA 化 / Tauri mobile / 独立仓 / 明确不做）

### P0-13 后台危险操作二次确认覆盖不完整
- **位置**：`server/app/admin_static/admin.js`
- **有 `confirm()`**：作废重置卡、删除活动、吊销档位/用户/邀请码、沙箱支付、退款、取消订单、停用优惠码、撤销能力、充值/调账。
- **无 `confirm()`**：**额度调整、RPM 写入、试用批量到期、批量发卡、套餐 PUT（`admin.js:867/1049/1179` 对应档位 L975/978）、资产审核/可见性、SMTP/站点/支付配置保存**。
- **另**：表单校验基本只在浏览器 JS 层（数值有限性/非零/必填），后端各自另有校验；admin 静态目录以 `StaticFiles` 公开挂载（HTML 不鉴权，接口鉴权）；`/api/admin/login` **只收 password**（单管理员口令，`ADMIN_PASSWORD_HASH` 环境变量存储，未发现硬编码默认口令）。
- **严重度** Medium-High｜**工作量** S｜建议：给「写生产配置 + 批量 + 额度」三类统一加确认与影响预览。

### P0-14 与并发审计线的冲突（必须先消解，否则两线都会误判）
测试工程师 `2026-11-17-runtime-interaction-audit.md` P0-1 称「Send 与 Enter 都不发任何 RPC」。**本审计静态侧与此矛盾**：
- `webui/src/composables/chat/useChatSend.ts:1811` 与 `:2338` 均有 `options.rpc.call<ChatSendResponse>('chat.send', params)`；`:948`/`:2149` 有 `chat.abort`；`useChatApprovals.ts:1066` 有 `chat.clarify_submit`。
- 也就是说**发送链路在代码层是存在的**，真机不发 RPC 只能是：调用被上游某个 gate/状态判断短路（禁用态、连接态 `state!=='connected'` 抛错被吞、或 `supportsMethod`/`markMethodUnavailable`（`stores/rpc.ts:290-297`）把 `chat.send` 判为不可用后静默降级）。
- **下一步（给施工/测试的共同前置）**：在 `useChatSend.ts` 发送入口做逐层取证，确认是「未调用」还是「调用了但被 reject 后静默」。本轮按硬约束不跑真机，故标 **不可评（缺运行时前提）**，但**不可据此断言发送已通**。

---

## 3. P1 台账（按主题）

### 3.1 接线与治理现值（E2：本轮亲自复跑 `python scripts/audit-wiring.py`，未用 `--update-baseline`，`WIRING_EXIT=0`）
```
WIRING_SELFTEST: PASS
declared=524 rust_impl=766 py_impl=316 modules=79 webui_ship_files=925 webui_test_files=662
SCANNED=524
A_ghost_declared 0 | B_implemented_no_shipped_consumer 0 | C_test_only 0
D_orphan_rust_modules 3 = dev / recovery / workflow
E5_adapter_zero_references 2 = terminal / websocket
F1_tui_rail_rendered_unreachable 4 = rail.Context/Memory/Tasks/Tools
F3_cli_subcommand_without_help_arm 1 = cli.browser
G1_event_never_published 0 | G2_event_published_unconsumed 0
[INFO] 1-2 处引用（可疑装饰接通）: research(1) serve(2) vault(2)
```
- **对项目经理给的历史值的更正**：B 轴历史「9 条有实现无发运消费者」**现值为 0**，且 `scripts/wiring-baseline.json` 的 mtime 为 **2026-11-10**（早于 `audit-wiring.py` 的 2026-11-13）。⇒ 这 **9 条不是本轮新增也不是本轮已修**，而是**基线在 11-10 被写成空集**。棘轮规则「只准减不准增」（`audit-wiring.py:763` 拒绝向上或红态写基线）本身是好的，但**B 轴空基线让该轴对新增债务同样失去报警能力**（与 P0-2 同型问题：守卫集合不全 ⇒ 缺口方向性失明）。**这是本轮最重要的方法论发现之一**：wiring 门禁「全绿」不等于「无债」，它只等于「与基线一致」。
- **仍有效的债**：D 轴 3 个孤儿 Rust 模块（其中 `workflow` 已升级为 P0-5）、E5 两个零引用适配器、F1 四条 TUI rail 不可达、`research(1)` 可疑装饰接通。

### 3.2 事件名契约三方对账（E1）
- Rust 线名全集：`core/src/events/envelope.rs:104-131`（25 个：thinking/tool_call/tool_result/approval/progress/error/done/status/router_decision/compaction/plan_revision/plan_run/ensemble_progress/text_delta/step_start/step_finish/usage/sessions_changed/artifact_updated/desktop_action_done/escalation/memory_recall/run_heartbeat/review_done）。
- 侧车事件进 Rust 总线时**一律 `EventType::Status` + `payload.py_event`**（`core/src/pyengine/event_bridge.rs` 约 L92）⇒ 对白名单而言「落到 `other` 兜底」与「被拍平成 status」是**同一条路径**。
- 前端死订阅（后端不构造或已被拍平）：`session.event.mode.changed`（`useActiveMode.ts:191`，注释还声称「Core maps mode.changed →」，与 events.rs 实际映射不符）、`artifact.progress`、`task.{succeeded,failed,cancelled,timeout}`、`cron.run.finished`（发射点 `pyengine/.../scheduler/delivery.py` 约 L436）、`models.changed`/`agent.started`/`agent.stopped`（`FleetView.vue:312-314`）、`session.event.warning`、`session.event.router_control_replay`。
- 会原样到达前缀族的：`text_delta/tool_use_delta/thinking/done/error/compaction/state_change/run_heartbeat/plan_run/plan_revision/artifact/ensemble_progress/cron_result/task_group.{waiting,synthesizing,done,failed}` 等。

### 3.3 官网（E1/E2）
- **英文站现状**：`website/index.en.html` 仅 **22 行跳转壳**（L10 `meta refresh`、L20 `location.replace('index.html')`、L7 `robots noindex`，L16 自述「英文站已于 2026-11-14 随单站合并下线」）。14 个中文页**无英文对应** ⇒ 对照用户目标「官网及个人中心」，国际化对外面为 1:14。
- **0 文件级死链**：站内 href 目标逐个存在（本轮核对清单同 §9-A）。**待复核**：`pro.html:83` 指向绝对路径 `/account/`（越出 website 根，由 `server/app/main.py:612` 挂载）—— `check-website-links.py:56` 对越根 href 判 FAIL 的那条规则是否被白名单放行，**未运行 `--website` 门禁故不可评**。
- **移动适配**：15/15 页都有 viewport（各文件 L5）；断点集中在 `styles.css`(1954 行, 约 40+ `@media`) 与 `pro.css`(410 行, 7 条)。
- **门禁确实成体系**：`scripts/verify.sh:1621` 有 `--website` 独立档，串 `check-website-authority.py --require-evidence`(L845-855) / `-publish-surface`(L859-862) / `-links`(L872-875) / `-prices`(L877-880) / `check-pricing-config`(L882) / `check-tier-consistency`(L900-916)。AGENTS.md 亦写明「对外官网外观门禁在原稿通过前不进 `--all`」⇒ **`--website` 绿不代表 `--all` 绿**。

### 3.4 个人中心（E1）
- 430 行、9 功能区（概览/用量/充值/邀请/权益/订单/设备/资料 + 星辰重置卡 + 网关用量 + 桌面授权）；`account.js` 统一 `API=/api/v1` 前缀 + 一处 `fetch('/api/store/catalog')`；**30 个接口后端全部存在路由**；移动断点 1280/1024/768/480 + `prefers-reduced-motion`；空态「读取中…/—」、`role=alert`/`role=status`/toast 齐备。
- **结论：个人中心是三端里最完整的一端**，主要缺口是它渲染了官网未宣称的「设备上限」（见 P0-9）。

### 3.5 视觉/设计系统对照（E1/E2）
- **主题体系**：`webui/src/themes/` 共 **14 个主题目录** + `registry.ts`(4423B) + `contract.json` + `differentiation.json`(mtime 2026-11-16) + `tokens.ts` + `apply.ts` + `useSurfaceSkin.ts`。
- **⚠️ 时效警告**：`themes/macaron/` mtime **2026-11-17（今天）**、`themes/liquid-glass/` 2026-11-13。⇒ 用户给的美学基准**已被并行会话落地**，任何「缺马卡龙主题/缺毛玻璃主题」的旧结论此刻都过期。`macaron/tokens.css` 实测值：
  底色 `--bg:#f5f1ea`（暖米）、`--bg-surface:#fbf8f3`、`--text:#3b3a36`、`--accent:#436c9b`（淡紫蓝）、`--accent-secondary:#8a5d2c`（暖杏棕）；
  圆角 `--radius-control:14px / card:24px / panel:28px / modal:32px / pill:999px`；`--glass-blur:28px`；主渐变 `linear-gradient(168deg, …)`。
  **对照用户方向**：暖米杏 ✔、淡紫蓝层次 ✔、超大圆角 ✔、胶囊 ✔、大面积毛玻璃 ✔、柔光渐变 ✔ —— 即**方向已对齐**，剩余问题不在「有没有」而在「是不是默认」。
- **默认主题未在 themes/ 层判定**：`registry.ts:58` 只有 `BUILTIN_MODES = {'light','dark','system'}`，未找到「默认=macaron」的定义；**待验证命令**：`grep -rn "resolvedTheme" webui/src/stores/ webui/src/app/`。⇒ **不可评（前提缺失）**：美学是否真的到达用户第一眼，取决于默认主题与主题切换入口位置，这是下一轮必须钉住的一条。
- **毛玻璃未成体系（E2）**：`backdrop-filter` 仅 **17 个文件**命中，且其中 **14 处取值是 `none`**（关闭态）；开启态写法分裂为两套：token 化 `blur(var(--glass-blur)) saturate(var(--glass-saturate))`（10+4+4 处）与**硬编码** `blur(8px)/blur(6px)/blur(2px)/blur(1px)/blur(10px) saturate(120%)/blur(14px)/blur(16px) saturate(125%)/blur(18px) saturate(1.1)`。⇒ 与用户「大面积毛玻璃」要求相比，**现状是零星且双轨**。
- **渐变（E2）**：`linear-gradient` 高频写法为中性 `color-mix(var(--router-accent))` / `var(--bg-surface)` 遮罩，**基础体系里没有暖色（天蓝→米杏）渐变**；暖渐变目前只存在于 `macaron` 主题内。⇒ 美学方向是「主题级附加物」而非「体系默认」。
- **圆角跨主题极离散（E2）**：`--radius-card` 实测取值 {4,6,10,12,16,20,22,24,none}px，`--radius-control` {2,3,6,8,12,14,16}，`--radius-modal` {12,14,18,20,24,26} —— 由 theme-scope 守卫允许按主题覆盖，但**同一组件在 14 个主题间形态跨度达 6 倍**，与「无硬边、iOS 极简一致性」有张力。
- **图标线宽**：`webui/src/components/Icon.vue` 内 `stroke-width="…"` 命中 **0**，说明图标非内联 SVG 字面而由 registry/数据驱动 ⇒ **不可评**，待验证：`grep -rn "stroke" webui/src/utils/icons.ts`。
- **底部悬浮模糊导航栏**：桌面端为**左侧栏**（`App.vue:77` rail 循环），未发现底部悬浮导航实现；相关 blur 变量存在 `--app-dock-blur`（`backdrop-filter: blur(var(--app-dock-blur)) saturate(var(--glass-saturate))` 命中 2 处）。⇒ 用户点名项**部分存在**（dock blur token 有）但**未构成底部主导航**。待精确定位 `--app-dock-blur` 定义与消费文件。
- **守卫清单存在**（本轮列到 mtime）：`check-webui-colors/motion/radius`、`check-theme-contract/differentiation/scope`、`check-cross-surface-tokens`、`audit-contrast.mjs`、`scripts/design-authority-baseline.json`(mtime **2026-11-17 09:32**，今日在写)。**阈值与判定内容本轮未逐个读取 ⇒ 不可评**，需下一轮读脚本正文。
- **跨端视觉割裂**：website `styles.css`(1954) / `pro.css`(410) 为**深色品牌基调**（`index.en.html:11` 可见 `background:#0d0d0f;color:#ECEDEF`），webui 走 14 主题 token，后台 `admin.css` 与个人中心 `account.css` **各自独立成体系**。是否被 `check-cross-surface-tokens` 实际覆盖 ⇒ 不可评（未读脚本），但**文件层面三套 CSS 无共享 token 源**是确定的。

---

## 4. P0-B 跨族共性阻塞（汇总）

| ID | 阻塞 | 证据 | 影响族 |
|---|---|---|---|
| P0-1/2 | 事件通道名契约断裂 + 守卫盲区 | events.rs:61-75/237-243 | **全部** |
| P0-3/4 | 导航收敛 4 条 + /graph 孤儿 | nav.ts:134 / sharedRoutes.ts:154 | 全部（可达性） |
| P0-5 | 无真编排引擎消费者 | methods.rs grep workflow=0 | 工作流/蜂群/3D/图片/PPT |
| P0-6 | design 面第二传输栈 + 轮询 | design/sync.ts:9,12 | 设计稿/分层/多光标 |
| P0-8 | 缺百分比/耗时/取消三要素 | §2 P0-8 表 | 除长任务外全部 |
| **B1** | **轮询兜底成体系**：E2 实测 `setInterval(` 非测试命中 **62 处**；其中 1s 级 6 处（`PlanRunRibbon.vue:408`、`useChatRpcEventHandlers.ts:679`、`useChatStream.ts:660`、`useCronJobs.ts:307`、`Pet3DScene.ts:242`、`SplashView.vue:185`），另有 3s/4s/5s/15s/30s 若干 | 见命令 | 全族（速度 + CPU） |
| **B2** | **审批/澄清卡集中在 chat 面**：`ApprovalCard.vue`/`ClarifyCard.vue`/`InterruptPart.vue` 只服务聊天；`/studio`、`/design`、`/computer-use`、`/office` 各有自己的 `approved` 布尔（`ComputerUseView.vue:233,262`）—— **审批语义跨族不统一** | E1 | 电脑操作/图片/office |
| **B3** | 状态原语齐但覆盖不一：`EmptyState/ErrorState/LoadingSpinner/ErrorBoundary/ToastHost/EntityStateCard/GatewayFailureBanner` 均存在；离线处理散在 8 个文件（App.vue、CommandPalette、GatewayFailureBanner、island×3、pet/skins、settings/DesktopRuntimePanel）—— **无统一 offline/degraded 契约** | E2 | 全族 |
| **B4** | 断点续跑只在长任务面（`long_running.pause/resume/checkpoint`、`tasks.checkpoint.replay/abandon`，注册于 `methods.rs:622-625,3865-3868,3887-3889`）；studio 有 `retryJob`（`store.ts:349-363`）但**无 checkpoint** | E1 | 图片/office/导演台 |

---

## 5. 速度与准确率：可测瓶颈与现有量具

### 5.1 现有量具（E2 实测存在）
- `bench/`：`run.py`、`verify.py`、`summarize.py`、`make_blind.py`、`prepare_fixtures.py`、`recollect.py`、`isolation_snapshot.py`
- `bench/tasks/` **12 个任务族盲测**：`01-refactor / 02-bugfix / 03-tool / 04-writing / 05-data / 06-media / 07-schedule / 08-memory / 09-multiagent / 10-resume / 11-ambiguous / 12-error-recovery`
- `bench/harnessmm/`：`harnessmm.py`、`product_live.py`、`product_proxy.py`、`data/`、`fixtures/`、`results/`、`tests/`
- `scripts/wallclock-baseline.json`（2026-11-10）keys = `_policy/generated/changedAt/reason/files/stock`；配套守卫 `check_wallclock_assertions`（AGENTS.md §8 记录）
- `scripts/action-evidence-known-reds.json`（2026-11-16）+ `check_action_evidence`：动作类 RPC 成功路径必须带**外部副作用证据 token**（正是「只调工具就宣称完成」的伪完成防线）
- `scripts/assert-deliverables.sh`（AGENTS.md §8 第 2 步）产物落盘校验
- design 面自带延迟量具：`design/sync.ts:17,120` —— `stats()` 输出 presence 往返/op 往返/轮询到落地的 **p50/p95**，`LatencyTracker`

### 5.2 已定位瓶颈（可直接测）
1. **事件不推 ⇒ 轮询兜底**（P0-1/P0-6/B1）：62 个 timer，含 6 个 1s 级；`CONNECT_WAIT_MS = 8_000`（`stores/rpc.ts:312`）意味着未连接时每次 `call` 最多先等 8s。
2. **presence 2.5s/8s 轮询 + RateLimitMiddleware 竞争**（`design/sync.ts:9,12` 自述）—— 多人协作延迟与「鼠标集群冻结」的直接原因。
3. **`studio` 提示词编译在前端**（`studio/model.ts:4` 明确「为什么编译在前端：虚拟场务面板要边拖边看提示词的实时变化」）—— 换取交互实时性，代价是**编译逻辑不进后端 ⇒ 生成结果与界面预览可能不一致（准确率风险）**。
4. **模型路由/降级**：`chat.router*`(35 命中) 与 `models.routing.set`(2 命中) 存在；`router_decision` 是 Rust 线名但**前端存在裸别名订阅**（P0-2 死订阅清单）。
5. **视觉 grounding 准确率**：`ComputerUseView.vue:287-288` 注释逐字写「此前前端无此入口，网关侧已具备的能力在产品里根本走不到」⇒ 定位准确率历史上不可用；现已补 `locate` 动作（L288）与 `patchGrounding`。**对照竞品**：Qoder 0.2.3 已上线「执行点击等视觉操作前校验截图是否为最新、目标窗口是否仍然一致」+ 优化取消与超时 —— 我方是否有等价的**新鲜度/目标一致性前置校验** ⇒ **待测**，建议命令：`grep -n "截图.*最新\|stale\|freshness\|window.*match" core/src/tools/computer_use.rs`。

### 5.3 待测项（本轮按硬约束未跑）
- 各 RPC 真实 p50/p95（需 `--core`/`--server` 或真机）；`bench/run.py` 基线读数（需跑，属施工轮）。
- `[SKIP]` 与门禁现值：本轮**未跑 `verify.sh`**（工作树 1490 脏 + 并发会话），故「60 项」「`--server` 76 用例」「e2e 60 spec / GREEN 17」全部沿用 AGENTS.md/项目经理给的值，标 **E0/待复核**，不作为现状引用（边界：这些数字仅限文档转述，未经本轮验证，不覆盖实测现状）。

---

## 6. 11(+1) 族逐族五问（简版；完整版见附表）

| # | 族 | ①入口/可达 | ②接通到哪 | ③可视化缺什么 | ④结果落地 | ⑤速度/准确率 |
|---|---|---|---|---|---|---|
|1|3D|`/island` Extras 折叠组（默认折叠 `useNavigation.ts:14`）+ `/island-game` + `/device-twin`|`islandRuntime.ts` + `world3d/agentBinding.ts:84`（订 `session.event.artifact`）|进度百分比/耗时/取消/重试全缺|有（场景+标签）|WebGL 上下文丢失有诚实降级（`IslandView.vue:174-180`）；规格非法降 2D（L152-157）——**降级路径做得好**|
|2|图片生成|`/studio` 生成节点|`studio/store.ts` → 侧车 `gateway/studio.py`|缺百分比（`model.ts:247` **有 progress 字段但不渲染**）|资产库 `StudioAssetLibrary`|有失败码+重试（`StudioWorkflowPanel.vue:45-56`）|
|3|图片编辑分层|`/design` + `DesignLayerTree.vue`|`design/crdt.ts`(399) + `geometry.ts`(520)|缺百分比/耗时/取消|有（`design/export.ts:269`）|CRDT 纯函数 + spec 测试齐；`features/media-edit/noRoute.guard.test.ts` **契约明令「改图不得建路由」** ⇒ 走内嵌而非独立页，非缺失|
|4|设计稿|`/design`|`design/api.ts` 7 个 fetch 端点|同上|有 tokensJson/PNG 导出|走轮询非 WS（P0-6）|
|5|鼠标集群(多光标)|`/design` 内 `DesignCanvas.vue:225` 渲染 `person.screen.x/y`|`design/presence.ts`(74) 光标锚定到图层左上角偏移|光标**有**、实时性**无保证**|—|**presence 2.5s/8s 轮询** ⇒ stale；`DesignParticipants.vue:51-52,126` 有 pause/resume/takeover/terminate|
|6|无限画布|`/design` + `/studio`|`DesignCanvas.vue:322` `translate(viewport)+scale`，`StudioCanvas.vue:98` zoom clamp **0.4-2**|—|有|**两套独立视口实现并存、语义不同**（studio 把 zoom 持久化进 `project.canvas.viewport`，design 只存内存 store L178）⇒ 重复且行为分叉|
|7|工作流|`/studio` 线性 6 节点|**Rust 引擎零消费者，无 `workflow.*` RPC**|缺 DAG 连线/节点编辑/并行分支可视化（`edges` 无 UI 消费者）|—|无编排 ⇒ 并行度受限|
|8|导演台|`/studio`|`StudioSpecPanel`/`StudioPromptPanel`|**零运行态块**|剧本→分镜→资产有血缘|—|
|9|场务|`/studio`「虚拟场务」(`locales/zh-Hans.json:10665`)；命中 10 处|`model.ts:44` 结构化数值/枚举编译英文提示词|**零运行态**（`StudioStagePanel.vue` 全为参数编辑）|有（生成 prompt）|前端编译 ⇒ 前后端不一致风险（§5.2-3）|
|10|PPT|`/capabilities-hub` → `OfficeWorkbench.vue`|`capabilities/packs/office.ts` templates/preview/generate/reveal/sample|缺百分比/取消/重试；**有 elapsedMs**|有（reveal/落盘）|「步骤标记」是用户引导不是任务进度，易被误读为已完成|
|11|Word|同上|同上|同上|有|同上|
|12|电脑操作|`/computer-use`（`sharedRoutes.ts:135`，**无 nav** ⇒ 仅 Operate 分组/面板可达）|19 个 action（L283-305）+ 8 个 `desktop.*` UIA 操作（L237-240）|缺步骤列表/百分比/耗时；**有停止、有失败原因**（L363-385）|有回显（L266-267）|`VISION_UNAVAILABLE` 诚实区分三结局（L370-389）；grounding 入口此前缺失（L286-288 注释自证）|

**逐字位置扫描记录（PM 明令，避免误判缺失）**
- 「鼠标集群」「无限画布」字面命中 **0**；但别名扫描：`fleet`12 / `swarm`65 / `mouse`74 / `cluster`12 / `鼠标`9 / `集群`0；`infinite`62 / `canvas`68 / `board`230 / `画布`51 / `whiteboard`0 / `tldraw`0 / `excalidraw`0 / `白板`0（均在 `webui/src` 的 .vue/.ts，files 计数）。
- **定性**：鼠标集群＝**改名存在**（presence/多人光标，`/design`）；无限画布＝**改名存在但为两套自研视口**；tldraw/excalidraw＝**未采纳**（0 命中，无依赖）。
- 「场务」命中 10 处（含 locales 与 model.ts/model.spec.ts）⇒ **存在**（虚拟场务）。

---

## 7. 竞品照镜子（抓取状态与差距 Top5）

| 信源 | 抓取状态 |
|---|---|
| changelog.qoder.cn/app | **成功**（0.1.0→0.5.13 全量；正文截断，完整源存本机 tool-outputs 临时文件，780 行） |
| 其余 7 条 | **本轮未抓取 ⇒ 不可评**（缺前提：未发起请求；下轮补） |

> `docs.trae.cn` 历史为纯 JS 渲染（PM 已记），机制细节需回到开源 `bytedance/trae-agent`。`changelog.qoder.cn/cli`、`/qoderwake`、`qoder.cn/pricing`、腾讯云文章 2781219、`trae.cn/changelog` 本轮**未覆盖**，不做任何断言。

**从 Qoder app changelog 提炼的机制对照（Top5 差距）**

| # | 竞品做法（逐字摘自 changelog） | 我方现状（证据） | 差距 | 可采纳方案 |
|---|---|---|---|---|
|1|**侧栏自定义**（0.4.9）：「支持调整导航入口的位置和顺序，将不常用的入口收进『更多』」|`nav.ts:134` 4 条硬编码常量，`App.vue:77` 只渲染它|**可达性架构落后**：我方把收敛做成不可配置的常量|rail 用户可配置 + 「更多」溢出（解 P0-3/P0-4），保留 primaryRail.test.ts 的守卫意图|
|2|**任务监控**为统一面：视频生成「在任务监控中查看生成状态，完成并下载后直接播放」（0.4.9）；「可恢复的侧边任务……退出后保留并从任务监控继续」（0.4.9）；「任务监视器中的产出按文件最近修改时间排列」（0.5.11）|长任务可视化只覆盖 `/task` 一族（`TaskWorkspaceView.vue:169-197`）|**我方 12 族各自画自己的进度条**，无统一任务监视面|把 `TaskWorkspaceView` 的原语抽成共享 `TaskRunPanel`，studio/design/office/computer-use 复用（同时解 P0-8）|
|3|**「需要我」**（0.5.1）：集中查看任务与协作中的待响应事项、待查看结果和动态，支持筛选/搜索/**直接处理审批**|审批只在聊天面：`ApprovalCard/ClarifyCard/InterruptPart`；其余族各自一个 `approved` 布尔（`ComputerUseView.vue:233,262`）|**审批聚合面缺失**（B2）|跨族统一「待我处理」收件箱，含来源族跳转|
|4|**Computer Use 准确率前置校验**（0.2.3）：「执行点击等视觉操作前，会校验截图是否为最新、目标窗口是否仍然一致，提升操作准确性」；并「优化取消与超时处理」；0.5.13 还修了「上下文超限错误未被正确识别导致无法触发压缩恢复」|`computer_use.action` + grounding 入口（`ComputerUseView.vue:288`）+ `desktop.stop`；**新鲜度校验未取证**|**准确率机制待核**（§5.2-5）|若缺则补「截图/窗口一致性」双前置 + 取消/超时收敛|
|5|**额度确认语义**（0.5.6）：「点击『继续』可明确确认本次继续请求使用 Credits；支持从手机远控传递该确认，**授权不会自动延续到后续消息**」|`check_action_evidence` 门禁已在防「伪完成」（AGENTS.md §8）|我方缺的是**用户侧**一次性授权语义（B2 关联）|审批卡区分「仅本次」与「持续」，默认仅本次|

其余值得抄但我方未评的：`交互式可视化`（0.4.7：回复内直接呈现可交互图表/示意图/原型 —— 我方有 canvas 类产物面但未取证）、`下一步推荐`（0.5.11）、`文件变更预览及时呈现差异摘要与增删行`（0.5.12）、`站点设计画布 + 标注提改要求`（0.5.5，与我们 `/design` 高度同题）、`PPT 模板选封面预览`（0.5.7）、`Word/Excel 插件的打开-编辑-保存闭环`（0.5.5/0.5.1）、`回复批注`（0.3.18）、`灵动岛顶部进度`（0.4.9）、`产物独立窗口预览`（0.1.6）。

---

## 8. OSS 采纳候选（GitHub API 实测，查询日 **2026-11-17**；只读研究，未 clone/未装依赖）

| 任务族 | repo 全名 | 星 | 最近 push | 许可证 | 集成点 | 成本/风险 |
|---|---|---|---|---|---|---|
|无限画布（首选）|**excalidraw/excalidraw**|**135,843**|2026-11-17（当日活跃）|**MIT** ✔|替换/并存 `design/components/DesignCanvas.vue` 视口层|低（MIT、纯前端）；需与设计 CRDT 层做 shape↔op 映射|
|无限画布（引擎）|tldraw/tldraw|51,452|2026-11-17|**NOASSERTION ⚠**|同上（editor 嵌入式）|**许可必须逐仓核**（tldraw 为自定义商用许可，非 OSI）；商业集成风险高|
|设计稿/DAG 并存|（同 excalidraw）|—|—|—|`studio` 的 `nodes/edges` 已有数据（解 P0-5 的 UI 侧）|中|
|工作流编排（首选）|**langchain-ai/langgraph**|**45,056**|2026-11-17|**MIT** ✔|`core/src/workflow/mod.rs` 语义对齐 + 新增 `workflow.*` RPC 注册进 `gateway/methods.rs`|中（Python 栈，落 `pyengine/`）；许可干净|
|工作流（自研对齐）|FlowiseAI/Flowise|55,574|2026-08-13|NOASSERTION ＋ **archived=True ⚠**|仅参考|**不建议**：仓库已归档、许可不明|
|工作流（重量级）|n8n-io/n8n|210,708|2026-11-17|NOASSERTION ⚠（fair-code）|不适合嵌入|仅作机制参考|
|3D（首选，我方已用同类）|**mrdoob/three.js**|**118,719**|2026-11-17（当日）|**MIT** ✔|`components/island/world3d/`、`IslandView.vue:159 new Island3D`|低|
|3D|BabylonJS/Babylon.js|26,387|2026-11-17|Apache-2.0 ✔|同上|中（栈更重）|
|3D 设备孪生|**google/model-viewer**|8,341|2026-11-16|**Apache-2.0** ✔|`/device-twin`（`sharedRoutes.ts:244` DeviceTwinStage，注释自述「教学模拟，未连真实设备」）|低（Web Component，直接替换自研）|
|电脑操作（UI）|**trycua/cua**|32,473|2026-11-17|**MIT** ✔|`ComputerUseView.vue` 画面回传/操控侧栏|中|
|电脑操作|vercel-labs/agent-desktop|24,787|2026-11-17|Apache-2.0 ✔|同上|中|
|电脑操作（定位）|**microsoft/OmniParser**|25,629|2026-11-14|**CC-BY-4.0 ⚠（代码）/权重另有条款**|`core/src/tools/computer_use.rs` grounding，替换/增强 VLM 定位|**代码与权重许可需分别核**；CC-BY 可商用但须署名，模型权重另有约束 → **拍板项**|
|电脑操作（学术基准）|xlang-ai/OSWorld|3,265|2026-11-14|Apache-2.0 ✔|作**准确率评测基准**（对齐 `bench/tasks`）|低，但**只读研究**（论文 2404.07972）|
|电脑操作（方法）|simular-ai/Agent-S|12,992|2026-11-13|Apache-2.0 ✔|`workbench` agentloop 策略参考|中|
|电脑操作（字节官方开源，PM 信源图）|bytedance/trae-agent|（本轮未查）|—|—|—|**待查**|
|PPT|**gitbrent/PptxGenJS**|6,391|**2025-11-28 ⚠（约一年未动）**|MIT ✔|`capabilities/packs/office.ts` 生成侧|低，但活跃度差；先看现有 Python 侧产物链是否够|
|Word|**dolanmiu/docx**|6,003|2026-11-16|MIT ✔|同上|低|
|图片分层/inpainting|（本轮未定位到可信高星项）|—|—|—|`design/` 图层树 + `features/media-edit`|**待查**：需分别核「代码许可」与「权重许可」|

**候选 Top5（按「解我方哪条 P0 + 许可干净 + 活跃度」综合排序）**
1. `excalidraw/excalidraw`（MIT/135.8k/当日活跃）— 解 P0-6 双视口分叉 + 无限画布体验天花板
2. `langchain-ai/langgraph`（MIT/45.1k/当日活跃）— 解 P0-5 工作流编排（给 Rust/pyengine 侧提供语义与执行参考）
3. `mrdoob/three.js`（MIT/118.7k）— 3D 族已是同类，继续用它补执行可视化最省
4. `trycua/cua`（MIT/32.5k）— 电脑操作画面与操控 UX 参照
5. `dolanmiu/docx`（MIT/6.0k/昨日活跃）— Word 产物闭环，成本最低

**明确不推荐**：`Flowise`（archived + 许可不明）、`n8n`/`tldraw`（许可为自定义/NOASSERTION，商用集成需法务拍板）。
**风险提示**：`NOASSERTION` 只代表 GitHub 识别不出 OSI 许可，不等于不可用；但按本轮纪律，**许可未逐条核实前不得建议引入**。

---

## 9. 四端逐页结论要点（补充）

**A 官网** — 规模：15 html（最大 `docs.html` 1182、`product.html` 871、`checkout.html` 539、`activate.html` 536、`field-notes.html` 535）+ 8 js（`main.js` 1211、`pricing.js` 713、`cine.js` 434、`pro.js` 375、`site-config.js` 274）+ 4 json + 2 css。结论：无文件级死链；**英文面对外 404 语义**（跳转壳）；两套价目（P0-10）；缺设备维度（P0-9）；沙箱/真支付叙述落差（P0-11）。
**B 个人中心** — 最完整；接口零缺失；有态（空/载/错）齐；见 §3.4。
**C 后台** — 接口零缺失；危险操作确认不全（P0-13）；单口令 + 静态目录公开挂载（见 P0-13）。
**D APP** — 不存在（P0-12，含全部扫描命令与 0 命中计数）。

---

## 10. 未覆盖项与不可评项（诚实列出）

1. **未跑任何重型门禁/测试/真机**（按硬约束）⇒ 所有「通过/现值」类数字（60 项、76 用例、e2e 60 spec/GREEN 17）沿用既有文档，标 **E0 待复核**。
2. **7 条竞品信源未抓取** ⇒ 不可评（原因：本轮时间预算，已优先内部证据）。
3. **视觉守卫阈值未读正文**（check-webui-colors/motion/radius、check-theme-contract/differentiation/scope、check-cross-surface-tokens、audit-contrast.mjs）⇒ 阈值与判定内容不可评；`check-cross-surface-tokens` 是否真覆盖 website **不可评**。
4. **默认主题为何**、美学是否到达第一眼 ⇒ 不可评（`registry.ts` 未给出 macaron 为默认；待 `grep -rn "resolvedTheme" webui/src/stores webui/src/app`）。
5. **图标线宽** ⇒ 不可评（Icon.vue `stroke-width` 0 命中，需读 `utils/icons` 定义方式）。
6. **`--app-dock-blur` 定义与消费文件** ⇒ 待定位（底部悬浮模糊导航是否成形态）。
7. **`pro.html:83` → `/account/` 是否被 `check-website-links.py` 放行** ⇒ 不可评（未跑该门禁）。
8. **P0-14 冲突消解**（chat.send 静态存在 vs 真机不发 RPC）⇒ 需运行时前提，交测试工程师侧。
9. **`core/src/tools/computer_use.rs` 是否有截图新鲜度/窗口一致性校验** ⇒ 未取证（命令已给）。
10. **并发写风险**：`scripts/assertion-weakening-allowlist.json`(11-17 15:18)、`design-authority-baseline.json`(11-17 09:32)、`themes/macaron/`(11-17) mtime 均在今日 ⇒ **本文视觉侧结论可能数小时内过期**，引用前需重 stat。

---

## 11. 本轮实际执行的只读命令与退出码摘要（E2）

| 命令（全部只读，无写入） | 结果 | 退出码 |
|---|---|---|
| `git rev-parse --short HEAD` | `2101092` | 0 |
| `git status --porcelain \| wc -l` | **1490**（与 PM 一致） | 0 |
| 工具核对 `git/python/node --version` | git 2.46.0.win / Python **3.14.0** / node **v24.11.1** | 0 |
| `python scripts/audit-wiring.py`（未加 `--update-baseline`） | 见 §3.1 全文；`AUDIT_NAME=wiring OK` | **WIRING_EXIT=0**（`set -o pipefail` + 重定向取码） |
| 同上第一次尝试 `... \| tail -80; echo EXIT=$?` | ⚠️ 违反 AGENTS.md §8「退出码不得经管道取」，`EXIT=0` 实为 `tail` 的码 ⇒ **已作废并复跑** | （方法学自纠） |
| `git ls-files scripts/audit-wiring.py scripts/gate-facts.json` | 2（均已跟踪） | 0 |
| `grep -c "workflow" core/src/gateway/methods.rs` | **0** | 1（0 命中，grep 正常返回 1） |
| `grep -rn "WorkflowEngine" core/src \| grep -v "^core/src/workflow/"` | **空** | 0 |
| `grep -n 'f"task\.{status.value}"' pyengine/.../task_runtime.py` | L4534 | 0 |
| `git ls-files {pubspec.yaml,capacitor.config*.json,*.podspec,AndroidManifest.xml,build.gradle,Package.swift}` | **各自 0** | 0 |
| `git grep -l -iE "(flutter\|react-native\|uni-app\|capacitor)" -- '*.json' '*.yaml' '*.toml'` | **1**（`docs/audit/skill-candidates-rust-fix-2026-11-03.json`，文档） | 0 |
| `git ls-files \| grep -iE "manifest\.(web)?manifest$\|sw\.js\|service-worker\|vite-plugin-pwa"` | **0** | 0 |
| `grep -rl "backdrop-filter" webui/src \| wc -l` | **17** 文件；取值 top 为 `none`×14 | 0 |
| `grep -rn "setInterval(" webui/src --include=*.vue --include=*.ts \| grep -v test \| wc -l` | **62** | 0 |
| `find webui/src/views -type f \| wc -l` | **130**（59 vue / 64 ts / 7 tmp） | 0 |
| `grep -c "nav: 'primary'" sharedRoutes.ts` | **34** | 0 |
| `grep -rn "groupedNav\|workNav" webui/src --include=*.vue` | 仅 `CommandPalette.vue`（L271/321） | 0 |
| `git ls-files docs/audit/2026-11-17-runtime-interaction-audit.md` | **空**（未跟踪/本机 only） | 0 |
| GitHub API `curl -s https://api.github.com/repos/...`（12 个 repo + 2 个 search） | 星/pushed/许可读数见 §8，查询日 **2026-11-17** | 0 |
| `WebFetch https://changelog.qoder.cn/app` | 成功（正文截断，完整源在本机 tool-outputs 临时文件） | 0 |

**未执行**（按硬约束，非疏漏）：`cargo` 任何子命令、`scripts/verify.sh` 任何档、`npm install`、`npm run build`、`audit-wiring.py --update-baseline`、真机浏览器交互、任何文件写入（本文件除外）。

---

## 12. 与并发审计线的关系

- **不重复**：真机运行时缺陷（起服务、点击、截图）归测试工程师；本文归静态契约、跨面宣称一致性、竞品/OSS。
- **交叉引用**：其 P1-4「鼠标集群 stale 冻结」由本文 **P0-6**（presence 2.5s/8s 轮询 + 非 WS）给出根因；其 P1-2/P1-3 的中文污染/图标问题与本文 §3.5 视觉体系结论一致方向。
- **冲突（须先消解）**：其 **P0-1**「Send 与 Enter 不发任何 RPC」 vs 本文 **P0-14**「`useChatSend.ts:1811/2338` 确有 `chat.send`」。**在其被消解前，任何「发送已接通」或「发送完全没接」的断言都不成立**。
- **时效**：其文档 `git ls-files` = 0（未跟踪）；本文同样为本轮新文件。两条线都需在其对象被并发会话改动后重 stat。
