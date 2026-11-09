# Marguerite 中文技术社区工程实践扫描

- 日期：2026-11-07（Asia/Shanghai）
- 范围：Agent 工程化、Windows 桌面分发、Windows 自动化、本地部署与服务化、大模型应用成本。
- 来源：博客园、51CTO、CSDN、Gitee，以及 GitHub 中文作者或中文工程团队项目；另尝试 ChiShiDeNet，但未取得可读正文。
- 边界：只调研与写报告；未改产品代码、未 commit、未安装或复跑上游项目。外部测试计数、性能与成本数字均为原作者口径，不是本机复测结果。
- 不重复：Office/WPS 基础能力、禁宏与 OOXML 已在 [2026-11-07-office-automation.md](2026-11-07-office-automation.md) 记录；媒体生成能力已在 [2026-11-07-generation-capability-inventory.md](2026-11-07-generation-capability-inventory.md) 记录。本文只补 UIA、权限、COM 实例识别等新部分。token 既有账与 A/B 结论见 [2026-11-04-token-accounting-ptc.md](2026-11-04-token-accounting-ptc.md)，本文不重复其 14.27% 等结果。

## 1. 结论摘要

1. **不应重造一套通用 Durable Execution。** Marguerite 已有回合级 checkpoint、副作用 UNKNOWN、幂等键、CAS fence、PlanRun 终态与网络恢复。真正值得补的是 MCP 重连时的工具语义分流、首次提交的请求摘要冲突检测，以及旧 `TaskQueue` 的孤儿恢复。
2. **Windows 桌面端最明确的缺口是 Authenticode，而不是再换一套 Updater。** Tauri updater 的 Ed25519 签名与 Windows 发行者信任是两条链。应补主程序、安装器、卸载器的签名与发布时强制验证，再扩展安装→启动→升级→卸载矩阵。
3. **UIA 已有 pattern、STA 与 10 秒超时，不需要重写。** 但超时只返回 `Unavailable`，无法表达“动作可能迟到生效”；应引入 `UIA_OUTCOME_UNKNOWN`、焦点世代取消和混合 DPI 实测。
4. **本地存储不应全局套用单一 `synchronous` 或引入重型队列。** 现有普通台账 WAL/NORMAL、审计 WAL/FULL 和实际 journal 回读是合理差异。下一步是旧任务队列的租约/fencing、结果 Salvage 与本地 Outbox，而非 Kafka/Redis。
5. **成本优化先修账，再谈压缩。** 当前缓存读取别名归一和“字段缺失不等于零”已经存在；还需补缓存写入别名、请求级幂等合并、原始字段留存、idle/TTL 维度，以及按 normal/cache-read/cache-write/output 分桶的逐请求费率快照。
6. **SQLite→PostgreSQL 双写暂列未来预案。** 当前检索未找到生产 PostgreSQL 连接或双写实现；离线迁移工具可先做，在线双写不应在没有实际 PG 需求时提前上马。

### 证据档次

- **可用**：已实际读取正文、固定提交源码、测试或真实 issue；有可复现机制和一手实践痕迹。不等于本会话复跑成功。
- **仅线索**：转载、理论稿、缺原始数据、缺关键源码或营销/AI 洗稿。只用于提出假设，不作为效果或选型结论依据。
- 所有人日均为**工程估算**，各项工作有重叠，不应相加为总工期。

## 2. 仓库现状与本次落点

| 主题 | 已确认存在的机制 | 本次不再重复建设的内容 | 主要补弱点 |
|---|---|---|---|
| Agent | [turn_checkpoint.rs](../../core/src/agent/turn_checkpoint.rs#L15-L27) 已有 UNKNOWN、幂等键、CAS fence；[network_recovery.rs](../../core/src/agent/network_recovery.rs#L57-L65) 已有错误分类、退避与预算；[chat.rs](../../core/src/gateway/chat.rs#L1102-L1112) 已有真实 `chat.retry` | 通用 checkpoint、UNKNOWN、fence、provider 错误分类 | `RecentSend` 只保存 session/task，未见请求摘要；MCP 重连未按工具副作用语义分流 |
| 桌面 | [tauri.conf.json](../../gui/src-tauri/tauri.conf.json#L31-L83) 有 MSI/NSIS、updater 与 passive；[build.ps1](../../installer/build.ps1#L51-L69) 有版本/SHA 对账；[verify_first_run.ps1](../../scripts/verify_first_run.ps1) 有首启验证 | Tauri updater 验签、载荷哈希、首启冒烟 | Authenticode 全 PE 覆盖、签后强制验证、安装生命周期与权限矩阵 |
| Windows 自动化 | [windows_uia.rs](../../core/src/desktop_automation/windows_uia.rs#L19-L24) 每次调用独立 STA、对象不跨线程；同文件 [#L77-L80](../../core/src/desktop_automation/windows_uia.rs#L77-L80) 有 10 秒超时；已有 pattern 与前后效果回执 | pattern 优先、STA、基础超时、COM 禁宏与 Office worker | 超时后的迟到副作用、焦点世代、DPI/多屏、UIAccess 与 ROT 诊断 |
| 本地服务化 | [persistence/mod.rs](../../core/src/persistence/mod.rs#L26-L45) 统一 WAL、busy_timeout、按台账/审计区分 NORMAL/FULL；[upgrade_guard.rs](../../core/src/persistence/upgrade_guard.rs#L1044-L1101) 有哈希备份；[migrator.py](../../pyengine/src/opensquilla/persistence/migrator.py#L656-L779) 有一致快照和迁移台账复验 | WAL 基础配置、数据库备份、基础迁移守卫 | [task_queue.rs](../../core/src/persistence/task_queue.rs#L176-L230) 的 running 孤儿、租约/fencing、结果恢复与 Outbox |
| 成本 | [llm.rs](../../core/src/model/llm.rs#L2943-L3055) 已对 cache-read 三别名取 max 并区分缺失/零；[prompt_contract.rs](../../core/src/model/prompt_contract.rs#L12-L35) 有稳定前缀与操作审计；[session.rs](../../core/src/context/session.rs#L6-L12) 有压缩快照和回滚 | cache-read 归一、字段存在性、稳定前缀、整份快照回滚 | cache-write 别名、请求级去重、原始 usage、费率快照与分桶、增量压缩的逐块恢复实验 |

## 3. Agent 工程化落地

| 问题（Marguerite 遇到的） | 别人的做法 | 出处 | 素材档次 | Marguerite 该改什么 | 成本估计 | 风险 |
|---|---|---|---|---|---|---|
| **A1. HTTP 工具失败后，POST 与只读请求被同一套重试处理** | AgentForge 固定提交 `2e67cd6` 的 `HttpToolExecutor` 只对 GET/DELETE 且异常链含 `SocketException("connection reset")` 重试一次；测试分别断言 GET 两次传输、POST 失败仅一次。[cite:1] | [HttpToolExecutor.java][cite:1] | **可用** | 把 HTTP/MCP 重试条件写成“操作语义 × 异常 × 预算”矩阵；DELETE 也须业务声明幂等，不能照抄白名单。 | **2–3 人日** | 上游把异常变普通文本且超时达 10/15 分钟，不应照搬；DELETE 不天然幂等。 |
| **A2. MCP 会话失效后，重连重放可能重复副作用** | Qwen-Agent `31a4d36` 在调用前 `send_ping`，失败重建 Client 后再次执行；SSE 默认读取超时 300 秒。[cite:2] | [mcp_manager.py][cite:2] | **可用** | 当前 [client.rs](../../core/src/mcp/client.rs#L480-L519) 已有一次重连，应补“只读/幂等才自动重放”；优先用 ping 发现死会话，写调用传输失败进入 UNKNOWN 并对账。 | **3–4 人日** | 上游 `future.result()` 无超时且递归重连无显式总预算；不能用于结果未知的写调用。 |
| **A3. 首次响应丢失后，同一 clientRequestId 携带不同内容仍会复用旧任务** | CSDN 的 Python 3.11+ / FastAPI / SQLite 可运行 Demo 以唯一 Idempotency-Key + 规范化请求哈希去重：同键同请求返回原任务，同键不同请求 409；Worker 用 version 条件更新，事件先落库再通知。[cite:3] | [长任务 Agent 示例][cite:3] | **可用（Demo 级）** | 扩展 `RecentSend`/`turn_attempts`：持久化 canonical request hash；同键同体重放，同键异体返回明确冲突，而不是静默返回旧 task。 | **2–3 人日** | 示例无真实模型和孤儿 Worker 恢复；正文称租户域唯一，代码却是全局唯一，须以代码为准。 |
| **A4. 长任务需要原子检查点、UNKNOWN 与旧 Worker 拒写** | 51CTO 文提出 `step_result + checkpoint + next_state + outbox` 同事务，超时进入 UNKNOWN，Lease + Heartbeat + Epoch/Fencing 拒旧写回。[cite:4] | [Durable Execution 文][cite:4] | **仅线索** | 只用作故障注入清单；本仓回合 checkpoint 已有同类机制，不另引 Durable 框架。 | **1–2 人日核对测试** | 页面注明文章来源微信公众号，属编辑转载，无配套代码或生产数据。 |
| **A5. UI 从聊天文本推断审批/运行状态** | vivo 存储团队的 KDC 文区分 Runtime 写运行事实、View 只读投影、Control 只提交命令，并明确 `tool.call.result_unknown`。[cite:5] | [博客园 KDC 工程篇][cite:5] | **仅线索** | 作为状态所有权审查表：终态仍由 Rust Runtime 写入，WebUI 不补写；不新增一套 KDC 对象体系。 | **1–2 人日审查** | 作者声明 AI 协作且文章自认开放研究，无可复现实现或运行数据。 |

## 4. Windows 桌面打包、签名与更新

| 问题 | 别人的做法 | 出处 | 素材档次 | Marguerite 该改什么 | 成本估计 | 风险 |
|---|---|---|---|---|---|---|
| **D1. Updater 验签通过，但 Windows 仍显示未知发行者** | Codex App Manager 用 Tauri `signCommand` 覆盖主程序、NSIS 卸载器和最终 setup；`signtool /fd SHA256 /td SHA256 /tr` 轮询时间戳服务。独立验证脚本在 required 模式要求 `Status=Valid`、RFC3161 时间戳，可再钉证书 thumbprint。[cite:6][cite:7] | [签名脚本][cite:6]；[验证脚本][cite:7] | **可用** | 新增同类签名/验签门禁；生产证书配置后，public release 必须 required，缺签、错证书、缺时间戳均失败。 | **3–4 人日，不含购证** | 上游默认 optional 仍允许未签名发布；自签 CI 不证明 SmartScreen 声誉，云 HSM 重试可能计费。 |
| **D2. 只验证首启，未覆盖升级和卸载器** | 同一项目的 `windows-packaged-smoke.ps1` 执行 `/P` 安装、启动观察、`/P /UPDATE` 升级、`/P` 卸载，并在安装后检查主程序与卸载器签名。[cite:8] | [生命周期冒烟][cite:8] | **可用** | 扩展 `verify_first_run.ps1` 为隔离环境生命周期冒烟；保留现有网关 `/health` 与首屏断言，不只检查进程活着。 | **2–4 人日** | “进程未退出”不等于首屏可用；强杀与卸载只能在隔离用户/VM 中执行。 |
| **D3. 更新卡 100%，管理员运行却成功** | pot-desktop #521 记录 Windows 10 从 2.5.1→2.6.0 更新卡住，管理员运行成功；维护者称 2.6 仍需管理员。两版 tag 均为 `perMachine`，不能简单归因于安装模式切换。[cite:9] | [pot-desktop #521][cite:9] | **可用（issue，根因未闭环）** | 建立旧版→新版的标准用户/管理员、每用户/每机器、UAC 拒绝、进程占用矩阵，记录安装器真实退出码；public 灰度，internal 继续禁用更新。 | **2–3 人日** | 单 issue 不能证明 UAC 是唯一根因；改变安装模式可能留下双安装入口。 |
| **D4. 构建机下载 WiX/NSIS 失败导致无法出包** | Pake #1072 的用户 runbook 预置 WiX 3.14、NSIS 3 与 `nsis_tauri_utils 0.5.1` 到 Tauri 缓存目录。[cite:10] | [Pake #1072][cite:10] | **可用（用户方案）** | CI 预热同版本工具缓存，并记录 URL、SHA256、插件 ABI；构建前检查命中，不执行其中的递归清缓存脚本。 | **1–2 人日** | 非维护者正式方案；陈旧缓存、ABI 不匹配和下载供应链污染。 |
| **D5. 更新中断后需要健康握手与回滚证据** | `tauri-delta-updater v0.2.0` 源码含复制前后 SHA256、PID+完整路径等待、`staged/booting/committed` 状态和结构化回滚原因。[cite:11] | [delta-updater Windows 源码][cite:11] | **可用（新项目源码）** | 只借鉴健康状态和诊断字段，暂不替换现有 Updater；先补“新二进制+资源+侧车同一指纹”的启动确认。 | **诊断 2–3 人日；完整回滚 5–8 人日** | 发布当天即扫描，生产证据有限；直接替换 exe 可能破坏签名及 sidecar/resources 一致性。 |

## 5. Windows 自动化：只补既有 Office 审计未覆盖部分

| 问题 | 别人的做法 | 出处 | 素材档次 | Marguerite 该改什么 | 成本估计 | 风险 |
|---|---|---|---|---|---|---|
| **W1. 控件查找退化、COM 对象跨线程** | `Python-UIAutomation-for-Windows` 固定提交提供浅 searchDepth、Value/Window/TransformPattern、限时 Exists/Wait、失效后 Refind；Control/Pattern 不跨线程。[cite:12] | [项目固定提交][cite:12] | **可用** | 本仓已经实现同类 STA/pattern 纪律；只补回归锁和超时后结果语义，不重写驱动。 | **1–2 人日** | 第三方 provider 未必实现 pattern；键鼠兜底仍抢焦点。 |
| **W2. PerMonitorV2 被库改回 V1，多屏坐标错位** | issue #262 记录 PySide6 已设 PerMonitorV2，而 master 在 import 时强制 V1；develop 示例要求在导入库前设置感知模式。另一 DPI issue 还记录 Win10 32 位坐标问题、64 位正常。[cite:13] | [UIAutomation #262][cite:13] | **可用（develop 方案）** | 独立 64 位 UI worker，在进程最早阶段固定 PerMonitorV2；补 100/125/150%、混合 DPI 双屏和负坐标测试。 | **3–5 人日** | 修复未合入 master；混合多屏和 32 位系统差异不能靠单测证明。 |
| **W3. 等待弹窗靠长 sleep，焦点变化后旧动作仍执行** | Jevboard 用原生 COM 订阅 `StructureChanged`，hook 回调不跨进程调用；候选窗最长等待 120ms，用户按键/切窗/焦点变化递增世代号并立刻作废旧遍历。[cite:14] | [Jevboard 运作原理][cite:14] | **可用** | 用“事件提示 + 有界轮询兜底”替代固定 sleep；动作带 focus epoch，写前复核；UIA 超时返回 `UIA_OUTCOME_UNKNOWN`，记录可能的迟到动作。 | **4–6 人日** | 桌面 Subtree 订阅可能形成事件风暴；120ms 是 IME 专用值，不能设为全局常量。 |
| **W4. 高完整性窗口、Session 0 与 UIPI 导致输入失败** | WindInput 记录：签名且位于 Program Files 时 UIAccess/band 提升，用户目录则不同；SSH Session 0 无法驱动 GUI，中完整性消息会被 UIPI 拦截。[cite:15] | [UIAccess spike][cite:15] | **仅线索** | 默认只在交互式用户会话运行并明确降级；确需跨 IL 时再拆最小签名 helper，不全量提权。 | **4–6 人日（若立项）** | 探针分支已 404、OS build 未记，未签名/DPI/UAC 项未完整实测。 |
| **W5. UIAccess 需要构建、签名和安装位置共同成立** | 青简项目以 `QINGJIAN_UIACCESS=1` 控制 manifest，默认未签名构建关闭；提供 SHA256 自签脚本并安装到 Program Files，登录自启由 Explorer `ShellExecute` 拉起。[cite:16] | [青简 build.rs][cite:16] | **可用（借鉴策略）** | 仅在确有跨 IL 需求时做签名/未签名两种 helper manifest，构建后校验 Authenticode、TokenUIAccess 和安装 ACL。 | **3–5 人日** | GPL 项目只借鉴策略不复制代码；自签根证书只能用于开发机。 |
| **W6. 多个 WPS/Office 实例时误接“第一个活动实例”** | 林德熙以 WPS 11.1.0.10578 枚举 ROT，按 `Presentation.Parent` 收集 Presentations，用 HashSet 区分窗口和 Application，并释放 BindCtx/ROT/Moniker。[cite:17] | [WPS ROT 实验源码][cite:17] | **可用（实验级）** | 默认仍创建自有实例；ROT 只用于诊断或显式接管，按文档全路径与 Application 身份去重，不能取第一个活动实例。 | **2–3 人日** | 单文件、硬编码路径、缺完整工程和结果留档；其并发 COM 导出模型不应照搬。 |

## 6. 本地部署、迁移、队列与可观测性

| 问题 | 别人的做法 | 出处 | 素材档次 | Marguerite 该改什么 | 成本估计 | 风险 |
|---|---|---|---|---|---|---|
| **L1. SQLite 锁竞争与迁移后半新不旧** | Memos 26.11.0 配置 WAL、`busy_timeout=10000`、`_txlock=immediate`；SQLite/PostgreSQL 将 DDL 与 schema version 放在同一事务。[cite:18][cite:19] | [SQLite 连接][cite:18]；[Migrator][cite:19] | **可用** | 现有 WAL/NORMAL/FULL 与回读保持不变；只补“DDL+版本原子提交”的崩溃测试，不能复制其 `foreign_keys=0`。 | **2–3 人日** | busy_timeout 不能挽救长事务；直接复制在线 `.db` 不等于一致备份。 |
| **L2. 进程崩溃后 running 任务永久悬空，旧结果可能已被写出** | TaskLite 2.1.0 用 queue/wall/failed/attempts/cursors/meta 六表，schema 3、WAL、每连接 FULL、`BEGIN IMMEDIATE`；启动时认领残留结果，避免重新 spawn。[cite:20][cite:21] | [SQLite 后端][cite:20]；[恢复实现][cite:21] | **可用** | 为旧 `TaskQueue` 增加启动 orphan scan、结果 salvage、lease/heartbeat 与递增 epoch；完成写入必须带 fencing 条件。 | **4–6 人日** | 上游直接拒绝旧库且无迁移；FULL 有延迟成本，不能据此直接开放无租约多 Worker。 |
| **L3. SQLite→PostgreSQL 只复制行，破坏关系和序列** | FungLeo 的快照 `ceac4e0` 固定 13 表白名单、只读 repeatable-read 导出、空目标检查、父子拓扑导入、关系审计；dry-run 真写后回滚，真提交才重置 PG 序列。[cite:22] | [迁移工程复盘][cite:22] | **可用（离线 Demo）** | 若未来启用 PG：迁移独立为交付物，生成版本化 snapshot manifest、逐表 count/hash、关系审计、附件独立校验与回退点。 | **4–6 人日** | 未找到公开仓库，作者明确不代表生产已切换；快照含敏感数据，SQLite 隔离能力需实测。 |
| **L4. 在线双写漂移，立即对账又会误修在途事务** | 携程案例以旧库主写、新库副写，近窗 Job 以旧库为准比对修复，差异写 ES，T+1 再校验，并分批切流。[cite:23] | [携程双写复盘][cite:23] | **仅线索** | 仅作未来预案：SQLite 暂为唯一权威，PG 副写；采用延迟复检、分块哈希、修复账本和“最老未修复年龄”，禁止双向盲修。 | **6–10 人日** | 页面明确标“转载”，且 SQLServer/MySQL 大型订单系统与本仓本地桌面场景差异很大；数字不采用。 |
| **L5. 任务状态已提交，事件却未发布；消费端重复处理** | 码如云生产后端在事务内同存业务与事件，Publisher 只取待发布/失败且次数小于 3 的事件，每批 100；消费端按 `(eventId, handlerName)` upsert 去重。[cite:24] | [Outbox DAO][cite:24] | **可用** | 在 SQLite 内让 task 状态、工具结果与 outbox 同事务；使用进程内 relay，不引 Redis；唯一 `(event_id, consumer)`，耗尽进入可见 DLQ。 | **3–5 人日** | 本地事务管不了外部副作用；至少一次仍会重复，原实现三次后滞留需改。 |

## 7. 大模型应用成本控制

| 问题 | 别人的做法 | 出处 | 素材档次 | Marguerite 该改什么 | 成本估计 | 风险 |
|---|---|---|---|---|---|---|
| **C1. cache-write 多别名重复计价，流式累计 usage 被重复累加** | new-api 固定提交对 cache-write 三种别名取 max，TTL 子集不超过总写入；测试验证 Gemini 累计快照重复合并不翻倍。[cite:25][cite:26] | [归一化源码][cite:25]；[合并测试][cite:26] | **可用** | 保留现有 cache-read 归一，补 cache-write 别名/TTL、provider 原始字段与 schema 版本、请求 ID 唯一约束和累计快照幂等合并。 | **2–4 人日** | 上游别名语义会变化；测试夹具不是生产账单，不能盲套到新 provider。 |
| **C2. 全部 prompt 按普通输入价估算，长上下文档又按会话合计误判** | Copilot Usage Studio 的费率快照为 2026-07-13：`normal=max(0,input-cached)`，长文本价格按每次调用的 normal+cached 判档；原始 source usage 优先，token 估算只作解释/fallback。样本审计保留 raw/normal/cached 分桶。[cite:27] | [计价与审计规则][cite:27] | **可用** | 将 `price_for` 升级为带版本日期的 normal/cache-read/cache-write/output 费率表，逐请求计价后汇总；保留 `provider_reported / Marguerite_estimate / fallback` 来源。 | **2–3 人日** | VS Code 字段不是公开计费 API，本地估算不是发票；费率变化须保留历史快照。 |
| **C3. 每轮全量重写摘要损伤前缀，旧摘要无法逐块恢复** | billion-context v0.2 只压缩已消费增量、保留最近原文和多层源引用。其受控表中 BC billed 为 3,936,749，滑动基线 5,746,120，但固定周期方案更低，为 2,475,567；BC 与基线探针均 78/84。[cite:28] | [预印本与 artifact 导航][cite:28] | **可用（预印本，效果未独立证实）** | 只试点“增量 fold + 逐块原文引用 + 增长门控”，实验必须加入固定周期、仅 doctrine、全量保留三组消融；不得宣称其 31.5% 为本仓收益。 | **6–9 人日** | 单作者、小样本、部分生产数字自报；固定周期方案更省，说明复杂模型驱动并非天然最优。 |
| **C4. 流式日志重复计数，空闲后缓存重写无法归因** | CSDN 作者称按 requestId 去重流式响应，再按空闲间隔、主/子 agent 分析缓存写入；样本为 7 天 4,423 请求。[cite:29] | [Claude Code 成本拆解][cite:29] | **仅线索** | 只吸收实验设计：台账增加请求级去重键、idle 分桶、主/子 agent 与 TTL 维度；不引用其成本比例和 335 美元牌价折算。 | **1–2 人日** | 原始日志未公开，Claude Code 版本交代不全；所有比例与“优化建议收益”均**未证实**。 |
| **C5. 多 Worker 轮询破坏本地前缀缓存** | SGLang v0.4 路由器按近似 radix tree 做前缀亲和并兼顾负载。官方在 Meta-Llama-3.1-8B、8×A100 80GB、完全均衡 shared-prefix 负载中报告命中率 20%→75%、吞吐 82,665→158,596 token/s。[cite:30] | [SGLang v0.4 工程博客][cite:30] | **可用（特定基准）** | 当前不引路由集群；若未来自托管多 Worker，再记录 worker 与实际命中并做前缀亲和，同时设置热点保护。 | **未来 4–6 人日** | 硬件与工作负载完全不匹配，数字不能视为本仓降本证据；路由状态滞后会产生热点。 |

## 8. 可以直接吸收的 9 条

以下按“先修正确性，再修可观测，最后做优化实验”排序。每项都必须先写能失败的回归，不以代码检索或上游 README 代替验收。

### 1. 首次提交增加请求摘要与冲突语义（A3）

- **落点**：`core/src/gateway/chat.rs` 的 `RecentSend` 与接受路径；`core/src/persistence/session.rs` 的 `turn_attempts`。
- **改法**：对 session、用户消息、模型/思考参数及影响执行的字段做规范化摘要；同 clientRequestId 同摘要重放，异摘要返回稳定冲突码。不要把 `chat.retry` 的新 attempt 错判为冲突。
- **验收**：同键同体只创建一个 task；同键异体 0 个新 task 且冲突可见；进程重启后仍能判定；现有 `chat.retry` 测试不退化。
- **成本/风险**：2–3 人日；摘要漏字段会误复用，纳入过多随机字段又会误冲突。

### 2. MCP 重连按副作用语义分流（A1/A2）

- **落点**：`core/src/mcp/client.rs`、`core/src/tools/reliability.rs`、MCP 工具元数据接缝。
- **改法**：只读调用可先 ping 再有界重连；幂等写带同幂等键重试；非幂等写在请求可能已发出后失败，只返回 UNKNOWN 并查询/对账，不自动重放。
- **验收**：模拟“服务器已执行写操作但响应断流”，断言第二次写未发生；只读调用最多一次重连；重连与单次调用共享绝对 Deadline。
- **成本/风险**：3–4 人日；外部 MCP 若无查询接口，UNKNOWN 只能暂停并请求人工核验。

### 3. UIA 超时改为 UNKNOWN，并加入焦点世代与 DPI 矩阵（W1/W2/W3）

- **落点**：`core/src/desktop_automation/windows_uia.rs`、`driver.rs`、独立 UI worker 启动处。
- **改法**：超时不强杀 COM 线程、不返回普通失败，记录动作、目标、前台窗口与可能迟到副作用；用户切窗/按键使 epoch 失效；64 位进程启动最早阶段固定 PerMonitorV2。
- **验收**：注入“阻塞后迟到完成”的动作，UI 显示结果未知而非安全失败；焦点变化后旧写动作不执行；真实 100/125/150% 与混合 DPI、负坐标双屏回读位置一致。
- **成本/风险**：4–6 人日；Windows 无法安全终止所有跨进程 COM 调用，必须保留人工核验入口。

### 4. Authenticode 覆盖三层 PE 并在发布时 fail-closed（D1）

- **落点**：`gui/src-tauri/tauri.conf.json` 的签名钩子、发布 workflow、独立签名/验签脚本。
- **改法**：主程序、NSIS 卸载器、最终安装器全部 SHA256 + RFC3161 签名；public release 强制 `Valid + TimeStamperCertificate + ExpectedThumbprint`，Updater `.sig` 继续独立验证。
- **验收**：漏签卸载器、错证书、无时间戳、签名后改一字节均让发布失败；开发自签与生产受信证书报告分开，不把自签当 SmartScreen 通过。
- **成本/风险**：3–4 人日，不含证书申请；签名服务重试要有失败 marker，避免重复计费。

### 5. 安装生命周期与权限矩阵（D2/D3）

- **落点**：`scripts/verify_first_run.ps1`、安装冒烟 workflow；保持 internal 更新关闭。
- **改法**：隔离 VM/测试用户执行 install→首屏/health→upgrade→uninstall，覆盖标准用户/管理员、每用户/每机器、UAC 拒绝和文件占用。
- **验收**：每格保留安装器 exit code、版本、PE 哈希、端口/首屏结果与卸载残留；旧版→新版和标准用户升级至少各一条真实证据。
- **成本/风险**：2–4 人日；不能用“进程还活着”替代健康检查，也不能在真实用户目录跑卸载矩阵。

### 6. 旧 TaskQueue 增加孤儿恢复、fencing 与本地 Outbox（L2/L5/A3）

- **落点**：`core/src/persistence/task_queue.rs`、任务事件发布点；复用现有 persistence 连接纪律。
- **改法**：增加 lease/heartbeat/epoch、启动 orphan scan 和结果 salvage；状态+结果+outbox 同事务，消费者 `(event_id, consumer)` 去重，耗尽进入 DLQ。
- **验收**：在 spawn 前、外部结果写出后 commit 前、commit 后 ACK 前分别 kill；昂贵步骤不重复执行，旧 epoch 写回失败，重复事件只应用一次。
- **成本/风险**：4–6 人日；外部副作用不因 SQLite 事务变为原子，UNKNOWN 仍需对账。

### 7. usage 原始字段、请求级幂等合并与 idle/TTL 归因（C1/C4）

- **落点**：`core/src/model/llm.rs`、`core/src/usage/mod.rs`、`core/src/events/envelope.rs`。
- **改法**：保存 provider 原始 usage JSON（脱敏）、schema 版本、request/run/member/call ID；cache-write 别名取 max，TTL 子集限幅；流式累计快照按 request 合并，而非逐帧累加；记录 idle 与主/子 agent。
- **验收**：同一累计帧重复两次只计一次；字段缺失保持 unknown；cache-write 三别名不翻倍；旧账迁移不重复插入，原始 JSON 不含密钥或正文。
- **成本/风险**：2–4 人日；原始 usage 可能含供应商扩展字段，需大小上限与脱敏白名单。

### 8. 成本估算改为版本化、逐请求、缓存分桶（C2）

- **落点**：`core/src/usage/mod.rs` 的 `price_for` 与所有汇总视图，统一 `costSource`。
- **改法**：`normal=max(0,prompt-cache_read)`，cache-read/write/output 分别使用对应费率；长上下文档按单请求 normal+cached 判档；历史账绑定费率快照日期。
- **验收**：100 input + 60 cached 只把 40 记为 normal；多个小请求不触发长上下文档；同一旧账在费率更新后仍可复现；界面同时显示估算来源，绝不改称真实账单。
- **成本/风险**：2–3 人日；供应商实际折扣、调整项不可知，继续保留 `Marguerite_estimate`。

### 9. 增量压缩只做带固定周期对照的可逆实验（C3）

- **落点**：`core/src/context/session.rs`、`core/src/context/spool.rs`、`core/src/model/prompt_contract.rs`；不先改生产默认值。
- **改法**：只 fold 已消费增量，保留最近原文、摘要块源引用和稳定前缀；现有整份快照 rollback 继续保留，新增逐块恢复而非替换它。
- **验收**：同任务、同模型、同工具面比较全量保留、固定周期、现有压缩、增量 fold；同时看任务成功率、探针、重取次数、真实 usage/cache-read、请求字节与产物 hash，并验证逐块恢复内容一致。
- **成本/风险**：6–9 人日；质量不持平或固定周期更省就停止，不用 gross token 降幅包装成账单收益。

## 9. 看着有用但不该学的 5 条

1. **引入完整 Temporal/通用 Durable Execution 框架（A4/A5）**：回合 checkpoint 已有幂等、UNKNOWN 和 fence，再叠框架会形成两个状态权威与迁移负担。只补故障注入和旧队列缺口。
2. **为了控制高权限窗口，让 Marguerite 主进程全局 UIAccess/管理员运行（W4/W5）**：扩大全部工具、侧车和渲染进程的权限面，还引入签名、安装位置与更新约束。默认交互会话 + 明确降级；必要时才拆最小 helper。
3. **整体替换为当天发布的 delta-updater（D5）**：源码有健康握手可借鉴，但生产证据少；本仓还有 Python 侧车、WebUI、资源哈希和 Authenticode，一致性远比 exe 差分复杂。先补现有 Updater 的诊断与冒烟。
4. **为 prefix cache 直接部署 SGLang 多机路由（C5）**：8×A100 基准与本地 Windows 工作台、云端 provider 完全不同，新增 GPU/路由/热点运维也不会控制第三方 provider 的缓存。先保留现有稳定前缀和真实命中台账。
5. **根据 billion-context 的单作者百分比直接替换现有压缩（C3）**：其自己的固定周期组 billed 更低，且探针接近饱和；本仓已有整份快照回滚和真实 token A/B 方法。只能做带消融的实验，不能把 31.5% 当承诺。

## 10. 访问失败、降档与未覆盖

| 来源/URL | 尝试方式 | 结果与处置 |
|---|---|---|
| `https://blog.51cto.com/u_14126/15037759`、`https://blog.51cto.com/u_16151153/14477269` | 直接正文抓取 | Tencent EdgeOne 人机验证；未读正文，未采用。 |
| `https://blog.51cto.com/u_16363139/14997255`、`https://blog.51cto.com/u_16213562/15000944` | 成本主题定向抓取 | 同样被 EdgeOne 阻挡；未凭标题推断内容。 |
| `https://www.51cto.com/article/855329.html` | 正文抓取成功 | 页面注明文章来源微信公众号，且无配套代码/生产数据；只列“仅线索”。 |
| `https://www.cnblogs.com/vivotech/p/20635696` | WebFetch 长文；检查本机 Defuddle | 正文在更新章节前被截断，本机无 Defuddle，未安装新依赖；未采用其自动更新段落。 |
| `https://www.chishidenet.com/`、`https://chishidenet.com/`；检索 `"ChiShiDeNet"` | 两种域名直接访问 + 关键词检索 | 直接抓取为空，检索无结果；没有可核验内容，不作任何结论。 |
| Gitee `smallpencil/workbuddy-uia` | 读取 README | 返回 `6003 auth_error`；未采用。 |
| billion-context `blob/main/...` | GitHub 页面 + `gh api` 查默认分支 | `main` 返回 ref invalid；查明默认分支为 `master` 后成功读取，最终引用已改为 master，不把 404 当内容缺失。 |
| new-api raw 文件、Jevboard 部分 raw 文件 | WebFetch 后改 `gh api` 固定提交 | 前者返回空内容，后者部分为空；固定提交源码均成功读取，未以空抓取代证据。 |
| `https://pypi.org/pypi/tasklite-engine/2.1.0/json` | PyPI JSON | 返回空内容；改用 PyPI 正文与 GitHub 固定提交交叉核验。 |
| 51CTO win32com 总结 `https://blog.51cto.com/u_14457/14419502` | 正文可读 | 作者明确写“代码是 AI 写的，我没有自己跑过”，按质量筛子剔除。 |

未覆盖项：未对上游项目执行测试；未做真实证书签名、UAC/多屏/Session 0 真机实验；未运行 Marguerite 全仓构建或 `--clean --all`，因为本轮没有产品代码改动，上述仓库结论均为静态代码复核。外部数字若需进入路线图或发布说明，必须另做同任务、同版本、同环境的本地复验。

## Sources

- [cite:1] [AgentForge `HttpToolExecutor.java` @2e67cd6](https://github.com/changluya/AgentForge/blob/2e67cd6/agentforge-framework/agentforge-agent-core/src/main/java/cloud/changlu/agentforge/agent/tool/http/HttpToolExecutor.java)；[重试测试](https://github.com/changluya/AgentForge/blob/2e67cd6/agentforge-framework/agentforge-agent-core/src/test/java/cloud/changlu/agentforge/agent/tool/http/HttpToolExecutorTest.java)。
- [cite:2] [Qwen-Agent `mcp_manager.py` @31a4d36](https://github.com/QwenLM/Qwen-Agent/blob/31a4d36/qwen_agent/tools/mcp_manager.py)。
- [cite:3] [CSDN：长任务 Agent 怎么稳定运行](https://blog.csdn.net/qq_50684356/article/details/166330541)。
- [cite:4] [51CTO：生产环境 Agent 长任务执行失败后如何避免从头重跑](https://www.51cto.com/article/855329.html)。
- [cite:5] [博客园 vivo：把 Agent 的判断与行动变成可恢复的软件事实](https://www.cnblogs.com/vivotech/p/23560257)。
- [cite:6] [Codex App Manager：Authenticode 签名脚本 @474658d](https://github.com/Wangnov/Codex-App-Manager/blob/474658de8b3013d6f2ee68ce0cc0402219de11cc/scripts/sign-windows-authenticode.ps1)。
- [cite:7] [Codex App Manager：Authenticode 验证脚本 @474658d](https://github.com/Wangnov/Codex-App-Manager/blob/474658de8b3013d6f2ee68ce0cc0402219de11cc/scripts/verify-windows-authenticode.ps1)。
- [cite:8] [Codex App Manager：Windows 生命周期冒烟 @474658d](https://github.com/Wangnov/Codex-App-Manager/blob/474658de8b3013d6f2ee68ce0cc0402219de11cc/scripts/windows-packaged-smoke.ps1)。
- [cite:9] [pot-desktop #521：Windows 更新权限问题](https://github.com/pot-app/pot-desktop/issues/521)。
- [cite:10] [Pake #1072：WiX/NSIS 下载失败处置](https://github.com/tw93/Pake/issues/1072)。
- [cite:11] [tauri-delta-updater v0.2.0 Windows 平台源码](https://github.com/zuoqiuning/tauri-delta-updater/tree/v0.2.0/src/platform)。
- [cite:12] [Python-UIAutomation-for-Windows @05cab19](https://github.com/yinkaisheng/Python-UIAutomation-for-Windows/tree/05cab1972d6e08216eae5c5183f9b3d47e26266d)。
- [cite:13] [Python-UIAutomation-for-Windows #262：DPI 感知冲突](https://github.com/yinkaisheng/Python-UIAutomation-for-Windows/issues/262)。
- [cite:14] [Jevboard：运作原理 @1980e99](https://github.com/AsheeHuang/Jevboard/blob/1980e994b5cffaa00e0477cb7b4a68881ef604d8/docs/how-it-works.md)。
- [cite:15] [WindInput：UIAccess spike 记录](https://github.com/huanfeng/WindInput/blob/c70da4cd66aebb06aa523dee899b8c8a230e90fc/docs/design/uiaccess-band-spike.md)。
- [cite:16] [青简：UIAccess 条件构建 @1faffd7](https://github.com/qingjian-team/qingjian/blob/1faffd7345b25ef15b1fbae9b58af834408cc749/apps/windows/server/build.rs)。
- [cite:17] [林德熙：WPS ROT 实验源码](https://github.com/lindexi/lindexi_gd/blob/cca854e8ba137877771efcc711cee809c3ba1a7f/Pptx/WpsTest/Program.cs)。
- [cite:18] [Memos 26.11.0：SQLite 连接配置](https://github.com/usememos/memos/blob/26.11.0/store/db/sqlite/sqlite.go)。
- [cite:19] [Memos 26.11.0：原子迁移实现](https://github.com/usememos/memos/blob/26.11.0/store/migrator.go)。
- [cite:20] [TaskLite：SQLite 后端 @fd2add9](https://github.com/CaptainLi321/tasklite/blob/fd2add967f411cdd171808baca784d98ae0d076a/tasklite/backend/sqlite_backend.py)。
- [cite:21] [TaskLite：崩溃恢复 @fd2add9](https://github.com/CaptainLi321/tasklite/blob/fd2add967f411cdd171808baca784d98ae0d076a/tasklite/engine/recovery.py)。
- [cite:22] [CSDN FungLeo：从 Node SQLite 到 PostgreSQL](https://blog.csdn.net/FungLeo/article/details/169828627)。
- [cite:23] [转载：携程酒店订单缓存与存储系统升级实践](https://m.blog.itpub.net/28285180/viewspace-2987477/)。
- [cite:24] [码如云：Outbox DAO @e082657](https://github.com/mryqr-com/mry-backend/blob/e082657b3013b0cf05999bda953ddd1d84e70811/src/main/java/com/mryqr/common/event/publish/infrastructure/MongoPublishingDomainEventDao.java)。
- [cite:25] [new-api：usage 归一化 @9c2c370](https://github.com/QuantumNous/new-api/blob/9c2c370a6156b3ac41874231952a938891ac5483/relaykit/dto/openai_response.go)。
- [cite:26] [new-api：usage 合并测试 @9c2c370](https://github.com/QuantumNous/new-api/blob/9c2c370a6156b3ac41874231952a938891ac5483/relaykit/dto/usage_merge_test.go)。
- [cite:27] [Copilot Usage Studio：Pricing 与缓存账口径](https://github.com/fortunes-guardian/copilot-usage-studio/blob/main/docs/pricing.md)。
- [cite:28] [billion-context v0.2 预印本与 artifact 导航（master）](https://github.com/ranxianglei/opencode-acp/blob/master/paper/model-driven-incremental-hierarchical-compression-training-free-multi-generational-context-management-for-long-lived-coding-agents.md)。
- [cite:29] [CSDN：Claude Code 4,423 次请求成本拆解](https://blog.csdn.net/w807139809/article/details/169458575)。
- [cite:30] [SGLang v0.4：Cache-Aware Load Balancer](https://www.lmsys.org/blog/2024-12-04-sglang-v0-4/)。

<!-- GFM reference labels: keep table citations clickable as well as the Sources list. -->
[cite:1]: https://github.com/changluya/AgentForge/blob/2e67cd6/agentforge-framework/agentforge-agent-core/src/main/java/cloud/changlu/agentforge/agent/tool/http/HttpToolExecutor.java
[cite:2]: https://github.com/QwenLM/Qwen-Agent/blob/31a4d36/qwen_agent/tools/mcp_manager.py
[cite:3]: https://blog.csdn.net/qq_50684356/article/details/166330541
[cite:4]: https://www.51cto.com/article/855329.html
[cite:5]: https://www.cnblogs.com/vivotech/p/23560257
[cite:6]: https://github.com/Wangnov/Codex-App-Manager/blob/474658de8b3013d6f2ee68ce0cc0402219de11cc/scripts/sign-windows-authenticode.ps1
[cite:7]: https://github.com/Wangnov/Codex-App-Manager/blob/474658de8b3013d6f2ee68ce0cc0402219de11cc/scripts/verify-windows-authenticode.ps1
[cite:8]: https://github.com/Wangnov/Codex-App-Manager/blob/474658de8b3013d6f2ee68ce0cc0402219de11cc/scripts/windows-packaged-smoke.ps1
[cite:9]: https://github.com/pot-app/pot-desktop/issues/521
[cite:10]: https://github.com/tw93/Pake/issues/1072
[cite:11]: https://github.com/zuoqiuning/tauri-delta-updater/tree/v0.2.0/src/platform
[cite:12]: https://github.com/yinkaisheng/Python-UIAutomation-for-Windows/tree/05cab1972d6e08216eae5c5183f9b3d47e26266d
[cite:13]: https://github.com/yinkaisheng/Python-UIAutomation-for-Windows/issues/262
[cite:14]: https://github.com/AsheeHuang/Jevboard/blob/1980e994b5cffaa00e0477cb7b4a68881ef604d8/docs/how-it-works.md
[cite:15]: https://github.com/huanfeng/WindInput/blob/c70da4cd66aebb06aa523dee899b8c8a230e90fc/docs/design/uiaccess-band-spike.md
[cite:16]: https://github.com/qingjian-team/qingjian/blob/1faffd7345b25ef15b1fbae9b58af834408cc749/apps/windows/server/build.rs
[cite:17]: https://github.com/lindexi/lindexi_gd/blob/cca854e8ba137877771efcc711cee809c3ba1a7f/Pptx/WpsTest/Program.cs
[cite:18]: https://github.com/usememos/memos/blob/26.11.0/store/db/sqlite/sqlite.go
[cite:19]: https://github.com/usememos/memos/blob/26.11.0/store/migrator.go
[cite:20]: https://github.com/CaptainLi321/tasklite/blob/fd2add967f411cdd171808baca784d98ae0d076a/tasklite/backend/sqlite_backend.py
[cite:21]: https://github.com/CaptainLi321/tasklite/blob/fd2add967f411cdd171808baca784d98ae0d076a/tasklite/engine/recovery.py
[cite:22]: https://blog.csdn.net/FungLeo/article/details/169828627
[cite:23]: https://m.blog.itpub.net/28285180/viewspace-2987477/
[cite:24]: https://github.com/mryqr-com/mry-backend/blob/e082657b3013b0cf05999bda953ddd1d84e70811/src/main/java/com/mryqr/common/event/publish/infrastructure/MongoPublishingDomainEventDao.java
[cite:25]: https://github.com/QuantumNous/new-api/blob/9c2c370a6156b3ac41874231952a938891ac5483/relaykit/dto/openai_response.go
[cite:26]: https://github.com/QuantumNous/new-api/blob/9c2c370a6156b3ac41874231952a938891ac5483/relaykit/dto/usage_merge_test.go
[cite:27]: https://github.com/fortunes-guardian/copilot-usage-studio/blob/main/docs/pricing.md
[cite:28]: https://github.com/ranxianglei/opencode-acp/blob/master/paper/model-driven-incremental-hierarchical-compression-training-free-multi-generational-context-management-for-long-lived-coding-agents.md
[cite:29]: https://blog.csdn.net/w807139809/article/details/169458575
[cite:30]: https://www.lmsys.org/blog/2024-12-04-sglang-v0-4/
