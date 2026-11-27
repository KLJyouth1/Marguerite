# Marguerite 全链路审计报告（由 Marguerite 主智能体执行）

- **执行者**：Marguerite 主智能体（`marguerite-core.exe` v0.2.24，`E:\cargo-target\debug`，构建于 2026-11-14 18:01）
- **模型通道**：`deepseek-chat`（原主模型 `customcp_trae-glm-5-3-flash` 指向 127.0.0.1:8092 不可达，审计期间临时切换，已恢复）
- **方法**：六路独立 `chat --tools` 只读审计（非交互模式下写操作 fail-closed），每路强制「文件:行号证据 + P0/P1/P2 分级 + 能力缺口自报」
- **时间**：2026-11-14 晚间 至 2026-11-15 00:40 左右
- **原始产物**：`.preview/agent-audit-{A1,A2a,A2b,B1,B2,C}.report.md`（+ 对应 `.json` / `.log`）

## 范围覆盖与成功率

| 路线 | 范围 | 结果 |
|---|---|---|
| A1 | 官网前台 website/ | ✅ 完成（12 条发现） |
| A2a | 官网后台界面 + admin_ops 模型接入 | ✅ 完成（10 条发现） |
| A2b | 商城后端 + 商城控制台 | ✅ 完成（10 条发现） |
| B1 | 用户体系 multitenant api/auth/payments | ✅ 完成（10 条发现） |
| B2 | 个人中心页面 + 账本口径 | ✅ 完成（10 条发现） |
| C | 工作台 + webui + gui 壳 + 引擎工具/技能/文档 | ✅ 完成（12 条发现） |

失败与重试记录（本身就是产品缺陷证据）：A 合跑 2 次被熔断器/预算杀掉；A2 第一次 1M token 打满；A2 第二次死于 pathological_repeat（同参重复 50 步硬停）；B 整跑死于 64 轮上限；C 第一次死于供应商网络错误。

---

## 一、跨路线 P0 汇总（资金/权限/诚实性级，建议最先修）

### 资金与账本正确性
1. **退款后重放支付可双倍发放**（B1 | `server/app/multitenant/payments.py:294-305, 330-333`）：`paid` 回调状态机判定不完整，对已 `refunded` 订单再发一次 `paid` 事件即可重复执行 `external_payment`、`quota_ledger.grant_plan`、`grant_plan_features`、`grant_plan_rewards`、`coupons.commit`。修复：状态机只接受 `pending→paid`、`paid→refunded`；所有发放以 `order_id` 为幂等键。
2. **重置卡兑付账本失配**（B2 | `server/app/rewards.py:430-437`）：账本写入 `ON CONFLICT DO NOTHING` 后 `rowcount=0` 被静默吞掉，`granted` 仍 `+= consumed`，账本 SUM 与余额永久失配。修复：`rowcount==1` 作为前置断言，冲突抛 `RESET_CARD_CONFLICT`。
3. **发放接口幂等失效**（A2b | `server/app/commerce/store.py:601`）：`idempotency_key` 留空自动生成 uuid，控制台文案还写「可留空」→ 重复点击重复加额度、重复计收入。修复：必填 422 或服务端派生确定性键。
4. **发放额度包自动抬高 hard_limit**（A2b | `store.py:656`）：预付包绕过配额治理，叠加第 3 条可无限扩容。

### 权限与安全
5. **Bearer 令牌绕过 CSRF**（B1 | `server/app/multitenant/api.py:204-213` + `auth.py:330-354`）：`writable_identity` 对 `auth_source=="bearer"` 完全跳过 CSRF；refresh cookie 挂在 `path="/"`。修复：Bearer 走同一 CSRF 或区分原生客户端凭证类。
6. **组织财务数据对 member 全员可见**（B1 | `api.py:441-445, 527-537, 509-514`）：`/balance`、`/orders` 列表、`/reset-cards` 只 `require_membership` 无角色门，与单条读取的 owner/admin 门不一致。
7. **退款流程不可收敛**（B1 | `payments.py:393-399`）：权益已撤销时退款事务整体回滚，订单卡死且渠道侧已退款。

### 官网/后台诚实性
8. **官网登录态探测是死代码**（A1，已人工复核属实 | `website/site-auth.js:100-102`）：`var SESSION_ENDPOINT = ''` 空串短路，注释宣称的「三个明确入口」中登录态永远不生效——已登录用户页头永远显示登录/注册。修复：填入真实会话端点或删除该段并改注释。
9. **后台「操作成功」提示覆盖关键差异**（A2a | `server/app/admin_static/admin.js:158-166, 552-553`）：通用 `bind()` 固定 `toast('操作成功')`，把「已保存为草稿；确认价格与渠道后再上架」等后端关键提示抹掉，管理员误以为已上架。
10. **后台重试按钮是死按钮**（A2a | `admin.js:191-192, 123`）：渲染 `data-au-action="retry-x"` 但 `bindRetry` 全文件无调用点，失败态无法恢复。
11. **上架/下架不对称**（A2a | `admin.js:566` vs `admin_ops.py:264-279`）：下架绕过 `model.unpublish` 审计与可路由校验。
12. **「发布阶段」是假控件**（A2a | `admin.js:518` vs `admin_ops.py:70, 232`）：表单提交 `release_stage` 但后端从不落库。
13. **两份档位价格导出物互斥且均可公网抓取**（A1 | `website/license-tiers.json:56,105,157,204` 39/59/199/null vs `website/pro-catalog.json:41,48,55` 49/169/699/0）：同一批档位两套价格都留在 web 根目录。

### 引擎自身（工作台/工具面）
14. **automation 工具 schema 与运行时校验不一致**（C | `core/src/tools/builtin.rs:376-387` vs `:413`）：`required` 只有 `["action"]`，按 schema 生成参数必然 `INVALID_PARAMS`。
15. **工具宣称的 job 类型部分未实现**（C | `builtin.rs:382` → `:450-457`）：schema 枚举 `audit|report|distill|custom`，运行时返回 `NotImplemented`，描述诚实性破裂。

---

## 二、P1 要点（契约漂移 / 越权 / 误导，按路线摘录）

- **A1（官网前台）**：`pricing.js:576` 失败归因错误（health 失败却报 `/api/license-tiers` 失败）；`pro.js` 六处 `innerHTML` 全量拼接是潜在存储型 XSS 面；登录入口空 div 的可访问性缺陷；`pricing.js:474` 硬编码「9 项」；`pro.html` 静态宣称「年付省两个月」不随接口计算。
- **A2a（后台）**：探测按钮异常时永久 disabled；金额单位换算三处口径并存（元↔minor↔micros）；「每月星辰/折合倍数」列无业务定义；`modelStatusPill` 未知状态未 `esc`。
- **A2b（商城）**：`remove_alias` DELETE 无幂等语义；单价换算公式散落三处（`store.py:467` / `console.js:20-21,377` / `pro.js:40,215`）；订单接口无分页无筛选（`console.js:98` 一次拉 100 条）；`sf_rights` 种子不在迁移文件内（单独执行 001 得到空权益表）；`key_limit` 无 CHECK 可写负数。
- **B1（用户体系）**：`/orders` 列表绕过单条读取的角色门；退款路径 `recover_grant` 传参方式存疑（疑似 TypeError 被事务回滚掩盖）；沙箱支付回调无速率限制；登录失败锁定可被用于定向 DoS；设备码 approve 不校验发起设备信息、审计 object_id 用短码而非 grant 主键。
- **B2（个人中心）**：可用重置卡计数前端死代码、超 50 张少报（`account.js:519-524` vs `rewards.py:503-510`）；「使用一张」假成功路径 + 缺 `finally`（`account.js:589-597`）；设备名额前端客户端计数与服务端 `bound` 口径分叉；免费档 `reset_card_period` 被伪造成 `'month'`（`tier_gate.py:104-108`）；`schema.sql` 不含 `mt_*` 表定义（按它建库会缺列，`resolve_org_tier` 直接 no such column）；`grant_plan` 的 `ON CONFLICT` 静默吞掉重复发放且返回假成功（`quota_ledger.py:26-40`）。
- **C（工作台/引擎）**：`skills` 子命令文档漂移（`ranks`/`register-batch` 未记载，`cli-reference.md:128-133` vs `program.rs:2677`）；`sandbox exec` 与 `exec` 的隔离差异承诺含混；workbench 引擎在线/离线两态谎报 degraded 为离线（`App.tsx:44`）；LicensePanel 内部版判定顺序错误导致仍请求授权服务（`LicensePanel.vue:87-91`）；设备码轮询 `setInterval` 丢弃慢响应；Tauri 桥 8 个命令无错误码归一；技能扫描 `MAX_SCAN_FILES=1200` 吃满后**静默不加载**且用户不可见（`loader.rs:16-18`）。

## 三、事实核查说明（审计结论不照单全收的部分）

- A1 声称「`/api/store/catalog` 仓库内无任何证据表明该路径存在」——**不属实**：`server/app/commerce/api.py:48` 定义了 `GET /api/store/catalog`（人工复核）。该条中「三套商品接口并行」的观察仍成立。
- A1 的 `site-auth.js` 死代码、`index.html:362` 版本号硬编码两条——**人工复核属实**（并行开发线当日曾回改 `site-auth.js`）。
- 其余发现以文件:行号引用形式采信，修复前应逐条复跑确认（工作树长期有未提交改动）。

---

## 四、智能体自身问题（本次审计过程实测，按用户要求单独成节）

### 4.1 直接导致审计失败的产品缺陷（有退出码/错误体证据）

| # | 缺陷 | 证据 | 影响 |
|---|---|---|---|
| 1 | **模型路由无失败转移**：主模型档案 `customcp_trae` 指向 127.0.0.1:8092 不可达，omni 路由模式下 41 个候选档案无一被尝试，直接 exit 5 | 探针 stderr：`Could not reach the model provider`；`model list` 显示 42 个候选 | 一次配置漂移就让整个 CLI 不可用 |
| 2 | **预算契约自相矛盾**：`{"kind":"capped","limit":240,"used":11,"remaining":229,"can_continue":true}` 却以 `budget_exhausted`、`retryable:false` 中止 | A 合跑 stderr 原文 | 剩余 229 却报耗尽；`can_continue:true` 却无续跑入口 |
| 3 | **错误提示误导**：预算/轮数/熔断错误的 hint 统一是「检查 API Key 与网络连通性」 | B 整跑（64 轮上限）与 A2 预算耗尽的 stderr | 运维会被引去查完全无关的方向 |
| 4 | **默认预算撑不起真实工作**：默认 `capped` 240 直接杀掉首轮审计；`MARGUERITE_TURN_MAX_*`/`MARGUERITE_BUDGET_SCALE` 旋钮存在但无文档出口 | `core/src/agent/turn_budget.rs:31-33`、`budget_policy.rs:244-247`（模块注释里有，手册没有） | 长任务默认必死，且用户不知道旋钮在哪 |
| 5 | **64 轮硬上限对长审计不够**：`[[budget:deep]]` 也只有 64 轮（`budget_policy.rs:203`），B 整跑打满后「未能收敛到最终回复」 | B stderr：`工具回路超过最大轮数 64` | 9 文件审计尚且收敛不了，更大的任务不可能完成 |
| 6 | **pathological_repeat 对审计 workload 过敏**：同参重复指纹累计 50 步硬停（`can_continue:false`），而审计天然大量重复 grep/read | A2 第二次 stderr：`{"kind":"pathological_repeat","used":50}` | 指纹不区分「原地打转」与「合法批量取证」 |
| 7 | **熔断器并发敏感且非交互不可恢复**：60 秒窗口错误率 15%（2/9）即触发，非交互模式无人回滚 → 整跑作废 | 首轮 A+B 并发的 stderr：`circuit_tripped` | 双任务并行场景基本不可用 |

### 4.2 全程消耗审计预算的工具缺陷（六路独立复现）

| # | 缺陷 | 证据 |
|---|---|---|
| 8 | **`grep` 工具在本仓库大面积失效**：对 `.py`/`.js`/`.vue` 文件 `def |@router`、`^def `、`fetch` 等模式 0 命中，而 PowerShell `Select-String` 同模式命中 | B1/B2/C/A1/A2a 五路独立报告同一现象；B2 还报告 `grep` 无 include/exclude、把 1000 万字符的二进制转储混进结果 |
| 9 | **`read_file` 压缩 + `force=true` 审批冲突**：二次读取返回 `[compressed sha256:...]` 占位，`force=true` 触发 `APPROVAL_UNAVAILABLE` fail-closed | B1/B2/C 三路独立报告；无人值守场景下「文件读不全、也读不重」 |
| 10 | **缺行号锚定读取原语**：没有 `read_lines(path, start, end)`，被迫整读大文件或 shell 拼 PowerShell | A2b/B1/B2/C 四路报告 |
| 11 | **`shell_exec` Windows 编码损坏中文 + 组合只读命令被误判高危**：`findstr` 对存在文件报 exit 1；`Get-ChildItem | Select-String` 组合被拒而单条放行 | B1/B2/C 三路报告 |
| 12 | **无只读会话模式**：审计只能靠自律不写文件，无 `readonly=true` 会话开关 | B2/C/A2b 三路报告 |
| 13 | **无跨文件符号解析 / API 契约 diff / todo 计划工具**：签名核验靠猜行号，12 条缺陷的取证顺序靠对话内记忆 | B1/B2/C 报告 |

### 4.3 本轮已完成的智能体改进（有验证证据）

| # | 改进 | 验证 |
|---|---|---|
| 1 | **技能库接线**：仓库 `skills/` 的 24 个技能 YAML（superpowers 纪律系列、commit/fix/refactor、工程可靠性纪律等）接入运行时技能目录，运行时可用技能 **2 → 26** | `marguerite-core skills list` 实测输出 26 项 |
| 2 | **新增「项目审计」技能**：`skills/project-audit.yaml`（只读铁律 + 文件:行号证据 + P0/P1/P2 分级 + 能力缺口自报的方法论编码） | `skills list` 中可见 `project-audit v1.0.0` |
| 3 | **CLI 手册工具数漂移修复**：`docs/cli-reference.md` 三处「21/24 个内置工具」改为动态口径（实测 `serve --health` 报 102），并补熔断语义 | 三处编辑全部命中成功 |

### 4.4 建议的后续开发优先级（智能体能力）

1. `grep` 工具修复（含 include/exclude glob、二进制跳过、单文件 path 参数）——五路审计的最大效率损耗点。
2. `read_file` 显式行窗口参数（`start/end`）+ 压缩占位保留行号骨架。
3. 预算/轮数契约修正：`remaining>0` 不得报 exhausted；`can_continue` 语义与退出码对齐；错误 hint 按错误类别分流。
4. 预算旋钮写进 `docs/cli-reference.md`（`MARGUERITE_TURN_MAX_*`、`MARGUERITE_BUDGET_SCALE`、`[[budget:...]]` 声明）。
5. 熔断器/doom-loop 对「合法批量取证」放行（区分重复失败与重复成功取证），非交互模式提供自动降级续跑。
6. 主模型不可达时按 `model_routing.candidate_models` 顺序真实失败转移。
7. `readonly` 会话模式（工具层拒绝一切写类工具）。

---

## 五、项目问题修复优先级建议（跨路线 Top 10）

1. 退款后重放支付双倍发放（B1-2）——资金正确性。
2. 重置卡账本失配（B2-1）+ 发放幂等键失效（A2b-2）+ hard_limit 自动抬高（A2b-5）——账本治理。
3. Bearer 绕过 CSRF（B1-1）+ 财务数据角色门（B1-3）——权限边界。
4. 退款流程不可收敛（B1-5/6）。
5. 官网登录态死代码（A1-1）——宣称与实现不符。
6. 后台成功提示覆盖 + 死重试按钮 + 假 release_stage 控件（A2a-1/2/4）——运营台诚实性。
7. 两份价格导出物互斥且公网可抓（A1-2）——移出 web 根 + CI 对账闸。
8. `schema.sql` 缺 `mt_*` 表定义（B2-9）——按文档建库即坏。
9. 引擎 automation 工具 schema/实现不一致（C-1/2）——工具诚实性。
10. 技能扫描静默截断（C-8）——`skills list` 必须显示 scan-cap。

> 附注：本报告由 Marguerite 主智能体六路只读审计产出，人工仅做合并、事实抽查与智能体过程记录。原始六份报告与运行日志保留在 `.preview/agent-audit-*.md/.json/.log`。修复任何一条前请先在工作树复核对应文件行号（工作树长期有未提交改动，行号可能漂移）。

---

# 【v2】第二轮全火力审计（2026-11-15 补录）

**执行形态**：主智能体（deepseek-chat）+ Bloom 副模型（deepseek-flash，`model copilot` 已启用）+ 蜂群（`subagent team --reflect` 两轮）+ 多层记忆/知识库（ACP `memory.remember`/`memory.search`，5 条项目层记忆写入、3 次 BM25 召回全部命中）+ 五路窄域单代理审计 D1–D5。审计用的引擎二进制已含本轮 grep 修复（`cargo build` 2m09s）。

## 6. 蜂群（子代理团队）两轮运行结果：功能失败，但协同缺陷证据完整

两轮 `subagent team --reflect` 均以 exit 0 结束但**零可交付条目**（lead 诚实拒绝编造，符合交付闸门）。失败本身暴露了用户要求排查的「配合/协同/协调」问题：

| # | 协同/编排层缺陷 | 证据（team1/team2 产出原文） |
|---|---|---|
| 1 | **无分工即无蜂群**：五路子代理共享同一目标，无「区域→代理」显式映射，覆盖度≈单代理，成本≈五代理 | team1：t1/t2/t3/t_reflect 同一开场白「我先确认仓库结构」 |
| 2 | **共享前置步骤被重复执行五次**：仓库结构探查应一次性预置为共享上下文 | team2：五路代理各自 ls/find/glob 循环探测同名目录 |
| 3 | **前置探测吞噬全部预算**：点名路径已给出，代理仍先探测后读，64 轮耗在存在性检查 | team2 lead：「每个代理都把确认文件存在当成独立任务反复试探」 |
| 4 | **反思自检给出假 GO**：对 ~110–133 字符的空产出判「有效产出（N 字符）」→ GO | team1/team2 反思段：「阶段 1: 有效产出（110 字符）」 |
| 5 | **无预算预警心跳/失败上报**：代理到 60 轮才「阶段性收尾」，编排层无法中途改派或重分配 | team1：「代理到 60 轮才阶段性收尾」；team2：「没有代理在中途报告我卡在 X」 |
| 6 | **自检代理与执行代理同构同预算**，异常时无法跳出裁决 | team2：「自检环节与执行环节同构，等于没有自检」 |
| 7 | **零证据即失败的自我判定缺失**：无「我是否产出文件:行号」的收尾校验，空结论照常提交 | 两轮 lead 均需人工按格式闸门判定 0 条 |
| 8 | **无中间产物落盘/断点续跑**：只读审计的取证过程只存在于上下文，轮次一断全丢 | team2：「轮次一断即全部丢失，无法续跑」 |

**编排层 CLI/契约缺陷（新增）**：
- `subagent team --reflect "<目标>"`（旗标在目标前）打印用法后以 **exit 0** 退出——违反本仓 CLI 契约「缺必选参数→退出 2」；正确顺序为 `team "<目标>" --reflect`（实测误导一次全轮蜂群）。
- 子代理报错提示「可提高 MARGUERITE_SUBAGENT_TOOL_ROUNDS 后重跑」为**无效旋钮**：`budget_policy.rs:78` `MAX_TOOL_ROUNDS=64` 硬钉，`:222` clamp 上限 64，env 提到 128 无效。
- 工具回路 64 轮上限对「多文件窄域审计」勉强够、对「六区域全审」必撞；轮数预算无法按任务规模自适应拉高。

## 7. 五路窄域审计（蜂群推荐的可靠形态：区域→独立会话）

### D1 网关控制台（`gateway/console/console.js` + `gateway/api.py`）
- **P0-1** 管理令牌存 `sessionStorage` 且前端手工注入 Bearer（`console.js:1-3`）——同源 XSS 即可窃取重放；改 HttpOnly Cookie。
- **P0-2** 控制面路由无 `Depends(require_admin)` 统一兑底，单条路由漏挂即管理面裸奔（`api.py` router 定义处）；建议 router 级统一鉴权。
- P1×5：Cookie 与 Authorization 双写扩大 CSRF 面；非 JSON 错误体直接渲染；`UI` 缺失时静默降级无提示；`_rewrite_identity` 黑名单改写不彻底（身份字段残留）；`_healthy` 缺键时 KeyError 打断路由选择。P2：system_fingerprint 同版本同指纹，削弱渠道不可区分。

### D2 市场链路（`marketplace/console/console.js` + `marketplace/api.py`）
- **P0-1** 管理令牌与作者令牌共用认证入口（`api.py:202-211` `market_actor` admin 即作者全权）——令牌泄露=作者侧全权；显式拒绝 admin 走作者面。
- **P0-2** CSV 导出绕过 `api()` 封装不查 `response.ok`（`console.js:430`），401/500 被当 CSV 下载。
- P1×3：管理令牌 sessionStorage + 大面积 innerHTML 拼接（存储型 XSS→令牌窃取）；ADMIN_TOKEN 跨网关/官网后台/市场三面复用无失败限流；admin 身份无条件看全部私有字段。P2×3：**`version` 参数未做路径字符校验可穿越写盘（`api.py:462`）**；设备指纹走 query 泄露面；中继接口 501 但 UI 完整可配置（假功能面）。

### D3 工作台前后端契约（`workbench/backend/marguerite_workbench/api.py` + `frontend/src/api/client.ts`）
- **P0-1** 记忆查询响应模型错配：后端 `response_model=MemoryQueryResult`（对象），前端按裸数组消费（`client.ts:157`）→ `.map` 抛 TypeError，**记忆查询页整块白屏**。
- **P0-2** `POST /memory/sync` 漏 `/api` 前缀（`api.py:220`）——前端全部请求拼 `/api`，该调用必 404 且游离于 CORS 之外。
- P1×4：全链路无鉴权头（部署非 localhost 即裸奔）；CORS credentials=True + allow_methods=["*"]；空 body 错误信息退化为 `Request failed (status )`；ttc_budget/llmlab 等后端能力前端未接线（空态缺口）。P2×2：`encodeURIComponent` 编码 `{file_id:path}` 含 `/` 路径可能 404；experts/analyze 把内部异常压成 400。

### D4 计费管理 API（`billing/admin_api.py`，54 路由/32 写路由）
- **P0×3 幂等键硬编码随机**：余额调整完全忽略 payload 幂等键（`:600`）、建单/沙箱支付/全额退款三处 `f"admin-{uuid4}"`（`:661/:683/:706`）、部分退款缺省 key 含随机段（`:730`）——重试即重复退款/重复入账。
- P1×3：**owner 转移与成员移除仅需 operator（`:842/:883`，越权提权）**；定价与批量发卡 operator 即可（单点被窃即可套利）；审计 actor 缺 role/ip/request_id。P2×2：revoke/cancel 系列重复请求重复写审计；读路由也挂 WRITE_ROLES（无法开只读运营账号）。
- **测试盲区 8 项**：orders/cancel、coupons 创建/禁用、features/revoke、trials revoke/expire、overview、设备吊销越权用例、部分退款后全额退款拦截、以及全库零「operator 调 owner-only 接口应 403」负向测试。

### D5 webui 视图三深抽（AgentsView / CapabilitiesHubView / ChannelsView）
- P1×3：`agent.selfcheck` 的 `ok=—` 与成功同样式（假成功面，`CapabilitiesHubView.vue:141-144`）；注册表「RPC 报错」与「合法空数组」合并为同一文案；Agents 统计口径依赖后端字段改名即静默 0。P2×5：唯一未走 i18n 的硬编码 kicker；异常串直进 UI；agents.get 空对象也报「已刷新」；并发清空导致 lastUpdatedAt 前移；网关原始错误串未截断直进 DOM。
- 正面确认：三视图 `v-html/innerHTML` 零命中、RPC 命名无漂移。

## 8. 本轮智能体改进交付（全部有新鲜验证证据）

> 边界：「全部有新鲜验证证据」仅限下表 6 项改进各自的实测读数，不覆盖 §6/§9 所列未修复缺陷
> （8 项协同 + 3 项 CLI/编排 + 5 项工具缺陷中仅 grep 一项已修复），也不等于全仓回归全绿。

| # | 改进 | 验证证据 |
|---|---|---|
| 1 | **grep 工具修复**（五路审计排第一的能力缺陷）：`path` 支持单文件（旧实现 file target 经 read_dir 静默失败恒 0 命中）+ 空路径回退文件名 | 回归测试 `grep_path_can_point_to_single_file`；`cargo test -p marguerite-core --lib tools::builtin` **107 passed / 0 failed**（TEST_EXIT=0）；`cargo build` EXIT=0（2m09s）；coordination claims 登记 |
| 2 | **grep 修复在真实审计中兑现**：D3/D4/D5 的行号定位全部改用修复后的 grep 单文件定位，替代了此前被迫依赖的 shell 取证 | D3/D4/D5 报告与所用调用序列 |
| 3 | **多层记忆+知识库真实验证**：ACP `serve` 回环 19091 + JSON-RPC 客户端，5 条项目层记忆写入 `stored:true`，3 次检索（退款 幂等 / grep 工具 / 预算 契约）BM25 全部命中正确条目（score 3.68–8.41） | `.preview/acp-memory-demo.py` 输出全文（边界：仅 5 条项目层记忆 × 3 次查询的小样本，不覆盖其他记忆层与更大语料） |
| 4 | **Bloom 副模型启用**：`model copilot deepseek-flash`（`model current` 确认主+副双通道） | CLI 输出 |
| 5 | **skills 子命令文档漂移修复**：`ranks` / `register-batch` 补入 `docs/cli-reference.md` | `check-doc-cli-drift.py` EXIT=0（28 个嵌套令牌全部解析） |
| 6 | 蜂群失败根因转化：两轮 team 产出直接成为可执行的协同层缺陷清单（见 §6）与「区域→独立会话」可靠形态验证（见 §7） | team1/team2 原文 + D1–D5 成功对照 |

## 9. 更新后的智能体能力修复优先级（合并两轮证据）

1. **`read_file` 加 offset/limit 行窗口参数**（D1–D5 五路共同第一痛点：二次读取被压缩、force 被审批拒、无 offset 导致大文件中段取证盲区）。
2. **doom-loop/熔断器误杀审计负载**：区分「同参失败重试」与「合法批量取证」；非交互模式给自动降级续跑；熔断阈值 15%/60s 对并发或坏路径过敏（D2 两轮被杀、A2/B/D1 各一次）。
3. **子代理分派协议**：目标文本支持显式「区域→代理」映射 + 共享上下文预置 + 零证据即失败的结构化返回 `{status, blocker, partial}`。
4. **修复 usage-exit-0**：`team` 缺参应 exit 2；删掉或兑现 `MARGUERITE_SUBAGENT_TOOL_ROUNDS>64` 的误导提示（要么放开钳制要么改文案）。
5. 反思自检独立预算 + 「空产出即 NO-GO」硬闸。
6. 预算/轮数旋钮写入手册（`MARGUERITE_TURN_MAX_*`、`MARGUERITE_BUDGET_SCALE`、`[[budget:...]]`）。
7. 只读会话模式（工具层拒写）与跨文件符号/OpenAPI↔TS 契约校验工具。

> v2 附注：第二轮所有原始产物保留在 `.preview/agent-audit-D*.md/.json/.log`、`.preview/team1*.md`、`.preview/team2*.md`、`.preview/acp-memory-demo.py`。两轮共 **13 条 P0、18+ 条 P1、12+ 条 P2** 项目发现（含 v1 的 64 条）；智能体侧 8 项协同缺陷、3 项 CLI/编排缺陷、5 项工具缺陷（1 项已修复并验证）。
> 边界：原始产物仅存于本机 `.preview/`（未跟踪目录，不随仓库分发）；「1 项已修复并验证」仅指 grep 工具，其余缺陷未修复。
