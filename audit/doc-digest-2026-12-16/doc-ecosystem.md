# 文档消化摘要 · 生态 / 设计 / 研究报告（doc-ecosystem）

- 消化日期：2026-12-16；负责范围：指定的 16 份文档（每份在 D:/temp/docs-2026-12-16 中只存在一份，无同名不同哈希版本）。
- 方法：只读抽取标题、表格、结论段、待办/未核实段与关键数字；未改源码/测试/配置/README，未运行 cargo/npm/pytest/verify，未做 git 写操作。字节数为原文件大小。
- 引用格式：文档名/简写 + 标题/行号/日期。凡文档标注“未核实”或本文无法从文档内复核的，均写“未核实”。

## 0. 文档清单与简写

| 简写 | 文件名 | 大小(B) | 行数 | 身份/日期 |
|---|---|---:|---:|---|
| SEC | security-report.md | 600,757 | 3508 | 自动安全扫描结果表；无日期/commit |
| DSH | DSH-0.2.2升级与能力装配-20261205.md | 15,455 | 199 | 装配报告，2026-12-05（含 12-05 晚/12-06 追加） |
| HT | Hello Trae AI.md | 575,581 | 5435 | 对话导出，29 个用户轮次（内容日期 2026-11-27/28） |
| ECO | 开源桌面Agent生态深调研与Marguerite启示报告.md | 109,809 | 717 | 深调研报告（DSH HEAD 2026-12-12，无成文日期） |
| ECOS | 开源生态补充完善报告_本地Agent案例与插件管理差异及Marguerite改进方案.md | 93,947 | 621 | ECO 的增量补充（无成文日期，DSH HEAD 2026-12-12） |
| PLG | plugins_index.md | 58,443 | 1048 | DSH 插件导出文件清单（HEAD bb6cdc3） |
| PLAN | marguerite-oss-plan-2026-12-09.md | 46,355 | 424 | 落地计划书，2026-12-09 |
| X | x-freebies-and-oss-2026-12-09.md | 101,287 | 397 | 福利+开源调研，2026-12-09（含当晚补充） |
| ADV | free-model-advisor-plan-2026-12-10.md | 61,174 | 465 | 超脑免费顾问模型接入与维护计划，2026-12-10 |
| WX | wechat-vision-recharge-research-2026-12-10.md | 79,546 | 653 | 微信纯视觉点击+充值核验调研，2026-12-10 |
| E1 | evoflow-glassmorphism-higgsfield-2026-12-11.md | 106,593 | 630 | EvoFlow/玻璃拟态/Higgsfield 调研，核实 2026-12-12 |
| E2 | evoflow-supplement-kanana-lumo-codex-2026-12-11 - 副本.md | 124,050 | 656 | E1 补充篇，核实 2026-12-12 |
| E3 | evoflow-supplement-github-more-2026-12-11.md | 134,239 | 666 | 第三篇补充（20 个 GitHub 项目），核实 2026-12-12 |
| CMP | 2026-12-12-competitor-ui-survey - 副本 (2).md | 35,537 | 213 | 竞品桌面/App 视觉与能力台账，2026-12-12 |
| TT | tiktok-web-inspiration-2026-12-14.md | 33,687 | 281 | TikTok 网页设计灵感+四线计划，2026-12-14 |
| WB | 全工作台能力清单_与_Marguerite完善方案.md | 22,240 | 220 | 本机工作台/插件清点+完善方案，2026-12-15 14:55 |

---

## 1. 逐文档摘要

### 1.1 SEC · security-report.md（600,757 B，3508 行）
- **身份/格式**：只有一级标题“安全审查报告”+ 一张五列表格（严重度|规则|CWE|文件:行|说明），目标写作“.”，无扫描日期、commit、工具版本、范围/排除说明（L1-20）；格式像 DSH 的 dsh-code-security / secure_scan 导出，但未核实。
- **总量**：表格共 3501 行发现：critical 13、high 21、medium 3381、low 86（按行统计）。
- **规则分布**：SEC-304 高熵字符串 3282（占 93.7%）→ 落在 226 个不同文件；SEC-009 HTML 写入模式提示 93（说明自称“尚未证明未净化”）；SEC-206 Math.random 86；SEC-201 MD5/SHA1 13；SEC-301 明文密码 8；SEC-008 SQL 拼接 7；SEC-501 日志敏感变量 6；SEC-001 eval/new Function 4；SEC-303 私钥 1；SEC-305 .env 1。
- **路径分布**：artifacts 2888 行、.mimosa 498、.workbuddy-ai 89、.workbuddy 5、.design 4、.dumate 4、.zcode 3、.trae 3、.agent-teams 3、.screenshots 2、.zwork 1、.env 1；**本表未出现 core/ server/ webui/ gui/ tui/ pyengine/ mobile/ extensions/ skills/ scripts/ docs/ website/ installer/ 等产品目录的命中**。
- **critical/high 实体（34 行全部）**：4 条 eval 在 .screenshots/verify_destinations.mjs:19、.screenshots/verify_new_build.mjs:19、.workbuddy-ai/tmp/recover_en_from_bundle.cjs:73、.zcode/workflow-runs/...mjs:9；8 条明文密码在 artifacts/{account-order,admin-gate,admin-mobile,admin-plan,admin-view,admin-views}-audit.mjs；1 条私钥 artifacts/e2e-private-browser-results/.../loopback-preview-key.pem:1；high 含 .env:3 敏感配置、13 条弱哈希（.trae/specs、.workbuddy* memory、artifacts）、7 条 SQL 拼接在 artifacts 的 *inspect*.py。
- **问题/自相矛盾**：报告把被忽略的 artifacts/、工具缓存/.mimosa/.workbuddy 等与项目根混扫，95%+ 是存档/日志/构建副本噪声；按本表结果不能声称“产品代码 3501 个漏洞”，也不能反向声称“产品代码安全”（扫描范围本身不覆盖源码目录）。但 artifacts/ 内明文密码、私钥与根 .env 仍是真实泄露面，需核实是否含有效凭据、是否会被打包/提交。SEC-009 的说明已自认“模式提示”；SEC-304 含大量非密钥高熵串（未核实）。
- **需核实数字/事实**：扫描时间/commit/排除规则；.env 是否被 Git 跟踪；artifacts 中密码/私钥/令牌是否有效、是否需轮换；3501 行是否为完整报告（无截断标记）。

### 1.2 DSH · DSH-0.2.2升级与能力装配-20261205.md（15,455 B，199 行）
- **身份**：2026-12-05 装配报告，实例 http://127.0.0.1:4568（E:/DeepSeek/dsh-canary + dsh-home）；L3-5 记日期/结论。
- **升级事实**：@deepseek-ai/dsh 0.2.1-rc.5 → 0.2.2-rc.5；7 分钟 npm 安装，新增 68 包、变更 384 包；profile 组合条目 236 → 249；ArtCraft CLI 二进制保持 14；新增 13 个能力插件、6 个领域技能、作业契约由 15 节扩到 20 节（L11-18、28-75）。
- **13 插件**：codegraph 0.6.5、command-code-review 0.6.0、code-security 0.10.5（10 个 secure_* 工具）、test-autofix 0.1.3、oracle-gate 0.2.0、ui-ux-pro-max 1.5.0、web-clone 1.7.0、read-url 1.9.4、dialog-fence 0.15.2、better-debug 0.3.8、context 0.90.1、@jojonadam/dsh-opc-ops 0.1.1、plugin-health 3.3.0；联动链 codegraph→code-review→secure_*→run_tests→oracle_gate，设计侧 design_recommend/review→ArtCraft→截图/像素 diff（L28-46）。
- **6 技能**：backend-audit、security-audit、frontend-maintenance、design-taste、growth-marketing、site-replication，按需加载、目录 E:/DeepSeek/dsh-canary/dsh-home/skills/，rank 400；dsh headless 验证注入（L50-63）。
- **契约新增 16–20**：意图契约、专注力纪律（单一 in_progress、每 8–10 次工具调用回看账本）、能力路由、五类 DoD、把模型能力用满（L67-75）。
- **兼容/修复记录**：workbuddy-connect@0.7.9 peer 锁 0.2.1-rc.2，通过 allow-version 豁免；standard preset 整份覆盖导致新会话 404/加载失败，改为以官方 0.2.2 preset 为底只换 persona prefix（208 行契约），新增 sync-dsh-preset.js；模型提供方 100milionseek 协议由 anthropic-messages 改 openai-completions，补 contextWindow 198000 / maxTokens 32768；REA MCP 桥由 npx 残骸改本地预置（复制 189MB node_modules + WorkBuddy 自带 Node 22.23.4），tools/list 返回 255 工具，DSH 清洗 15 个 surrogate pattern（L111-196）。
- **需求/决策**：只保留 4568 单实例（4567 的 profiles/web 是空目录）；WorkBuddy Connect 停止维护，后续优先替换；社区插件均无 install/postinstall 脚本但仍以宿主权限运行，升级前用 plugin-health 体检（L138-144）。
- **问题/遗留**：WorkBuddy 豁免、REA 本地修补、preset 同步脚本都是宿主环境外手工状态，仓库/新机无对应固化；auto-review 实验层可能拖慢；首次对话多一次技能索引；browser 点“新会话”最终确认无法命令行代持（L126-134）。
- **需核实数字**：249 entries、45,716 B UI、255 REA 工具、208 行契约、14 craft、13/6 数量（均来自报告自述，未独立复核）。

### 1.3 HT · Hello Trae AI.md（575,581 B，5435 行）
- **身份/格式**：Workspace 为 D:/Downloads/Marguerite 的 Trae AI 对话导出；共 29 个 User 轮次，含 assistant 内部独白、工具检索片段、错误中断（4054/4028/3003/空流）；内容日期集中在 2026-11-27/28（L3、L982、L1019、L2436）。
- **用户核心需求（L19、L394）**：多智能体并行把桌面端所有“存在但未接线”模块接线；提升智能体完成度/专业度/严谨度/专注度；接入各家 SkillHub 与 MCP（明确提到滴滴、麦当劳）并提供入口/引导/链接；把 Skill 变成官网开源生态、现有与搜集到的 skills 聚合归类为一个内置 skill；把 stock-agent（C:/Users/Administrator/WorkBuddy/2026-11-26-22-17-41/stock-agent/desktop/src-tauri/target/release）做成官方 MCP 开放接入；官网本地存储，后续由管理员后台填 CDN/存储；开源分享的 3D/工作流/游戏/App 免费只放开源仓库地址，收费的收分成并入官方存储，可直接导入桌面工作台；手机 APP 既是项目助理又是生活助理（应用/文件/短信/通讯录/相册/MCP/邮箱+记忆+情绪价值+登录注册），首开流程像新 iPhone，参考 Today 和 iPhone DUO 并创新；其后多轮追加 UI 与设计评审要求（L394、L17121、L22961、L24841、L28761、L4498、L4643、L5371）。
- **已核对的现状（助手自述，部分有证据链接）**：stock-agent stdio MCP 声明 8 工具（get_kline 等）+ HTTP API + 5 个 Tauri 命令；WorkBuddy 用户目录 14 个顶层技能/应用缓存记录 24 技能名/MCP 343 个工具名，AutoClaw 用户目录 32 技能/安装包预装 77 技能（L457-463）；官网生态本地 API 端到端 18 passed；桌面导入只接受官方这一个聚合包，真实安装与重启回读一度被 Rust 编译阻断。
- **APP 事实**：早期只有手机配对网页 core/src/gateway/phone.html 与桌面入口 webui/src/views/SessionsView.vue（L722）；后续产出 Acceptance APK、Release 未签名 APK、Debug APK，无受控 keystore 签名的正式 APP（L4387）；用户批评“设计那么简单、功能那么少”，助手承认当时 APP 仅 MainActivity/WorkspaceActivity 两个 Java 页面、LinearLayout 拼装，确认路线改 Jetpack Compose + Material 3 Expressive（L4403-4405）。
- **工程机制产出**：计划续跑（压缩后恢复同计划 ID/步骤/待办）、scripts/plan_verify.py 阶段证据与 milestone 门禁（缺 core 证据时退出码 2 拦截）、记忆检索精度改进（45 条查询：注入精度 0.54125→0.64750，相关填充率 0.38222→0.39111，候选 P25 不变）、WPS→Android 进度联测 0/33/66/100%、PDF 容器校验等（L957 区域、L1204、L1732）。
- **打包/交付状态**：D 盘曾低于 30 GiB 门槛反复 BUILD-DISK REFUSE；工作树欠账阻断 package_channel；0.2.25 候选 NSIS/MSI 未签名（L2436、L3244、L3339；最终候选 MSI 615,900,206 B，早期记录 521,705,763/614,487,500 B）；无全绿 --clean --all 证据，助手明确“不声称正式发布”。
- **设计评审**：真实桌面实测 54 页面 + 10 弹层 + 5 窄屏（L5408）；发现导航 30+ 项平铺、英文调试文案、全站无账户/授权入口、工具调用 chip 点不开、Ctrl+K 只是任务搜索、设置 25 标签平铺、品牌资产（玛格丽特岛/公主/glitch 排版）埋在 Extras（L5409）；桌面 v2 设计稿 9 条改进、APP v2 六形态（iPhone Duo 折叠/鸿蒙万能卡片/Today 证据流），仅为设计稿、11 个演示按钮，待确认后写 spec（L5411-5427）。
- **矛盾/风险**：用户多轮要求“本轮不做任何测试/模拟”（如 L28761），与 AGENTS 铁律“无新鲜验证证据不得声称完成”冲突；助手多次以“静态核对/未运行”收口，交付存在未验证项。用户“一次落地全部”与实际多次阻塞、APP 缩水之间存在巨大差距；设计稿 ≠ 产品实现；部分数字/测试结果来自历史日志而非新鲜证据。
- **需核实数字**：技能/MCP 计数、18 passed、安装包大小/哈希/版本 0.2.25、6601 passed/8 failed/39 ignored 等历史测试数字、54/10/5 实测范围、配图/UI 资产归属。

### 1.4 ECO · 开源桌面Agent生态深调研与Marguerite启示报告.md（109,809 B，717 行）
- **身份**：以 deepseek-ai/deepseek-harness（HEAD bb6cdc3，2026-12-12，0.3.0-rc.1，MIT）源码+两个 dsh-tier-router 为“一手底座”，横向覆盖 70+ 项目；链接 CSV 72 行（L5-15、L143、L716）；无显式成文日期。
- **一页结论**：2026 桌面 Agent 主流=“本地常驻控制面+可替换 harness+插件树”；最该抄 DSH 的能力缝+per-session preset+分层配置覆盖；最该避正则/默认放行安全模型；两个 tier-router 是“不改内核”的路由 adapter 范式；协议层 ACP/MCP/Typert 已标准化（L7-15）。
- **最该抄五件**：一内核多壳（Host+可插拔 Client）；能力缝+DI+可回滚副作用；每会话 agent 组合（preset 约 3ms/600KB）；配置分层与 --dump-config 可见；插件所有权标记+备份再覆盖（L21-31）。
- **最该避五件**：external_directory 默认 allow 与 last-match-wins；正则做安全判定；把插件当受信任代码（JS 插件宿主进程执行）；自研画布渲染器；文档当营销页（L33-43）。
- **F 类问题总账**：F1 rm 正则可被绕过、F4 preset consumer 静默失效、F10 有效权限不可见列为致命类；F2/F3/F5/F8 兼容体验债；F6/F9 遥测/决策缓冲数据面为合规项；F7/F12 文档/治理次要（L367-382）。
- **落地建议**：立刻抄 10 项（profile 隔离、managed marker+备份、每会话 preset、沙箱三档+策略入史、有效权限面板、决策可回溯、hooks 契约、遥测默认关、设计笔记与 CI、通道化更新+签名回滚）；需改造 9 项（Cordis 式插件树、ZZ adapter 路由、正则降为 UX 提示、声明式产物层、沙箱 VM 工作流、知识层、底座条件选型、Excalidraw/表格渲染、插件市场合同）；明确别抄 8 项（单点控制面无降级、正则/默认放行、自研协议/画布/向量库、UI 本地状态散落、插件向 root 发布、画布写任意代码、把评测分当产品指标、照搬上游默认）；建议第一梯队做 1/2/3/4/5/8（L435-487）。
- **关键数字**：DSH 26,028 文件、1651 docs/4496 notes、preset 12 行约 3ms/600KB、standard 挂载约 135ms；Bl 版 0.5.0/19 文件/HEAD 2026-09-03，ZZ 版 0.6.0/31 文件/HEAD 2026-09-22；决策缓冲 20 条；链接 CSV 72 行（L143、L219、L245、L583 等）。
- **问题/限制**：未获得 Marguerite 源码，建议是通用判断；本地未检出 dsh 安装；对 A–E 多数项目只有官方文档/二手证据，未读源码；star 数一律不引用；CSV 路径为 /data/workspace 下会话产物，仓库中不存在（未核实）。
- **需核实**：具体日期；Marguerite 栈/能力映射；上游 0.3.0-rc.1 与本地 0.2.2-rc.5 的差异；F1/F4/F10 在 Marguerite 的对应现状。

### 1.5 ECOS · 开源生态补充完善报告_本地Agent案例与插件管理差异及Marguerite改进方案.md（93,947 B，621 行）
- **身份**：ECO 的增量补充（不重写原报告），DSH HEAD bb6cdc3 2026-12-12（L620）；无成文日期；L0 声明 D:/Downloads 的 md 未随对话提供，因此未引用任何用户本地笔记（L13-35）。
- **三条反馈答案**：改进重点在控制面与扩展面（原报告 R1/R3 的“回环 HTTP 无鉴权即可驱动 code_run”是唯一 P0 上线阻断项）；本地 Agent 共同形状=常驻 Host+可换 Client+每会话隔离执行组合；OpenClaw 与 DSH 插件管理是“受控注册表+进程内模块+热重载”vs“声明式组合+服务缝+profile 叠加”；Marguerite 应取 OpenClaw 来源/信任门禁 + DSH 组合/所有权标记（L7-13）。
- **11 个案例**：DSH、OpenClaw、OpenCode、Codex CLI、Claude Code、OpenHands Agent Canvas、Jan/Open WebUI、LangGraph/n8n、Tauri、ACP、BruceLanLan router；横向规律：控制面默认回环+强制凭证，Marguerite 是唯一“回环但无凭证”；隔离层次是选择；持久化向事件日志+可重建索引+生效策略入史；扩展点向声明式组合+单一来源+所有权标记（L271-273）。
- **12 项插件管理差异（B1–B12）**：格式/manifest、发现安装来源、配置作用域、启用/热重载、进程边界与信任、权限沙箱、技能关系、市场分发、所有权升级回滚、可观测审计、升级链兼容、失败语义；给出每项 Marguerite 取舍（如主格式 DSH 声明式但禁换核心 loop/权限裁决器；默认自家签名注册表；deny 优先；技能同层优先级+跨层 scope；所有权 marker/备份/校验；插件激活事务化）（L279-381）。
- **改进排期**：P0 四项——P0-1 控制面鉴权与 Origin/Host 校验（锚点 webchat.py:205-274、tools/code.py:35-104，称 /api/chat 无 token/无 Origin/无 CSRF）、P0-2 OS 级沙箱与审批双轴、P0-3 插件/技能所有权标记与升级备份、P0-4 更新签名校验与回滚；30 天六项（有效权限可视化、进程拆分、ACP/MCP/内部 RPC 三层、会话配置分层持久化、双口径计量、技能分级+按需）；90 天五项（插件运行时事务化、签名市场+索引生成器、设计笔记门禁、能力—实现映射表、后端档位化 UI）；可延后 5 项；若只做三件：P0-1、P0-3、P1-1（L387-429）。
- **修正原报告 5 条**：OpenClaw hybrid reload 默认免重启但插件可声明 restart policy；DSH preset 是组合边界非安全边界（YAML/插件可执行宿主代码）；Tauri 建议改为三选一条件判断；“0 个对外开放端口”改为“仅监听回环且需配对凭证”；插件宿主进程执行由二手升级为一手确证（L460-464）。
- **问题/风险**：P0-1 的现状锚点来自旧诊断报告、未获当前 Marguerite 源码，可能已部分修复（自述 L519）；官网 C01–C10 声明全部为 Low/VLow 无独立验证（607 RPC、22 CLI 路由、0 端口、约 400 亿 token、500MB、签名链、85 秒/56BPM/16 道守卫、六件核心、五档与 MIT 边界、生态市场）（L419）；OpenClaw 源码 3 次 clone 失败、star 未引用；材料缺失致基线未校准。
- **需核实**：当前仓库控制面真实端口/鉴权（与 AGENTS.md 的 18790 网关关系）、webchat.py 是否仍存在、上述 10 项声明现状、OpenClaw 升级合并策略、DSH allowBuilds 默认态。

### 1.6 PLG · plugins_index.md（58,443 B，1048 行）
- **身份/格式**：纯清单——标题“DSH 插件/扩展/preset/市场 相关导出证据”，来源 deepseek-ai/deepseek-harness HEAD bb6cdc3，导出到 /data/workspace/survey/export/plugins/（L3）；全文仅 2 行非列表文字。
- **数量**：1043 个文件条目、无重复；最高频目录 docs/upgrade-guide 278、packages/host/device-hub 31、mcp-client 30、ui-cordis 29、bundle/web-app 28、mcp-manager 24、connectors（飞书/腾讯会议/企微/钉钉等）、host/authentication-token、extensions/plugin-recommendations、preset/agent-preset-registry、mcp-resources 等。
- **用途**：ECOS 的插件管理章节与 market-generator 分析的导出证据索引（文件级可追溯）；不含分析结论、不含内容/许可/版本说明。
- **需求/决策/问题**：无需求；不构成需求或决策文档。限制：只是文件列表，不能证明某个机制的行为；HEAD 0.3.0-rc.1 与本地 DSH 0.2.2-rc.5 不同版本，不能直接当本地实例清单。
- **需核实**：1043 与 ECOS 所述“plugins 1,043 个文件”（L21）一致；具体每个文件的用途需读原文件（未核实）。

### 1.7 PLAN · marguerite-oss-plan-2026-12-09.md（46,355 B，424 行）
- **身份**：2026-12-09 计划书，来源 X 调研；12 个开源仓库全部已打开 README 核实；许可红线 MIT/Apache 可学改，FFMontage GPL-3.0 与 Cherry Studio AGPL-3.0 只学设计，ghostcut-ai 许可证未核实（L3-5）。
- **目标/总原则**：把 12 项目的做法分三阶段落到视频/编程/办公三模式、Mallow、skillsHub、MCP 目录；成品为锚、本地优先+BYOK+生态自持造血（Pro+skillsHub 10–15% 抽成+未来团队/企业版）、诚实闭环、只学设计不搬代码、不追规模（L9-19）。
- **2026-12-09 基线**：视频缺确定性可审编辑计划对象与“渲染前先验”；编程缺 spec 驱动/项目健康度/本地用量统计；办公缺 PPT 流水线/本地知识库/大文件流式；Mallow 24 态 v3 视频 44/48 段已验、SVG 15 态+微表情已落地、无人格文件；skillsHub 预置 MCP 目录 44 项（42 第三方+2 内置）、缺可信市场字段/瘦身预设/安装前扫描；超脑 Phase 1+2 已实施，其余 8 个 Agent 标“未接通”；尚无经核实的可下载安装成品包（L23-35）。
- **实施路线**：第一阶段速赢 P0-1 一屏报告+不可逆预演、P0-2 spec 五阶段+人工确认门（docs/specs/）、P0-3 AGENTS.md 唯一源+一致性校验、P0-4 本地用量统计、P0-5 项目记忆 BIG-PICTURE.md、P0-6 上下文管理器（沙箱执行+本地索引+按需取回，ELv2 只借鉴）、P0-7 自我怀疑质量关；第二阶段 P1-1 视频四步 Agent 接口、P1-2 时间线 AST/DAG+dry-run、P1-3 PPT 三段流水线+Tier、P1-4 自动粗剪+B-roll 三档、P1-5 插件沙箱、P1-6 Serena 三层视频管线、P1-7 代码地图、P1-8 自我评分闭环；第三阶段 P2-1 skillsHub 可信市场、P2-2 MCP 选品池、P2-3 Gateway 分层/三层扩展、P2-4 桌面交互对标、P2-5 Mallow 人格文件+Quick Assistant+主题市场、P2-6 多智能体小队、P2-7 办公工作流画布、P2-8 动效组件底座（L57-316）。
- **验收门/约束**：成品门、闭环门、许可门、数据门（全部本地/遥测默认可关）、回归门（现有 106 项测试基线+新增）；每阶段不过不进下一阶段；排期估计 1–2/3–6/6–12 周，建议先 P0-1/P0-2/P0-6/P0-7/P1-3/P1-6（L320-339）。
- **待 Noah 定（10 条）**：开工顺序、ghostcut 许可、MCP 选品、排期、学生包领取、Serena 模型替换（Veo 3.1 Fast 已 2026-12-05 退役、Gemini 大陆不可用）、PixelBots 原文、dinggao Pro 是否付费、组件底座 DaisyUI/shadcn、n8n/context-mode 许可（L361-372）。
- **过期/风险**：Veo 3.1 Fast 退役与 Gemini 地区限制；ghostcut-ai/awesome-mcp fork 许可证/上游未核实；小仓库（新、个位数 Star）质量未验证；dinggao 数量口径不一致；106 项测试基线明显早于后续 73 项 verify 门禁与 6600+ 测试，已陈旧。
- **需核实数字**：44 项 MCP、44/48 段视频、106 测试、各 Star 数为 2026-12-09 快照、Serena 22 秒/动态切片≤5 成本区间、各许可证原文。

### 1.8 X · x-freebies-and-oss-2026-12-09.md（101,287 B，397 行）
- **身份**：2026-12-09 调研（网页搜索+只读打开页面/仓库 README，未登录/注册）；对象 Noah（桂林信息科技学院在读独立开发者）；含当晚九方向补充调研（L3-6、225）。
- **福利清单**：免费 AI API——智谱 GLM Flash（免费调用，新用户 2000 万 Token 未核实）、硅基流动 9B 及以下免费、阿里云百炼学生 ¥300/每模型 100 万 Token（需实名+学信网）、Groq 免费档限流（仅搜索摘要）、Cloudflare Workers AI 10,000 Neurons/日；云算力——Azure for Students $100（免绑卡，12 个月）、GCP $300（须绑卡、2026-11-16 起赠金不能用于 Gemini/Vertex、不能加 GPU）、Modal $30/月（绑卡未核实）、百度 AI Studio/千帆（进行中，卡实名）、GitHub 学生包/JetBrains/Notion/Heroku/1Password/MongoDB/MLH；辟谣三条——X Ultra 一年免费为假、Manus 10 万积分仅香港且已截止、MLH 免费 Premium 实为 1 个月 $30 档且门槛/截止难赶上（L10-83）。
- **域名**：Namecheap .me 最值得领（第 2 年 $23.98/年需取消自动续费）、.pp.ua 续费窄窗/WHOIS 公开、PublicFreeSuffix 若 README 的 GitHub 满 2 年条款属实须到 2027-08-27、js.org 仅 JS 生态、DigitalPlat 备用、别为域名买 hosting、Gravatar 域名不能自建站；eu.org 2023 后基本不批、is-a.dev PR 已备（L52-75）。
- **开源启示 16 条**：视频（moviestar 四步接口、vidonex 声明式 AST/DAG、FFMontage 沙箱插件、ghostcut 三段式+B-roll 三档）、编程（kevinlin/skills spec 五阶段+人工门、AGENTS.md 唯一源、本地用量统计）、办公（SenseNova Tier0/Tier1+PPT 三段、信息图 87 布局×66 风格、Excel 工程化）、Mallow（一屏报告、不可逆预演、BIG-PICTURE、人格文件、Quick Assistant+主题市场）、skillsHub/MCP（三档来源+瘦身预设+安装前扫描+版本钉死、MCP 分类法+可视化管理+聚合入口、插件沙箱）、通用架构（openclaw 本地 Gateway+可插拔模型+三层扩展、cherry-studio Agent 工作区+知识库+多模型同屏）（L87-173）。
- **补充九方向**：智能体约束（autoresearch 单文件/单一指标/固定 5 分钟/val_bpb；addyosmani agent-skills 26 技能+两自我怀疑关；demolab deep-research）、工程（context-mode 16KB 拦截+SQLite FTS5/BM25+RRF、中位节省 99.4%、快照≤2048B；graphify tree-sitter 40 语言/LOCOMO recall@10 0.497；gemini-cli 2026-06-18 起免费个人迁 Antigravity CLI）、多智能体（PixelBots 12 人 3 队/one owner/waiting-needs-you-done；官方 PixelBots 未官宣；/swarm 协调员+验证员每 2–4 worker+空闲零 token）、剪辑（Serena 三层：导演 Neon→静帧锁定→Flow 5 段 2 秒肉片→Remotion+FFmpeg 合片；22 秒 50fps；免费 50 积分/天；Veo 3.1 Fast 2026-12-05 退役；大陆 Gemini 不可用）、调教、协作、工具插件（n8n fair-code、awesome、Sprytix 机器人清单拆两版）、UI 设计（DaisyUI/shadcn/Web Awesome）、动效（dinggao 免费 12 件 MIT 争议/Pro 160、Motion、Anime.js、Auto-Animate、Uiverse、Magic UI、UI Snippets）（L230-397）。
- **许可红线**：FFMontage GPL-3.0/Cherry Studio AGPL-3.0 只学设计；n8n fair-code、context-mode ELv2 只借鉴；ghostcut 未核实；dinggao 免费件以仓库 LICENSE 为准（元数据 Other vs README MIT 冲突）（L90、228、352）。
- **问题/未核实**：大量免费/定价/续费以官网实时页为准；Google 学生包学校邮箱、绑卡；Serena 细节与成本（5 段 100 积分为零重抽下限，真实 200–300）；PixelBots 原文未找到；Veo 退役未在官方页见原文；dinggao 172 vs 126；若干仓库仅搜索摘要未开 README。
- **需核实数字**：所有限额/赠金/有效期/Star 数；Veo 退役；dinggao 件数；GitHub 学生资格；本项目实际选型。

### 1.9 ADV · free-model-advisor-plan-2026-12-10.md（61,174 B，465 行）
- **身份**：2026-12-10 只读调研计划（未注册账号/拿 Key/改服务器/建定时任务）；目标给超脑接永久免费模型（GLM-4 或 Kimi 2 二选一），Muse 当顾问，并定服务器/超脑维护与外部防护测试方案（L3-6）。
- **选型结论**：主选智谱 GLM-4-Flash（glm-4-flash），顾问深度复核配 glm-4.5-flash；glm-4.7-flash 高峰 429 最多；坑 glm-4-flashx 不免费；备选 Groq openai/gpt-oss-120b（有退役前科、大陆直连未核实）与付费 K2；K2 已从 Groq 下线、硅基流动付费、Moonshot 2026-12 底退役，自部署 K2 约 1T 参数/4-bit 578GB 显存排除；智谱是“当前长期免费政策”非合同永久，官方未公布 RPM/TPM，须重试退避（L18-86）。
- **接口事实**：真实入口是 REST /api/superbrain/models（全部 require_admin，13 个端点含 advisor config/review）；管理台 UI 只有规格未实现（guardian.html 旧占位 disabled）；配置无文件，注册走 CustomModelStore API + JSON 快照；必填字段/protocol 四种/base_url/model_name/credential_kind=vault|env|none；凭据只有 vault 密封（AES-GCM，GW_SECRET_KEY≥16，seal/open_sealed），明文只写不读、日志掩码；顾问任务类型默认 high_risk+high_cost、两模型不能相同；结论 agree/amend/reject/unparsed/not_invoked；终裁 4 种；未解析绝不默认通过；顾问单独计费/审计；无自动降级（L90-174）。
- **验证/配置步骤**：本地 19/19 桩测试；API 只读核对；顾问 review 可冒烟但真实计费；501 表示调用未接线；2.6 服务器 10 步、2.7 Noah 必做 6 条、2.8 验证 8 条、2.9 B 组 9 项待上服务器核实（路由 import、持久化、caller 接线、审计、管理台、探测、协议枚举、GW_SECRET_KEY、nginx）；当前本地合并树 main.py 未见四项注入、guardian contract/registry/auth 缺文件，可能重启丢配置或返回 501（L176-221）。
- **维护与防护**：每周日 21:00–22:00 45–60 分钟，公网检查 Muse 独立做、OrcaTerm 需 Noah（18800/18700 等服务、磁盘<80%、备份 7 天内）；异常 P0/P1/P2；10 条禁止事项；外部防护测试范围/红线、五项测试（WAF 限流封禁、证据链、蜜罐、沙箱、防御性反制）、前置条件、D 组 7 项；现状阈值来自本地 defense.py（账号 10 分钟 5 次锁 30 分钟等），WAF 影子模式（切 enforce 三门槛）、证据链 verify_chain、热数据 180 天；已确认未接通：防御器未接真实登录流量、WAF 未部署、冷归档/定期校验调度未接线、蜜罐/服务端插件沙箱本地零实现；Muse 职责=观察/诊断/起草/建议，不能决策/改配置/花钱/输入密钥（L225-428）。
- **问题/矛盾**：B/C/D 三组大量“待上服务器核实”，本地与服务器可能不一致；免费政策可变、限速无官方数字；“永久免费”措辞需降级；管理台未实现导致配置只能 API；报告中的 18700/18800/服务名未在当前仓库核实。
- **需核实数字/事实**：智谱具体限流与实名/绑卡；19/19、26/26 测试结果；WAF 误报率/请求量；服务器实际接线与配置；GLM 免费政策月复核。

### 1.10 WX · wechat-vision-recharge-research-2026-12-10.md（79,546 B，653 行）
- **身份**：2026-12-10 只读调研（未操作微信/未运行脚本）；委托人 Noah；目标流水线为实时监控微信支付经营账户收款→网站验证码→用户支付→模型验证账单/验证码→金额/账户核对→充值/补齐/申述/关单；硬性要求纯视觉、不依赖 OCR/UIA 树、轻量小模型、computer use（L3-8）。
- **结论先行**：没有现成开源项目，主路径必须是微信支付商户 API，纯视觉只能备选/兜底；先确认经营账户类型（个人收款码/商业版 vs 个体工商户/企业商户号）——无营业执照则官方主路径不存在；封号风险真实，收款号是经营命脉；微信 4.0.5 起 Qt Quick 使 UIA 旧路失效（WeChatFerry 已归档、wxauto 实质停更 3.9.x、wechatauto-replica 唯一覆盖 4.2.x 但作者减产、读账单能力未核实）；纯视觉做实时全量监控不可行（延迟 10 秒至数十秒、成本、无场景准确率数据）；没有微信专用定位模型/数据集（L12-42）。
- **选型建议**：定位 GUI-Actor-3B（424 星 MIT，V2 91.0/Pro 42.2）或 UI-TARS-1.5-7B（11,713 星 Apache，Pro 61.6，旧仓库归档）或最轻量 ShowUI-2B/UGround-V1-2B；读数用同源轻量 VLM 输出固定 JSON；操作框架首选 Midscene.js（15,917 星 MIT，模型无关，Web/Android/桌面），备选 trycua/CUA（35,295 星 MIT，Driver 含控件检查需只用截图+坐标）；安卓可用 uiautomator2/ADB；不推荐 InternVL（定位几乎为零）、Ferret-UI、CogAgent-9B（BF16≥29GB）（L26-121）。
- **官方主路径最小闭环**：下单（out_trade_no 内含验证码映射或 attach，notify_url 公网 HTTPS 无参数，金额以分整型）→调起支付→订单查询→支付回调→关闭订单；推荐退款/查询退款/退款回调+日终账单对账；回调四步缺一不可：验签、AES-256-GCM 解密、逐分比对金额、幂等（微信重发约 24 小时）；只有四步全过才能置已支付并充值，视觉内容不能替代任何一步（L187-245）。
- **可行性与风控**：视觉单轮各环节延迟未实测，确认单笔约 10 秒至数十秒；成本公式=步骤×每步（全屏+裁剪 2 次）×单次价，空轮询必须做变化检测前置；**没有微信账单场景的已核实准确率**，须 50–100 笔实测且定位/金额分开统计；误判兜底（金额永不直接入账、禁区按钮拦截、订单号唯一匹配、漏单三层、幂等、超时/步数上限、升级告警）（L246-285）。
- **封号风险专节**：Hook/协议模拟/多开最高、读本地解密库高、纯界面/ADB 中（文本上不落入禁止条款但频次轴 1.3.2/1.3.4 仍可独立触发）、官方商户 API+企业微信接口低；不要用主力经营号实验；客户端升级会失效；作者免责不等于使用者免责（L287-330）。
- **状态机设计**：13 状态 S0–S12（下单/生成验证码/待支付/已支付待核验/核验通过/金额不足/验证码错误/申述待核验/二次核验/核验失败/人工审核/订单关闭/订单结束），S4 到账+关单原子，S6 优先于 S5，S5/S6 可恢复；组合判定矩阵；三把幂等键（订单号/账单标识/申述单号）、原子顺序、一账多单、截图防重放、并发；超时建议值（支付 30 分提醒/24h 关闭、核验 5 分、补齐/申述 24h、失败处理 72h、人工 24h）；模型分工 A 定位/B 读取生成 JSON/C 规则为主 VLM 辅助；不用 OCR 的定性理由；人工介入 11 点；待定/未核实 17 项（L332-627）。
- **自相矛盾（关键）**：§9 设计明确指出“纯视觉…官方支付回调可作为后续可选增强，不在本设计内”（L334），而 §1/§6/§7 反复强调官方 API 才是唯一主路径、视觉仅兜底；两者须先统一，否则实现方向会相反。另：委托人“硬性要求纯视觉”与调研结论“官方 API 为主”冲突。
- **需核实**：经营账户类型/主体资质（推进前第一件）；账单详情是否稳定显示交易单号/备注/到分；模型真实准确率/延迟/成本/置信度；微信官方规则原文逐条编号；截屏隐私合规；云端 API 单价与微信费率；17 项未核实清单（L575-619）。

### 1.11 E1 · evoflow-glassmorphism-higgsfield-2026-12-11.md（106,593 B，630 行）
- **身份**：调研与落地文档；正文“核实时间 2026-12-12 北京时间”（L3），文件名日期 12-11；只读、未克隆/安装；覆盖 EvoFlow + 玻璃拟态/Higgsfield 四张截图 + 对 Marguerite 的 P0–P2。
- **许可红线（最高优先）**：EvoFlow 为 PolyForm Noncommercial 1.0.0（source-available，非 OSI 开源），商业使用须书面授权 cloud@evovexai.com；Marguerite 商业化产品未获授权前不得复制代码/闭源发行；第三方例外：ZCode 六路径 Apache-2.0、标注 MIT 的 DeerFlow 部分、Pipecat BSD-2-Clause、捆绑插件 MIT/Apache-2.0、liquid-glass-theme MIT、lobe-icons 改编 MIT；Anthropic 品牌技能不在仓内且不得再分发；列出 6 条许可执行检查表（L6、168-195、518-525）。
- **EvoFlow 事实**：1,343 commits、750 Star、100 Releases、创建 2026-05-11、桌面版 1.3.78；Python FastAPI+LangGraph 后端，Tauri+React 前端；四层架构（EvoPanel→Gateway→LangGraph/Channels→Harness）+ 双服务（2026/2024/8001）+ Gateway 三车道（Control/Data/Best-effort）；Lead Agent 单一入口 + 10 个固定顺序中间件；BOT 岗位合同+值班+交工审批+汇报链；Plan/Goal 长任务；资产中心 Markdown 沉淀+画像授权共享；SKILL.md+注入上限+copy/bound；沙箱三档+虚拟路径（子代理并发文档 3 vs 5 不一致）；Guardrails/三档 Provider/fail-closed；SSO/费用账本/安全中心仅产品层（后端未核实）（L37-167、586-616）。
- **截图方向**：Dashboard V35/Cocodly 玻璃拟态（紫白玻璃、StatsCard、blur 16px/圆角16–20/入场 stagger 0.08–0.1s 等）；Higgsfield MCP + Fable 5.2 音效工作流（付费、按 credits）；免费替代 Comfy-mcp+DeepSeek-R1 无等价替代，不能写成“Higgsfield 免费平替”；rebuild swarm 已核实为 Chrome 视觉特效扩展，与多智能体无关；三个易错点（L199-377）。
- **Marguerite 落地清单**：P0-1 长任务“计划先行+显式授权+DAG 可视化+挂起/恢复/重试”（人工确认、步数/时长双边界、waiting 上限、上下文压缩）；P0-2 资产沉淀本地 Markdown（standing/craft/journal/_inbox）+用户画像授权共享、自我进化默认关闭；P0-3 玻璃拟态设计语言（StatsCard/面板/stagger/count-up；浅色 rgba 0.12–0.18+紫 accent #8b5cf6→#a78bfa，深色 0.05–0.08；blur12–20、回退近不透明；只做面板语言，不改品牌元素）；P0-4 SKILL.md 声明式+单技能约 48,000 字符上限+copy/bound 安装；P1-1 BOT 裁剪版、P1-2 沙箱分档+guardrails、P1-3 Gateway 三车道、P1-4 音效本地平价路线、P1-5 可观测、P1-6 资源包整包分发；P2 SSO/费用账本/多光标动效/Cocodly 初稿；不适用/不做 9 项（L378-525）。
- **问题/冲突**：P0-3 推荐紫色玻璃 accent 与 12-14 TT 的“极简 SaaS、清理紫色霓虹 AI 味”形成方向张力；EvoFlow 为 source-available 但文中建议参考其 UI/机制，需严格执行只借鉴思路；SSO/审计/费用后端未核实；截图事实（V35 原帖、Cocodly 是否生成等）未核实；未读 EvoFlow 全部代码。
- **需核实**：EvoFlow 统计/许可条款/第三方路径；V35 事实；Higgsfield 定价/免费试用；Comfy-mcp 许可证/工具数；Swarm Rebuild 版本/正版；所有未核实 21 项。

### 1.12 E2 · evoflow-supplement-kanana-lumo-codex-2026-12-11 - 副本.md（124,050 B，656 行）
- **身份**：E1 补充调研，核实时间 2026-12-12（抓取 12-11 21:27–21:29 UTC）；只读、未克隆/下载；6 张截图为线索，覆盖模型/编码 Agent/语音/复用与 12 个相关项目。
- **六张截图**：Codex CLI v0.177.0、Kakao 1.3B 端侧全模态 Kanana-2-o-1.3b、Proton Lumo Code、Claude Code 2.1.345、MAI Code 2.1、Gemini Transcribe 1/Live 1、Claude Explore、OpenAI 旧模型下线与故障（L14-27）。
- **逐项核实要点**：Kanana 为自定义 Kanana Open License（非 OSI），嵌入第三方端侧产品须 Kakao 单独商业许可；中文未评估、无独立仓库/官方 GGUF/MLX；Lumo Code GPL-3.0 强 copyleft、目前无法从源码构建、四档权限/危险命令必问/外部内容后重新审批、U2L 非端到端、免费档口径矛盾；Codex CLI 0.177.0 会话切换保留实时输出/Cloud+plugins/Vim，Apache-2.0（CLI/SDK 部分）但 Cloud/模型/IDE 扩展非开源；Claude Code 专有、2.1.345 按 p 续跑流程检查点；MAI Code 2.1 AA 默认榜 53 分、$0.52/任务（促销价+98%缓存，2027-05-17 到期后翻倍）、无公开 API/BYOK；OpenAI 下线：gpt-5/o3 家族 2026-12-11 停服、gpt-4o/4.1 快照 2027-01-14 停服，替代 gpt-6.2-sol/6.1-terra/6-luna 且参数/入口/价格变化；Claude Explore 2026-12-09 Beta（私人副本+对话改+组织内发现+公开精选，公开页 artifact 未验证、复用需明示权限）；Gemini Transcribe 1 批量约 $0.19/小时、8h/说话人分离/词级时间戳，大陆不可用、中文实测未做（L31-246）。
- **补充项目**：MiniCPM-V 4.7 1B（Demo 许可 NOASSERTION/权重 Apache 待核实）、Gemma 3n（Gemma Terms 非 OSI）、apogee/Privateer（MIT，极早期）、DBOS（需 Postgres）/LangGraph 检查点语义、FunASR（工具 MIT/权重另查）/whisper.cpp（MIT，模型卡另查）、bolt.diy（MIT+WebContainers 商业条款）/Dyad（Apache 2.0+FSL-1.1）、Qwen3-Coder-Next（80B 总/3B 激活，70.6% 联合成绩）、DeepSeek-V4 Pro/Flash（MIT，Preview，1.6T/865GB 为二手）（L250-380）。
- **对 Marguerite 的落地**：P0-1 模型映射表+下线日历（30 天提醒、切换真实回归）；P0-2 任务检查点语义（步骤结果持久化、已完成不重跑、失败步及下游重跑、重放确定性）；P0-3 审批四档+危险命令永远必问+外部内容污染后重新审批+deny 优先+会话哈希链；P0-4 会话/模式切换状态保持；P1-1 MiniCPM-V 4.7 1B 端侧视觉候选、P1-2 FunASR/whisper.cpp 中文转写实测二选一、P1-3 Claude Explore 式 skillsHub 发现/副本/权限明示、P1-4 按任务成本/步数/耗时/缓存命中四指标路由、P1-5 隐私边界提示（本地模型才不出本机、U2L 不叫 E2E）、P1-6 Gemini Transcribe BYOK 可选；P2 观察；不做清单 9 项；许可红线 20 项；三处易错纠正（65.8→65.6；53 分默认榜第 6 若计 Fusion 则第 7；$0.52 不是模型本身便宜 10 倍）（L382-504）。
- **问题**：大量未核实（Kanana 中文/端侧 runtime、Lumo 版本/价格/免费档、Codex/Claude 细节、MAI 无模型卡、OpenAI 下线页未直接打开、Claude Explore 官方原文未打开、Gemini 中文/免费档未核实）；第三方二手来源多。
- **需核实数字**：模型分数/价格/日期/许可证（尤其 Kanana 4.1(iii)、Lumo 价格冲突、MAI $0.52 构成、OpenAI 下线清单原页、Claude Explore 帮助页）。

### 1.13 E3 · evoflow-supplement-github-more-2026-12-11.md（134,239 B，666 行）
- **身份**：E1/E2 第三篇补充，核实时间 2026-12-12；5 路搜索、只读、未克隆/运行；GitHub 真实搜索并逐项核实 20 个与前两篇不重复的项目；严格区分 OSI/源码可见/专有许可（L1-8、12-39）。
- **20 项目表**：A 路桌面壳/UI——Jan（Apache-2.0，46,610★）、KuroCat（MIT，3,290★）、AI00-X（MIT，5★）、Magic UI（MIT，24,164★）；B 路编排/记忆——CrewAI（MIT，61,751★）、Microsoft Agent Framework（MIT，显示 294★异常）、Mem0（Apache-2.0，70,363★）、ReMe（Apache-2.0，3,910★）；C 路技能/市场——anthropics/skills（按技能分许可，207,087★）、vercel-labs/skills（MIT，43,250★）、MCP Registry（Apache-2.0，7,559★）、ClawHub（MIT，9,582★）；D 路端侧/本地语音/编程——Moondream（Apache-2.0，10,184★）、Kokoro（Apache-2.0 含 GPLv3 依赖，10,741★）、sherpa-onnx（Apache-2.0，16,583★）、OpenCode（MIT，232,516★）；E 路长任务/项目管理——Restate（BSL 1.1，4,817★）、Trigger.dev（Apache-2.0，16,946★）、Spec Kit（MIT，155,168★）、Beads（MIT，29,585★）（L12-37）。
- **P0 清单**：P0-1 Spec Kit 式 SDD 闭环（constitution→specify→plan→tasks→implement→converge）+Beads 依赖图任务状态机；P0-2 长任务检查点（本地 JSON FileCheckpointStorage、等待审批挂起、状态与进度同写 journal）；P0-3 Mallow 接真实 Agent 事件+主动但克制提醒边界；P0-4 SKILL.md 渐进披露+skills-lock.json SHA-256/commit+审计前置（绕过须显式确认）；P0-5 本地语音 sherpa-onnx+Kokoro-82M（先做 espeak-ng GPL 合规与模型卡许可检查）（L439-445）。
- **P1/P2/不做**：P1-1 CrewAI 角色三元组+MAF 编排/工作流二分；P1-2 ReMe 文件即记忆+Mem0 ADD-only（图记忆 v3 已移出开源）；P1-3 MCP Registry 命名空间所有权+只存元数据+OSV 检查；P1-4 OpenCode 三态审批+默认 ask+deny 优先（不要照搬其无沙箱/宽松默认）；P1-5 Moondream 2B/0.5B（只用 Apache 1/2 代，3 代 BSL）；P1-6 Magic UI 复制粘贴组件+玻璃 token（Pro $199 不可用）；P2 Jan 三层路由/ClawHub 完整市场/CRIU/Ai00-X/Restate；不做 Restate 代码、Moondream 3、Magic UI Pro、CrewAI 商业套件、MAF 恶意版本 1.26.1/1.26.2（PYSEC-2026-4388、MAL-2026-20101，必须钉版本校验哈希）、ClawHub 云向量、Kokoro espeak GPL 风险、Mem0 图记忆、Beads Alpha/单向迁移、chatbox GPL、Inngest SSPL、claude-task-master、KuroCat 美术、anthropics 无许可技能、sherpa 模型权重（L447-495）。
- **许可红线 10 条**：三类许可先分；“源码可见≠开源”；代码/权重/美术分别核对；copyleft 不并入闭源；保留声明；MAF 钉版本；拿不准只借鉴思路；第三方技能/MCP 上架前审查；遥测默认关；技能市场抽成无开源对标，10–15% 需另行决策（L482-493）。
- **问题/限制**：所有设计点来自 README/官方文档，非代码审计；Star 数为抓取瞬间、MAF 异常；未核实项覆盖 A–E 五路（Jan LICENSE 原文、KuroCat 美术、Mem0 图记忆原文、MAF Task/Progress Ledger、skills.sh 总量、模型卡许可、OpenCode 默认策略全文/CVE、Trigger CVE、Beads/Dolt 许可、Spec Kit Rust/Tauri 适配等）；音效方向无正式收录（text-to-SFX 缺口）；已排除弱相关列表在附录 C（L545-604）。
- **需核实数字/事实**：20 项目 Star/许可细节/活跃度、MAF 恶意包事件、KuroCat 资产许可、10–15% 抽成无开源依据。

### 1.14 CMP · 2026-12-12-competitor-ui-survey - 副本 (2).md（35,537 B，213 行）
- **身份**：2026-12-12 桂林本机只读竞品桌面/App 视觉与能力调研台账；枚举本机 18 条清单记录（WorkBuddy/AI、Qoder/Qoder IDE/Qoder CN、Today、AutoClaw、ZCode、Marvis、Cursor、Claude、Antigravity、MiniMax Code、千问、Trae CN、豆包、LibTV、Codex CLI），按内置工具/skills/插件市场/设计语言/办公/代码/布局/能力/缺口九维记录（L1-31）。
- **样本观察**：Today 浅色暖粉彩双栏（任务/记忆/人格）；WorkBuddy v5.12.3 深色三层市场（专家-技能-连接器，22 已安装技能，示例连接器齐全）；Qoder CN 深绿三栏 Agent IDE（子智能体、自动化、技能与 MCP、diff 审阅）；AutoClaw/ZCode 为 Qoder 系换壳；Claude 桌面端 Connectors+Skills 双列插件、Projects/Explore/Cowork；Codex CLI v0.175.0 命令面齐全（agents/exec/review/mcp/plugin/app-server/remote-control/...）、三档插件市场、8 个已配 MCP，办公四件套内置；豆包双模式+多模态生成；Antigravity 登录墙；Marvis/MiniMax/千问/LibTV/Trae CN 仅证据级或未复核（L35-172）。
- **横向小结**：主流是深色近黑+窄侧栏+大留白，IDE 三栏高密度；插件普遍分 Connector/MCP 与 Skills；技能可安装且标来源/作者；调度自动化、本地记忆、worktree 常见；**已观察样本中未见“编程+办公+音频生成与剪辑+配套生活助手 APP”四合一**，音频生成/剪辑是显性空档；建议对齐双层市场、定时+子智能体并行+diff/审阅留痕、本地记忆/项目分组、免费+额度分层、深浅分区主题（L174-206）。
- **问题/口径**：本轮未发起对话/未安装插件/未提交代码，所有“能力”来自可见文案/帮助/包文件名，不代表真实生成质量；登录墙、Main 桌面隔离、UIPI 隔离导致千问/LibTV/Trae CN/Marvis/MiniMax 未做 UI 复核；Codex 密钥字段已掩码（L208-212）。
- **需核实**：各应用版本号（WorkBuddy 5.12.3、Codex 0.175.0、Marvis 1.60.3500.48 等为 12-12 快照）、未复核应用的界面/能力、各技能市场真实内容/授权态。

### 1.15 TT · tiktok-web-inspiration-2026-12-14.md（33,687 B，281 行）
- **身份**：2026-12-14（Noah 提供 5 张截图+5 段视频+2 TikTok 链接+1 求评分站点），站点实访+官方文档/许可证核对；目标四线：官网/桌面端/App/宣传片（L3、181-183）。
- **结论先行**：高级感来自机制设计不是堆 WebGL；可直接落地四件套=弧形轨道三模式展示（官网）、洗牌网格 FLIP 重排（桌面/App 目录）、Mallow 挂绳吊牌（官网下载区/宣传片）、灵动岛式任务状态岛（App/桌面）；Gemini 4 Carbon 是真模型但黑洞演示是 10 月旧素材二次搬运+转售广告、转售的 Pro 套餐用不了 Carbon；小屋锚点首选“深度图视差（1–2 天，原画零损失，不碰受保护视频）”；许可证三条红线（React Bits MIT+Commons Clause、typed.js 现 GPL-3.0+商业双授权、GSAP 2025 起免费商用但专有许可证）；ituaku 6.0/10 暂定（占位/未上线/缺联系区）（L6-13）。
- **素材拆解**：三种轮播机制（(a) 环绕轮盘 sin/cos→CSS matrix 每帧重算；(b) 弧形 SVG 轨道 path.getPointAtLength/offset-path 悬停聚焦；(c) 洗牌网格点击重排+FLIP）；alfari.my.id 作品集结构（加载仪式→工牌→数字卡→Spotify/留言→联系，仅供结构，内容/素材不搬）；nwind 黑洞与 Gemini 4 家族时间线（Argon/Carbon/Hydrogen/Neon；Argon 已 12-01 弃用）；两个 TikTok 文案（去紫色霓虹/Windows 灵动岛）（L18-105）。
- **复刻/许可总表与不能抄**：React Bits Lanyard 依赖与 Commons Clause 边界；Aceternity 无该组件；自研单摆 2.5D 推荐；typed.js 自研替代；Depth Anything V2 仅 Small Apache 2.0 可商用、Base/Large CC-BY-NC；Spotify 嵌入条款；不能抄蜘蛛侠 IP、Alfari 肖像/内容、Air Jordan、Nusa 本体/苹果品牌表达、黑洞原画、帖子文案；通则“源码可见≠可商用”（L108-155）。
- **提示词工程**：机制级描述四要素=机制命名+核心公式/数据流+明确排除项+交互状态；建议协作方舟 Skill 模板加“机制”字段、沉淀机制词典、反例库（L159-177）。
- **四线映射**：官网 P0 弧形轨道三模式（M）/洗牌网格换一批（S–M）、P1 挂绳吊牌/小屋深度视差/打字机/换装揭示/指示条/真实数字卡、P2 星空/真实进度/Spotify/极简 SaaS 配色审计；桌面 P0 洗牌 FLIP 目录/扇形工具选择器、P1 状态岛/环绕轮盘/指示条/吊牌/真实进度/星空；App P0 洗牌换一批/任务状态岛、P1 弧形横滑/打字机空状态、P2 吊牌个人页/配色；宣传片 v7/抖音竖版 P0 百分比机械计数钩子/三种轮播展三模式、P1 吊牌/换装、P2 视差/星空；每条线 Top3 与跨线共用件（L181-246）。
- **待 Noah 拍板 7 项**：吊牌自研 2.5D vs React Bits 真 3D；小屋深度视差做不做/放哪；Spotify 嵌不嵌；宣传片先抖音竖版还是 v7；状态岛先 App 还是桌面/命名；是否做紫霓虹配色审计；alfari 是否真浏览器实访（L250-258）。
- **约束/矛盾**：官网开屏视频、首页“四支宣传视频”、“我的开发故事”、页脚雏菊不得移除/改动只能增强（L183）；但 WB 写“官网三支宣传视频”（见 1.16），数量口径不一致需核实；桌面端三模式（视频/编程/办公），宣传片 v6 88 秒 60fps 已交付；TT 强调“清理紫色霓虹”，与 E1 的紫色玻璃推荐形成张力。
- **未核实**：alfari 具体技术/效果、ituaku 配色/移动端、TikTok 画面、Aurum/Viola 模型身份与耗时、React Bits 当前依赖/公开仓分发边界、Spotify 商用边界、Aceternity 是否有未公开组件（L262-270）。

### 1.16 WB · 全工作台能力清单_与_Marguerite完善方案.md（22,240 B，220 行）
- **身份**：2026-12-15 14:55 生成；只读取证、未改控制台/DSH/服务；以 DSH 为参照，清点本机 14 个工作台+三款 Chrome 插件，给 Marguerite 桌面端与插件完善方案+4 条提示词（L3-5）。
- **工作台清单**：DSH 0.2.2-rc.5（4568，249 entries、338 个 @deepseek-ai/* 插件、9+ provider 含 wb-proxy 8377、默认模型 deepseek-v4.1-flash-sg）、WorkBuddy 国际 5.12.5/国内 5.13.1、Trae CN/SOLO、Codex、ChatGPT、DeepAI Code、Qoder 三入口、Cursor 3.5.33、Claude Code、LibTV、CodeBuddy、Marguerite（分支 muse-bridge，HEAD 55c28b78）、wb-proxy 8377；三款插件——Muse from Meta v2.1.86（权限最大 WASM、host 仅自家域）、超脑 v0.4.1（storage/alarms/notifications/sidePanel，host marguerite.gxggm.com/admin/*，契约降级/四级审批+审批地板/token 仅 session/已预留 Muse 面）、助手 v0.1.1（sidePanel，host marguerite.gxggm.com/*）（L11-63）。
- **DSH 六件套**：provider 可插拔+插件按需+技能延迟加载+契约先行+验收门禁+自愈；13 插件/6 技能/20 节契约/338 插件/249 条目（L30-42）。
- **Marguerite 现状**：AGENTS 权威架构（单 Rust + 四入口，gui 纯 Tauri 壳加载 http://localhost:18790/control/，前端仅 webui Vue，40 视图，verify --all 73 项，含扩展运行时/移动端/构建盘门禁）；已有改造文档资产（8 版 APP/桌面/本地虚拟机改造归档，最新 12-11）；用户已明确四条不满+一条新设定——APK 非最新、APP 效果/动效不理想、首开缺开箱仪式感、桌面每模式不同界面 App 也要独立视觉、新设定“7×24 云电脑”→“桌面端自带本地虚拟机”；红线：保留官网三支宣传视频、开发故事、页脚雏菊与山间小屋（只增强微调）、开屏与视频素材，**不要 push 到 GitHub**（L67-92）。
- **完善方案**：移植 DSH 六件套到 Marguerite（provider 契约、视图懒加载、6 类技能按需、desktop-contract、新增桌面端视觉门禁、sync-marguerite-claims）；桌面三条主线——A 首开仪式感（webui/src/components/boot，三段式品牌点亮→Mallow 苏醒→能力巡览，可跳过/重播/reduced-motion）、B 每模式独立视觉（webui/src/assets/modes + components，token 换肤，Mallow 情绪锚点）、C 本地虚拟机替代云电脑（gui/src-tauri/capabilities + VM 监管面板，RPC 带副作用证据 token）；三款插件优化路线（超脑/助手/Muse）（L95-133）。
- **可直接使用提示词**：A 桌面端主提示词（AGENTS+架构事实+四交付 A/B/C/D+红线+能力路由+DoD）；B 超脑（补 /api/superbrain/capabilities、side panel 值班台、共享 lib、验收 run.cjs/chrome-runtime.cjs）；C 助手（复用 lib、只读+轻量确认、权限最小化）；D Muse 只读解析（L136-197）。
- **执行顺序建议**：先读后动（8 版改造归档避免冲突）；桌面/插件两独立轨；DSH 4568 作执行环境（默认 sg，免费 flash 2026-12-16 09:55 重置后可选回）；不动控制台 8390/网关 8377/DSH 4568，验证只读或新 worktree（L201-206）。
- **问题/冲突**：声称只读取证但给出可执行交付与改码提示词；“338 个 @deepseek-ai/* 插件”与 DSH 报告“249 entries/30 直接依赖”口径不同，需核实；红线“不要 push 到 GitHub”与 HT“官网开源生态”需区分（官网开源≠GitHub 仓库）；提示词 A 要求 verify.sh --all 全绿而历史会话存在“本轮不做测试”指令；本地 VM 是新增大工程，文档没有实现证据；WorkBuddy 版本较 CMP 更新。
- **需核实**：DSH 当前实际版本/插件数（338 vs 249）、4568 是否仍在跑/模型状态、wb-proxy 8377 可用性、Marguerite 分支/SHA、APK 最新状态、超脑/助手扩展路径与权限、VM 方案可行性。

---

## 2. 跨文档主题

### 2.1 能力与产品架构（能力、技能、插件、模型、跨端）
- **DSH 是当前最具体的参照**：六件套（provider 可插拔、插件按需、技能延迟加载、契约先行、验收门禁、自愈）；0.2.2 的 13 个能力插件+6 个领域技能+20 节作业契约形成“codegraph→review→secure→tests→oracle_gate”闭环（DSH §2-4；WB 3.1）。ECOS 进一步给出 DSH 与 OpenClaw 的 12 项插件管理对比与 14 项 Marguerite 改造。
- **Marguerite 的产品需求是“多端一体”**：单 Rust 引擎+四入口；桌面端有首开仪式感、每模式独立视觉、本地虚拟机替代云电脑；App 要做全功能但受官网管控；官网承担开源生态/市场/账号/权益/企业后台；插件（超脑管理员/助手普通用户）分层（WB 2.1-2.3、3.2-3.3；HT L19/L394/L5375）。
- **技能与 MCP 是生态主轴**：skillsHub 三档来源、瘦身预设、安装前扫描、lockfile、SKILL.md 渐进披露；MCP 预置目录分类与 Registry 命名空间；生态自持造血（10–15% 抽成、Pro 卖便利、免费只挂仓库、收费分成存官方存储）（PLAN、X 2.5、E3 P0-4/P1-3、HT L19）。
- **模型与长任务**：模型映射表+下线日历、BYOK/本地优先、检查点续跑与审批四档、Mallow 接真实事件；超脑免费顾问（GLM-4-Flash/4.5-Flash）与自研微内核（ADV；E2 P0；E3 P0-2）。微信充值流水线则提出“官方商户 API 为主、视觉兜底”的独立合规能力（WX）。

### 2.2 设计与视觉
- **参考谱系**：Today（浅色暖粉彩、陪伴/任务/记忆双栏）、iPhone DUO（折叠/首开）、鸿蒙万能卡片（APP v2）、Claude/WorkBuddy/Cursor 等竞品（CMP）；TikTok 灵感提供机制级动效与极简 SaaS 纪律（TT）。
- **用户原则**：参考不照搬，要有自己的意义/创新/审美；每端每页都要原创（HT L24841/L24851）；品牌红线——官网开屏/宣传视频、“我的开发故事”、页脚雏菊与山间小屋、Mallow 奶油圆娃娃只能增强不能移除/改动（WB、TT、E1）。
- **能力空档**：已观察竞品中没有“编程+办公+音频生成/剪辑+生活助手 APP”四合一，音频生成/剪辑是显性卖点（CMP 3.3）；TT 建议四线（官网/桌面/App/宣传片）共用机制词典与四件套（弧形轨道、FLIP 洗牌、挂绳吊牌、状态岛）。
- **张力**：E1 P0-3 推荐紫色玻璃 accent（#8b5cf6→#a78bfa），TT（12-14）明确“清理紫色霓虹 AI 味、极简 SaaS”，且同属品牌色讨论；需以 LOGO/品牌规范与 Noah 拍板统一。另“玻璃拟态/液态玻璃”只宜面板/控件，不宜整站（E1、X）。

### 2.3 审计、安全与证据
- **安全扫描产物不可直接当风险清单**：SEC 3501 条 95%+ 落在 artifacts/.mimosa/.workbuddy 等忽略/临时目录，产品源码目录 0 命中；但其中 13 critical/21 high 含明文密码、私钥、eval 与根 .env，仍须按真实泄露面处置（SEC 全表；AGENTS 指出 artifacts 整目录被忽略）。
- **源码级审计的真正 P0**：控制面鉴权与 Origin/Host 校验、OS 级沙箱与审批双轴、插件所有权/升级备份、更新签名回滚（ECOS P0）；有效权限可视化、决策可回溯、来源/信任与供应链 deny-by-default（ECO、ECOS、E1/E3 许可与市场合同）。
- **声明与事实对账**：官网 C01–C10 声明多无独立验证（607 RPC/22 路由/0 端口/400 亿 token/500MB/16 守卫等），ECOS 建议建立 capability-map.csv；HT 已暴露 60 处文档断链与旧测试基线；“0 个对外开放端口”被 ECOS 判为错误抽象，应改为“仅回环+配对凭证”。
- **验证机制**：AGENTS 铁律要求 --clean --all 全绿才算完成；HT 新增 plan_verify 阶段证据/milestone 门禁；DSH 20 节契约与 oracle_gate 冻结判据是同一方向（HT、DSH、WB）。

### 2.4 商业、合规与许可
- **许可红线是跨文档最强共识**：GPL/AGPL/BSL/PolyForm/Kanana 自定义许可/Commons Clause/专有许可不得搬代码/权重/资产进闭源商业发行，只能借鉴思路；模型/权重/美术/依赖许可分别核对（PLAN、X、E1/E2/E3、TT）。
- **具体雷区**：EvoFlow（PolyForm Noncommercial，商用须书面授权）；Lumo Code（GPL-3.0）；Kanana（嵌入发行须单独商业许可）；React Bits（MIT+Commons Clause）；typed.js（GPL-3.0+商业）；GSAP（专有）；Depth Anything V2 Base/Large（CC-BY-NC）；FFMontage GPL/Cherry Studio AGPL；n8n fair-code/context-mode ELv2；Restate BSL/Moondream 3 BSL/MAF 恶意包版本；Anthropic 品牌技能不可再分发；Kokoro espeak-ng GPLv3 风险。
- **市场与资金**：生态自持造血依赖 skillsHub 抽成（10–15%，E3 指出无开源对标可抄）、收费应用分成与官方存储、管理员后台 CDN、免费只放仓库链接；HT 的“官网开源生态”与 WB 红线“不要 push 到 GitHub”需明确边界（官网托管/自建注册表，不是把仓库推公开）。
- **金融与合规**：微信充值的官方商户 API 主路径、验签/解密/金额比对/幂等、封号与主体资质红线（WX）；免费模型“当前免费政策非永久合同”、限速/退役风险（ADV、X）；隐私边界、遥测默认关、用户数据本地优先（ECO F6/F9、E2 P1-5、E3 许可红线）。

### 2.5 工程流程与交付纪律
- **文档极度强调“未核实/待上服务器/待 Noah”**：ADV、WX、E1–E3、ECOS 都附未核实清单；这是优点，但也导致大量结论建立在 README/二手页面/旧诊断上，需要实机复验。
- **交付现实与宣称有差距**：HT 多轮记录打包被磁盘门槛/工作树欠账/Rust 编译阻断、无正式签名版桌面与 APK；PLAN 12-09 仍写“尚无经核实的可下载安装成品包”；WB 12-15 仍要求 APK 更新到最新。设计与开发多次停留在“设计稿/待批准/静态核对”。
- **版本与基线漂移**：DSH 0.2.2-rc.5（12-05/12-15）vs ECO/ECOS 的 DSH 0.3.0-rc.1 HEAD（12-12）；Codex CLI 0.175.0（CMP 12-12）vs 0.177.0（E2）；WorkBuddy 5.12.3（CMP）vs 5.12.5/5.13.1（WB 12-15）；测试基线 106（PLAN）vs 6600+/73 门禁（HT/WB/AGENTS）。引用任何数字都要带日期/版本。

---

## 3. 文档之间的冲突 / 版本演进（旧结论已被新文档覆盖或需重核）

1. **DSH 版本/插件计数**：DSH（12-05）0.2.2-rc.5、249 entries、13 新插件；ECO/ECOS/PLG 基于 0.3.0-rc.1 HEAD bb6cdc3（12-12）；WB（12-15）写 0.2.2-rc.5 但称“338 个 @deepseek-ai/* 插件”，与 249 entries/30 直接依赖（DSH L90）不是同一口径，需核实统计对象。
2. **Codex CLI 版本**：CMP（12-12）本机实测 v0.175.0；E2（核实 12-12，引用 12-11 发布）写 v0.177.0——本机版本与官方最新版差异，不代表 CMP 错误，但引用时要区分“本机”与“发布”。
3. **WorkBuddy 版本**：CMP（12-12）5.12.3；WB（12-15）国际版 5.12.5、国内版 5.13.1；以较新日期/具体安装路径为准。
4. **Marguerite 交付状态**：HT（11-28）有 0.2.25 未签名 NSIS/MSI 候选与未签名 APK，助手明确未正式发布；PLAN（12-09）写“尚无经核实的可下载安装成品包”；WB（12-15）基线条目仍要求 APK 更新到最新；需建立单一版本/产物台账收口。
5. **Marguerite 控制面安全**：ECOS P0-1 的“回环 HTTP 无鉴权”基于旧诊断报告 webchat.py:205-274（8765）；当前 AGENTS/仓库结构为网关 18790 托管 webui；SEC 扫描未覆盖源码目录。该 P0 是否仍成立未核实，不能直接照搬，也不能因 SEC 无命中而否定——必须按当前代码重新验证（ECOS L389、AGENTS、SEC）。
6. **微信充值路线**：WX §1/§6/§7 判“官方商户 API 必须为主、纯视觉仅兜底、实时全量视觉不可行”，但 §9 状态机设计写明“纯视觉…官方支付回调可选，不在本设计内”（L334）；同时委托人硬性要求纯视觉——三处方向冲突，旧/新无法互相覆盖，需产品拍板并拆成“官方主路径 MVP + 视觉可选实验”。
7. **紫色/玻璃拟态 vs 极简 SaaS**：E1 P0-3（12-12）建议桌面端玻璃拟态+紫色 accent；TT（12-14）结论强调清理紫色霓虹 AI 味、极简 SaaS 纪律；TT 较新且直接针对品牌外观，应优先，但需 Noah 最终确认品牌色体系。
8. **宣传视频数量**：TT（12-14）写“首页四支宣传视频”受保护；WB（12-15）写“官网三支宣传视频”受保护；数量口径不一致，属于受保护资产清单必须核实项。
9. **设计参考演进**：HT（11-28）以 Today/iPhone DUO 为参考并强调不照搬；WB（12-15）明确已继承 12-11 归档的“4 条不满+本地虚拟机新设定”；TT（12-14）把 Mallow/机制四件套落到官网/桌面/App/宣传片 v7——最新有效设计约束应为 12-11 归档 + 12-14 TT + 12-15 WB，但本地虚拟机是否仍有效、与 TT 三模式关系需确认。
10. **免费模型结论**：X（12-09）只说智谱 Flash 免费（2000 万 Token 未核实）；ADV（12-10）收紧为“当前长期免费政策，非合同永久”，确定主选 glm-4-flash/4.5-flash、K2 多条路不通——ADV 覆盖 X 的粗粒度表述。
11. **测试/门禁基线**：PLAN 写 106 项测试基线；HT 日志出现 6601 passed/8 failed/39 ignored、6648 filtered；WB/AGENTS 写 verify --all 73 项门禁；后续引用须用当前门禁单一真源（scripts/gate-facts.json 等）。
12. **安全扫描 vs 源码审计**：SEC 无源码目录命中，不能覆盖 ECOS 的 P0 控制面/沙箱问题；两类证据层级不同，不能互相否定；合并成审计台账时须按范围/日期分开标注。
13. **Mallow 进度**：PLAN（12-09）24 态视频 44/48 段已验；E1/E3（12-12）写“24 态真动效视频已上服务器”——可能已完成，需以当前产物核实。

---

## 4. 与当前仓库的对接点（文档提到的目录/功能/规格/文件）

### 4.1 仓库内（按文档出现）
- **架构/治理**：AGENTS.md（单 Rust 引擎+四入口、gui 纯 Tauri 壳、webui Vue、73 门禁、artifacts 被 .gitignore 整目录忽略）、docs/agents/、scripts/verify.sh、scripts/gate-facts.json、scripts/check-doc-links.py、scripts/check-worktree-debt.py、scripts/plan_verify.py、.trae/documents/2026-11-27-本机技能生态与跨端接线实施.md、.trae/skills。
- **核心运行时/网关**：core/src/gateway/phone.html、core/src/gateway/webchat.py（仅旧诊断引用，需核实是否仍存在）、core/src/tools/code.py、core/src/tools/ooxml.rs、core/src/governance/completion_gate.rs、core/src/plan/mod.rs、core/src/mcp/（registry/mod/client/server 等）、core/src/memory/（scoring/tiered/recall_probe）、core/src/doctor/tests.rs、docs/specs/、skills/（内置技能）、skills/examples/reading_qa/check.json。
- **Web/桌面**：webui/src/components/boot/（建议新增）、webui/src/assets/modes、webui/src/components/（coding/multimodal/music/video/office 若缺则新增）、webui/src/views/SessionsView.vue、webui/src/router、webui/src/themes/（arctic,crt-green,dark,ember,ink,light,liquid-glass,macaron,marguerite-night,miami,synthwave,terminal,vapor）/tokens.css、themes/（contract.json/differentiation.json/registry.ts/tokens.ts）、webui/src/assets/base.css、webui/src/out-of-register/skin.css、gui/src-tauri/capabilities/*.json、gui/src-tauri/src/lib.rs（历史命令注册）。
- **移动端**：mobile/android（MainActivity.java、WorkspaceActivity.java、Compose 迁移目标）、mobile/android/build/outputs/apk/（acceptance/release/debug）、mobile/android 签名配置。
- **官网/服务端/生态**：website/assets/ecosystem/ecosystem.js、website/assets/ecosystem/local-skill-router.zip、website/（index/product/pro/ecosystem/market/works/pricing/license/docs 等）、website/admin/guardian.html、server/app/superbrain/（models.py/advisor.py/models_api.py/selfcheck_ext.py）、server/app/guardian/（contract/registry/adapters/audit/probe，部分可能不存在）、server/app/main.py、server/app/gateway/secrets.py、server/app/auth.py、server/app/admin_static/admin.js、server/.env.example、server/requirements.txt、deploy/migration/（README.md/runtime-lock.json/dist/single-domain/*.zip）、scripts/package_channel.ps1、scripts/package_full.cmd、release/SHA256SUMS-0.2.25.txt。
- **浏览器扩展**：extensions/superbrain（v0.4.1，lib/（actions/api/cards/charts/contract/snapshots/store）.js、sidepanel-muse.js、options-muse.js）、extensions/tests/（run.cjs/chrome-runtime.cjs/verify-distribution.cjs）、普通用户助手包 D:/Downloads/marguerite-assistant-extension-0.1.1-chrome（仓库外）。
- **文档资产**：D:/Downloads/Marguerite_改造：APP_桌面端设计与本地虚拟机_2026-12-11_20-27.md（及 8 版归档，仓库外）、docs/audit/2026-11-04-task-ledger.md、docs/design/（认知控制面）、docs/research/2026-11-07-competitor-landscape/00-local-baseline.md、docs/research/2026-11-10-orchestration-field-contract.md。

### 4.2 仓库外但直接相关
- **DSH 实例**：E:/DeepSeek/dsh-canary（0.2.2-rc.5，4568）、E:/DeepSeek/dsh-canary/dsh-home/profiles/web/cordis.patch.yml、dsh-home/skills/、E:/DeepSeek/sync-dsh-preset.js、E:/DeepSeek/dsh-upgrade-backup-20261205/、C:/Users/Administrator/.rea/dsh/、D:/caches/npm/_npx/；工作台对照清单 E:/DeepSeek/DSH-0.2.2升级与能力装配-20261205.md。
- **服务器/网站**：Noah 服务器 /opt/marguerite-server（OrcaTerm 登录）、marguerite.gxggm.com、超脑（gateway 18700/site 18800/MySQL 3306）、本地控制台 8390、wb-proxy 8377、DSH 4568。
- **历史/临时**：D:/cargo-target、D:/build-snap、D:/temp/marguerite-e2e-*、C:/Users/Administrator/WorkBuddy/.../stock-agent、~/workspace/marguerite-superbrain、~/workspace/marguerite-merge-2026-12-08、~/workspace/marguerite-wechat-vision/sections/（A/B/C）*.md。

---

## 5. 建议的下一步（按对“全仓审计收口 + 用户产品需求”的价值排序，最多 8 条）

1. **先给安全审计定范围并重跑/分桶**：以 SEC 的 3501 行做范围审计——确认扫描日期/commit/排除规则，把 artifacts/、.mimosa、.workbuddy、.zcode、.screenshots 等忽略/临时目录排除后重扫受跟踪源码（core/server/webui/gui/mobile/extensions/website/scripts/skills）；单独处置根 .env 与 artifacts 中明文密码/私钥/eval（先判定是否有效、是否轮换、是否在发布物中），输出“源码真实风险 / 临时证据噪声 / 已泄露凭据”三类台账。这一步决定后面所有审计结论能否被信任。
2. **复核并收口源码级 P0 审计项**：按当前仓库重新验证 ECOS 的 P0-1（控制面鉴权/Origin/Host/CSRF，旧 webchat.py 8765 锚点是否已过时）、P0-2（OS 沙箱+审批双轴）、P0-3（插件所有权标记+升级备份）、P0-4（更新签名/回滚）；同时把“有效权限可视化+生效策略入史+动作副作用证据”纳入 verify 门禁，避免沿用旧基线或把 SEC 无命中误当安全。
3. **给产品需求写一份可批准的规格并冻结范围**：把 WB 的“四条不满+本地虚拟机新设定”、HT 的 APP Compose/Material 3 Expressive 路线、TT 的机制四件套、E1 的玻璃拟态与 E1/E2/E3 的 P0 合成一份“官网/桌面/Android/插件”规格；必须由 Noah 拍板的冲突一次列出：紫色霓虹/玻璃拟态 vs 极简 SaaS、宣传视频 3 vs 4 支、Mallow 吊牌 2.5D vs 3D、小屋深度视差是否做、状态岛先落哪端、本地虚拟机替代云电脑的边界、“不要 push GitHub”与官网开源生态的边界。设计稿未经批准不得冒充实现。
4. **打通交付链路，消除“候选包/无签名/无全绿”状态**：针对 HT 记录的阻塞逐项销项——D 盘 30GiB 构建盘门槛、worktree 欠账、Rust 编译失败、Android 正式签名 5 项配置缺失、package_channel 旧 .sig/latest.json 清理；用当前干净源码生成 Windows 安装包与签名 APK，并以最新 verify.sh --clean --all 全绿作为唯一验收证据，建立版本/产物/SHA256 单一台账（0.2.25 等旧候选只标历史）。
5. **按 DSH 六件套补齐 Marguerite 能力架构（以最小闭环先做）**：优先落地 provider 契约+模型映射/下线日历、契约先行+oracle 冻结、阶段证据/plan_verify、自愈（preset/健康体检）、技能按需加载；再把 ECO/ECOS 的插件所有权+备份、事务化激活、有效权限面板、可靠更新（签名/回滚）做进主路径；当前 DSH 0.2.2 的 preset-sync/REA/WorkBuddy 豁免等宿主手工状态须脚本化、可重复、可回滚。
6. **技能/MCP/生态先立规则再做市场**：按 PLAN/E3 落地 skillsHub 三档来源+来源 commit/SHA-256 lockfile+frontmatter/体积/脚本审计+瘦身预设+安装前扫描；MCP 目录按分类法标注语言/范围/OS/官方性，并评估 MCP Registry 命名空间/只存元数据；市场与存储按 HT 需求设计“官网本地存储+管理员 CDN+免费只放仓库+收费分成”的数据模型，但先由 Noah 定抽成/审核/下架/许可策略（E3 指出 10–15% 无开源对标）；逐项执行许可红线检查表，禁止将 GPL/AGPL/BSL/PolyForm/Commons Clause 等受限代码/权重/资产搬入闭源发行。
7. **高价值专项按“先确认前置、后实测”推进**：微信充值先让 Noah 确认经营账户类型和主体资质，并把“官方 API 主路径 vs 纯视觉设计”的内部矛盾定版（建议官方 API MVP 先行，视觉仅 50–100 笔实测后的低频人工辅助）；免费顾问模型按 ADV 的 B/C/D 组上服务器核实后，再由 Noah 本人注册/配置 GLM-4-Flash+4.5-Flash、完成接线/持久化/审计并做安全测试；两条专项的未核实项、合规/封号/费用风险须写进同一风险台账。
8. **做“声明—实现”对账与文档收尾**：把 ECOS 的 capability-map（官网 C01–C10 等可证伪声明逐条挂代码/测试/证据日期）、HT 记录的 60 处文档断链、过期基线（106 测试 vs 当前门禁；DSH/Codex/WorkBuddy 版本；Mallow 44/48 vs 已上服务器）、APP/桌面/官网 UI 盘点缺陷（导航 30+ 平铺、调试文案外露、无账户入口、设置 25 标签、品牌资产埋没）统一进审计台账与门禁；SEC 扫描纳入排除规则/基线后作为发布前检查项，避免再次产生噪声报告。

---

## 6. 方法学备注（口径）
- 本摘要只陈述文档内事实与文档内自述，不替代对当前仓库/服务器的复验；凡文档已标“未核实/待上服务器/待 Noah”的条目均保留不确定性。
- 引用行号以原文档行号为准；长文档按表格/标题/轮次抽取，未逐段通读每份大文件的全部内容；HT 为对话导出，按 29 个用户轮次抽取需求/结论/交付状态。
- 关键不可直接采信为事实的数字（如 Star、价格、测试计数、版本、扫描统计）均在各节“需核实数字”列出；审计结论以当前仓库与可复跑证据为准。
