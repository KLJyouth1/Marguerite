# 2026-11-07 外部全仓排查对账（只读）

> 对账对象：`docs/audit/2026-11-09-full-problem-sweep.md`（原 2026-11-07 版已合并至 11-09 版）。
>
> 本轮只使用已经取得的报告、三份既有台账、只读 Git 状态/差异、当前源码、ZIP 内容与哈希证据。
> 未运行 cargo / npm / pytest / verify.sh，未执行 checkout / restore / stash / commit。
> 除本对账文档外未写入任何文件。工作树是移动靶；mtime 只能证明文件时间，不能单独证明某个 hunk 的作者。

## 0. 计数、口径与证据等级

### 0.1 报告条目总数

| 级别 | 条数 | 编号口径 |
|---|---:|---|
| P0 | 4 | P0-1…P0-4 |
| P1 | 19 | P1-1…P1-19 |
| P2 | 10 | P2-1…P2-10 |
| P3 | 7 | 原报告未逐条编号，按 7 个项目符号依次补为 P3-1…P3-7 |
| **合计** | **40** | 报告末尾另有的 11 项“已修复 / 非问题”确认在 §4 单列，不重复计入 40 条 |

### 0.2 四类分栏

| 类别 | 含义 | 条数 |
|---|---|---:|
| A · 报告新提 | 三份既有台账中没有同一问题的完整登记；其中可以已经修复、部分修复或未确认，状态另列 | **17** |
| B · 台账已有且当前改动已覆盖 | 既有问题在当前工作树中已看到完整静态修复机制；不等于编译或测试通过 | **2** |
| C · 台账已有且仍未闭合 | 问题仍有效、只修了子项，或当前真实状态未确认 | **20** |
| D · 报告称已修/已确认但磁盘直接不符 | 当前源码能直接反驳报告的修复确认；优先于 A/B/C 归类 | **1** |
| **合计** |  | **40** |

分级复核：P0 为 A0/B1/C3/D0；P1 为 A7/B1/C10/D1；P2 为 A5/B0/C5/D0；P3 为 A5/B0/C2/D0。

“B 类当前改动”只指**当前工作树**，不自动归因于外部会话。P0-3 明确属于既有 Plan 线，时间线见 §1.2。

### 0.3 证据栏含义

- **双边**：报告所述机制与当前源码 / diff / 当前产物同时成立，可据此作静态判断。
- **双边（部分）**：只有部分子断言取得双边证据，其余子断言仍未确认。
- **单边**：只有报告或既有台账证据，本轮没有取得足以确认当前状态的第二边证据；结论必须写“未确认”。
- 所有“已修”均为**静态核销**。本轮没有新鲜编译、测试、真机或生产证据。

## 1. 必须先读的时间线与矛盾项

### 1.1 报告第 3 项“webui 传输层已修”不成立（P1-8 / D）

报告称 `webui/src/lib/rpc.ts:673-692` 已统一 reject `ok:false`。当前代码只在外层 `data.ok` 为假时 reject；当外层 `data.ok=true`、业务层 `data.payload.ok=false` 时，代码把 `data.payload` 交给 `_resolvePending`，而后者无条件 `pending.resolve(value)`，不检查 `payload.ok`。

因此：

- P1-8 的“双层 ok 语义残留”仍然是问题；
- 报告第 3 项“webui 传输层已 fail-closed”与磁盘直接不符；
- 同一根因只在 40 条中计为 P1-8 一次，§4 的确认项不重复增加总数。

### 1.2 Plan 终态改造不得记为外部会话成果（P0-3）

既有 Plan 线在 **11:34** 已记录以下落盘内容，早于外部报告的文件时间 **11:46**：

- `core/src/gateway/methods.rs` 的 `plans_parallel_run_dispatch` 改为立即返回 `accepted:true`，不再以顶层 `executed:true` 冒充完成；
- 后台错误经 `parallel_run_error_code`、`fail_run_after_runner_error`、终态事件与结构化错误帧收口；
- `core/src/plan/runner.rs` 已有完成门禁后统一终态、手动取消和 dispatch 超时等改造。

当前源码仍存在这些机制，但它们属于**我们自己的 Plan 线既有落盘**，不能写成外部会话报告后的修复成果。`methods.rs` / `runner.rs` 后续 mtime 不能推翻这条内容级时间线，也不能用来重新分配作者归属。

### 1.3 多租户是“报告子断言过时 + 根问题未闭合”

- 报告称“新 router 未挂载主应用”，但 `server/app/main.py` 已在 `multitenant_enabled` 时挂载 `multitenant_router`，且该文件时间早于报告；这个子断言已过时，不是报告后的新修复。
- `server/app/multitenant/` 当前仍整目录 `??`，`git ls-files` 为空；已跟踪 `extended.py` 仍顶层导入 `.multitenant.base_url`，P1-4 未闭合。
- `scripts/verify_multitenant_ddl.py` 仍读取 `docs/design/multitenant-v1.sql` 的 10 表，而生产迁移是 24 张 `mt_*` / `mtq_*` 表，P1-5 未闭合。
- CI 与 `verify.sh` 仍没有 `server/tests` / `test_deploy_contract` 引用，`server/` 也未找到依赖清单，P1-6 未闭合。

### 1.4 `sessions.import` 不能核销（P1-14）

当前 `core/src/gateway/sessions_portability.rs` 虽有导入上限、事务回滚、`partial` 等改进，但函数末尾仍无条件返回 `ok:true`。当 `imported=[]`、`skipped` 非空、`total=0` 时仍是成功信封，报告所列“导入全失败仍 ok:true”仍在。对整组 gateway 缺陷更不能写成已闭环。

### 1.5 P1-19 仍成立

- `core/src/gateway/devices.rs` 仍明确返回 `receipts_persistent:false`。
- `core/src/gateway/custom_providers.rs` 的 `headers` 是可序列化字段，`parse_headers` 只校验名称和换行，没有敏感请求头过滤；`provider_row` 又原样返回 `headers`。因此“请求头密钥可落盘并经 RPC 回传”的机制仍在。

### 1.6 门禁与文档只完成了一部分

- README×2 / AGENTS 的 47 项、Rust 文件 691、workbench 73 已同步，P1-9 的 43→47 与 AGENTS 正则措辞可静态核销。
- 但 `scripts/verify.sh` 的 workbench 缺失分支仍写“71 例”，注释也仍有 71；`--all` 块仍只调用 workbench tests/version，没有调用 `check_expert_parity`。所以 P3-1 与 P1-10 不能整项核销。

## 2. 四类逐条落位（40 条）

### A. 报告新提，共 17 条

| 编号 | 问题与当前结论 | 证据等级 | 对账依据 / 未确认边界 |
|---|---|---|---|
| P1-1 | **collab.ssh 注入与 probe 审批：静态已修。** 当前有 `validate_ssh_fields` / `validate_ssh_entry`，add/probe/exec 均校验，probe 与 exec 共用审批门 | 双边 | `collab.rs` 当前源码与 diff 同时证明；运行时利用链和测试未确认 |
| P1-2 | **SSH `-i` 顺序：静态已修。** `build_ssh_args` 在 destination 前加入 `-i <key>`，命令位于最后 | 双边 | 当前函数及回归测试源码存在；实际 ssh 往返未确认 |
| P1-3 | **宝塔覆盖顺序与本地 ZIP：静态已修。** `build_package.py` 先 baota scripts、后 server/scripts；12:12 重建 ZIP 内 migrate 与权威源 SHA256 相同，三列补迁、`migrate_connection`、生产多租户 SQL 均在包内 | 双边 | 构建源码 + 当前 ZIP 双边成立；Linux 旧库升级未确认。报告称“已提交 ZIP”不准确：ZIP 被 `.gitignore` 排除、未跟踪 |
| P1-4 | **tracked 引 untracked 实弹：仍成立。** `server/app/multitenant/` 整目录未跟踪，`extended.py` 顶层导入仍在；提交一致性脚本只扫描 Rust / webui / `verify.sh` | 双边 | 当前 status、`git ls-files`、导入与脚本扫描范围一致 |
| P1-5 | **DDL 守卫验错对象：仍成立。** 守卫读设计稿 10 表，生产迁移为 24 表 | 双边 | 当前 `DDL` 常量与两份 SQL 表清单一致证明 |
| P1-6 | **server 生产面零门禁：仍成立。** CI / verify 无 `server/tests` 引用，未找到 requirements / pyproject | 双边 | 当前调度文本与依赖文件搜索一致；测试真实数量未重算 |
| P1-7 | **Tauri 权限漂移仍有实证，整项数量未复核。** `task_ball_*` 权限文件仍在，`task_overlay_show` 已注册但未见对应权限文件 | 双边（部分） | 当前命令注册与权限文件成立；94/100 命令、消费者总数未确认 |
| P2-1 | **依赖钉定冲突：仍成立。** pyengine 为 `starlette>=0.40`，baota 为 `==0.38.6`，workbench 为宽松下界 | 双边 | 当前 requirements / pyproject 直接证明；是否实际触发未确认 |
| P2-2 | **双 schema 当前内容已同步，但 parity 门禁缺失，故仅部分修复。** 两份 `schema.sql` SHA256 完全相同；未找到 parity 校验入口 | 双边 | 内容漂移子项已消失；长期双源防漂移子项未闭合 |
| P2-3 | **CSP 弱化配置仍在。** `unsafe-inline`、`ws: wss:` 与 `withGlobalTauri:true` 当前仍在 | 双边 | 当前 `tauri.conf.json` 直接证明；实际利用风险未重新评级 |
| P2-4 | **GET `/api/system/update` 零凭据：静态已修。** 当前调用 `rest_authorized`，匿名/错误 token 返回 401，并有对应测试源码 | 双边 | 当前 `server.rs` 与 diff 同时证明；真实 HTTP 测试未运行 |
| P2-5 | **capability-preview 侧车校验：未确认。** 网关仍只检查 32 位十六进制 token 形状 | 双边（部分） | 网关侧双边成立；侧车是否校验真伪与一次性语义未确认 |
| P3-2 | **`.gitignore` 漏洞仍在。** 对报告所列路径 `git check-ignore --no-index` 无命中且 exit 1；artifacts 的 log/png 重新放行与 AGENTS“整目录忽略”表述仍冲突 | 双边 | 当前规则与只读 Git 结果成立；每项是否应忽略属治理决策 |
| P3-3 | **二进制死重仍有，但报告组成写错。** 当前 tracked 为 22 个 wheel、0 个 ZIP，其中 5 个 Windows wheel；ZIP 被忽略 | 双边 | `git ls-files` 与 check-ignore 直接证明；是否删除及兼容影响未确认 |
| P3-5 | **`check-version-sync.py` 缺 stdout UTF-8 重配置：仍成立。** 当前未见 `sys.stdout.reconfigure` | 双边 | 当前脚本与已有 diff 均未显示该修复；现有 website 复检 diff 是另一问题 |
| P3-6 | **构建日志残留存在，但当前是 10 个，不是“十余个”。** 尚未见清理证据 | 双边 | 当前 Glob 计数为 10；是否还有其它命名形式未扩大扫描 |
| P3-7 | **99 条 unknown 凭据与其余公开仓库：未确认。** 本轮未联网、未重新扫描账号或密钥有效性 | 单边 | 只有报告与既有暴露事件背景，不写成当前远端事实 |

### B. 台账已有且当前改动已覆盖，共 2 条

| 编号 | 既有台账 | 当前静态结论 | 证据等级 / 归属 |
|---|---|---|---|
| P0-3 | supervisor P0-3/P0-4；PlanRun 终态诊断 | **静态机制已覆盖。** 并行后台失败收口、`accepted:true`、门禁后统一终态、手动取消与 dispatch 超时均存在 | 双边；属于既有 Plan 线 11:34 落盘，不是外部会话成果。编译/测试未确认 |
| P1-9 | backlog #8/#29/#64/#121；doc-claims E13 | **报告所指双重必红的两处触发条件已修。** README×2 与 AGENTS 已写 47，AGENTS 使用脚本正则要求的“47 项检查” | 双边；静态核销。未重跑 `check-test-baselines.py`，其它基线是否漂移未确认 |

### C. 台账已有且仍未闭合，共 20 条

| 编号 | 既有台账 | 当前结论 | 证据等级 / 未确认边界 |
|---|---|---|---|
| P0-1 | supervisor §4.2/§6；公开暴露事件背景 | **未确认。** 本轮未检查远端可见性、吊销、轮换或历史改写 | 单边；不能把报告时的 PUBLIC / key 状态写成当前远端事实 |
| P0-2 | supervisor P0-1；backlog #135 | **结构性阻断仍有依据，当前 hits 数未确认。** 已有日志为 1374/1321/new53；fail-stop 仍在，未见基线闭环 | 双边（部分）；未重跑硬编码脚本，不能给出当前命中数 |
| P0-4 | supervisor P0-5；backlog #117 | **未确认 / 未闭合。** 本轮未重新验签、未构建更新包；脚本中仍未见 latest.json 生成闭环 | 单边为主；只有既有探针和当前脚本缺口，不作当前签名有效性结论 |
| P1-10 | supervisor P1-9/P1-10 | **仍成立。** CI 未见所列本地门禁；`--all` 仍漏 `check_expert_parity` | 双边；当前 CI 与 verify 调度直接证明 |
| P1-11 | supervisor P0-6；backlog #5/#26/#87 | **当前红集合未确认。** 本轮按约束未跑 core/webui 测试 | 单边；保留旧基线，不宣称当前通过或当前失败数 |
| P1-12 | supervisor P0-2；backlog #123 | **仍成立。** 当前恰好 10 个 staged(A)，对应 `git ls-tree HEAD` 无输出 | 双边；当前 index 与 HEAD 对账直接证明 |
| P1-13 | supervisor P1-9/P1-10；buildchain 缺陷族 | **只修子项，整组未闭合。** verify 的 UNVERIFIED>0 exit 1 已落盘，但 Python 引用盲区等仍在，其余子项未逐一复核 | 双边（部分）；不能把门禁族整体核销 |
| P1-14 | supervisor gateway 施工线；manual-sweep-gateway-tui | **仍成立。** `sessions.import` 全失败时仍 `ok:true`，其它约 50 项未逐一复验 | 双边（部分）；至少有当前源码反证阻止整组关闭 |
| P1-15 | supervisor P1-1；多租户收敛登记 | **整组未闭合，但“router 未挂载”子断言过时。** 双权威、真实支付 501 等未看到闭环 | 双边（部分）；router 挂载早于报告，不记为外部修复 |
| P1-16 | supervisor P1-2/3/4；backlog #127/#128 | **未闭合。** 可靠性开关默认仍全 false；G1–G5/G8 的测量状态未重新实测 | 双边（部分）；其余测量结论未确认 |
| P1-17 | supervisor P1-5/P1-15；backlog #27/#105/#117 | **未闭合。** `package_app.cmd` 当前仍有 1800 个 U+FFFD；其它打包子项未重新运行 | 双边（部分）；不宣称整组原样未变 |
| P1-18 | supervisor P1-16/P1-17 | **当前生产状态未确认。** 本轮未查 DNS、SMTP、SSL、支付、磁盘实时余量 | 单边；没有新鲜生产证据 |
| P1-19 | supervisor §5.5；gateway sweep | **仍成立。** `receipts_persistent:false` 与未脱敏 headers 落盘/RPC 返回机制均在 | 双边；当前源码直接证明 |
| P2-6 | backlog #113/#114/#125；supervisor P2-3 | **strict 机制已修，但全量 e2e 当前结果未确认。** reporter 默认 strict，`UNVERIFIED>0` 置 exit 1 | 双边（部分）；未运行 e2e |
| P2-7 | supervisor P1-6/P1-7/P1-8 | **未确认整组状态。** 本轮未逐控件复核，也没有组合构建证据 | 单边；不写成全部仍在，也不写成已修 |
| P2-8 | backlog #97/#109/#118/#129 | **未闭合。** `sandbox/rpc.rs::serve_http` 仍只见定义；既有 B9/D4 接线债未看到闭环 | 双边（部分）；McpServer 全部构造点未重新穷举 |
| P2-9 | doc-claims §一；backlog #116 | **跳过机制已改，当前测试红绿未确认。** conftest 按模块路径豁免并汇总 SKIPPED，不再是旧调用形状判断 | 双边（部分）；未运行 pyengine 测试 |
| P2-10 | supervisor P1-10/P1-11 | **仍成立。** 路由清单脚本当前仍 `??` 且不在 `git ls-files`；相关测试入口未看到新增接线 | 双边；当前 tracking 与调度直接证明 |
| P3-1 | backlog #8/#29/#64/#121；doc-claims | **部分修复，不能关闭。** 47/691/73 已同步，但 verify 缺失分支和注释仍写 71 | 双边；当前文档与 verify 同时证明 |
| P3-4 | supervisor P1-12/P1-13/P2-1 | **未闭合。** artifacts 链接仍在，website claims 脚本未覆盖 `data-proof="tools"`；大文档体积本轮未重测 | 双边（部分）；大文档当前字节数未确认 |

### D. 报告称已修/已确认但磁盘直接不符，共 1 条

| 编号 | 报告确认 | 当前反证 | 证据等级 |
|---|---|---|---|
| P1-8 | “webui 传输层已修，`rpc.ts` 统一 reject `ok:false`” | 外层成功时 `_resolvePending(data.payload)` 直接 resolve，未检查业务 `payload.ok:false`；双层 ok 风险仍在 | 双边；报告机制与当前源码直接冲突 |

## 3. 指定文件与报告后改动核验

| 文件 / 文件组 | 当前核验结果 | 归因与边界 |
|---|---|---|
| `core/src/gateway/collab.rs` | 字段校验、旧台账条目复检、probe 审批、`-i` 前置及测试源码均已落盘 | P1-1/P1-2 静态核销；实际 ssh 与审批运行测试未确认 |
| `core/src/gateway/server.rs` | `/api/system/update` 已补 `rest_authorized` 与 401 分支 | P2-4 静态核销；该文件还有其它改动，不全部归因外部 |
| `deploy/baota/build_package.py` | server/scripts 后写入，同名覆盖顺序正确 | 静态源码确认 |
| `deploy/baota/marguerite-site-1.0.0.zip` | 本地 ZIP 已重建；migrate/schema 与权威源哈希一致，多租户 SQL 在包内 | 当前产物确认；ZIP 是 ignored/untracked，不是报告所称“已提交 ZIP”；安装升级未确认 |
| `deploy/baota/db/schema.sql` + `server/db/schema.sql` | 两文件 SHA256 相同 | 内容同步已落实；parity 门禁未落实 |
| `README.md` / `README.zh-Hans.md` / `AGENTS.md` | 47 项、691、73 等当前事实已同步 | P1-9 可静态核销；不据此宣称 47 项全绿 |
| `scripts/verify.sh` | workbench 主检查名改 73，UNVERIFIED 非零退出等机制存在 | 缺失分支仍 71，`--all` 漏 expert parity；仅部分落地 |
| `core/src/gateway/methods.rs` | `accepted:true`、后台失败收口与测试模块存在；`models.local.deploy` 另有 async 调度改动 | Plan 部分内容属既有 Plan 线 11:34，不记外部成果；P1-8 仍未闭合 |
| `core/src/plan/runner.rs` | 门禁后统一终态、取消、超时等机制存在 | 同上；编译与测试未确认 |
| `core/src/gateway/sessions_portability.rs` | 截断标记、事务回滚、`partial` 等改进存在 | 全失败仍 `ok:true`，P1-14 不闭合 |
| `core/src/gateway/ops_dispatch.rs` | `RESERVED_REQUEST_FIELDS`、配置主机解析与校验等当前存在 | 未重跑硬编码门禁，P0-2 当前 hits 与基线结果未确认 |
| `server/app/multitenant/admin.py` / `api.py` | 当前有角色保护、审计/配额逻辑、常量与 busy timeout 等 | 整目录未跟踪，无法以 `git diff` 分出报告后 hunk；具体作者与“已修”范围未确认，且不改变 P1-4/P1-5/P1-6 |
| `scripts/check-commit-consistency.py` | 当前仍有 Python 树盲区；staged-empty 检查存在 | 文件时间早于报告，未看到报告后修复；P1-4 仍在 |
| `scripts/verify_multitenant_ddl.py` | 仍读设计稿 10 表 | 文件时间早于报告，P1-5 仍在 |
| `scripts/check-version-sync.py` | 未见 stdout UTF-8 重配置；已有 website 复检 diff 属另一机制 | 文件时间早于报告，P3-5 仍在 |
| `scripts/check-test-baselines.py` / `check-hardcoded-values.py` | 本轮只读脚本机制，没有新鲜执行结果 | 当前脚本执行结论未确认 |

## 4. 报告末尾 11 项“已修复 / 非问题”复核

这些确认项不进入 40 条计数；C-3 与 P1-8 是同一根因。

| 确认编号 | 当前结论 | 依据与边界 |
|---|---|---|
| C-1 网关绑定 | **静态相符** | 生产监听回环、node 对 0.0.0.0/公网拒绝的当前代码仍在；未启动网关 |
| C-2 网关鉴权 | **静态相符（按报告范围）** | WS/REST token、Origin 等机制存在；capability-preview 是具名例外，P2-5 的侧车校验仍另行未确认 |
| C-3 webui fail-open 传输层 | **不相符** | `payload.ok:false` 在外层 `ok:true` 时仍被 resolve，见 P1-8 |
| C-4 e2e UNVERIFIED 假绿机制 | **静态相符** | reporter 默认 strict 且 UNVERIFIED 非零置 exit 1；全量 e2e 未运行 |
| C-5 pyengine test_ci 旧跳过机制 | **机制静态相符，测试未确认** | 当前按模块路径与缺失前置豁免并显式汇总 SKIPPED；未重跑测试 |
| C-6 workbench `/health` | **静态相符** | 实现与打包探测均使用 `/api/health`；未启动 staged 服务 |
| C-7 gui/src 守卫、splash 链、gui job | **部分相符，CI 未确认** | `verify:no-frontend`、splash/回环相关源码存在；未运行 gui job，也未重算全部 7 个不变量 |
| C-8 `[SKIP]` 不等于通过 | **静态相符** | verify 的 UNVERIFIED 非零 exit 1 与已有 gate-coverage 日志相符；本次未重跑 |
| C-9 版本同步与工作树密钥扫描 | **历史日志相符，当前新鲜结果未确认** | 已有日志分别显示 15 处 0.2.22、11684 文件扫描通过；本轮未重跑，不能外推当前树仍干净 |
| C-10 Python 安全面 | **未确认** | 本轮没有重新穷举所有命中及数据流，不用“未见反例”冒充整面安全 |
| C-11 webui v-html/XSS 面 | **未确认** | 本轮没有逐处复核 20+ 渲染链与消毒顺序，不作全量无问题结论 |

## 5. 文件冲突清单：必须先停手或由负责线串行

| 冲突组 | 外部会话触及 / 当前有报告后 mtime 的文件 | 与既有负责范围的冲突 | 处置 |
|---|---|---|---|
| Plan 终态与并行调度 | `core/src/plan/runner.rs`；`core/src/gateway/methods.rs` 的 `plans_parallel_run_dispatch`；并需把 `core/src/plan/mod.rs` 视为同一事务组 | 既有 Plan 线正在统一预检—执行—终态；11:34 已有同区域实现 | **冻结。** 不再叠加第二套终态修法，由 Plan 线统一编译/回归 |
| gateway / TUI 扫描与网关假成功 | `collab.rs`、`methods.rs`、`sessions_portability.rs`、`ops_dispatch.rs`、`server.rs` | 既有 gateway/TUI 线负责 `core/src/gateway/**`；`methods.rs` 还是其只读保护区 | **冻结代码编辑。** 已落盘的 P1-1/P1-2/P2-4 只交负责线做定向验收 |
| server 多租户 | `server/app/multitenant/admin.py`、`api.py` 及其迁移；并关联 `main.py`、`extended.py` | 多租户型线仍在收敛唯一租户/配额/登录权威；目录整包 untracked，无法可靠区分 hunk 归属 | **冻结。** 先由负责线决定 tracking 与权威 schema，再谈 DDL/测试门禁 |
| 宝塔与发布包 | `deploy/baota/build_package.py`、`deploy/baota/db/schema.sql`、本地 ZIP；关联 `server/db/schema.sql` | 打包链/构建链负责发布可重复性，server 线又拥有权威 schema | **串行。** 不再重建/覆盖 ZIP；由负责线做旧库升级与安装冒烟 |
| 文档与统一门禁 | `README.md`、`README.zh-Hans.md`、`AGENTS.md`、`scripts/verify.sh` | 文档对账线与最终门禁线共享 47 项、测试基线和调度计数；buildchain 也扫描 verify | **串行。** 先恢复可执行门禁，再由一次新鲜证据统一改数 |
| 既有脚本负责范围 | `check-commit-consistency.py`、`verify_multitenant_ddl.py`、`check-version-sync.py` 等 | 文件本身未见报告后 mtime，但分属 buildchain / Harness / 多租户线 | 不新增“外部已修”归因；后续改动先过对应负责线 |

冲突只证明**所有权重叠与合并风险**，不等于已经定位编译错误。本轮没有运行 cargo，也没有取得新的编译错误日志；当前树“为什么编译不过”的具体根因仍是**未确认**。

## 6. 队列建议

### 6.1 可立即并入队列，且不触碰上述热文件

1. **P2-1**：统一 pyengine / baota / workbench 依赖钉定策略，先解决 starlette 约束冲突。
2. **P2-3**：评审并收敛 Tauri CSP 与 `withGlobalTauri` 暴露面。
3. **P3-2**：修 `.gitignore` 与 artifacts 证据放行政策表述，避免治理规则自相矛盾。
4. **P3-5**：给 `check-version-sync.py` 补显式 UTF-8 stdout 重配置；该脚本未见报告后改动。
5. **P3-6**：登记并清理 10 个 `_tauri_build_*.log`，按实际数量验收，不沿用“十余个”。
6. **P1-7**：先做只读 Tauri 命令/消费者/权限三方清单，再决定删除、接线或授权；当前不直接改 GUI。
7. **P2-5**：沿 pyengine 侧车读取 capability token 的真实校验链，先取证后改。
8. **P0-1**：单列为账号/密钥处置事项；吊销、轮换、仓库可见性和历史改写需要相应外部权限，本轮未确认。

### 6.2 已有静态修复，只交负责线验收，不再追加实现

- P1-1 / P1-2：由 gateway 线做非法字段、旧台账、probe 拒绝与真实参数顺序回归。
- P1-3：由宝塔/发布线做旧库升级、启用多租户后的建表与安装包冒烟。
- P2-4：由 gateway 线做匿名、错误 token、正确 token 及侧车失败状态的 HTTP 回归。
- P0-3：由 Plan 线统一验证四态一致、后台 Err/panic、取消与超时；不得记外部成果。
- P1-9：待获得新鲜日志后跑基线对账；当前只核销 47 项文本与正则触发条件。

### 6.3 因文件冲突必须先停手

- P0-2 的 collab/ops/runner/methods 相关清理与硬编码基线处置；
- P0-3 的任何第二套 Plan 终态实现；
- P1-4 / P1-5 / P1-6 / P1-15 的 server 与多租户实现；
- P1-8 的后端 envelope 改造及 P1-14 的 gateway 修复；
- P1-9 / P1-10 / P3-1 涉及 README、AGENTS、verify 的继续改数或调度；
- P1-3 / P2-2 涉及宝塔 ZIP、build_package、权威 schema 的继续写入。

## 7. 本轮明确未确认事项

- 当前 Rust / WebUI / Python 编译与测试状态，以及“树为什么编译不过”的具体错误根因；
- 当前硬编码 hits/baseline/new 的实时数字；
- 当前 core/webui/pyengine/e2e 的真实红绿全集；
- SSH 真实利用链、审批运行链与 ssh 往返；
- 宝塔 ZIP 在 Linux 旧库上的升级与多租户启用结果；
- capability token 的侧车真伪校验；
- updater 当前签名有效性、生产 DNS/SSL/SMTP/支付、远端仓库可见性和密钥有效性；
- 报告 P2-7 整组控件、C-10 Python 安全面、C-11 XSS 面的完整当前状态。

以上均不得写成“应无问题”或“已核销”。
