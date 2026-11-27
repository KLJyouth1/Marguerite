# Marguerite 全产品主问题台账（2026-11-07）

> 目的：六份外部材料与本地近期审计的唯一对账入口。同一根因只保留一条；旧编号全部保留在外部来源列，后续状态只在本文件续写，不再另起“全量问题清单”。
>
> 证据边界：本台账以**当前工作树**为准，不以 HEAD 或外部材料截图代替当前代码。标记“静态已修”只表示当前源码已有修复机制，不等于编译、测试、真机或生产验证通过。标记“未确认”的条目不得当成已复现缺陷。未运行 `verify.sh --clean --all` 前，本文件不构成全仓完成声明。

## 0. 来源、去重与状态口径

### 0.1 外部材料编号

| 编号 | 材料 | 使用方式 |
|---|---|---|
| E1 | `Marguerite-改进backlog-2026-11-07.csv` | 44 行逐项映射；相同根因与 E2–E6 合并 |
| E2 | `2026-11-07-full-product-audit.md`（附件版） | 桌面、会话、UI、官网、后台、代码质量逐项映射 |
| E3 | `Marguerite-全面审计与下一代模型接驳-2026-11-07.md` | 模型接驳、记忆、44 项附录与工程缺口 |
| E4 | `2026-11-07-frontier-model-readiness.md`（附件版） | 前沿档案、1M、思考档、成本、引用、协作 |
| E5 | `Marguerite-upgrade-blueprint-20261107.md` | 模型/竞品差距与 A–G 改造包；路线建议不冒充现存缺陷 |
| E6 | `找出本项目所有问题_2026-11-07_12-22.md` | 采用其中五路审查报告与 40 条汇总；工具调用日志不重复计数 |

### 0.2 本地对账编号

| 编号 | 本地材料 | 主要用途 |
|---|---|---|
| L1 | `docs/audit/2026-11-09-full-problem-sweep.md` | E6 的本地 40 条基线（原 11-07 版已合并） |
| L2 | `docs/audit/2026-11-07-external-sweep-reconciliation.md` | 静态修复、冲突与热文件归属 |
| L3 | `docs/audit/2026-11-07-agent-orchestration-and-memory.md` | LOOP/ORCH/MEM 与 R0–R10 归属 |
| L4 | `docs/audit/2026-11-07-interaction-detail-sweep.md` | I-001～I-011 与界面走查归属 |
| L5 | `docs/audit/2026-11-07-memory-layer-effectiveness.md` | 经验库、行为隔离、滚动摘要与 tiered 实测 |
| L6 | `docs/audit/2026-11-06-backlog-triage.md` | 139 条历史台账、29 条高优先未开工项 |
| L7 | `docs/architecture/2026-11-07-collaboration-model.md` | 多人/团队/云端协作现状与目标边界 |
| L8 | `docs/research/2026-11-07-competitor-landscape/06-improvement-backlog.md` | 商业、定价、组织、知识生态归属 |
| L9 | `docs/research/2026-11-07-harness-{capability-matrix,mechanism-plan}.md` | 工具/技能/记忆/上下文差距与验收口径 |
| L10 | `docs/research/2026-11-07-multimedia-workbench/04-action-rollout-plan.md` | 动作桥接归属及六命令真实验证边界 |
| L11 | `docs/audit/2026-11-06-{supervisor-report,measurement-gap-register,manual-sweep-*}.md` | 发布、测量、网关、打包与历史缺陷证据 |

### 0.3 归属缩写

- **界面线**：界面交互细节全量走查（I-001～I-011），本任务不重复修。
- **输入框线**：输入框内联引用与草稿保全，含 chip、附件、草稿、窗口/思考档发送前面板。
- **能力/KB 线**：能力面完整度普查与知识库闭环。
- **竞品/官网线**：竞品商业布局与官网情报，含 BILL/TRUST/ORG/ECO/CHANGE 等 backlog。
- **编排记忆线**：智能体编排与记忆 R0–R10；R0/R1 正在实施。
- **协作线**：多人团队协作与云端同一项目架构。
- **模型线**：模型能力吸收七项、前沿档案与模型协议。
- **EDG 线**：EDG 模型身份指纹、HarnessMM 与测量校准。
- **动作桥接线**：首批六条动作桥接及后续 A/F/M 动作面。
- **既有工程线**：Plan、gateway/TUI、server 多租户、打包发布、文档/最终门禁、E2E/CI、接线审计等，按 L2/L6 归属。
- **无人认领**：本轮对账未发现明确在跑工作线；只有其中 P0/P1 且不碰禁区的条目才允许进入本批。

### 0.4 状态定义

- **未闭环**：当前代码或可信近期证据仍证明问题存在。
- **部分闭环**：某些子断言已修，但根问题或验收仍缺。
- **静态已修待验证**：当前源码有完整修复机制，尚无本轮运行证据。
- **未确认**：只有外部/历史证据，或必须真机、真实模型、生产账号才能判定。
- **设计缺口**：目标能力没有生产闭环；不与代码回归混为一谈。
- **冲突/非缺陷**：外部断言与当前代码或其自身证据冲突，不得照抄成修复任务。
- **外部阻塞**：需要账号、证书、密钥轮换、PSP、DNS、Linux、真实多机或用户数据授权。

### 0.5 三方结论（强制四选一）

主表每行在“三方结论”列只取下列一个值；“状态/边界”保留具体验证缺口，不能用宽泛的“基本完成”代替。

| 三方结论 | 判定标准 |
|---|---|
| **真做完** | 当前磁盘实现与对应日志/产物同时存在，且证据覆盖该行的精确范围。只允许 scoped 完成，禁止外推全仓、全模型、全平台或全产品完成。 |
| **半截** | 已有实现、静态修复或部分运行证据，但编译/测试/真机/生产/覆盖范围至少一项未闭合。仅有测试源码没有运行日志时，最高只能记半截。 |
| **没做** | 当前问题/目标没有可核销的完成交付；包括未实现、未修复、路线建议和 NOT_RUN。 |
| **宣称不符** | 报告断言与磁盘直接冲突，或报告把事项写成“已确认/已验证/已修复”却找不到对应日志/产物。此结论不证明相反问题不存在，须继续读状态/边界。 |

判定纪律：报告自述不是独立证据；旧日志只证明旧快照；静态代码只证明当前机制；运行结果必须能定位到具体文件。六份材料中的同一问题沿用主表一个 MIL ID，宣称核销表只记录交付断言，不重复计数。

## 1. 外部材料与当前代码的关键冲突

| 冲突点 | 外部原断言 | 当前代码事实与处置 |
|---|---|---|
| 主回复流式输出仍锁 4096 | E1 P0-01；E3 §3 P0-1 | `core/src/model/router.rs:702-725` 已有 `primary_for_turn → with_adaptive_profile`，故障链也从同一 primary 构造。改记 **MIL-181 静态已修待验证**，不重做。 |
| Anthropic Max 只有 8192 | E1 P0-04；E3 §3 P0-4 | `core/src/model/thinking.rs:67-77` Max=64K，`llm.rs:3507-3525` 对 Anthropic 预算封顶 32K 并保证 `budget < max_tokens`。外部“8192”已过期；是否满足各型号真实 API 仍未验证。 |
| 窗口状态完全未持久化 | E2 关键#2、D-01 | `gui/src-tauri/src/lib.rs:512-615,4704-4706,5728-5737,5770-5773` 已有保存/恢复、最大化、多屏可见性检查。记 **静态已修待真机**，不引入第二套插件实现。 |
| 两份 `webui/dist` 是可直接删除的重复打包 | E2 关键#10、D-02 | `build.frontendDist` 服务 Tauri 本地启动资源，`bundle.resources` 服务运行时网关/安装目录；`build.rs:260-291` 还维护侧车 static/dist。**不是可机械去重项**，改记冲突/设计复核，不删。 |
| SSH 选项注入、probe 无审批、`-i` 顺序错误 | E6 core#1/#2；L1 P1-1/P1-2 | `core/src/gateway/collab.rs:77-98,196-226,266-299` 已有字段校验、`-i` 前置、probe/exec 共审批及测试源码。记静态已修待运行。 |
| 宝塔旧脚本仍覆盖权威脚本 | E6 Python#1；L1 P1-3 | `deploy/baota/build_package.py:32-35` 已先 baota 后 server；本地 ZIP 哈希证据见 L2。记静态已修待 Linux 升级验证。 |
| WebUI 传输层已统一拒绝所有 `ok:false` | E6 webui#3；L1 “已修复”#3 | `webui/src/lib/rpc.ts:673-676,746-750` 在外层 `data.ok=true` 时直接 resolve `data.payload`，不检查业务 `payload.ok`。外部“已修”不成立，保留 **MIL-009**。 |
| 多租户新 router 未挂载 | E6 未决#29；L11 P1-1 | 当前 `server/app/main.py` 已有条件挂载（L2 §1.3 复核）。该子断言过期；双权威、未跟踪目录、DDL 与生产支付仍未闭环。 |
| 经验层正常保存与主对话仍读两个库 | L5 初版；旧记忆审计 | `core/src/gateway/chat.rs:2219-2222` 已读 `marguerite_experience.db` 并执行旧库迁移。记静态已修待本轮回归，不重复修。 |
| 行为记忆仍全局串会话 | L9 §3；L5 初版 | `core/src/gateway/chat.rs:2248-2253` 已使用 `recent_session_events`。记静态已修待本轮回归。 |
| `verify.sh` 的 SKIP 仍可静默算通过 | E6 门禁#7；L1 旧结论 | L2 已复核 `UNVERIFIED>0 → exit 1`。旧机制已修，但当前全量结果仍未知，不把 SKIP 计 PASS。 |
| workbench `/health` 仍 404 | E6 Python 历史项 | 当前实现与打包探测均为 `/api/health`（L1/L2）。记静态已修待启动验证。 |
| README/AGENTS 仍是 43 项且正则失配 | E6 门禁#2；L1 P1-9 | 当前已写 47 项且措辞符合脚本（L2 §1.6）。只核销文本触发条件，不宣称 47 项全绿。 |
| “1M 引擎完全没入口” | E4 §0.3 | `turn_budget` 已有会话覆盖与 active 档案解析，`sessions.patch` 可写 `contextWindow`；真正缺口是 Auto 可见决策、发送前来源与成本/裁剪账，不得改写成“引擎只有 64K”。 |
| `withGlobalTauri` 与 `ws/wss` 可无条件关闭 | E2 D-03；E6 webui CSP | 当前 WebUI 的桌面桥依赖 `__TAURI__`，设置也允许用户配置远程 WS。只能先修独立可证的 `unsafe-inline`，其余须做迁移矩阵，不能一刀切造成桌面功能回退。 |

## 2. 主问题台账

### A. 发布、门禁、安全与工程正确性

| ID | 问题描述 | 维度 | 严重度 | 证据位置 | 外部来源 | 归属 | 三方结论 | 状态/边界 |
|---|---|---|---|---|---|---|---|---|
| MIL-001 | 历史真实密钥的吊销/轮换、仓库可见性与历史改写没有完成证据；工作树扫描干净不代表历史闭环 | 代码质量 | P0 | L1 P0-1；L11 公开暴露事件 | E6 安全#1/#4 | 安全处置线 | 没做 | 外部阻塞；远端与密钥有效性未确认 |
| MIL-002 | 硬编码门禁基线满额且新命中/失效会 fail-stop，导致 `--all` 到不了构建测试 | 代码质量 | P0 | `scripts/check-hardcoded-values.py`；L1 P0-2 | E6 门禁#1 | 文档/最终门禁线 | 没做 | 未闭环；当前 hits 数未重测 |
| MIL-003 | PlanRun 预检早退、并行先报执行、完成门禁后多终态分叉与 dispatch 超时 | 会话逻辑 | P0 | `core/src/plan/runner.rs`；`core/src/gateway/methods.rs`；L1 P0-3 | E6 core#13 | Plan 线 | 半截 | 静态机制已覆盖，编译/回归未确认；禁区不碰 |
| MIL-004 | updater 私钥/公钥签名匹配、安装包 Authenticode、public 包与 latest.json 闭环未证实 | 桌面端 | P0 | L11 P0-5；L6 #117 | E6 安全#5、gui#26 | 打包发布线 | 没做 | 外部阻塞；需签名材料与真实更新链 |
| MIL-005 | tracked `server/app/extended.py` 引用整棵 untracked multitenant；提交一致性扫描又不覆盖 Python | 代码质量 | P1 | `server/app/extended.py:26`；`scripts/check-commit-consistency.py:333-338` | E6 门禁#3 | server 多租户 + 构建链 | 没做 | 未闭环；热区冻结 |
| MIL-006 | 多租户 DDL 守卫读取设计稿 10 表，而非生产迁移 24 表 | 后台与商业 | P1 | `scripts/verify_multitenant_ddl.py`；`server/app/multitenant/migrations/001_init.sql` | E6 Python#2 | server 多租户线 | 没做 | 未闭环 |
| MIL-007 | `server/tests`（含部署契约）未进入 verify/CI，server 又缺独立依赖清单 | 后台与商业 | P1 | `server/tests/**`；`.github/workflows/ci.yml`；`scripts/verify.sh` | E6 Python#2/#3 | server + 构建链 | 没做 | 未闭环 |
| MIL-008 | Tauri 注册命令、webview 消费者与 capability 三方漂移；含陈旧 `task_ball_*` 权限文件 | 桌面端 | P1 | `gui/src-tauri/src/lib.rs`；`permissions/autogenerated/**`；`capabilities/**` | E6 webui#1；L1 P1-7 | 无人认领 | 没做 | 未闭环；先做逐命令保留/删除/授权清单，禁止批量删命令 |
| MIL-009 | 双层 `ok`：外层成功可携带业务 `payload.ok:false`，WebUI `_resolvePending` 不检查业务层 | 会话逻辑 | P1 | `webui/src/lib/rpc.ts:673-676,746-750`；gateway envelope | E6 core#3；L2 D | gateway/TUI + RPC 客户端线 | 没做 | 未闭环；后端 methods 禁区不碰 |
| MIL-010 | CI 与本地 47 项门禁不对称，`--all` 还漏 workbench expert parity | 代码质量 | P1 | `.github/workflows/ci.yml`；`scripts/verify.sh` | E6 CI#6；L1 P1-10 | E2E/CI + 最终门禁线 | 没做 | 未闭环 |
| MIL-011 | core/webui 当前真实红绿全集未知，历史 7/8、9/10 红不能冒充本轮结果 | 代码质量 | P1 | L6 §2；L11 §3.2 | E6 core#14；E1 P0-09 | 最终门禁线 | 宣称不符 | 未确认；只认新鲜 `--clean --all` |
| MIL-012 | staged(A)/HEAD 缺文件可令 fresh clone 或部分提交组合缺实现 | 代码质量 | P1 | `core/src/harness/{mod,decision_guard,quality_gate}.rs`；治理守卫 | E6 CI#7 | Harness + 提交一致性线 | 没做 | 未闭环；当前 Git 状态需随提交复核 |
| MIL-013 | 门禁自身缺陷族：intent-to-add、侧车冒烟错误码、空目录产物、release 覆盖、批处理 dry-run 副作用等 | 代码质量 | P1 | L11 buildchain A1-A14；L1 P1-13 | E6 门禁#6/#9/#10 | 构建链线 | 半截 | 部分闭环，不能整组核销 |
| MIL-014 | gateway 既有静态缺陷族（幂等、steer/abort、导入全失败成功、帧限、插件生命周期等）未统一收口 | 会话逻辑 | P1 | L11 manual-sweep-gateway-tui；L1 P1-14 | E6 core#15 | gateway/TUI 线 | 没做 | 未闭环；本任务不追加第二套实现 |
| MIL-015 | 多租户双租户、双配额、双登录权威与真实支付 501 | 后台与商业 | P1 | L11 multitenant-design-convergence；L1 P1-15 | E6 Python#29 | server 多租户线 | 半截 | 部分闭环；router 挂载子断言已过期 |
| MIL-016 | Harness 测量/校准缺口：守卫未接生产、质量收益未证实、工具可靠性测量不足 | 架构 | P1 | L11 measurement-gap-register；L1 P1-16 | E6 core#16/#17/#18 | EDG/Harness 线 | 没做 | 未闭环；不得宣称跑赢 87.93% |
| MIL-017 | 打包链损坏与半事务：package_app 乱码、配置改写回滚、缓存、安装器、桌面回滚等 | 桌面端 | P1 | L1 P1-17；L11 P1-5/P1-15 | E6 gui#23/#24/#25 | 打包发布线 | 没做 | 未闭环 |
| MIL-018 | 生产部署、DNS/SSL/SMTP/真实支付与宝塔验收没有新鲜证据 | 后台与商业 | P1 | L1 P1-18；L11 P1-16 | E6 Python#30 | 运维/官网线 | 没做 | 外部阻塞 |
| MIL-019 | 设备审计回执 `receipts_persistent:false`，重启后不可查 | 代码质量 | P1 | `core/src/gateway/devices.rs`；L2 §1.5 | E6 安全#3 | gateway/TUI 线 | 没做 | 未闭环 |
| MIL-020 | custom provider 请求头可含密钥并落盘/RPC 回传 | 代码质量 | P1 | `core/src/gateway/custom_providers.rs`；L2 §1.5 | E6 安全#2 | gateway/TUI 线 | 没做 | 未闭环 |
| MIL-021 | pyengine/baota/workbench 依赖钉定冲突，尤其 Starlette 下界与精确旧版互斥 | 代码质量 | P2 | `pyengine/pyproject.toml`；`deploy/baota/requirements.txt`；workbench requirements | E6 Python#3；L1 P2-1 | 无人认领 | 没做 | 未闭环；运行后果未评估，非本批高优 |
| MIL-022 | Tauri `script-src 'unsafe-inline'` 扩大 XSS 执行面；本地 splash/index 存在内联脚本 | 桌面端 | P1 | `gui/src-tauri/tauri.conf.json:28`；`webui/public/{splash.html,splash.js,theme-boot.js}`；`webui/index.html`；`E:\agent-work\master-issue-ledger\b1-csp-green-{selfcheck,main}.log` | E2 D-03；E6 webui CSP | 无人认领 | 半截 | 半截：脚本已外置、inline 已移除，19/19 自检与 GUI 配置检查 exit 0；WebUI 构建未取得结果 |
| MIL-023 | `withGlobalTauri:true` 与 `connect-src ws: wss:` 的全局 IPC/远程连接面需按真实依赖收敛 | 桌面端 | P1 | `tauri.conf.json:13,28`；`webui/src/platform/desktopBridge.ts`；连接设置 | E2 D-03；E6 webui CSP | 桌面壳线候选，非本批 | 半截 | 部分确认；不能无条件关闭造成回退 |
| MIL-024 | capability-preview 免网关 token 的安全性依赖侧车真伪校验，当前只完成网关形状检查 | 架构 | P2 | `core/src/gateway/sidecar_proxy.rs:138-150` | E6 core#5；L1 P2-5 | pyengine/gateway 线 | 宣称不符 | 未确认；需侧车链证据 |
| MIL-025 | E2E 没有新鲜全量证据；GREEN/backlog 手打常量与实际 spec 集合漂移 | 代码质量 | P1 | `webui/test-results/.last-run.json`；`scripts/verify.sh`；L6 #113/#114/#125 | E6 webui#2 | E2E/CI 线 | 宣称不符 | 未确认 + 未闭环 |
| MIL-026 | WebUI 失败不可见/死控件族：MetaSkill、任务球、Onboarding、记忆 undo、侧聊天 abort、更新 listen 等 | 会话逻辑 | P1 | L11 P1-7/P1-8；L1 P2-7 | E6 未决#20；E1 P0-13 | 前端/桌面线 | 宣称不符 | 部分未确认；逐控件归原工作线 |
| MIL-027 | 已实现零生产消费者：B 轴 9 条、sandbox HTTP、MCP server、harness_evo 等 | 架构 | P1 | L1 P2-8；L6 #97/#109/#118/#129 | E6 core#6、门禁#11 | 接线审计线 | 没做 | 未闭环 |
| MIL-028 | pyengine unit/契约/gateway/裸收集当前结果未统一，历史红与 UNVERIFIED 不能写成当前全绿 | 代码质量 | P1 | L11 §3.2；L1 P2-9 | E6 Python#27 | pyengine 线 | 宣称不符 | 未确认；需新鲜分层测试 |
| MIL-029 | 多个 Python 路由/质量/安装器校验脚本没有标准执行入口，部分实现未跟踪 | 代码质量 | P1 | L1 P2-10；L11 P1-10/P1-11 | E6 Python#28 | 构建链/pyengine 线 | 没做 | 未闭环 |
| MIL-030 | 文档、官网与脚本计数/链接存在残余漂移：71→73、artifacts 死链、工具卡漏检、大文档体积、编码 | 代码质量 | P2 | L1 P3；L2 P3-1/P3-4/P3-5 | E6 文档#31/#32 | 文档/官网线；编码项无人认领但 P2 | 半截 | 部分闭环 |
| MIL-031 | `.gitignore` 与 artifacts 政策不一致，work/generated/screenshots/licenses/误名文件可被 `git add -A` 带入 | 代码质量 | P2 | `.gitignore`；L2 P3-2 | E6 CI#9 | 无人认领 | 没做 | 未闭环；非本批高优 |
| MIL-032 | 宝塔 tracked wheels 含 Windows 死重，构建日志与误名文件残留 | 代码质量 | P2 | `deploy/baota/**`；`gui/src-tauri/_tauri_build_*.log` | E6 Python#6、webui 卫生 | 打包线；日志清理无人认领但 P2 | 没做 | 未闭环 |
| MIL-033 | GUI 没有 panic hook 的本地崩溃现场；发生 panic 时用户缺少可导出的直接证据 | 桌面端 | P1 | `gui/src-tauri/src/lib.rs:422-472,5730`；诊断包收集 `sidecar/*.log`；`E:\agent-work\master-issue-ledger\b1-panic-{source-red,source-green}.log` | E2 D-05 | 无人认领 | 半截 | 半截：有界、追加、脱敏的本地 hook 已落盘，源码契约转绿；Rust 定向测试未取得结果，不自动上传 |
| MIL-034 | 默认分支其余 unknown 凭据与其他公开仓库未完成复核 | 代码质量 | P1 | L1 P3-7；L11 暴露事件 | E6 安全#1 | 安全处置线 | 宣称不符 | 未确认/外部阻塞 |
| MIL-035 | `check-version-sync.py` 未显式 UTF-8 stdout，Windows 重定向中文可 GBK 乱码 | 代码质量 | P2 | `scripts/check-version-sync.py`；L2 P3-5 | E6 CI#10 | 无人认领 | 没做 | 未闭环；非本批高优 |
| MIL-036 | collab SSH 字段校验、probe 审批、`-i` 顺序曾是高危断点 | 代码质量 | P1 | `core/src/gateway/collab.rs:77-98,196-299` | E6 core#1/#2 | gateway/TUI 线 | 半截 | **静态已修待运行**，不重做 |
| MIL-037 | 宝塔打包覆盖顺序曾让旧 migrate 覆盖权威脚本 | 后台与商业 | P1 | `deploy/baota/build_package.py:32-35` | E6 Python#1 | 宝塔/发布线 | 半截 | **静态已修待 Linux 升级验证** |
| MIL-038 | `/api/system/update` 曾匿名代理侧车更新检查 | 代码质量 | P2 | `core/src/gateway/server.rs`；L2 A P2-4 | E6 core#4 | gateway/TUI 线 | 半截 | **静态已修待 HTTP 回归** |
| MIL-039 | deploy 双 schema 曾漂移，当前内容一致但 parity 门禁未建 | 后台与商业 | P2 | `deploy/baota/db/schema.sql`；`server/db/schema.sql` | E6 Python#4 | 宝塔/发布线 | 半截 | 部分闭环；不重建 ZIP |
| MIL-184 | 大规模未提交改动与根目录日志/临时文件使审查、回滚、发布和证据归属无法可靠对应 | 代码质量 | P0 | 当前 `git status`；E1 所述 934 项/167 日志为历史快照，不作当前数字 | E1 P0-10 | 最终门禁/工作树治理线 | 没做 | 未闭环；不得用 `git add -A` 或清理脚本无差别处理他人 WIP |

### B. 桌面端与首次使用

| ID | 问题描述 | 维度 | 严重度 | 证据位置 | 外部来源 | 归属 | 三方结论 | 状态/边界 |
|---|---|---|---|---|---|---|---|---|
| MIL-040 | 新会话默认未绑定项目时回落 AppData，用户容易把临时落点误认为真实项目 | 会话逻辑 | P0 | `core/src/workspace.rs:21,32,100-153`；E2 实录 | E2 关键#1、S-01 | 输入框/会话绑定线补充 | 没做 | 未闭环；仅改后端会制造新歧义，需与三选一 UI 同批，当前禁区 |
| MIL-041 | 主窗口位置、尺寸、最大化与多屏状态曾每次重置 | 桌面端 | P0 | `gui/src-tauri/src/lib.rs:512-615` | E2 D-01 | 桌面壳线 | 半截 | **静态已修待多显示器真机验证** |
| MIL-042 | Windows 代码签名配置与证书链缺失，SmartScreen/企业分发受阻 | 桌面端 | P1 | `tauri.conf.json`；L11 P0-5 | E2 D-04 | 打包发布线 | 没做 | 外部阻塞 |
| MIL-043 | 更新源只依赖 GitHub latest.json，缺少自有多源与生成/校验/上传闭环 | 桌面端 | P2 | `tauri.conf.json:73-83`；L6 #117 | E2 D-06；E6 gui#26 | 打包发布线 | 没做 | 未闭环 |
| MIL-044 | 自绘标题栏在键盘、高对比度、双击最大化与 DPI 下缺少完整验收 | 桌面端 | P2 | `tauri.conf.json`；`webui/src/App.vue` | E2 D-07 | 界面线/桌面线 | 宣称不符 | 未确认 |
| MIL-045 | 关闭到托盘的首次引导与“以后直接退出”选择不足 | 桌面端 | P2 | `gui/src-tauri/src/lib.rs` close-to-tray | E2 D-08 | 桌面线 | 宣称不符 | 未确认 |
| MIL-046 | 多窗口共用前端入口，主窗/桌宠/任务球/会话浮窗权限需逐窗最小化 | 桌面端 | P2 | `gui/src-tauri/capabilities/*.json` | E2 D-09 | 桌面壳线 | 没做 | 未闭环；与 MIL-008 共用清单 |
| MIL-047 | 更新过程只有进行中而缺少检查/下载/校验/安装各阶段与失败原因的可行动回执 | 桌面端 | P1 | `webui/src/components/UpdateDialog.vue`；L11 P1-8 | E1 P1-16；E3 §4.4 | 桌面更新线 | 半截 | 部分闭环；异步 listen 子项未确认 |
| MIL-048 | 桌宠/悬浮窗可能遮挡 composer 与发送键，缺 z-order、命中区域和避让验收 | 桌面端 | P1 | E2 §5.1；E3 §4.4 | E1 P1-17；E2 V-05 | 界面线/桌宠线 | 宣称不符 | 未确认真机；不凭旧截图改当前 UI |
| MIL-049 | 首次启动缺模型、权限、端口、存储和能力的一键体检与可执行修复建议 | 桌面端 | P1 | E3 §4.3；E2 首次体验缺口 | E1 P1-07 | 界面线/Onboarding 线 | 没做 | 设计缺口 |
| MIL-050 | 桌面回滚半事务可能形成双实例 | 桌面端 | P1 | `gui/src-tauri/src/lib.rs:4110-4158`；L11 P1-5 | E6 gui#23 | 打包/更新线 | 没做 | 未闭环 |

### C. 会话逻辑、UI/UX 与设置

| ID | 问题描述 | 维度 | 严重度 | 证据位置 | 外部来源 | 归属 | 三方结论 | 状态/边界 |
|---|---|---|---|---|---|---|---|---|
| MIL-051 | 子智能体结果缺逐成员目标、状态、耗时、token、失败原因与单体重试的结构化产品面 | UI-UX | P1 | E2 §3.2；L3 ORCH-07/08 | E2 关键#8；E1 P1-08/09 | 编排记忆 R8 + 编队界面线 | 半截 | 部分实现，未形成统一验收面 |
| MIL-052 | 会话页顶栏/输入框模型与档位重复、控件和状态条过密 | UI-UX | P1 | E2 §5；E1 P1-03 | E2 关键#7、S-02、V-01/03 | 界面线 + 输入框线 | 没做 | 未闭环；不做重复走查 |
| MIL-053 | Bloom/蜂群/极限/打磨等术语缺就地人话解释与可行动入口 | UI-UX | P1 | E2 §5.1、§8.2 | E2 V-02 | 界面线 | 没做 | 未闭环 |
| MIL-054 | 右侧栏折叠为窄竖条，热区、发现性、tab 层级与空状态不足 | UI-UX | P1 | E2 §6.2；`RightSidebar.vue` | E2 关键#7、V-06 | 界面线 | 没做 | 未闭环 |
| MIL-055 | 左栏入口重复、分类维度混杂、图标轨后会话不可见、空态引导不足 | UI-UX | P1 | E2 L-01～L-06 | E2 左栏 | 界面线 | 没做 | 未闭环 |
| MIL-056 | 设置 26 分区/6 组且混入目的地，同义分区与保存模型不一致 | UI-UX | P1 | `webui/src/composables/setup/settingsSections.ts` | E2 关键#6；E1 P1-06 | 界面线/设置线 | 没做 | 未闭环 |
| MIL-057 | 会话失败只给自然语言，缺“绑定工作区/重试/换模型”等下一步动作 | 会话逻辑 | P1 | E2 S-03 | E2 §4.1 | 输入框线 + 会话线 | 没做 | 未闭环 |
| MIL-058 | 时间格式与微文案不统一，含六点省略号 | UI-UX | P2 | E2 S-04/S-05、V-07 | E2 §4.1 | 界面线 | 没做 | 未闭环 |
| MIL-059 | 流式中切会话、断线重连重复/丢帧、多标签同会话写入缺显式状态迁移与幂等/版本验证 | 会话逻辑 | P1 | E2 §4.2；L3 LOOP-02/03/06 | E2 结构风险 | 会话/RPC + R0/R1 | 宣称不符 | 未确认；需故障注入，不能当已复现 |
| MIL-060 | 消息正文受壁纸影响、缺结论/证据/下一步结构与工具来源折叠 | UI-UX | P2 | E2 §5.1 | E2 V-04、消息结构 | 界面线 | 没做 | 未闭环；长文本对比度需逐主题实测 |
| MIL-061 | 规则编辑器离开页面丢未保存草稿（I-001） | UI-UX | P1 | `webui/src/views/RulesView.vue`；L4 I-001 | 本地新增 | 界面线第一批 | 没做 | 待实施，不重复修 |
| MIL-062 | 工作区编辑器 dirty 标签可直接关闭，路由/刷新丢打开标签与正文（I-002） | UI-UX | P1 | `WorkspaceEditorView.vue`；L4 I-002 | 本地新增 | 界面线第一批 | 没做 | 待实施 |
| MIL-063 | 知识页新增草稿离开即清空（I-003） | UI-UX | P1 | `KnowledgePagesView.vue`；L4 I-003 | 本地新增 | 界面线第一批 | 没做 | 待实施 |
| MIL-064 | MCP 新增/编辑表单离开即丢（I-004） | UI-UX | P1 | `McpView.vue`；L4 I-004 | 本地新增 | 界面线第一批 | 没做 | 待实施 |
| MIL-065 | 任务记录筛选刷新归零（I-005） | UI-UX | P1 | `SessionsView.vue`；L4 I-005 | 本地新增 | 界面线第一批 | 没做 | 待实施 |
| MIL-066 | 项目图谱删除无确认/撤销，节点与相关实体键盘不可达（I-006/I-007） | UI-UX | P1 | `GraphView.vue`；L4 | 本地新增 | 界面线第二批 | 没做 | 待前批后实施 |
| MIL-067 | 知识页读取失败无可执行重试，全部列表无规模控制（I-008） | UI-UX | P1 | `KnowledgePagesView.vue`；L4 | 本地新增 | 界面线第二批 | 没做 | 待实施 |
| MIL-068 | 多页禁用按钮只有 RPC 键或变灰，没有前置条件与可行动理由（I-009/I-011） | UI-UX | P1 | L4 route-sweep 与源码 | 本地新增 | 界面线第三批 | 没做 | 待实施 |
| MIL-069 | 工作区文件树只滚动不分页/虚拟化，大目录 DOM 成本无界（I-010） | UI-UX | P1 | `WorkspaceEditorView.vue`；L4 | 本地新增 | 界面线第三批 | 没做 | 待实施 |
| MIL-070 | 会话流缺强折叠，Spec/变更/预览与 Accept/Discard 未形成统一产物面 | UI-UX | P1 | E5 §2/§4 D | E5 差距矩阵、包 D | Plan/产物线 + 界面线 | 没做 | 设计缺口 |
| MIL-071 | 会话列表缺运行/等审批/失败/完成四态扫读、项目分组与批量管理 | UI-UX | P1 | E3 §4.3 | E1 P1-05 | 界面线 | 没做 | 设计缺口 |
| MIL-072 | 有效配置缺默认/环境/会话/项目四层来源、重置与诊断导出统一面 | UI-UX | P1 | E3 §4.3 | E1 P1-06 | 设置线 | 没做 | 设计缺口 |
| MIL-073 | 视觉卡片、状态色与间距跨页不一致，需令牌化和截图回归，而非新增预览页堆功能 | UI-UX | P1 | E3 §4.5 | E1 P1-15 | 界面线/设计系统 | 没做 | 未闭环 |

### D. 模型、上下文与记忆

| ID | 问题描述 | 维度 | 严重度 | 证据位置 | 外部来源 | 归属 | 三方结论 | 状态/边界 |
|---|---|---|---|---|---|---|---|---|
| MIL-181 | 主回复流式曾绕过自适应预算并锁 4096 | 架构 | P0 | `core/src/model/router.rs:702-725,783+` | E1 P0-01；E3 P0-1 | 模型线 | 半截 | **静态已修待 wire/真实长输出验证** |
| MIL-074 | 思考档注入仍主要按模型名识别 DeepSeek，缺统一 manifest 驱动的 provider/档位能力事实 | 架构 | P0 | `core/src/model/thinking.rs`；`llm.rs` 各 provider 分支 | E1 P0-02；E5 包 A | 模型线 + 输入框线 | 没做 | 未闭环；虽有 OpenAI Responses/Anthropic 适配，不能宣称六类全覆盖 |
| MIL-075 | DeepSeek V4 对外仍映射 low/medium/high，未按外部材料所称 high/max 新协议完成型号分表与官方验证 | 架构 | P0 | `core/src/model/thinking.rs:50-64` | E1 P0-03；E3 P0-3 | 模型线 | 没做 | 代码事实仍成立；外部协议事实需官方来源复核，未真实请求 |
| MIL-076 | Anthropic 思考预算曾为 8192 | 架构 | P0 | `thinking.rs:67-77`；`llm.rs:3507-3525` | E1 P0-04 | 模型线 | 半截 | **静态已改 32K 封顶 + 64K 档位，真实 API 未验证** |
| MIL-077 | 模型目录缺统一 `verified_at/source_url/max_output/effort/rate/cache` 能力契约，部分 4K 与 video:true 仍可证 | 架构 | P0 | `core/src/model/seed_models.json`（如 V4 Flash 4096、GLM Flash video true） | E1 P0-05/P0-14；E4 §2 | 模型线 | 半截 | 部分闭环；7 个旗舰预算与 Claude 5.5 已改，其余与真实探针未闭环 |
| MIL-078 | 输入框草稿只接文本，引用/附件/光标与 A→B 隔离未完整保全 | 会话逻辑 | P0 | `useChatDraftPersistence.ts`；`ChatView.vue`；`contextRefs.ts` | E1 P0-06；E4 §0.2 | 输入框线 | 半截 | 在跑，禁止重复修改 |
| MIL-079 | 非感知记忆总注入硬预算 1200、稳定提示前缀 4096，长任务预算与账本未统一 | 架构 | P0 | `core/src/gateway/chat.rs:2004,3082` | E1 P0-07/P0-08；E3 P0-7 | 编排记忆 R4 + 模型线 | 没做 | 未闭环；不是简单把常数调大 |
| MIL-080 | 1M 缺 Auto 可见激活、估算/来源/成本/裁剪四桶账与用户拍板的状态条 | 会话逻辑 | P0 | E4 §2.2/§4；E5 包 B；`sessions.patch contextWindow` | E1 P0-08；E5 B1-B3 | 模型线 + 输入框线 | 没做 | 未闭环；用户已拍板 Auto + 顶部常驻状态条，不能另做默认全开/全关 |
| MIL-081 | 思考档默认 normal，长任务自动 deep 的升档原因与子代理实际档位需要发送前/气泡可见 | 会话逻辑 | P0 | E4 §4；E5 A3/A4；L3 委派链 | E1 P0-12；E5 A | 模型线 + 输入框线 + R7 | 没做 | 未闭环；用户要求“因命中长任务升档”可见 |
| MIL-082 | 引用 chip 不能点回来源，引用 token/裁剪/缓存作用不可见 | UI-UX | P0 | `ChatComposer.vue`；E3 §4.1 | E1 P0-11、P1-02 | 输入框线 | 半截 | 在跑，禁止重复修改 |
| MIL-083 | 草稿跨设备同步与离线缓存一致性未实现 | 会话逻辑 | P1 | E3 §4.1 | E1 P1-01 | 输入框线 + 协作线 | 没做 | 设计缺口 |
| MIL-084 | 上下文压缩存在多套入口/语义，生产、测试死代码与工具回路口径需统一并给上下文账 | 架构 | P1 | `core/src/context/{compaction,session,optimize}.rs`；E2 §3.3 | E2 关键#9；E1 P2-09 | 上下文线（非 R0/R1 重复范围） | 没做 | 未闭环；先画唯一入口与调用矩阵，不直接删实现 |
| MIL-085 | 历史工具输出在摘要前缺独立 masking 阶段，旧结果可能重复占用摘要与窗口 | 架构 | P1 | `core/src/context/session.rs:840-891`；L6 #47 | 本地 L6 | 无人认领候选 | 没做 | 未闭环；需先证明角色/配对和 spool 引用不丢 |
| MIL-086 | 独立廉价摘要模型、半窗预生成与后台不阻塞未形成生产调度 | 架构 | P1 | `core/src/context/session.rs:2190+`；L6 #48 | 本地 L6 | 上下文线 | 没做 | 设计缺口 |
| MIL-087 | Message::Tool 与 assistant.tool_calls 在裁剪时可能拆对，缺跨裁剪反例 | 会话逻辑 | P1 | `core/src/model/llm.rs`；`core/src/context/**`；L6 #60 | 本地 L6 | 上下文线 | 宣称不符 | 未确认，先证伪再改 |
| MIL-088 | 统一 ContextLedger 未覆盖 system/tools schema/memory/history/tool results/output reserve；小窗口 headroom 策略不明 | 架构 | P1 | L9 §4；`model/prompt_contract.rs` | E5 B；L9 Top5#2 | 上下文线 + 模型线 | 没做 | 设计缺口 |
| MIL-089 | 工具输出主要按固定字符折叠，缺按语义/年龄/引用/预算的结构化 envelope 与原文回读一致性 | 架构 | P1 | `tools/tool_compress.rs`；`agent/middle_truncate.rs`；L9 §3 | L9 工具面/Top5#2 | 工具/上下文线 | 没做 | 未闭环 |
| MIL-090 | 前缀稳定、prefix generation 与供应商 cache coverage 未联合验收，旧命中率口径可假 100% | 架构 | P1 | `agent/tool_schema.rs`；`cache/mod.rs`；L9 §5 | L9 Top5#4 | 模型/缓存线 | 没做 | 未闭环；真实 cached_tokens 字段是已有长板 |
| MIL-091 | MEM-01 注入快照全局单槽且粒度不统一，并发覆盖，缺 turn/entry/provenance/trim reason | 架构 | P1 | L3 MEM-01 | 本地 L3 | 编排记忆 R4 | 没做 | 未闭环 |
| MIL-092 | MEM-02 M2 同一路跨项目召回可重复注入并重复 synapse 强化 | 架构 | P1 | L3 MEM-02 | 本地 L3 | 编排记忆 R5 | 没做 | 未闭环 |
| MIL-093 | MEM-03/ORCH-05 RoleContext 只四层且未接生产，委派记忆作用域不一致 | 架构 | P1 | L3 MEM-03、ORCH-05 | 本地 L3 | 编排记忆 R7 | 没做 | 未闭环 |
| MIL-094 | MEM-04 未验证 draft 经验与已验证经验同权注入 | 架构 | P1 | L3 MEM-04 | 本地 L3 | 编排记忆 R6 | 没做 | 未闭环 |
| MIL-095 | MEM-05 写回事实冲突键缺 project/subject，旧值可并存且跨项目同文可误取代 | 架构 | P1 | L3 MEM-05 | 本地 L3 | 编排记忆 R6 | 没做 | 未闭环 |
| MIL-096 | MEM-06 多路记忆检索 Err/panic 静默变空，没有 hit/empty/degraded 区分 | 会话逻辑 | P1 | L3 MEM-06 | 本地 L3 | 编排记忆 R4 | 没做 | 未闭环 |
| MIL-097 | MEM-07 各层 forget/TTL/tombstone 语义不统一，删除后可能被他层复活 | 架构 | P2 | L3 MEM-07 | 本地 L3 | 编排记忆 R6 | 没做 | 未闭环 |
| MIL-098 | MEM-08 1200 不是最终块总账，preamble/handoff 与 long_short 合并使预算归因不完整 | 架构 | P2 | L3 MEM-08；L5 | 本地 L3 | 编排记忆 R4 | 没做 | 未闭环 |
| MIL-099 | 经验层正常保存与主对话读库曾分离 | 会话逻辑 | P0 | `gateway/chat.rs:2219-2222`；`E:\agent-work\memory-layer-audit\experience-authority-{before,after}.log`；`experience-tests-after-authority.log` | 本地 L5 | 记忆线 | 真做完 | 真做完：正常保存→新会话注入与旧库迁移有改前红/改后绿日志，定向 1/1、模块 17/17；不外推全仓全绿 |
| MIL-100 | 行为层曾把其他会话的最近动作注入当前会话 | 架构 | P1 | `chat.rs:2248-2253`；`E:\agent-work\memory-layer-audit\dispute-{before,final}.log`；`behavior-role-before.log` | 本地 L5 | 记忆线 | 真做完 | 真做完：主聊天与角色路径双会话反例改后 4/4；显式全局监控能力保留，不外推其他记忆层 |
| MIL-185 | 短期层原是末条快照而非摘要；滚动摘要虽实现并保留，但默认开启质量线未通过 | 架构 | P1 | `core/src/memory/short_term.rs`；`E:\agent-work\memory-layer-audit\rolling-summary-four-way.log`；`fallback-final-{memory,module}.log` | 本地 L5 | 记忆线 | 半截 | 半截：仅兜底实现与模块回归已留证，宏精度/负向误注入未达开启线，故默认关闭，不宣称摘要质量完成 |
| MIL-101 | tiered 默认可选关闭且实测负向误注入较高，不能按“8 层默认全有效”宣传 | 架构 | P1 | L5 §16-17；`E:\agent-work\memory-layer-audit\tiered-prompt-ab-final.log`；`fallback-final-memory.log` | 本地 L5 | 记忆线 | 真做完 | 真做完（仅限“可选层、默认关闭、质量边界如实可见”这一口径）：on/off 与 A/B 有日志；不表示召回质量达标或应默认开启 |
| MIL-183 | 外部“四层记忆”设想与现役 7+1 层枚举、RPC 和界面口径曾不一致；不能用改名或删层掩盖 | 架构 | P1 | `core/src/memory/layers.rs`；`E:\agent-work\memory-layer-audit\memory-gateway-after.log`；`webui-memory-panel-after.log`；`check-doc-size.log` | E1 P1-12 | 记忆线 | 真做完 | 真做完（仅层数与状态面口径）：后端 9/9、面板 2/2 与文档大小守卫有日志；其他质量/默认态及官网漂移另记 |
| MIL-102 | 模型内建长程记忆与工作台记忆可能重复投喂，分工/去重和 tokenizer 版本成本账未定义 | 架构 | P1 | E5 §2/§4 E | E5 Qwen/Anthropic 线 | 模型线 + R4 | 没做 | 设计/待官方能力核实，不按传闻实现 |
| MIL-103 | 成本档案只有静态输入/输出价，缺 cache read/write、峰谷、促销、长上下文、批次与真实 usage 回算 | 后台与商业 | P1 | `model/capability_matrix.rs`；E4 §2.6；L8 CLAUDE-02/BILL-05 | E4 P1；E1 P2-12 | 模型线 + 竞品/官网线 | 没做 | 未闭环 |
| MIL-104 | 新模型上线缺 manifest→探针→harness 回归→报告→回滚流水线，未发布/传闻型号不得提前可选 | 架构 | P1 | E4 §3/§6；E5 §6 | E1 P0-14；E4 MODEL_NOT_CONFIGURED | 模型线 + EDG 线 | 没做 | 设计缺口；真实 API 未验证 |
| MIL-105 | Claude fast/quality 维度、xhigh 与五档实际 wire/成本未形成跨 provider 一致产品契约 | 架构 | P2 | E5 A1；L8 CLAUDE-01 | E5 Anthropic 线 | 模型线 | 半截 | 部分档位已存在，fast/真实效果未验证 |

### E. 主智能体、团队、技能与工具

| ID | 问题描述 | 维度 | 严重度 | 证据位置 | 外部来源 | 归属 | 三方结论 | 状态/边界 |
|---|---|---|---|---|---|---|---|---|
| MIL-106 | LOOP-01 Bloom 对预算/熔断等工具回路 Err 一律文本降级，可能覆盖终止语义 | 会话逻辑 | P0 | L3 LOOP-01 | 本地 L3 | 编排记忆 R0 | 半截 | 在跑，禁止第二套修法 |
| MIL-107 | LOOP-02 运行中 stale fence 只停写不停模型/工具/外写 | 会话逻辑 | P0 | L3 LOOP-02 | 本地 L3 | 编排记忆 R1 | 半截 | 在跑 |
| MIL-108 | LOOP-03 abort/panic 未统一 finalize，turn/energy/checkpoint 可滞留 | 会话逻辑 | P0 | L3 LOOP-03 | 本地 L3 | 编排记忆 R1 | 半截 | 在跑 |
| MIL-109 | LOOP-04/05 Energy 错误形状不符与轮边界协作式预算，可能显示 0/0 或单批越界 | 会话逻辑 | P1 | L3 LOOP-04/05 | 本地 L3 | 编排记忆 R0 | 没做 | 未闭环 |
| MIL-110 | LOOP-06 steer 只 dispatch 前 drain，生产 pause/resume/interrupt 是 test-only | 会话逻辑 | P1 | L3 LOOP-06 | 本地 L3 | 编排记忆 R1/R9 | 没做 | 未闭环 |
| MIL-111 | LOOP-07/08 重复调用双轨、ensemble 缓存每轮新建、decision_guard 未接生产 | 架构 | P2 | L3 LOOP-07/08 | 本地 L3 | 编排记忆 R9 + EDG | 没做 | 未闭环 |
| MIL-112 | ORCH-01 普通团队失败/超时也 `done.insert`，下游把失败前置当成功 | 会话逻辑 | P0 | L3 ORCH-01 | 本地 L3 | 编排记忆 R2 | 没做 | 未闭环 |
| MIL-113 | ORCH-02 timeout/cancel 只改状态，未保存 JoinHandle，成员可继续副作用 | 会话逻辑 | P0 | L3 ORCH-02 | 本地 L3 | 编排记忆 R1 | 半截 | 在跑 |
| MIL-114 | ORCH-03 `Ok(out)` 固定 ok:true，不检查 completion verdict | 会话逻辑 | P0 | L3 ORCH-03 | 本地 L3 | 编排记忆 R0 | 半截 | 在跑 |
| MIL-115 | ORCH-04/09 普通团队共享工作区，路径领地仅字符串相等，可能并行覆盖 | 架构 | P0 | L3 ORCH-04/09 | 本地 L3 | 编排记忆 R3 | 没做 | 未闭环 |
| MIL-116 | ORCH-06 角色模型/intent/complexity/config.model 未完整进入带工具请求 | 架构 | P1 | L3 ORCH-06 | 本地 L3 | 编排记忆 R7 | 没做 | 未闭环 |
| MIL-117 | ORCH-07 成员结果以自然语言给 lead 综合，缺 claim/evidence/status 机器裁决 | 架构 | P1 | L3 ORCH-07；E3 TaskContract | E1 P1-08、E1 P1-09 | 编排记忆 R8 | 没做 | 未闭环 |
| MIL-118 | ORCH-08 编排汇总与 formation 成本写 0/default，真实 usage 断在汇总层 | 架构 | P1 | L3 ORCH-08 | 本地 L3 | 编排记忆 R8 | 没做 | 未闭环 |
| MIL-119 | ORCH-10 多策略工具历史仍可能缺 Assistant thinking 轮，同类 provider 400 风险未全消 | 会话逻辑 | P1 | L3 ORCH-10 | 本地 L3 | 编排记忆 R7 | 没做 | 未闭环/真实 provider 未验证 |
| MIL-120 | 蜂群/团队扇出缺统一 token/美元/墙钟上限、去重、早停与超限回执 | 架构 | P1 | E3 §5.2；E5 F4 | E1 P1-11 | 编排记忆 R0/R8/R9 | 没做 | 设计缺口；不得先提并发 |
| MIL-121 | 普通团队与 formation 的 DAG、状态、成本和验收语义不同，不能互相借用完成证据 | 架构 | P1 | L3 §3 | E5 F | 编排记忆 R2/R8 | 没做 | 未闭环 |
| MIL-122 | 技能 `allowed-tools` 只解析进 `Skill.tools`，没有执行前统一白名单强制 | 架构 | P1 | `core/src/skills/loader.rs:100-117`；`skills/engine.rs`；L6 #70 | 本地 L6 | 无人认领候选 | 没做 | 未闭环；实际主工具面接线需避开 agent/model 热区 |
| MIL-123 | 技能 L2 4000 字截断，缺完整 SKILL.md 与 references/scripts/assets L3 按需读取 | 架构 | P1 | `skills/loader.rs`；L9 §2 | L9 Top5#5 | 技能线 | 没做 | 未闭环 |
| MIL-124 | 技能两格式依赖/semver/lock/原子安装与安全 lint 不一致，SKILL.md 与 YAML 覆盖不同源 | 架构 | P1 | `skills/{loader,registry,engine}.rs`；`security/skill_scan.rs` | L9 Top5#5 | 技能线 | 没做 | 未闭环 |
| MIL-125 | 工具参数缺执行前统一 JSON Schema 校验和 JSON Pointer 错误，合法 JSON 也可能错误副作用 | 架构 | P1 | L9 §1；`ToolCycle` | L9 Top5#1 | 工具线 | 没做 | 未闭环 |
| MIL-126 | 生产流式工具仍串行，已有并行执行器未按副作用/屏障接入 | 架构 | P2 | `agent/runtime.rs`；`agent/stream_loop.rs`；L9 | L9 工具面 | 工具线 + agent 热区 | 没做 | 未闭环；在 effect/幂等契约后再接 |
| MIL-127 | 工具错误码/retryable/retry_after/failed_call_id 与给模型的修复提示未统一 | 会话逻辑 | P1 | `tools/reliability.rs`；L9 §1 | L9 Top5#1 | 工具线 | 没做 | 未闭环 |
| MIL-128 | 工具失败策略与超时策略默认关闭，且环境变量未登记/界面化，默认路径不能宣称防线生效 | 架构 | P1 | `tools/reliability.rs:2023-2092`；`model/failure_policy.rs`；`tools/timeout_policy.rs` | E6 core#18；L6 #112/#127 | 无人认领但受 model 禁区约束 | 没做 | 未闭环；本批不采用另建开关真源的绕修 |
| MIL-129 | 工具副作用幂等键与 planned/started/effect/result 账本覆盖不全，重试可重复危险写 | 会话逻辑 | P1 | L9 §1；`tools/reliability.rs` | L9 工具面 | 工具线 | 半截 | 部分底座已有，覆盖未闭环 |
| MIL-130 | 插件 patch S4 槽位统一 `UnimplementedExecutor`，安装声明无法形成真实执行 | 架构 | P1 | `core/src/plugins/patch.rs:319-397`；L6 #66 | 本地 L6 | 无人认领候选 | 没做 | 未闭环；需先定义各插件真实命令/权限，不可把占位换假成功 |
| MIL-131 | 插件适配测试读不到 webui 路由或插件清单时仅打印并 return，Rust 仍记 PASS | 代码质量 | P1 | `core/src/plugins/adaptation.rs:339-365,380-413`；`E:\agent-work\master-issue-ledger\b1-adaptation-{source-red,source-green}.log`；`b1-adaptation-red.log` | 本地 L6 | 无人认领 | 半截 | 半截：两处已改 fail-closed且源码契约转绿；Rust 测试被其他 WIP 的 `set_turn_allowed_tools` 编译错误阻塞，未记运行通过 |
| MIL-132 | 外部进程钩子与 PermissionRequest/PreCompact 等生产钩子面不完整 | 架构 | P1 | `core/src/memory/hooks.rs`；L6 #50 | 本地 L6 | 上下文/钩子线 | 没做 | 设计缺口 |
| MIL-133 | codeintel 缺 filemap 式符号骨架与 def/ref 图，长上下文不能稳定复用结构化项目认知 | 架构 | P1 | `core/src/codeintel/**`；L6 #51/#59 | 本地 L6 | 代码智能线 | 没做 | 设计缺口 |
| MIL-134 | 产线独立只读评审、过检合并、verdict 消费、轨迹导出与交付证据 manifest 未闭环 | 架构 | P1 | `core/src/line/**`；`gateway/line.rs`；L6 #52/#54/#56/#62 | 本地 L6 | 产线/交付线 | 没做 | 设计缺口 |
| MIL-135 | 角色模板 tools 手工声明，未从统一权限真源推导 | 架构 | P1 | `core/src/agent/store.rs`；L6 #58 | 本地 L6 | 角色/权限线 | 没做 | 未闭环；agent 禁区 |
| MIL-136 | save_snapshot 仍 DELETE+全量重插，会话持久化写放大未完全收口 | 代码质量 | P1 | `core/src/persistence/session.rs:321-370`；L6 #73 | 本地 L6 | 会话持久化/gateway 线 | 没做 | 未闭环 |
| MIL-137 | 工具失败/可靠性、MARGUERITE_* 环境变量统一登记不足，开关可见性与真实读点不一致 | 代码质量 | P1 | `scripts/check-setting-readpoints.py`；L6 #112 | 本地 L6 | 配置/可靠性线 | 没做 | 未闭环 |
| MIL-138 | 会话/竞品记忆只读单向 importer 不足，迁移与去重边界未形成 | 会话逻辑 | P2 | `gateway/sessions_portability.rs`；`memory_import.rs`；L6 #55 | 本地 L6 | 迁移线 | 没做 | 设计缺口 |
| MIL-139 | 远程助理 N2 LAN 监听/手机快照与 N3 微信适配未形成生产闭环 | 架构 | P1/P2 | L6 #90-#92/#139 | 本地 L6 | 远程助理线 | 半截 | N1 与设计已完成，后续未开始 |
| MIL-140 | 动作面仍有 102 条 A 未抽测、468 条 M 待接、BrowserPreview 6 条死 runtime；六命令不代表全量完成 | 架构 | P1 | L10 §7-§9；`E:\agent-work\action-rollout-plan\verify-clean-all.log` | 本地 L10 | 动作桥接线 | 半截 | 半截：首批有定向证据，其余未闭环；全量门禁 26 PASS/8 FAIL/14 NOT_RUN，不重做 |
| MIL-186 | `workflow.select`、`ui.view.navigate`、`preferences.set` 三条实机命令需证明不是口头导航或本地假回执 | 会话逻辑 | P1 | `E:\agent-work\action-rollout-plan\nl-runtime-drive.log:2-60` | 本地 L10 §9.4 | 动作桥接线 | 真做完 | 真做完（仅这三条实机路径）：回执 completed，最终 `/control/usage`、range=30、UsageView mounted=true；不外推六命令单测数或全部动作面 |
| MIL-141 | workbench zip 未进 CI artifact，独立版本线不能由引擎版本检查替代 | 代码质量 | P1 | `.github/workflows/{ci,release}.yml`；L6 #105 | 本地 L6 | 打包发布线 | 没做 | 未闭环 |
| MIL-142 | 审计路由 meta/nav/group 全局形状断言不足，可能能直达但导航不可见 | 代码质量 | P2 | `webui/src/router/*test.ts`；L6 #106 | 本地 L6 | 接线/前端线 | 没做 | 未闭环 |
| MIL-143 | 行为级同任务双跑证据缺失，静态源码对照不能证明 Marguerite 优于裸 harness | 代码质量 | P1 | L6 #128；L9 §7 | 本地 L6/L9 | EDG/行为研究线 | 没做 | 真实模型对照 NOT_RUN |
| MIL-182 | ChatView、useSetupCatalog、App、useChatSend、orchestration/chat/llm 等巨型文件造成变更耦合与评审冲突 | 代码质量 | P2 | E2 §11；E3 §7；L6 P2-09 | E1 P1-04、E1 P2-09 | 各所属工作线串行拆分 | 没做 | 未闭环；先抽纯函数/容器，不为压行数做全仓格式化或跨线大重构 |

### F. 多人协作与知识库

| ID | 问题描述 | 维度 | 严重度 | 证据位置 | 外部来源 | 归属 | 三方结论 | 状态/边界 |
|---|---|---|---|---|---|---|---|---|
| MIL-144 | 多人云项目没有认证自然人、项目所有权、relay、在线 ACL、持久事件与跨端同步生产闭环 | 架构 | P1 | L7 §2；L3 §3.5 | E4 P1；E5 G | 协作线 R10 | 没做 | 设计缺口；本地 CRDT/presence 原语不能冒充在线协作 |
| MIL-145 | 团队共享文件/会话控制缺 Git 变更集、单写租约、冲突三方合并与外部副作用幂等对账 | 架构 | P1 | L7 §3-§4 | E1 P2-07/P2-08；E4 团队冲突 | 协作线 | 没做 | 设计缺口 |
| MIL-146 | 个人/项目/组织记忆晋升、撤回、派生缓存失效与配额分层未统一 | 架构 | P1 | L7 §3.3/§3.4 | E5 G；E1 P1-10 | 协作线 + R6 | 没做 | 设计缺口 |
| MIL-147 | 统一审计无法串起人/设备/Agent、审批、diff、产物、usage 与结果 | 后台与商业 | P1 | L7 §3.6；L3 ORCH-08 | E2 B-04；E5 G3 | 协作线 + server 线 | 没做 | 设计缺口 |
| MIL-148 | 知识库 query 改写、多 query 扩展、相关性阈值与未命中回落策略未闭合 | 架构 | P1 | `core/src/kb/{hybrid,fusion}.rs`；L6 #42/#43 | E3 §5.5 | 能力/KB 线 | 半截 | 在跑，不重复 |
| MIL-149 | 知识库引用缺文件+偏移+片段/stale 与可点回原文 | 会话逻辑 | P1 | `core/src/kb/store.rs`；`KnowledgePagesView.vue`；L6 #44 | E1 P1-13 | 能力/KB 线 | 半截 | 在跑 |
| MIL-150 | PDF 文本+页码解析入口未形成 | 架构 | P1 | `core/src/tools/ooxml.rs`；L6 #45 | 本地 L6 | 能力/KB 线 | 半截 | 在跑 |
| MIL-151 | 知识库黄金问答、召回/引用准确率与切分/嵌入变更回归未进 CI | 代码质量 | P1 | E3 §5.5 | E1 P1-14 | 能力/KB 线 | 没做 | 设计缺口 |
| MIL-152 | 知识空间 ACL 与来源 ACL、生命周期、彻底删除、导出/停用迁移未统一 | 后台与商业 | P1 | L8 KB-01/KB-02 | E5 RepoWiki；L8 | 能力/KB 线 + 协作线 | 没做 | 设计缺口；不得把 KB 当第 9 记忆层 |
| MIL-153 | Repo Wiki/代码隐性知识产品化不足 | 架构 | P1 | E5 差距矩阵；`codeintel/` | E5 波次3 | 能力/KB 线 + 代码智能线 | 没做 | 设计缺口 |

### G. 官网、后台与商业

| ID | 问题描述 | 维度 | 严重度 | 证据位置 | 外部来源 | 归属 | 三方结论 | 状态/边界 |
|---|---|---|---|---|---|---|---|---|
| MIL-154 | 375px 活动条曾挤压/截断，移动导航 17 项汉堡化且缺分组/搜索 | 官网前后端 | P0/P1 | `website/styles.css`；`index.html`；E2 截图 | E2 W-01/W-02 | 竞品/官网线 | 宣称不符 | 当前代码与截图需新鲜复核，不凭旧图修复 |
| MIL-155 | 首屏媒体 preload/auto 与 splash-lock 造成大下载和首访阻塞，缺性能预算 | 官网前后端 | P1 | `website/index.html`；hero/splash 媒体；E2 W-03/W-04 | E2 W-03/W-04 | 竞品/官网线 | 宣称不符 | 未确认当前真实首访字节数 |
| MIL-156 | sitemap.xml / robots.txt / manifest 与结构化数据缺失，原型页可能被索引 | 官网前后端 | P1/P2 | `website/**`；E2 W-05/W-09/W-10 | E2 W-05/W-09/W-10 | 竞品/官网线 | 没做 | 未闭环/需当前部署复核 |
| MIL-157 | 英文站与中文站信息架构、事实与 CTA 不一致 | 官网前后端 | P1 | `website/index.en.html`；`index.html`；`docs.html` | E2 关键#12、W-06 | 竞品/官网线 | 没做 | 未闭环 |
| MIL-158 | styles.css/docs.html 巨型单文件与长滚动、关键 CSS/按页拆分不足 | 官网前后端 | P2 | `website/styles.css`；`docs.html` | E2 W-07/W-08 | 竞品/官网线 | 没做 | 未闭环 |
| MIL-159 | 官网价格为示例值，缺版本化套餐/区域价格目录，官网、订单与桌面 entitlement 不同源 | 后台与商业 | P0 | `website/license-tiers.json`；L8 BILL-01 | E2 C-01；E1 P2-12 | 竞品/官网线 W0 | 没做 | 未闭环；不得擅自填真实价格 |
| MIL-160 | 无真实 PSP 支付、订单、发票、退款与 entitlement 对账；非 sandbox 501 | 后台与商业 | P0 | `website/license.html`；`server/app/multitenant/payments.py` | E2 C-02；E1 P2-05 | 竞品/官网线 + server 线 | 没做 | 外部阻塞 + 未闭环 |
| MIL-161 | 预登记没有真实收集/确认/CRM 跟进闭环 | 后台与商业 | P0 | E2 C-03/C-10；L8 ORG-01 | E2 C-03 | 竞品/官网线 | 没做 | 未闭环；不能伪造表单回执 |
| MIL-162 | 隐私/数据流、服务条款、退款、税务/发票与伙伴规则页不完整 | 后台与商业 | P0 | `website/**`；L8 TRUST-01 | E2 关键#5、C-04 | 竞品/官网线 W0 | 没做 | 未闭环；法律文本需所有者/法务审定 |
| MIL-163 | 自有域名、公司主体、备案/地址与生产信任证据不足 | 后台与商业 | P1 | `website` canonical/OG；L11 部署 | E2 C-05 | 竞品/官网线 + 运维线 | 没做 | 外部阻塞 |
| MIL-164 | MIT 软件与“个人/组织授权”措辞混淆，付费服务边界不清 | 后台与商业 | P1 | `website/license-tiers.json`；L8 BILL-03 | E2 C-06 | 竞品/官网线 | 没做 | 未闭环；应先卖服务而非修改 MIT 授权 |
| MIL-165 | 企业档承诺与组织/成员/席位/SSO/审计真实能力不匹配 | 后台与商业 | P1 | `server/app/multitenant/**`；L8 ORG-02 | E2 C-07；E1 P2-06 | server + 协作 + 竞品/官网线 | 没做 | 未闭环 |
| MIL-166 | 企业 SLA、支持渠道、响应时限与任务型支持文档缺失 | 后台与商业 | P1 | `website/**`；L8 DOC-01 | E2 C-08 | 竞品/官网线 | 没做 | 未闭环 |
| MIL-167 | 管理后台缺用户/订单/授权/退款/审计的可操作列表、详情与导出 | 后台与商业 | P1 | `server/app/admin_static/**`；E2 B-01/B-04 | E2 B-01/B-04 | server/后台线 | 没做 | 未闭环 |
| MIL-168 | 组织成员邀请/停用/角色模板、SAML/OIDC/SCIM 与席位管理未形成 | 后台与商业 | P2 | `server/app/multitenant/memberships.py` | E1 P2-06；E2 B-03 | server + 协作线 | 没做 | 设计缺口 |
| MIL-169 | 备份/恢复/灾备、状态页/告警/值班与公开安全/数据驻留说明不足 | 后台与商业 | P2 | E2 B-05/B-06；E1 P2-02 | E2 B-05/B-06 | 运维 + 竞品/官网线 | 没做 | 设计缺口 |
| MIL-170 | API 速率限制/滥用防护与多租户隔离自动化证据不足 | 后台与商业 | P2 | E2 B-07/B-08；L7 跨阶段验收 | E2 B-07/B-08 | server 线 | 宣称不符 | 未确认；不得把未渗透当漏洞实锤 |
| MIL-171 | 转化埋点、UTM、trial→paid 漏斗与 CRM 看板缺失 | 后台与商业 | P2 | E2 C-09/C-10；E1 P2-04 | E1 P2-04 | 竞品/官网线 | 没做 | 设计缺口 |
| MIL-172 | 定价计算器、用户可见用量/成本账单、发票导出与退款审批不完整 | 后台与商业 | P2 | L8 BILL-05；E1 P2-03/P2-05 | E1 P2-03/P2-05 | 竞品/官网线 + server 线 | 没做 | 设计缺口；未知成本必须显式未知 |
| MIL-173 | 公开模型能力矩阵、验证日期/来源/不可用原因未与 seed/官网机器对账 | 官网前后端 | P2 | E4 §4 P2；E1 P2-01 | E1 P2-01 | 模型线 + 竞品/官网线 | 没做 | 设计缺口 |
| MIL-174 | 公开 changelog 缺按版本结构化、RSS、弃用/迁移台账 | 官网前后端 | P2 | `website/changelog.html`；L8 CHANGE-01 | E1 P2-10 | 竞品/官网线 | 没做 | 未闭环 |
| MIL-175 | 企业合规导出/删除证明、数据驻留与删除 SLA 不完整 | 后台与商业 | P2 | E3 §6.2；E1 P2-11 | E1 P2-11 | 竞品/官网线 + server 线 | 没做 | 设计缺口 |
| MIL-176 | 套餐生命周期、免费/BYOK 边界、成本透传与超额预算决策未统一 | 后台与商业 | P1 | L8 BILL-02/03/04；E1 P2-12 | L8；E1 P2-12 | 竞品/官网线 W0/W1 | 没做 | 未闭环；不做无限量承诺 |
| MIL-177 | 真实资产市场作者审核、签名发布、安装/升级/回滚与下载审计链未闭合 | 后台与商业 | P1 | `website/market.html`；`server/app/main.py`；L8 ECO-01 | L8 ECO-01 | 竞品/官网线 + 插件市场线 | 没做 | 未闭环 |
| MIL-178 | 消费积分邀请/反作弊、大使与现金伙伴计划缺机制；不应在真实单位经济前复制返利数字 | 后台与商业 | P2 | L8 GROW-01/02/03 | L8 | 竞品/官网线 W2/W3 | 没做 | 设计缺口，非本批 |
| MIL-179 | 可复现客户证据与 bare-vs-harness 配对公开材料不足，不能用匿名赞美或厂商自报替代 | 官网前后端 | P1 | L8 TRUST-02；L9 §7 | L8 | 竞品/官网线 + EDG | 没做 | NOT_RUN/设计缺口 |
| MIL-180 | 对外商业站位应聚焦本地优先、可审计、多模型与团队交付物，而非生态数量/IDE 补贴战 | 后台与商业 | 规划 | E3 §6.3；E4 §5；E5 §5 | E3/E4/E5 | 竞品/官网线 | 没做 | 路线建议，不当代码缺陷直接实施 |

## 3. 宣称交付与验证证据对账

> 本表只核“报告说自己做了什么/证明了什么”，不新增问题计数。主表中的 MIL 状态仍以当前磁盘为准。`E:\...` 是本次实际回读的本机证据路径；找不到原始日志时不以报告内粘贴的输出代替。

| ID | 报告与宣称 | 磁盘证据位置 | 三方结论 | 核销说明 |
|---|---|---|---|---|
| CLM-001 | E2：14 道前端架构门禁当前全绿，512 条 RPC 声明零幽灵 | `E:\agent-work\doc-claims-reconciliation\webui-architecture.log:1-25`；另有 `E:\agent-work\memory-layer-audit\webui-architecture.log` | 真做完 | 日志含 14 个检查命令及全部通过输出，含 512 条声明、60 个门控方法、12 主题；不外推 WebUI 单测/全仓门禁 |
| CLM-002 | E2 D-01：桌面窗口状态完全未持久化 | `gui/src-tauri/src/lib.rs:512-615,4704-4706,5728-5737,5770-5773` | 宣称不符 | 当前已有自研保存/恢复、最大化和多屏可见性逻辑；报告“没有”不成立。真机恢复仍未验证，故主表 MIL-041 仅半截 |
| CLM-003 | E2 D-02：`frontendDist` 与 `bundle.resources` 同含 webui/dist，是可删除的重复打包 | `gui/src-tauri/build.rs:1-16,260-291`；`gui/src-tauri/src/lib.rs:4861-4914` | 宣称不符 | 两处分别服务 Tauri 本地启动资源与运行时网关/安装目录，侧车另有 static/dist；不能按报告建议机械删除 |
| CLM-004 | E3：最近 `.verify-final.log` 留档 clippy、pyengine 契约、GUI 壳 3 项失败 | `d:\Downloads\Marguerite\.verify-final.log:117,249,419,453-476` | 真做完 | 日志确有 22 项通过、3 项失败；证明“当时未通过”，不证明当前状态，更不是产品全绿 |
| CLM-005 | E3：工作树恰为 934 项、根目录恰有 167 个日志/临时文件 | E3 §1 自述为当时快照；主表 MIL-184 标注为历史数字 | 宣称不符 | 数量是移动快照，不能继续当当前事实引用；工作树治理问题本身仍存在 |
| CLM-006 | E4：7 个旗舰输出预算、1 个 wire id 已改，新增 2 个 Claude 5.5 档案 | `core/src/model/seed_models.json:3-58,161-208` | 半截 | 当前文件可证这些静态改动；真实 provider 请求未做，且目录其他 4K/模态问题仍在 |
| CLM-007 | E4：运行 `python scripts/model-intake-audit.py` 复验为 P0=0 | 未找到对应原始日志；仅见 E4 报告粘贴输出 | 宣称不符 | 按“已验证必须有日志/产物”规则，不能把报告文本当复验证据；不得写成 P0=0 已证实 |
| CLM-008 | E4：新增 `scripts/model-intake-{audit.py,frontier.json}` | `d:\Downloads\Marguerite\scripts\model-intake-audit.py`；`model-intake-frontier.json` | 真做完 | 两个文件当前存在且非空；只证明新增脚本/基线文件，不证明其 P0=0 运行结论 |
| CLM-009 | E4：JSON 已解析为 25 个 profile 且复验通过 | 未找到对应原始解析日志；`seed_models.json` 当前存在 | 宣称不符 | 文件存在不等于报告那次解析/复验有证据；当前模型目录问题按 MIL-077 另记 |
| CLM-010 | E5：1M 激活路径不存在，只能碰巧命中 Long | `core/src/agent/turn_budget.rs` 的会话覆盖/active 档案解析；`sessions.patch contextWindow`（E4 已核） | 宣称不符 | 引擎已有显式会话覆盖入口；真正未闭环的是 Auto 决策、可见状态、成本/裁剪账，不是“完全无入口” |
| CLM-011 | E5：本文所有“已证实”前沿情报均有外网来源可回溯 | E5 仅列媒体名/结论，未附逐项 URL、归档或抓取证据 | 宣称不符 | 当前磁盘无法复核多项“已证实”情报；不据此改模型目录、价格或路线，不把传闻写成事实 |
| CLM-012 | E6：实际跑了 5 个纯静态检查脚本，日志在 `D:/temp/review-*.log` | `D:\temp\review-{hardcoded,secrets,version-sync,gate-coverage,commit-consistency}.log` | 真做完 | 五份日志均存在；硬编码 hits=1374/baseline=1321/new=53，密钥扫描 11684 文件通过，覆盖审计 39/27/12 |
| CLM-013 | E6：WebUI 网关 fail-open 传输层已修复，残留很小 | `webui/src/lib/rpc.ts:673-676,746-750` | 宣称不符 | 外层 `data.ok=true` 时仍直接 resolve `data.payload`，不检查业务 `payload.ok:false`；主表 MIL-009 未闭环 |
| CLM-014 | E6：workbench `/health` 静态看已修 | `workbench/backend/marguerite_workbench/api.py:353`；`packaging/package_workbench.py:168` | 半截 | 路由与打包探测同为 `/api/health`，但未启动 staged 服务；不能记运行通过 |
| CLM-015 | E6：68/100 Tauri 命令零消费者且零授权的精确计数 | 只见报告和过期行号；未保留可复算的三方清单产物 | 宣称不符 | `task_ball_*` 陈旧权限文件可证，但 68/100 当前不可直接复核；主表只保留权限漂移问题，不沿用精确数 |
| CLM-016 | E6：`check-commit-consistency` PASS，tracked 引用自洽 | `D:\temp\review-commit-consistency.log`；`server/app/extended.py:26`；`scripts/check-commit-consistency.py:333-338` | 半截 | 日志存在且 referenced_untracked=0，但扫描不覆盖 Python；server tracked→untracked 实弹仍在，不能外推全仓自洽 |
| CLM-017 | E6/L2：SSH 选项注入、probe 审批与 `-i` 顺序已修 | `core/src/gateway/collab.rs:77-98,196-299` | 半截 | 字段校验、共审批、参数顺序与测试源码存在；真实 ssh 与审批运行测试未取到，不记真做完 |
| CLM-018 | E6/L2：宝塔覆盖顺序与 ZIP 内容已修 | `deploy/baota/build_package.py:32-35`；L2 记录的 ZIP 哈希对账 | 半截 | server 权威脚本后写入，当前 ZIP 有本地哈希证据；Linux 旧库升级和多租户启用未验证 |
| CLM-019 | L5：经验层正常保存与主对话读库已统一，旧库可迁移 | `E:\agent-work\memory-layer-audit\experience-authority-{before,after}.log`；`experience-tests-after-authority.log` | 真做完 | 改前 0/1、改后 1/1，经验模块 17/17；覆盖正常保存、注入与旧库保留语义，不外推其他记忆问题 |
| CLM-020 | L5：行为记忆跨会话污染已修 | `E:\agent-work\memory-layer-audit\dispute-{before,final}.log`；`behavior-role-before.log` | 真做完 | 改前双会话反例失败，改后主聊天+角色路径 4/4；全局显式监控能力仍保留 |
| CLM-021 | L5：tiered 是显式可选层，默认关闭有质量依据 | `E:\agent-work\memory-layer-audit\tiered-prompt-ab-final.log`；`fallback-final-memory.log` | 真做完 | A/B 记录正向/负向误注入及 token 成本，最终 memory 287/287（1 ignored 不计通过）；不表示 tiered 质量达标 |
| CLM-022 | L10：26 个 A 类样本复测为 20 可用/5 前提未满足/1 失败 | `E:\agent-work\action-rollout-plan\runtime-evidence.json:1-30` 及逐动作 records | 真做完 | JSON 明示 sampled=26、view_count=16、unexpected_success_failures=[]；不能外推剩余 102 个 A 类动作 |
| CLM-023 | L10：六命令单测与邻近回归 12/12、28/28 | 未找到对应 Vitest 原始日志；`verify-clean-all.log` 不是这组单测日志 | 宣称不符 | 报告文本不能替代测试输出；三条实机命令另有证据，六命令 12/12 与 28/28 不写成已核实 |
| CLM-024 | L10：三条实机命令 completed，最终 Usage 页 range=30 | `E:\agent-work\action-rollout-plan\nl-runtime-drive.log:2-60` | 真做完 | 三个回执均 `ok=true,status=completed`，最终 `/control/usage`、range=30、usage_mounted=true、active_range 含 30d |
| CLM-025 | L10：全量门禁 26 PASS/8 FAIL/14 NOT_RUN | `E:\agent-work\action-rollout-plan\verify-clean-all.log:710` | 真做完 | `SUMMARY PASS=26 FAILED=8 UNVERIFIED=0 NOT_RUN=14` 与报告一致；证明不是全绿，不能用作六命令或全仓完成证明 |
| CLM-026 | 前次 B1：CSP 自检与桌面壳配置检查通过 | `E:\agent-work\master-issue-ledger\b1-csp-green-selfcheck.log`；`b1-csp-green-main.log` | 真做完 | 19/19 自检和 GUI 配置检查均 exit 0；WebUI 构建未取结果，所以主表 MIL-022 仍半截 |
| CLM-027 | 前次 B1：GUI panic 与适配假绿的源码契约已转绿，但 Rust 测试未完成 | `E:\agent-work\master-issue-ledger\b1-{panic,adaptation}-source-{red,green}.log`；`b1-adaptation-red.log` | 宣称不符 | 只能证明源码契约变化；适配 Rust 编译曾被其他 WIP 的 `set_turn_allowed_tools` 缺失阻断，panic 定向测试未取得结果，均只记半截 |

### 宣称核销结论

- **有日志也不能扩大范围**：CLM-001/012/016/022/025 证明的是一次检查或一组样本，不证明全仓、全栈或全部动作面。
- **有文件也不能代替验证**：CLM-007/009/023 因缺原始运行日志记宣称不符；CLM-008 只核销文件交付。
- **静态翻案不能升级**：CLM-002/014/017/018 的当前实现保留，但运行验收未闭合，所以主表对应项最多半截。
- **报告写错也不能抹掉真问题**：CLM-003/010/013/015 的绝对断言或精确数字失效，但资源治理、1M 产品入口、双层 `ok`、Tauri 权限漂移仍需继续处理。

## 4. 给既有工作线的补充说明（只交接，不重复实施）

1. **模型线**：MIL-181 与 MIL-076 已是静态修复，不要按 E1 旧行号再改一遍；MIL-075 的 high/max 协议断言必须先拿官方来源和真实请求证据，不能只按外部材料改枚举。MIL-080 按用户已拍板的 `Auto + 顶部常驻状态条`；MIL-081 按 `normal + Long/Code 自动 deep + 气泡说明升档原因`。
2. **输入框线**：MIL-040 需要“选择项目 / 使用当前目录 / 明确临时工作区”的非阻塞三选一与常驻临时徽标；只改 `workspace.rs` 默认值不算闭环。MIL-078/081/082 与草稿、引用、发送前能力事实同属一个事务面。
3. **编排记忆 R0–R10**：MIL-106–121 与 MIL-091–101 按原路线执行；本台账没有把静态底座当成生产证据。R0/R1 的完成声明必须有故障注入后的执行停止与恰好一次 finalize 证据。
4. **协作线**：MIL-144–147 以 L7 的权威边界为准；SSH 远程运维不等于多人云项目，CRDT 原语不等于在线协作，Agent team 不等于人类组织。
5. **竞品/官网线**：MIL-159–179 与 L8 合并排期；示例价格、法律条款、PSP、域名、证书、真实客户证据均需真实输入，不能由编码代理自行编造。
6. **动作桥接线**：MIL-140/186 只核销 26 个样本的 20/5/1 与三条实机命令回执；六命令 12/12、28/28 未找到原始 Vitest 日志，记宣称不符。全量门禁仍是 26 PASS/8 FAIL/14 NOT_RUN，不得把 587 个语义动作写成 587 个已验收动作。
7. **最终门禁线**：本文件生成与局部静态检查不等于全仓完成；本次续做只改台账，不运行编译或门禁。任何后续完成声明仍只认对应范围内的新日志，完整完成则只认最后一次独立 `bash scripts/verify.sh --clean --all` 的每条 `[PASS]`、无 SKIP 冒充与 exit 0。

## 5. 验证与变更记录（续写）

### 2026-11-07 · 台账初版

- 已完整读取 E1–E5；E6 读取五路审查报告、未决汇总及最终汇总对应的本地 L1/L2，未把 13k+ 行工具日志当成新问题逐条重复计数。
- 已对账 L1–L11 的近期结论；外部材料中的路线建议、传闻型号和竞品功能愿望单没有伪装成当前代码缺陷。

### 2026-11-08 · 中断后续做：六份材料 × 磁盘 × 宣称交付三方核销

- **本次续做只修改本台账**：未追加产品代码改动、未运行编译或产品门禁、未提交。前次 B1 三项产品变更只按当前磁盘和已有日志登记，CSP 静态守卫有证据，Rust/WebUI 验证缺口保留为半截。
- **覆盖与去重**：主表 186 条问题、宣称核销 27 条，共 213 个唯一 ID；E1 的 44 个 backlog ID 全部映射，E2–E6 各章节/五路报告均纳入，同一问题不重复计数。
- **主表结论**：真做完 5、半截 33、没做 134、宣称不符 14。真做完仅限经验库、行为隔离、7+1 层口径、tiered 默认策略和三条实机命令，均附对应日志，不外推全产品。
- **宣称核销结论**：真做完 11、半截 5、宣称不符 11、没做 0。E4 `P0=0`、E4 JSON 复验、L10 六命令 12/12 与 28/28 因缺原始日志记宣称不符；E2 的 14 道架构门禁找到完整日志，未误判。
- **重点翻案**：窗口状态、两份 dist、1M 引擎入口、SSH、宝塔、经验库、行为隔离按当前代码/证据改写；WebUI 双层 `ok`、Tauri 权限漂移、模型目录、商业闭环等真实问题继续保留，未因报告写错而一并删除。
- **结构验证**：最终脚本读取结果为 `MIL_ROWS=186`、`CLM_ROWS=27`、`TOTAL_UNIQUE_IDS=213`、`DUPLICATES=[]`、`BAD_MAIN=[]`、`BAD_CLAIMS=[]`、`E1_MISSING=[]`、`SOURCES_MISSING=[]`，文件 99,591 字节（第 6 节分波后快照；后续以最新落盘校验为准）。
- **落盘验证**：`git diff --check -- docs/audit/2026-11-07-master-issue-ledger.md` exit 0；`scripts/assert-deliverables.sh docs/audit/2026-11-07-master-issue-ledger.md` exit 0。
- **边界**：本次没有重新评估当前编译状态，也没有用新运行去补写旧报告的证据。主表中 134 条没做、33 条半截和 14 条宣称不符仍是明确的未收敛工作，不因台账完成而视为产品完成。

## 6. 未收敛问题分波（134 条没做 + 14 条宣称不符）

> 本节只重排既有 ID，不新增问题、不改变主表结论。分类结果为 **A 5 / B 38 / C 4 / D 101**，合计 148；A 是本人可独立闭环的小批，B 先定设计，C 建议关闭/删除，D 交还原工作线。分类不是严重度排序，也不授权跨工作线施工。

### 6.1 A 类：一周内能真正做完（5 条）

| 顺序 | ID | 一周闭环的缺口与验收 | 文件冲突/是否可并行 | 为什么在 A 类 |
|---|---|---|---|---|
| A1 | MIL-035 | 给 `check-version-sync.py` 增加显式 UTF-8 stdout/stderr 配置；用含中文的 Windows 重定向日志验证无 GBK、无 BOM，既有版本同步检查退出码不回归 | `scripts/check-version-sync.py` 单文件；可与 A2/A3/A4 并行 | 根因、改法和验收都可机械判定，不依赖其他工作线或产品决策 |
| A2 | MIL-031 | 按 AGENTS 的 artifacts 整目录忽略政策收敛 `.gitignore`，覆盖 work/generated/.screenshots/licenses/误名构建文件；用 `git check-ignore` 正反例和 tracked 清单验收，不删除用户证据 | `.gitignore` 单文件；可与 A1/A3/A4 并行，禁止 `git add -A` | 现有政策已给出唯一口径，只需修规则与反例，不必再设计目录治理 |
| A3 | MIL-021 | 统一 pyengine/baota 的 Starlette 兼容区间并给 workbench 生成可复现依赖锁；新建隔离环境解析依赖，跑 pyengine 与 deploy 契约测试，证明不再互斥 | `pyengine/pyproject.toml`、`deploy/baota/requirements.txt`、workbench 依赖文件属同一变更组；与 A4 可并行，三组文件不重叠 | 约束冲突和验收环境都明确，主要是版本钉定与隔离复测，不需要新架构 |
| A4 | MIL-008 | 产出 Tauri 命令×webview 消费者×capability 三方清单，删除已证实的陈旧 task_ball 权限文件，给真实 webview 命令补授权、给内部 host 命令写明白名单；验收为零陈旧权限、零未授权公开命令 | `gui/src-tauri/{src/lib.rs,build.rs,permissions/**,capabilities/**}` 同一串行组；**与 A5 抢同一 capabilities，必须在 A5 前完成** | 范围是配置与静态对账，已有命令和调用点可机械枚举，无需等待其他功能完成 |
| A5 | MIL-046 | 在 A4 清单基础上逐窗收紧 main/pet/task/conversation 权限；用越权 invoke 反例证明浮窗拿不到主窗 IPC，合法拖拽/隐藏不回归 | 与 A4 共用 `capabilities/*.json` 和 `src/lib.rs`，**不得并行，排在 A4 后** | 依赖已前置且只剩四个窗口的最小权限矩阵与反例，能在一周内完整验收 |

### 6.2 B 类：需要先做设计（38 条）

| ID | 动手前必须先定的决定 | 为什么在 B 类 |
|---|---|---|
| MIL-184 | 先按工作线确定未提交文件的归属、原子提交组和禁止清理清单，再决定哪些日志可归档、哪些 WIP 保留 | 不先定归属就清理或提交，必然误伤他人改动并破坏回滚证据 |
| MIL-040 | 先定未绑定工作区的三选一交互、默认选项和“临时工作区”常驻标识，再同步后端回落语义 | 只改 AppData 默认路径会让 UI 与真实写根继续分叉，必须前后端同一契约 |
| MIL-056 | 先定设置信息架构（目标分区数、目的地归属、保存/撤销模型），再移动 26 个分区 | 不先统一导航与保存语义，移动分区只会制造第二套入口和更多失配 |
| MIL-070 | 先定 Spec/变更/预览的权威对象、Accept/Discard 状态机及 Discard 的真实回滚边界 | 产物权威和回滚语义不定，三 Tab 会变成新的假成功入口 |
| MIL-072 | 先定默认/环境/会话/项目四层配置的优先级、覆盖与重置规则，再做“有效配置”页 | 没有唯一生效值算法，配置页会把多源冲突展示成错误事实 |
| MIL-074 | 先定模型 manifest 的 `effort_wire`、可用档位、未知能力和 provider 适配 schema，再改各 provider 注入 | 继续按模型名补丁式注入会让每家字段和 UI 能力声明再次漂移 |
| MIL-075 | 先用官方文档确定 DeepSeek V4 各型号的 effort 枚举和兼容策略，再决定 high/max 映射与回退 | 外部协议事实尚未核实，直接改 low/medium/high 可能把正确请求改坏 |
| MIL-079 | 先定统一 ContextLedger 的预算分类、比例、借用和输出预留，再调整 1200/4096 两个局部常数 | 单纯放大记忆与前缀会挤掉历史、工具和输出，必须全局一本账 |
| MIL-083 | 先定草稿在 local、服务端与离线 outbox 中的权威、冲突及发送成功清除语义 | 双端各自为权威会覆盖草稿或误清未发送内容 |
| MIL-084 | 先定唯一压缩入口及各策略（语义摘要/分层保留/滑动窗口）的调用顺序和账本，再处理多套实现 | 不先统一行为契约，删一套“死代码”可能删掉正在兜底的策略 |
| MIL-085 | 先定 masking 在角色/Tool 配对、摘要和 spool 引用中的位置，再实现历史工具输出遮蔽 | 位置错一点就会拆 Tool 配对或让摘要失去原文回读，必须先证明不变量 |
| MIL-086 | 先定摘要模型选择、半窗触发、后台调度、失败回退及与主请求共享预算的规则 | 摘要链不定，后台 LLM 会争抢前台预算并引入新的延迟与成本 |
| MIL-088 | 先定 ContextLedger 各类配额、headroom、输出预留、小窗口拒绝/降级和借用顺序 | 配额不定就接线会重复裁掉当前用户、安全约束或输出空间 |
| MIL-089 | 先定工具结果 envelope、spool_ref/sha256、按年龄/错误/引用的折叠规则和原文取回契约 | 折叠语义不定会丢根因或伪造原文引用，无法靠调字符阈值补救 |
| MIL-090 | 先定 prefix generation 的失效事件、稳定字节布局和 `cache_read/prompt_tokens` 主指标，再改缓存控制 | 工具/记忆变化若不发新 generation，会把陈旧前缀误报成命中 |
| MIL-103 | 先定 dated price schema（cache read/write、峰谷、促销、批次、长上下文）及真实 usage 回算口径 | 价格维度与计费来源不定，路由和官网会一起算错成本 |
| MIL-104 | 先定模型 manifest、探针矩阵、上线回归、证据格式和回滚条件，再建设“上新即测”流水线 | 没有统一验收与撤销规则，接新模型只会把未验证能力快速发布 |
| MIL-120 | 先定蜂群的 token/美元/墙钟硬上限、分片去重键、早停与超限降级回执 | 先提并发会把预算失控和重复副作用一起放大 |
| MIL-121 | 先定普通 Team 与 formation 是共用一套执行/验收协议，还是明确保留两套适配层及各自证据边界 | 语义不先裁决，继续互借 DAG、成本和完成证据会形成第三种口径 |
| MIL-122 | 先定 `allowed-tools` 的强制位置、空列表语义、与模式/角色权限的交集和错误回灌 | 只在 loader 或 UI 检查会被其他执行路径绕过，且空列表含义未统一 |
| MIL-123 | 先定 L2 是全文还是预算拒绝、L3 白名单/路径逃逸/范围读取和 token 记账方式 | 直接取消 4000 字上限会放大上下文，L3 不设边界又会引入文件安全问题 |
| MIL-124 | 先定 SKILL.md/YAML 共用解析器、semver/lock、原子安装与安全扫描覆盖，再改注册流程 | 两种格式各自演进会让依赖、权限和恶意内容扫描继续分叉 |
| MIL-125 | 先定工具 Schema 的 additionalProperties/嵌套错误、provider 不支持 strict 时的降级与副作用零点 | 严格度不定会误拒正常调用或放行危险参数，不能一刀切 |
| MIL-127 | 先定统一 ToolError 分类、retryable/retry_after、非幂等写 unknown 与模型修复提示，再改重试 | 错误语义不定会把策略拒绝、参数错误和可恢复网络错误混成盲重试 |
| MIL-128 | 先定失败/超时策略的默认值、单一环境变量真源、退出方式及非幂等写保护，再谈默认启用 | 直接翻开关会改变成本与副作用语义，另建开关又会造成配置双权威 |
| MIL-130 | 先定每种 patch 槽位的真实命令、参数、审批、结果与回滚契约，再替换 UnimplementedExecutor | 没有逐插件执行器规格，任何“通用执行器”都只能成为另一种假实现 |
| MIL-132 | 先定外部钩子的进程协议、权限、超时、输出上限及 PreCompact/UserPromptSubmit 生命周期 | 钩子边界不定会引入任意进程执行和上下文泄漏风险 |
| MIL-133 | 先定 filemap/def-ref 数据形状、索引更新、行号稳定及主上下文消费方式，再实现代码骨架 | 只生成漂亮 filemap 而没有稳定索引和消费契约，很快会变成第二份过期文档 |
| MIL-137 | 先定 MARGUERITE_* 登记字段、默认/密钥标记、读点扫描真源和未登记处理，再补齐 134 个变量 | 机械抄变量名会制造假的“已登记”，无法证明实际生效与可配置性 |
| MIL-138 | 先定竞品 importer 的来源格式、只读范围、映射、增量去重和错误报告，再写导入器 | 来源与去重不定会重复导入或修改竞品数据，违背只读单向边界 |
| MIL-152 | 先定知识空间 ACL 是继承来源还是管理员强制共享，以及 TTL、导出、彻底删除和停用迁移语义 | 权限与生命周期不定会把私有来源静默扩权，也无法证明删除完成 |
| MIL-157 | 先定中英文是否由同一结构化内容源生成及允许差异，再对齐导航、事实和 CTA | 逐页手改英文站会继续漂移，必须先要单一内容源 |
| MIL-159 | 先定版本化套餐/区域价格目录及官网、订单、桌面 entitlement 的单源与真实价格审批人 | 数据模型和所有者未定就写价格，既会虚构商业承诺也无法对账 |
| MIL-161 | 先定预登记收集字段、同意文本、存储位置、确认/跟进回执与 CRM 承接方，再做表单 | 没有后台与处理人，做一个“成功提交”的表单就是假闭环且有合规风险 |
| MIL-164 | 先定付费的是支持/私有服务而非 MIT 软件授权，以及最小可售 SKU，再改档位措辞 | 商业边界不清，改文案会把服务合同与开源许可继续混为一谈 |
| MIL-175 | 先定数据驻留、派生数据清单、导出格式、删除 SLA 与删除证明的签发/验证方式 | 只加“删除”按钮无法覆盖模型外发、缓存、备份和派生数据，证明会失真 |
| MIL-176 | 先定套餐生命周期、本地/BYOK/托管边界、超额决策和模型成本透传/硬上限，再设计价格 | 这些事实不定，免费层和“无限量”承诺会直接破坏单位经济 |
| MIL-182 | 先按所属工作线确定巨型文件的模块边界、抽取顺序和每一步可回退点，再拆 ChatView/orchestration 等 | 跨线同时拆文件会放大冲突与行为回归，必须先定串行重构路线 |

### 6.3 C 类：该删就删 / 建议关闭（4 条）

| ID | 关闭或删除建议 | 为什么在 C 类 |
|---|---|---|
| MIL-032 | `_tauri_build_*.log` 与误名 `dist）` 属生成垃圾，直接删除并加忽略；Windows wheels 的保留/移除另交打包发布线，不在本行强行关闭 | 生成日志和误名文件没有产品价值且会污染提交，删除它们不需要再设计；涉及发行兼容的 wheels 不混入这个判断 |
| MIL-102 | 将“模型内建记忆必然与工作台重复投喂”从当前缺陷清单关闭，仅在获得具体模型官方记忆机制与重复注入证据后再立项 | 当前前提依赖未证实型号/传闻，不能据此改记忆架构；真实存在的去重与成本问题已由 MIL-090/103 承接 |
| MIL-178 | 将邀请返利、大使和现金伙伴计划移出当前产品缺陷台账，转为有真实客户、资产与单位经济后的商业候选项 | 当前没有足够真实案例和成本依据，提前建设是路线堆叠而不是修缺陷，返利数字也不该预设 |
| MIL-180 | 将“本地优先、可审计、多模型、团队交付物”作为商业站位备注关闭，不列为待修产品问题 | 这是战略定位而非可验收缺陷，具体工程缺口已由成本、协作、官网和证据链各 MIL 项承接，保留会重复计数 |

### 6.4 D 类：该由别人做（101 条）

| ID | 归属工作线 | 为什么在 D 类 |
|---|---|---|
| MIL-001 | 安全处置线 | 吊销/轮换、仓库可见性与历史改写需要账号权限和外部处置，不能由本任务代替确认或执行 |
| MIL-002 | 文档/最终门禁线 | 硬编码基线只减不增的策略和 53 条新命中需由门禁所有者逐条裁决，不能为抢全绿私自抬基线 |
| MIL-004 | 打包发布线 | 签名材料、更新清单和真实更新链属于发布所有者，且缺外部签名条件，不能在此伪造验收 |
| MIL-005 | server 多租户 + 构建链 | 多租户目录 tracking 与 Python 扫描盲区要由两条责任线共同收敛，当前热区不能由本任务越权改 |
| MIL-006 | server 多租户线 | DDL 唯一权威与生产迁移归 server 线，替换校验对象必须连同其生产测试一起处理 |
| MIL-007 | server + 构建链 | server 测试依赖、调度与部署契约要纳入原生产线的门禁设计，不能只在本地补一条命令冒充覆盖 |
| MIL-009 | gateway/TUI + RPC 客户端线 | 双层 `ok` 涉及服务端 envelope 与所有客户端，需原 RPC 线统一契约，本任务不另造一套归一化 |
| MIL-010 | E2E/CI + 最终门禁线 | CI 与本地门禁的单一调度源由门禁线维护，workbench parity 也必须在其统一计数内修复 |
| MIL-011 | 最终门禁线 | 当前红绿只能由该线的一次新鲜全量门禁确认，历史日志不能由本任务改写成当前结论 |
| MIL-012 | Harness + 提交一致性线 | staged/HEAD 与实现文件必须按 Harness 原子提交组处理，不能拆开来补一个“通过”状态 |
| MIL-014 | gateway/TUI 线 | 约 50 个网关缺陷已有负责线和冻结范围，应在其状态机与回归中统一收口，不追加第二套修法 |
| MIL-016 | EDG/Harness 线 | 标定、质量收益和 87.93% 对比必须沿用 EDG 测量协议，本任务不能用静态代码替代实测 |
| MIL-017 | 打包发布线 | package_app、安装器、配置回滚与桌面回滚属于同一发布事务，必须由该线串行修复 |
| MIL-018 | 运维/官网线 | DNS、SSL、SMTP、支付和宝塔验收依赖生产账号与部署权限，本任务没有这些外部条件 |
| MIL-019 | gateway/TUI 线 | 设备回执持久化需与网关存储和审计契约一致，不能只在返回值中把 false 改成 true |
| MIL-020 | gateway/TUI 线 | custom provider 请求头脱敏、旧数据迁移和 RPC 形状必须统一处理，属于该线既有安全债务 |
| MIL-024 | pyengine/gateway 线 | capability token 的真伪校验在侧车，必须沿该链验证，不能仅凭网关形状检查判安全或不安全 |
| MIL-025 | E2E/CI 线 | 全量 e2e、GREEN/backlog 集合和选择器证据由该线维护，本任务不重跑也不手改通过数 |
| MIL-026 | 前端/桌面线 | 多个控件各自有不同 WIP 与失败语义，应逐控件回归，不能把旧清单当成当前统一缺陷包 |
| MIL-027 | 接线审计线 | B 轴消费者与 D 轴孤儿必须和 audit-wiring 基线同批处置，不能用更新基线掩盖债务 |
| MIL-028 | pyengine 线 | unit/契约/gateway/裸收集要按该线分层重跑并明示 UNVERIFIED，历史红绿不由本任务推断 |
| MIL-029 | 构建链/pyengine 线 | 路由、质量、安装器校验的执行入口和 tracking 应由原构建链统一接线 |
| MIL-034 | 安全处置线 | unknown 凭据有效性及其他公开仓库扫描需要账号/网络授权，不能把未复核写成安全或泄露 |
| MIL-042 | 打包发布线 | Windows 签名证书与 CI 注入由发布所有者处理，本任务无法提供证书或消除 SmartScreen |
| MIL-043 | 打包发布线 | latest.json 多源、生成、签名校验和上传必须与发布链同批，不能单独改 endpoint 形成假冗余 |
| MIL-044 | 界面线/桌面线 | 标题栏的键盘、高对比度、双击与 DPI 需要真机走查，不能由静态代码推断已通过或失败 |
| MIL-045 | 桌面线 | 托盘首次引导与退出偏好需要当前产品交互验收，旧“无截图证据”不等于已复现缺陷 |
| MIL-048 | 界面线/桌宠线 | 遮挡与命中区域必须在真机多窗口下复现并调层级，不能凭旧截图改当前布局 |
| MIL-049 | 界面线/Onboarding 线 | 首启体检要复用现有诊断与修复入口，属于该线完整首启流程而非独立新页面 |
| MIL-050 | 打包/更新线 | 回滚进程替换与归档是同一事务，需该线用真实双实例反例验收 |
| MIL-052 | 界面线 + 输入框线 | 顶栏与 composer 正由两条线收敛，模型/档位唯一入口不能由本任务再改一遍 |
| MIL-053 | 界面线 | 术语解释与入口要按整体信息架构统一，不能零散加 tooltip 造成更多状态语言 |
| MIL-054 | 界面线 | 右栏宽度、tab 和空态属于全量走查范围，应由该线一并验证而非重复修改 |
| MIL-055 | 界面线 | 左栏导航与项目分组正在该线收敛，本任务不另起第三套分类法 |
| MIL-057 | 输入框线 + 会话线 | 失败后的绑定/重试/换模型动作要和失败状态机同批，不能只在消息末尾加按钮 |
| MIL-058 | 界面线 | 时间格式与微文案应由该线统一文案规范，六点省略号也需以当前 UI 复核 |
| MIL-059 | 会话/RPC + R0/R1 | 切会话、重连和多写属于 R0/R1 的终态与所有权故障注入，不能把风险清单当已复现 bug |
| MIL-060 | 界面线 | 壁纸蒙层与消息结构需按主题实测，不在本轮重复视觉走查 |
| MIL-061 | 界面线第一批 | I-001 已有明确复现、截图和批次，直接归该线做草稿保存，不重复修 |
| MIL-062 | 界面线第一批 | I-002 的 dirty 标签与路由恢复已有归属，需与其余四项同批回归 |
| MIL-063 | 界面线第一批 | I-003 知识页草稿已有归属，不重复实现另一套 localStorage |
| MIL-064 | 界面线第一批 | I-004 MCP 表单保存已有归属，本任务不抢改 |
| MIL-065 | 界面线第一批 | I-005 筛选持久化已有归属，按该线浏览器证据验收 |
| MIL-066 | 界面线第二批 | I-006/I-007 图谱确认与键盘可达排在第一批后，不能插隊改共享组件 |
| MIL-067 | 界面线第二批 | I-008 知识页重试和列表规模控制与 I-003 同文件，应由该线串行 |
| MIL-068 | 界面线第三批 | I-009/I-011 跨页禁用理由需避开各 WIP 文件，按该线清单处理 |
| MIL-069 | 界面线第三批 | I-010 文件树规模控制与 I-002 同文件，必须等前批结果后接续 |
| MIL-071 | 界面线 | 会话四态、项目分组和批量操作要由现有状态源驱动，不能在前端再造一套状态 |
| MIL-073 | 界面线/设计系统 | 令牌与截图回归由设计系统线统一，不能用新增预览页代替真实页面一致性 |
| MIL-080 | 模型线 + 输入框线 | 用户已拍板 Auto + 顶部状态条，剩余实现和四桶账由两线落地，本任务不另定默认策略 |
| MIL-081 | 模型线 + 输入框线 + R7 | normal 与 Long/Code 自动 deep 已拍板，发送前/气泡原因和子代理档位由所属线接线 |
| MIL-087 | 上下文线 | Tool 配对只是待证伪风险，应由该线先写跨裁剪反例，不能未复现就改序列化 |
| MIL-091 | 编排记忆 R4 | 全局单槽改 turn 台账是 R4 的统一 Candidate/Provenance 工作，不能独立再加一个快照 |
| MIL-092 | 编排记忆 R5 | M2 重复召回与 synapse 去重依赖 R4/R5 的统一候选集，按原路线处理 |
| MIL-093 | 编排记忆 R7 | RoleContext 委派作用域与生产接线由 R7 统一，不能单独补一层就宣称八层委派完成 |
| MIL-094 | 编排记忆 R6 | draft/validated 治理、排序与旧数据迁移属于 R6，不能只隐藏未验证条目而不处理来源 |
| MIL-095 | 编排记忆 R6 | 写回冲突键和项目作用域迁移需 R6 的统一版本与 provenance 设计 |
| MIL-096 | 编排记忆 R4 | hit/empty/degraded 必须进统一 RecallStatus 与台账，不能在前端猜“无记忆” |
| MIL-097 | 编排记忆 R6 | forget/tombstone/TTL 和跨层防复活是 R6 的治理闭环，不能逐层各补一个删除按钮 |
| MIL-098 | 编排记忆 R4 | 1200 总账、handoff 和 long_short 归因要进 ContextLedger，不能只改快照字段 |
| MIL-109 | 编排记忆 R0 | Energy 错误形状与轮边界预算语义由 R0 统一，不能在展示层硬编 0/0 的补丁 |
| MIL-110 | 编排记忆 R1/R9 | steer 与生产 pause/takeover 依赖执行所有权状态机，不能绕过 R1 直接暴露 test-only API |
| MIL-111 | 编排记忆 R9 + EDG | 重复策略、ensemble 缓存和 decision_guard 生产接线由 R9/EDG 联合验收 |
| MIL-112 | 编排记忆 R2 | 失败前置三态与 allow_failed_deps 由 R2 决定并回归，不能本任务私自改依赖语义 |
| MIL-115 | 编排记忆 R3 | 普通团队写隔离、路径规范化和 worktree 合并属于 R3，不能靠字符串锁临时遮住 |
| MIL-116 | 编排记忆 R7 | 角色模型路由与实际 provider 请求证据由 R7 统一，不能只改配置显示 |
| MIL-117 | 编排记忆 R8 | MemberResult/TaskContract、机器裁决与 lead 解释边界由 R8 定义 |
| MIL-118 | 编排记忆 R8 | 成本必须从 usage 汇总到 run/member/lead/debate，不能在编排末尾自行补一个估算值 |
| MIL-119 | 编排记忆 R7 | 多策略 thinking 历史要与统一追加函数和真实 provider 回归同批处理 |
| MIL-126 | 工具线 + agent 热区 | 生产并行必须在 effect/错误/幂等契约稳定后接入，不能为速度提前放开写冲突 |
| MIL-134 | 产线/交付线 | 独立评审、过检合并、verdict、轨迹与 manifest 是同一条产线闭环，不能拆给本任务另做 |
| MIL-135 | 角色/权限线 | 角色 tools 从统一权限真源推导涉及 agent 禁区与权限模型，必须由该线处理 |
| MIL-136 | 会话持久化/gateway 线 | save_snapshot 增量写与旧数据兼容/回滚由该线负责，不能只换 SQL 就宣称写放大消失 |
| MIL-141 | 打包发布线 | workbench zip 的 CI artifact 与独立版本线由发布所有者接入，不能拿引擎版本检查替代 |
| MIL-142 | 接线/前端线 | 路由 meta/nav/group 形状断言是该线的静态守卫任务，范围清楚且无需本任务承担 |
| MIL-143 | EDG/行为研究线 | 同模型同任务双跑必须遵循 EDG 配对协议，静态对照不能改写成行为收益 |
| MIL-144 | 协作线 R10 | 自然人、项目、relay、ACL、事件和跨端同步是 R10 独立里程碑，不能由本任务小包代替 |
| MIL-145 | 协作线 | Git 变更集、控制租约、冲突合并和外部副作用对账由协作架构统一实现 |
| MIL-146 | 协作线 + R6 | 组织记忆晋升/撤回与配额分层必须同时遵循协作模型和 R6 记忆治理 |
| MIL-147 | 协作线 + server 线 | 统一审计需要跨 core/server 的 trace 与证据模型，不能只在某一张表加字段 |
| MIL-151 | 能力/KB 线 | 黄金问答与检索回归是该线知识库闭环的一部分，不能另建无关 CI 测试集 |
| MIL-153 | 能力/KB 线 + 代码智能线 | Repo Wiki 要复用 codeintel 与 KB 的统一来源，不能由本任务再生成一套静态 Wiki |
| MIL-154 | 竞品/官网线 | 375px 与移动导航需该线新鲜截图和外观门禁复核，不能凭旧图直接修 |
| MIL-155 | 竞品/官网线 | 首访字节与 splash 阻塞需该线性能预算和真实网络证据，不能仅按文件大小下结论 |
| MIL-156 | 竞品/官网线 | sitemap/robots/manifest、JSON-LD 与原型索引由官网发布策略统一处理 |
| MIL-158 | 竞品/官网线 | styles/docs 拆分与长滚动由该线按页面结构处理，不在此另做 CSS 大重构 |
| MIL-160 | 竞品/官网线 + server 线 | PSP、订单、发票、退款与 entitlement 需要真实商户及交易验收，不能由本任务伪造 |
| MIL-162 | 竞品/官网线 + 所有者/法务 | 隐私、服务、退款和税务条款必须由所有者/法务确认，不由编码代理自行撰写生效文本 |
| MIL-163 | 竞品/官网线 + 运维线 | 自有域名、主体、备案与生产信任资料依赖真实主体和外部配置 |
| MIL-165 | server + 协作 + 竞品/官网线 | 企业档承诺要与真实组织/席位/SSO/审计能力对账，需三线共同收敛 |
| MIL-166 | 竞品/官网线 | SLA、支持渠道和任务型文档要由真实支持能力与所有者确认，不能虚构响应时限 |
| MIL-167 | server/后台线 | 用户/订单/授权/退款/审计后台要基于 server 权威数据与权限实现，不能只做静态表 |
| MIL-168 | server + 协作线 | 邀请、席位、角色和 SSO/SCIM 属组织控制面长期设计，由该两线实施 |
| MIL-169 | 运维 + 竞品/官网线 | 灾备、状态页、告警与数据驻留需生产运行证据和公开策略配合 |
| MIL-170 | server 线 | 速率限制与租户隔离需安全测试和越权反例，未渗透不能由本任务判漏洞实锤 |
| MIL-171 | 竞品/官网线 | 转化埋点、UTM 和 CRM 看板由商业数据链路统一实施，不另造无后端指标 |
| MIL-172 | 竞品/官网线 + server 线 | 计算器、账单、发票和退款依赖价格目录与真实交易数据，按 BILL 路线处理 |
| MIL-173 | 模型线 + 竞品/官网线 | 模型矩阵要由 seed 单源生成并带验证日期/来源，不能手写另一份能力表 |
| MIL-174 | 竞品/官网线 | 结构化 changelog/RSS/弃用迁移由 CHANGE-01 统一生成，不在此复制一份静态页 |
| MIL-177 | 竞品/官网线 + 插件市场线 | 作者审核、签名发布、安装升级回滚与下载审计需 ECO-01 全链实施 |
| MIL-179 | 竞品/官网线 + EDG | 客户证据与 bare-vs-harness 配对需真实运行，不能把 NOT_RUN 改成公开效果宣称 |

### 6.5 14 条宣称不符：当时到底做没做

> 这里判断的是**当时行为的性质**，不是为报告补证据。“当时确实做了但日志没留”包含只有旧快照、旧产物或部分日志而缺少本轮/全量证据的情况；“当时就没做”表示对应实现、验证或复核本身没有发生，不能再解释成单纯漏留日志。

| ID | 当时性质 | 一句话结论 |
|---|---|---|
| MIL-011 | 当时确实做了但日志没留（本轮全量） | 旧 core/webui 测试及日志确实存在，但当前这轮没有新鲜全量结果，所以是历史执行过而非当前没执行过，不能写成稳定红绿全集 |
| MIL-024 | 当时就没做 | 侧车 capability token 真伪校验链没有完成核验，网关只做了形状检查，不是“安全验证做了但日志丢” |
| MIL-025 | 当时就没做 | 新鲜全量 e2e 没有执行，只有反例自测残留和旧状态文件，不存在一轮可被遗漏的当前全量通过证据 |
| MIL-026 | 当时确实做了但日志没留（组合验证） | 部分控件已有修复实现，但组合构建/逐控件回归未留完整证据，剩余控件不能借“部分修过”宣称整组完成 |
| MIL-028 | 当时确实做了但日志没留（完整当前集） | pyengine 旧分层测试有日志，但 test_gateway 停在 55%、当前分层全集未重跑，所以是旧执行证据不全，不是从未测试 |
| MIL-034 | 当时就没做 | 其余 unknown 凭据有效性与其他公开仓库没有完成复核，不能用主仓扫描代替这批未执行的外部检查 |
| MIL-044 | 当时就没做 | 标题栏键盘、高对比度、双击最大化与 DPI 的真机验收没有发生，不是截图或日志丢失 |
| MIL-045 | 当时就没做 | 托盘首次引导及“以后直接退出”的当前交互验收没有完成，不能把已有 close-to-tray 代码当成已做引导验证 |
| MIL-048 | 当时就没做 | 桌宠/悬浮窗 z-order 与命中区域的真机避让验证没有执行，旧截图只说明当时画面，不证明后来修过或复测过 |
| MIL-059 | 当时就没做 | 切会话、重连重复/丢帧和多标签写入的故障注入未执行，仍属风险假设而非做过验证后缺记录 |
| MIL-087 | 当时就没做 | Message::Tool 与 assistant.tool_calls 的跨裁剪配对反例未写未跑，不能用“可能有风险”冒充已复现或已验证 |
| MIL-154 | 当时确实做了但日志没留（当前复测） | 375px/768px 旧截图与代码取证存在，但当前新鲜截图和外观复核没有，属于旧证据不能覆盖当前状态 |
| MIL-155 | 当时确实做了但日志没留（真实首访） | 媒体静态大小和 preload 配置有取证，但真实首访下载量/阻塞性能日志没有，不能据此宣称当前首访性能已验证 |
| MIL-170 | 当时就没做 | 速率限制与多租户隔离的渗透、越权和自动化验证未执行，不能把未测试说成测试记录缺失 |

**性质计数**：当时确实做了但缺本轮/全量日志 **5 条**（MIL-011、026、028、154、155）；当时就没做 **9 条**（其余 9 个 ID）。两类不得合并为“证据不足”一句话带过。

### 6.6 分波覆盖校验

- A/B/C/D 分别 **5 / 38 / 4 / 101**，合并后 **148 个唯一 ID**，与主表“134 没做 + 14 宣称不符”集合完全一致；`MISSING=[]`、`EXTRA=[]`、`OVERLAP=[]`。
- 14 条宣称性质全部覆盖：`NATURE_MISSING=[]`、`NATURE_EXTRA=[]`；5 条“当时做了但缺本轮/全量日志”和 9 条“当时就没做”没有混算。
- 本节只是对既有 148 条的分波引用，主表与宣称核销表仍为 **186 + 27 = 213 条唯一问题/宣称**，没有因 A/B/C/D 重复引用而增加问题计数。
- 本轮未重新扫描问题、未修改产品代码、未执行编译或产品门禁；A 类是后续施工顺序与验收约束，不是本周已经完成的声明。

