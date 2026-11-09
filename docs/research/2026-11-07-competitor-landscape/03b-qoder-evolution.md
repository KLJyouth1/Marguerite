# Qoder CN 官方版本演进、功能调整与回退信号

**统一访问日期：2026-11-07。**  
**研究范围：** 以 `changelog.qoder.cn` 的公开中文归档为主，辅以 Qoder CN 下载页和国际站版本线核对；不继续无限扩抓，不把不同地区、不同产品线的版本号强行拼成一条路线。

## 一、日志索引、覆盖范围与证据规则

| 官方通道 | 本次实际读取范围 | 注意事项 |
|---|---:|---|
| [全新 Qoder / Desktop](https://changelog.qoder.cn/app) | **26 条**，2026-08-27 `Qoder 0.1.0` 至 2026-11-06 `Qoder 0.5.6` | 编号存在跳号，不能据跳号断言版本从未发布 |
| [Qoder CN IDE](https://changelog.qoder.cn/ide) | **53 条**，2026-02-05 `0.3.0` 至 2026-11-07 `1.39.1` | `0.11.2` 页面日期为 2026-06-10 且排在 1.0.x 后，按官方原样保留 |
| [JetBrains 插件](https://changelog.qoder.cn/plugin) | **114 条**，2023-10-25 `1.0.0` 至 2026-11-05 `2026.1105.86773116` | 早期条目在当前页面已使用新品牌叙述，不能据此反推当时已改名 |
| [Qoder CN CLI](https://changelog.qoder.cn/cli) | **134 条**，2026-05-20 `CLI 1.0.0` 至 2026-11-06 `CLI 1.1.84` | 国际站另有更早 `0.1.x / 0.2.x`，不与 CN 条目混写 |
| [Agent SDK](https://changelog.qoder.cn/agentsdk) | **18 条**，2026-08-13 `SDK 1.0.21` 至 2026-10-30 `SDK 1.0.57` | 本次 CN 与国际站日期、版本一致 |
| [Cloud Agents CN](https://changelog.qoder.cn/cloudagents) | **15 条**，2026-05-28 `V0.0.2` 至 2026-10-30 `v2026.10.30` | 版本编号存在跨度和大小写变化，保留官方写法 |
| [QoderWake CN](https://changelog.qoder.cn/qoderwake) | **86 条**，2026-05-28 `0.0.1-rc.30` 至 2026-11-06 `1.2.13` | 日期以 CN 生产发布完成时间为准；早期 RC 保留原始版本号 |
| Mobile CN：[Android](https://changelog.qoder.cn/mobile/android)、[iOS](https://changelog.qoder.cn/mobile/ios)、[Harmony](https://changelog.qoder.cn/mobile/harmony) | **3 条** | 每个公开平台页本次各读取到 1 条 |
| [Qoder CN 下载页](https://qoder.cn/download) | QoderWork 运营调整公告 | 停止运营日期为 2027-09-05，是访问日之后的官方预告 |
| [Qoder 国际站更新日志](https://qoder.com/zh/changelog) | 用于核对地区版本线 | 不与 CN 的 **449 条**混排 |

**证据等级说明：**

- 下文时间线每行均为 **官方口径**，访问日期均为 **2026-11-07**，版本号本身即官方条目 URL。
- **多方交叉**指两个或以上官方通道相互印证，不代表独立媒体验证。
- 未使用“单一爆料”作为事实依据；无法确认的地方明确写为“未披露”或“无法核实”。
- 本次在 CN 官方更新日志中整理 **449 条可读记录**。该数量是本次抓取统计，不是 Qoder 官方宣称的历史版本总数。
- 普通文本抓取对部分长页只返回前约 20 KB，后续通过同一官方页面的公开 HTML 读取完整历史；没有把首屏最新条目误当成完整历史。
- 个别官方锚点本身沿用相邻版本号或旧 ID，本文保留真实锚点，不自行“修正”。

---

## 二、关键演进、改名、下线与回退信号

| 日期 | 类型 | 原文事实 | 证据 |
|---|---|---|---|
| 2023-10-25 | 当前历史首条 | 当前插件历史首条写为“阿里云智能编码工具正式升级为 Qoder CN”，提供续写、代码生成、测试、注释、解释、排错和问答 | [JetBrains 1.0.0](https://changelog.qoder.cn/plugin)，官方口径 |
| 2024-12-24 | Agent 能力 | JetBrains 2.0.0 引入 AI 程序员，多文件修改、工具使用、变更审查 | [2.0.0](https://changelog.qoder.cn/plugin#1.4.14)，官方口径 |
| 2025-04-30 | Agent 能力 | JetBrains 2.5.0 引入具备自主决策、环境感知、工具使用的编程智能体 | [2.5.0](https://changelog.qoder.cn/plugin#2.3.0)，官方口径 |
| 2026-02-05 | 模型/Agent | CN IDE 0.3.0 发布 Qwen-Coder-Qoder，并开放 Quest Beta、Spec、多智能体等 | [IDE 0.3.0](https://changelog.qoder.cn/ide#feature-updates-18)，官方口径 |
| 2026-05-19/20 | 品牌/计费 | JetBrains 3.0.0、IDE 1.0.0、CLI 1.0.0 标志灵码升级为 Qoder CN；订阅转向 Credits | [Plugin 3.0.0](https://changelog.qoder.cn/plugin#2.11.4)、[IDE 1.0.0](https://changelog.qoder.cn/ide#lingma-upgraded-to-qoder-cn)、[CLI 1.0.0](https://changelog.qoder.cn/cli#introducing-qoder-cn-cli-1-0)，多方交叉 |
| 2026-06-20 | 统一计量 | IDE 1.3.0 统一全产品个人 Credits；原余额 1:1 转换，有效期重算一个月 | [IDE 1.3.0](https://changelog.qoder.cn/ide#one-subscription-universal-across-all-products-the-unified-credits-system-for-qoder-cn-personal-edition-is-now-officially-available)，官方口径 |
| 2026-06-20 | 下线/退款 | 同条写明 VSC 插件标记 Deprecated，不再进入全家桶；原订阅后续周期费用自动退款并取消自动续费 | 同上 |
| 2026-08-14 | 改名 | **“Qoder CN 更名为 Qoder CN IDE”**；功能、数据、账号、服务不受影响 | [IDE 1.24.2](https://changelog.qoder.cn/ide#qoder-cn-application-renamed-to-qoder-cn-ide)，官方口径 |
| 2026-08-25 | 路径改名 | 安装目录和可执行文件名随品牌调整；不是功能下线 | [IDE 1.26.0](https://changelog.qoder.cn/ide#installation-directory-and-main-executable-name-changes)，官方口径 |
| 2026-08-12 | 回退 | QoderWake 0.2.7 写明 **“本次发布恢复至 0.2.5 的功能版本。”** | [QoderWake 0.2.7](https://changelog.qoder.cn/qoderwake#0.2.6)，官方口径 |
| 2026-08-27 | 新平台 | 全新 Qoder 0.1.0 发布，从 IDE 扩展到以编程智能体为核心的通用智能体平台 | [Qoder 0.1.0](https://changelog.qoder.cn/app#hello-world)，官方口径 |
| 2026-10-14 | 改名 | JetBrains 将“性能模式”替换为“快速模式” | [JetBrains 2026.1014.79711813](https://changelog.qoder.cn/plugin#2026.924.75706263)，官方口径 |
| 2026-10-16 | 下线/迁移 | Qoder CN IDE 的 Quest 独立视窗下线；可迁移新 Desktop，或继续使用 Editor；插件市场、专家团、知识卡片、Goal、窗口快照迁入 Editor | [IDE 1.34.0](https://changelog.qoder.cn/ide#1.33.0)，官方口径 |
| 2026-11-04 | 权限收紧 | CLI 1.1.83 将 `/verify` 改为仅允许用户显式调用，不再由模型自动触发；同时支持企业禁用 Auto 和 YOLO | [CLI 1.1.83](https://changelog.qoder.cn/cli#cli-1183-session-reliability-and-enterprise-mode-controls)，官方口径 |
| 2026-11-07 | 计量/企业管控 | IDE 1.39.1 增加任务耗时/Credits 可视化、Plan 执行模型切换、企业禁用完全访问模式 | [IDE 1.39.1](https://changelog.qoder.cn/ide#ide-1-39-1-task-duration-credit-usage-and-plan-execution-models)，官方口径 |
| 当前下载页公告 | 停运预告 | **“QoderWork CN 将于 2027 年 9 月 5 日正式停止运营”**；此前仍可下载使用，建议迁移到 Qoder CN Desktop | [Download](https://qoder.cn/download)，官方口径 |

### 关键原文短摘录

- **统一 Credits 与 VSC 下线：**  
  > “原账号的 Credits 余额将以 1:1 等价转换至新全家桶账号，且有效期自升级当日起重新计算为一个月。”  
  > “原 Qoder CN（原灵码）VSC 插件已标记为 Deprecated，不再纳入全家桶产品矩阵。”  
  > “升级后原订阅的下个周期及之后费用将自动按原支付路径退款，自动续费订单同步取消，无需主动申请。”  
  来源：[IDE 1.3.0](https://changelog.qoder.cn/ide#one-subscription-universal-across-all-products-the-unified-credits-system-for-qoder-cn-personal-edition-is-now-officially-available)。

- **改名而非功能变更：**  
  > “现有产品 Qoder CN 更名为 Qoder CN IDE，以更清晰地体现其 IDE 产品定位。仅名称变更，功能、数据、账号、服务均不受影响。”  
  来源：[IDE 1.24.2](https://changelog.qoder.cn/ide#qoder-cn-application-renamed-to-qoder-cn-ide)。

- **Quest 视窗下线：**  
  > “Qoder CN IDE 的「Quest」视窗已下线，你可以选择以下任一方式继续使用：迁移到 Qoder CN 的桌面端；继续使用 Qoder CN IDE 的编辑器视窗。”  
  来源：[IDE 1.34.0](https://changelog.qoder.cn/ide#1.33.0)。

- **QoderWake 回退：**  
  > “本次发布恢复至 0.2.5 的功能版本。”  
  来源：[QoderWake 0.2.7](https://changelog.qoder.cn/qoderwake#0.2.6)。页面未披露回退原因。

- **CLI 权限收紧：**  
  > “内置 /verify 技能现在仅允许用户显式调用，不再由模型自动触发。”  
  > “支持企业管理员禁用 Auto 和 YOLO 模式。”  
  来源：[CLI 1.1.83](https://changelog.qoder.cn/cli#cli-1183-session-reliability-and-enterprise-mode-controls)。

- **QoderWork 停止运营预告：**  
  > “QoderWork CN 将于 2027 年 9 月 5 日正式停止运营。”  
  > “建议您提前迁移至 Qoder CN 桌面版，Qoder CN 桌面版已内置数据导入工具，可导入任务记录、技能与记忆。”  
  来源：[Download](https://qoder.cn/download)。

### 推断边界

- Quest 视窗下线、VSC Deprecated、QoderWork 停止运营是产品整合/迁移事实。
- 官方没有把这些调整称为“路线失败”，本文也不作此断言。
- 2023–2025 的旧插件条目在当前页面中已经使用“Qoder CN”品牌叙述；结合官方“2026-05-20 更名”公告，旧条目可能经过品牌改写。**不能据当前旧条目反推当时市场品牌已经是 Qoder CN。**
- **研究推断而非官方结论：** 统一 Credits、Desktop 数据导入、Quest 迁移和 QoderWork 迁移建议共同显示产品入口正向统一 Agent 平台和账号商业体系收敛；官方未评价这一收敛是否成功。
- QoderWake 0.2.7 只能证明恢复到 0.2.5 功能版本，不能推断具体缺陷、回退原因或路线失败。

---

## 三、全新 Qoder / Desktop 完整时间线：26 条

根页面：[https://changelog.qoder.cn/app](https://changelog.qoder.cn/app)

| 日期 | 版本与官方条目 | 关键变化摘要 |
|---|---|---|
| 2026-11-06 | [Qoder 0.5.6](https://changelog.qoder.cn/app#qoder-056-everyday-polish) | 官网登录衔接、跨端置顶同步、单次 Credits 确认、计划执行说明及多项修复 |
| 2026-11-05 | [Qoder 0.5.5](https://changelog.qoder.cn/app#qoder-055-take-documents-and-sites-further) | Word 插件、站点设计画布、远程使用本机浏览器、鸿蒙碰一碰、企业审批管控 |
| 2026-11-03 | [Qoder 0.5.3](https://changelog.qoder.cn/app#qoder-053-everyday-polish) | 修复工作区/任务列表持续加载及历史会话来源为空导致的问题 |
| 2026-11-02 | [Qoder 0.5.2](https://changelog.qoder.cn/app#qoder-052-everyday-polish) | 修复执行环境记录、异常任务记录和后台进程失效造成的启动/会话问题 |
| 2026-10-30 | [Qoder 0.5.1](https://changelog.qoder.cn/app#qoder-051-different-devices-one-flow) | 设备连接、跨设备委派、“需要我”、Codex 导入、云端 Agent 管理、Excel 插件 |
| 2026-10-23 | [Qoder 0.4.11](https://changelog.qoder.cn/app#qoder-0411-everyday-polish) | 模型繁忙/上新/活动标识、模型更新提醒及历史消息修复 |
| 2026-10-22 | [Qoder 0.4.9](https://changelog.qoder.cn/app#qoder-049-work-with-qoder-in-wecom) | 企业微信、VPC Sites、视频生成、Linux ARM64、可恢复侧边任务 |
| 2026-10-15 | [Qoder 0.4.8](https://changelog.qoder.cn/app#qoder-048-everyday-polish) | 修复历史指令偶发重复进入执行队列 |
| 2026-10-14 | [Qoder 0.4.7](https://changelog.qoder.cn/app#qoder-047-interactive-visualizations) | 交互式可视化、个人版 Agent Teams、iPhone 操控、锁屏操作、WorkBuddy 导入 |
| 2026-10-10 | [Qoder 0.4.4](https://changelog.qoder.cn/app#qoder-044-everyday-polish) | Fast 模型；修复 BYOK 自定义模型启动时迟迟不可选 |
| 2026-09-26 | [Qoder 0.4.3](https://changelog.qoder.cn/app#everyday-polish) | 优化企业版数据统计 Hook |
| 2026-09-24 | [Qoder 0.4.2](https://changelog.qoder.cn/app#everyday-polish-2) | 用户昵称；Prompt Suggestion、Side Chat、Remote Control、共享包耗尽显示修复 |
| 2026-09-23 | [Qoder 0.4.1](https://changelog.qoder.cn/app#a-new-space-for-people-and-agents-to-collaborate) | 企业项目与讨论、Agent Teams、云端自动化、Skill 自进化建议 |
| 2026-09-20 | [Qoder 0.3.4](https://changelog.qoder.cn/app#everyday-polish-3) | 修复安全相关问题 |
| 2026-09-18 | [Qoder 0.3.3](https://changelog.qoder.cn/app#sites-create-and-publish-websites-through-conversation) | Sites、PPT 编辑、Computer Use 2.0、Linux 支持、回复批注 |
| 2026-09-12 | [Qoder 0.2.5](https://changelog.qoder.cn/app#everyday-polish-4) | 文件打开方式、实时语音、文件审阅性能、Credits 与创作成就 |
| 2026-09-10 | [Qoder 0.2.3](https://changelog.qoder.cn/app#everyday-polish-5) | Computer Use 截图/窗口校验、取消超时和重复操作修复 |
| 2026-09-09 | [Qoder 0.2.2](https://changelog.qoder.cn/app#enterprise-dedicated-edition-accounts-are-now-supported) | 企业专属版登录、网络代理、Goal 最大轮次及模型选择优化 |
| 2026-09-07 | [Qoder 0.2.1](https://changelog.qoder.cn/app#mobile-remote-control-is-supported) | 手机远程创建和执行任务、跨端同步、拖入会话引用 |
| 2026-09-05 | [Qoder 0.1.8](https://changelog.qoder.cn/app#custom-base-urls-for-byok) | BYOK 自定义 Base URL，兼容 OpenAI / Anthropic 协议服务 |
| 2026-09-03 | [Qoder 0.1.6](https://changelog.qoder.cn/app#everyday-polish-6) | 会话批量归档、产物独立窗口、终端链接及性能修复 |
| 2026-09-01 | [Qoder 0.1.4](https://changelog.qoder.cn/app#everyday-polish-7) | Windows 旧版本备份清理及更新/睡眠唤醒修复 |
| 2026-08-31 | [Qoder 0.1.3](https://changelog.qoder.cn/app#improvements-12) | Windows 安装更新、长会话、插件/MCP 刷新和文件树优化 |
| 2026-08-28 | [Qoder 0.1.2](https://changelog.qoder.cn/app#enterprise-controls-and-reliability-improvements) | 企业扩展与 MCP 策略管控、数据导入、启动和连接修复 |
| 2026-08-27 | [Qoder 0.1.1](https://changelog.qoder.cn/app#everyday-polish-8) | 实时语音额度提示、安装器、MCP 生命周期及启动反馈 |
| 2026-08-27 | [Qoder 0.1.0](https://changelog.qoder.cn/app#hello-world) | 全新 Qoder 发布：Harness、Browser/Computer Use、主动提醒、生态扩展 |

---

## 四、Qoder CN IDE 完整时间线：53 条

根页面：[https://changelog.qoder.cn/ide](https://changelog.qoder.cn/ide)

| 日期 | 版本与官方条目 | 关键变化摘要 |
|---|---|---|
| 2026-11-07 | [1.39.1](https://changelog.qoder.cn/ide#ide-1-39-1-task-duration-credit-usage-and-plan-execution-models) | 任务耗时/Credits、Plan 执行模型、IDE Helper、企业禁用完全访问、设备唤醒 |
| 2026-10-30 | [1.38.0](https://changelog.qoder.cn/ide#ide-1-38-0-everyday-polish) | 输入框高度、后台终端结果返回、规则触发和大量稳定性修复 |
| 2026-10-27 | [1.37.0](https://changelog.qoder.cn/ide#1.36.0) | 内置 qoder-ide-helper；SSH 独立代理；WebFetch 和文件搜索优化 |
| 2026-10-23 | [1.36.0](https://changelog.qoder.cn/ide#1.35.0) | 模型繁忙/活动状态；启动、终端、远程开发稳定性优化 |
| 2026-10-20 | [1.35.0](https://changelog.qoder.cn/ide#1.34.0) | 企业插件代理分发、限制提示、历史消息和浏览器验证优化 |
| 2026-10-16 | [1.34.0](https://changelog.qoder.cn/ide#1.33.0) | Quest 独立视窗下线；能力迁入 Editor，支持迁移全新 Desktop |
| 2026-10-13 | [1.33.0](https://changelog.qoder.cn/ide#1.32.0) | Fast 模型；Quest 下线预告；长会话、SSH、弱网传输优化 |
| 2026-09-23 | [1.32.0](https://changelog.qoder.cn/ide#everyday-polish) | 子 Agent 历史按需加载、大文件/Git 资源优化及修复 |
| 2026-09-22 | [1.31.2](https://changelog.qoder.cn/ide#everyday-polish-2) | 文件夹引用搜索、索引说明及 Diff/更新日志修复 |
| 2026-09-18 | [1.31.0](https://changelog.qoder.cn/ide#routine-improvements) | Editor 增加 Experts；启动、长会话内存、自动重试可视化 |
| 2026-09-15 | [1.30.1](https://changelog.qoder.cn/ide#routine-improvements-2) | 默认进入 Editor；长会话、首包响应和 WSL 优化 |
| 2026-09-08 | [1.29.0](https://changelog.qoder.cn/ide#qoder-security-enterprise-security-governance-upgrade) | 企业安全分组、自定义规则、云端全量扫描与漏洞看板 |
| 2026-09-01 | [1.28.0](https://changelog.qoder.cn/ide#private-domain-control-for-enterprise-dedicated-edition) | 企业专属版 PDC 私域智控、三级模式和审计 |
| 2026-08-29 | [1.27.0](https://changelog.qoder.cn/ide#improvements-4) | 支持企业禁用内置浏览器外网访问 |
| 2026-08-25 | [1.26.0](https://changelog.qoder.cn/ide#installation-directory-and-main-executable-name-changes) | macOS/Windows/Linux 安装目录、包名和主程序名称调整 |
| 2026-08-19 | [1.25.1](https://changelog.qoder.cn/ide#app-window-snapshot-now-available-on-windows) | Windows 应用窗口快照、Marketplace 中文、企业客户端明细 |
| 2026-08-14 | [1.24.2](https://changelog.qoder.cn/ide#qoder-cn-application-renamed-to-qoder-cn-ide) | Qoder CN 改名 Qoder CN IDE；功能、数据、账号、服务不变 |
| 2026-08-12 | [1.24.1](https://changelog.qoder.cn/ide#conversation-level-code-review-and-spec-experience-improvements) | 默认对话级代码评审、Spec、Hook 参数和危险命令识别 |
| 2026-08-06 | [1.23.0](https://changelog.qoder.cn/ide#real-time-voice-collaboration-and-scheduled-task-upgrades-qoder-cn-ide-feature-alignment-with-qoder-ide) | 实时语音、侧边任务、定时任务、Deeplink 插件、HTTP Hooks |
| 2026-08-03 | [1.10.0](https://changelog.qoder.cn/ide#experience-improvements-2) | 优化用量面板用户权益展示 |
| 2026-08-01 | [1.9.1](https://changelog.qoder.cn/ide#fixes-3) | 修复已知问题 |
| 2026-07-31 | [1.9.0](https://changelog.qoder.cn/ide#qoder-voice-real-time-voice-interaction-quest-plugin-marketplace-better-harness-engineering-practices-and-enterprise-capability-updates) | Qoder Voice、Quest 插件市场、Better Harness、Canvas 分享标注、企业能力 |
| 2026-07-22 | [1.8.1](https://changelog.qoder.cn/ide#fixes-4) | 修复终端执行偶现超时 |
| 2026-07-21 | [1.8.0](https://changelog.qoder.cn/ide#qoder-security-officially-released-with-new-action-recommendation-cards) | Qoder Security 正式发布；行为推荐卡片 |
| 2026-07-17 | [1.7.1](https://changelog.qoder.cn/ide#experience-optimizations) | 优化原灵码升级体验 |
| 2026-07-15 | [1.7.0](https://changelog.qoder.cn/ide#new-enterprise-edition-browser-visual-annotation-and-comprehensive-hook-upgrades) | Enterprise、浏览器标注、语音输入、Workspace 多目录、Hook 升级 |
| 2026-07-07 | [1.6.0](https://changelog.qoder.cn/ide#long-horizon-task-orchestration-conversation-level-fork-and-a-fully-upgraded-quest-window-experience) | Goal、定时执行、Steer、Fork、移动远控、Worktree |
| 2026-06-30 | [1.5.0](https://changelog.qoder.cn/ide#feature-updates-5) | 企业专属版、统一账号、Windows Computer Use、可控 RepoWiki、无工作区会话 |
| 2026-06-27 | [1.4.2](https://changelog.qoder.cn/ide#experience-improvements-4) | 记忆上次登录入口 |
| 2026-06-25 | [1.4.1](https://changelog.qoder.cn/ide#experience-improvements-5) | 登录引导优化 |
| 2026-06-23 | [1.4.0](https://changelog.qoder.cn/ide#experience-improvements-6) | 模型描述、个人订阅升级提示 |
| 2026-06-20 | [1.3.0](https://changelog.qoder.cn/ide#one-subscription-universal-across-all-products-the-unified-credits-system-for-qoder-cn-personal-edition-is-now-officially-available) | 全产品统一 Credits、账号/数据迁移、VSC Deprecated、后续订单退款 |
| 2026-06-10 | [1.2.0](https://changelog.qoder.cn/ide#feature-updates-6) | Quest 布局/My Quests、专家团自定义模型、Mac Computer Use、DevContainer、Ultra Review |
| 2026-05-30 | [1.1.1](https://changelog.qoder.cn/ide#fixes-5) | 修复已知问题 |
| 2026-05-30 | [1.1.0](https://changelog.qoder.cn/ide#feature-updates-7) | `/canvas`、`/ultra-review`、企业资源包及成员使用上限 |
| 2026-05-25 | [1.0.2](https://changelog.qoder.cn/ide#fixes-7) | 修复已知问题 |
| 2026-05-22 | [1.0.1](https://changelog.qoder.cn/ide#fixes-8) | 修复 Credits 用量展示与刷新 |
| 2026-05-20 | [1.0.0](https://changelog.qoder.cn/ide#lingma-upgraded-to-qoder-cn) | 灵码升级 Qoder CN；Quest、Experts、新模型、Credits 计费 |
| 2026-06-10 | [0.11.2](https://changelog.qoder.cn/ide#feature-updates-9) | 支持 Lingma IDE 升级 Qoder CN IDE，保留历史 AI 数据 |
| 2026-05-11 | [0.11.1](https://changelog.qoder.cn/ide#fixes-9) | 修复已知缺陷 |
| 2026-04-28 | [0.11.0](https://changelog.qoder.cn/ide#feature-updates-10) | Code Review Agent、Browser Agent、Hook 机制 |
| 2026-04-16 | [0.10.1](https://changelog.qoder.cn/ide#fixes-10) | 修复已知问题 |
| 2026-04-14 | [0.10.0](https://changelog.qoder.cn/ide#feature-updates-11) | DevContainer、Windows 终端沙箱、Extension Host 隔离 |
| 2026-04-09 | [0.9.0](https://changelog.qoder.cn/ide#feature-updates-12) | Agent 独立窗口、Quest 消息二次编辑、AKSK、Spec/plan 检索 |
| 2026-03-31 | [0.8.0](https://changelog.qoder.cn/ide#feature-updates-13) | Skill UI 动态 HTML 界面；Quest 产物区优化 |
| 2026-03-25 | [0.7.1](https://changelog.qoder.cn/ide#fixes-11) | 修复问题上报缺陷 |
| 2026-03-25 | [0.7.0](https://changelog.qoder.cn/ide#feature-updates-14) | 产物文件 Add to chat、Quest 排序、企业插件市场网络优化 |
| 2026-03-19 | [0.6.1](https://changelog.qoder.cn/ide#experience-improvements-11) | 模型选择器增加 BYOK 入口 |
| 2026-03-18 | [0.6.0](https://changelog.qoder.cn/ide#feature-updates-15) | 第三方模型、跨工程 Agent、VS Code 内核和 RepoWiki 升级 |
| 2026-03-10 | [0.5.0](https://changelog.qoder.cn/ide#feature-updates-16) | Skills、自定义 Agent、指令可视化管理 |
| 2026-03-05 | [0.4.0](https://changelog.qoder.cn/ide#feature-updates-17) | create-skill/create-agent、Quest 文件树、Vercel Skill、`.agents/skills` |
| 2026-02-26 | [0.3.1](https://changelog.qoder.cn/ide#experience-improvements-15) | Ask 未启用工具时的处理逻辑优化 |
| 2026-02-05 | [0.3.0](https://changelog.qoder.cn/ide#feature-updates-18) | Qwen-Coder-Qoder、Quest Beta、Spec、长程任务、多智能体及扩展升级 |

> 注：0.11.2 的页面日期为 **2026-06-10**，且排在 1.0.x 之后；本文按官方原样保留，不自行改期。

---

## 五、JetBrains 插件完整时间线：114 条

根页面：[https://changelog.qoder.cn/plugin](https://changelog.qoder.cn/plugin)

| 日期 | 版本与官方条目 | 关键变化摘要 |
|---|---|---|
| 2026-11-05 | [2026.1105.86773116](https://changelog.qoder.cn/plugin#everyday-polish) | 反馈入口、任务摘要、登录恢复、Diff；免费模型额度用尽后确认是否消耗 Credits |
| 2026-10-14 | [2026.1014.79711813](https://changelog.qoder.cn/plugin#2026.924.75706263) | “性能模式”改“快速模式”；任务引导、代码应用、Git 提交信息及稳定性优化 |
| 2026-09-24 | [2026.924.75706263](https://changelog.qoder.cn/plugin#2026.923.75325557) | 问题推荐、本地服务更新、图片拖放、模型恢复及 `@file` 修复 |
| 2026-09-23 | [2026.923.75325557](https://changelog.qoder.cn/plugin#2026.921.74643902) | 产品体验优化和缺陷修复 |
| 2026-09-21 | [2026.921.74643902](https://changelog.qoder.cn/plugin#2026.917.73317283) | 索引说明、子 Agent 详情编辑器、退出确认、图片预览 |
| 2026-09-17 | [2026.917.73317283](https://changelog.qoder.cn/plugin#2026.910.71038490) | Browser Agent、Code Review/Ultra Review、圈选与队列/时间线优化 |
| 2026-09-10 | [2026.910.71038490](https://changelog.qoder.cn/plugin#2026.903.68805986) | 用户级规则、IDE 代理、优化代码/生成注释、Snippet 和文件引用 |
| 2026-09-03 | [2026.903.68805986](https://changelog.qoder.cn/plugin#2026.828.67049462) | 自定义插件、会话 Fork、数据库对象对话、BYOK、历史搜索 |
| 2026-08-28 | [2026.828.67049462](https://changelog.qoder.cn/plugin#2026.827.66497718) | 修复子 Agent 工具调用异常 |
| 2026-08-27 | [2026.827.66497718](https://changelog.qoder.cn/plugin#2026.819.63077866) | 对话视觉和交互优化 |
| 2026-08-21 | [2026.819.63077866](https://changelog.qoder.cn/plugin#2026.814.61156701) | 回复圈选、轮次导航、TODO 快速修复、后台升级及终端优化 |
| 2026-08-14 | [2026.814.61156701](https://changelog.qoder.cn/plugin#3.3.5) | Better Harness Skill、WSL 终端、无焦点 PTY 等 |
| 2026-08-05 | [3.3.5](https://changelog.qoder.cn/plugin#3.3.0) | 企业专属模型、按会话记忆模型、BYOK 和用量展示优化 |
| 2026-07-15 | [3.3.0](https://changelog.qoder.cn/plugin#3.2.5) | 全家桶数据迁移、企业自定义模型/BYOK provider、订阅标签 |
| 2026-07-10 | [3.2.5](https://changelog.qoder.cn/plugin#3.2.4) | 上下文/思考模式、个人设置、团队版及模型选择修复 |
| 2026-07-02 | [3.2.4](https://changelog.qoder.cn/plugin#3.2.3) | Pro+、企业专属版、Pro 升级及 Credits 展示 |
| 2026-06-27 | [3.2.3](https://changelog.qoder.cn/plugin#3.2.2) | 自动记忆上次登录入口 |
| 2026-06-26 | [3.2.2](https://changelog.qoder.cn/plugin#3.2.1) | 登录引导优化 |
| 2026-06-24 | [3.2.1](https://changelog.qoder.cn/plugin#3.2.0) | 体验与缺陷修复 |
| 2026-06-19 | [3.2.0](https://changelog.qoder.cn/plugin#3.1.1) | 全产品统一 Credits 和全家桶账号 |
| 2026-06-11 | [3.1.1](https://changelog.qoder.cn/plugin#3.1.0) | BYOK 提示词优化、IDEA 2025.2+、新版终端、长会话压缩 |
| 2026-05-29 | [3.1.0](https://changelog.qoder.cn/plugin#3.0.2) | 多标签会话、AMD 分隔线、企业资源包展示 |
| 2026-05-22 | [3.0.2](https://changelog.qoder.cn/plugin#3.0.1) | 修复已知缺陷 |
| 2026-05-20 | [3.0.1](https://changelog.qoder.cn/plugin#3.0.0) | 修复偶现登录失败 |
| 2026-05-19 | [3.0.0](https://changelog.qoder.cn/plugin#2.11.4) | 灵码升级 Qoder CN；Credits；新模型；提示词增强和上下文压缩 |
| 2026-05-14 | [2.11.4](https://changelog.qoder.cn/plugin#2.11.3) | 修复 Git 提交信息请求超时 |
| 2026-05-14 | [2.11.3](https://changelog.qoder.cn/plugin#2.11.2) | 体验及缺陷修复 |
| 2026-04-24 | [2.11.2](https://changelog.qoder.cn/plugin#2.11.1) | 修复已知缺陷 |
| 2026-04-17 | [2.11.1](https://changelog.qoder.cn/plugin#2.11.0) | 性能优化 |
| 2026-04-10 | [2.11.0](https://changelog.qoder.cn/plugin#2.10.2) | 80+ 语言高亮、性能和缺陷修复 |
| 2026-04-01 | [2.10.2](https://changelog.qoder.cn/plugin#2.10.1) | 性能及网络问题修复 |
| 2026-03-25 | [2.10.1](https://changelog.qoder.cn/plugin#2.10.0) | 修复若干问题 |
| 2026-03-20 | [2.10.0](https://changelog.qoder.cn/plugin#2.9.0) | 自定义第三方 Coding Plan 模型、CPU 优化 |
| 2026-03-13 | [2.9.0](https://changelog.qoder.cn/plugin#2.8.2) | 自定义 Skills、SkillsJars、新建会话快捷键等 |
| 2026-02-28 | [2.8.2](https://changelog.qoder.cn/plugin#2.8.1) | 缺陷修复 |
| 2026-02-26 | [2.8.1](https://changelog.qoder.cn/plugin#2.8.0) | 缺陷修复 |
| 2026-02-14 | [2.8.0](https://changelog.qoder.cn/plugin#features) | 引入 Qwen-Coder-Qoder，面向 Agent 框架和工具强化 |
| 2026-01-28 | [2.7.2](https://changelog.qoder.cn/plugin#2.7.1) | 缺陷修复 |
| 2026-01-27 | [2.7.1](https://changelog.qoder.cn/plugin#2.7.0) | 修复 CPU/内存异常 |
| 2025-12-30 | [2.7.0](https://changelog.qoder.cn/plugin#2.6.8) | `@openFiles`、编辑器实时感知和 Agent 优化 |
| 2025-12-04 | [2.6.8](https://changelog.qoder.cn/plugin#2.6.7) | 缺陷修复 |
| 2025-11-21 | [2.6.7](https://changelog.qoder.cn/plugin#2.6.6) | 修复登录状态丢失 |
| 2025-11-17 | [2.6.6](https://changelog.qoder.cn/plugin#2.6.5) | CLion/Rider 粘贴、一键修复和回复语言修复 |
| 2025-11-13 | [2.6.5](https://changelog.qoder.cn/plugin#2.6.4) | 企业模型选择及缺陷修复 |
| 2025-10-17 | [2.6.4](https://changelog.qoder.cn/plugin#2.6.3) | 缺陷修复 |
| 2025-09-25 | [2.6.3](https://changelog.qoder.cn/plugin#2.6.2) | 缺陷修复 |
| 2025-09-24 | [2.6.2](https://changelog.qoder.cn/plugin#2.6.1) | 自定义指令、专属版文件权限及其他修复 |
| 2025-09-23 | [2.6.1](https://changelog.qoder.cn/plugin#2.6.0) | 缺陷修复 |
| 2025-09-22 | [2.6.0](https://changelog.qoder.cn/plugin#2.5.16) | To-Dos、消息排队、全自动模式、并行工具、工程/记忆感知 |
| 2025-07-24 | [2.5.16](https://changelog.qoder.cn/plugin#2.5.15) | 缺陷修复 |
| 2025-07-19 | [2.5.15](https://changelog.qoder.cn/plugin#2.5.14) | 行间建议回退链路和缺陷修复 |
| 2025-07-10 | [2.5.14](https://changelog.qoder.cn/plugin#2.5.13) | 行间预测、文件修改提示及多项 IDE 修复 |
| 2025-06-27 | [2.5.13](https://changelog.qoder.cn/plugin#2.5.12) | MCP Streamable HTTP、记忆及界面优化 |
| 2025-06-19 | [2.5.12](https://changelog.qoder.cn/plugin#2.5.11) | 代码一键应用、Problem/调试场景转入 Agent |
| 2025-06-12 | [2.5.11](https://changelog.qoder.cn/plugin#2.5.6) | MCP 参数、输入框及 Windows 7 等修复 |
| 2025-06-05 | [2.5.6](https://changelog.qoder.cn/plugin#2.5.5) | MCP 英文描述及 Ask 语言偏好修复 |
| 2025-05-29 | [2.5.5](https://changelog.qoder.cn/plugin#2.5.4) | Ask 检索工具、Agent 网络检索、目录上下文和混合搜索 |
| 2025-05-23 | [2.5.4](https://changelog.qoder.cn/plugin#2.5.3) | NES、MCP 自动执行、命令白名单和目录拖拽 |
| 2025-05-15 | [2.5.3](https://changelog.qoder.cn/plugin#2.5.2) | 会话模式建议、MCP 一键修复及模型输出优化 |
| 2025-05-13 | [2.5.2](https://changelog.qoder.cn/plugin#2.5.0) | Inline Chat、大文件修改优化 |
| 2025-04-30 | [2.5.0](https://changelog.qoder.cn/plugin#2.3.0) | 编程智能体：自主决策、环境感知、工具使用、多文件修改 |
| 2025-04-18 | [2.3.0](https://changelog.qoder.cn/plugin#2.2.0) | 国际站账号、Shift+Enter；移除状态栏离线补全快捷开关 |
| 2025-03-31 | [2.2.0](https://changelog.qoder.cn/plugin#2.1.4) | 国际站专属版开发者登录 |
| 2025-03-14 | [2.1.4](https://changelog.qoder.cn/plugin#2.1.3) | Project Rules、文件推荐、Go 补全和网络优化 |
| 2025-02-27 | [2.1.3](https://changelog.qoder.cn/plugin#2.1.1) | JetBrains 2025.1 EAP 兼容 |
| 2025-02-20 | [2.1.1](https://changelog.qoder.cn/plugin#2.1.0) | 个人/企业身份切换及多项补全、上下文优化 |
| 2025-02-11 | [2.1.0](https://changelog.qoder.cn/plugin#2.0.4) | 智能问答、AI 程序员支持选模型 |
| 2025-01-23 | [2.0.4](https://changelog.qoder.cn/plugin#2.0.3) | AI 程序员会话记忆、Mermaid、文件修改优化 |
| 2025-01-16 | [2.0.3](https://changelog.qoder.cn/plugin#2.0.2) | 异常日志提交、一键修复、图片生成代码和 SQL 补全 |
| 2025-01-13 | [2.0.2](https://changelog.qoder.cn/plugin#2.0.1) | 企业个人令牌、图片生成工程变更及问答修复 |
| 2025-01-02 | [2.0.1](https://changelog.qoder.cn/plugin#2.0.0) | IDEA 单元测试批量生成、补全和 Diff 修复 |
| 2024-12-24 | [2.0.0](https://changelog.qoder.cn/plugin#1.4.14) | AI 程序员、多文件修改、工具使用、变更统一管理和审查 |
| 2024-12-13 | [1.4.14](https://changelog.qoder.cn/plugin#1.4.13) | Java、Go 跨文件感知增强 |
| 2024-11-29 | [1.4.13](https://changelog.qoder.cn/plugin#1.4.10) | 补全触发、Java/Go 跨文件、企业 C/C++ 增强 |
| 2024-11-21 | [1.4.10](https://changelog.qoder.cn/plugin#1.4.9) | codeChanges/gitCommit 上下文、多模态图片、文件拖拽 |
| 2024-11-14 | [1.4.9](https://changelog.qoder.cn/plugin#1.4.5) | 自由组合上下文、多文件、多模态问答、POM 感知 |
| 2024-11-01 | [1.4.5](https://changelog.qoder.cn/plugin#1.4.4) | 会话删除和复制 |
| 2024-10-24 | [1.4.4](https://changelog.qoder.cn/plugin#1.4.3) | 本地工程问答优化 |
| 2024-10-17 | [1.4.3](https://changelog.qoder.cn/plugin#1.4.2) | Mermaid、Kotlin 跨文件、Java/Go 工程感知 |
| 2024-09-26 | [1.4.2](https://changelog.qoder.cn/plugin#1.4.0) | Python/C# 库感知、企业指令及 Windows 7 兼容 |
| 2024-09-13 | [1.4.0](https://changelog.qoder.cn/plugin#1.3.13) | 企业级自定义指令、Go 生成、启动和卡顿优化 |
| 2024-09-03 | [1.3.13](https://changelog.qoder.cn/plugin#1.3.12) | 企业安全过滤器、问答渲染和输入修复 |
| 2024-08-23 | [1.3.12](https://changelog.qoder.cn/plugin#1.3.11) | Go 库内感知、知识库空召回兼容 |
| 2024-08-16 | [1.3.11](https://changelog.qoder.cn/plugin#1.3.8) | 企业代码生成增强、JS/TS/Vue、Java 感知 |
| 2024-08-07 | [1.3.8](https://changelog.qoder.cn/plugin#1.3.7) | 问答框选交互、显示语言、行间生成性能 |
| 2024-08-01 | [1.3.7](https://changelog.qoder.cn/plugin#1.3.6) | `@terminal`、Problem 一键修复及问答滚动修复 |
| 2024-07-25 | [1.3.6](https://changelog.qoder.cn/plugin#1.3.5) | 界面及生成语言设置、Java 上下文、前端跨文件优化 |
| 2024-07-13 | [1.3.5](https://changelog.qoder.cn/plugin#1.3.3) | 企业知识库部门权限、参考片段和到期提示 |
| 2024-07-04 | [1.3.3](https://changelog.qoder.cn/plugin#1.3.1) | 多语言行间快捷指令、异常排查和跨文件生成 |
| 2024-06-18 | [1.3.1](https://changelog.qoder.cn/plugin#1.3.0) | 企业权限提示、问答/行间生成上限及启动修复 |
| 2024-06-06 | [1.3.0](https://changelog.qoder.cn/plugin#1.2.14) | `@workspace`、Commit Message、点踩反馈 |
| 2024-05-31 | [1.2.14](https://changelog.qoder.cn/plugin#1.2.13) | 缺陷修复 |
| 2024-05-29 | [1.2.13](https://changelog.qoder.cn/plugin#1.2.12) | JetBrains 2024.2 EAP 兼容 |
| 2024-05-22 | [1.2.12](https://changelog.qoder.cn/plugin#1.2.11) | 企业私域知识库、Diff 修改保存、辅助输入和回答中输入 |
| 2024-04-28 | [1.2.11](https://changelog.qoder.cn/plugin#1.2.10) | 逐行采纳、问答渲染、测试命名和括号匹配 |
| 2024-04-18 | [1.2.10](https://changelog.qoder.cn/plugin#1.2.9) | 输出流畅度、本地存储路径、状态栏和 `/help` 修复 |
| 2024-04-10 | [1.2.9](https://changelog.qoder.cn/plugin#1.2.7) | 代码快捷键、JetBrains 2024.1、截断和登录修复 |
| 2024-03-27 | [1.2.7](https://changelog.qoder.cn/plugin#1.2.6) | 缺陷修复 |
| 2024-03-21 | [1.2.6](https://changelog.qoder.cn/plugin#1.2.3) | 代码块高亮、问答自动聚焦 |
| 2024-03-04 | [1.2.3](https://changelog.qoder.cn/plugin#1.2.2) | 更新品牌素材 |
| 2024-02-05 | [1.2.2](https://changelog.qoder.cn/plugin#1.2.1) | Java 测试同名合并、无权限提示 |
| 2024-01-30 | [1.2.1](https://changelog.qoder.cn/plugin#1.2.0) | 禁用指定语言行间生成、测试命名与问答修复 |
| 2024-01-21 | [1.2.0](https://changelog.qoder.cn/plugin#1.1.0) | 企业成员身份、代码解析和行间生成优化 |
| 2024-01-09 | [1.1.0](https://changelog.qoder.cn/plugin#1.0.10) | AK/SK 登录、Remote SSH/Docker/WSL、Diff 和追问优化 |
| 2023-12-26 | [1.0.10](https://changelog.qoder.cn/plugin#1.0.9) | 历史会话、SOCKS5、原生补全与建议展示设置 |
| 2023-12-18 | [1.0.9](https://changelog.qoder.cn/plugin#1.0.8) | IDEA 2023.3 兼容 |
| 2023-12-11 | [1.0.8](https://changelog.qoder.cn/plugin#1.0.7) | 代码优化、HTTP Proxy、自动更新和登录修复 |
| 2023-12-06 | [1.0.7](https://changelog.qoder.cn/plugin#1.0.6) | 选中代码问答、插件自动更新 |
| 2023-11-27 | [1.0.6](https://changelog.qoder.cn/plugin#1.0.5) | PHP 高亮、输入历史和登录修复 |
| 2023-11-22 | [1.0.5](https://changelog.qoder.cn/plugin#1.0.4) | 代码块新建文件 |
| 2023-11-17 | [1.0.4](https://changelog.qoder.cn/plugin#1.0.2) | Windows 7、Linux ARM64 兼容 |
| 2023-11-08 | [1.0.2](https://changelog.qoder.cn/plugin#1.0.1) | 缺陷修复 |
| 2023-10-29 | [1.0.1](https://changelog.qoder.cn/plugin#1.0.0) | 缺陷修复 |
| 2023-10-25 | [1.0.0](https://changelog.qoder.cn/plugin) | 续写、代码生成、单元测试、注释、解释、Java 排错和研发问答 |

---

## 六、Qoder CN CLI 完整时间线：134 条

根页面：[https://changelog.qoder.cn/cli](https://changelog.qoder.cn/cli)

| 日期 | 版本与官方条目 | 关键变化摘要 |
|---|---|---|
| 2026-11-06 | [1.1.84](https://changelog.qoder.cn/cli#cli-1184-session-compaction-and-mcp-status-display) | 会话压缩交接与 MCP 状态展示 |
| 2026-11-04 | [1.1.83](https://changelog.qoder.cn/cli#cli-1183-session-reliability-and-enterprise-mode-controls) | `/verify` 仅显式调用；企业可禁 Auto/YOLO；会话与 CodeMode 修复 |
| 2026-11-03 | [1.1.82](https://changelog.qoder.cn/cli#cli-1182-session-status-and-reconnection-fixes) | OSC 7501 状态上报、远端重连恢复 |
| 2026-10-29 | [1.1.81](https://changelog.qoder.cn/cli#cli-1181-codemode-and-session-continuity) | CodeMode、多步工具编排、长会话图片限制和续跑优化 |
| 2026-10-27 | [1.1.80](https://changelog.qoder.cn/cli#cli-1180-performance-and-auto-mode) | WebFetch、Subagent 启动和 Auto Mode 审批优化 |
| 2026-10-26 | [1.1.79](https://changelog.qoder.cn/cli#cli-1179-stability-and-context-loading) | 稳定性与上下文加载行为调整 |
| 2026-10-23 | [1.1.78](https://changelog.qoder.cn/cli#cli-1178-hook-reliability-and-file-encoding) | Hook 可靠性与文件编码保护 |
| 2026-10-22 | [1.1.77](https://changelog.qoder.cn/cli#cli-1177-session-reliability-and-slash-commands) | 会话可靠性、回复中更多 Slash 命令 |
| 2026-10-21 | [1.1.76](https://changelog.qoder.cn/cli#cli-1176-cache-token-usage-in-prompt-statistics) | 缓存 Token 用量统计等性能优化 |
| 2026-10-20 | [1.1.75](https://changelog.qoder.cn/cli#cli-1175-configurable-session-cleanup-and-faster-branch-command) | 可配置会话清理、 `/branch` 提速 |
| 2026-10-19 | [1.1.74](https://changelog.qoder.cn/cli#cli-1174-session-management-and-image-to-image-generation) | 会话管理和图生图 |
| 2026-10-16 | [1.1.73](https://changelog.qoder.cn/cli#cli-1173-use-sites-with-the-qoder-sites-command) | `qoder sites` 站点功能 |
| 2026-10-15 | [1.1.72](https://changelog.qoder.cn/cli#windows-sub-agent-startup-fixes-and-empty-session-exit-cleanup) | Windows 子 Agent 与空会话退出修复 |
| 2026-10-14 | [1.1.71](https://changelog.qoder.cn/cli#improved-model-list-loading-and-update-experience) | 模型列表加载和更新体验 |
| 2026-10-13 | [1.1.70](https://changelog.qoder.cn/cli#improved-model-response-reliability) | 模型响应可靠性 |
| 2026-10-12 | [1.1.69](https://changelog.qoder.cn/cli#improved-mcp-connection-stability-and-fixed-input-loss) | MCP 稳定性与输入丢失修复 |
| 2026-10-10 | [1.1.68](https://changelog.qoder.cn/cli#stability-fixes-for-sessions-task-cancellation-and-markdown-rendering) | 会话、任务取消、Markdown 修复 |
| 2026-10-09 | [1.1.67](https://changelog.qoder.cn/cli#improved-model-information-display) | 模型信息展示 |
| 2026-10-08 | [1.1.66](https://changelog.qoder.cn/cli#1.1.65) | 内置插件市场与稳定性修复 |
| 2026-09-30 | [1.1.65](https://changelog.qoder.cn/cli#1.1.64) | 性能和搜索体验 |
| 2026-09-25 | [1.1.64](https://changelog.qoder.cn/cli#performance-improvements) | 性能优化 |
| 2026-09-24 | [1.1.63](https://changelog.qoder.cn/cli#stability-and-reliability-fixes) | 稳定性与可靠性修复 |
| 2026-09-23 | [1.1.62](https://changelog.qoder.cn/cli#improved-auto-mode-review-flow-and-acp-tool-status-notifications) | Auto 审查与 ACP 工具状态通知 |
| 2026-09-22 | [1.1.61](https://changelog.qoder.cn/cli#goal-mode-and-input-handling-improvements) | Goal 与输入处理 |
| 2026-09-21 | [1.1.60](https://changelog.qoder.cn/cli#chinese-input-and-stability-fixes-in-terminals) | 终端中文输入与稳定性 |
| 2026-09-20 | [1.1.59](https://changelog.qoder.cn/cli#mermaid-diagrams-in-markdown-and-init-fixes) | Mermaid 与 `/init` 修复 |
| 2026-09-19 | [1.1.58](https://changelog.qoder.cn/cli#stability-improvements) | 稳定性提升 |
| 2026-09-19 | [1.1.57](https://changelog.qoder.cn/cli#hardened-automatic-git-checks) | 自动 Git 检查加固 |
| 2026-09-18 | [1.1.56](https://changelog.qoder.cn/cli#auto-mode-sites-and-bash-improvements) | Auto、Sites、Bash 优化 |
| 2026-09-17 | [1.1.55](https://changelog.qoder.cn/cli#improved-configuration-handling-and-skill-discovery) | 配置与技能发现 |
| 2026-09-16 | [1.1.54](https://changelog.qoder.cn/cli#sites-publishing-and-management-with-more-reliable-sessions) | Sites 发布管理及会话稳定性 |
| 2026-09-15 | [1.1.53](https://changelog.qoder.cn/cli#improved-session-name-display-and-history-browsing-interactions) | 会话名称和历史浏览 |
| 2026-09-14 | [1.1.52](https://changelog.qoder.cn/cli#improved-the-rename-and-btw-commands) | rename、btw 命令 |
| 2026-09-12 | [1.1.51](https://changelog.qoder.cn/cli#enhanced-mcp-connectivity-and-chinese-tool-support) | MCP 与中文工具支持 |
| 2026-09-11 | [1.1.50](https://changelog.qoder.cn/cli#enhanced-model-configuration-and-fixed-preview-and-session-resume-issues) | 个人版 BYOK、预览和恢复修复 |
| 2026-09-10 | [1.1.49](https://changelog.qoder.cn/cli#new-video-generation-tool-with-performance-and-reliability-improvements) | 视频生成、性能和可靠性 |
| 2026-09-09 | [1.1.48](https://changelog.qoder.cn/cli#clearer-permission-denial-feedback-and-support-model-call-limits) | 权限反馈、模型调用上限 |
| 2026-09-08 | [1.1.47](https://changelog.qoder.cn/cli#faster-startup-and-more-flexible-model-selection) | 启动和模型选择 |
| 2026-09-07 | [1.1.46](https://changelog.qoder.cn/cli#interactive-workflows-and-chinese-tui-support) | 交互式 Workflow、中文 TUI |
| 2026-09-05 | [1.1.45](https://changelog.qoder.cn/cli#performance-optimization) | 性能优化 |
| 2026-09-05 | [1.1.44](https://changelog.qoder.cn/cli#stability-fixes) | 稳定性修复 |
| 2026-09-04 | [1.1.43](https://changelog.qoder.cn/cli#remote-cloud-execution-and-path-handling-fixes) | 远程云端执行与路径修复 |
| 2026-09-03 | [1.1.42](https://changelog.qoder.cn/cli#performance-and-reliability-improvements) | 性能与可靠性 |
| 2026-09-02 | [1.1.41](https://changelog.qoder.cn/cli#stability-improvements-2) | 稳定性提升 |
| 2026-09-01 | [1.1.40](https://changelog.qoder.cn/cli#permission-mode-behavior-adjustments) | 权限模式行为调整 |
| 2026-09-01 | [1.1.39](https://changelog.qoder.cn/cli#external-providers-and-reliability-improvements) | 外部 Provider 与稳定性改进 |
| 2026-08-31 | [1.1.38](https://changelog.qoder.cn/cli#mcp-authentication-and-compaction-fixes) | MCP 认证与自动压缩修复 |
| 2026-08-30 | [1.1.37](https://changelog.qoder.cn/cli#permission-system-fixes) | 权限体系修复 |
| 2026-08-29 | [1.1.36](https://changelog.qoder.cn/cli#permission-system-consistency-overhaul) | 权限体系一致性重构 |
| 2026-08-29 | [1.1.35](https://changelog.qoder.cn/cli#terminal-setup-and-input-experience-improvements) | 终端配置与输入体验 |
| 2026-08-28 | [1.1.34](https://changelog.qoder.cn/cli#stability-improvements-3) | 稳定性提升 |
| 2026-08-28 | [1.1.33](https://changelog.qoder.cn/cli#skills-command-improvements-and-context-accuracy) | Skills 命令与上下文统计 |
| 2026-08-27 | [1.1.32](https://changelog.qoder.cn/cli#ultracode-mode-and-startup-speedup) | UltraCode 与启动加速 |
| 2026-08-26 | [1.1.31](https://changelog.qoder.cn/cli#auto-compaction-accounting-and-subagent-limits) | 自动压缩口径、子 Agent 限制 |
| 2026-08-25 | [1.1.30](https://changelog.qoder.cn/cli#permission-coverage-and-search-defaults) | 权限覆盖与检索默认行为 |
| 2026-08-24 | [1.1.29](https://changelog.qoder.cn/cli#history-rewind-after-compaction) | 压缩后历史回退 |
| 2026-08-21 | [1.1.28](https://changelog.qoder.cn/cli#skills-auto-loading-for-added-directories-and-mcp-approval-fix) | 新目录 Skills 自动加载、MCP 授权修复 |
| 2026-08-20 | [1.1.27](https://changelog.qoder.cn/cli#auto-mode-upgrade-and-spell-checking) | Auto 模式与拼写检查 |
| 2026-08-19 | [1.1.26](https://changelog.qoder.cn/cli#goal-command-tab-completion-and-worktree-improvements) | Goal、Tab 补全、Worktree |
| 2026-08-18 | [1.1.25](https://changelog.qoder.cn/cli#session-mentions-settings-redesign-and-login-fixes) | 会话 @ 提及、设置重构、登录修复 |
| 2026-08-17 | [1.1.24](https://changelog.qoder.cn/cli#tool-call-and-session-resume-fixes) | 工具调用与会话恢复 |
| 2026-08-15 | [1.1.23](https://changelog.qoder.cn/cli#tool-call-compatibility-and-display-improvements) | 工具调用兼容与展示 |
| 2026-08-14 | [1.1.22](https://changelog.qoder.cn/cli#command-guardrails-and-tool-call-reliability) | 命令防护与工具稳定性 |
| 2026-08-13 | [1.1.21](https://changelog.qoder.cn/cli#plan-confirmations-cross-session-messages-and-long-task-reliability) | Plan、跨会话消息、长任务 |
| 2026-08-12 | [1.1.20](https://changelog.qoder.cn/cli#prompt-draft-stashing-and-session-reliability-fixes) | 草稿暂存与会话稳定性 |
| 2026-08-11 | [1.1.19](https://changelog.qoder.cn/cli#cross-session-messaging-and-scheduled-task-budgets) | 跨会话消息、定时任务预算 |
| 2026-08-10 | [1.1.18](https://changelog.qoder.cn/cli#cleaner-status-hints-and-stability-fixes) | 状态提示与稳定性 |
| 2026-08-07 | [1.1.17](https://changelog.qoder.cn/cli#status-line-enhancements) | 状态栏增强 |
| 2026-08-06 | [1.1.16](https://changelog.qoder.cn/cli#auto-memory-and-stability-improvements) | 自动记忆与稳定性 |
| 2026-08-05 | [1.1.15](https://changelog.qoder.cn/cli#agent-teams-and-long-session-reliability) | Agent Teams 与长会话稳定性 |
| 2026-08-04 | [1.1.14](https://changelog.qoder.cn/cli#model-preferences-and-progress-display) | 模型偏好与进度显示 |
| 2026-08-03 | [1.1.13](https://changelog.qoder.cn/cli#session-browsing-and-scheduled-tasks) | 会话浏览与定时任务 |
| 2026-08-02 | [1.1.12](https://changelog.qoder.cn/cli#display-improvements-and-stability) | 展示与稳定性优化 |
| 2026-08-01 | [1.1.11](https://changelog.qoder.cn/cli#service-account-auth-and-session-scoped-tasks) | Service Account 与会话级任务 |
| 2026-07-31 | [1.1.10](https://changelog.qoder.cn/cli#session-credits-and-oauth-notice) | 会话 Credits 与 OAuth 提醒 |
| 2026-07-31 | [1.1.9](https://changelog.qoder.cn/cli#rename-skill-scanning-and-startup-improvements) | 重命名、技能扫描、启动优化 |
| 2026-07-29 | [1.1.8](https://changelog.qoder.cn/cli#loop-scheduling-upgrade-and-workflow-improvements) | Loop 调度与 Workflow |
| 2026-07-28 | [1.1.7](https://changelog.qoder.cn/cli#prompt-suggestion-toggle-and-stability-fixes) | 提示词建议开关与稳定性 |
| 2026-07-27 | [1.1.6](https://changelog.qoder.cn/cli#subtask-command-feedback-enhancements-and-configurable-directories) | 子任务命令、反馈和可配置目录 |
| 2026-07-24 | [1.1.5](https://changelog.qoder.cn/cli#mcp-enhancements-task-management-and-reliability-fixes) | MCP、任务管理与稳定性 |
| 2026-07-23 | [1.1.4](https://changelog.qoder.cn/cli#background-tasks-terminal-titles-and-input-enhancements) | 后台任务、终端标题、输入增强 |
| 2026-07-22 | [1.1.3](https://changelog.qoder.cn/cli#compression-mcp-and-tui-improvements) | 压缩、MCP、TUI |
| 2026-07-21 | [1.1.2](https://changelog.qoder.cn/cli#workflow-refinements) | 工作流与体验优化 |
| 2026-07-20 | [1.1.1](https://changelog.qoder.cn/cli#improvements) | 体验优化 |
| 2026-07-20 | [1.1.0](https://changelog.qoder.cn/cli#security-scan-model-management) | 安全扫描与模型管理 |
| 2026-07-17 | [1.0.48](https://changelog.qoder.cn/cli#shell-tui-experience-and-fixes) | Shell、TUI 与问题修复 |
| 2026-07-16 | [1.0.47](https://changelog.qoder.cn/cli#command-execution-shell-experience-exit-cleanup-and-hook-fixes) | 命令执行、Shell、退出清理与 Hook |
| 2026-07-15 | [1.0.46](https://changelog.qoder.cn/cli#input-experience-and-stability-improvements) | 输入体验与稳定性 |
| 2026-07-14 | [1.0.45](https://changelog.qoder.cn/cli#interaction-experience-and-startup-stability-improvements) | 交互与启动稳定性 |
| 2026-07-13 | [1.0.44](https://changelog.qoder.cn/cli#byok-configuration-and-rendering-improvements) | BYOK 与渲染 |
| 2026-07-10 | [1.0.43](https://changelog.qoder.cn/cli#thinking-stability-enhancements) | 思考稳定性 |
| 2026-07-10 | [1.0.42](https://changelog.qoder.cn/cli#startup-performance-and-worktree-experience-improvements) | 启动与 Worktree |
| 2026-07-09 | [1.0.41](https://changelog.qoder.cn/cli#workflow-skills-and-permission-improvements) | Workflow、Skills、权限 |
| 2026-07-08 | [1.0.40](https://changelog.qoder.cn/cli#custom-models-and-model-selector-enhancements) | 自定义模型与选择器 |
| 2026-07-07 | [1.0.39](https://changelog.qoder.cn/cli#feedback-image-attachments-and-experience-improvements) | 反馈图片附件与体验 |
| 2026-07-06 | [1.0.38](https://changelog.qoder.cn/cli#optimized-status-bar-and-model-prompts) | 状态栏与模型提示 |
| 2026-07-03 | [1.0.37](https://changelog.qoder.cn/cli#optimized-input-and-display) | 输入与显示 |
| 2026-07-02 | [1.0.36](https://changelog.qoder.cn/cli#improved-stability-and-user-experience) | 稳定性与体验 |
| 2026-07-01 | [1.0.35](https://changelog.qoder.cn/cli#plugin-marketplace-and-permission-mode-improvements) | 插件市场与权限模式 |
| 2026-06-30 | [1.0.34](https://changelog.qoder.cn/cli#enhanced-default-permission-mode-configuration-and-improved-user-experience) | 默认权限模式配置 |
| 2026-06-29 | [1.0.33](https://changelog.qoder.cn/cli#improved-plan-mode-and-model-experience) | Plan 与模型体验 |
| 2026-06-27 | [1.0.32](https://changelog.qoder.cn/cli#improved-stability-and-ui-experience) | 稳定性、API 错误和工具异常处理 |
| 2026-06-26 | [1.0.31](https://changelog.qoder.cn/cli#enhanced-dynamic-workflows-and-memory-function) | 动态 Workflow、规则与用户级 Memory |
| 2026-06-25 | [1.0.30](https://changelog.qoder.cn/cli#improved-network-proxy) | HTTP/HTTPS/SOCKS5 代理 |
| 2026-06-25 | [1.0.29](https://changelog.qoder.cn/cli#improved-startup-performance-and-model-reliability) | 启动、SSE 超时、上下文回退和 Hook |
| 2026-06-24 | [1.0.28](https://changelog.qoder.cn/cli#improved-model-list-caching) | 模型列表缓存 |
| 2026-06-24 | [1.0.27](https://changelog.qoder.cn/cli#improved-permissions-and-command-stability) | 权限与命令稳定性 |
| 2026-06-23 | [1.0.26](https://changelog.qoder.cn/cli#improved-welcome-page-and-fixed-stability-issues) | 欢迎页、运营模块、模型优惠提示及修复 |
| 2026-06-22 | [1.0.25](https://changelog.qoder.cn/cli#workflow-orchestration) | 工作流编排、后台通知、语音修复 |
| 2026-06-18 | [1.0.24](https://changelog.qoder.cn/cli#improved-model-panel-experience-and-fixed-session-recovery) | 模型面板与会话恢复 |
| 2026-06-17 | [1.0.23](https://changelog.qoder.cn/cli#improved-session-interruption-and-permission-experience) | 会话插话、权限信息和超大会话恢复 |
| 2026-06-16 | [1.0.22](https://changelog.qoder.cn/cli#ui-improvements) | Hook 展示、模型参数、权限提醒及 ACP 修复 |
| 2026-06-15 | [1.0.21](https://changelog.qoder.cn/cli#enhanced-skill-commands-and-models) | `/run`、`/verify`、`/effort` 和 Subagent 权限对齐 |
| 2026-06-13 | [1.0.20](https://changelog.qoder.cn/cli#fixed-context-warning-threshold) | 上下文警告阈值修复 |
| 2026-06-12 | [1.0.19](https://changelog.qoder.cn/cli#queue-progress-and-issue-fixes) | 排队进度、自动压缩、Subagent 展示 |
| 2026-06-11 | [1.0.18](https://changelog.qoder.cn/cli#improved-tls-trust-tui-and-stability) | 系统证书、CA、子 Agent transcript、终端兼容 |
| 2026-06-10 | [1.0.17](https://changelog.qoder.cn/cli#agent-sessions-enabled-by-default-permissions-upgrade-and-socks5-proxy) | Agent 会话默认开启、Permissions、SOCKS5 |
| 2026-06-10 | [1.0.16](https://changelog.qoder.cn/cli#stability-improvements-4) | npm 依赖修复 |
| 2026-06-09 | [1.0.15](https://changelog.qoder.cn/cli#plugin-path-placeholders-and-issue-fixes) | PLUGIN_ROOT/PLUGIN_DATA 与权限修复 |
| 2026-06-04 | [1.0.14](https://changelog.qoder.cn/cli#standalone-plan-mode-and-stability-improvements) | Plan 独立、衔接 Goal、Hook 修复 |
| 2026-06-03 | [1.0.13](https://changelog.qoder.cn/cli#model-list-activity-recommendations-and-plugin-improvements) | `--model-list`、排队恢复、权限与插件修复 |
| 2026-06-02 | [1.0.12](https://changelog.qoder.cn/cli#improved-yolo-mode-and-startup-performance) | YOLO、Auto 分类规则、启动及语音修复 |
| 2026-06-01 | [1.0.11](https://changelog.qoder.cn/cli#todowrite-and-ui-improvements) | TodoWrite 与 UI |
| 2026-05-30 | [1.0.10](https://changelog.qoder.cn/cli#voice-polishing-and-stability-improvements) | 语音润色、BYOK、Review 和 YOLO 提示 |
| 2026-05-29 | [1.0.9](https://changelog.qoder.cn/cli#revamped-yolo-mode-and-permission-improvements) | YOLO 全自动审批、`--tools` 多值及权限优化 |
| 2026-05-28 | [1.0.8](https://changelog.qoder.cn/cli#loop-and-hooks-are-now-generally-available) | `/loop`、定时任务、`/hooks` 正式开放 |
| 2026-05-27 | [1.0.7](https://changelog.qoder.cn/cli#performance-and-stability-improvements) | 延迟初始化、资源缓存、诊断快照 |
| 2026-05-26 | [1.0.6](https://changelog.qoder.cn/cli#image-search-streaming-speech-input-and-enhanced-plugin-capabilities) | ImageSearch、流式语音和插件能力 |
| 2026-05-25 | [1.0.5](https://changelog.qoder.cn/cli#stability-and-experience-optimizations) | 额度耗尽横幅、网络与语音稳定性 |
| 2026-05-25 | [1.0.4](https://changelog.qoder.cn/cli#stability-improvements-5) | npm tagged template 编码修复 |
| 2026-05-23 | [1.0.3](https://changelog.qoder.cn/cli#voice-remote-and-interface-fixes) | 语音、Remote 与界面修复 |
| 2026-05-22 | [1.0.2](https://changelog.qoder.cn/cli#goal-voice-and-stability-fixes) | Goal、语音、Worktree 和权限修复 |
| 2026-05-21 | [1.0.1](https://changelog.qoder.cn/cli#voice-and-stability-fixes) | ElicitationResponse Hook、语音与模型回退 |
| 2026-05-20 | [1.0.0](https://changelog.qoder.cn/cli#introducing-qoder-cn-cli-1-0) | 云端运行、RepoWiki、Voice、Goal、Agent SDK、Cloud Agents、多 Agent 编排 |

---

## 七、Agent SDK 完整时间线：18 条

根页面：[https://changelog.qoder.cn/agentsdk](https://changelog.qoder.cn/agentsdk)

| 日期 | 版本与官方条目 | 关键变化 |
|---|---|---|
| 2026-10-30 | [SDK 1.0.57](https://changelog.qoder.cn/agentsdk#sdk-1057-bundled-cli-update) | 内置 CLI 从 1.1.78 升至 1.1.81 |
| 2026-10-21 | [SDK 1.0.55](https://changelog.qoder.cn/agentsdk#sdk-1055-credential-renewal-improvements) | 凭据过期导致持续失败的修复 |
| 2026-10-20 | [SDK 1.0.54](https://changelog.qoder.cn/agentsdk#sdk-1054-session-stability-and-error-handling-improvements) | 会话关闭和收尾操作改进 |
| 2026-09-15 | [SDK 1.0.41](https://changelog.qoder.cn/agentsdk#control-request-timeout-identification-improvements) | 结构化识别控制请求超时 |
| 2026-09-05 | [SDK 1.0.34](https://changelog.qoder.cn/agentsdk#stability-improvements) | 稳定性修复 |
| 2026-09-04 | [SDK 1.0.33](https://changelog.qoder.cn/agentsdk#goal-and-sub-agent-control) | Goal 轮次动态配置；子 Agent 默认最大生成深度为 1，可环境变量调整 |
| 2026-09-01 | [SDK 1.0.32](https://changelog.qoder.cn/agentsdk#auto-mode-permission-checks) | Auto 权限校验 |
| 2026-09-01 | [SDK 1.0.31](https://changelog.qoder.cn/agentsdk#large-image-compaction-fix) | 超大图片导致压缩失败的修复 |
| 2026-08-29 | [SDK 1.0.30](https://changelog.qoder.cn/agentsdk#url-image-input-compatibility) | URL 图片输入兼容 |
| 2026-08-29 | [SDK 1.0.29](https://changelog.qoder.cn/agentsdk#base64-and-url-image-input) | Base64 与 URL 图片输入 |
| 2026-08-27 | [SDK 1.0.28](https://changelog.qoder.cn/agentsdk#stability-improvements-2) | 稳定性提升 |
| 2026-08-26 | [SDK 1.0.27](https://changelog.qoder.cn/agentsdk#authentication-stability) | 认证与令牌过期稳定性 |
| 2026-08-26 | [SDK 1.0.26](https://changelog.qoder.cn/agentsdk#plan-mode-and-runtime-control) | Plan Mode、代理、resolveModel、OpenHarmony ARM64 |
| 2026-08-19 | [SDK 1.0.25](https://changelog.qoder.cn/agentsdk#goal-and-plugin-control) | Goal 控制、按工作区启停插件 |
| 2026-08-18 | [SDK 1.0.24](https://changelog.qoder.cn/agentsdk#side-questions-memory-and-security-configuration) | 旁路提问、Memory、安全扫描、结构化工具结果 |
| 2026-08-17 | [SDK 1.0.23](https://changelog.qoder.cn/agentsdk#background-shell-task-control) | 后台 Shell 任务控制 |
| 2026-08-15 | [SDK 1.0.22](https://changelog.qoder.cn/agentsdk#context-and-session-recovery-improvements) | 上下文用量、指定消息恢复、拒绝详情与 Worker Runtime |
| 2026-08-13 | [SDK 1.0.21](https://changelog.qoder.cn/agentsdk#sdk-api-and-worker-runtime-compatibility) | 插件校验、会话预热、生效配置及 Electron ASAR 兼容 |

---

## 八、Cloud Agents CN 完整时间线：15 条

根页面：[https://changelog.qoder.cn/cloudagents](https://changelog.qoder.cn/cloudagents)

| 日期 | 版本与官方条目 | 关键变化 |
|---|---|---|
| 2026-10-30 | [v2026.10.30](https://changelog.qoder.cn/cloudagents#cloud-agents-20261030-connector-multimodal-and-data-access-updates) | 连接器、自定义 MCP、OSS 挂载、图像编辑、VideoGen、自然语言修改定时任务、多 Agent 模板 |
| 2026-10-18 | [v2026.10.18](https://changelog.qoder.cn/cloudagents#cloud-agents-20261018-runtime-environment-and-enterprise-management-updates) | 自定义镜像、企业业务空间、IM 配对授权、VPN 私网访问 |
| 2026-09-18 | [V1.0.0](https://changelog.qoder.cn/cloudagents#agent-as-a-service-accelerate-10-from-idea-to-production) | Agent as a Service 正式 1.0；Agents API、多入口、Forward 交付、QCA 助手 |
| 2026-09-10 | [V0.8.0](https://changelog.qoder.cn/cloudagents#advisor-evaluation-and-resource-management-enhancements) | Advisor、通用 Git、评测控制台、Skill 配额和资源搜索 |
| 2026-08-06 | [V0.7.0](https://changelog.qoder.cn/cloudagents#feature-updates-and-experience-improvements) | Browser Use、QCA 配置建议、按轮次 Credits 明细 |
| 2026-07-23 | [V0.6.0](https://changelog.qoder.cn/cloudagents#feature-updates-and-experience-improvements-2) | Batch API、Schedule 独立会话、自然语言 Skill、GitHub 挂载 |
| 2026-07-15 | [V0.5.0](https://changelog.qoder.cn/cloudagents#console-forward-mode-and-experience-enhancements) | Forward Mode 控制台、调试器、可观测、Memory Store、图片识别 |
| 2026-07-07 | [V0.1.0](https://changelog.qoder.cn/cloudagents#forward-mode-general-availability-delivering-agents-to-enterprise-end-users) | Forward Mode 正式发布；Template、Identity、Schedule、IM Channel |
| 2026-07-05 | [V0.0.8](https://changelog.qoder.cn/cloudagents#event-driven-visual-capabilities-make-agents-more-proactive) | ImageSearch/ImageGen、Webhook、上下文窗口、更多文件类型 |
| 2026-06-30 | [V0.0.7](https://changelog.qoder.cn/cloudagents#clouduse-launches-let-agents-use-the-cloud-with-a-machine-identity) | Cloud Use、机器身份调用云 API、技能市场、MCP 凭据与装配 |
| 2026-06-18 | [V0.0.6](https://changelog.qoder.cn/cloudagents#self-hosted-sandboxes-mcp-connectors-and-initialization-scripts) | 自托管沙箱、MCP Connector、初始化脚本 |
| 2026-06-14 | [V0.0.5](https://changelog.qoder.cn/cloudagents#multi-agent-collaboration-cross-session-memory-and-scheduled-tasks) | 多 Agent Mailbox、环境变量、Dreaming 记忆、定时任务 |
| 2026-06-10 | [V0.0.4](https://changelog.qoder.cn/cloudagents#github-repository-integration-and-model-tool-capability-upgrades) | GitHub、多个模型、自定义 Agent 工具及体验修复 |
| 2026-06-09 | [V0.0.3](https://changelog.qoder.cn/cloudagents#cloud-agents-cn-officially-released) | Cloud Agents CN 正式发布；声明式 Agent、长程任务、全托管 |
| 2026-05-28 | [V0.0.2](https://changelog.qoder.cn/cloudagents#qoder-cloud-agents-beta-release) | Beta 公测；Agent API、Sandbox、最长 26 小时 Session、内置工具 |

---

## 九、QoderWake CN 完整时间线：86 条

根页面：[https://changelog.qoder.cn/qoderwake](https://changelog.qoder.cn/qoderwake)

> 该页明确说明：日期以 **CN 生产发布完成时间（北京时间）**为准；早期已部署 RC 版本保留原始版本号。不要直接拿国际站同版本日期替换。

| 日期 | 版本与官方条目 | 关键变化摘要 |
|---|---|---|
| 2026-11-06 | [1.2.13](https://changelog.qoder.cn/qoderwake#qoderwake-1-2-13-startup-and-task-reliability-fixes) | 启动、历史数据、Skill 更新、WakerFlow 与群组任务修复 |
| 2026-11-06 | [1.2.12](https://changelog.qoder.cn/qoderwake#qoderwake-1-2-12-tasks-home-and-cross-account-collaboration) | 任务首页、跨账号群组、语言跟随、Skill 安全审核 |
| 2026-11-05 | [1.2.11](https://changelog.qoder.cn/qoderwake#qoderwake-1-2-11-memory-privacy-and-experience-improvements) | 记忆隐私与使用体验 |
| 2026-11-04 | [1.2.10](https://changelog.qoder.cn/qoderwake#qoderwake-1-2-10-waker-experience-and-group-stability-improvements) | @Waker 与群组稳定性 |
| 2026-11-02 | [1.2.9](https://changelog.qoder.cn/qoderwake#qoderwake-1-2-9-conversation-performance-and-update-improvements) | 会话性能与更新体验 |
| 2026-10-30 | [1.2.7](https://changelog.qoder.cn/qoderwake#qoderwake-1-2-7-page-performance-and-im-stability-improvements) | 页面性能与 IM 稳定性 |
| 2026-10-28 | [1.2.6](https://changelog.qoder.cn/qoderwake#qoderwake-1-2-6-wecom-experience-and-task-stability) | 企业微信与任务稳定性 |
| 2026-10-28 | [1.2.5](https://changelog.qoder.cn/qoderwake#1.2.4) | 加载与多会话稳定性 |
| 2026-10-28 | [1.2.4](https://changelog.qoder.cn/qoderwake#1.2.3) | 远端 Skill 试用与跨设备体验 |
| 2026-10-27 | [1.2.3](https://changelog.qoder.cn/qoderwake#1.2.2) | 飞书个人分身与群组任务稳定性 |
| 2026-10-25 | [1.2.2](https://changelog.qoder.cn/qoderwake#1.2.1) | 群组任务、浏览器连接器与提示修复 |
| 2026-10-24 | [1.2.1](https://changelog.qoder.cn/qoderwake#1.2.0) | 稳定性修复 |
| 2026-10-24 | [1.2.0](https://changelog.qoder.cn/qoderwake#1.1.13) | @Waker 连接 Waker 群组与 WakerFlow 公测 |
| 2026-10-20 | [1.1.13](https://changelog.qoder.cn/qoderwake#1.1.12) | 主动响应与自定义模型 |
| 2026-10-16 | [1.1.12](https://changelog.qoder.cn/qoderwake#1.1.11) | 消息、记忆与运行稳定性 |
| 2026-10-16 | [1.1.11](https://changelog.qoder.cn/qoderwake#1.1.10) | 自动任务结果推送与模型设置 |
| 2026-10-14 | [1.1.10](https://changelog.qoder.cn/qoderwake#1.1.9) | 群组协作与登录恢复 |
| 2026-10-14 | [1.1.9](https://changelog.qoder.cn/qoderwake#group-任务与远端管理体验优化) | 群组任务与远端管理 |
| 2026-10-12 | [1.1.8](https://changelog.qoder.cn/qoderwake#侧边聊天与-group-协作) | 侧边聊天与群组协作 |
| 2026-10-08 | [1.1.7](https://changelog.qoder.cn/qoderwake#1.1.6) | 群聊答疑与钉钉体验 |
| 2026-09-29 | [1.1.6](https://changelog.qoder.cn/qoderwake#1.1.4) | 录制学习更新指引与稳定性 |
| 2026-09-28 | [1.1.4](https://changelog.qoder.cn/qoderwake#1.1.3) | 个人分身与 Wakey |
| 2026-09-26 | [1.1.3](https://changelog.qoder.cn/qoderwake#1.1.2) | 内置 Qoder CLI 更新 |
| 2026-09-24 | [1.1.2](https://changelog.qoder.cn/qoderwake#1.1.1) | 云电脑、跨设备与钉钉授权 |
| 2026-09-22 | [1.1.1](https://changelog.qoder.cn/qoderwake#1.1.0) | Wakey、分身学习与更新修复 |
| 2026-09-22 | [1.1.0](https://changelog.qoder.cn/qoderwake#1.0.17) | 云电脑、个人数字分身、Wakey、录制学习 |
| 2026-09-21 | [1.0.17](https://changelog.qoder.cn/qoderwake#1.0.16) | CN 安装包重新发布 |
| 2026-09-21 | [1.0.16](https://changelog.qoder.cn/qoderwake#1.0.15) | 群聊答疑、IM 接入与消息处理 |
| 2026-09-20 | [1.0.15](https://changelog.qoder.cn/qoderwake#1.0.14) | 群组任务、消息与运行稳定性 |
| 2026-09-18 | [1.0.14](https://changelog.qoder.cn/qoderwake#1.0.13) | 自动任务、群组协作与插件 |
| 2026-09-17 | [1.0.13](https://changelog.qoder.cn/qoderwake#1.0.12) | 插件、@Waker 与对话体验 |
| 2026-09-17 | [1.0.12](https://changelog.qoder.cn/qoderwake#1.0.11) | 远端 Waker 交互与会话启动 |
| 2026-09-16 | [1.0.11](https://changelog.qoder.cn/qoderwake#1.0.10) | IM 跨会话消息与会话稳定性 |
| 2026-09-15 | [1.0.10](https://changelog.qoder.cn/qoderwake#1.0.9) | WakerFlow 完整对话与 Connector |
| 2026-09-12 | [1.0.9](https://changelog.qoder.cn/qoderwake#1.0.7) | 桌面文件操作与自动更新 |
| 2026-09-10 | [1.0.7](https://changelog.qoder.cn/qoderwake#1.0.6) | 钉钉语音响应与任务体验 |
| 2026-09-10 | [1.0.6](https://changelog.qoder.cn/qoderwake#1.0.5) | WakerFlow 历史载入、知识库批量绑定续办 |
| 2026-09-09 | [1.0.5](https://changelog.qoder.cn/qoderwake#1.0.4) | Connector 可编辑诊断草稿 |
| 2026-09-07 | [1.0.4](https://changelog.qoder.cn/qoderwake#1.0.3) | 会话产物栏与会话跟随 |
| 2026-09-05 | [1.0.3](https://changelog.qoder.cn/qoderwake#1.0.2) | Waker 分享正式发布 |
| 2026-09-03 | [1.0.2](https://changelog.qoder.cn/qoderwake#1.0.1) | 语义会话标题 |
| 2026-09-02 | [1.0.1](https://changelog.qoder.cn/qoderwake#1.0.0) | Skill 管理与远程 Waker 创建 |
| 2026-09-02 | [1.0.0](https://changelog.qoder.cn/qoderwake#0.4.5) | QoderWake 1.0：Waker 群组、自主工作、WakerFlow |
| 2026-08-31 | [0.4.5](https://changelog.qoder.cn/qoderwake#0.4.4) | 群聊停滞回复恢复、子任务结果返回主任务 |
| 2026-08-29 | [0.4.4](https://changelog.qoder.cn/qoderwake#0.4.3) | 修复钉钉个人号单聊部分消息无回复 |
| 2026-08-28 | [0.4.3](https://changelog.qoder.cn/qoderwake#0.4.2) | 消息来源与钉钉长回复 |
| 2026-08-27 | [0.4.2](https://changelog.qoder.cn/qoderwake#0.4.1) | 群组产物面板、列表与工具冲突修复 |
| 2026-08-27 | [0.4.1](https://changelog.qoder.cn/qoderwake#0.3.9) | CN 安装包重新发布 |
| 2026-08-27 | [0.3.9](https://changelog.qoder.cn/qoderwake#0.3.8) | 群聊 @Waker 与任务文件投递修复 |
| 2026-08-25 | [0.3.8](https://changelog.qoder.cn/qoderwake#0.3.7) | 钉钉文档操作与可靠性修复 |
| 2026-08-24 | [0.3.7](https://changelog.qoder.cn/qoderwake#0.3.6) | IM 群聊专家答案直接送达提问人 |
| 2026-08-24 | [0.3.6](https://changelog.qoder.cn/qoderwake#0.3.5) | @Waker 配对与 Console 对话修复 |
| 2026-08-19 | [0.3.5](https://changelog.qoder.cn/qoderwake#0.3.4) | 新版群组、定时任务与群技能同步 |
| 2026-08-19 | [0.3.4](https://changelog.qoder.cn/qoderwake#0.3.3) | 群聊 @Waker 带附件回复 |
| 2026-08-18 | [0.3.3](https://changelog.qoder.cn/qoderwake#0.3.2) | @Waker 正式发布、会话与登录修复 |
| 2026-08-18 | [0.3.2](https://changelog.qoder.cn/qoderwake#0.3.1) | 会话停止与权限审批修复 |
| 2026-08-15 | [0.3.1](https://changelog.qoder.cn/qoderwake#0.3.0) | 钉钉消息应答可靠性 |
| 2026-08-14 | [0.3.0](https://changelog.qoder.cn/qoderwake#0.2.8) | 长期记忆自动沉淀、离线设备解绑 |
| 2026-08-12 | [0.2.8](https://changelog.qoder.cn/qoderwake#0.2.7) | 对话、审批与 IM 体验 |
| 2026-08-12 | [0.2.7](https://changelog.qoder.cn/qoderwake#0.2.6) | **CN 发布版本回退：恢复至 0.2.5 功能版本** |
| 2026-08-12 | [0.2.6](https://changelog.qoder.cn/qoderwake#0.2.5) | 控制台对话升级、工具权限审批更灵活 |
| 2026-08-06 | [0.2.5](https://changelog.qoder.cn/qoderwake#0.2.4) | 钉钉机器人扫码接入、额度耗尽提示 |
| 2026-08-04 | [0.2.4](https://changelog.qoder.cn/qoderwake#0.2.3) | 连接器链接与会话切换 |
| 2026-08-03 | [0.2.3](https://changelog.qoder.cn/qoderwake#0.2.2) | 连接器市场与群组协作修复 |
| 2026-08-03 | [0.2.2](https://changelog.qoder.cn/qoderwake#0.2.1) | 模型额度领取与用量面板 |
| 2026-08-01 | [0.2.1](https://changelog.qoder.cn/qoderwake#0.2.0) | 登录保护与一键更新 |
| 2026-07-31 | [0.2.0](https://changelog.qoder.cn/qoderwake#0.1.33) | 群聊答疑专员正式发布 |
| 2026-07-30 | [0.1.33](https://changelog.qoder.cn/qoderwake#0.1.31) | 日常体验与稳定性 |
| 2026-07-23 | [0.1.31](https://changelog.qoder.cn/qoderwake#0.1.30) | 钉钉配对与渠道管理 |
| 2026-07-22 | [0.1.30](https://changelog.qoder.cn/qoderwake#0.1.29) | 问题反馈体验 |
| 2026-07-21 | [0.1.29](https://changelog.qoder.cn/qoderwake#0.1.28) | 登录、会话状态与 IM 页面 |
| 2026-07-21 | [0.1.28](https://changelog.qoder.cn/qoderwake#0.1.27) | 宽屏卡片、钉钉说明、macOS 退出提示 |
| 2026-07-20 | [0.1.27](https://changelog.qoder.cn/qoderwake#0.1.25) | 钉钉配对与任务体验 |
| 2026-07-19 | [0.1.25](https://changelog.qoder.cn/qoderwake#0.1.24) | Qwen3.8-Max-Preview 错峰、模型介绍与稳定性 |
| 2026-07-17 | [0.1.24](https://changelog.qoder.cn/qoderwake#0.1.23) | 未读角标、Workflow Studio、IM 渠道 |
| 2026-07-17 | [0.1.23](https://changelog.qoder.cn/qoderwake#0.1.19) | 群组、项目与 IM 接入 |
| 2026-07-07 | [0.1.19](https://changelog.qoder.cn/qoderwake#0.1.18) | 自动任务恢复、计划重建、模型运行时参数 |
| 2026-07-06 | [0.1.18](https://changelog.qoder.cn/qoderwake#0.1.12) | IM 接入、角色模板与协作 |
| 2026-06-26 | [0.1.12](https://changelog.qoder.cn/qoderwake#0.1.9) | 任务管理、WakerFlow 与会话稳定性 |
| 2026-06-25 | [0.1.9](https://changelog.qoder.cn/qoderwake#0.1.5) | Waker 协作、记忆与 IM |
| 2026-06-23 | [0.1.5](https://changelog.qoder.cn/qoderwake#0.1.2) | IM 控制、群组协作与权限管理 |
| 2026-06-18 | [0.1.2](https://changelog.qoder.cn/qoderwake#0.1.0) | Windows 安装包、连接器与群组体验 |
| 2026-06-16 | [0.1.0](https://changelog.qoder.cn/qoderwake#0.0.1-rc.32) | Waker 群组、IM 协作与记忆成长 |
| 2026-05-28 | [0.0.1-rc.32](https://changelog.qoder.cn/qoderwake#0.0.1-rc.31) | CN 安装包更新 |
| 2026-05-28 | [0.0.1-rc.31](https://changelog.qoder.cn/qoderwake#0.0.1-rc.30) | CN 下载与内置 CLI 更新 |
| 2026-05-28 | [0.0.1-rc.30](https://changelog.qoder.cn/qoderwake) | CN 早期生产版本：Waker、自动任务与工具、项目协作 |

---

## 十、Mobile CN：3 条

| 日期 | 平台、版本与官方条目 | 关键变化 |
|---|---|---|
| 2026-11-04 | [Android 0.8.0](https://changelog.qoder.cn/mobile/android) | 首页输入/语音入口、模型状态、历史会话、计划审批、文本选择及横屏修复 |
| 2026-10-30 | [iOS 1.44.0](https://changelog.qoder.cn/mobile/ios) | 任务列表缓存、新建任务输入、GitHub 选择器、语音任务、iPhone Duo |
| 2026-10-30 | [Harmony 0.8.0](https://changelog.qoder.cn/mobile/harmony) | 输入与语音入口、独立草稿、模型状态、离线恢复、附件上传、权限审批及用量详情修复 |

---

## 十一、国际站版本线：仅作边界识别

实际核对到国际站官方入口：[Qoder 更新日志](https://qoder.com/zh/changelog)。

| 产品线 | 本次读取到的国际站记录范围 | 与 CN 的关系 |
|---|---|---|
| 全新 Qoder | 26 条，Qoder 0.1.0–0.5.6 | 版本基本相同；个别发布日期不同，例如 0.2.1 国际站为 2026-09-08，CN 为 2026-09-07 |
| Qoder IDE | 120 条，2025-08-21 的 0.1.15 至 2026-11-07 的 1.39.1 | 包含国际版更早期历史，不能与 CN IDE 的 53 条简单按版本号拼接 |
| Qoder CLI | 186 条，2025-10-15 的 0.1.0 至 2026-11-06 的 1.1.84 | CN 134 条从 1.0.0 起；国际站另保留 0.1.x、0.2.x |
| JetBrains | 47 条，2025-11-12 的 0.5.0 至 2026-11-05 的 2026.1105.86773115 | 与 CN 插件 114 条是不同版本序列 |
| Agent SDK | 18 条 | 日期和版本与 CN 本次核对一致 |
| Cloud Agents | 15 条 | 版本基本一致；V0.0.3 发布日期国际站与 CN 相差一天 |
| QoderWake | 111 条 | CN 页面按 CN 生产完成时间记日期，不能与国际站同版本日期混用 |

这些记录用于确认“存在地区版本线差异”，未将其伪合并为一条连续路线图。国际站各版本的完整逐条展开不属于本文件 CN 时间线范围；未获取字段不作补全。

---

## 十二、可直接用于竞争分析的演进信号

### 官方事实

- Qoder CN 从编码插件和 IDE，扩展到 Desktop、CLI、Mobile、Agent SDK、Cloud Agents、QoderWake 的多入口产品家族。
- 统一账号和 Credits 是 2026 年明确推进的商业化主线；2026-06-20 的官方条目直接写明“一份订阅，全产品通用”。
- 新 Desktop 正承接 IDE Quest、QoderWork、WorkBuddy、Codex 等数据或工作流迁移。
- Agent 能力从编码扩展到 Browser Use、Computer Use、跨设备协作、云端执行、IM 数字员工、Office/站点/多媒体创作。
- 企业管控持续增强，包括模型策略、插件下发、审批、完全访问禁用、Auto/YOLO 禁用、审计、VPC、PDC。
- 官方存在真实下线、改名和回退记录：VSC Deprecated、Quest 视窗下线、QoderWork 停运预告、Qoder CN IDE 改名、QoderWake 0.2.7 回退。

### 仅属研究推断

- **推断：** 这些迁移和统一计量动作显示 Qoder CN 正在把多个编码入口收敛到一个 Agent 平台与账号商业体系下。依据是统一 Credits、Desktop 数据导入、Quest 迁移、QoderWork 迁移建议；官方没有使用“战略收敛成功”之类结论。
- **推断：** Agent SDK、Cloud Agents 与服务账号使 Qoder 具备平台型集成和用量计费入口；官方未披露收入结构，不能推断占比。
- **不可推断：** Quest 下线、QoderWork 停运或 QoderWake 回退等于“产品路线失败”。官方未提供足够证据支持这种评价。

---

## 十三、抓取与解释限制

| 项目 | 限制 |
|---|---|
| 长页文本抓取 | 普通抓取对部分页面只返回前约 20 KB；已通过同一官方页面公开 HTML 补齐，不声称普通抓取一次即覆盖全史。 |
| 动态页面 | 一次 Pricing 浏览器会话回到 `about:blank`，未据此作页面结论；版本证据来自官方 Changelog 文本和公开 HTML。 |
| 国际站 | 已识别并核对版本线，但没有把不同地区发布日期、不同插件版本号强行合并进 CN 的 449 条时间线。 |
| 旧条目品牌 | 旧条目可能经过品牌改写，不能据当前文字还原当时市场名称。 |
| 回退原因 | QoderWake 0.2.7 仅披露“恢复至 0.2.5 的功能版本”，未披露原因，标记官方页未披露。 |
| 编号缺口 | 多条产品线存在跳号；不能据此断言缺失编号从未发布。 |
| 登录与授权 | 未等待人工接管，未提交表单，未访问需要授权的订单、用量或企业控制台。 |

---

## Sources

- [Qoder CN Desktop 更新日志](https://changelog.qoder.cn/app)
- [Qoder CN IDE 更新日志](https://changelog.qoder.cn/ide)
- [JetBrains 插件更新日志](https://changelog.qoder.cn/plugin)
- [Qoder CN CLI 更新日志](https://changelog.qoder.cn/cli)
- [Agent SDK 更新日志](https://changelog.qoder.cn/agentsdk)
- [Cloud Agents CN 更新日志](https://changelog.qoder.cn/cloudagents)
- [QoderWake CN 更新日志](https://changelog.qoder.cn/qoderwake)
- [Qoder Mobile CN Android](https://changelog.qoder.cn/mobile/android)
- [Qoder Mobile CN iOS](https://changelog.qoder.cn/mobile/ios)
- [Qoder Mobile CN Harmony](https://changelog.qoder.cn/mobile/harmony)
- [Qoder CN 下载与 QoderWork 运营调整](https://qoder.cn/download)
- [Qoder 国际站更新日志](https://qoder.com/zh/changelog)
