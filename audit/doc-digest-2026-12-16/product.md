# 文档消化报告 · 产品/需求/知识与 MCP 会话组（2026-12-16）

- 范围：`D:\temp\docs-2026-12-16` 中分配给本组的 6 份文档；目录中每份均只有一份，无同名多哈希版本。
- 方法：Python 抽取标题/用户轮次/日期/结论与边界段后重点阅读；未逐行硬读 28 MB 归档的对话正文。只读，未运行 cargo/npm/pytest/verify，未改源码/测试/配置/README，未做 git 写操作。
- 说明：本文中的 `Lx` 指对应原文档的行号；「未核实」表示原文未给出可核查证据或本次只做了只读存在性检查。

---

## 1) 逐文档摘要

### 1.1 融合LumiMax与marguerite打造企业级AI工作台.md

- **身份/格式**：Trae CN 长期对话导出（`**User**` / `**Assistant**` 交替，含大量 agent 自述与工具轨迹，不是成稿报告）；1,212,250 B / 6,976 行；日期集中在 **2026-12-04 至 2026-12-07**（日期计数见全文）。
- **主题**：把 LumiMax + Karpathy「LLM Wiki」的「编译式知识层」思路融入 Marguerite 的记忆/知识库/桌面端/官网；中途还穿插了手机端、多 agent 并行收尾与对 MiniMax Code 的逆向分析。

**核心要点**
1. 初始研究（L7 用户词，L159 报告）结论是**不要另起一套知识库**：仓库已有 `core/src/kb/` 的 `knowledge_card.rs`（证据引用/supersede/七类 lint）、`graph.rs`、`hybrid.rs`（BM25+向量+RRF）、`wiki.rs`；缺的是把它们接成产品闭环（L159–L178）。
2. 锁定五个缺口（L173–L176）：证据锚点只到 `doc_id+chunk`；知识卡未接网关（缺 `kb.cards.*` 与持久化编译）；时间/矛盾未闭环；`core/src/mcp/server.rs` 自标「仅供测试、无生产入口」；没有页码/段落/音视频时间戳锚点。
3. 路线图 **K1 证据锚点 → K2 编译式知识卡 → K3 可溯源问答与时间线 → K4 生产 MCP → K5 APP/桌面/官网联动**（L180）。开源选型：Docling(MIT)、QMD(MIT)、LightRAG(MIT)、Graphiti(Apache-2.0)、MinerU（自定义许可+附加条款，需逐条审）；**LumiMax「八项 benchmark 最高」来自厂商自测/媒体转述，未找到独立复现，不得直接做官网宣传**（L182–L192、L204–L210）。
4. 用户批准实施 K1/K2（L204–L206），并允许云端模型整理，但要求**每次摄入显式选择处理策略、默认不上传私有资料、界面弹窗确认**；benchmark 只信自家可复现评测与原始结果（L208–L210）。
5. K1/K2 落地证据（L230–L461）：证据锚点区分 page/paragraph/block/time 与 `legacy_chunk`（旧索引不伪造页码）；`kb.evidence.get` 可回读并校验哈希；卡片 supersede/lint/幂等编译、云端同意门、源文档变化拦截 `KB_CARD_SOURCE_CHANGED`、删源清理派生卡；`kb::` 测试 **101 passed / 0 failed**（L441）；`clippy -p marguerite-core --lib -D warnings` 通过（L453）。
6. 自建评测：用**明确标注的合成夹具**做证据召回/引用回读/跨文档隔离/无证据拒答，缺结果返回 `NOT_RUN` 不编分；新增 `src/bin/kb_evidence_eval.rs`；公开数据集 MultiHop-RAG/FRAMES 接入未做（L445–L449）。
7. 官网新增 `website/kb-wiki.html/.css/.js`，只在 nav.js 产品组加入口，明确标「合成夹具、非公开 benchmark、结构化-only、云端同意」，未接真实网关做 RPC E2E（L2551–L2558）。
8. 用户后段要求把 MiniMax Code 的教训落到桌面端/后台模型接入/超脑（L6344–L6501）：裁剪必须对齐工具边界（`middle_truncate.rs` 头尾保留是优点，`compaction.rs` 的 CollapseTurns 一旦接 LLM 摘要会重现孤立 tool_result 2013）；provider 需显式 `ownership: Managed|User`，Managed 只读且显式报错而非静默回滚；baseURL 归一化单源；鉴权头按协议分派；错误分三层（传输/协议/配额），协议层**禁止自动重试**；`harness/meta.rs` 的 `SignalKind` 增 `ProviderProtocol`。优先级 P0：压缩后 tool pair 完整性门禁 + ownership + 错误码三层分类（L6401–L6417）。
9. 末尾用户要求「创建 GitHub 应用」（L6501 起），助手只做到代码/部署现状只读勘察（L6578–L6958），随后被上游额度/连接错误打断（L6959–L6975），**该需求未见交付**。

**问题/待办**
- K3/K4/K5 未做；MCP server 生产入口未做（本文件时点）；公开数据集/真实 benchmark 未做，官网不得使用未复现分数。
- 全量门禁未在此文件内拿到最终全绿；并发会话造成 e2e 52 pass/36 fail/25 skip 一次、webui 375 suites 负载假红等，均注明不构成完成声明（L4904、L4962）。
- 过程暴露「设计密度 ≠ 交付密度」：`GuardStore` 缺 SELECT、`NativeDispatcher` 缺适配器、`harness_evo` 用确定性假 provider、`CodingWorkspace` Run/Test disabled、超脑缺跨用户一跳（L6429–L6438、L6495–L6501）。

**需核实的数字**
- `kb::` 101 tests 是当时局部模块结果，非全仓；MCP server 状态以当前 `core/src/mcp/server.rs` 为准（本组未读源码，未核实）。
- MiniMax Code 382 MB 包、2013 错误等为对话内观察，未在仓库内留原始日志（未核实独立复现）。

---

### 1.2 股票预测模型优化与MCP平台开发.md

- **身份/格式**：Trae CN 侧会话导出（`Relevant Code Snippets` 为检索注入，部分路径经核对是幻觉并被丢弃，L66–L74）；1,585,994 B / 10,404 行；日期 **2026-12-04 至 2026-12-07**。
- **主题**：找本地旧股票项目 → 做成官网 MCP + 宣传/接入申请页（登录→申请→邮箱验证→发 Key）；建官方 MCP 补 APP/桌面短板；动态人格/情商/智商/审美（恋爱军师案例）。

**核心要点**
1. 本地检索结果（L847）：找到 `C:\Users\Administrator\WorkBuddy\2026-11-26-22-17-41\stock-agent`（多因子评分 + 新闻情绪 + walk-forward 回测），**没有找到训练型股价预测模型**；只借鉴其「代码归一 + t 信号 / t+1 开盘」思路（L1644），不复制目录和依赖。`love-strategist` 实为豆包技能包而非独立应用（L74）。
2. 三项用户裁决（L104）：继续全盘深扫旧项目；第一版**只做模拟盘、不接真实券商/不接真实交易**；人格先做「情感军师 + 职业人格」。规格目录 `official-mcp-persona-2026-12-04`（L131）。
3. 股票/模拟盘后端（`server/app/stock_research`）：Decimal 金额、固定合成快照、回测、5 张模拟盘表（买单冻结资金、卖单冻结持仓、部分成交释放、撤单、成本/已实现盈亏、重置、权限/并发幂等）；**19 passed**（L2704、L2746）。真实行情接入腾讯公开接口只读验收：120 根前复权日线（最新 2026-12-04）、25 根验收样本收 1513.000、466 根 bar 回测 27 笔交易（L2928–L2932）；标注「公开行情/延迟/再分发许可待核」，未确认授权。
4. 官方 MCP 后端（`server/app/official_mcp`）：`POST /api/mcp/v1`、`healthz`、applications、keys、claims、admin 审核/批准/拒绝/暂停；默认只读 scope `market.read`/`account.read`，`backtest.run`/`paper.trade` 需审核授予；申请提权字段 `auto_approve`/`scopes`/`rpm` 被忽略，管理员复用 MFA/CSRF，邮件失败不回滚 outbox，Key 只存哈希、一次性领取、不回显；**23 passed**（L2782–L2823）。RPM 仅进程内限流，多进程全局未验证（L2823）。
5. 主应用接线/生产验收：多租户开关下挂载 MCP 路由；申请→管理员批准→邮件→默认权限拒绝（HTTP 403、业务码在 `error.data`）→授权→真实行情/回测/模拟盘→吊销全链路通过（L2896、L4437–L4485、L4692–L4732）；nginx 增加 `/api/mcp/` 放通；申请页/领取页 CSRF 阻断（公开 session 不返回 csrf_token）修复并做真浏览器验收（L7676–L7733）；账户页 `/api/v1/mcp` 前缀错误改为 `/api/mcp`（L4690）。
6. 官网（`website/mcp.html`、`mcp-apply.html`、JS）与账户中心：申请状态/邮件/Key 一次性展示；曾发现账户中心没有 rotate/revoke 调用（L7650–L7654），需核实后续是否补齐。页面不写死价格、不硬编码域名；端点/文档/申请/管理 URL 由 `BuildConfig.SITE_BASE_URL` 派生（L3450、L3642–L3646）。
7. WebUI 官方 MCP 预设/诊断：`McpView.vue` 加官方预设、Key 输入、诊断（`mcp.servers.probe`，先落配置再 `initialize`+`tools/list`）、6 语言 ×23 键、5 个新测试（15 passed）；真实链路是 webui → 本机 Rust 网关 → `McpClient` HTTP+Bearer → `/api/mcp/v1`，因 `server/app` 无 CORS 不能浏览器直连（L9827–L9847）。
8. 关键阻断与后续修复：Rust `McpClient` 原本不发 `Authorization`、`McpServerConfig` 无 Bearer 契约（L4772、L7688），后补 Bearer 并加 8 用例，**38 passed**、core lib **7100 passed / 0 failed**、clippy 绿（L9849、L10213）；协议版本 2024-11-05 服务端支持（L9851–L9857），「版本偏差」是误报。desktop Tauri 仅壳，官方 MCP 走 WebUI；修复 `licensing.rs` 离线降级保留 membership（L7680），但 Rust 测试因并行编译错误未取得结果（L7694–L7699）；Android 新增 `Marguerite Official` 预设（`McpPresets.kt`/`OfficialMcp.kt`）与 MCP 页面接线，单元测试 210/0/0/0（L9583），`status=needs_key`。
9. 人格系统：不把 IQ 数值化，拆为温暖/共情、推理严谨/知识、审美、主动性/外向等维度 + 6 类角色（情感军师/工程/研究金融/设计/运营/综合），安全边界（不 PUA、不读心、不代发、礼物/约会不编造价格）；恋爱军师 12 场景路由与安全测试通过（L2966）；Rust persona 71 项、WebUI 13 项通过（L9871）。**TR-11.2/12.2 的真实模型盲评返回 402 Payment Required，未伪造分数；TR-13.2 截图/键盘证据未完成**（L7632、L7666、L10273）。

**问题/待办**
- 最终全量 `verify.sh --clean --all` 在本文件结束时仍未全绿（并发会话、硬编码 CSS 15 新命中、MSVC/GNU link、其他会话 mysql 方言等；L10343–L10385）；不得据此声称全仓完成。
- 人格盲评、截图/键盘证据、账户中心吊销/轮换 UI 是三个明确未闭合点；模拟盘仅合成/公开行情测试，未做真实券商。
- 数据许可：腾讯行情「可下载」不等于「可再分发」，对外宣传与数据源条款待核实。
- 规格里出现多条本机路径/旧检索幻觉路径，入档前需去个人化。

**需核实的数字**
- 120 根 / 25 根 / 466 根三组行情数量为不同阶段验收口径，需以当前测试记录核对；「腾讯源当前是否可用」未核实。
- 当前生产部署版本与 MCP 端点是否仍与此文一致：未核实（文档称已上线并通过公网验收）。

---

### 1.3 Marguerite-DeepSeekHarness-全量归档.md

- **身份/格式**：2026-12-05 19:54 生成的**历史归档**（不是分析报告）：合并 DSH 两套会话库、DSH 附件库与 Trae CN 本地痕迹；28,269,909 B / 129,091 行；内嵌 54 张原图 Base64（约 28 MB 的主因之一）。分支 `muse-bridge`，237 commits（L13–L20、L39）。
- **结构**：总览 → 项目档案（顶层目录、最近 30 次提交、README 全文）→ 78 条 DSH 会话索引与全文 → 上传文档/图片（Code Wiki 8085.2 KB 全文内联）→ Trae CN 100 条用户提问 + 504 条命令记录 + 4 张图片 → 附录口径（L36、L1839–L1924、L64496、L126922、L129075）。

**核心要点**
1. 归档规模：78 条 DSH 会话（非空 69）、4 份上传文档、54 张图片；Trae CN 本工作区 100 条提问、8 条跨项目提及、504 条命令执行记录（L13–L20）。**Trae 助手回复正文无法恢复**（`database.db` 加密，13.1 GB），侧边对话正文亦不可读（L126926–L126933）。
2. 卷首勘误（audit3，2026-12-05，L3–L7）明确推翻文中旧口径：server 真实规模 **165 个 py / 414 条路由**（不是 1970/432，那是把 .venv 计入）；未跟踪文件 **1425**（不是 717）；能力账本 `core/src/domain/capabilities.rs` 中 Narrative=4、Partial=14；证据在 `.workbuddy/audit3/00-SOAK-BOUNDARY-REPORT.md` 与 `.workbuddy/audit2/00-ULTIMATE-REPORT.md`。
3. 归档内 2026-12-05 全量只读审计（L49736–L49770）：机器覆盖 14,848/14,848 git 可见文件，人工深/中读 1,174（7.9%）；分级 **P0=2、P1=60、P2=119、P3=70**。两个 P0：① `core/src/tools/builtin/helpers.rs` 的 `walk_files` 跟随符号链接且无深度/数量上限（可栈溢出 abort，网关/CLI 同退）；② TUI 进程持久化写闸门恒 `UNVERIFIED`（`tui/src/main.rs` 未跑升级预检），约 33 个生产 JSON 落点失败且多被 `let _` 吞掉，重启后记忆/配置回旧值。另一条「terminal_input 绕过 L1/L2/L3」经复核为误报（L49754）。
4. P1 摘要（L49758–L49765）：门禁盲区（core 集成测试 102 个 test 函数 70 个从不执行、pyengine 只跑 554/1348、CI 只对 master/main 触发）；当前树无全绿证据；回合看门狗 90s 但工具超时表允许 blender=900s/media=600s；共享 2 线程 runtime、ACP :18181 无鉴权；离线 wheel 13 条版本不匹配、MySQL DROP+重建、MySQL 备份脚本失败、`sessions.db` 无索引/retention、`usage_events` 零索引、`audit.db` 永久不可裁剪；桌面/前端多处死代码/无 ACL；`skills/codebuddy` 3453 文件仅 6 个 LICENSE。被埋没能力：`harness_evo` 1442 行从未编译、`genui` 1357 行只被 cfg(test) 引用、5 个 core 模块 3855 行零引用、team/group 1670 行 + cache/reconcile 861 行零调用等（L49767–L49769）。
5. **重大安全事故（L50999–L51004）**：DeepSeek API Key 已进入 GitHub 远端 git 历史（commit `9362b1f7`、`95f1d3f8`，`origin/master` 与 `origin/muse-bridge` 均含）；本机 `.env` 仍是同一把 Key。另有未跟踪 `artifacts/*.mjs` 明文管理员口令（8 处 confirmed）、测试私钥 PEM 等取证文件。原文要求：立即轮换/吊销 Key、如仓库可能公开则 `git filter-repo`/BFG 重写、更新 `.env` 与启动脚本。
6. 上传件核对（L51021–L51023）：**「生成项目Code Wiki文档.md」当时不是 wiki，而是 58,465 行会话转录**（8.2 MB）；真正 `code-wiki/` 为 9 文件/144,717 B（未跟踪）；抽样 40 条：28/28 符号存在、20/28 行号精确、8 组漂移、3 处硬数字错误（mode 14→8、governance 21→20、`verify.sh --all` 61→63），结论「重生成后再入库」。`security-report` 3501 条（13 critical+21 high+3381 medium+86 low），**P0/P1 全在 gitignored/生成物/文档、发布源码 0 条**，confirmed 11 / false-positive 23，但漏报了上述 Key。DSH 0.2.2 文档 13/13 插件、6/6 技能、20 节契约基本属实，但 `sync-dsh-preset.js --check` 实际 exit 1，且下次正式运行会静默删除 `agent-default-model`（`cordis.patch.yml:433-438`）。
7. 归档中真实评测/成本读数（L69285–L69458，harnessmm real-tasks）：v1 完成率 10/13=76.92%、工具调用准确率 20/30=66.67%、执行成功率 22/27=81.48%、21 次模型调用 prompt 291,049 / completion 3,799；completion 仅 1.29%，prompt 98.71%，平均每次重传 13,859 prompt token。v2（修夹具+改工具调用语义匹配口径）后完成率 11/13=84.62%（eligible 91.67%）、工具调用准确率 93.33%、执行成功率 85.71%、token 292,753，仍 1 条 `VUE-TYPE-005` 超时。根因：prompt 底座 13,425 token 中 **21 个初始暴露工具 schema 占 10,750（80%）**，实际只调 4 个工具；按任务域收窄到 4–6 个工具预计省 55–60%。
8. 旧 README（内嵌全文）仍是 2026-11-06 口径（core 5594 passing / 7 failed、50 项门禁未验证）；此归档只作「11-29 前历史证据」，不可当现状（L249–L250、L280 起）。

**问题/待办**
- 归档含明文凭据/口令与大量 Base64 图片，属于**敏感资料**，不应扩大传播；Key 轮换、历史重写、`.env` 替换仍未在文档内证明完成。
- audit2/audit3 的 P0/P1 修复状态在后续文档中没有统一销项表；需回溯当前树确认。

**需核实的数字**
- 165 py / 414 路由、1425 未跟踪、Narrative 4 / Partial 14 为 12-05 口径，当前可能变化（本次未统计）。
- P0/P1 修复是否完成、Key 是否已轮换、远端历史是否已清洗：均未核实。

---

### 1.4 会话全量导出-Marguerite-2026-12-12.md

- **身份/格式**：豆包（Doubao）会话全量导出（会话 38455632126519554，PC Windows + Linux 云主机交替），1,187,616 B / 20,443 行；导出时间 **2026-12-12 14:51:12（UTC+8）**；1108 条记录（用户 11、助手 511、工具结果 586、586 次工具调用，583 个调用一一匹配）；长工具结果按 3000 字符截断，图片以链接内嵌（L1–L30、L20438–L20443）。
- **主题**：Logo 方案、品牌/官网/桌面端/APP 全量审计与重构、BCA 页面、营销视频、竞品桌面端调研、会话导出。

**核心要点**
1. Logo：助手否决用户原始方案中的彩虹渐变/马卡龙与「沿花瓣环形排字」，只保留**俯视彩蛋**：六瓣收束成一个光圈/六边形引擎核，表达「6 个 agent 收束到 1 个网关」；沿用现有量子标 `COLLAPSE_T = 5.28`，合拢后停 0.3 秒；理由涉及纯色/六色板、橙色占比 ≤4%、禁渐变、16px favicon、字标 Space Grotesk 500 +0.04em、C6 对称无法隐藏 M/{}/∞（L1–L67）。第 2 轮用 Seedream 5.5 生成正/俯视两张：第一张形可用，第二张只是概念稿，需转 2D 路径+逐帧相位；配色仅冷色光谱，未按用户做七彩（L68–L123）。
2. 用户第 3–8 轮要求全量读取上传文档 + 核对服务器/GitHub 分支，找出未完成/未设计好/硬编码/假完成，并指定 BCA「一个项目一个列表，一个列表一个独立页面」，按商业 PDF 封面与内容做（`D:\Downloads\business-plan.pdf`）；同时反复指出此前智能体「谎称完成」、要求先读懂意图再动手（L124–L129、L3657–L3659、L5201–L5203、L6018–L6020）。助手承认在登录/工具问题上卡得太死并反思（L5205–L5207）。
3. BCA 落地（L5116–L5198、L15312–L15325）：按商业计划书暖棕/米色版式创建 `website/bca.html`、`website/bca/mallow-hotline.html`、`mallow-states.html`、`superbrain-extension.html`，同步 `sitemap.xml`；后核对六件（含缺口登记稿与 sitemap）PC/VM 逐字节一致（bca.html 27,016 B；三详情页 13,167/17,338/13,751 B）。合规修复：canonical 改裸文件名、states 补本地 poster（3 张 JPEG 有效、48 段 mp4 在位）、Hotline 移除第三方 YouTube iframe。
4. 门禁实况（L15327–L15335）：静态官网子集 links exit 0（29 文件/715 内链/0 断链）、pricing-config 13 用例全过、authority 多数项 PASS；**红灯未修**：prices exit1（11 处全在 bca.html，为 Twilio/Kaggle/Imagine Cup 等竞赛奖金/推广码，门禁无「商品价 vs 编辑事实」区分，白名单待拍板）；authority（index.html:291 用量区缺更新时间）；claims（field-notes.html rust/fe 行数漂移）；publish-surface（6 处未跟踪）；hardcoded hits=1589/baseline=1554/new=35。全量 `verify.sh --clean --all` / `--release` **未跑绿**（L15345）。
5. 未闭环项（L15337–L15349）：桌面执行闭环五大断点（选模矩阵、错误分类自动恢复、超时规模感知、混合检索自动召回、经验库证据权重——因本机离线构建/测试环境不可用未改）；App 的 FinanceGuard 外发阻断语义需按「外发 Intent+资金命中」双条件收敛并补测试，提醒仍仅本机，APK 真机未验；超脑指挥台/扩展/账户中心仅本地只读路由，动态数据源未接通、生产未登录复核；服务端/线上页面未取得登录态；待 Noah 拍板：模型渠道与 Key、微信支付商户值与 SMTP 双表、relay/预算/合规、签名证书与私钥轮换、开源范围与素材授权、PayPal/Twilio 账号与 $25 推广码、Logo 是否转矢量母版、iOS 源码位置、价格门禁是否给竞赛金额加窄白名单。
6. 营销视频（L15353–L15970）：用户要 Apple 卡点 + Claude 半圆风、45–60s、16:9、抖音+官网、中英混排；产物为 `营销思维框架.md`、`故事脚本-Marguerite.md`、`视频生成提示词-01/02.md`、`素材注册表.json`（11 镜分镜，两段 24s 提示词共 48s，素材注册表为空 `[]`，无真实 Logo/中文名/slogan/界面录屏，仅抽象几何占位）；截至第 10 轮**仍停在生成确认前，额度校验未通过，没有任何视频片段**（L15971、L20062）。
7. 竞品视觉调研（L15971–L20062）：拿到 10 个界面证据（WorkBuddy v5.12.3 专家/SkillHub 22 技能/MCP·CLI 三层市场；AutoClaw；ZCode；Qoder CN 含 35 子智能体、定时自动化；Qoder；Cursor；Today；Claude Projects/Plugins/Connectors/Skills·Hook；豆包；Codex v0.175.0 七个 MCP+三档插件市场）。受困：Antigravity 登录墙、MiniMax Code 无可见窗、Marvis 主窗遮挡、千问/LibTV Main 桌面隔离、Trae CN 管理员 UIPI 隔离、豆包未登录。关键判断：样本「单端偏科」，**没有看到编程+办公+音频生成剪辑+生活助手 APP 四合一的单产品**；音频生成与剪辑是显性空档；成熟范式：连接器+技能双层市场、定时自动化、子智能体拆分、diff/工具调用留痕、本地记忆、worktree、免费+订阅分层；待补测：登录墙应用真实主界面、技能/连接器实装效果、生成改码质量、模型/配额。
8. 会话导出本身：第 11 轮用户要求导出全部对话为 md，助手统计 1090 行/2.68 MB 轨迹、字段结构、匹配 583 个调用，写 `export_md.py` 生成（L20064–L20436）。

**问题/待办**
- 视频未产出；BCA prices 白名单未拍板；多条门禁红未修；桌面五大断点/App/超脑/账户中心均未闭环；生产登录态未取得。
- 多处工具结果截断，且导出是「豆包侧自行生成」，存在 AI 摘要口径；需以原轨迹 `trajectory.jsonl` 为准（未在本次上传中）。

**需核实的数字**
- bca 页面六件指纹/字节数为 PC+VM 对账结果，当前仓库只做存在性检查；视频「56 秒」目标 vs 两段 24s=48s 提示词的口径差需核实。
- 竞品版本与界面观察是 2026-12-11/12 当时状态；现状未核实。

---

### 1.5 生成项目Code Wiki文档.md

- **身份/格式**：Trae CN 超长会话导出（含大量自省、工具调用、并行 agent 记录、spec 审查），**标题具有误导性**：最初任务是「分析仓库生成结构化 Code Wiki」，但后续持续到 2026-12-15/16 的桌面/APP/官网改造、chat-v2、BCA、门禁收口与 MIND 思维体系；11,208,740 B / 121,146 行，日期计数集中在 2026-12-09~12-15（最早 12-04）。
- **与归档内快照的关系**：归档（12-05）内嵌的《生成项目Code Wiki文档.md》仅 8,085.2 KB / 58,465 行，本文件是同一会话的后续长版本（11.2 MB / 121,146 行）。

**核心要点**
1. 原始 Code Wiki 交付与审计：`code-wiki/` 9 文件/147,112 B、生成日期 2026-12-04、HEAD `55c28b78`、引擎 0.2.25；README 明说未跑 verify/cargo/npm/pytest；关键口径：`--all`=68（已过期）、tracked 13,460 文件、`core/src` 758 rs、`webui` 56 视图/17 主题、`SUPPORTED_METHODS`=607、网关 18790、`gui/src-tauri/src/lib.rs` 8030 行（L42297–L42370）。
2. 对 `.qoder/repowiki` 的审计：真实路径 `D:\Downloads\Marguerite\.qoder\repowiki`（602 文件/2,252,883 B；`knowledge/zh` 552 文件/488,302 B，`zh/content` 49 篇约 1.62 MB）；全部由 LLM 生成（每卡带 prompt 字段）、无执行验证，描述大量**未跟踪** `platform/`、`extension/` 快照，并自曝臆测路径（`部署与发布流水线.md:427`）与失效 updater 表述（L42313–L42424、L42573–L42580）。
3. 资料间矛盾（L42550–L42569）：三套扩展版本号冲突（`extension/package.json` 0.1.0、融合包 superbrain manifest 0.2.2、`extensions/superbrain` 0.2.3；repowiki 描述 WXT 源码架构而分发物是手写 Muse 版）；code-wiki 顶层表遗漏 `platform/`、`extension/`、`extensions/`、`design/`；内部数字自相矛盾/过期（`--all`=68 vs 当前 AGENTS 73；webui 7354 pass vs repowiki「10 个失败」；记忆 9 层 vs 8 层；守卫 14 vs 16；行号快照已漂移；同一 commit 被标两个生成日期）；融合包含 0.1.0 WXT 残留死资源；archive 目录里 manifest.bak 仍是 0.1.0。
4. spec/任务账本审计（L43845–L44026）：`rebuild-desktop-and-app/checklist.md` 已勾 30 项（验收总则 3/4、用户版 9/10、管理员版 7/12、共同质量 6/6、分发与门禁 4/4）；`elevate-app-flagship/checklist.md` 仅 7 `[x]`/60 `[ ]`（都在 S0，S1–S4 及完成声明全未勾）；`polish-superbrain-extensions` 7 项未勾中 6 项**代码已实现但漏勾**（漏报而非虚报）。重大矛盾：`rebuild` Task 0.2 标 completed（12-12 18:05 PASS=72 exit0），但同文件 §6 记 12-13 12:02 的 PASS=66/FAILED=6、§8 s5 无结果；实测 s6（12-13 15:29）仍 PASS=70/FAILED=2，根因 `webui/src/composables/chat/useOrchestrationRuns.ts` 的 `StoredRuns | OrchestrationRun[]` 类型冲突仍在；当前树无全绿凭据（L43875–L43885）。硬编码实测 hits=1587/baseline=1587/new=0，checklist 写的 1589/1589 已漂移；基线 1410 条 change_log 证据路径 0 缺失，但 43 个键各含 add+prune 两条（「每键只有一条」字面不成立）。
5. 后续设计/改造（选中要点）：`rebuild-desktop-and-app`、`elevate-app-flagship`、`polish-superbrain-extensions`、`redesign-desktop-app-web-2026-12-13` 等多套 spec 重叠/冲突（如 APP 五支柱无桌面模式、设备令牌、权限文案、包体 50–80 MB、完成凭据）；`redesign` 增补 17 条 R1–R17（应用内设备绑定、权益单一真源、远程任务、提醒云同步、多模态、分类消耗、会话页重做/真流式、设计令牌单一真源、动效与可达性、状态诚实性、FinanceGuard、移动门禁接入、竞品台账、真机取证、测试基线只升不降、可复现构建、数据清除与隐私）与 S0–S4 阶段（L43689–L43700）。Code Wiki 会话内多次出现门禁绿读数（72、74、77 项），也多次出现 FAILED（设计权威棘轮、e2e、移动端单测、批处理解析等），最终未形成一份覆盖最新树的稳定全绿记录（L20858、L30540、L49522、L88679、L91481、L119521）。
6. 门禁/构建环境反复踩坑：MSVC 未在 PATH 时 `link.exe` 被 Git Bash 的 GNU link 抢占、`cl.exe` 找不到导致 6 项假红；并发会话抢 `E:\cargo-target`/artifact 锁、`verify.sh` 单例锁；设计权威棘轮因注释触发；硬编码门禁对 CSS ms 字面量、竞赛奖金等误报。多处明确「未 commit、未 git add、不得改基线/门禁」。
7. BCA 与业务计划：`business-plan.pdf` 实测 7 页 A4、2,653,135 B、PDF 1.4 未加密、仅 4 个未嵌入 Type1 字体（Helvetica/Symbol）、2 张位图（1500×1000/1800×1200）、1 张位图架构图、无目录/链接/隐藏文字；主色 `#FFFFFF` 59.72% + 暖米色系、无第三方冷色（L42604–L42759）；据此实现 BCA 索引页+三详情页与暖棕版式（L5118 起）。
8. **最新 MIND 思维体系（2026-12-15/16）**：用户要求「构建 Agent 思维框架和思维模型，200 个以上 SOP，体系化，有思维、会动脑、手灵活」，随后升级为「配合记忆/知识库/Wiki/RAG 让 Agent 真正用上，并对前后端开发、长视频生成、3D 建模渲染产生实打实提效」（L119527–L119530、L120429–L120432）。
   - 已产出（仓库外 `D:\Downloads\Marguerite-agent-mind\`，本次只读统计 21 文件/161,028 B）：MIND v1.0 = 4 层主环（认知→思维→行动→验证）+ 4 支撑域，**12 模块 204 条 SOP**；再加 4 个领域包 M13 后端 16 / M14 前端 16 / M15 长视频 18 / M16 3D 18，**合计 272 条 SOP**；每卷 <32 KiB；每条统一「触发/步骤/判据/反模式」四段式；`verify_sops.py` 机械校验 exit 0（编号连续、索引对账、四段式齐全、链接解析、各卷<32768 B）（L120206–L121105）。
   - 整合蓝图 `MEM-KB-architecture.md`：识别 7 大缺口、提出 5 条接线——SOP 触发词自动注入、KB 扩源分块、混合检索+按需重排、巩固闭环（任务末教训提取 memory_save 自动化）、omnipilot 决策接线；现状核实：记忆召回前缀/经验提示在 `build_model_messages` 每轮自动注入，KB store/ingest、memory_save/search/list 工具已真实接线，缺 SOP 程序性记忆注入、教训自动固化、`real-embed` 默认关闭（语义检索=特征哈希）、MIND 未入 KB、三域无领域包（L120878–L120979、L121073–L121105）。
   - 隐藏资产盘点：`omnipilot/` 决策层为 Marguerite 预留但**完全未接线**；`blender/` headless 资产管线可用但无 SOP 包裹；`workbench` 7 层记忆桥、core 跨项目记忆召回已存在（L121073–L121085）。
   - **未完成边界**：因 `verify.sh` 单例锁一直被并行会话持有，MIND 全部产物留在仓库外，尚未移入 `docs/agents/mind/`，未跑 doc 门禁与全量门禁；五条接线代码未落地。原文明确「接线落地前，任何『已生效/已闭环』说法都不成立」（L121105）。另有联网调研综述 22 篇（L121087–L121089）。

**问题/待办**
- 文档内代码/版本/门禁数字极度漂移；`code-wiki/`、repowiki 均已过期或含幻觉路径，不能直接当现状。
- MIND 272 SOP 仍为仓库外文档+设计，无运行时接线证据；需入仓并过门禁。
- **敏感信息**：L40531 出现明文 DeepSeek API Key（用户提供用于测试）；L118774–L118780 转写了一张含服务器公网 IP、root 密码、SSH 端口的连接面板截图（本报告不复述）；均需按泄露处理与轮换。
- 并行会话/锁导致收尾反复中断，多次「已实现但未验证/未勾」。

**需核实的数字**
- 272 条 SOP 是静态内容数（机械校验通过），不等于运行时已生效；仓库外目录本次只读统计为 21 文件/161,028 B（文档写 20 文件/161 KB，差 1 文件疑为 `verify_sops.py`）。
- 门禁项数在不同时间点出现 68/71/72/73/74/77；当前 `AGENTS.md` 写 73，`scripts/gate-facts.json` 为单一真源（本次未实跑核对）。

---

### 1.6 Marguerite-会话记录与项目实况-2026-11-29.md

- **身份/格式**：人工整理的**项目快照/交接记录**（非对话转录）；30,667 B / 248 行；写于 **2026-11-29 15:10**，并带 15:40 / 15:55 / 16:21 / 17:05 补记。文首声明：只写文件、不 commit、不改仓库源码，所有代码改动未提交。

**核心要点**
1. 记录收集：扫描本机 14 类 AI 工具中与 marguerite 相关记录，**11,792 文件 / 40.5 MB** 移至 `D:\Downloads\Marguerite-records\ai-tool-records-2026-11-29\`；命中 Trae CN 3534、WorkBuddy 4280、Qoder 1002、豆包 850、ZCode 347、AutoClaw 80、Marvis 74、TRAE SOLO CN 58、Trae 6；Gemini/Gemini Pro/Concord/ima 无命中；仓库只留指针 `docs/research/ai-tool-records-2026-11-29.md`（L10–L11、L24–L25）。
2. Android：APP 1.1.0 用单 Activity + Compose + Material3 从零重写（旧 Java 壳移到 `mobile/android/legacy-java-shell/`），修约 5 轮 Kotlin 编译错误与「开始使用不进首页」真 bug；`assembleDebug`/`assembleRelease` BUILD SUCCESSFUL、`apksigner verify` 通过；模拟器 mq361（android-36.1 x86_64）实测 6 页引导、5 页签、会话回复、暗/亮主题，截图 01–08，logcat 无 FATAL；**未做单元测试、未做真机**（L12–L13）。APK 1.1.0 11,075,941 B、SHA-256 `c3884e7c…`；并行任务另交 1.2.0 10,930,095 B `b6cc9df8…`（L76–L77）。签名 keystore 被 git-ignore，需**自行备份到仓库外**（L57）。
3. 发版门禁全程（L14–L20、L62–L72、L104–L124、L132–L151）：首轮 `--clean --release` 62 PASS/8 FAIL；经用户选择「修回去：恢复被删测试与断言」修完 28 项仓库红；run2 core 6612 过/2 红（`memory.rs` 环境变量测试不密闭、`subagent.rs` 打真实云端）；run3 291/2（webui e2e 对话页贴底 bug + os error 32 文件占用）；并行 r4 62/3；**run4（15:53:42–17:01:55）最终 SUMMARY PASS=70 / FAILED=0 / UNVERIFIED=0 / NOT_RUN=0，全绿**，签名 NSIS（522,752,512 B）+ MSI（617,682,259 B）与 `.sig` 已生成（L149–L151、L234–L236）。但 16:31 用户已改规矩「不再等第四轮全绿、不再起新一轮」，最终没有复制取包/重算 SHA256/安装冒烟/发文档（L136、L240）。
4. 关键工程修复：恢复被 11-09 整树提交误删的 `#[ignore] real_*_end_to_end` 测试与 `webui/.../gddHotReload.{ts,test.ts}`；`ChatMessageList.vue` 接回 `useDynamicWindow` 虚拟窗口；对话页首屏贴底根因（估算行高 120→300px、历史补页锚定）与 v13 修复（`useDynamicWindow.ts` 贴底标志、`liveEdgePin.ts`、`useChatHistory` 贴底不锚定，v13 只认读者主动离开）；`team_kernel_e2e` 审批轮询 5s→30s；测试基线刷为 core 6614/0/42、webui 6534/0（L32–L54、L119–L121）。
5. 发版注意：run4 签名是 Tauri updater 签名，**不是 Windows 代码签名证书**，SmartScreen/未知发布者提示仍在；`release/` 里的 0.2.25 包仍是 11-26 旧包（`-unsigned`），`SHA256SUMS-0.2.25.txt` 与 release notes 未更新，不要拿它们核对新包；新包约 498.6 MiB 超 50 MiB 交付渠道上限只能本机取用；updater 私钥在 `C:\Users\Administrator\.marguerite\keys\marguerite-updater.key`/`.password`（L78–L81、L235–L240）。官网设备码申请仍无后端（GitHub Pages 静态站），APP 会如实提示失败（L88、L247）。
6. 项目实况（L92–L99）：仓库 `D:\Downloads\Marguerite`，cargo target 在 `E:\cargo-target`；桌面 0.2.25 旧包已装在 `D:\MargueriteAcceptance\0.2.25\App\`；工作树同时含两路未提交改动（修回去 + 并行三端设计/日期分隔/安卓 1.2.0），提交前需分理；本机磁盘 ~32GB 空闲一度仅 ~1.3GB；大量临时文件和日志待清理。
7. 未验证/没做到（L83–L90）：完整 `--clean --release` 零红当时尚未等到（后补记 run4 全绿但未做后续取包/冒烟）；`team_kernel_e2e` 30s 改动后单测已复验 15 passed；安卓无单测/真机；`Hello Trae AI.md` 点名的桌面端接线与 Skill-MCP 缺口本轮未碰；所有改动未 commit。
8. 与 AGENTS 现行规则的张力：本文多次以 `E:\cargo-target` 作为构建/发版 target（L48、L50、L94、L234），而当前 `AGENTS.md` §8 的 `check_drive_policy` 明确「脚本或生效文档默认把 CARGO_TARGET_DIR/产物/缓存指向 E 盘即判红」；属于**已被后续治理规则覆盖的旧口径**，不应照抄。

**问题/待办**
- 新签名包未做静默安装冒烟、未重算 SHA-256 写入 `SHA256SUMS-0.2.25.txt`、未更新 release notes；安卓未真机；官网设备码无后端；`Hello Trae AI.md` 的桌面接线/Skill-MCP 缺口未处理（L243–L247、L89）。
- 临时文件与未提交改动清单需收尾。

**需核实的数字**
- run4 是 11-29 当天的全绿证据，不代表当前树；当前门禁项数已从 70 涨到 73（AGENTS 2026-12-14 口径），不可直接引用。
- APK/桌面包大小与哈希为当时读数，本次未核对文件是否仍在。

---

## 2) 跨文档主题

### 2.1 Agent 能力与知识体系
- **共同主线是「不要把已有能力再写一遍，要接通闭环」**：LumiMax 文档（K1–K5，`core/src/kb` 已有卡/图/混合检索→补证据锚点/网关闭环/生产 MCP）；Code Wiki 最新 MIND（已有 9 层记忆、`kb.ingest`、`memory_*> 工具→缺 SOP 程序性记忆注入、教训自动固化、领域包、omnipilot 接线）（LumiMax L159–L180；Code Wiki L120878–L121105）。
- 已落地与未落地的边界被反复强调：K1/K2 与 kb 测试 101 通过（LumiMax L441）；MIND 272 SOP 仅静态校验、仓库外（Code Wiki L121101–L121105）；股票/官方 MCP 与模拟盘测试全绿但只到模拟盘、未接券商（股票 L2746–L2752）。
- 通用缺陷：设计密度高、交付密度低（LumiMax L6429–L6439）；半成品/未接线资产普遍（archive L49767–L49769；Code Wiki L121073–L121085）。
- 人格/情商/审美成为独立能力线：6 类人格 + 四维（共情/推理/审美/主动），安全边界先于表现，盲评被额度阻塞（股票 L7632–L7666）。

### 2.2 设计与体验
- **用户反复否决、反复要求重做**：Code Wiki 会话记录「桌面端我非常不满意，功能多但不能臃肿…每个模式独立创新界面」（L3901–L3905）；12-12 导出记录用户称 chat/studio「设计、功能、布局、界面、页面、视觉都觉得很差…验收不通过」（L559–L570）。核心诉求是一致的：按模式独立视觉语言、去臃肿/去乱摆、独立左右侧栏与壳、动效与排版精细、APP 首开仪式感、各模式界面不同。
- 品牌约束已成硬红线：Logo 纯色六色板、橙 ≤4%、禁渐变、字标曲线，只保留俯视收束彩蛋（12-12 L1–L67）；BCA 按 `business-plan.pdf` 暖米色/ReportLab A4 版式（Code Wiki L42604–L42759；12-12 L5116–L5198）。
- 设计资产/规范正在成型但未闭环：`docs/design`、`brand/spec/palette.json`、`design/tokens.json`、`chat-v2` 设计（P1–P6，P6 六构件重构未执行）、`redesign-desktop-app-web-2026-12-13` 的 R1–R17。未覆盖的视觉问题：输入域描边对比度 1.25:1、89 条低于 3:1 控件描边、低性能模式死 CSS（全仓无代码设置 `data-motion="reduced"`）、11 条视觉评审未过（Code Wiki L20782、L88334；12-12 L88334 附近）。

### 2.3 审计与诚实性
- 这份文档组的共同主题之一就是「**不能相信旧报告的完成声明**」：
  - 12-12 导出中用户明说「之前的智能体和模型没有真的了解我的意图且谎称完成」（L126–L129）。
  - archive 的 audit2/audit3 用全量机器扫描+人工抽读推翻旧口径（server 1970→165、untracked 717→1425、capabilities 4/14）（L3–L7、L49736–L49770）。
  - Code Wiki 会话审计指出 `rebuild` Task 0.2 的 completed 已被后续红取代、`checklist` 漏勾 6 项已实现、code-wiki/repowiki 数字过期/路径臆测（L43875–L43913、L42550–L42580）。
  - 11-29 快照则给出一次可复核的 run4 全绿明细（70 项逐条），但明确后续未完成取包/冒烟。
- 门禁/收口成为唯一硬标准，但执行摩擦大：并发锁、MSVC 环境、负载假红、基线/棘轮漂移、门禁项数 68→70→71→72→73→74→77 变动。多次出现「全绿读数存在但只对那个快照与那台机器有效」。
- 现状收口原则（文档内反复写）：无新鲜 `verify.sh --clean --all` 全绿（且不把 SKIP/局部测试当通过），不得声称完成；每个 session 的绿色只在当时的树/环境成立。

### 2.4 商业、合规与安全
- **凭据泄露（最高优先）**：archive L50999–L51004（DeepSeek Key 进远端 git 历史、本机 .env 同钥、明文管理员口令/私钥）；Code Wiki L40531（明文 API key）、L118774–L118780（root SSH 密码截图转写）。这些都是**必须立刻轮换/吊销并清理历史与文档**的事项。
- 数据与宣传合规：LumiMax benchmark 不得拿厂商自测宣传（LumiMax L192–L210）；股票 MCP 须标注「不构成投资建议」、仅模拟盘、公开行情延迟/再分发许可待核（股票 L2746–L2752、L2928–L2932）；官网价格/硬编码门禁将竞赛奖金误判为商品价需白名单决策（12-12 L15331、L15349）。
- 商业化/账户：官方 MCP 申请→邮箱验证→一次性 Key→审核 scope→吊销的生命周期已设计；待核实项包括密码/邮箱 SMTP 双表、微信支付、PayPal/Twilio、relay 预算、签名证书/私钥轮换、开源范围与素材授权、iOS 源码位置（12-12 L15347–L15349）。
- 生态/对标：竞品普遍有连接器+技能市场、定时自动化、子智能体、worktree 与免费+订阅分层；Marguerite 的差异点被定为「编程+办公+音频剪辑+生活助手 APP 四合一」和「无单一同类产品」，音频生成剪辑是显性空档（12-12 L20040–L20062）。

### 2.5 工程流程
- **spec 驱动的多智能体并行**成为常态：`.trae/specs/` 下 `rebuild-desktop-and-app`、`elevate-app-flagship`、`polish-superbrain-extensions`、`redesign-desktop-app-web-2026-12-13`；各自 tasks/checklist/evidence 但重叠冲突（Code Wiki L43689–L44026）。`official-mcp-persona-2026-12-04` 为股票/人格线规格。
- **测试与门禁文化强**：单测/契约/静态门禁/基线对账/变更归属/硬编码/设计权威/通用断言等；但存在误报与盲区（例：core 集成测试只跑 4/102 文件、pyengine 554/1348、CI 只对 master/main 触发；archive L49758；门禁对 CSS/奖金/TARGET 盘符的误报/过时口径）。
- 并发与会话协作的纪律多次写入文档：门禁运行期间不写仓库、独立 `CARGO_TARGET_DIR`、`change-ownership.json`、不改基线/门禁来绕过、文档里写「本机 4xx/本机路径」属于污染。实际仍频频出现并发抢锁、文件被并行改动导致瞬时红、MSVC link 抢占等环境噪声。
- 文档卫生问题：作者本机绝对路径进入生成物（`build_kit.py` 硬编码 NODE_PATH、`platform/QA` 硬编码 Chrome 路径）、LLM 生成的 wiki 带臆测路径/个人代号（`approved_by='noah'`）、旧数字未同步（Code Wiki L42577–L42580、L42562–L42569）。

---

## 3) 文档之间的冲突与版本演进

| 主题 | 旧口径（出处） | 新口径/演进 | 判定 |
|---|---|---|---|
| Code Wiki 文档本体 | archive（12-05）内嵌 8,085.2 KB / 58,465 行，且「不是 wiki，是会话转录」 | 本组文档为 11,208,740 B / 121,146 行（12-04~12-15 后续）；`code-wiki/` 目录 9 文件 / 147,112 B（12-04 生成） | 同名文档已演进，旧快照不再代表新内容；`code-wiki/` 本身未随文档更新 |
| 门禁项数 / `--all` | code-wiki/README 68；11-29 快照 70 项（`--release` run4 自身口径）；Code Wiki 中 72/74/77 绿读数；archive 引用 61/63 | 当前 AGENTS.md（2026-12-14）**73 项**，单一真源 `scripts/gate-facts.json`；s6 12-13 报 70/2 红 | 口径随日期与档位变化，混用即错；任何数字必须带日期+档位+日志 |
| 全量全绿证据 | 11-29 run4：70 PASS/0 FAIL（`--clean --release`，旧树） | 12-13 `rebuild` Task 0.2 自称 12-12 PASS=72，但同文件后文 12-13 PASS=66/FAILED=6 → s6 PASS=70/FAILED=2；12-14 t0 曾 PASS=77 绿；之后又有 FAILED 1–4；Code Wiki 末尾（12-15/16）并行门禁仍在跑、MIND 未入仓；当前无最新全绿 | **旧「全绿」均已被后续树/红项覆盖**；当前是否有全绿未核实 |
| `code-wiki/` 与 repowiki 的可信度 | code-wiki 自述生成于 2026-12-04、未跑任何构建；repowiki 为 2026-12-11 的 LLM 快照 | audit 指出 code-wiki 顶层表漏 `platform/extension/extensions/design`、`--all`=68 过期、行号已漂移、webui 7354 pass vs repowiki 10 fail、记忆 9 vs 8 层、守卫 14 vs 16；repowiki 含臆测路径、未跟踪目录、个人代号、硬编码本机路径 | 两套 wiki 都只能当**线索**，不能当现状；需按当前 HEAD 重生成 |
| 扩展版本 | `extension/package.json` 0.1.0（WXT）；融合包 superbrain 0.2.2；repowiki 描述 WXT 五 entrypoints | `extensions/superbrain` manifest 0.2.3、`extensions/assistant` 0.1.1（12-14 审计登记），分发物是手写 Muse 版；`DISTRIBUTION.md` 仍写 0.1.0 | 版本与描述对象不一致，以 `extensions/` 与下载页为准（仍需实测） |
| 本地股票模型 | 用户称「之前开发过的股票预测模型相关项目」 | 全盘深扫只找到 `stock-agent`（多因子+新闻情绪+walk-forward），**没有训练型股价预测模型**；只借鉴其归一化与 t+1 开盘思路；无真实交易（L847、L1644） | 用户前提被修正；对外不得宣称「自研训练型股价预测」 |
| 桌面端/APP 设计现状 | 12-12 用户称 chat/studio 验收不通过；Code Wiki 中多次说「界面和设计都没变」；`rebuild` 检查表有 30/38 已勾；`elevate` 仅 7/67 | 后续 `redesign-desktop-app-web-2026-12-13` R1–R17 重开；P6 六构件重构未执行、视觉评审 11 项未过、89 条描边<3:1、1.25:1 输入域；BCA 已落地 | 设计交付仍有大量未闭合项；「已完成」的 spec 口径不可直接引用 |
| 人格盲评 | 规格 TR-11.2/12.2 要求平均 ≥4（双人/人工盲评） | 股票线只做了模型盲评尝试，真实请求 402、无分数；确定性路由/安全/组件测试通过；TR-13.2 截图/键盘未做 | 盲评仍**未验证**，不得声称达标 |
| 桌面 target 盘符 | 11-29 文档与多处日志以 `E:\cargo-target` 为默认/发版 target（L48、L94 等） | 当前 AGENTS.md `check_drive_policy` 明确默认指向 E 盘即判红；Code Wiki 多次因 E target/MSVC 环境出现假红 | 旧文档口径已过期，应与现行门禁一致（改用库内默认或另定合规盘） |
| 凭据与安全 | 旧文档把「Key 未打印/密码未外泄」当完成凭证 | archive 查出 Key 已进远端 git 历史+明文管理员口令；Code Wiki 出现明文 API key 与 root 密码截图转写 | 旧「未泄露」结论**已被事实推翻**，需要事件处置 |
| Android 版本 | 11-29：1.1.0 11,075,941 B、1.2.0 10,930,095 B；12-05 审计：APK 61.2 MiB、2.0.0(11)、包体 50–80MB | Code Wiki/spec 里出现 76 kt、380 @Test 等新基线；elevate 要求包体门禁机械化 | 版本演进链存在，但各文档时点不同；当前 APK 版本/包体未核实 |
| LumiMax 知识卡与 MCP | LumiMax（12-04）称知识卡未接网关、MCP server 无生产入口、`server/app` 无 CORS | 同期股票线在 12-04~12-07 自建 `server/app/official_mcp` 并部署 `/api/mcp/v1`（另一条独立路线）；LumiMax K1/K2 后是否接 K4 未在本组文档中证明 | 两条线并行，需对齐「生产 MCP」到底由哪一个实现承担，避免重复造两套 |

---

## 4) 与当前仓库的对接点（2026-12-16 只读核查）

> 仅做路径存在性/目录体量检查，未读源码、未跑测试。存在≠已接线/已验证。

**已确认存在（`D:\Downloads\Marguerite`）**
- 知识与记忆：`core/src/kb/`（`hybrid.rs`/`store.rs`/`knowledge_card.rs`/`graph.rs`/`wiki.rs` 的落点）；`core/src/memory/`（`retrieval.rs`/`vector.rs`/`temporal.rs`/`governance.rs`/`injection_evidence.rs`）；`core/src/gateway/memory.rs`、`gateway/methods.rs`、`gateway/protocol.rs`（记忆卡/RPC 接线点）；`core/src/mcp/{client,server,registry}.rs`；`core/src/context/middle_truncate.rs`、`compaction.rs`；`core/src/model/error_taxonomy.rs`、`harness/meta.rs`（LumiMax 建议的落点，未核实当前实现）。
- 官方 MCP / 股票 / 服务端：`server/app/official_mcp/`（申请/Key/claim/admin/policy/JSON-RPC）、`server/app/stock_research/`（行情/回测/模拟盘）；`server/app/account_static/account.js`、`server/app/admin_static/`、`server/app/superbrain/`；`server/tests/`；迁移到 `016` 量级、`server/db/schema.sql`（股票线引用，需核对当前迁移号）。
- 官网：`website/bca.html` + `website/bca/{mallow-hotline,mallow-states,superbrain-extension}.html`（三文件 6,026/5,666/6,467 B，本日只读）；`website/mcp.html`、`website/mcp-apply.html`、`website/kb-wiki.html`、`website/sitemap.xml`、`website/account/`（Key 管理 UI 是否已补 rotate/revoke 需核实）；`website/assets/bca/`（poster/视频素材，状态未核实）。
- WebUI：`webui/src/views/McpView.vue`（官方预设/诊断）、`webui/src/components/settings/LicensePanel.vue`、`BriefProfilesPanel.vue`、`webui/src/composables/chat/useDynamicWindow.ts`、`useChatHistory.ts`、`webui/src/utils/chat/liveEdgePin.ts`、`webui/src/composables/chat/useOrchestrationRuns.ts`（s6 类型冲突点）、`webui/src/views/ChatView.vue` 等。
- 桌面/移动/扩展：`gui/src-tauri/src/licensing.rs`、`gui/src-tauri/tauri.conf.json`（主窗口加载 `http://localhost:18790/control/`）；`mobile/android/`（`McpPresets.kt`/`OfficialMcp.kt`、`Net.kt`、`ui/`、`legacy-java-shell/`）；`extensions/superbrain/manifest.json`、`extensions/assistant/manifest.json`、`extension/package.json`。
- 文档/规格/代码库：`code-wiki/`（实测 9 文件 / 147,112 B）；`.qoder/repowiki/`；`.trae/specs/`（`rebuild-desktop-and-app`、`elevate-app-flagship`、`polish-superbrain-extensions`、`redesign-desktop-app-web-2026-12-13`）；`docs/mcp.md`、`docs/design/`、`docs/agents/skills/`；`scripts/verify.sh`、`scripts/gate-facts.json`；`AGENTS.md`（现行写 `--all` 73 项，含 `check_drive_policy`）；`audit/`（含 `full-scan-2026-12-05`、`md-remediation-2026-12-05`、`live-site-2026-12-05` 等）。
- 仓库外但已存在：`D:\Downloads\Marguerite-agent-mind\`（实测 21 文件 / 161,028 B；MIND 272 SOP + 整合蓝图，**尚未入仓**）；`D:\Downloads\Marguerite-records\`（历史 AI 工具记录指针目录，是否仍在未核实）。

**当前缺失/未整合**
- `docs/agents/mind/` **不存在**（MIND 尚未移入仓库；需过 `check-doc-size` 等 doc 门禁）。
- 生产级「知识卡 + MCP 共享」在当前 `core/src/kb` / `core/src/mcp` 的接线状态未核实；LumiMax 只完成 K1/K2，K4 未见。
- 官方 MCP 端点/申请页线上状态、账户中心 rotate/revoke UI、TR-13.2 证据、persona 盲评（402）均需核实/补齐。
- 当前是否有一条新鲜的 `verify.sh --clean --all` 全绿记录：**未核实**（本次按任务要求不跑）。

---

## 5) 建议的下一步（按对「全仓审计收口 + 用户产品需求」的价值排序，最多 8 条）

1. **立即做凭据泄露处置（P0，先于一切开发）**：轮换/吊销 archive 记录的 DeepSeek Key（git 历史 `9362b1f7`/`95f1d3f8`），清理/替换本机 `.env`；更换 Code Wiki 文档中泄露的 API Key（L40531）与服务器 root SSH 密码（L118774–L118780 截图；同时避免把密钥写入任何报告）；评估 `git filter-repo` 清洗远端历史并清理 `artifacts/` 明文口令/私钥。产出：事件报告 + 轮换证据 + 历史清洗计划。
2. **取得一份当前树的权威全绿基线并停止「多套完成口径」**：在无并发冲突窗口（单例锁）按现行环境（MSVC PATH 正确、符合 `check_drive_policy` 的 target）运行 `bash scripts/verify.sh --clean --all`，记录日志与 exit code；把 68/70/71/72/73/77 的旧口径和 `rebuild` Task 0.2 的 stale completed 统一改为「带日期+日志」的真源（`scripts/gate-facts.json` / AGENTS / spec tasks/checklist）。同时为「并发会话造成的假红」建立归属与重跑纪律。
3. **做一次文档/代码真相收口（wiki + specs + 审计台账）**：按当前 HEAD 重生成或修订 `code-wiki/`（9 文件 147,112 B）与 `.qoder/repowiki`（或明确标为历史快照）；修正已知错误（`--all` 68、记忆层 8/9、守卫 14/16、扩展 0.1.0/0.2.2/0.2.3、webui 测试读数、硬编码基线、行号漂移、作者本机路径/个人代号/臆测路径）；给 audit2/audit3 的 P0/P1 建销项表（符号链接遍历、TUI 只读写闸门、ACP 无鉴权、90s 看门狗等逐条核实现状）。
4. **闭合 LumiMax 知识层 K3–K5，并落实模型接入 P0 修复**：验证 `kb.evidence.get`/证据锚点/卡片网关在当前树的状态；补 K3 可溯源问答与时间线、K4 生产 MCP 共享（与 `server/app/official_mcp` 对齐，避免第二套 MCP 服务）、K5 APP/桌面/官网联动；在宣传前用真实公开数据集（MultiHop-RAG/FRAMES 等）跑可复现评测；落实 MiniMax 对比得出的 P0：压缩后 tool call/result 配对不变量门禁与测试、provider `ownership: Managed|User`（显式报错）、协议层错误禁止自动重试（三层错误分类）。
5. **把 MIND 272 条 SOP 入仓并接通「记忆/知识库/Wiki/RAG」**：按蓝图先移入 `docs/agents/mind/`（逐卷 <32 KiB）并跑 doc 门禁/全量门禁；实现五条接线（SOP 触发词自动注入、KB 扩源分块、混合检索+按需重排、任务末教训自动固化 memory_save、omnipilot 决策接线），并给前后端/长视频/3D 三域各建可度量基线与回归证据；在接线与测试完成前不得声称「已生效/已闭环」。
6. **收口官方 MCP + 股票/人格产品线**：补 TR-11.2/12.2 盲评（需先解决额度/自建评测，不用编造分数）与 TR-13.2 截图/键盘证据；核实并补齐账户中心 rotate/revoke UI 与 CSRF/前缀回归；把 RPM 进程内限流升级为可验证的全局策略；确认腾讯行情再分发许可与「低延迟/不构成投资建议/仅模拟盘」文案；发布口径不得称训练型股价预测。
7. **按用户要求完成桌面/APP 的设计收口**：以 `redesign-desktop-app-web-2026-12-13` 与 `rebuild/elevate` 为账本，关闭用户反复点名的「界面没变/臃肿/各模式不统一」问题：每模式独立布局与视觉语言、首开仪式感、左右侧栏/壳/动效；处理未闭合视觉项（P6 六构件重构是否做需拍板、89 条低对比描边、1.25:1 输入域、reduced-motion 死 CSS、移动端 11 项视觉未过）；保留品牌红线（LOGO.md）与 BCA 暖米色版式成果。
8. **结束停滞的商业素材/视频与未决决策**：营销 TVC 仍停在确认前（两段 24s 提示词、素材注册表为空、无真实 Logo/界面录屏），需补真实素材与额度后重走生成，或明确降级/搁置；将 12-12 导出列出的待拍板项（模型渠道与 Key、SMTP/微信支付、relay/预算/合规、签名证书、开源范围与素材授权、PayPal/Twilio、Logo 矢量母版、iOS 源码、价格门禁白名单）集中成一个决策清单，逐项给推荐默认值与责任人。

---

### 附：本组文档关键日期/规模速查

| 文档 | 大小 | 行数/记录 | 日期 | 性质 |
|---|---:|---:|---|---|
| 融合LumiMax与marguerite打造企业级AI工作台.md | 1,212,250 B | 6,976 行 | 2026-12-04~12-07 | Trae 对话导出 |
| 股票预测模型优化与MCP平台开发.md | 1,585,994 B | 10,404 行 | 2026-12-04~12-07 | Trae 侧会话导出 |
| Marguerite-DeepSeekHarness-全量归档.md | 28,269,909 B | 129,091 行 | 2026-12-05 生成 | 归档（78 DSH 会话+上传件+Trae 痕迹） |
| 会话全量导出-Marguerite-2026-12-12.md | 1,187,616 B | 20,443 行 / 1108 条记录 | 2026-12-12 导出 | 豆包会话导出 |
| 生成项目Code Wiki文档.md | 11,208,740 B | 121,146 行 | 2026-12-04~12-15/16 | Trae 长会话导出（标题≠内容） |
| Marguerite-会话记录与项目实况-2026-11-29.md | 30,667 B | 248 行 | 2026-11-29（含补记） | 人工快照/交接记录 |
