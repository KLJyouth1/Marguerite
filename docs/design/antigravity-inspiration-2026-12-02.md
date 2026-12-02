# Antigravity（谷歌）六步设置经验 · 对 Marguerite 的借鉴调研

> 状态：调研稿（2026-12-02）。信息源：用户提供的「谷歌 Antigravity 六步设置指南」视频转录文字（六步操作全量）。
> 截图（6 张）因本会话模型不支持图像输入未能读取——**本稿结论只基于转录文字与仓库现状交叉核对**，截图中的技术/项目/开源方案细节待下次接入后补录（诚实边界，不编造截图内容）。
> 同族调研：`trae-inspiration-2026-11-30.md`（Trae 全站 8 处）、`workbuddy-ecosystem-2026-11-30.md`（腾讯 WorkBuddy）。本稿延续同一方法：逐条对照 → 已有/部分/缺失三态判定 → 落地路线与明确排除。

---

## §1 六步逐条对照

| # | Antigravity 做法 | Marguerite 现状 | 判定 | 落地建议 |
|---|---|---|---|---|
| 1 | 一条提示词装汉化 + 额度监控插件（上下文用量/剩余额度/重置时间常驻右上角） | i18n 六语言原生齐备（ja/fr/de/es 全键对齐，守卫钉死）；额度侧：server 已有 credits.* 六语言键 + mt_credit_accounts/ledger 账本 + usage API；**缺** webui 顶栏常驻的余额/用量 chip（现在要进 UsageView 看） | **汉化✅已有（原生强于提示词方案）；额度监控🔶部分** | 快赢 A：顶栏/状态区常驻 credits chip（见 §2.1） |
| 2 | 界面布局改「软件工程」档——把终端/代码审查等隐藏工具全显出来 | 40+ 视图全量在导航（无隐藏收起）；三模式（video/coding/office，新桥头 65fcadec 四模式含 home）；coding 模式即工程布局 | **✅等价已有**（思路相反：Antigravity 默认藏工具，Marguerite 默认全显） | 无需跟进；若做「简洁档/工程档」切换属低优先级增强 |
| 3 | 极速模式：权限设置改全自动放行（终端/改码/调工具不弹窗） | fullAuthorizationToggle（settings.ext.x60-x63）+ Run/Test 诚实禁用（e6759785 审计修复）+ 本地审批记录；设备操控 L0–L3 分级闸门（device-control 设计稿） | **✅已有且更细**（极速=fullAuth 开关；且保留了分级审批——比 Antigravity 的全自动更安全） | 无需跟进；可在 fullAuth 开关旁加一句「高危操作仍需确认」的安心提示（文案级） |
| 4 | 大小模型混搭（Orchestrator 编排：旗舰动脑、轻量干活，可选 Claude Opus） | 专家团队/蜂群/子智能体（orchestration.ts）+ 模型路由 router.decision + 自学习路由 + 专家团 roleRoute（agentGovernance.* 键）；多供应商 profiles | **✅已有且更深**（编排+路由+自学习是仓库强项，Antigravity 只是双档编排） | 无需跟进 |
| 5 | 全局规则：一条规则指令让它「全程中文思考、动码先出方案、按项目规范、高危确认」 | AGENTS.md（规范注入智能体）+ 设备操控 Policy 二次确认 + fullAuth 审批卡 + 会话 persona；**缺**产品化的「全局规则」用户编辑页（规则目前是开发者侧文件，非用户可编辑功能） | **🔶部分**（机制全有，用户触达缺） | 中期项 M1：设置里加「全局规则」页（见 §3.1） |
| 6 | 一键搬家：把 Claude Code / Codex 的 MCP 技能与规则打包成插件无缝迁入 | MCP 管理齐备（mcp.servers.* 增删改 + McpView 44 项预置目录 + 授权状态机）；**缺**「从本机 Claude Code/Codex 配置一键导入」 | **🔶部分**（MCP 管理有，迁移导入无） | 中期项 M2：McpView 加「导入本机配置」（见 §3.2） |

## §2 本轮快赢（工程量小、价值直接）

> 2026-12-02 复核后修正：原 §2.1「额度监控常驻 chip」经数据通道核实**降级为中期项**——
> 积分余额真源在 server 的 `mt_credit_accounts`（代理 2 落地的 finance_api 只挂
> `/api/v1` HTTP），而 webui 桌面端只走网关 RPC：需要 core/gateway 新增一个只读
> 汇总方法（或经既有 license 桥扩展）。在通道落地前顶栏放假 chip 违反诚实纪律
> （无数据不补 0），故并入 §3 作 M0。本轮实际交付的是本调研稿 + §1 第 3 行的
> 文案级建议与快赢 A 的完整设计（落点 TopbarStatusBand 新增 `credits` chip 槽位，
> 数据通道就绪后即可接线）。

## §3 中期项（下轮排期）

### §3.0 额度监控常驻 chip（自 §2.1 升格）

- 前置：core/gateway 新增只读方法（如 `usage.credits`），聚合 mt_credit_accounts 余额 +
  本月消耗，未接通返回显式 null（前端显示「—」跳 UsageView，不补 0）。
- 落点：`TopbarStatusBand.vue` 新增 `credits?: number | null` prop 与第五个 chip
  （full 档显示「余额 N」，compact/ultra 随档降级）；App.vue 消费新 RPC 并透传。
- 红线：不伪造余额、未登录/未接通显示「—」。

### §3.1 全局规则产品化（第五步对应）

- 设置新增「全局规则」分区：多行文本编辑 + 三份预置模板（中文思考/先方案后动码/高危确认）+ 一键启用。
- 接线：写入 store 后由 ChatView 注入会话系统提示；模板默认与 AGENTS.md 口径一致。
- 诚实边界：规则是「注入提示」不是硬约束——界面写明「模型会尽量遵循，非强制」。

### §3.2 MCP 一键搬家（第六步对应）

- McpView 加「从本机导入」入口：后端读 `~/.claude.json` / `~/.codex/config.toml` 的 mcpServers 段（用户点选目录，不静默扫描）。
- 导入仅预填 name/url/transport——授权仍走既有状态机，不自动连。
- 安全：路径由用户显式提供；解析失败原样报错，不猜格式。

## §4 明确排除（不照搬）

1. **提示词装汉化**：Marguerite 六语言原生齐备，用提示词改界面语言是倒退。
2. **全自动极速无保留**：Antigravity 极速模式全放行；Marguerite 保留 L2/L3 分级审批（写文件/对外动作仍确认）——安全模型不同，不拉平。
3. **仅双档编排**：仓库已有编排+路由+自学习，回退成「旗舰/轻量」两档是简化倒退。

## §5 待补录

- 截图 6 张未读取（模型限制）；待支持图像的会话接入后补「截图中的技术/项目/开源方案」对照一节。
- 新桥头 65fcadec（四模式 home 等 47 文件）因网络中断未 fetch；对齐后须复核 §1 第 2 行的模式口径与本稿快赢落点的冲突面。
