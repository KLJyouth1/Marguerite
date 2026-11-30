# 2026-11-04 近期任务成果对账台账（只读）

> 复核方式：只读源码、既有日志/截图/会话报告与 Git 状态；另运行了一次只读的 `scripts/check-commit-consistency.py`。未改源码，未暂存、提交、stash、clean 或 reset；未运行全量 `cargo test`、`verify.sh --clean --all` 或 `npm run build`。
>
> 口径：A 只表示“该任务自身有非孤本、可复跑证据”，**不表示当前整树可发版**；B 表示落地物存在但缺独立验收或只有单次/自述证据；C 表示明确缺一环；D 表示被后续实现或决策推翻；E/F 分别为未做与不可判定。证据链接指向实际读取的文件，不拿文件名猜内容。

## 1. 一句话总账

**A 21 条、B 29 条、C 45 条、D 2 条、E 0 条、F 0 条，共 97 行；第 47 行是与第 7 行重复的沙箱任务，故为 96 个不同主题、97 条清单记录。**

## 2. 台账表

| 任务 | 判定 | 证据（可点链接或路径） | 缺什么 | 我的建议动作 | 是否阻塞发版 |
|---|---|---|---|---|---|
| 1. 断网等待与中断续跑 | **A** | [跨进程续跑](file:///E:/agent-work/network-resume/process-resume-final-2.log) · [真实 UI](file:///E:/agent-work/network-resume/process-resume-success.png) · [多组红绿日志](file:///E:/agent-work/network-resume/) | 全量 lib 仍有 7 红，不能把功能证据外推为全绿 | 保留跨进程与 UI 证据；另修共享全局态后跑权威门禁 | 否（总闸门仍另阻塞） |
| 2. 信任阶梯蓝图：验证技能/特征图/架构杜绝 | **C** | 蓝图 L1-L12（历史标识 `b6ab2b6b:docs/strategy/2026-11-04-trust-ladder.md`） | 文档明示“未实施”；专用验证技能与特征图均仍为 0 | 先完成提交一致性这一刀，再决定验证技能 v0；别同时开三刀 | 否（属下一阶段） |
| 3. 飞机引擎3D拆解演示资产 | **C** | [独立测量](file:///E:/agent-work/engine-exploded/independent-summary.log) · [演示入口](../demo/engine-exploded/index.html) | 独立测量 9 项失败：出画、重叠、段拖动、Tab 目标及 390 横溢出 76px | 先修 9 项并复跑同一测量脚本，不能把两张截图当验收 | 是（若随官网上线） |
| 4. Token 账本与 PTC 回执化 | **C** | [账本与边界](2026-11-04-token-accounting-ptc.md) · [归因字段 RED](file:///E:/agent-work/token-dedupe-trace/red-trace-fields.log) | 183 步缺成员/工具精确归因；PTC 未实现；新增字段测试编译失败 | 先补 `run_id/member_id/call_id/messages_bytes`，再做去重 A/B；暂停 PTC | 是（阻塞真实成本口径） |
| 5. 会话记录加载机制增强 | **C** | 真实重开报告：`session-load-final-2026-11-04/SESSION-LOAD-REPORT.md`（本机工作记录，未随仓库发布） · 原始结果：`session-reopen-e2e-2026-11-04/session-reopen-e2e.log`（本机工作记录，未随仓库发布） | `synthetic=true`；普通关页重开 `cacheHit=false`，只有同页 owner 内缓存与虚拟化证据 | 把完成口径收窄到同页切换；另补真实会话语料和关页重开验收 | 否（但不得宣称跨关页缓存） |
| 6. 收口：合并后重建与权威全量门禁 | **C** | NOT STARTED 等待记录：`2026-11-03-verify-clean-all-wait.log`（本机工作记录，未随仓库发布） · [执行方案](2026-11-04-closeout-prep.md) | 只有方案，没有本次 `--clean --all` 完整日志与退出码 | 独占写位后依次跑 webui 重建、core lib、`--clean --all`，分别保存 log/exit | **是（最高优先级）** |
| 7. 沙箱抽象与工作区快照 | **C** | [现状与新鲜测试](2026-11-03-sandbox-snapshot-gap.md) | 默认 provider 关闭；Docker/Windows 隔离未做；精确回滚不完整；sandbox 簇最终 1 红 | 先修 `ping.py` 环境劫持并复跑整簇；再统一策略、快照与执行语义 | 是（安全能力不得夸大） |
| 8. 甜妹剧本植入与工作台截图 | **C** | 截图 manifest（历史标识 `b6ab2b6b:docs/creative/sweetheart-workbench/shots/manifest.json`） · 剧本（历史标识 `b6ab2b6b:docs/creative/sweetheart-workbench/script.md`） | 6 张原图齐，但三周 vlog 的真实任务、成片、播放与同回合回执未拍；01/02 是 mock LLM 工具驱动 | 只能交付剧本与截图包；补拍同一真实 vlog 任务后再称成片 | 否（营销资产未齐，不阻产品） |
| 9. 回执卡零渲染根因 | **C** | [根因与 44 条测试](2026-11-03-receipt-card-zero.md) | 相对路径产物仍被 core 误报 `present=false`；全量前端当时 6 红 | 修 core 按会话工作区根解析产物，再补真机回读；不以 44 条定向绿代替全量 | 是（交付真实性） |
| 10. 口号守卫化 | **C** | [首版守卫与未收口项](2026-11-03-doc-claim-guards.md) | 新守卫未接 `verify.sh`；既有 doc-drift 与 doc-links 均红；只覆盖 10 条宣称 | 与第 50 条合并验收，接门禁并处理既有红，不把脚本存在当覆盖完成 | 是（文档真实性） |
| 11. bot 一等实体与归属落地 | **C** | [独立监理 §10](2026-11-03-supervision-ledger.md) | 有归属字段与 scoped 数据，但无 Bot CRUD/注册表，routine 不执行 | 先定义最小 BotRecord 与 routine 执行入口，再做迁移与归属验收 | 否（灰度能力，不可宣传完成） |
| 12. 模型原理与工程参数基础 | **B** | 研究笔记（历史标识 `b6ab2b6b:docs/research/model-foundations.md`） · 课程笔记（历史标识 `b6ab2b6b:docs/research/attachments/word-vectors-course-notes.md`） | 文档有落地物，但无独立技术审校或测验证据 | 做一次术语、公式与工程参数交叉审校；不用于直接证明产品收益 | 否 |
| 13. 修 core 14 条失败 | **C** | [全量 7 红](file:///E:/agent-work/network-resume/full-lib-after-retry.log) · [7 条隔离绿](file:///E:/agent-work/network-resume/) | 隔离 7/7 绿但全量 7/7 红；共享态根因未闭环，无权威全量 | 修审批注册表/事件总线/tiered 全局态与 PoisonError 级联，再全量复跑 | **是** |
| 14. 左栏收敛与能力包框架 | **D** | [撤线与 AD 现场](2026-11-04-closeout-prep.md) | 后端 packs 已被后续撤线，索引仍留 466 行新文件而工作树删除 | 先裁决“能力包留还是撤”，按净结果处理索引与前端，不提交半成品历史 | **是（提交前必须裁决）** |
| 15. M3 编队可视化与会话界面 | **A** | [真实运行](file:///E:/agent-work/formation-dock/capture-final.log) · [18 条定向测试](file:///E:/agent-work/formation-dock/formation-tests.log) · [30 条壳回归](file:///E:/agent-work/formation-dock/shell-regression.log) | 仍不代替全量；真实 provider 额度问题需在报告里区分于 UI 机制 | 保留红绿与真运行证据，后续只补全量集成 | 否 |
| 16. 自更新四条故障路径真实验证 | **A** | [四类生产探针](2026-11-03-update-failure-paths.md) | 未覆盖物理 0 字节、安装中途失败、版本回退和重启 pending | 将网络 RST、ACL 写失败、坏签名、截断包纳入发版前固定探针；另补回滚 | 否（既定四项已证） |
| 17. 官网后端+宝塔一键部署包 | **C** | [部署边界与 8 项清单](../../deploy/baota/DEPLOY.md) | 本机无宝塔/Linux/nginx/域名/SSL；第 10 节 8 项服务器验收均未打勾 | 到真实 Linux 宝塔主机逐项验收并保存日志，SMTP/支付继续保持未实现文案 | 是（若对外提供部署包） |
| 18. 审批策略矩阵与并行审批 | **C** | [独立监理 §5](2026-11-03-supervision-ledger.md) · [当前全量](file:///E:/agent-work/network-resume/full-lib-after-retry.log) | 曾经语法阻断；当前审批相关用例仍呈全量红、隔离绿，缺并行语义全量证据 | 先修共享审批注册表与事件总线，再跑多 pending 并发与全量测试 | **是** |
| 19. 记忆检索质量与常驻回归网 | **C** | [回归修复状态](2026-11-04-memory-recall-regression-fix.md) | 新源码未跑新二进制；0.605 预期余量仅 5‰；没有当前权威全量 | 独占时跑 `memory::recall_probe::ratchet_floors_hold`，再纳入常驻全量，不降阈值 | 是（质量棘轮未证） |
| 20. 官网价格与营销活动控制 | **B** | [后台实现](../../server/app/extended.py) · [本地 smoke](../../deploy/baota/smoke.sh) · [支付边界](../../deploy/baota/DEPLOY.md) | 价格/活动编辑与 JSON 同步有实现，但只有本机 smoke，无独立服务器验收；支付明确未实现 | 在真实部署环境复验 CRUD、刷新持久化与公开页同步；价格标“待确认” | 否（真实交易另属未实现） |
| 21. 远控威胁模型与协议 | **C** | 威胁模型 L1-L6（历史标识 `b6ab2b6b:docs/design/remote-control-threat-model.md`） · 协议 L1-L6（历史标识 `b6ab2b6b:docs/design/remote-control-protocol.md`） | 两份都明示未实现、未注册、未改 core；没有 LAN 双端实测 | 先实现最小配对与白名单，再做重放、吊销、越权和断线测试 | 否（远控不得提前宣传） |
| 22. 会话资产化文档 | **C** | [资产架构 L1-L14](../design/session-asset-architecture.md) | 全部目标表、RPC 与 fork 流程仍是规划；文档未验证 | 复用 CasePackage v1 先做本机草稿→导出→fork 最小链，再回写实现状态 | 否（设计阶段） |
| 23. Harness 插件接口规范 | **B** | 规范与诚实边界（历史标识 `b6ab2b6b:docs/design/harness-plugin-interface.md`） · 校验器（历史标识 `b6ab2b6b:scripts/validate_plugin_manifest.py`） · stub（历史标识 `b6ab2b6b:examples/plugins/stub-hello/plugin.json`） | 规范、离线校验器与 stub 在，但无独立验收日志；内核加载器明确不存在 | 保留“不可加载”声明；补校验器正反例与 stub 的独立运行记录 | 否（不得称内核可用） |
| 24. 后台面板范式调研 | **B** | 17 项调研（历史标识 `b6ab2b6b:docs/research/2026-11-03-admin-console-survey.md`） | 未运行各上游后台，属官方资料/局部源码调研，缺第二人复核选型 | 用实际宝塔包验证“免构建 + SQLite + RBAC”选择，不继续扩调研名单 | 否 |
| 25. C 盘清仓与防复发 | **C** | [空间审计](2026-11-03-c-drive-space.md) · [当前脏路径方案](2026-11-04-closeout-prep.md) | 清理动作有记录，但根目录日志/截图/临时产物仍增长，缺防复发门禁 | 先统一证据落盘目录与根目录散文件门禁，再谈继续删除 | 是（磁盘与提交卫生） |
| 26. 官网重做+外观门禁 | **D** | [原稿恢复与门禁摘除](../design/website-authority.md) | 用户后续决策恢复原稿；原稿对新门禁 407 项失败，门禁从 `--all`/CI 摘除 | 不重启视觉重做；只接移动行为红线，达标后才恢复门禁 | 否（阻以改版名义发版） |
| 27. 会话资产化：案例包模型与双向打通路线 | **C** | 路线状态（历史标识 `b6ab2b6b:docs/strategy/2026-11-03-session-assetization.md`） · 适配器设计（历史标识 `b6ab2b6b:docs/design/case-package-and-adapters.md`） | `case.*`、官网 fork、A2UI 与深链均未实现；双向打通只有设计 | 先打通本机导出/导入，不把路线文档当线上能力 | 否（功能未发布） |
| 28. 发版诚实线：提交一致性/CI 雷/对外门槛 | **A** | [当前审计脚本](../../scripts/check-commit-consistency.py) · [门禁首位接线](../../scripts/verify.sh) · [新鲜红态见第 4 节](#4-他没想到的) | 当前审计本身仍红，说明“防线有效”不等于“仓库通过” | 保持红即停；清零未跟踪引用后再跑完整门禁 | 否（防线已建立，仓库另被阻断） |
| 29. 案例包 CasePackage v1 | **A** | [17 条首跑](file:///E:/agent-work/casepack/unittest.log) · [17 条复跑](file:///E:/agent-work/casepack/unittest-final.log) · 夹具（历史标识 `b6ab2b6b:scripts/test_case_pack.py`） | 未证明官网上架/独立复现；只覆盖包格式与安全夹具 | 保留两次运行与篡改反例，下一步接本机 fork，而非直接发布市场 | 否 |
| 30. Harness² 最小闭环 | **C** | [实现文件](../../core/src/harness_evo/mod.rs) · [当前未跟踪引用见第 4 节](#4-他没想到的) | 模块与测试在，但仍未跟踪且缺真实双轨迹、生效与独立编译验收 | 先原子纳入提交并跑定向/全量，不能把 `harness_evo` 文件存在当闭环 | 是（若纳入本版宣称） |
| 31. Harness² 落地方案 | **C** | 研究边界（历史标识 `b6ab2b6b:docs/research/2026-11-03-harness-squared.md`） · 架构提案（历史标识 `b6ab2b6b:docs/design/harness-evolution-architecture.md`） | 架构明示未实现；论文收益未复现，无双轨迹与真实模型对照 | 只做不可变白名单 + Probe schema 的小切片，不宣传 +11.5 | 否（研究/提案） |
| 32. 增长与生态：无公开仓库/无免费额度下的破局 | **B** | 90 天策略（历史标识 `b6ab2b6b:docs/strategy/2026-11-03-growth-and-ecosystem.md`） | 目标命令/RPC 是 MVP 契约；没有真实用户、留存或复跑市场数据 | 先验一个 CSV 工种的真实复跑与留存，不扩写增长口号 | 否 |
| 33. 33 条 core 单测失败隔离重跑定性 | **A** | [分诊](2026-11-03-core-lib-33-triage.md) · [99 次隔离结果](file:///E:/temp/mgt-core-33-triage/isolated/results.json) | 只完成旧二进制分诊，未修 23 条确定性失败，也不证明当前树全绿 | 按 A/B/C/D 分类修；隔离通过不得关单 | 否（分诊交付已完成，修复另计） |
| 34. 10 份未编译文件首次编译与 exit code | **C** | 后续 19 条测试与门禁记录：`reverse-competitive-analysis.md`（本机工作记录，未随仓库发布） · 原 10 文件边界：`dsh-parity-matrix.md`（本机工作记录，未随仓库发布） | 有局部编译/单测，但无权威全量；`crop_png` 等仍有待验项，旧“10 文件”不能整体核销 | 对每个文件列首次编译证据，再跑全量；不要拿四组单测覆盖全部十项 | 是（当前收口证据不全） |
| 35. 会话挖掘与主智能体宪章 | **C** | [当前装配点](../../core/src/orchestration/mod.rs) · [独立监理旧结论](2026-11-03-supervision-ledger.md) | 当前源码已补装配与 prompt 段，推翻旧“完全不进 prompt”；但仍缺新二进制行为验收与计数对账 | 用真实回合证明 P10/P15 硬分支生效，核对 YAML 与派生文档计数 | 否（不得按旧自述宣称） |
| 36. 行为级对比 Marguerite vs 本机 DSH | **C** | 静态矩阵：`dsh-parity-matrix.md`（本机工作记录，未随仓库发布） · 编译边界：`reverse-competitive-analysis.md`（本机工作记录，未随仓库发布） | 主要是包/源码静态比较，没有同任务、同模型、同副作用的行为 A/B | 固定任务与模型跑双轨 trace，比较成功率、步骤、token 与副作用 | 否（研究证据不足） |
| 37. 磁盘清仓 | **C** | [空间审计](2026-11-03-c-drive-space.md) · [本次脏路径见第 4 节](#4-他没想到的) | 清后仍有大量未跟踪证据/临时文件，根目录散文件防复发未闭环 | 先停止新增散文件，按保留/归档/删除清单处理，不盲删证据 | 是（工作与发布卫生） |
| 38. 调度投递腿 | **B** | [独立监理 §6](2026-11-03-supervision-ledger.md) · [分诊 #27/#28](2026-11-03-core-lib-33-triage.md) | 启动补跑、到点事件与幂等键在，但共享临时库导致相关测试不稳定；不是 routine 执行器 | 将投递范围限定为 reminder，修唯一临时目录与跨进程清理，再复跑模块 | 否（若只承诺提醒投递） |
| 39. 补丁痕迹审计与设计权威基线 | **A** | [审计与两次扫描](2026-11-03-patch-trace-and-design-authority.md) · [独立监理复跑](2026-11-03-supervision-ledger.md) | 脚本可复跑且当前会红，但未接入 `verify.sh`/CI；设计目标多项未达 | 保持失败可见，接入合适门禁层；不得把变差写进基线 | 否（审计完成，债务未清） |
| 40. Trae 开源软件声明 | **B** | 声明调研（历史标识 `b6ab2b6b:docs/research/2026-11-03-trae-oss-notice.md`） | 有文档与来源，但无法务/许可证独立复核，不覆盖全部运行时依赖 | 做分发物级许可证清单与人工法务复核，避免只核源码仓 | 是（对外分发前） |
| 41. 监理：质量与真实性复核 | **A** | [监理台账](2026-11-03-supervision-ledger.md) | 监理时点之后源码又变化，旧结论不能全部直接搬到现在 | 保留“独立命令 + 当前静态核验”方法，关键条目按时点重复核 | 否 |
| 42. 稀疏能力路由与反坍缩 | **A** | [实测与设计](../design/2026-11-03-sparse-routing.md) · [模块复跑](file:///E:/agent-work/core-test-fix-a/resume-module-sparse.out.log) · [全量复测](file:///E:/agent-work/network-resume/unified-full-1.log) | 测试路径与生产 top-k 不同，仍须真实请求验证选择质量与 token 收益 | 保留 129 条语料和分类回归，补生产 trace 口径的真实成本对照 | 否 |
| 43. 外部智能体档案摄取与宪章对账 | **B** | 20 份摄取与对账（历史标识 `b6ab2b6b:docs/persona/external-agent-ingest-2026-11-03.md`） | 20/20 已读并有建议片段，但未修改宪章、无第二人评审裁决 | 逐条批准/拒绝建议后再改宪章；保留来源与冲突仲裁 | 否 |
| 44. 对话式剪辑 | **C** | [独立监理 §9](2026-11-03-supervision-ledger.md) · 演示产物：`media-edit-demo/manual-seg.mp4`（本机工作记录，未随仓库发布） | 有真实 mp4 与代码链，但演示缺 `project.json`，真实 ffmpeg E2E 默认 ignored | 补项目状态、版本回滚和非 ignored 真出片回归，不能拿单个 mp4 冒充闭环 | 否（功能不可宣称完整） |
| 45. 独立调度与回合级断点续跑 | **C** | [独立监理 §6](2026-11-03-supervision-ledger.md) | 当时只投递提醒，`chat.retry` 是整轮重跑；后续第 1 条的新证据不能 retroactively 验收本线 | 与第 1 条统一 checkpoint 语义，删除“retry 即断点”旧口径，补独立调度 routine | 是（若宣称断点续跑） |
| 46. bot 一等实体与记忆隔离 | **C** | [独立监理 §10](2026-11-03-supervision-ledger.md) · [全量共享态失败](file:///E:/agent-work/network-resume/full-lib-after-retry.log) | long/short/experience 有 scope，但 tiered/全局态仍会影响隔离；无新全量证据 | 逐层列隔离矩阵，修全局单例并做跨 bot 污染反例 | 是（数据隔离） |
| 47. 沙箱后端抽象与工作区快照（与前面同名项合并判定，注明重复） | **C（同第 7 条）** | [同一缺口矩阵](2026-11-03-sandbox-snapshot-gap.md) | 与第 7 条是同一工作线；不是第二个独立成果，旧“无 RPC”结论已过期但整簇仍 1 红 | 只在第 7 条跟踪整改；本行仅保留用户清单对应关系 | **是（与第 7 条同项，不重复计数整改）** |
| 48. 复用优先前置检查与组件目录 | **C** | [独立监理 §7](2026-11-03-supervision-ledger.md) | `use_skill` 前置检查真实，但四象限 `SkillSurface/allows/filter` 仍无生产消费，缺测试 | 先决定目录可见性是否接生产；补主链路和 fail-closed 独立测试 | 否（不可宣称完整目录） |
| 49. 编排与可靠性接进 dispatch | **C** | [独立监理 §3](2026-11-03-supervision-ledger.md) · [团队用例全量红](file:///E:/agent-work/network-resume/full-lib-after-retry.log) | 调用链真实但默认灰度关闭；当前无独立全量，团队用例只有隔离绿 | 固定灰度范围，补异体复核与真实 dispatch 全量，不把自证当 Passed | 否（灰度，不能默认宣传） |
| 50. 把口号补成守卫 | **A** | [接线债务与复跑](../plans/2026-11-02-wiring-debt-ledger.md) · [守卫脚本](../../scripts/check-assertion-strength.mjs) · [verify 接线](../../scripts/verify.sh) | 守卫只覆盖登记合同，不是自然语言完备证明；官网外观门禁另有摘除决定 | 保持反例自测与棘轮，新增口号必须配可证伪合同 | 否 |
| 51. 对话页视觉与交互重做 | **A** | [独立监理 §8](2026-11-03-supervision-ledger.md) · [样式](../../webui/src/styles/chat-surface-v2.css) | 与设计权威门禁存在字号/断点冲突，不能各做各的 | 统一设计 token 与断点后复跑 32 条层级测试和真实截图 | 否（但需收敛设计债） |
| 52. GitHub 开源作品扫描与借鉴 | **B** | 扫描（历史标识 `b6ab2b6b:docs/research/2026-11-03-github-scan.md`） · Top5（历史标识 `b6ab2b6b:docs/research/2026-11-03-github-top5.md`） | 有筛选与来源，但无独立源码审计或落地效果验收 | 只挑一项做“来源→改动→测试”映射，停止泛扫描 | 否 |
| 53. MausBot 与 rakazo 源码借鉴 | **B** | 源码借鉴报告（历史标识 `b6ab2b6b:docs/research/2026-11-03-mausbot-rakazo.md`） | 属借鉴研究，无独立行为对比与落地验收 | 仅将明确机制转成小型对照实验，保留许可证与来源 | 否 |
| 54. 合规能力释放方案 | **C** | [方案与首批边界](../plans/2026-11-02-capability-release.md) · [后续开关复核](2026-11-03-inert-switches.md) | 首批是默认关闭库；后续又删除假开关，五项主问题未形成完整生产闭环 | 不复活假 feature flag；逐项接生产或明确纯库边界 | 否（不得称能力已释放） |
| 55. 插件市场真实下载安装 | **C** | [缺口 P1-05](2026-11-02-chat-export-gap-list.md) | 按名安装只校验收录；真实下载仅 `install_url`，批量下载/审计/启用链未闭环 | 用本地 HTTP 包源做下载→哈希→落盘→启用→重启反例，区分“收录”与“安装” | 是（若作为市场能力发布） |
| 56. 聊天面逐像素审计与文案修复 | **A** | [独立复核指标与 32 条测试](2026-11-03-supervision-ledger.md) · 虚拟化补测：`session-load-final-2026-11-04/session-webui-directed-final.log`（本机工作记录，未随仓库发布） | 后续虚拟滚动改动仍需全量；视觉指标不等于审美人工验收 | 保留前后几何指标与真实截图，合并最新虚拟化结果后再全量 | 否 |
| 57. 记忆层开关真实生效 | **B** | [当前开关台账 MEM01–MEM04](2026-11-03-inert-switches.md) | 生产读取点已核到，但缺独立端到端“关层后 prompt 不含该层”证据 | 做六层开关的 prompt 字节对照与跨会话持久化复验 | 否（不得只凭配置回显） |
| 58. 回合变更清单与时间轴范围操作 | **B** | [实现模块](../../webui/src/features/turn-changeset/useTurnChangeSet.ts) · [时间轴](../../webui/src/features/turn-changeset/useSessionTimeline.ts) | 有实现与测试文件，但无独立真机范围操作验收记录 | 补跨回合选择、撤销、导出与权限边界的真机测试 | 否 |
| 59. 四向侧栏设计与原型 | **B** | [布局函数](../../webui/src/composables/shell/shellLayout.ts) · [M0 原型](../../webui/src/components/shell/ShellM0Demo.vue) · 多视口证据：`shell-m2-2026-11-02/`（本机工作记录，未随仓库发布） | 原型、测试与多视口图在，但无独立完整交互验收；原型文件本身注明最初不接主壳 | 以最新 App 集成版做四向互斥、焦点、移动抽屉与键盘验收 | 否 |
| 60. 记忆与类脑资料扫描+首批落地 | **B** | 资料扫描（历史标识 `b6ab2b6b:docs/research/2026-11-02-memory-neuro-scan.md`） · 增强计划（历史标识 `b6ab2b6b:docs/plans/2026-11-02-memory-enhancement.md`） | 有扫描和首批模块自述，缺独立质量对照；后续检索棘轮仍未新跑 | 只保留有真实召回提升的首批，其他回退为纯库或删除 | 否 |
| 61. 能量预算与可逆降级 | **B** | [预算模块](../../core/src/agent/energy_budget.rs) · [接线债记录](../plans/2026-11-02-wiring-debt-ledger.md) | 实现/RPC 在，但 `budget.energy.report` 曾被列为零界面消费，缺独立降级实测 | 做超支→降级→恢复三态探针，并决定是否需要 UI 入口 | 否（灰度能力） |
| 62. 工具失败防线接线 | **B** | [可靠性实现](../../core/src/tools/reliability.rs) · 差距矩阵旧缺口（历史标识 `b6ab2b6b:docs/research/2026-11-02-harness-agent-gap-matrix.md`） | 后续实现存在，但缺独立故障注入与“写工具未知结局”验收；旧“零接线”不可直接沿用 | 对超时、5xx、同参、非幂等写分别做生产链故障注入 | 是（写操作可靠性） |
| 63. 右栏 tasks 轴接真实编排 | **C** | [缺口 P1-01](2026-11-02-chat-export-gap-list.md) | tasks 仍由 reasoning/timeline/tool_calls 聚合，未读 Orchestrator 的 step/run 快照 | 改读真实 run 快照，消息投影只做历史回填，并补顺序契约测试 | 否（展示真实性未达） |
| 64. 错误分类与重复消息深挖 | **A** | [四个根因与前后日志](2026-11-02-data-event-root-causes.md) | 真机历史库已存在的重复行不自动消除；外部 provider 仍可能再失败 | 保留 402/死端点前后对照与 DB 幂等回归，监控真实 request_id | 否 |
| 65. 抖音 vbcoding 与 AI 内容采集 | **B** | 采集报告（历史标识 `b6ab2b6b:docs/research/2026-11-03-douyin-vbcoding.md`） | 有来源整理，无独立事实核查或产品转化效果验收 | 只采纳能回一手来源的机制，不把视频口述当产品事实 | 否 |
| 66. 聊天导出全量读取与缺口对账 | **A** | [13 份解析与二次复核](2026-11-02-chat-export-gap-list.md) · 机读版（历史标识 `b6ab2b6b:docs/audit/2026-11-02-chat-export-gap-list.json`） · 探测证据：`trae-export-2026-11-02/PROBE-EVIDENCE.md`（本机工作记录，未随仓库发布） | 加密库逐字原文仍不可读，32 个 memory-only 只是摘要；17 条仍未修 | 保留“摘要≠原话”，后续只通过产品内合法导出补原文 | 否（对账完成，整改另计） |
| 67. A5 Boot 首启跳过 | **A** | 多次冷/热启动测量：`a5-shell-splash/measurements.json`（本机工作记录，未随仓库发布） · 穿透测量：`a5-boot-overlay/measure.json`（本机工作记录，未随仓库发布） | 测量时存在并发构建负载，绝对毫秒不能外推所有机器 | 保留多次启动与点击穿透证据，发版包再抽一次冷启动 | 否 |
| 68. 安装与自更新端到端验证 | **C** | [安装缺口](2026-11-02-chat-export-gap-list.md) · [自更新未覆盖边界](2026-11-03-update-failure-paths.md) | 缺干净 VM 的安装→启动→检查更新→实际升级→重启；版本回退/安装中途恢复未验 | 用干净 Windows VM 跑完整链并核对安装版哈希、卸载注册与侧车 `/health` | **是** |
| 69. 服务商自定义置顶与连接验证 | **A** | 18 张真实流程图：`custom-providers-2026-11-02/`（本机工作记录，未随仓库发布） · 81 条面板测试与 7 条自定义测试：`2026-11-03-webui-baseline.log`（本机工作记录，未随仓库发布） | 全量前端其他文件当时有 55 红，不把它写成整树通过 | 保留真实 pong、失败/取消/重试与置顶流程，发版前复跑定向测试 | 否 |
| 70. 1024×550 外壳逐像素审计与修复 | **A** | 前后截图组：`shell-audit-2026-11-02/`（本机工作记录，未随仓库发布） · [30 条壳回归](file:///E:/agent-work/formation-dock/shell-regression.log) | 低高度之外的最新页面变化仍需全量；截图不替代所有平台原生壳 | 保留 1024×550 基线并纳入多视口回归，补 Tauri 真窗抽检 | 否 |
| 71. RPC 声明与界面入口对账 | **A** | [二次复核 B/C=0](2026-11-02-chat-export-gap-list.md) · [可复跑审计](../../scripts/audit-wiring.py) · [verify 接线](../../scripts/verify.sh) | B 轴后续曾新增 7 条债，历史“清零”不是永久状态 | 继续棘轮，只许减少；每条新增 RPC 明确该有 UI、只走 RPC 或删除 | 否（需持续守） |
| 72. 日志噪音与连接抖动 | **B** | [噪音回归测试](../../pyengine/tests/test_gateway/test_asyncio_connection_noise_filter.py) · [安装验证中记录](2026-11-02-chat-export-gap-list.md) | 有定向实现/测试，但最终安装态噪音与长时间连接抖动没有独立验收 | 在真实安装包跑长连接，统计重连、ERROR/WARN 频率与用户可见提示 | 否 |
| 73. 开关与配置诚实性 | **C** | [34 项统一台账](2026-11-03-inert-switches.md) | 当时仅 14/34 已接线，10 无消费、10 仅测试；网络双源和 Rust 多处空开关仍在 | 每项选“接生产/删开关/标纯库”之一，并补行为反例，不能只修文案 | 是（配置真实性） |
| 74. 计划自愈与续跑 | **C** | 差距矩阵 §0.1（历史标识 `b6ab2b6b:docs/research/2026-11-02-harness-agent-gap-matrix.md`） | 计划不按会话归属、无自动重规划，checkpoint 不能步骤级续跑；旧 `resume()` 只改状态 | 先补 session 归属与步骤 checkpoint，再做失败→重规划→从断点恢复实测 | 是（长任务可靠性） |
| 75. A4 工作台与响应式挤压 | **B** | 多视口截图：`a4-responsive-2026-11-02/`（本机工作记录，未随仓库发布） | 只有单组截图，没有独立几何断言/重复验收 | 将 1024/1180/1440 的抽屉、并排、遮挡写成自动测量并复跑 | 否 |
| 76. 更新可靠性与故障可读 | **A** | 多组既有日志：`update-reliability-2026-11-02/`（本机工作记录，未随仓库发布） · [后续真实故障探针](2026-11-03-update-failure-paths.md) | 与第 68 条的完整安装升级 E2E 不是一回事，回滚仍未覆盖 | 保留结构化故障码、诊断包与真实探针，另补完整升级链 | 否 |
| 77. 伪完成与静默失败清理 | **C** | [深审 27 条](2026-11-02-deep-audit.md) · [后续仍未修清单](2026-11-02-chat-export-gap-list.md) | 一批假开关/静默 catch 已处理，但仍有多条未修和“测试替产品撒谎”面 | 按生产调用点逐项关闭，禁止用删测试/放宽断言求绿 | **是（真实性总债）** |
| 78. 三个确定性缺陷修复 | **B** | 任务摘要与三项范围：`trae-export-2026-11-02/memory-only/ef303b7ef4ccee2165dae198.md`（本机工作记录，未随仓库发布） · [后续 codeintel 独立静态复核](2026-11-03-supervision-ledger.md) | media panic、codeintel 路径、渠道桩三项有修复自述；缺三项同一独立验收包 | 分别跑动作分派、Windows 索引打开、侧车渠道状态三个生产反例 | 否（未独立验收前不升级 A） |
| 79. 接入 DetectorScope 与 Code2Video | **C** | 适配器与真实状态（历史标识 `b6ab2b6b:docs/external-tools.md`） | Code2Video 有真实 mp4/测试；DetectorScope 因权重不可达只到接口，真实推理未跑通 | 保持 DetectorScope 默认关闭与 `MODEL_UNAVAILABLE`，补合法权重后再验收 | 否（不得宣传两者均可用） |
| 80. 速度与成本可见性 | **B** | [真实 token 同源修复](2026-11-02-data-event-root-causes.md) · [计价边界](../../core/src/agent/cost.rs) | provider token 可见有证据，但未定价不等于 0 美元；无首 token/成本预算门禁 | 显示 token 来源与未知价格，补 P90 首 token 和 billed token 对照 | 否 |
| 81. A3 桌宠遮挡与浮层层级 | **C** | A3 自述：`trae-export-2026-11-02/memory-only/cd87f872b36c796ae05ee9e4.md`（本机工作记录，未随仓库发布） · 后续未解决记录：`trae-export-2026-11-02/memory-only/69182e021837b2f31579645a.md`（本机工作记录，未随仓库发布） | 自述称全过，后续又明确 3D 深红色块未修、全量红；证据互相冲突，不能判 A | 先修 3D  fallback，再实测桌宠×composer×抽屉×移动浮层的层级矩阵 | 否（视觉与交互未收口） |
| 82. A1 中断恢复与收尾 | **C** | 补丁自述与遗留：`trae-export-2026-11-02/u2/03.md`（本机工作记录，未随仓库发布） · [后续缺口](2026-11-02-chat-export-gap-list.md) | typecheck 仍有既有错误，缓存淘汰后的重复订阅未解；切路由持续更新缺独立集成测试 | 用 module-scope 去重消除泄漏，补切路由→事件→状态更新的集成测试 | 否（不可宣称完全收尾） |
| 83. harness 与 agent 差距矩阵 | **B** | 六维矩阵（历史标识 `b6ab2b6b:docs/research/2026-11-02-harness-agent-gap-matrix.md`） | 外部源码与本仓对账详尽，但无第二人复核；论文多只读摘要，部分对象仅 README | 将 P0 差距转真实缺陷单并逐项复验，不把矩阵当修复完成 | 否 |
| 84. 深度缺陷猎取审计 | **A** | [27 条审计](2026-11-02-deep-audit.md) · 机读 findings（历史标识 `b6ab2b6b:docs/audit/audit-findings.json`） | 审计本身未覆盖 TUI/CLI、Tauri 专属面和真实失败后端；不是修复完成 | 保留 59 路由、22 RPC 与交互证据，按 P0/P1 修后重新实测 | 否（审计完成，整改另计） |
| 85. M0 侧栏外壳与布局计算 | **B** | [纯函数布局](../../webui/src/composables/shell/shellLayout.ts) · [回归矩阵](../../webui/src/composables/shell/shellLayout.test.ts) · 两档截图：`shell-m0-2026-11-02/`（本机工作记录，未随仓库发布） | 有实现、测试与截图，但缺独立运行结果和完整主壳交互验收 | 与第 59 条共用一套四向验收，不重复另起布局体系 | 否 |
| 86. 主控收口：台账+全量闸门 | **C** | [七轴台账](../plans/2026-11-02-wiring-debt-ledger.md) · 全量等待记录：`2026-11-03-verify-clean-all-wait.log`（本机工作记录，未随仓库发布） | 台账可复跑是真的，但“全量闸门”没有完成记录，不能合成 A | 先完成第 6 条权威门禁，再称主控收口 | **是** |
| 87. AI 进展清单核实 | **B** | 48 个子 claim 核验（历史标识 `b6ab2b6b:docs/research/2026-11-02-ai-news-verification.md`） | 有一手来源与截图，但部分条目依赖媒体/社区，缺第二研究员复核 | 保留“真/部分/假/未证实”分层，不把未证实项转产品需求 | 否 |
| 88. A1 回合成本与自省命令闭环 | **C** | [计价实现](../../core/src/agent/cost.rs) · [自省直答](../../core/src/orchestration/mod.rs) · 会话摘要：`trae-export-2026-11-02/memory-only/199e076fc56ff617b9caa86e.md`（本机工作记录，未随仓库发布） | 自省短路真实；但 `TurnCost` 与 `print_json_ok_with_meta` 只有定义/测试，成本未接生产 meta 闭环 | 把真实 usage→Pricing→TurnCost→CLI meta 接起来并跑有/无价目表对照 | 否（成本不得宣称闭环） |
| 89. 主智能体可靠性引擎 | **C** | [默认关闭与信任边界](../../core/src/governance/reliability_engine.rs) · [回合结算](../../core/src/orchestration/mod.rs) | 默认灰度关闭；普通回合在无编队证据时只能 `blocked`，尚无真实可靠性与成功率对照 | 先接真实证据与场景策略，再做多轮对照；不能靠事后计数自称可靠 | 否（实验能力） |
| 90. 蒸馏 Trae 宝界面→改桌宠 | **C** | 竞品拆解：`reverse-competitive-analysis.md`（本机工作记录，未随仓库发布） · [后续缺口](2026-11-02-chat-export-gap-list.md) | 有研究与桌宠外观，缺跨项目助理模式、人格/记忆编排；3D 问题亦未收口 | 停止继续换皮，先完成桌宠任务入口、跨项目 scope 与 3D 降级 | 否 |
| 91. M1 编排内核骨架 | **A** | [编队编译器](../../core/src/team/formation.rs) · [真实 compile/run](file:///E:/agent-work/formation-dock/capture-final.log) · [定向测试](file:///E:/agent-work/formation-dock/formation-tests.log) | 骨架证据成立，但 M2/M4/M5 不能借本行宣称完成；全量团队共享态另修 | 保持 compile/run 真数据边界，后续里程碑各自单独验收 | 否 |
| 92. DeepSeek harness 借鉴勘察 | **B** | [版本差分](../research/dsh-rc8-to-011rc1-delta.md) · [融合决策](../decisions/DSH-capability-fusion-2026-11-01.md) | 有一手源码与门禁，但属勘察/决策，不等于全部借鉴已落地 | 只维护“来源→生产调用点→测试”映射，拒绝死层移植 | 否 |
| 93. 推演规范：智能体自动编排 | **C** | 设计规格 L1-L6（历史标识 `b6ab2b6b:docs/planning/2026-11-02-tactical-orchestration-spec.md`） · M1–M5 拆解（历史标识 `b6ab2b6b:docs/planning/2026-11-02-tactical-orchestration-spec.md`） | 规范明示不含实现；M1/M3 有后续证据，M2/M4/M5 未闭环 | 按里程碑独立对账，不把一份规格当整个自动编排完成 | 否（规格后续施工未完） |
| 94. A7 微交互细节 | **B** | 八类状态截图：`a7-webui-microinteractions/`（本机工作记录，未随仓库发布） | 加载、重连、命令面板、tooltip、移动设置有图，但无独立键盘/读屏/重复验收 | 补焦点返回、Esc、reduced-motion、toast 并发与移动语言切换测试 | 否 |
| 95. A6 信息架构与命名 | **B** | 页面截图组：`a6-shots/`（本机工作记录，未随仓库发布） · [导航测试](../../webui/src/router/nav.test.ts) | 有页面与测试，缺独立用户认知/命名一致性验收 | 做全仓同动作同名词扫描与真实用户任务走查，不只换标题 | 否 |
| 96. A2 移动端聊天页与 composer | **B** | 九组几何断言：`a2-chat-2026-11-02/dock-verify.json`（本机工作记录，未随仓库发布） · 截图组：`a2-chat-2026-11-02/`（本机工作记录，未随仓库发布） | 多视口/三态测量齐，但属同一轮产出，无独立复跑和真机触控验收 | 在真机/iOS/Android WebView 复测键盘、安全区、composer 与 dock 遮挡 | 否（独立验收前不升级 A） |
| 97. Marguerite WebUI 监控与体验测试 | **B** | 体验测试摘要：`trae-export-2026-11-02/memory-only/67ba899e0c830076a70eca3e.md`（本机工作记录，未随仓库发布） · [后续独立深审](2026-11-02-deep-audit.md) | 原任务只有记忆摘要可定位，未找到对应完整报告与原始时间线；后续深审不能 retroactively 变成它的独立验收 | 找回原报告/截图/日志；没有则只保留 B，不把“50+ 无错误”当完整通过 | 否（证据包不全） |

## 3. 必须先修的 10 件事

1. **先让提交树自洽：当前 2922 个脏路径 + 13 个未跟踪引用/11 个未跟踪目标。**  fresh checkout 会缺实现；packs 的 `AD` 还可能把“先引入、再撤线”的半成品写进历史。现在不能靠 `git add -A` 或整文件覆盖收尾。
2. **取得一次真正的 `verify.sh --clean --all` 完整日志与退出码。** 当前只有 NOT STARTED 等待记录；所有 A 都不能替代这条仓库级发版铁律。
3. **修 core 全量并发的 7 红，而不是再用隔离 7/7 绿关单。** 共享审批注册表、全局事件总线、tiered 全局记忆/配置与 PoisonError 级联会掩盖真实产品顺序问题。
4. **在干净 Windows VM 跑安装→启动→侧车健康→更新→重启。** 四类更新故障探针很扎实，但不能替代完整安装升级链；安装版哈希与卸载注册也要对账。
5. **统一沙箱/网络策略真源与执行路径。** Rust JSON 与 Python `sessions.db` 双源、provider 默认关闭、Docker/Windows 隔离、精确回滚和 `ping.py` 环境劫持都没收口；先修这些再扩大“安全模式”宣传。
6. **先补 trace 归因与可执行文件身份，再谈 PTC 或 token 优化。** 183 步无法按成员×工具精确归因，`messages_bytes` 缺失；默认 shell 还会继承环境并把 `ping.py` traceback 当有效观测。
7. **修回执卡相对路径 `present=false`。** 文件明明存在却显示 `no longer on disk`，会直接破坏“证据可回读”的产品核心承诺。
8. **统一对外事实基线。** 两份 README 的 4387 与 `docs/agents` 的 4446 不一致；测试基线、pyengine 契约族、doc-links、doc-drift 不能用挑一组好看数字的方式处理。
9. **把审批/编队/可靠性从“有库”推进到可重复生产证据。** 默认灰度、共享全局态与独立复核边界必须先用真实 dispatch 验证；不得把执行器自证、单次隔离绿或事后计数写成 Passed。
10. **停止把未验收资产当完成品。** 飞机演示 9 项失败、甜妹没有 vlog 成片、宝塔服务器 8 项未验、原官网对新外观门禁 407 项失败且已摘除。它们可以分别交付“原型/剧本/本机包/原稿”，不能包装成上线完成。

## 4. 他没想到的

### 4.1 工作树比给定快照又脏了：2915 → 2922

- 2026-11-04 12:32 的[收口快照](2026-11-04-closeout-prep.md)是 2915（605 改、171 暂存新增且存在、3 删、2136 未跟踪）。
- 本次用 `git status --porcelain=v1 -z --untracked-files=all` 重新只读计数：**2922 = 606 + 171 + 3 + 2142**；HEAD 仍为 `526c0a7463fa42ea0f116a48577ef66a3aadf551`。
- packs.rs 仍是 `AD`：索引新增、工作树删除。它不是普通未跟踪文件，也不是可以只提交一半的普通删除；[快照](2026-11-04-closeout-prep.md)记录的索引版本为 466 行。

### 4.2 提交一致性数字也已变化：12/10 → 13/11，并且确实红即停

- 本次实际运行 `python scripts/check-commit-consistency.py`：**exit 1**，`references=4528`、`referenced_untracked=13`、`unique_untracked_targets=11`、`tracked_reference_missing=0`。这纠正了给定 12/10 的旧值。
- 失败包括 `network_recovery`、会话读取三模块、`harness_evo`、`test_serialization`、FormationDock、动态窗口、历史缓存、恢复卡与 messageTarget。
- [verify.sh](../../scripts/verify.sh) 已把 `check_commit_consistency` 放在 fast/core/all 的首项，注释明确“失败立即退出”，所以**防线存在，但当前仓库不能通过它**。

### 4.3 “隔离全绿”与“全量 7 红”同时成立，根因不是一句 flake

- [全量日志](file:///E:/agent-work/network-resume/full-lib-after-retry.log)：**5402 passed / 7 failed / 33 ignored**，exit 101；失败含 team review、3 条审批、2 条 chain 与 compaction，且出现多处 `PoisonError`。
- 同目录 `isolated-team-review.log`、`isolated-m2-approval.log`、`isolated-m2-denied.log`、`isolated-approval-survives.log`、`isolated-c1-search.log`、`isolated-c9-safety.log`、`isolated-compaction.log` 均为 **1 passed**，即 **7/7 隔离绿**。
- 这符合共享 `global_registry()` / `OnceLock` 事件总线 / tiered 全局记忆与配置覆盖，在 panic 后毒化锁并级联的形状。正确动作是修共享状态与测试隔离，不是把七条改名“环境噪声”。

### 4.4 当前没有可核验的 `--clean --all` 完整终点

- 等待记录：`2026-11-03-verify-clean-all-wait.log`（本机工作记录，未随仓库发布） 明确写着 `STATUS: NOT STARTED`，没有 full-gate log 或 exit code。
- 2026-11-01 的日志：`verify-all-2026-11-01-final.log`（本机工作记录，未随仓库发布）是 `--all`，不是 `--clean --all`，不能拿来替代本次权威证据。
- 因此“之前某层绿过”“定向绿过”“隔离绿过”都不能推出当前仓库已完成权威收口。

### 4.5 183 步的 gross token 很吸睛，但现在不能精确归因，也不等于 gross 账单

- [账本](2026-11-04-token-accounting-ptc.md)记录完整 183 次 provider 调用、11,097,285 tokens；同时明确 `run_id=NULL`，成员/工具字段不全。
- 当前 trace 还缺 `member_id/call_id/messages_bytes`，成员关联是启发式；500 字 `argsPreview` 不能证明“同参重复写”。cache_read 占 prompt 很高，所以 gross token 不等于无缓存计费额。
- [red-trace-fields.log](file:///E:/agent-work/token-dedupe-trace/red-trace-fields.log) 还出现 `TraceAttribution`、`tool_trace_fields`、`usage_with_trace`、`serialized_messages_bytes` 缺失的编译错误。PTC 现在既没有安全 broker，也没有可信归因基础。

### 4.6 禁网第一期不是“13 个出口全覆盖”，当前文档是 20 个入口、12 个生产文件，仍有明显旁路

- [egress 审计](2026-11-04-egress-phase1.md)写的是 **20 个入口**；[影响面](2026-11-04-network-block-phase1-impact.md)写的是 5 个顶层模块、**12 个生产文件**。给定的“13 个出口”不宜继续沿用。
- 五类真实 HTTP 对照为红→绿，这是有效证据；但浏览器/CDP、MCP、Python 侧车与 `sessions.db` 双源、遥测、更新检查、`allowDomains/denyDomains` 都未覆盖。
- 六语种已经改成“部分网络访问拦截（Rust 第一期）”，这是正确的诚实降级，不应再改回“阻断所有网络访问”。

### 4.7 宝塔包的“本机 6/6”与服务器 8 项未验是两种事实

- [DEPLOY.md](../../deploy/baota/DEPLOY.md) 明确本机没有宝塔、Linux、域名或 SSL；只验证 Windows 临时目录的解压、离线安装、启动、API、下载、反例与停止。
- 第 10 节 8 个复选框全部仍未完成：服务器 smoke、后台 session、活动 CRUD、审核上架、下载哈希、SMTP 失败、支付失败、停止/PID。
- 所以可交付“离线部署候选包”，不可交付“宝塔生产部署已验收”。

### 4.8 甜妹 6 图齐全，但 vlog 证据链仍是空的

- manifest（历史标识 `b6ab2b6b:docs/creative/sweetheart-workbench/shots/manifest.json`） 的 `unacquired=[]` 只表示 6 个**界面截图目标**已取得，不表示视频完成。
- 同一文件 `known_limits` 明确：未拍三周 vlog 的真实剪辑任务、成片与同回合回执；未拍真人、未剪视频、未发布。
- 01/02 的 `synthetic=false` 但 `mock_llm_driver=true`：工具与文件是真实生产路径，工具选择由临时 mock LLM 驱动，不能冒充真实云端回答或三周 vlog。

### 4.9 回执卡的“文件不存在”是 core 误报，不是用户文件真丢了

- [审计](2026-11-03-receipt-card-zero.md) 的修后截图已经有 `.receipt=1` 和 44 条定向测试，但相对路径产物仍被 `task.receipt` 标为 `present:false`，UI 显示 `no longer on disk`。
- 独立 Read 已证明文件存在。缺的是 core 按会话工作区根解析相对路径，而不是再改一次卡片样式。

### 4.10 `ping.py` 事故是执行层结构问题，改名 Bash 不能治根

- [exec.rs](../../core/src/security/exec.rs) 默认 `env_allowlist=None`，即继承父进程环境；Windows PATH 逻辑只补缺项，不覆盖既有值。
- 文件中找不到解析后 `resolved_executable` 的身份核验；因此 `C:\Python314\Scripts\ping.py` 能抢在系统 `PING.EXE` 前。
- [沙箱复测](2026-11-03-sandbox-snapshot-gap.md) 记录该 traceback 以 exit 1 返回，导致预期超时的测试反而提前结束；[token 账本](2026-11-04-token-accounting-ptc.md)进一步指出错误 traceback 能作为普通工具观测进入模型历史。

### 4.11 文档数字冲突已经被登记，但没有被实测裁决

- [README.md](../../README.md) 与 [README.zh-Hans.md](../../README.zh-Hans.md) 的 pyengine 契约族均为 **4387 passed / 390 skipped**。
- [docs/agents/02-build-and-test.md](../agents/02-build-and-test.md) 写 **4446 passed / 390 skipped**，并明确说本次未重跑、无法判断谁是最新值。
- 正确做法不是随手统一成较大或较小数字，而是在同一次 `--pyengine` 运行后同时更新三处并保留 exit/log。

### 4.12 旧审计也会过期：必须按“当前代码 + 新鲜运行”而不是按报告朝代判

- 旧监理曾判断沙箱没有 snapshot/restore RPC；较新的[缺口矩阵](2026-11-03-sandbox-snapshot-gap.md)已核到 create/restore 的 async/Rust/dispatch 三处登记及 handler 往返测试，但仍不能精确整目录回滚，整簇也仍 1 红。
- 旧监理曾判断宪章不进 prompt；当前[装配点](../../core/src/orchestration/mod.rs) 已在 dispatch 前加载并设置 mode section。可是这只有当前源码事实，没有新二进制行为验收。
- 所以本台账不会把任何一份旧“已推翻”直接换成“已完成”：每一项都分别记录当前证据与仍缺的运行证据。

## 5. 不要再做的事

1. **在 2922 个脏路径、13/11 提交一致性红态没收敛前，停止叠新功能与新平行写线。** 先按 hunk/主题收口，禁止 `git add -A`、整文件覆盖、stash/reset 解决混乱。
2. **没有真实 billed-token/缓存口径前，不追 gross token 降幅，不宣传“省了多少美元”。** 先区分 prompt、cache_read、completion 与真实价格。
3. **没有 `run_id/member_id/call_id/messages_bytes` 前，不实现 PTC，也不复制别人的倍率。** 更不能让任意脚本绕过 ToolCycle 的审批与 scoped workspace。
4. **不再用“隔离通过”关闭全量共享态缺陷。** 隔离绿用于定位，权威全量用于关单；两者不能互换。
5. **不通过更新基线、删测试、放宽断言、把 `[SKIP]` 算通过来求绿。** 当前红态必须转成具名整改项。
6. **不再用单次截图、合成数据或 mock LLM 驱动冒充独立真机验收。** 必须写明 `synthetic`、mock 边界、重复次数与原始日志。
7. **没有真实 Linux/宝塔/干净 VM，不继续完善“生产已部署/安装已验证”的叙述。** 先补环境，再补证据。
8. **在网络双源与旁路未解决前，不扩大“完全断网/安全模式”宣传，也不只改 UI 文案求结束。**
9. **不为满足已摘除的外观门禁再次重做官网原稿。** 只保留移动行为、离线、可退出、后台暂停等可证伪红线。
10. **不继续泛化扫描、换皮、写新蓝图。** 已有 B/C 任务需要独立验收或完成缺口；新增一份研究文档不会让它们升级。
11. **不在 C 盘/根目录继续产生散日志、临时截图与 `.qa-tmp` 后再做“清仓”。** 先固定证据目录、忽略规则和根目录散文件门禁。
12. **不把旧审计当永久事实，也不把新源码当新验证。** 每条结论都必须同时带时点、当前代码证据与可复跑结果。

---

**结论：当前最准确的状态不是“97 项大都完成”，而是“21 项有可复跑证据、29 项缺独立验收、45 项明确半截、2 项被后续决策改向”。发版总线仍被提交树、权威全量门禁与真实安装升级验收共同阻断。**
