# 文档消化摘要 — 审计、诊断与发布运维组

- 生成日期：2026-12-16（只读消化；未改源码/测试/配置/README；未运行 cargo/npm/pytest/verify；未做 git 写操作）
- 覆盖文档（均在 `D:\temp\docs-2026-12-16`，各仅一份同名文件，未发现同名不同哈希副本）：
  - `Marguerite项目全面审计.md`（5,775,549 B / 28,772 行 / sha256 前缀 28658C42F7EE）
  - `Marguerite项目内部诊断与生产就绪评估.md`（60,741 B / 444 行 / 62F7E2615988）
  - `Marguerite逐文件证据诊断与跨学科竞品研究报告.md`（85,525 B / 549 行 / CDF91B4962F3）
  - `evidence_index.md`（33,898 B / 379 行 / 64D399CE10B5）
  - `survey_evidence_index.md`（4,859 B / 165 行 / 2ED4FFB5EC2A）
  - `_mq_gate_table.md`（9,036 B / 71 行 / 8D07FA39436F）
  - `marguerite-windows-checklist.md`（14,021 B / 272 行 / 29C0AF8010C9）
  - `DIGEST (3).md`（156,161 B / 835 行 / DC1FFD32A5BF）
- 读法：两份 MB 级文件是整段会话导出/归档，按标题、User/Assistant 轮次、日期分节抽取后重点读结论、发现、修复与验收段；其余中小文件全文或按节读取。未写入任何其他文件。

---

## 1) 逐文档摘要

### 1.1 `Marguerite项目全面审计.md`

- **身份/格式/日期**：Agent 多轮会话原始导出（Markdown；11 个 `**User**` 轮次、8 个 `**Assistant**` 轮次，混有内部思考、命令日志与代码片段），对象是本机 `D:\Downloads\Marguerite`（L3）。正文日期集中在 **2026-12-04 至 2026-12-07**（12-06 出现 47 次、12-07 出现 41 次），以 2026-12-07 03:42 后一个「继续」收尾（L28769-28772）。不是一篇成稿，必须区分「经复核结论」与「早期子代理猜测」。
- **要点 1（盘点口径）**：Git 跟踪文件 **13,462** 个，另有 **1,297** 个未忽略新文件，物理工作树约 **56.4 万**文件（大头是 third_party、构建缓存、历史 QA 与运行态数据），因此采用「全量机器扫描 + 高风险链路深审」，并声明不把抽样说成全量（L48、L13）。
- **要点 2（长期运行缺陷，已读码复核）**：
  - 生产 RPC 用的是 `automation/task_queue.rs` 而非 `persistence/task_queue.rs`；入队无容量上限、终态不删除、且 **无执行器**（`queue.start` 拒绝执行），任务只会永久堆积（「发现 1」，L1321-1330）。
  - `schedule_runs` 与已触发一次性提醒无保留期/清理，`every` 最小 300s，单条提醒每年最多新增约 105,120 行（「发现 2」，L1332-1341）。
  - `plugins/mcp_launch.rs` 对子进程 stdin 的 `write_all/flush` 在 deadline 之前 await、且持全局进程锁，配合 RPC 无外层总超时，存在永久等待链（「发现 3」，L1343-1352）。作者明确标注仅静态证明、未做管道阻塞动态复现。
- **要点 3（安全/计费/多租户，跨路由→依赖→SQL 复核）**：确认 3 项 P1 与 2 项 P2，未证实 P0（L3389-3456）：
  - P1-1 市场匿名下单可用受害者邮箱取得长期 `buyer_token`，读取其全部订单、申请退款并激活许可（L3391-3405）。
  - P1-2 生态钱包兑换/余额支付只取用户第一个组织，缺 `owner/admin` 校验，普通成员可花组织余额为个人发积分（L3407-3421）。
  - P1-3 `MARGUERITE_ENV` 默认空，部署文档未强制；漏配时市场 `provider=sandbox` 可把订单置为已支付并发放许可（L3423-3434）。
  - P2-1 忘记密码接口可枚举注册邮箱且无发送冷却（L3436-3445）；P2-2 健康检查只做 `SELECT 1`，发现不了缺表、网关未初始化或邮件不可用（L3447-3456）。同文另列已排除项：跨组织 CRUD、配额并发超扣、管理员认证绕过、SQL 注入、验证码重放等未证实（L3458-3465）。
- **要点 4（已修项与证据）**：`codeintel` 索引缓存加 LRU 上限 8（23924-23926）；`automation/task_queue` 上限 512 + 终态保留 128 + `enqueue` 改 `Result` + RPC `QUEUE_BACKLOG_FULL`（23928-23931）；`schedule` 加 30 天/5000 行保留与 fired 提醒清理（23933-23934）；`memory.lifecycle.maintain` 被删红测与实现重建（RPC + MemoryLayersPanel 按钮 + 6 语言 locale，vitest 4 通过，24944-24975）；`long_running.rs` 加 30 天时间窗与可注入时钟（红 28 过/3 败 → 绿 31 通过，28378-28404）；`audit-wiring.py` 自检补齐会红夹具（28356-28374）；忘记密码枚举/冷却、`token_store` limiter 无界键（实测 5000 次失败撑出 10000 条目→上限 4096）、`background_completion` group parent 泄漏（28079-28132）；新增 4 项治理守卫（build-disk / worktree-debt / cmd-line-endings / film-continuity，计入后 72 项，28693-28721）。
- **要点 5（门禁读数演变，极重要）**：
  - 2026-12-04：`--clean --all` 日志 **58 PASS / 9 FAIL**（head 55c28b78，dirty 432，L1989）；随后 `verify-stamp.json` 被一次 `--server` 运行覆盖成 0/1，不能当全量证据（L1627、L1772）。
  - 2026-12-06：`--website` 轴 10/10 全绿，无 SKIP（同步脚本在 17:23:59 修掉 16:56 的 drift，L23185-23265）；`audit-wiring` 再次如实红：7→10 新增 `briefProfile.list/remove/save`，基线被他人手工放宽（L23085-23151）。`--all` 先有 64 PASS/4 FAIL（memory.lifecycle.maintain、Web 3 失败、基线连带、E2E，L21332 附近），后有 2026-12-07 00:39:49 的 **68/68 全绿**（head 55c28b78，dirty 1001，由并行会话 PID 20643 执行，本人独立核验戳记与「戳记后无文件改动」，L25397-25415）。
  - 2026-12-07 03:42 新一轮（含 72 项）**70 PASS / 2 FAIL**：失败是他人 WIP `server/app/admin_static/admin-ds.css` 新增 5 个硬编码毫秒值（check-hardcoded-values new=5）与已删除的 `ds-specimen.html` 仍在 `scripts/change-ownership.json`（L28707-28747）；会话在配额错误与「继续」处结束，未见收口。
- **要点 6（能力诚实标注）**：视频生成、浏览器/设备控制、MCP OAuth/keyring、Guardian 原生适配器、Docker 强隔离、财务勾稽、协作方舟五包均为「已声明/未接线/该做未完」，多数有 `NO_EXECUTOR`、`NOT_WIRED`、`NOT_CONNECTED`、`SKIP` 或 blocker 自报（L1224-1236）；旧板 P-01「packs.execute 未实现」等结论已被现状证伪（L1212、L1224）。
- **要点 7（附带的调研/方案）**：包含 DSH 只读调研：4568 端为 DSH 0.2.2-rc.5 + launcher 0.2.1-rc.5 + 全局 npm 0.1.5-rc.2，30 直接依赖/42 bundle，按 ROI 列出 8 个可借鉴项（技能、read-url 规则、oracle 判据、记忆清扫、上下文计量、codegraph、子代理 DAG、GenUI，L10287-10330）；以及联网研究/记忆报告（Kimi/秘塔/豆包/元宝/Gemini 能力矩阵、证据化抓取、记忆巩固评测、30 天里程碑，L12672-12726）。
- **需求/决策**：用户要求「逐文件全仓审计、找出漏做/未完成/被埋没能力与长期运行问题」；后续多次「继续/多智能体并行推进」。会话内实际决策包括：不把未复现发现上报（L233）、只上报带代码证据的问题、不把抽样说成全量、并行会话改动按归属不动、修门禁只收紧不放宽、完成声明必须有新鲜全绿证据。
- **问题**：并行会话争抢 `verify` 锁与同一工作树（dirty 1001，现更晚戳记 dirty 2120），戳记被局部运行覆盖；测试被删而非修好（memory.lifecycle 红测）、接线基线被手工放宽、临时 target 目录巨大、部分修复仅定向测试未跑全量。
- **需核实数字**：13,462 跟踪文件 / 1,297 未忽略新文件 / 约 56.4 万物理文件；`declared=599`（12-06）与 `declared=600`（12-07），Rust 实现 945、Python 实现 316、模块 79、webui 1049 源文件/767 测试文件（L23151、L28373），与官网「607 条 RPC」**不一致**；core lib 7100→7103 passed；server 1152→1160；pyengine gateway 3281 passed；webui 765 passed/2 skipped；E2E 111 passed/0 failed/2 skipped；门禁 58→64→68→70→72 项。均需以当前仓库与新鲜门禁重核。

### 1.2 `Marguerite项目内部诊断与生产就绪评估.md`

- **身份/格式/日期**：结构化评审报告（Markdown，含 GRADE/Cochrane RoB 迁移、逐条声明核验表、P0–P3 整改表与 10 条证据清单），针对 **官网 https://marguerite.gxggm.com 首页与公开可核材料**，不是对本机完整代码的审计。无显式写作日期；从图路径 `dr:20261213-marguerite` 与首页数据日期 2026-12-02 推断为 **约 2026-12-13**（推断，需核实）。
- **要点 1（总判定）**：**Not Ready，P0 九项**；首页 10 条关键声明（607 RPC、22 CLI 路由、0 端口、约 400 亿 token、500 MB 含离线 WebView2、0.2.25、85 秒/56 BPM/16 守卫、六件核心、五档与 MIT、MCP 股票/知识库/BCA/市场/UGC）**无一条达到「外部可独立复现」**：6 条极低、4 条低（摘要 L5、表 2 L68-83）。
- **要点 2（结构性矛盾）**：首页同时讲「本地优先/0 个对外开放端口/断网能跑」与「登录注册/个人中心/控制与 API/服务档位/已购资产/生态市场/游戏专区」；只要账户、计费、市场存在，就必须有云服务与外网入口，「0 端口」最多只对桌面进程成立（L7、L112-118）。另：约 400 亿 token（区间 300–600 亿，±33%）与 Token 包、订阅同屏，估算不能当计费依据，必须拆「展示估算」与「逐请求计费账本」（L9、L94-102、L241-248）。
- **要点 3（六大/八个身份）**：本地 Agent 工作台、四端开发者工具、生态市场与五档订阅、MCP 股票研究、游戏/作品/三维墙、BCA 竞赛；建议砍到一条主干，市场降为官方签名技能清单、游戏/UGC 降为静态展、股票降为本地回测、BCA 留文档（L150-165）。
- **要点 4（技术盲区）**：回环 18790 无身份认证，本机任意进程/浏览器页面（DNS rebinding、CORS 误配）可调用；若 RPC 含文件写/exec/凭据读取则等于本机后门，最低要 Origin/Host 校验、一次性 token、危险方法二次确认（L118、L197-201）。自动更新+托盘常驻+桌宠=常驻高权限供应链入口；updater 签名与 Authenticode 是两件事；离线用户与强制更新冲突（L203-209）。市场缺签名/权限清单/沙箱/吊销/审计（L211-221）。股票 MCP 有行情再分发许可、投顾边界、回测披露、MCP 端点鉴权限流四重合规问题（L223-233）。UGC 涉及审核、版权、未成年人、AI 生成标识（L235-239）。7 语言×4 端有合规模板漂移成本（L250-252）。遥测会反噬本地优先，须默认关闭、字段最小化、可导出可删除（L254-258）。协议中心不能只有免责声明，须有订单/退款/删除/举报/未成年人技术能力与一致法务主体（L266-268）。
- **要点 5（官网评价）**：优点是 FIELD INDEX 信息架构、叙事漏斗、可访问性细节（跳过链接、ESC 关闭、背景暂停控制）、口径标注诚实（「估算」「更新时间」）；问题是数字雾（一屏十几个数字无一可当场复核）、85 秒/56 BPM 自嗨、顶栏登录/注册劝退本地优先用户、证据区只是「指引」不是可复制命令与原始 JSON、移动端与首屏性能、SEO/OG 与更新日志位置（L270-310）。
- **要点 6（P0 清单与验收口径）**：P0-1 回环 RPC 鉴权与危险工具默认拒绝；P0-2 边界重写与 `flow-manifest.json`；P0-3 计费账本与 provider 对账（差异 >0.5% 告警）；P0-4 第三方技能签名/权限/沙箱/吊销（无沙箱拒绝执行）；P0-5 更新签名/Authenticode/自动回滚；P0-6 607/22/16/四护栏公开可复跑验收+guard report 放行率/误杀率；P0-7 股票 MCP 合规最小集；P0-8 密钥入系统凭据库；P0-9 法务主体与协议执行能力（L338-352）。P1 8 项、P2 6 项、P3 可延后（L354-384）；排期建议 1–2 周先做 P0-1/2/8，3–4 周 P0-3/5/6，5–6 周 P0-4/7/9（L386-388）。
- **需求/决策**：这不是项目方文档，是外部诊断；其「三个必须现在做的决定」为：改写 0 端口表述；拆分展示计量与计费计量；市场 v1 只上官方签名技能（L50-56）。
- **问题/局限**：作者明确写出 10 条未核事项：仓库侧全部未获取（README/docs/脚本/评测/LICENSE）、证据区是否真有可复跑命令未核、0.2.25 包与签名未获取、400 亿估算方法未知、账户技术形态未知、股票 MCP 数据源许可未知、遥测现状未知、7 语言覆盖未知、团队规模未知、BCA 具体所指未知（L406-428）。其中「公开仓库」写的是 `KLJyouth1/KLJyouth-office-Modle`（L402），且称该仓库页面/README 均未能取得内容——这一点被下一份逐文件报告直接推翻。
- **需核实数字**：607 / 22 / 0 / 16 / 四道护栏 / 7 层记忆 / 约 400 亿（300–600 亿，2026-12-02）/ 0.2.25 / 约 500 MB / 五档 / 7 语言 / 85 秒 / 56 BPM；以及「6 条极低+4 条低」的评级均属基于首页自述的推断，非实测。

### 1.3 `Marguerite逐文件证据诊断与跨学科竞品研究报告.md`

- **身份/格式/日期**：结构化逐文件诊断 + 竞品/跨学科报告（11 章、9 张表、19 组一手锚点、30 余条外部来源）。对象为 `KLJyouth1/KLJyouth-office-Modle` **HEAD 5485e73（2026-10-20，304 文件，约 505.16 MB）**；图路径 `dr:20261213-marguerite` 提示写作约 **2026-12-13**（推断）。
- **要点 1（身份纠正，最重要）**：该仓库**不是 Marguerite 工作台**，而是它的配套本地决策模型仓 **OmniPilot**（`__init__.py` 包名 OmniPilot、版本 0.1.0；README 自述「Marguerite 工作台的配套本地决策模型」）（摘要 L7、L41-42）。官网的 607 RPC、22 CLI 路由、0 端口、16 守卫、四道护栏、7 层记忆、四端七语言在该仓库 304 文件中**没有一个实现文件**；工作台代码在另一仓（未能取得）。因此上一版把这些算作「证据弱」是口径错误，**有些数字不是假，而是不在本仓**（L7、L42）。
- **要点 2（上版声明逐条修正）**：C02 本仓 CLI 实为 13 个子命令；C03 本仓 `webchat.py` 另开 `127.0.0.1:8765`；C04 本仓守卫是正则+计数；C06 本仓记忆为 3 层（working/episodic/profile）+关键词计数打分，无向量/特征哈希；C01/C05/C07/C08/C09/C10 仍属跨仓未核（表 1，L27-40）。
- **要点 3（已证实的高危缺陷 R1–R12）**：
  - R1（阻断）：`webchat.py:205-274` 127.0.0.1:8765 无鉴权、无 Origin/Host/CSRF，POST `/api/chat` 直驱 Agent，工具 `code_run` 走 `powershell -NoProfile -Command`、`code_python` exec/eval、`file_write` 可写任意相对路径（L60、L75-77、L175-177）。未做红队实机复现，作者标「合理怀疑/推断」。
  - R2（阻断）：已发布决策模型低于随机：routing 0.263、directed_routing 0.178（六选一随机 0.167）、nli_score 0.087（三选一随机 0.333）、grounded 0.100；未微调基座 nli_score 0.338、nli_mnli 0.229；根因①修复代码已在 `train/qlora.py`，但 15/15b/16/16b/16c/16d/17 七代适配器与已发布 V0.17-C 全是修复前产物（L81、L149）。V0.17-C 仍待 V0.18 重训复评。
  - R3：tools/code.py、system.py 无路径白名单、无高风险确认（L135）。
  - R4（既成事实）：`data/personal_profile.json` 的 fact 库已含失败 trace（如 weight 0.175/hits 25、weight 0.26425/hits 14），写入前未判 `episode.ok`，违反 roadmap 自己写的「外部记忆不校验会变幻觉放大器」（L90-92）。
  - R5：`tools/browser.py:90-100` 带 `--no-sandbox`、`--disable-features=IsolateOrigins,site-per-process` 并抹除 webdriver/伪造 UA；R6 无 LFS、无签名/attestation/SBOM，仅 SHA256SUMS；R7 官网口径断层；R8 正则守卫只查助手输出、不查工具返回的间接提示注入；R9 稀疏专家/主动求知仅测试可达；R10 adapter 卡片全占位且 `adapter_config.json` 含 `E:\hf_cache` 等本机绝对路径；R11 research HTML 引文未逐条核；R12 webchat 单锁串行、无取消（L64-71、L96、L133-135）。
- **要点 4（工程诚实度，反向结论）**：`eval/decision_eval.py` 自带 majority_baseline、degenerate（≥95% 判退化）、letter_ok、失败计入错误；图表脚本把低于随机（chance-0.02）画红条并自动脚注；五份中文文档（架构与思路、工程日志、本次工作记录、V0.17 发布说明、评测报告）明确写「未验证」「被否假设」「历史报告不可比」；docs/research 两份 HTML 排版、字体本地化、sticky 表头、打印样式达专业水准（L9、L23、L96、L159-163、L205-221）。作者建议把「诚实自曝」变成可信度资产。
- **要点 5（设计专项）**：docs/research 两个页面共用一套设计系统（CSS 变量、语义徽章 .ok/.cond/.no/.theory、Bricolage Grotesque/Instrument Sans/JetBrains Mono 本地字体、mermaid+echarts 本地化）；问题：约 3.6 MB 本地 JS 换几张静态图（建议预渲染 SVG，首屏 <300KB）；无 skip link、无 :focus-visible、未包 prefers-reduced-motion、SVG 图表无文本替代（L209-221）。webchat 无流式/中止/aria-live，自动多步工具执行属 WCAG 2.2 SC 2.2.2 未提供暂停/停止问题；建议状态栏常驻显示决策来源与置信度（低于 `_DECISION_MIN_CONF=0.35` 自动降级并明示）（L233-245、L261）。
- **要点 6（竞品矩阵与差异化）**：Ollama + Open WebUI + LangGraph + Tauri 已覆盖 80% 底座；Marguerite 真正差异是「字母 logprob 的 prefill-only 决策层」+「4GB 端训练—量化—评测闭环」+「证据可核」，但当前分数让差异化不成立；建议不做红海聊天 UI，而定义「可信度界面」（confidence/provenance/permission/cost 四件套）（L287-325）。
- **要点 7（P0–P3 修订与整改）**：对上一版修订：P0-1 扩大为 webchat 8765+工作台 18790；P0-2 工具执行隔离；P0-3 提示注入改为隔离优先；P0-4 模型能力升最高优先；P0-5 记忆写入修；P0-6 供应链维持；P0-7/8 降为跨仓待核；P0-9 许可升级（表 6，L331-346）。新整改表 F1–F8（webchat token/Origin、工具四级权限、高风险确认与审计、V0.18 重训、置信度回退、profile 写入门+历史清洗、撤销 PAT、browser 独立无凭据上下文）与 F9–F20（策略/发布/体验，L354-383）。
- **要点 8（数据/许可/未核）**：仓库 505.16 MB 中 21 个 safetensors（19 个 17,462,432 B + 2 个 8,676,008 B）与 7 份约 11.42 MB tokenizer 直接入库，无 LFS；adapter 卡片许可证为 `[More Information Needed]`，与版本说明「沿用同一许可（Apache-2.0）」不一致；训练数据来自 MASSIVE/CLINC150/GoEmotions/MNLI/VitaminC，发布说明自认商用前需逐项核对许可（L96、L165-169）；`docs/本次工作记录.md` 记录明文 GitHub PAT 曾暴露需撤销（L269、L470）；community「邪修」原帖未取得（L428-430）。
- **需求/决策**：外部审计建议 2 周内闭 F1–F8；验收口径必须可一条命令/一个测试判定（L384）。
- **需核实数字**：HEAD 5485e73、304 文件、505.16 MB、21 safetensors/7 tokenizer、V0.17 各任务分数、PAT 是否已撤销、各数据集许可、webchat 漏洞未做动态复现。

### 1.4 `evidence_index.md`

- **身份/格式/日期**：**KLJyouth-office-Modle 仓库逐文件证据索引**（Markdown 文件清单，非叙述报告），来源为 `git clone --depth 1 https://github.com/KLJyouth1/KLJyouth-office-Modle.git`，导出根 `/data/workspace/ev/tree/`。无写作日期；由逐文件报告可知 HEAD 为 5485e73（2026-10-20）（推断）。
- **要点 1（用途）**：为逐文件诊断报告提供 304 个文件的规模、行数、sha256 前缀与导出标记（full/head200/no），是证据附录，不表达结论（L1-5）。
- **要点 2（仓库结构）**：顶层有 `agent/loop.py` 870 行、`webchat.py` 275 行、`cli.py` 485 行、`decision/` 5 文件、`train/` 12 文件（decision_data.py 933 行、synth.py 843 行等）、`eval/` 3 文件、`knowledge/` 2、`perception/` 3、`personal/` 2、`resource/` 4、`runtime/llm.py` 345 行、`tools/` 8 文件、`tests/` 6 文件、`docs/` 32 文件。
- **要点 3（数据规模）**：`data/` 209 文件，含多代 omnipilot 适配器（15/15b/16/16b/16c/16d/17/sft）的 checkpoint、tokenizer、train_stats，以及 `data/datasets/decision_eval/` 15 个 jsonl、训练/验证集、demos、personal_profile.json、episodic.jsonl（L44-254）。
- **要点 4（设计/文档资产）**：`docs/research/` 含两份 HTML 与本地字体 7 个（68–115KB）、echarts 1,030,855 B、mermaid 2,571,900 B；中文文档 5 份（工程日志、本次工作记录、架构与思路、V0.17 发布说明、评测报告）；这是逐文件报告「设计水准高于产品界面」的证据来源（L264-297）。
- **要点 5（二进制入库）**：多处 `adapter_model.safetensors` 17,462,432 B（omnipilot_sft 为 8,676,008 B）与 `tokenizer.json` 约 11.4 MB 标为 binary/head200，证明未走 LFS（L48-213）。
- **要点 6（同名/重复）**：清单内存在多份字节相同的 README/config（同一 ckpt 复制），未做去重；与仓库直接提交多代 checkpoint 的事实一致。
- **需求/决策**：无（纯索引）。
- **问题/注意**：清单里的文件属于 **OmniPilot 配套模型仓**，不能当作 `D:\Downloads\Marguerite` 工作台仓库的清单；不能据此核 607 RPC/22 路由等官网声明。
- **需核实数字**：文件总数 304、目录文件统计与 SHA 前缀；与当前 GitHub 仓库是否仍一致。

### 1.5 `survey_evidence_index.md`

- **身份/格式/日期**：一手证据索引（Markdown 清单），桌面端开源生态调研；clone 时间 **2026-12-13**，均用 `git clone --depth 1 --no-checkout`，导出路径 `/data/workspace/survey/export/`（L1-3）。
- **要点 1**：收录 3 个仓库：`deepseek-ai/deepseek-harness`、`BruceLanLan/dsh-tier-router`、`ZhangZhangCo/dsh-tier-router`（L5、L94、L124）。
- **要点 2**：deepseek-harness HEAD `bb6cdc38265d7e445b9ae6e18ff025cc918a9b87`（2026-12-12，Merge PR #10360，release dsh-0.3.0-rc.1），**26,028 文件**；已导出 AGENTS.md、BENCHMARK、README、package.json、pnpm-workspace、docs/api-gateway.md、packages/* 共 70 余个关键 README（L5-92）。
- **要点 3**：BruceLanLan/dsh-tier-router HEAD `3950c75ca2d02de7ebf831cca747b51a381dfbdf`（2026-09-03，19 文件），含 agent-presets/tiered、client.js、lib/preset-sync.js、4 个测试文件（L94-122）。
- **要点 4**：ZhangZhangCo/dsh-tier-router HEAD `4c5ea01ca49a31c1f144a3e74e7d8bf2fb687e5c`（2026-09-22，0.6.0，31 文件），含 lib/classifier、jev、models-api、router、routing-cache、routing-state、vision 与 9 个测试、benchmarks/RESULTS.md（L124-165）。
- **要点 5**：仅列文件清单/提交信息/导出位置，**无功能结论、需求或建议**；相关分析应在同一批调研报告中，本文件只是可追溯证据索引。
- **要点 6**：导出路径是 Linux 沙盒路径（`/data/workspace/...`），不是本仓库路径；其中 dsh 0.3.0-rc.1 与本机 DSH 0.2.2-rc.5（见全面审计 L10293）存在版本差。
- **需求/决策**：无。
- **问题**：除日期外缺少分支/文件哈希/许可证说明，需回源核对。
- **需核实数字**：三个 HEAD 哈希、文件数 26,028/19/31、版本 dsh-0.3.0-rc.1 与 0.6.0。

### 1.6 `_mq_gate_table.md`

- **身份/格式/日期**：只有一张 Markdown 表，列「阶段 | 检查项 | 状态 | 读数」，**共 69 项检查全部「通过」**：阶段 A 3 项、阶段 B 47 项、阶段 C 19 项（L1-71）。**无标题、无日期、无 commit、无工作树脏状态**，不能从文件本身判断属于哪次运行。
- **要点 1（阶段 A）**：提交一致性审计 17s、许可通道指纹与反例 0s、门禁覆盖审计 0s（L3-5）。
- **要点 2（阶段 B 静态门禁 47 项）**：质量守恒、接线声明、标定协议、多租户 DDL、E 盘构建盘弃用、硬编码门禁（59s）、墙钟断言、全称断言、MCP 诚实性、LFS 模型清单、文档质量、CLI 漂移、RPC/事件契约（9s）、接线审计 31s、四端版本一致、密钥扫描 81s、文档链接、能力声明/机制宣称/台账、功能回归、设置页开关、硬声明合同、门禁强度、设计权威、文档规模、技能清单、README 事实、闸门调度项数、动作类 RPC 证据、批处理解析、断言强度、掩码残留、页面预算、假数据、许可证、设计令牌、webui/gui lockfile、依赖审计、gui 无前端源码/壳架构、workbench 版本一致、专家自洽、改动归属等（L6-52）。
- **要点 3（阶段 C 构建与测试 19 项）**：core 单测 606s、core 集成（6 组）189s、CLI 构建 173s、clippy L3 144s、pyengine 23/174/290s、workbench 4s、server 213s、webui 类型+静默失败 43s、webui 单测 67s、基线对账（E2E 111/0/0/2，**17 个 spec 文件仍在待修复清单**）、gui 壳编译 78s、全量构建 226s、安装包构建前资源卫生 6s、发布构建 1270s、渠道标记、构建后资源卫生 10s、侧车启动冒烟 8s（L53-71）。
- **要点 4（含义）**：这看起来是一份「发布级 / 含 cargo tauri build 的完整门禁」通过快照，可作历史参考；但检查项数（69）与 AGENTS.md 的 73 项、全面审计的 68/72 项均不一致，且未标模式（看起来含 `--release`）。
- **要点 5（异常/待核）**：所有静态门禁都通过，却仍有「17 个 spec 文件待修复」与「测试基线只做 lower-bound」这一既往弱点；未给每项日志路径/退出码原始证据。
- **需求/决策**：无。
- **问题**：无日期/无 commit 是最大问题。本次只读核对到当前 `artifacts/verify-stamp.json` 是 `mode=server`、head 55c28b78、worktree_dirty 2120、pass 1/fail 1，说明当前戳记与这张「全通过」表**不属同一次/同一状态**。
- **需核实数字**：69 项是否覆盖当前 73 项；所有耗时与通过状态；E2E 111、17 个待修复 spec；sidecar 冒烟。

### 1.7 `marguerite-windows-checklist.md`

- **身份/格式/日期**：Windows 本地运行清单/出包手册（Markdown 勾选清单 + 附录 A–D），**2026-11-30 整理**；执行环境：Noah 的 Windows 机器 `D:\Downloads\Marguerite`、分支 `muse-bridge`（不要动 `master`）（L1-8、L82-83）。
- **要点 1（前置）**：验证前先备份并确认 2026-11-29 那批本地未提交并行工作（不在 GitHub 上）；切到 `muse-bridge` 拉最新，不在旧提交上跑（L10-15）。
- **要点 2（前端与官网验证）**：`npm run typecheck` 覆盖 ModesView 接线与 McpCatalog；`ModesView.test.ts` 预期 11 通过；`src/components/marguerite/`（娃娃、视频画布 22/22、编程+办公 10/10、ModesView 11）；McpCatalog 7 + McpView 6 = 13 通过，并确认拆出 `mcpCatalogData.ts` 后 typecheck 0 报错；架构守卫（路由/导航）；官网 `scripts/verify.sh --website`、链接检查、本地静态服务器预览（开屏视频、三支宣传视频轮播、页脚雏菊、登录提交、仪表盘 401/空态/计数）（L17-41）。
- **要点 3（全量门禁）**：`scripts/verify.sh --clean --release` 约 65 分钟；参考 2026-11-29 本机 release gate run4 为 70/70，但本次改动后必须重跑，不得用旧 70/70（L43-48）。
- **要点 4（交付物）**：桌面端安装包按附录 A 出包、签名，参考桌面 0.2.25，之前本机约 500 MB 签名包；App 安装包按附录 B（工作台 1.1.0；Android App 1.1.0/1.2.0 在仓库内找不到构建配置）；交付必须同时提供下载链接（L50-59、附录 C L242-262）。
- **要点 5（附录 A 桌面出包）**：版本单一来源 `core/Cargo.toml`（0.2.25），`webui/package.json`、`tauri.conf.json`、`gui/src-tauri/Cargo.toml` 同步；工具链锁 `1.95.0-x86_64-pc-windows-msvc`（非 gnu）、Node ≥22.12.0、Python（pyengine 需 3.12+Cython+MSVC）、MSVC BuildTools、.NET SDK（net48 安装器）、WiX（可 `MARGUERITE_NO_MSI=1`）、Git LFS、目标盘非 C 且 ≥30 GB（默认 `D:\cargo-target`，2026-11-12 曾 D 盘写满把源码截断为 0 字节）、离线 WebView2 已内嵌（L87-110）。主路径 `scripts\package_full.cmd public`（只允许 public；7 步：安全门/行尾/债务棘轮/清理/同步资源/LFS+wallclock+MCP 诚实/原生 .pyd/资源卫生/版本戳/cargo tauri build --features public/复扫）；轻量 `package_app.cmd public` 仅用于非正式（L122-160）。安装器壳 `installer\build.ps1 -Configuration Release -Channel public` 产出 `deliverables\Marguerite-Setup-<版本>\`（L162-177）。签名：仓库无 signtool 命令，MSI/NSIS/Setup/Downloader 签名证书与命令待确认；自动更新签名用 `TAURI_SIGNING_PRIVATE_KEY` / `..._PASSWORD`，更新端点 `https://github.com/KLJyouth1/Marguerite-Releases/releases/latest/download/latest.json`；未签名可先出包验证但正式交付前必须签名（L179-194）。发布到 `KLJyouth1/Marguerite-Releases`（内测 `Marguerite-Insider`）（L196-201）。
- **要点 6（附录 B 工作台）**：`workbench/VERSION`=1.1.0（三处同步，由 `check_version_sync.py` 强制）；`check_version_sync.py` → 前端 `npm run build` → `package_workbench.py`（5 步，产物 `workbench\dist\Marguerite_Workbench_1.1.0.zip`，`start.bat` 在 `http://127.0.0.1:8011`）；可选 `verify.sh --workbench`（71 离线用例）；Android/iOS 仅 `brand/app/{android,ios}` 图标，无 Gradle/Xcode 工程，Android App 源码待 Noah 指认，**不要编造 Gradle 命令**（L203-240）。
- **要点 7（附录 C/D）**：出包后核对 MSI/NSIS 安装启动（主窗口 1280×820）、Setup/Downloader 版本与 SHA256、ModesView 三路由（/modes、/modes/coding、/modes/office）、McpView 第 ⑤ 分区（待核实项禁用、请求授权仅提示）、官网链接、自动更新、工作台 zip、交付物+下载链接（L242-262）。待确认 5 项：签名命令与证书、Android 源码与构建命令、iOS 是否出包、签名密钥环境变量、WiX/`MARGUERITE_NO_MSI`（L264-272）。
- **要点 8（明确不在清单）**：黑色小屋官网未找到；模型请求转发/指纹混淆未实现只记待定；预置 MCP 12 项待核实已明确不预置，上线前逐项重核；沙箱实测（滴滴、麦当劳授权链路）另行安排（L61-68）。
- **需求/决策**：Noah 要求本地验证不纠结，但 Windows 本地要跑的写成清单，最后与 App、桌面安装包一起交付并附下载链接（L3-5、L201）。
- **问题/已过期**：当前工作树已出现 `mobile/android/gradlew`、`build.gradle`、`settings.gradle`（本次只读核对存在），与本清单 B2「仓库内没有 Gradle 工程」不一致，需要核实是 11-30 之后新增还是分支差异；当前 `core/Cargo.toml` 仍 0.2.25、`workbench/VERSION` 仍 1.1.0，而 DIGEST 的官网下载页链接却写 v1.0.0/APK 2.0.0，版本口径需统一。清单本身全程未执行（待办状态）。
- **需核实数字**：ModesView 11、视频画布 22/22、编程+办公 10/10、Mcp 13、70/70 旧基线、桌面 0.2.25、工作台 1.1.0、约 500 MB、目标盘 ≥30 GB、约 65 分钟、工作台 71 用例、1280×820、:8011。

### 1.8 `DIGEST (3).md`

- **身份/格式/日期**：**Marguerite 三天归档 DIGEST（2026-12-07 至 2026-12-09）**，编写 **2026-12-09 14:41 CST**，含 12-09 14:44/14:58/15:04/15:06/16:39 与 12-10 00:11 追加更新（L1-8、L694-835）。来源：`~/MEMORY.md`、三日记忆、网站审计报告（2026-12-08 22:26–22:40 实测）、赚钱清单、Twilio 比赛材料、移植方案。格式：决策表、里程碑、待办、隔日/周文件清单、改进建议 A/D/W 编号清单、未核实汇总、后续更新。
- **要点 1（身份/口径纠正）**：12-07 初定学校为台湾国立澎湖科技大学，**12-08 被 Noah 纠正作废，实际为桂林信息科技学院**（广西桂林，民办本科，原桂林电子科技大学信息科技学院）；基于澎湖的 Google 学生免费、SheerID 台湾申述、Outlier 本人接单、Kiro 学生档全部不通（L18-21）。GitHub App 定名 **Marguerite Agent**（slug `marguerite-agent`，App ID 6098140，Logo 用菊花图）（L22）。
- **要点 2（网站审计与修复）**：12-08 官网全流程审计覆盖 **17 个前台页面 + 管理后台 32 个分区**，P0 四项：唯一已上架模型 Marguerite M Lite 无上游渠道且密钥库未启用；邮箱验证链路疑似失效（发送记录 0、模板变量校验失败）；微信支付未接通（AppID 与管理员账号名相同，定性为真存错）；GitHub 集成保存 500（根因服务器缺 `GW_SECRET_KEY`，已补并重启，configured=true，installation 190489819 active）（L55-58、L577-593）。第二轮修复：邮箱 465 改 SMTP_SSL、投递留痕、找回口令模板映射 bug（自测 35/35）；首页「约 3 万亿 token」改「约 400 亿 token（估算）」，删无来源「5 个大仓库/约 2000 个版本」；登录闪烁、导航悬停关闭、开屏跳过延迟已修；示例占位值清理（L61、L583-599）。注意：部署后验证未做（真实 SMTP 投递、真网关调用、真实小额支付等仍未验证，L108、L583-588）。
- **要点 3（超脑与服务器移植）**：超脑 Phase1+2 完成（7 路、64 文件暂存、扩展 zip、WAF 影子 14 天/误报率<0.1%/请求≥1 万次且 Noah 审批才切 enforce、扩展自托管 zip、告警邮件、证据热数据 180 天）；服务器真实结构 `/opt/marguerite-server`、systemd `marguerite-site.service` 端口 **18800**、MySQL；服务器 `main` 与 `origin/muse-bridge` 无共同祖先、差异 **13,549 文件**，直接合并会并存两套服务端，改走选择性移植（89 文件：新增 28、两边都有 16、其他 45）（L56、L60、L68-73）。第 1 阶段 28 文件 + main.py +68/-0（969→1037 行），超脑 95 通过/11 失败；第 2 阶段 16 个 diverged 文件逐段合、路由数 77、健康 200、全量 106/106、11 个失败测试清零（仅改测试文件加 dependency_overrides，未动产品代码）；第 3 阶段网站 17 文件只部署 4 个与桥基底一致文件，其余 13 个因线上更新未覆盖，其中 admin 三页（finance/guardian/settings）恢复并同步到后端 `app/admin_static/`，其余 10 页是 590 字节跳转页（打开即跳 `/account/`），桥上也无真实版本（L70-77、L95-97）。合并推送提交 `63f94810`（父 55c28b78）实推 89 文件，5 张扩展图标 PNG 未推（L67）。
- **要点 4（遗留缺陷/资产审计）**：`superbrain_router` 重复挂载 2 次待清；`ApiError` 未转 HTTPException（真实鉴权失败返回 500，测试用替身绕过，须 Noah 定）；`multitenant/postgres_verify.py` 在服务器被删意图待确认；`nav.js` 大菜单第一次点不开（12-09 部署后复现，未修）；三表单（ICP 备案、页脚联系方式、代码签名）在后台管理台 `admin.js`「内容与站点」区（不是网站 settings.html）；`/var/www/marguerite` 线上比桥新（pro.html 线上多 512 行、index.html 有 12-07 文案与 notion.css 引用），须逐文件三方合并不得硬覆盖（L75-77、L96-97、L108-110、L612-615）。
- **要点 5（官网 UI/UX 只读验收 12-09 15:04–15:08）**：8 条问题：① 导航 mega-menu 首点不展开/P1 已知；② 公网 `/api/site-info`、`/api/version` 返回 nginx 404（P0，说明 nginx 未代理到后端 18800，三表单/页脚取不到数据）；③ `/api/health` version 读数矛盾（QA 称 unknown，Muse 15:09 复核 1.0.0、smtp 就绪）；④ `/download.html` 文件大小三处自相矛盾（顶部约 500 MB/523,799,843 字节；NSIS 502MB/487.1MiB；MSI 500MB/485.7MiB；任务简报另称 exe 505MB、msi 596MB）；⑤ `/mcp.html` 无雏菊 logo、橙白品牌与全站蓝白不一致、页脚简陋；⑥ MCP 配置示例用 `https://<你的官网域名>` 占位域名非 `marguerite.gxggm.com`；⑦ H1 在 1541px 下断词；⑧ 键盘焦点轮廓极淡；另有「我的开发故事」区块未在 DOM 找到（P3 待确认）。未覆盖：390/768/1024/1440/1920 响应式、精确对比度、reduced-motion、样式表源码、安装包下载 200/大小、splash 首访、管理后台、登录表单提交、桌面/APP（按 Noah 范围不测）（L731-778）。
- **要点 6（Mallow 形象与 State 视频返工）**：v1（30 个 mp4，取 `DollCompanion.vue` SVG 几何程序化渲染）与 v2（51MB，以 Muse 头像为基准静态图编辑+ffmpeg）均被 Noah 否决/作废；正确形象是封面/商业计划书里的 Mallow（奶油色圆娃娃、琥珀贝雷帽、琥珀围巾、弯笑眼、腮红，无耳机/笔记本）；v3 改用图生视频真动效，目标 24 态 × M/W=48 段，**截至 12-10 00:11 已完成 44/48**（242,193,782 B），余 4 段（惊讶、难过 × M/W）因 `video_daily_budget_exhausted` 429 额度用尽待次日补；已上服务器 44 段全部 HTTP 200 且字节一致；诚实声明：轻微角色漂移、表情循环内基本不变、部分交叉淡化双重轮廓、waiting-m 像打盹等（L694-713、L781-806、L821-835）。Twilio 比赛 Mallow Hotline 演示视频草稿已修杂音（16.9MB，不公开 https://www.youtube.com/watch?v=IJf_rg9p1DE），旧版 y7ZoALZrYTg 已删；最终提交须公开版+真实通话片段。
- **要点 7（改进建议 17 项 + 商业/合规）**：A1–A6（Mallow 视频接入、性别切换、模式换装、Hotline 联动、App 签名缺口、预置 MCP 能力缺口）；D1–D7（桌面桌宠视频接入、性别切换、Hotline 部署、视频杂音、扩展回传 localhost+一次性配对码、Windows 出包、右键菜单/ArkPanel 待 Noah 开工）；W1–W17（W1 上游模型渠道/W2 邮箱/W3 微信支付为 P0；W4 GitHub 集成、W5 数据口径、W6 导航、W8 10 个 diverged 文件合并、W9 admin 双轨收敛、W10 重复挂载/ApiError、W11 postgres_verify、W16 WAF 验收等）（L506-660）。商业决策：PayPal 收款路线；Twilio 比赛先做（$30,000，截止 2027-01-26，推广码 2026-12-20 前申请；提交材料 5 份已备）；公司主体已有对公账户；隐私/未成年人/协议等未在 DIGEST 展开。开源灵感计划书最终版三阶段 23 项，推荐先做 P0-1/2、P0-6/7、P1-3/1-6（L813-818）。
- **要点 8（待办与未核实）**：泄露的 GitHub token 2026-11-29 事件三天内仍未撤销；Windows 验证与出包未完成（桌面 0.2.25、工作台 1.1.0，无安装包）；微信支付 6 项商户值待 Noah 提供并真实小额试支付；真实 SMTP 投递未端到端验证；`01328b2` 未推上桥；域名/服务器真实 `MARGUERITE_ENV`/backup 状态未核；YouTube 草稿上传、Twilio 账号/推广码/美号等未核实（L681-690、L88-115）。
- **需求/决策**：Noah 授权 Muse 全流程体验官网并给建议/写提示词、授权 SSH 排查、扩大赚钱委托但报名/条款/收款/身份验证/客户沟通必须本人办理；所有改动合并一次推送、一张审批卡；GitHub App 权限提到最高（仓库 43 项中 39 读写、2 只读、1 管理；全部仓库安装）（L23-40、L717 附近）。
- **问题/自相矛盾**：首页 12-09 15:04 核查仍写「约 3 万亿 token」，但同一文档 12-08 已记录改成「约 400 亿 token（估算）」——要么缓存/部署未生效，要么核查时点抓的是旧页（L61 vs L743）；下载页版本链接 v1.0.0/APK 2.0.0 与清单 0.2.25/1.1.0、仓库无 Android 工程自相矛盾；「17 个前台页面+32 分区」与「/api/site-info 404」「/download.html 大小三口径」说明站端发布链未闭环；若干链接/截图/视频标注「仅 Muse 本地有」，不在归档内，需回源。
- **需核实数字**：17 页/32 分区、P0 4/P1 5/P2 6/P3 1、89 文件/13,549 差异、106/106 测试、77 路由、18800 端口、44/48 视频、242,193,782 B、400 亿 token、3 万亿 token、523,799,843 B、85 秒 vs 02:15、Twilio 2027-01-26 截止等。

---

## 2) 跨文档主题

### 2.1 能力：宣称与实现之间存在三层落差
1. **同一名称指向不同仓库/产品**：官网声明的「四端/607 RPC/22 CLI/16 守卫/7 层记忆/七语言」属 Marguerite 工作台；`Marguerite逐文件…` 实际审的是 OmniPilot 决策模型仓（3 层记忆、13 子命令、正则守卫），因此出现大量「同名不同物」的差异（per-file L7、L42、表 1）。`Marguerite项目全面审计.md` 审的才是本机工作台仓库，其中有 `core/src/gateway`、任务/调度/记忆/契约等实现。
2. **大量能力已声明但未接线**：视频生成（仅图像包，无脚本/音频/剪辑执行器，导出未接）、设备控制（14 命令未注册进 lib.rs、审批存储未接、面板未挂载）、MCP keyring/OAuth（四命令返回 `MCP_KEYRING_NOT_WIRED`）、Guardian Anthropic/Gemini 适配器未实现、Docker 仅探测 `supported=false`、财务勾稽 C4–C8/C10 因表未建 SKIP、协作方舟五包全 declared（全面审计 L1224-1236）。这些多数有诚实错误码（`NO_EXECUTOR`/`NOT_WIRED`/`NOT_CONNECTED`）但用户入口已出现在 UI/官网。
3. **真实资产**：`webui` 多视图、`workbench`（1.1.0，FastAPI+React SPA，:8011）、`server`（多租户/市场/生态/超脑/Guardian/管理台）、`pyengine`、`mobile/android`（现已存在 Gradle 工程）、`gui`（Tauri 壳，加载 18790 控制台）、`skills/` 等；需要逐项核对这些是否与 `_mq_gate_table` 的 69 项通过一致。

### 2.2 设计：界面/文档设计水准高于产品信任设计
- 官网信息架构（01 产品/02 市场/03 控制台/04 规则 + FIELD INDEX）、跳过链接、ESC、暂停背景、口径标注获认可（internal L274-284）；docs/research 两份 HTML 与图表脚本被评「专业级」（per-file L209-225）；Mallow 形象经 v1→v2→v3 重做，v3 44/48 真动效（DIGEST L781-835）。
- 但官网「证据区」只是说明/指引而非可复制命令+原始 JSON，数字雾（607/22/0/500MB/16/85s/56BPM/7 层…），顶栏登录/注册与本地优先叙事冲突（internal L286-310）；webchat 无流式/中止/aria-live、无置信度显示（per-file L233-245）；mcp.html 品牌与页脚不一致、占位域名、H1 断词、焦点轮廓淡、下载页大小自相矛盾（DIGEST L745-754）。
- 设计资产可复用：语义徽章 .badge.ok/.cond/.no、sticky 表头、本地字体/离线 JS（但 3.6MB JS 是性能反例）、Mallow 状态机 400ms 交叉淡化。

### 2.3 审计：核心风险高度收敛于「信任边界、权限与证据链」
- **本机/回环 RPC 与本地控制面**：internal 点名 18790 无鉴权/Origin/Host/一次性 token 风险；per-file 证实 OmniPilot `webchat.py` 8765 无鉴权可直驱 PowerShell；全面审计证实 `plugins/mcp_launch` stdin 写无超时+全局锁、队列/调度无界等长期运行缺陷；device_control/浏览器工具无确认、browser 关沙箱/site-per-process（per-file R1/R3/R5）。
- **服务端鉴权/计费/多租户**：market 匿名下单邮箱未验证→`buyer_token` 跨订单；生态钱包缺 owner/admin；`MARGUERITE_ENV` 默认空导致 sandbox 支付发许可；忘记密码枚举邮箱+无冷却（后已修）；健康检查只看 SELECT 1（全面审计 L3391-3456）。
- **模型/记忆/提示注入**：OmniPilot 决策模型低于随机且已发布产物带根因；`personal_profile.json` 被失败 trace 污染；输出侧正则守卫对工具返回注入无效（per-file R2/R4/R8）。
- **供应链/发布**：无 LFS、无签名/SBOM/SLSA、只 SHA256SUMS；桌面安装包未签名、自动更新密钥环境变量未核；update 签名≠Authenticode（internal L144、L203-209；per-file R6/R10）。
- **证据生产本身的风险**：`verify-stamp` 被局部运行覆盖；`audit-wiring` 基线被手工放宽 7→10；红测被删而非实现（memory.lifecycle）；`audit-wiring --selftest` 未调用生产 `ratchet()` 抓不到基线放宽；长期运行若干修复是定向测试/部分测试，不是全量；早期子代理报告的 12 条代码片段被作者显式降级为「猜测，不采用」（全面审计 L233、L23161、L24936、L25397）。
- **测试缺口**：OmniPilot 测试不把模型概率质量纳入断言（低于随机模型可全绿发布）；webui E2E 有 17 个 spec 待修但基线只判 lower-bound；全面审计 72 项门禁仍有 `new=5` CSS 硬编码与 change-ownership 失效（他人 WIP）收尾未清。

### 2.4 商业/合规：本地优先与收费/市场/UGC/金融的边界未设计
- **定位冲突**：本地优先 vs 账户/五档订阅/市场/游戏/UGC 八条产品线（internal）；建议砍主干、市场只上官方签名技能、UGC 只做官方策展、股票降为本地回测（internal L165、L56、L239）。
- **计量与计费**：约 400 亿 token（300–600 亿估算）与 Token 包/订阅同屏，无逐请求账本/provider 对账/离线上限/退款路径（internal L9、L241-248）；DIGEST 还发现首页 3 万亿→400 亿改口径、下载页大小矛盾（L61、L750）。
- **金融 MCP**：行情再分发许可（把数据喂第三方模型）、投顾边界（禁确定性措辞/固定免责/不采持仓/不下单）、回测披露、MCP 端点鉴权限流（internal L223-233）。
- **UGC/未成年人/版权**：游戏/作品/三维墙/创作者交付涉及审核、通知—删除、实名、未成年人禁交易、AI 生成标识、素材来源（internal L235-239）。
- **开源与许可**：MIT 核心+商业档在 MIT 下合法，但须讲清 MIT 目录、闭源组件独立、SBOM、商标（internal L173-177、L332）；OmniPilot adapter 卡片许可证占位符、数据商用许可链断、明文 PAT 待撤销（per-file L165-169、L269）。
- **商业运营**：网站 P0（上游通道、邮箱验证、微信支付、GitHub 集成）与合规主体/协议执行能力（订单/退款/删除/举报/页脚法务主体）未闭环（DIGEST L577-593；internal L268、L352）；Twilio/PayPal 等赚钱线有明确硬截止（DIGEST L78、L553、L99）。

### 2.5 工程流程：铁律与现实的张力
- 铁律：`bash scripts/verify.sh --clean --all` 全绿（每条 PASS + exit 0）才算完成，SKIP 不算通过（AGENTS.md `8，且 `_mq_gate_table` 自称全通过但无日期/commit，不能单独作完成声明）。
- 现实：多会话并行同一工作树，dirty 从 1001 波动到 2120，锁竞争与运行被覆盖；门禁从 58/9 → 64/4 → 68/68（并行会话）→ 70/2（他人 WIP）→ 72 项；修复多采用「红→绿」定向测试并追加回归，但常未跑 `--clean --all`；`--release` 含 `cargo tauri build` 约 1270s（`_mq_gate_table` L68）。
- 流程改进已落地：commit 一致性/门禁覆盖/治理七守卫、棘轮基线只收紧不放宽、新增 build-disk/worktree-debt/cmd-line-endings/film-continuity、动作类 RPC 证据、墙钟断言、全称断言、MCP 诚实性、design authority、change ownership 等；但检查项数在 AGENTS（73）、`_mq_gate_table`（69）、审计（68→72）之间尚未统一，台账单一真源（`scripts/gate-facts.json`）仍是风险。
- 文档/知识：`artifacts/` 被 gitignore 却仍有文档引用（AGENTS 已指出 2 处死链）；DIGEST 中大量文件仅 Muse 本地有；审计报告里外部链接（图/PDF）依赖腾讯云签名 URL，可能过期。

---

## 3) 文档之间的冲突与版本演进（旧结论被新文档覆盖）

1. **仓库身份冲突（最高优先级）**
   - `Marguerite项目内部诊断…`（约 12-13）与 `Marguerite逐文件…`（约 12-13）引用的公开仓库是 `KLJyouth1/KLJyouth-office-Modle`；`evidence_index.md` 也是该仓库清单。逐文件报告已明确：该仓库是 **OmniPilot 决策模型仓**，不是 Marguerite 工作台；工作台 607 RPC/22 路由/16 守卫/7 层记忆/四端七语言「在本仓 304 文件中无一实现文件」。
   - `Marguerite项目全面审计.md` 与 `marguerite-windows-checklist.md` 对象才是本机 `D:\Downloads\Marguerite` 工作台仓库（Rust 引擎/Tauri 壳/Vue 控制台/workbench/server/pyengine 等）。
   - **结论**：内部诊断对 C01–C10 的「都不可核」判断部分源于拿错了仓库；逐文件报告修正 C02/C03/C04/C06 为「同名不同物」；但工作台仓库的 607 等数字仍未由这两份报告核清（全面审计中 `audit-wiring` 读到的 declared 是 599/600，不是 607）。
2. **首页声明数字的演进与矛盾**
   - 607 RPC：官网（内部诊断 L74）vs 全面审计 `audit-wiring` declared 599（12-06）/600（12-07）（L23151、L28373）——需以 `core/src/gateway/protocol.rs` 实数为准。
   - 22 CLI 路由 vs OmniPilot `cli.py` 13 子命令（逐文件表 1）；16 道守卫 vs 全面审计阶段 B 47 项静态检查/72 项总门禁；7 层记忆 vs OmniPilot 3 层；0 端口 vs OmniPilot webchat 8765；85 秒 vs 官网播放器 02:15（DIGEST W7）。
   - Token：3 万亿（旧首页）→400 亿（估算，12-08 已改，DIGEST L61）→但 12-09 15:04 核查时首页仍见 3 万亿（DIGEST L743），说明至少存在缓存/部署不一致或记录矛盾。
   - 版本：桌面 0.2.25 / 工作台 1.1.0（清单与当前仓库）vs 官网下载页 v1.0.0 安装包、APK 2.0.0（DIGEST L762）；且 500MB/487.1MiB/502MB/505MB/596MB 多口径冲突（DIGEST L750）。
   - 仓库文件：清单称 Android 无 Gradle/Xcode 工程（11-30，muse-bridge），当前工作树存在 `mobile/android/gradlew`、`build.gradle`、`settings.gradle`（本次只读核对），需核实新增时点/分支。
3. **审计结论的版本演进**
   - 内部诊断（旧）：证据弱 → 逐文件（新）：证据结构重写，4 类一手缺陷（模型低于随机、webchat 无鉴权直驱 exec、记忆污染、供应链无签名），P0 映射更新，P0-7/8 降为跨仓待核但不关闭。**逐文件报告覆盖内部诊断的仓库事实与 P0 细分**，但其对象仍是 OmniPilot 仓，不能直接当作本机工作台缺陷清单。
   - 全面审计（12-04→12-07）：早期子代理给的 `StudioView 路由缺失`、`ChatView WebSocket 泄漏`、`McpView 按钮未绑定` 等 12 条代码片段，作者随即声明「多数只是看了目录后的猜测，不形成调用链，不作为问题上报」并改用全码复核（L233）；旧板 P-01「packs.execute 未实现」等被证伪（L1212、L1224）。
   - 门禁读数：11-29 70/70（清单参考，已明确不能复用）→12-04 58/9→12-06 website 10/10、--all 64/4→12-07 00:39 68/68→12-07 03:42 70/2（收尾未清）→当前 `artifacts/verify-stamp.json` 为 mode=server、pass 1/fail 1、dirty 2120（本次只读核对，非全量）→`_mq_gate_table` 69 项全通过但无日期，**不能判断其为最新**。
   - 修复状态演进：`memory.lifecycle.maintain` 一度实现存在但红测被删、后被重建（全面审计 L24936、L24944-24975）；`audit-wiring` 基线曾被人为放宽 7→10，后被还原为 7 并如实红（L23085-23124）；`long_running` 从只按条数（DEFAULT 500/50）补到 30 天时间窗（L23916-23918、L28378-28395）；忘记密码枚举/无限流从全面审计 P2-1 到后文修复（decoy 同形/429 限流，28105-28130）；但这些新增修复尚缺一次完整新鲜全绿。
   - DIGEST 内部修正：12-07 台湾学校口径作废（12-08 改桂林）；Mallow v1（SVG 扁平）作废、v2（Muse 头像 2D 静态变换）被否决、v3（封面 Mallow 真动效）继承（L694-713、L781-795）；服务器「合并」被改为「选择性移植」（L68-70）；admin 三页由「整合占位」恢复为独立页并同步后端（L35-37、L76）。
   - `marguerite-windows-checklist.md` 的 11-30 状态已被后续十二月工作部分覆盖：12-08/09 修了邮箱/支付仓库侧/首页口径（未部署验证）；12-09 部署了部分网站；但清单要求的 Windows 全量验证、出包签名、下载链接、Android 源码位置截至 DIGEST 12-09 仍未完成（DIGEST L108-115、L530）。

---

## 4) 与当前仓库的对接点

> 以下对照均为本次只读 Test-Path/目录核对（2026-12-16），用于把文档里的路径落到当前工作树；未修改任何文件、未运行门禁。

- **审计/修复提到的核心 Rust 文件**：`core/src/gateway/{protocol.rs,methods.rs,queue_rpc.rs,server.rs,plugins_mcp_rpc.rs,memory.rs,mcp.rs}`、`core/src/automation/{task_queue.rs,long_running.rs}`、`core/src/schedule/{mod.rs,runner.rs}`、`core/src/codeintel/mod.rs`、`core/src/plugins/mcp_launch.rs`、`core/src/memory/{maintenance.rs,memstore.rs,curve.rs,retrieval.rs}`、`core/src/context/{session.rs,compaction.rs,spool.rs}`、`core/src/persistence/task_queue.rs`、`core/src/tools/builtin/{web.rs,web_search.rs,code_intel.rs}`、`core/src/cli/program.rs`、`core/src/brief/mod.rs`（均在审计中被引用）。
- **门禁/脚本/产物**：`scripts/verify.sh`、`scripts/audit-wiring.py`、`scripts/wiring-baseline.json`、`scripts/check-gate-facts.py`、`scripts/gate-facts.json`、`scripts/check-readme-claims.py`、`scripts/check-change-ownership.py`、`scripts/change-ownership.json`、`scripts/check-hardcoded-values.py`、`scripts/package_full.cmd`、`scripts/package_app.cmd`、`scripts/build-target.cmd`、`scripts/check-test-baselines.py`、`scripts/check-action-evidence.py`、`scripts/check-doc-claims` 家族……当前存在；`artifacts/verify-stamp.json` 存在且当前为 `mode=server`、`head=55c28b78`、`worktree_dirty=2120`、`pass=1/failed=1`。`artifacts/` 被 gitignore，不得作为已发布文档链接。
- **前端**：`webui/src/components/marguerite/{ModesView.test.ts,McpCatalog.test.ts}` 存在；`webui/src/components/settings/MemoryLayersPanel.vue`（审计写作 `components/settings`，不是 `components/memory`）存在；涉及 `webui/src/composables/{useMcpOAuth.ts,useDeviceControl.ts,useVideoGeneration.ts,useVideoExportHonesty.ts}`、`webui/src/composables/chat/useBriefState.ts`、`webui/src/views/{McpView.vue,StudioView.vue,ChatView.vue}`、`webui/src/capabilities/packs/ark.ts`、`webui/src/locales/{de,en,es,fr,ja,zh-Hans}.json`、`webui/src/components/shell/TopbarStatusBand.vue`、`webui/src/components/chat/SubagentCard.vue`（审计/报告引用；本次仅确认 MemoryLayersPanel 与 Modes/Mcp 测试文件路径）。
- **桌面壳/打包**：`gui/src-tauri/src/commands/mcp_oauth_keyring.rs`、`gui/src-tauri/src/device_control.rs`、`gui/src-tauri/src/tray_menu.rs`、`gui/src-tauri/tauri.conf.json`、`gui/src-tauri/Cargo.toml`、`gui/package.json`、`gui/src`（不得重现，已归档）、`installer/build.ps1`、`installer/Marguerite.Setup` / `Marguerite.Downloader`（.NET Framework 4.8）、`scripts/package_full.cmd`、`webui/dist`。
- **服务端/运营**：`server/app/{main.py,config.py,marketplace/{api.py,service.py},ecosystem/{api.py,service.py},multitenant/{api.py,auth.py,db.py,payments.py},guardian/{adapters.py,probe.py,selfcheck.py,agents.py,security_ops.py},superbrain/*,admin_static/*,finance_consistency.py,finance_api.py,site_info.py,relay.py}`、`server/tests/*`、`server/.env.example`、`deploy/baota/{DEPLOY.md,backup.sh,scripts/backup_db.py}`、`website/{index.html,download.html,login.html,account/,mcp.html,pro.html,docs.html,ecosystem.html,assets/nav/nav.js,assets/ecosystem/ecosystem.js,admin/*}`、`/var/www/marguerite`（线上服务器，不在本仓）、`/opt/marguerite-server`（服务器应用目录，端口 18800，MySQL）。
- **双引擎/工作台/移动端/技能**：`pyengine/src/opensquilla/gateway/{token_store.py,background_completion.py}`、`pyengine/tests/test_gateway/{test_auth_rate_limit.py,test_background_completion.py}`；`workbench/VERSION`（实测 1.1.0）、`workbench/packaging/{package_workbench.py,check_version_sync.py}`；`mobile/android`（存在 `gradlew`、`build.gradle`、`settings.gradle`，与 11-30 清单不一致）、`brand/app/{android,ios}`（图标资源）；`skills/`、`skills/codebuddy/`、`docs/agents/skills/`、`.trae/skills/`；`core/Cargo.toml` 版本 0.2.25、`LICENSE` 存在。
- **文档/归档**：`docs/design/open-problem-board-2026-11-30.json`、`docs/design/2026-12-03-memory-liveness-architecture.md`、`docs/design/2026-12-05-wish-mode-capability-roadmap.md`、`docs/openmotion-adapter.md`、`artifacts/parallel-coordination-20261206.md`、`audit/full-scan-2026-12-05/`、`audit/dialogue-page/`、`audit/md-remediation-2026-12-05/` 等（部分在审计中被引用）；`.stepcode/.marguerite/.trae/.zwork/.work/.zcode/.versions/.screenshots/.freebuff/.cargo` 等目录当前工作树存在（全面审计首轮用户要求核对）。
- **端口/端点**：本地桌面/Web 控制台回环 **18790**（`http://localhost:18790/control/`）；OmniPilot webchat **8765**（`127.0.0.1:8765`，非本仓）；服务器后端 **18800**（nginx 将 /admin 代理到 18800）；官网 `https://marguerite.gxggm.com`；更新端点 `https://github.com/KLJyouth1/Marguerite-Releases/releases/latest/download/latest.json`；工作台 `http://127.0.0.1:8011`；Ollama 本地 11434（OmniPilot 默认）；MySQL 服务器库（非 SQLite；本机/测试常为 SQLite）。
- **可直接对账的当前读数**：`core/Cargo.toml` version=0.2.25、`workbench/VERSION`=1.1.0、`artifacts/verify-stamp.json` mode=server/head=55c28b78/dirty=2120/1 pass 1 fail（截至 2026-12-16 读取）。

---

## 5) 建议的下一步（按「全仓审计收口 + 用户产品需求」价值排序，最多 8 条）

1. **先做审计口径收口（P0，1–2 天）**：建立一张「声明—仓库—文件/行—证据等级—归属（工作台 / OmniPilot / 官网服务器）」总表。明确 `Marguerite项目内部诊断…` 与 `Marguerite逐文件…` 审的是 OmniPilot 仓而非本工作台；把 607 RPC（vs 599/600）、22 CLI、16 守卫、7 层记忆、0 端口、400 亿 token、0.2.25/1.1.0/v1.0.0 等逐条钉死到当前代码或标「跨仓未核」。这是后续所有验收不再打架的前提。
2. **取得一份新鲜的 `--clean --all` 真绿证据并清掉当前红项**：当前 `verify-stamp.json` 是 `mode=server`、pass 1/fail 1（dirty 2120），`_mq_gate_table` 69 项全过无日期/commit，审计收尾的 70/2 仍挂他人 WIP（`admin-ds.css` 5 个硬编码 ms、`change-ownership.json` 里的已删 `ds-specimen.html`）。先冻结并行写入，统一检查项数（73 与 68/69/72 的台账差），再跑一次全量并按铁律记录；在此之前不宣称完成/全绿。
3. **关闭已证实的安全/权限缺陷（P0）**：按优先级修并补回归测试：工作台 18790 回环 RPC 的 Origin/Host 校验+一次性 token+危险方法二次确认；若 OmniPilot/webchat 8765 仍在运行范围，同等加鉴权/Origin/CSRF 与工具分级；修复市场匿名下单邮箱所有权/`buyer_token` 绑定、生态钱包组织角色校验、`MARGUERITE_ENV=production` 强制/默认安全、忘记密码同形响应+冷却（复核已修）、健康检查 schema/依赖就绪；并把 prompt-injection 防线从「只查输出正则」改为工具返回数据/指令分离与高危操作独立确认。
4. **修「证据 vs 数值」漂移，让官网/发布页可被独立复核**：统一版本单一来源（桌面 0.2.25、工作台 1.1.0、官网安装包 v1.0.0/APK 2.0.0 的口径），修正下载页 500/487.1/502/505/596 MB 矛盾、85 秒 vs 02:15、3 万亿 vs 400 亿 token 的口径与估算方法；证据区改成「一条命令+真实输出+commit+JSON」；补 `--clean --all` 戳记与工具版本。此项直接决定外部对「本地优先/可核」的信任。
5. **完成并验证用户已可见但未接线的产品能力**：优先处理 `memory.lifecycle.maintain`（已有实现，补 Rust 单测与设计文档 RPC 表）、`briefProfile.*` 消费方 UI（接 `useBriefState.ts` 的 `profileId`，否则 wiring 债务 7→10 永远红）、视频导出执行器/真实 provider 出图联调、设备控制注册与审批、MCP keyring/OAuth、Guardian 适配器、Docker 隔离、财务勾稽阶段 2/3、协作方舟五包；对无法近期完成的，保持现有 `NO_EXECUTOR`/`NOT_WIRED`/`NOT_CONNECTED` 显式拒绝，不做装饰性接通。
6. **发布链与供应链收口**：解决安装包签名（Authenticode 证书/命令待确认）、自动更新签名密钥环境变量与回滚策略、离线 WebView2 补丁 SLA/替代方案、SBOM/SLSA 与 LFS（OmniPilot 侧 21 个 safetensors/7 tokenizer 及 adapter 许可证）；清理工作树债（跟踪的 WAL/SHM、0 字节 `bench/tasks/01-refactor.json`、`tray_menu.rs` U+FFFD 已修项复核、`plugins_mcp_launch` 无超时写入等已修项确认）；把 Windows 清单重新对齐当前仓库（Android 已有 Gradle，核实 App 源码/出包）并按附录 A/B 出包+下载链接。
7. **补齐网站/UX 的可见问题（P1）**：修 nginx 未代理导致的 `/api/site-info`、`/api/version` 404；修导航 mega-menu 首点不展开；统一 `/mcp.html` 品牌/页脚与真实域名示例；修焦点轮廓；对 390/768/1024/1440/1920 响应式、对比度、reduced-motion 做真实验证；按内部诊断把首页从「数字雾」收敛为三数字+可自验入口+数据流向声明+`flow-manifest.json`，并补移动端重排与 SEO/OG；同时保留已通过的诚实文案/无障碍资产。
8. **商业/合规与运营事项定责定期**：拆分展示计量与逐请求计费账本并做 provider 对账；股票 MCP 逐数据源许可、投顾免责/措辞护栏/不采持仓/不下单/MCP 鉴权；UGC 先审后发、通知—删除、未成年人禁交易、AI 生成标识；明确 MIT 目录与闭源组件边界、法务/收款主体一致、协议与订单/退款/删除/举报执行能力同步；处理 DIGEST 未清事项（泄露 GitHub token 撤销、微信支付 6 项商户值+真实小额支付、真实 SMTP 端到端、上游模型渠道、`01328b2` 上桥、`superbrain_router` 重复挂载、`ApiError` 鉴权行为、postgres_verify 删除确认）；若 Twilio 比赛线仍在推进，单独盯 2026-12-20 推广码与 2027-01-26 提交硬截止。

---

### 证据边界与未核实声明

- 本摘要所有判断均来自上述 8 份文档本身（含文中引用的代码/日志行）及 2026-12-16 的只读路径/戳记核对；**未**在本轮重新运行任何测试或门禁，**未**核实外部链接、模型分数、服务器线上状态、云端部署与密钥配置。
- 文中「约 12-13」「HEAD 5485e73」等日期/哈希来自文档内图片路径与引用链，标为推断/文档内自述，需在收口时以实际 git 记录复核。
- 早期子代理的猜测、未动态复现的漏洞（webchat 跨源/DNS rebinding、MCP 管道阻塞等）在本报告中均保留「未确证」标注，不作为既成事实。
