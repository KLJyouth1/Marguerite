# 开源桌面Agent生态深调研与Marguerite启示报告

## 摘要

本次调研以 deepseek-ai/deepseek-harness（HEAD bb6cdc3，0.3.0-rc.1）源码与两个同名 dsh-tier-router 插件的全量代码为一手底座，横向覆盖 open 系、CLI、harness、wiki/RAG、bot、工作流与画布共 70 余个项目，链接与代码锚点已落 CSV。五条结论：

第一，2026 年桌面 Agent 的主流形态已经收敛为"本地常驻控制面 + 可替换 harness + 插件树"，而不是"自带模型的 App"。OpenClaw 的 Gateway 是会话/路由/通道连接的唯一信源【已证实，官方文档】，DSH 则是 Electron 壳内嵌同一套 Cordis 插件树，Web/CLI/ACP/SDK 共用内核【已证实，apps/desktop/package.json、apps/cli/README.md】。

第二，最该抄的是 DSH 的"能力缝（capability seam）+ per-session preset + 分层配置覆盖"。preset 挂载实测约 3ms/600KB 每会话，且会话头记录创建时的 preset，恢复时按历史重建组合【已证实，.agents/notes/.../2026-08-03-per-session-agent-presets.md】。

第三，最该避的是把安全交给正则和"默认放行"。OpenCode 官方文档明确 external_directory 默认 allow；BruceLanLan 的 rm -rf 守卫是字符串正则，自身注释承认 `sudo`/runner 参数变体可绕过【已证实，两处原文】。DSH 的 read-only / workspace-write / danger-full-access 三档 + 平台原生后端才是正确底座。

第四，两个 dsh-tier-router 是"不改内核"的两种范式：Bl 版改写 session 请求头（agent/inbox/inserted + plan 事件），ZZ 版注册虚拟 provider 走 registerAdapter + prepareCall().stream()，后者还带 contextGuard、双分母计数与 20 条决策环形缓冲【已证实，逐文件读过】。对 Marguerite 的启示是：路由、限流、审计都应做成 adapter 级插件，别进主循环。

第五，协议层已经标准化到可以"不造轮子"：ACP（JSON-RPC stdio）管 agent↔客户端，MCP 管工具/资源，Typert Remote 管自家 Client↔Host；三者在 DSH 里同时存在且边界清晰【已证实，packages/acp、packages/mcp、docs/api-gateway.md】。

## 一、一页式结论与判断口径

这一章先给结论，后面各章给证据。判断口径统一为三级：【已证实】指有本地源码文件行号、官方仓库文件、官方文档原句或可复核的外部页面支撑；【合理怀疑/推断】指先列出触发怀疑的具体文件与片段，再给出推断，并明确"未确证"；【未核/未获取到】指本环境无法取得的东西，不下结论。涉及 star 数、版本、社区帖子的一律标为二手。

### 最该抄的五件事

一是"一个内核、多种壳"。DSH 的 `dsh` 是唯一受支持的 Node 启动器，web / headless / acp / sdk / sdk-minimal / tui 都只是 profile，SDK 与 ACP 不是独立二进制；`desktop` 是 Electron 保留名，CLI 拒绝启动它【已证实，apps/cli/README.md:5、:11-21】。Marguerite 若现在把"桌面窗口"和"agent 运行时"写在一起，应尽早拆成 Host 进程 + 可插拔 Client（Web/桌面/Tray/远程手机），这是 DSH、OpenClaw、OpenHands 三家共同收敛的形状【已证实，OpenHands 文档：Agent Canvas 可连本机/VM/Docker/Cloud】。

二是"能力缝 + 依赖注入 + 可回滚副作用"。DSH 把 fs、shell、sandbox、llm、session 都定义成 Service Definition / Provider / Consumer 三段， Provider 指向远程沙箱时可连带搬走 Bash、PTY、LSP，而不是分别 fork 每个工具【已证实，packages/sandbox/README.md:12、.agents/notes 中 capability-seams 设计笔记引用】。

三是"每会话 agent 组合"。preset 是一个含 `agent.cordis.yml` 的目录，挂进该 agent 的 scope context；Host 只保留一份共享循环与注册表，Agent 平面每会话一份；会话头记录创建时的 preset，`agent-preset/selected` 事件记录之后的空会话切换，恢复时按历史组合重建【已证实，2026-08-03-per-session-agent-presets.md】。

四是"配置分层与可见的组合"。profile 的组合顺序是：各 bundle 按 `dsh.profile.bundles` 顺序 → profile 的 `cordis.patch.yml` → `$DSH_HOME/cordis.patch.yml` → `--patch` 覆盖层，且可用 `--dump-config` / `--dump-config-schema` 在不启动的情况下查看最终树【已证实，apps/cli/README.md:38-49】。

五是"插件所有权与备份"。BruceLanLan 的 preset 同步用 `.dsh-tier-router-managed` 标记文件区分"包管理"与"用户自有"目录，用户改过的目录先备份成 `tiered.backup-<timestamp>` 再覆盖，同步后校验字节一致【已证实，lib/preset-sync.js:65-111】。这是桌面端升级时最缺、也最便宜的一块。

### 最该避的五件事

一是默认放行外部目录与"最后一条规则命中"的隐式语义。OpenCode 官方文档写明 `external_directory` 默认 allow，"外部路径不会提示，除非你加规则"，且规则是 last-match-wins、加载顺序为低优先级→全局→agent【已证实，opencode.ai/docs/permissions/】。桌面端用户看不懂这种叠加，必须给"有效权限"的可视化终态。

二是用正则做安全判定。Bl 版 `hasRecursiveForceRm` 的注释自己写了"`sudo`、runner 参数、反斜杠转义仍会执行 rm"，而 `HIGH_IMPACT_COMMAND` 里又含 `sudo` 本身——两者靠"先 rm 规则后通用规则"的顺序兜底，任何新 runner 都会漏【已证实，lib/pure.js:15-66】。

三是把插件当受信任代码。deepseekharness.io 的插件页自己写着"插件是安装时就在你机器上运行的第三方代码；收录不代表背书"【已证实，该页原句】。DSH 的 `allowBuilds` 是 deny-by-default，但 JS 插件仍在宿主进程内执行、未注入 fs 不等于没有 OS 级文件权限【已证实，pnpm-workspace.yaml:32-68 与二手架构解析一致】。

四是把"画布"做成自研渲染器。Excalidraw/tldraw/A2UI 已经把"agent 产出声明式场景"这件事标准化，自研只会在协同、导出、无障碍上长期欠债【合理怀疑/推断：基于 Excalidraw 场景 JSON + setScene、A2UI 声明式 UI 的公开设计；自研成本未量化，未确证】。

五是把文档当营销页。DSH 把 1651 个 docs 文件、4496 个 `.agents/notes` 设计笔记随包发布，并用 `verify-md-links`、`doc-typecheck`、`verify-md-wrap` 当 CI 门禁【已证实，package.json scripts 与 apps/cli/README.md:57-61】；对比之下多数桌面项目的"架构文档"在一次重构后即失效。

### 证据强度总览

表1：一手证据集中在 DSH 与两个 router，其余项目多为官方文档级

| 对象 | 证据层级 | 落到文件/原句 | 缺口 |
|---|---|---|---|
| deepseek-harness | 源码+笔记+CI | 约 20 个文件逐行读 | 本地安装未核实 |
| BruceLanLan router | 全量 19 文件 | lib/pure.js、preset-sync.js | 无真实 issue 编号 |
| ZhangZhangCo router | 全量 31 文件 | router.js、jev.js、RESULTS.md | 无人工标签准确率 |
| OpenClaw | 官方文档+博客 | security 页、introducing 博客 | 仓库代码未获取 |
| OpenCode | 官方权限文档 | last-match、external_directory | 源码未获取 |
| Claude Code | 官方 hooks 文档 | stdin JSON、exit 2 | 闭源 |
| 其余 A–E 项目 | 官方站点/二手 | 见第十二章链接 | 多数未读源码 |

## 二、完整链接清单与使用方法

完整清单已按"项目名、类别、主链接、关键文件/代码链接、问题反馈链接、许可、与桌面端关系、备注"八列落为 CSV，共 72 条项目记录，路径见文末。本章说明清单的读法与几条使用警告，避免误用。

清单里的"关键文件/代码链接"分三种可信度。第一种是本次实际打开并逐行读过的一手文件，主要是 `deepseek-ai/deepseek-harness` 的 `apps/cli/README.md`、`apps/desktop/package.json`、`pnpm-workspace.yaml`、`packages/{mcp,sandbox,preset,compaction,subagent,acp}/README.md`、`packages/sandbox/sandbox-policy/src/index.ts`、`packages/preset/agent-preset-registry/src/index.ts`、`packages/mcp/mcp-client/src/index.ts`，以及 `.agents/notes/archived/{feature,architecture}/` 下 6 篇设计笔记；两个 router 的全部 js/yml/测试文件。第二种是官方文档深链（OpenClaw security、OpenCode permissions、Claude Code hooks、Tauri capabilities、Gemini CLI docs、OpenHands docs），内容已读但非源码。第三种只是仓库入口或文档首页，本环境未取到源码，清单备注里写明"未获取源码"，不得据此下代码级结论。

许可一栏凡写"未核""按目录核""历史"的，都表示许可来自二手描述或仓库存在目录级异化（典型如 LangChain 系、LobeChat、n8n 的 Sustainable Use License、tldraw 的自定义商业许可、RAGFlow 的 Apache 附加条款）。桌面端若要把这些项目打包分发或嵌入，必须在合并前逐个读 LICENSE 文件，不能用清单代替法务判断【合理怀疑/推断：基于这些项目公开的许可模式；具体条款未逐文件核对，未确证】。

几个容易踩的清单陷阱需要点名。其一，`dsh-tier-router` 有两个同名仓库，owner 不同、实现完全不同，清单分两行，正文第五章分开写。其二，`deepseek-cli` 未能定位唯一"官方"仓库，清单按"社区项目群"记录 topic 与 npm 搜索入口，不声称存在某个特定仓库。其三，OpenClaw 的 star 数在二手来源中出现 100k、191k、346k、370k、385k 等多个值，本环境未取到 GitHub 实时计数，清单与正文都不给数字。其四，`Hmbown/DeepSeek-TUI`、`ruvnet/ruflo`、`NousResearch/hermes-agent` 的仓库归属与路径来自二手线索，未获取源码核实。其五，Minke（`lencx/Minke`）是把 DSH Web 架构装进桌面的第三方壳，其"执行环境留在本地"的说法来自发布说明二手转述。

## 三、A 类：open 系与 CLI 深读

A 类的共同结论是：CLI 已经不再是"终端里的聊天框"，而是可被桌面端当作本地 agent server 驱动的标准进程；桌面端的差异化不在"能不能跑 agent"，而在权限呈现、会话恢复和多通道接入。

### openclaw/openclaw：控制面即产品

链接 https://github.com/openclaw/openclaw ，官方 https://openclaw.ai ，文档 https://docs.openclaw.ai ，发布博客 https://openclaw.ai/blog/introducing-openclaw ，许可 MIT（官方文档与博客自述）。架构级事实【已证实，docs.openclaw.ai 原句】："The Gateway is the single source of truth for sessions, routing, and channel connections"；单进程 Gateway 跑在用户自己机器上，Web Control UI 管 chat/config/sessions/nodes，iOS/Android 节点提供 camera、screen、voice；通道插件按需安装（Matrix、Nostr、Twitch、Zalo 等）；多 agent 路由按 agent/workspace/sender 隔离会话。模型与 agent harness 可作为插件替换，这一点与 DSH 的"一切皆插件"是同一取向，但 OpenClaw 的重心在"通道与常驻"，DSH 的重心在"Agent 运行时本身"。

安全事实【已证实，docs.openclaw.ai/gateway/security 与 introducing 博客】：常规安装 Gateway 只绑 loopback；未知 DM 发送者默认回配对码而非处理消息；群聊走 allowlist 且通常要求 @ 提及；容器镜像默认暴露绑定，需配合认证；发布时含"34 security-related commits"；官方原句"prompt injection is still an industry-wide unsolved problem"。另有一条值得注意的反例【已证实，安全页原句】："container images default to an exposed bind"——即"默认安全"只在宿主安装成立，容器部署会反转默认值，这正是桌面端打包成容器化分发时最容易丢的一层。

反馈的问题【已证实，官方自述】：prompt injection 未解；暴露绑定与认证需配套；权限被外部安全厂商批评为"缺少能表达细粒度信任边界的控制平面"（该批评来自 The New Stack 记者的转述，属二手，未读原文）。GitHub Issues 具体编号本环境未获取到，不编造。

我发现的问题【合理怀疑/推断，未确证】：Gateway 作为"唯一信源"意味着它一旦成为单点，桌面端离线、休眠、端口冲突都会直接表现为"整个 Agent 消失"；DSH 的 Web failure matrix 专门测了端口冲突与启动失败（apps/cli/README.md:71），说明这不是假想问题。OpenClaw 是否有对等的"降级为本地直连"路径，未获取到代码，未确证。

灵感与启示：把"通道"当成一等插件类型，而不是 if-else 的 adapter；把"配对码"当成桌面端与手机/远程设备连接的默认交互（DSH 0.3.0-rc.1 也加了二维码、登录链接、设备配对，属同一收敛）。桌面端可借鉴点：Tray 里显示 Gateway 状态与监听地址；首次启动强制 loopback；任何改为 0.0.0.0 的操作走二次确认并展示风险文案。

### sst/opencode：权限即配置，且配置有版本

链接 https://github.com/sst/opencode ，权限文档 https://opencode.ai/docs/permissions/ 。架构：C/S 解耦，服务端可被远程客户端驱动；`opencode.json`（全局 `~/.config/opencode/opencode.json` 与项目级）+ `AGENTS.md` 构成配置与指令层，模型无关，经 models.dev 统一模型元数据（后者来自二手汇总，未读源码）。

代码/配置级事实【已证实，官方权限文档原句】：规则由 `action`、`resource`、`effect`（allow/deny/ask）三字段组成；"The last matching rule wins"；加载顺序为低优先级配置→全局→agent 规则追加在最后；每个 agent 的基础策略是 `[{action:"*",resource:"*",effect:"allow"},{action:"read",resource:"*.env",effect:"ask"},…]`；工作区与非 root worktree 之外的路径先过 `external_directory`，而"The default policy allows `external_directory`"。同一页明确写出 `doom_loop is not current V2 Core permission action`——这与多篇二手教程仍在教"同一工具重复 3 次触发 doom_loop ask"直接冲突，二手信息已过期【已证实，官方文档 vs 二手教程的矛盾，以官方为准】。

反馈的问题【已证实，二手技术文章指出的真实行为，未独立复现】：多仓库引用（reference）不授予额外权限，而默认策略允许 external_directory 与 edit，于是同一会话可无提示修改 `../web` 当前检出分支（常为 main）；引用只把别名/路径/描述注入上下文，被引用仓库根目录的 `AGENTS.md` 不会自动加载。这两条都源自对官方文档的推演，属"社区发现 + 文档可印证"，未实测。

我发现的问题【合理怀疑/推断】：last-match-wins + 多来源追加，等于把安全语义交给"谁后加载谁赢"，而 UI 上通常只显示用户写的那几条规则，不显示有效终态；桌面端若照搬，用户会以为自己 deny 了，实际被 agent 级规则覆盖。未确证（未读 OpenCode 权限求值源码）。

灵感与启示：权限系统要能"展开"——给用户看最终生效的决策表与命中的是哪条规则，而不是只给编辑框。桌面端可借鉴点：设置页做"权限模拟框"（输入工具名+参数，显示 allow/ask/deny 与命中规则来源）；默认把 external_directory 设为 ask，而非跟随上游默认。

### openai/codex：Rust + 沙箱 + app-server 协议

链接 https://github.com/openai/codex ，许可 Apache-2.0（二手一致），配置 `config.toml` + `AGENTS.md`，`codex exec` 无头模式。本环境未取到 codex-rs 源码，以下为一手旁证与二手：DSH 的 `pnpm-workspace.yaml:115-117` 把 `@openai/codex@0.153.4` 及六个平台别名列入 `minimumReleaseAgeExclude`，注释写明"All platform aliases resolve to the @openai/codex package name"；`packages/subagent/README.md:31` 写明 `subagent-codex` 通过"official app-server protocol"驱动真实 Codex 子代理【已证实，DSH 源码】。沙箱三档与 Landlock/Seatbelt/Restricted Token 的具体实现未获取到源码，标【未核/未获取到】，不影响"Codex 已成为可被第三方 harness 嵌入的标准子进程"这一结论。

反馈的问题：本环境未获取到具体 issue 编号；DSH 侧有一条间接反馈——`pnpm-workspace.yaml:71` 注释"Native Codex and Claude tests qualify this exact release with its local patches"，说明上游小版本变化会打破下游集成，需锁版本【已证实，DSH 注释】。

灵感与启示：把"外部 harness 集成"做成带版本区间校验的适配器，而不是随时跟随 latest。桌面端可借鉴点：内置 Codex/Claude Code 作为可选的"引擎"，但用兼容表 + 显式豁免（DSH 的 `engines.dsh` 与 `version-exemptions` 就是这套机制，apps/cli/README.md:40）。

### anthropics/claude-code：闭源，但交互契约是事实标准

链接 https://github.com/anthropics/claude-code （Issues 与示例），文档 https://docs.claude.com/en/docs/claude-code/hooks ，闭源。代码级可读的是契约而非实现【已证实，官方 hooks 文档】：hook 在事件触发且 matcher 命中时运行，命令型 hook 的上下文"input arrives on stdin"，HTTP 型走 POST body；退出码 2 是唯一阻断语义（PreToolUse 返回 deny 即拦截，并把 stderr 回灌给模型自我纠正）；官方示例脚本从 stdin 读 command，含 `rm -rf` 即返回 `permissionDecision: "deny"`，存放于 `.claude/hooks/block-rm.sh`；事件覆盖 SessionStart、InstructionsLoaded、UserPromptSubmit、PreToolUse、PostToolUse、Stop 等；另有 HTTP hooks、MCP tool hooks、prompt/agent hooks 三类处理器。DSH 的 `.agents/notes/archived/architecture/2026-06-30-bash-stdin-env-trusted-plugin-api.md` 明确说"hooks 子系统按 Claude Code 和 Codex 的方式运行外部 hook 命令：JSON on stdin + 少量环境变量"，并为此给 shell seam 增加 `stdin`/`env` 字段，且模型可见工具刻意不暴露这两个字段【已证实，DSH 笔记】。

反馈的问题【已证实，官方FAQ与社区共识】：退出码 1 只记录错误不拦截，是安全 hook 最常见的写错方式；需检查 `stop_hook_active` 防死循环（后者来自二手教程，未在所抓文档段确认，标二手）。

我发现的问题【合理怀疑/推断】：exit code 2 这种"用进程退出码表达策略"的协议，在桌面端 GUI 里很难给出结构化理由（为什么被拦、谁拦的、能否一次性放行），需要额外把 JSON decision 渲染出来；DSH 选择把 hook 跑在既有 bash seam 上以复用进程组、截断与凭据清洗，是更稳的做法。未确证其 GUI 呈现效果。

灵感与启示：Hooks 是"用户可编程的安全与合规层"，比设置页更灵活；桌面端应同时提供"设置页（声明式）+ Hooks（命令式）"两层，并统一事件总线。桌面端可借鉴点：事件名与 payload 兼容 Claude Code，这样社区 hook 脚本可直接复用；拦截时展示 hook 名称与 stderr。

### google-gemini/gemini-cli 与 Antigravity

链接 https://github.com/google-gemini/gemini-cli ，文档 https://geminicli.com/docs/ ，Apache-2.0（二手）。官方原句【已证实】：Extensions 可扩展工具与能力；`GEMINI.md` 是分层的项目上下文文件；有 Policy engine（工具审批）、IDE integration、Model routing with automatic fallback resilience；并明确写着"Gemini CLI has not been optimized for Gemini 4 Neon. To use Gemini 4 Neon, please use Antigravity."【已证实，文档首页】。这是一条重要的生态信号：厂商把新模型能力导向闭源 IDE/Antigravity，开源 CLI 停留在"通用底座"定位。Antigravity 为闭源桌面/IDE 产品，本环境无代码证据，仅作对照。

反馈的问题：未获取到具体 issue；上述"新模型不进开源 CLI"本身即官方自述的产品级限制。启示：开源 CLI 的价值在协议与可扩展，不在追新模型；桌面端不应把"支持某最新模型"当卖点，而应把"换引擎不改 UI"当卖点。

### QwenLM/qwen-code、Aider、OpenInterpreter、cline、continue、goose、crush

这一组共同构成"CLI/IDE 扩展的长尾"，本环境均未取到源码，以下为定位与可借鉴点，代码级结论标【未核/未获取到】。

QwenLM/qwen-code（https://github.com/QwenLM/qwen-code ，Apache-2.0）是 OpenCode 系分支，中文场景、MCP 配置与子代理是其主要差异点；对 Marguerite 的价值在于"同一内核换品牌与本地化"的可行性证明。Aider-AI/aider（https://github.com/Aider-AI/aider ，Apache-2.0）的 repo map 与"每次改动即一次 git commit"语义，是桌面端 diff/时间线视图最成熟的参照：把 agent 的每次写操作变成可 checkout 的节点。OpenInterpreter/open-interpreter（https://github.com/OpenInterpreter/open-interpreter ）的安全确认与代码执行沙箱是"人在回路"的原始范式；许可与当前维护状态未逐项核实。cline/cline（https://github.com/cline/cline ，Apache-2.0）的 Plan/Act 双模式与检查点回滚，是 DSH `plan/mode` 事件与 OpenCode 计划态在 IDE 里的对应物。continuedev/continue（https://github.com/continuedev/continue ，Apache-2.0）把 `config.yaml` + MCP + 模型选择直接做成产品配置面，证明"配置即产品"可行。block/goose（https://github.com/block/goose ，Apache-2.0）的扩展/recipe 体系与官方桌面 App 是与 Marguerite 形态最接近的对照组之一，值得优先补做源码级复调。charmbracelet/crush（https://github.com/charmbracelet/crush ，MIT）以极小代码量同时做 LSP、权限与 TUI，适合作为"最小可用 agent 循环"的阅读样本。

反馈的问题：这一组的具体 issue 本环境未获取到，不列编号。代码级"我发现的问题"同样无法给出，按纪律留白。

### DeepSeek-TUI、社区 deepseek-cli、Kilo Code、pi、Strix、Hermes Agent、WorkBuddy

Hmbown/DeepSeek-TUI（https://github.com/Hmbown/DeepSeek-TUI ，Rust，Plan/Agent/YOLO 三模式、MCP 与 Skills；许可与归属为二手）的意义在于它是 DSH 官方团队组建的直接触发背景之一（二手报道），说明"社区 TUI → 官方 harness"是一条真实路径。社区 deepseek-cli（TypeScript、Node≥18、`DEEPSEEK_API_KEY`、内置工具调用/权限确认/项目记忆/检查点回溯/子代理/MCP/钩子/插件系统）按委托描述记录，但未能定位唯一官方仓库，全部能力描述标【未核/未获取到】，不作为设计依据。Kilo Code（https://github.com/Kilo-Org/kilocode ）为 Cline 系分支，多 provider 与规则体系可借鉴。pi（mariozechner/pi-coding-agent，https://github.com/mariozechner/pi-coding-agent ）有一手旁证：DSH `pnpm-workspace.yaml:82-91` 锁定了 `@earendil-works/pi-ai`、`pi-agent-core`、`pi-coding-agent`、`pi-codemode`、`pi-mcp`、`pi-tui`、`pi-schema`、`pi-telemetry` 全部 1.9.0，注释称"Fresh pi-ai releases carry the model catalog updates that are the whole point of bumping it"——即 DSH 把 pi 当作可选 LLM API 后端与模型目录来源【已证实，DSH 源码】。Strix（安全测试 agent）与 NousResearch Hermes Agent（Atropos/Modal/Daytona 远程执行路线、画布与多通道）只有二手线索，未获取源码；Hermes 的"把执行搬到远端按需沙箱"与 DSH sandbox README 里"containers、microVMs、remote executors 替换整个能力而非在此注册"是同一思路的两种实现层级【前者二手，后者已证实】。腾讯 WorkBuddy 为闭源办公桌面 Agent，仅作产品形态对照，无代码证据。

### A 类横向判断

A 类已经分化成三种桌面端可选姿态：做"控制面"（OpenClaw 路线，赢在通道与常驻）、做"引擎"（Codex/Claude Code/DSH 路线，赢在运行时与工具）、做"壳"（Minke、OpenHands Agent Canvas、各类 Electron 客户端，赢在交互）。Marguerite 若三者都做，会同时背上 Gateway 的可用性风险、harness 的版本风险和 Electron 的更新风险；更稳的是明确选"壳 + 控制面前端"，把引擎做成可插拔 profile。这是推断，成立条件是 Marguerite 不依赖自研调度算法做差异化。

## 四、B 类：deepseek-harness 深读（一手主证据）

DSH 是本次唯一做到"配置—源码—设计笔记—CI—已知限制"五层都能读到的一手对象，因此本章写得最细，并把它当作桌面端架构的参照实现，而非评审对象。

### 仓库形态与包边界

HEAD `bb6cdc38265d7e445b9ae6e18ff025cc918a9b87`（2026-12-12，Merge PR #10360 / worktree-release-dsh-0.3.0-rc.1），26,028 个文件，MIT（`LICENSE:1-3`："MIT License / Copyright (c) 2026 DeepSeek"）。`package.json:2-19`：`@deepseek-ai/dsh-root` 0.3.0-rc.1，pnpm 11.28.5，`engines.node` 为 `^24.22.3 || >=26.13.1`（注意：这比社区教程里"Node 22 也行"更严，插件作者写的 `^22.19 || >=24` 与宿主并不完全一致，见第五章），workspaces 含 `vendor/*`、`vendor/im/*`、`packages/*/*`、`native/system*`、`apps/*`、`website`、`python/sdk-runtime`【已证实】。`pnpm-workspace.yaml:14-16` 注释"Deploy root of the single-exe build: a pure dependency manifest whose closure is what the exe bundles"——即单文件 exe 的打包内容由 `python/sdk-runtime` 的依赖闭包决定，不是手工列表【已证实】。

目录分布本身就是架构图：`packages/client` 3883 文件、`experimental` 3841、`session` 610、`api` 384、`llm` 318、`core` 311、`subagent` 272、`host` 269、`connector` 245；`apps/web` 853、`apps/desktop` 706、`apps/cli` 223。Client 与 Host 各自成树，是"渲染层不持有业务状态"的物理保证。

### profile 如何隔离

`apps/cli/README.md:36-51`【已证实】：profile 目录含 `package.json`（其中 `dsh.profile.bundles` 是有序 bundle 列表）与 `cordis.patch.yml`；组合顺序为 bundle patch（按 `bundles` 顺序）→ profile patch → home 级 patch → `--patch` 覆盖；bundle 先从 dsh 安装目录解析（`@deepseek-ai/dsh-base`、`dsh-web-app`、`dsh-headless`、`dsh-sdk-app`、`dsh-sdk-preset`、`dsh-sdk-minimal`、`dsh-acp-app`），再从 profile 自身 `node_modules` 解析；`web/headless/sdk/sdk-preset/sdk-minimal/acp` 首次使用自动从模板初始化；`desktop` 为 Electron 保留名，CLI 拒绝 boot 与 dump-config，npm 版 CLI 也拒绝其插件管理，只有 Desktop 自带运行时能管理已初始化的 Desktop profile。`dsh plugin --profile <name> <pnpm args>` 把插件管理转发给 profile 目录内的 pnpm，并与 Plugin Manager 共享 profile 写锁，更新时保留被禁用的 bundle 选择【已证实，:38】。版本兼容：`engines.dsh` 区间不符的插件需显式确认的精确版本豁免（`version-exemptions` / `allow-version`），:40【已证实】。

这对桌面端的意义：profile 就是"安装实例"，不是配置项。多工作区、多租户、稳定版与体验版可以共存于同一 App，升级一个不炸另一个；而"保留禁用选择"这种细节，正是用户升级后抱怨"我的插件怎么又开了"的根因防线。

### 插件如何注册：Cordis 服务缝

`packages/mcp/mcp-client/src/index.ts`【已证实，源码】：`export const name = 'mcp-client'`、`export const inject = ['tools']`；每个 MCP server 是一个插件实例（同包多次加载、不同配置），工具名形如 `mcp__<serverName>__<rawName>`；`serverName` 必须是用户配置的稳定本地标识（正则 `[A-Za-z0-9_-]{1,32}`），刻意不使用远端 `serverInfo.name`，因为远端名不可信、不唯一、升级会变；同一注册域内重复 `serverName` 在加载时报错而非静默覆盖；跨 Agent 可在各自 scope 复用同名 namespace，实现是 `WeakMap<object, Set<string>>` 按注册域隔离。`StdioConfig`/`StreamableHttpConfig` 以 `transport` 做判别联合，`args` 不经 shell 插值，环境变量覆盖在清洗后的环境之上。

`packages/mcp/README.md:25-45`【已证实】：`mcp-client` 管单个连接，`mcp-manager` 管"settings 驱动的客户端舰队"（运行时增删启停、状态、重启、探测），`mcp-account` 把 OAuth 账号显示在 Plugins 页，`mcp-resources` 提供按需资源读取；设计笔记明确指出用官方 `@modelcontextprotocol/client`（`StdioClientTransport`、`StreamableHTTPClientTransport`），"harness does not implement JSON-RPC framing"，且只做 Client 不做 Server，MCP prompt templates 不支持【已证实，.agents/notes/archived/feature/2026-07-07-mcp-client-plugin.md】。

`packages/skill/README.md:12-31`【已证实】：`skill/` 合并多来源 catalog 并按名字解析胜者；`skill-filesystem` 发现项目/自定义/用户目录并监听变化；`skill-office` 内置 Word/PPT/Excel 流程并做结构校验；`tool-skill` 只把"排序后的持久 catalog"交给模型，完整指令经 `skill` 工具按需加载，也支持 `/name` 直接调用。这是"渐进式披露"的教科书实现：上下文里只放目录，不放全文。

`packages/compaction/README.md:12-33`【已证实】：自动压缩、手动 `/compact`、超大工具输出先裁剪（`compaction-tool-result-pruner`）、图像超预算换占位符（`compaction-image-offload` 监听 `agent/request-error`）四件套，且 `dsh` 基础 profile 默认开启。token 计量在独立的 LLM 族服务里，不在压缩包内——又是能力缝。

`packages/subagent/README.md:12-35`【已证实】：子代理有 in-process fresh、in-process fork（继承父历史）、out-of-process 三类后端，后者分别是 ACP、`subagent-codex`（官方 app-server）、`subagent-claude-code`（官方 Agent SDK）、`subagent-dsh-sdk`（TS SDK）；`tool-subagent-control` 让模型能给孩子发消息、中断、列状态；每个孩子对父级始终可见（运行中或已存储）。

### 沙箱如何实现

`packages/sandbox/README.md:12、27-33`【已证实】：三档 `read-only` / `workspace-write` / `danger-full-access`；四个包分工——`sandbox`（契约与升级词汇，`ctx.sandbox`）、`sandbox-local`（Linux 先 bwrap 后 Landlock、macOS Seatbelt、Windows restricted token）、`sandbox-policy`（部署默认 + 每会话覆盖，`ctx.sandboxPolicy`）、`sandbox-windows-acl`（子进程只能写工作区与私有临时目录）；被策略拒绝的调用可经用户批准做一次性升级；明确写着"Confinement is same-world only"，容器/微VM/远程执行器是"替换整个能力"而非注册到此处。

`packages/sandbox/sandbox-policy/src/index.ts`【已证实，源码】：`isExecutionWorldPath` 要求绝对路径且无 NUL；额外可写目录被 `Object.freeze([...new Set(roots)])` 固化，并注明"a local host must not canonicalize a remote path"；`renderPolicyContext` 把当前策略写进运行时上下文快照，agent-loop 把它记入模型历史，因此回放能重建当时的 mode 与 root，而不改稳定系统提示词；Windows 上额外授权"只作用于文件工具，不作用于沙箱化进程"——这类平台差异被显式写进给模型的文本，而不是埋在代码里。

### preset 如何同步与隔离

`packages/preset/README.md:12、23-27`与`packages/preset/agent-preset-registry/src/index.ts`【已证实】：`agent-preset-registry`（`ctx.agentPresets`）负责选择、版本保留与 profile 编辑，继承 `TypertRemoteService`，`static inject = ['loader','sessionProjections','agents']`，注册 `agent-preset/selected` 会话投影与可切换性投影；`agent-preset` 声明式子插件；`persona` 可组合人格。设计笔记（2026-08-03-per-session-agent-presets.md）给出大量硬事实【已证实】：preset = 含 `agent.cordis.yml` 的目录，由 agent factory 的 `setup(agentCtx)` 以 Cordis `include` 子树挂进 agent scope；Host 平面一份（注册表、持久化、settings、credentials、telemetry、web host），Agent 平面每会话一份（工具、persona、prompt 段、压缩策略）；**模型路由刻意不放进 preset**，因为 `agent-loop` 在 Host 平面，preset 内的 LLM adapter 永远不被解析；实测 12 行组合约 3ms / 600KB 每会话；切换只允许在空白会话，已有轮次后返回 `agent-preset-locked`；切换是"先挂新再卸旧"，新挂载失败回滚；preset 不得向 root 发布服务，否则第二个会话碰撞会留下"看起来健康"的半组合 agent；preset 文件的 `write()` 被覆写为空操作，否则 agent 销毁时 Loader 会把出厂 preset 截断成 `[]`；`ctx.tools.register()` 登记到调用上下文的 scope，preset 内插件若用全局 `ctx.tools.get(name)` 自查会失败（`dsh-tool-skill` 曾因此每次挂载都抛错）。

最后这一组"我们踩过并写进笔记"的坑，是本次调研里对 Marguerite 最有价值的部分：它们不是设计美学，而是会静默损坏用户数据的具体失效模式。

### 动态工作流、设置标签页与 GUI 架构

`.agents/notes/archived/feature/2026-07-05-dynamic-workflows.md`【已证实】：DSH 实现了与 Claude Code `dynamic workflows` 兼容的脚本编排——模型写 JS 脚本，Host 校验 meta（纯数据、绝不求值）后在沙箱化 PTC Node 进程内的 VM 执行，提供 `agent()`、`parallel()`、`pipeline()`、`phase()`、`log()`；失败项解析为 `null` 并跳过后续阶段，但 `fatal: true` 的错误（未知选项、畸形参数、触顶）会穿透重抛，避免"拼错选项被当成子代理失败"；刻意与 CC 分化：meta 作为 JSON 参数而非脚本内 `export const meta`（避免在 Host 上求值模型写的文本）；`node:vm` 同进程方案被否决，因为同步死旋无法被杀、`dispose()` 只能遗弃脚本；`isolated-vm` 因原生依赖被否决；后台收集、journaling/resume、保存的工作流目录、嵌套 workflow、总墙钟超时全部列为 deferred。`SubagentStartRequest.outputSchema` 要求子代理以 schema 校验过的 capture 提交才算成功【已证实，同笔记】。

`.agents/notes/archived/architecture/2026-08-11-plugin-settings-tabs.md`【已证实】：Plugins 设置只有一个顶层 section，通过 `ctx.slots.inject()` 声明 `settings.plugins.tab` 插槽，配置页与"插件清单"页各贡献一个 tab；首个 tab 默认选中，首次选中才挂载、之后保持挂载但隐藏，以保留草稿与搜索状态；关闭设置即卸载，重开取新快照；不采用"互相 import 组件"，因为那会让一个特性插件拥有另一个的 Remote 依赖与生命周期。

`.agents/notes/archived/architecture/2026-07-19-gui-web-client-architecture.md`【已证实】：两端都跑 Cordis；浏览器侧是第二棵插件树，壳持有 Loader，立即插件（connection/runtime/theme/i18n）启动预拉、懒插件（layout/sidebar/conversation/trajectory）按需 fetch；`ctx` 持有全部运行时事实，React 只是投影，组件经 `useSyncExternalStore` 订阅不可变快照，不 import 框架；Host 通过 `GET /plugins/<id>/client.js` 供插件前端包，首页注入 `__DSH_BOOT__` 图。`docs/api-gateway.md:9-15、58-62`【已证实】：只有带 `@Remote` / `@RemoteScope` 的方法进入生成的 Client 契约，未标注的方法"cannot be called through `ctx.remote`"，流式方法走 `/api/remote.mux` WebSocket 并对浏览器上行做 codec 校验，Client 用普通对象上的真实函数而非 Proxy。

这意味着 DSH 的桌面端不是"把网页塞进 Electron"，而是"Electron 只提供窗口、托盘、签名与更新，Host 与 Client 都是可替换的插件树"。`apps/desktop/package.json:3、53-59`印证：描述即"Electron desktop shell for a bundled dsh runtime and external plugins"，运行时依赖只有 `electron-updater`、`semver`、`ws` 加 api-gateway/cordis；打包脚本覆盖 mac arm64/x64（含 unsigned 与 dir）、linux x64、win x64（NSIS，注释明确不用 Squirrel 变异），并有 `test-update-channels.mjs`、`test-local-updater.mjs`、`test-windows-installer.mjs` 三套安装/更新测试【已证实】。

### ACP、MCP、Typert 三种协议的分工

`packages/acp/README.md:12、27`【已证实】：ACP profile 是"automation-only"服务器，客户端可创建/列举/恢复/关闭会话、挂 MCP server、选模型、发文本与图片、收语义更新、回答权限请求、取消；刻意省略 plans、titles、terminal views（社区速查站原句，二手）；配套客户端是 `subagent-acp`。`packages/mcp` 管工具与资源。`docs/api-gateway.md` 管自家 Client。三者边界清楚，是"协议标准化"在单仓库内的教科书落地：对外用标准（ACP/MCP），对内用生成式契约（Typert），不让 UI 直接摸 Host 对象。

### 反馈的问题（别人说的）与我从代码/笔记发现的问题

别人反馈的问题【已证实，均为仓库自带或官方发布说明】：0.3.0-rc.1 修复了"切换会话时草稿附件丢失""弱网下 Web 客户端一直停在重连""部分 Linux 环境 CLI 启动预检超时""macOS/Windows 桌面版若干交互问题"（IT之家/凤凰网转述官方 release notes，二手转述官方，未读 release 正文）；`.github/ISSUE_TEMPLATE/config.yml` 只有一行 `blank_issues_enabled: false`，即空白 issue 被关闭，反馈必须走指定渠道——这对诊断"用户到底卡在哪"是双刃剑，结构化模板能提高质量但会挡住新手的模糊抱怨；`BENCHMARK.md` 与 `test:snapshot:record/refresh`、`test:web:perf:built`（`DSH_SNAPSHOT=replay`）说明性能与 UI 都靠录制快照回归，而设计笔记自己提醒"replay configurations using a passthrough sandbox do not establish OS enforcement"【已证实，dynamic-workflows 笔记】。GitHub issue 具体编号本环境未获取到。

我从代码/笔记发现的问题（逐条带锚点，均标为推断或未确证）：

其一，Node 版本口径不一致【合理怀疑/推断】。宿主 `package.json:9` 要求 `^24.22.3 || >=26.13.1`，而 BruceLanLan 插件 `package.json:45-47` 写 `^22.19 || >=24`，社区教程也写"^22.19.0 || >=24.0.0"。触发证据即这两行。推断：在 Node 22 上装该插件会通过插件自身的 engines 检查，却在宿主启动iam时被 `engines.dsh`/运行时校验拒绝或行为异常；DSH 有 `engines.dsh` 校验（apps/cli/README.md:40）能挡住一部分，但插件作者容易只写 node 不写 `engines.dsh`。未确证（未实跑）。

其二，"一切皆插件"的隐性依赖没有验证矩阵【合理怀疑/推断】。触发证据：preset 笔记明确" consumer 落在 provider 的 group 之外会静默解析到 host 注册表、什么也不贡献"；`2026-08-11-plugin-settings-tabs.md` 明确"没有 `ui-settings-plugins` 时 inventory tab 等待声明并渲染为空"。推断：插件组合的正确性依赖运行时 slot/service 声明，静态检查覆盖不到，用户卸掉一个"看起来无关"的插件会让另一个页面静默变空而不报错。未确证规模，但机制已由源码笔记证实。

其三，settings 热更新与"会话已锁定"之间的竞态【合理怀疑/推断】。触发证据：preset 笔记说"effective default is read per resolution, never snapshotted"，而切换只在空白会话允许、运行中返回 `agent-preset-locked`；Bl router 的 `sessionModes = new WeakMap()` 是进程内瞬时状态（lib/index.js:109）。推断：桌面端若把"当前会话模型/preset"显示在标题栏并允许点击切换，很容易出现"UI 已变、实际未变"；需要把投影（projection）当唯一显示源，而不是本地 state。

其四，沙箱的 Windows 语义不对等【已证实为事实，影响为推断】。`sandbox-policy/src/index.ts` 的 `renderPolicyContext` 原句："On Windows, these additional grants apply to file tools only, not sandboxed processes." 推断：用户在设置里加了"额外可写目录"，文件工具能写、bash 里却写不了，会被报为 bug；桌面端必须在 UI 上分列"文件工具可写"与"子进程可写"。

其五，遥测默认开与 CI 显式关闭【已证实事实】。`.github/workflows/ci.yml:10-12` 设 `DSH_TELEMETRY_DISABLED: '1'`，注释"CI runs must never report to the production telemetry endpoint baked into apps/cli/cordis.yml"。推断：生产默认上报，而"打包进 Desktop 的 cordis.yml"与 npm 版可能是不同端点；桌面端首次启动应给显式选择，而不是靠环境变量。

其六，文档随包发布但相对链接会断【已证实事实】。apps/cli/README.md:61 明说 published `docs/` 保留仓库相对链接，"a link into `../packages/**` … resolves only in a checkout"，且 `persistence-changes/`、`.i18n.yaml` 不发布。推断：桌面端"帮助"页点进去会出现大量死链，需另做一份面向最终用户的文档切片。

### 对桌面端的可借鉴点（DSH 章小结）

把 App 拆成"壳（窗口/托盘/签名/更新）+ Host 插件树 + Client 插件树"；profile 即安装实例，升级保留禁用态；沙箱三档 + 平台原生后端 + 一次性升级审批，且把生效策略写进会话历史以便回放；preset 每会话隔离、只在空白会话可切、恢复按历史组合重建；插件前端按需 fetch、业务状态放 ctx、React 只投影；所有跨进程 API 必须由装饰器/生成器显式导出；设计笔记与 README 同仓库、同 CI 校验、随包发布。

## 五、B 类：两个 dsh-tier-router 与 harness 生态其余部分

两个同名插件是本次"社区如何在不动内核的前提下改造桌面 Agent"的最佳样本，且二者路线相反，合起来几乎覆盖了该问题的解空间。

### BruceLanLan/dsh-tier-router：请求头改写派

仓库 https://github.com/BruceLanLan/dsh-tier-router ，HEAD 3950c75（2026-09-03），19 文件全量读过，MIT，`package.json` 0.5.0，`main: ./lib/index.js`，导出 `.` 与 `./client`，`files` 含 `lib`、`client`、`cordis.patch.yml`、`agent-presets`、`CHANGELOG.md`；`dsh.bundle.patch` 指向 `cordis.patch.yml`，`dsh.client.inject` 声明四个 DSH 客户端服务且 `platform: "web"`【已证实】。

落地方式【已证实，lib/index.js:15-21 注释与实现】：主会话不碰模型选择瀑布，而是在每步之前改写 session 的 request/header——监听 `agent/inbox/inserted` 与 `session/event`（`plan/mode`），这是 api-proxy 选择层读取的缝；子代理在创建时直接把 tier 写进 `agentOptions`（`tier_worker`），"never by rewriting the model-selection waterfall"；`ctx.get('llm'|'commands'|'tools'|'planMode'|'subagents'|'agents'|'settings'|'jobs')` 全部用 `ctx.get` 可选获取，注册统一走 `safeRegister(label, fn)`，失败只打日志不炸插件（:165-174）；状态全放 `WeakMap`（childTiers、sessionModes、sessionBaselines、escalations、fallbackStates、cheapEfforts，:108-113），per-session 模式刻意不持久化；配置持久化在 `settings.register('tier-router', tierSchema)` 命名空间并 `watch` 热更新（:116-139）；`jobs.attachController('tier-worker')` 保证后台 tier_worker 不被拒绝（:86-95）。

决策逻辑【已证实，lib/pure.js:120-137 `resolveTierSpec`】：显式 tier > 会话 off/strong/cheap > delegated（主代理不路由、子代理路由）> 失败升级 > 子代理策略 > plan 态（auto 下 plan 激活走 strong，否则 cheap）。降级链：`classifyFallback` 按 `HarnessError.code` 判定（`UNKNOWN_MODEL/QUOTA/RATE_LIMIT/MISSING_CREDENTIAL/INVALID_CREDENTIAL/SERVER/TRANSPORT` 或 status≥500 触发换模型；`CONTEXT_WINDOW_EXCEEDED/UNSUPPORTED_REASONING_EFFORT/ABORTED/EMPTY_RESPONSE` 不动链），5 分钟 TTL 回主模型（CHANGELOG 0.5.0）。守卫在 `tools/pre-execute`（lib/index.js:815-833），命中即拒绝并把 cheap 档 effort 提到 high。

preset 同步【已证实，lib/preset-sync.js】：`dshHome()` 解析 `DSH_HOME`（支持 `~` 展开与相对路径），目标 `$DSH_HOME/.agent-presets/tiered`；`validateSource` 用字符串包含检查 `agent.cordis.yml` 里必须有 `- id: tier-routing` 与 `name: dsh-tier-router`；有 `.dsh-tier-router-managed` 标记则原地替换，无标记且内容有差异则先备份再覆盖，同步后 `sameTree` 校验，失败抛错；`agent-presets/tiered/agent.cordis.yml` 里 `tool-subagent-control`、spawn/fork 版 `tool-subagent` 挂在 `cordis:group` + `isolate` 下，注释说明 `tool-subagent-report` 必须留 Host 平面，否则每个会话都注册一次 continuable setup、第二个就抛错【已证实】。

版本演进【已证实，CHANGELOG】：0.4.7 移除 `agent/request` waterfall 监听——"on DSH rc.6 an extra standing-scope waterfall listener makes model requests fail before reaching the adapter"；0.4.8 修复 inbox/plan/escalation 改写"非本插件管理"的会话头（空白会话交给模型选择器、手动选的模型绝不覆盖），并加了回归测试；0.5.0 加 delegated 模式、每档 fallback 链、按任务强度提 effort、WebUI 设置卡（模型目录级联下拉、目录失败退自由文本）、自动 preset 发现，并修了"客户端 bundle 工厂漏 `return module.exports` 导致浏览器 harness boot 收到 undefined""回退链编辑把设置面板白屏（`t is not a function`）""浅色主题下输入框不可见"等真实事故。测试 4 个文件覆盖打包、同步（含"用户自有目录先备份"）、纯函数与冒烟，`pure.test.mjs` 单是 rm 变体与绕过就有十余条用例【已证实】。

反馈的问题【已证实，来自 CHANGELOG 自身即"别人踩过的坑"】：rc.6 的 waterfall 监听冲突、手动模型被覆盖导致 `undefined provider/asyncIterator`、首次请求丢弃 inbox 写入的 header、普通 subagent 只上报策略未真正应用、客户端白屏与主题不可见。本环境未获取到 GitHub issue 编号。

我发现的问题【合理怀疑/推断，逐条给锚点】：

一是守卫是字符串正则且自认可绕。`lib/pure.js:22-23` 注释原文"`env -i rm -rf` 和 `\rm -rf` 仍然会执行 rm"，`ARG_RUNNERS` 是白名单字符串。推断：任何未列入的 runner、shell 变量拼接（`CMD="rm -rf"; $CMD`）、脚本文件调用都绕过；它只能当"提醒升级到强档"的 UX 守卫，绝不能当安全边界。未确证绕过实测，但代码自述已足够定性。

二是 Node engines 与宿主不一致（见第四章其五）。`package.json:46` 为 `^22.19 || >=24`，宿主为 `^24.22.3 || >=26.13.1`。

三是 header 改写是"读私有缝"。lib/index.js:15-17 明说改的是"api-proxy selection layer reads"的 session request/header。推断：DSH 小版本调整 header 结构或选择层读取顺序时，这类插件会静默失效（0.4.7/0.4.8 两次事故正是此类），属于高维护成本扩展方式；适合快速迭代的个人插件，不适合作为 Marguerite 的核心机制。

四是 `diag` 计数器与 WeakMap 状态是进程内瞬时（lib/index.js:108-114），重启后路由模式回到 settings 里的全局值而非每会话原值；桌面端若把"本会话路由模式"显示在标题栏，需要自己落投影。

灵感与启示：最亮的三点是"managed marker + 备份再覆盖"的升级所有权模型、"safeRegister 让非关键能力失败不炸插件"的降级哲学、"纯函数 + node --test"把路由决策做成可测值。桌面端可借鉴点：所有"系统代管的用户文件"（预设、主题、快捷键、工作流）都应有所有权标记与备份策略；插件注册逐项 try/catch 并在诊断面板列出"已降级的能力"。

### ZhangZhangCo/dsh-tier-router：虚拟 provider / adapter 派

仓库 https://github.com/ZhangZhangCo/dsh-tier-router ，HEAD 4c5ea01（2026-09-22，0.6.0），31 文件全量读过，MIT，`index.js:4` 自述"Adapted from dsh-smart-router (MIT, rouyiemei/dsh-smart-router)"，`inject = ['llm']`【已证实】。

落地方式【已证实，index.js:26-65】：`ctx.llm.registerAdapter([PROVIDER], router)` 注册虚拟 provider `tier-router` + 模型 `smart`（lib/schema.js:33-36），刻意不注册 configurable-provider 目录项以免污染 Settings→Models 页；设置走 `settings.installSection(ctx, NAMESPACE, SETTINGS_SCHEMA, entry, {setSource, onChange})`，live source 可热换；`ctx.inject(['webServer'], …)` 装设置卡 HTTP API；卸载时 `registration()` 与 `router.classifications?.dispose()`。`lib/router.js:12-14` 注明转发统一走 `ctx.llm.prepareCall({provider, model}).stream(forwarded)`，透传 DSH 流式 chunk 协议，档位缺失按阶梯回落到最近档位，全失败才产 error finish chunk（fail-open，不静默吞错）。虚拟模型声明 `inputModalities: ['text','image']`，使 DSH 的图片准入预检直接放行，图片改由 vision 侧车拆出、换回结构化证据（默认 `replace` 而非整段路由到视觉档）【已证实，router.js:5-11】。

三分类器【已证实，lib/classifier.js、lib/jev.js】：`heuristic`（默认，零成本、确定性、中英双语关键词 + 代码围栏/路径/长度结构分，`DEFAULT_HARD_SCORE = 3`，ASCII 关键词强制词边界以免 "hi" 命中 "this"）、`llm`（复用 cheap 档模型，4s 超时，`classifier: 'llm'` 开启）、`jev`（TypeSafe System One 的 typed `choice` 问题，返回每选项概率与 confidence，`jevMinConfidence` 默认 0.3 以下视为弃权回落启发式，4s 超时，拒 key 后 60s 退避，rubric 文本进入缓存键，`~/.typesafe/key` 兜底且从不回显给设置页）。router.js:58-63 注释给出 LLM 分类器实测"warm ~9s、cold ~91s"，故必须有超时——这是"分类器在关键路径上"的真实代价。

上下文守卫与计量【已证实，lib/router.js:32-37、102-116、schema.js:97-105】：`CONTEXT_HEADROOM = 0.9`，跳过已知窗口装不下的路由，未知窗口 60s 后重查（避免一次提供商抖动永久关闭守卫）；`contextGuard: true`、`routeCooldownMs: 300000`、`routeFailureThreshold: 2`（覆盖"配额耗尽只表现为连接超时"这种 code 表达不了的情况）；`REQUEST_SPECIFIC_FAILURE_CODES`（`CONTEXT_WINDOW_EXCEEDED`、`ABORTED`）绝不拉黑路由；双分母——`counts` 按每次模型请求计（被 agent loop 的步数加权），`turns` 按人类轮次计（以 sessionId + 最新人类消息索引为 turn key，无人类消息的标题/压缩调用不计入）；最近 20 条决策存有界环形缓冲并在设置卡展示"标题 + 原因"；`CONTENT_CHUNK_TYPES` 定义"已产出可见内容"，产出后再切路由会重复输出故不再切【已证实，router.js:39-47】。

版本演进与自我否定【已证实，CHANGELOG + benchmarks/RESULTS.md】：0.3.1 修"分类器读的是 agent-loop 注入快照而不是人类消息"（DSH 每轮追加 `snapshot` 类型 user 消息，向后搜索会命中它）；0.4.0 把分类输入换成 ≤6000 字符的"任务+近期对话+当前步工具结果与失败计数"证据包（lib/routing-state.js），加"短续话继承上一档""同一工具连续失败至少 hard"两条规则，并**移除**本地 logits 选项评分器——RESULTS.md 记录：10 个真实样本中 9 个在六种候选顺序下给出不止一档，`继续` 六次为 3 normal/3 hard，而 margin 高达 0.89–1.00，即"高置信度全是位置效应"，轮序平均后 hard 0.497/normal 0.500 死平局；同时坦承"没有人工标签，所以没有任何准确率结论"；0.5.0 把 hardScore 暴露为设置并明说"调阈值不是解法"（213 条真实请求 79% 得 0 分，2–6 分区间为空）；0.6.0 加 Jev，并把阶梯改为"最近档优先"（easy→normal→hard，normal/hard 仍升级优先），起因是 easy 档冷启动竟先跌到已无配额的 hard 档，把一行问题拖成分钟级重试。

反馈的问题【已证实，CHANGELOG 自述】：README 指向已删除的 benchmark 脚本（0.4.0 包里仍在教 `node benchmarks/evaluate-routing.mjs`）；分类器误读注入上下文；logits 方案被自己的实验否决；easy 档回落顺序错误。GitHub issue 编号未获取到。

我发现的问题【合理怀疑/推断，带锚点】：

一是默认档位写死在作者本机。`lib/schema.js:44-48` 注释直说"Tier mapping for this machine"，默认值 `hardProvider: 'codex-local'`、`easyProvider: 'gpudev'`、模型名 `gpt-6-astra`/`qwen3.8-27b-q5`。推断：其他用户装上即处于"全部路由不可配置、逐级回落"状态，冷启动体验差；桌面端分发此类插件必须带"首次运行向导 + 目录探测"，而不是靠手改 YAML。未确证实际安装体验。

二是"决策即遥测"的隐私面。最近 20 条决策缓冲与设置卡会展示任务文本派生信息（routing-state 含当前任务与近期对话）。推断：企业桌面端需要开关与脱敏，否则路由插件本身成为数据外泄面；ZZ 已对 Jev key 做了"只回显是否存在"，但对任务文本没有同类处理。未确证泄露路径（数据不出本机，除非接 Jev/LLM 分类器）。

三是 adapter 派也有耦合：`prepareCall` 与 `HarnessError.code` 词汇表属于 DSH 契约（router.js:69-73 注释明确"vocabulary belongs to the harness … route on this, never by parsing message"）。推断：这比 header 改写稳得多，但仍需 `engines.dsh` 区间与兼容测试；好在失败是 fail-open 而非静默错路由。

灵感与启示：把"决策"做成一等可观测对象（谁、依据、分数、耗时、回落到哪、为什么），并同时给 per-request 与 per-turn 两种分母——这是桌面端"用量与成本面板"最缺的东西。对自己不确定的判定机制，写实验、写"没有人工标签所以无准确率结论"，比给一个漂亮的分数更可信。桌面端可借鉴点：任何自动分类/自动路由都要有 4s 硬超时 + 启发式兜底 + 最近 N 条决策可回溯 + 一键关闭。

### 两实现对比

表2：两个同名插件是两种扩展哲学，桌面端应选 adapter 派做内核能力、header 派做实验

| 维度 | BruceLanLan 0.5.0 | ZhangZhangCo 0.6.0 |
|---|---|---|
| 接入点 | 改写 session 请求头 + plan 事件 | registerAdapter 虚拟 provider |
| 转发 | 由 DSH 选择层读 header | prepareCall().stream() 自行转发 |
| 档位 | strong/cheap 两档 + delegated | hard/normal/easy + vision 四路 |
| 分类 | plan 态 + 规则，无语义分类 | 启发式/LLM/Jev 三选一 |
| 子代理 | tier_worker + subagentPolicy | 随 adapter 透明继承 |
| 回落 | 每档 fallback 链，TTL 5 分钟 | 最近档优先，cooldown + 连续失败拉黑 |
| 守卫 | tools/pre-execute 正则守卫 | contextGuard + 重复失败抬档 |
| 持久化 | settings 全局 + WeakMap 每会话 | settings 扁平段 + 进程内统计 |
| 前端 | settings.section 设置卡 + /tier 结果卡 | settings 卡 + 模型 API + 最近决策 |
| 主要风险 | 私有 header 缝易随版本破 | 依赖 DSH llm 契约与错误码词汇 |

从表2读出的判断：header 派的优势是"完全不进入模型调用链"，零额外延迟、对 DSH 的流式协议无感知，代价是依赖私有数据结构；adapter 派的优势是"成为模型选择器里的一个正规选项"、可组合可回滚，代价是自己承担流式透传、取消、错误分类的全部正确性。Marguerite 若要做路由/计量/审计，走 adapter；若要做"按计划态切换行为"这类轻量策略，走事件订阅即可，不要改 header。

### B 类其余：harness、评测与协议生态

SWE-agent（https://github.com/SWE-agent/SWE-agent ，MIT）的价值在"工具接口 + 完整轨迹可回放"，与 DSH 的 SessionLog 仅追加事件流同构；laude-institute/terminal-bench（https://github.com/laude-institute/terminal-bench ，MIT）与 UKGovernmentBEIS/inspect_ai（https://github.com/UKGovernmentBEIS/inspect_ai ，MIT）提供容器化终端任务与 solver/scorer 日志结构，桌面端可拿来做"升级后回归"而非模型排名（本次不讨论模型评测）；本环境未取三者源码，代码级结论留白。All-Hands-AI/OpenHands（https://github.com/All-Hands-AI/OpenHands ，MIT）官方架构【已证实，docs.all-hands.dev】：Agent Server 跑 agent、工具与对话（属 Software Agent SDK），Automation Server 跑定时/事件自动化，Agent Canvas 是统一界面，"By default, Agent Canvas starts a backend on your machine. You can also connect it to a VM, Docker, or OpenHands Cloud"；桌面端可直接抄"同一个 UI 切后端"的抽象。ruvnet/ruflo（claude-flow 系，传闻含 `ruflo-tiers.json`、`gateway-server.mjs`、`router.mjs`、`reflex.mjs`、`live-routing-cutover`）与 localharness（`docs.rs/localharness` 的 `difficulty::route_tier`）只有线索级证据，标【未核/未获取到】，不据此下判断；前者若属实，是"配置驱动的分层路由 + 热切换"，与两个 dsh 插件同属一族，值得补调。ACP（https://agentclientprotocol.com/ 、https://github.com/agentclientprotocol/agent-client-protocol ）规范站本环境未抓取成功，但 DSH 的 `packages/acp` 与 `subagent-acp` 是其在生产仓库中的完整落地【已证实】，MCP 侧 DSH 明确使用官方 TS SDK【已证实】。Hermes 的 Atropos/Modal/Daytona 远程沙箱路线为二手，未核。

## 六、C 类：wiki、知识库与 RAG 深读

C 类对 Marguerite 的意义不是"接一个向量库"，而是三件事：知识以什么粒度被写入、写入时能否被追溯、以及知识如何与会话/权限共存。本环境对 C 类多数项目未取到源码，以下按"可核的公开设计 + 推断"给出，代码级断言均标未核。

### 文件优先派：Logseq、Foam、Silver Bullet、Trilium

Logseq（https://github.com/logseq/logseq ，AGPL-3.0）与 Foam（https://github.com/foambubble/foam ，MIT）证明"知识库就是工作区里的 Markdown 文件 + 双向链"，这对 Agent 极其友好：agent 不需要专用 API，写文件即写知识，git 即版本控制。Silver Bullet（https://github.com/silverbulletmd/silverbullet ，MIT）把"知识操作系统"跑在浏览器/手机上、插件即代码，是"本地优先 + 可扩展"的最小实现参照。Trilium（https://github.com/zadam/trilium ，历史 AGPL-3.0，当前维护状态未核）是桌面优先的属性化树形笔记。四者共同启示【合理怀疑/推断】：桌面 Agent 的"记忆"应默认落为工作区内的纯文本（如 OpenClaw 的 `MEMORY.md` + `memory/YYYY-MM-DD.md`，二手架构解析），索引是派生物而非事实源；一旦事实源变成数据库，用户就失去了"用 git 审查 agent 写了什么"的能力。未确证 Marguerite 当前记忆实现。

### 协作 wiki 派： requarks/wiki、Outline

requarks/wiki（https://github.com/requarks/wiki ，AGPL-3.0）与 Outline（https://github.com/outline/outline ，BSD-3-Clause）提供的是"多人、集合级权限、页面历史、审计"这一层。对桌面端的价值在权限模型而非编辑器：Agent 写知识库时，应有与人类同粒度的"集合/空间"授权与可审计的编辑记录，否则 agent 成为绕开权限的超用户。代码级未取，标【未核/未获取到】。

### 一体化工作台：AFFiNE

toeverything/AFFiNE（https://github.com/toeverything/AFFiNE ，MIT）把文档、白板、结构化数据库统一为同构块模型，并有桌面端。它是"知识 + 画布 + 结构化数据"三合一的最强开源参照，也是 Marguerite 若要做"产物画布"时最该读其块模型与 CRDT 层的对象（本环境未读源码）。启示：不要让"聊天消息""知识卡""画布节点"是三套数据模型，否则 agent 产出无法在三者间流动。

### RAG 派：RAGFlow、AnythingLLM、Dify、LlamaIndex、LangChain、GraphRAG、LightRAG、kotaemon、Quivr、Haystack

infiniflow/ragflow（https://github.com/infiniflow/ragflow ，Apache 含附加条款需按文件核）的可借鉴点是 DeepDoc 解析 + 可视化、可手动调整的切片，以及"引用回到原文位置"——即检索结果必须带可点击的页码/块定位，而不是一段无源摘要。Mintplex-Labs/anything-llm（https://github.com/Mintplex-Labs/anything-llm ，历史 MIT）是 Electron 桌面 + workspace 隔离 + 引用溯源的完整参照，与 DSH 的 profile 隔离是同一思路在知识层的投影。Cinnamon/kotaemon（https://github.com/Cinnamon/kotaemon ，MIT）的行号高亮 UI 是"证据溯源"最省事的可抄实现。langgenius/dify（https://github.com/langgenius/dify ，自定义开源许可、非 OSI）的 DSL YAML 工作流可导入导出，与 DSH 的 `cordis.patch.yml`、Bl 的 preset 目录同属"可版本化的组合文件"家族。run-llama/llama_index（MIT）与 deepset-ai/haystack（Apache-2.0）提供响应合成与 pipeline 追踪抽象；langchain-ai/langchain（MIT）本身对桌面端的价值主要在 LangGraph 的检查点语义（见 D 类）。microsoft/graphrag（MIT）的实体-关系 + 社区摘要，与 HKUDS/LightRAG（MIT）的图+向量双索引、增量更新，是"编译式知识库"最贴近的两个开源实现：知识不是每次现搜，而是被预先编译成可引用、可diff 的产物。QuivrHQ/quivr（许可按目录核）的多助手 + 文件桥可略读。

反馈的问题【二手，未逐条核实】：RAG 类项目在桌面端最常见的抱怨是索引重建慢、文件变动后引用失效、删除文件留下孤儿块；本环境未获取到具体 issue 编号与帖子，按纪律不列。

我从设计里发现的问题【合理怀疑/推断】：把 RAG 当"记忆"会让 agent 的写入不可审计（向量库里没有"谁在何时写了这句"），而 DSH/OpenClaw 的仅追加事件流天然可审计。推断：桌面端应以"事件流/文件为事实源 + 索引为缓存"，索引可随时重建、丢失不影响正确性；GraphRAG/LightRAG 的"编译产物"应落在工作区里并可 git diff，而不是藏在 App 数据目录。未确证性能代价。

桌面端可借鉴点：知识卡 = 一段带来源（文件:行号 / 会话事件 id / 时间戳）的不可变记录；检索结果必须能一键跳回原文；索引状态在 UI 上显式展示（重建中/已过期），不要静默。modelcontextprotocol/servers（https://github.com/modelcontextprotocol/servers ，MIT）则是"不自己写知识连接器"的答案：DSH 的 mcp-manager 已支持运行时增删 MCP server 并显示 OAuth 账号【已证实】，桌面端直接复用即可。

## 七、D 类：agent、bot 与多机器人编排

D 类的结论是："多 agent"在开源里已经从"框架能力"降级为"运行时细节"（DSH subagent、OpenClaw 多 agent 路由），真正稀缺的是跨通道的身份、授权与任务连续性。

microsoft/autogen（https://github.com/microsoft/autogen ，代码 MIT / 文档 CC-BY，按目录核）的 group chat 与分布式 runtime 是"多代理对话"的学术级参照；对桌面端的启示是角色与发言权要显式建模，而不是靠 system prompt 里写"你是 reviewer"。langchain-ai/langgraph（https://github.com/langchain-ai/langgraph ，MIT）的 checkpointer + `interrupt()` + 时间旅行，是桌面端"暂停等人工批准、重启后从检查点继续"的最成熟语义；DSH 的"恢复按历史组合重建 preset"（第四章）与 LangGraph 的检查点是同一问题的两种解法，前者更贴近"组合版本"，后者更贴近"状态版本"【前者已证实，后者为公开设计】。n8n-io/n8n（https://github.com/n8n-io/n8n ，Sustainable Use License，源码可见但商用受限）是节点式执行 + 队列 + 凭据加密的工业参照，其社区节点生态也是"插件治理"的鲜活样本（审核、签名、命名空间）；桌面端若做工作流，许可证上更稳的选择是 Activepieces 或 Node-RED。botpress/botpress（https://github.com/botpress/botpress ，core MIT）的可视化流程与 Studio 是"非程序员搭 bot"的成熟交互；RasaHQ/rasa（Apache-2.0）的价值在测试集与 CI 思维（每条意图都有回归），维护活跃度未核；nonebot/nonebot2（https://github.com/nonebot/nonebot2 ，MIT）是国内 IM 适配层最省事的参照，插件即 Python 包，与 OpenClaw 的通道插件是同构设计。

OpenClaw 的 20+ 通道插件与 ClawHub（https://clawhub.ai ，文档 https://docs.openclaw.ai/tools/plugin ）把"通道"和"技能"都做成可安装市场，配合配对码、DM allowlist、群聊 @ 门控【已证实，官方文档】，是目前最完整的"多通道身份与授权"开源实现。OpenClaw Live Canvas 与 A2UI（https://a2ui.org/ 、https://github.com/google/A2UI ，Apache-2.0）把"agent 生成界面"标准化为声明式 UI 描述由客户端渲染；与 DSH 的 Client 插件树 + slot 系统（第四章）是两种路线：A2UI 是数据驱动、跨端一致；DSH 是代码驱动、类型安全但需下发 JS 包。推断：Marguerite 的产物面板（表格、看板、表单审批）应走 A2UI 式声明式描述，插件设置页这类"开发者界面"才走下发 JS。未确证 A2UI 与 OpenClaw Canvas 的具体绑定关系（二手描述）。

社区多 bot 编排项目本环境未取到可核源码，标【未核/未获取到】；不列未经证实的仓库名与功能。

反馈的问题：D 类具体 issue 编号未获取到。可引的官方反馈只有 OpenClaw 自述的 prompt injection 未解与 34 个安全提交【已证实，官方博客】。我从代码/设计发现的问题【合理怀疑/推断】：多 agent 系统普遍缺"跨 agent 的预算与配额账本"——DSH 的 subagent 对每个孩子可见、可中断，但计量在路由插件（ZZ 的 per-turn/per-request）或遥测包里，没有跨父子汇总的权威账本；n8n 有队列但无 agent 语义。未确证 DSH `packages/telemetry`、`packages/team` 是否已覆盖（两者 README 已读但未逐源码，标未确证）。桌面端可借鉴点：把"任务—子任务—模型调用—费用"做成一棵可展开的树，与会话时间线共用同一事件 id。

## 八、E 类：工作台、工作流、画布与桌面底座

E 类的判断是：画布和工作流不要自研内核，桌面底座要尽早决定 Electron 还是 Tauri，而"开放工作台"的真正难点是产物如何离开 App 进入用户既有工具链。

FlowiseAI/Flowise（https://github.com/FlowiseAI/Flowise ，Apache 系许可按版本核）与 langflow-ai/langflow（https://github.com/langflow-ai/langflow ，MIT）是"拖拽搭 agent 并导出可运行流程"的两个主流实现，都基于 React Flow 式画布 + 自定义节点；Langflow 有桌面版与 Python 自定义组件。反馈的问题【二手汇总，未逐条核 CVE 编号】：Langflow 历史上多次出现自定义组件/API 的远程代码执行与未授权访问问题，Langflow Desktop 亦有反序列化类漏洞的报道；Flowise 亦有历史安全事件讨论。按纪律不列具体 CVE 编号与影响版本（未逐条核实）。我从设计发现的问题【合理怀疑/推断，未确证】："画布上可编辑的代码节点"等于把 RCE 做成一等公民，且画布 UI 很难表达"这段代码将以什么权限运行"；DSH 的动态工作流把脚本放进沙箱化 PTC 进程、meta 不当代码求值（第四章），是比"节点里直接写 Python"安全得多的折中。桌面端可借鉴点：工作流节点只允许声明式配置 + 受支持的工具调用；需要写代码时，显式进入"沙箱脚本"节点并展示权限与超时。

activepieces/activepieces（https://github.com/activepieces/activepieces ，core MIT）的 piece 包 + 权限声明 + 隔离执行，是"第三方集成包如何安全跑"的较好答案；node-red/node-red（Apache-2.0）的"流程即 JSON、可导入导出、浏览器本地编辑器"是三十年不过时的简洁；comfyanonymous/ComfyUI（GPL-3.0）的节点图调度与自定义节点生态证明"节点图 + 社区节点"能撑起巨大生态，但 GPL 对闭源桌面端是硬约束，只能借鉴不能嵌入。

tldraw/tldraw（https://github.com/tldraw/tldraw ，自定义商业许可，非 OSI）与 excalidraw/excalidraw（https://github.com/excalidraw/excalidraw ，MIT）是嵌入画布的两个首选：Excalidraw 场景是纯 JSON、可被模型生成后 `setScene` 渲染，本地 localStorage 持久化、分享链接 AES-256-GCM 端到端加密（公开设计，二手汇总）；tldraw 的 SDK 与协作更强但许可需法务确认。对 Marguerite：手绘/草图/评审标注用 Excalidraw，需要生产级白板与多人协作再评估 tldraw。AppFlowy-IO/AppFlowy（https://github.com/AppFlowy-IO/AppFlowy ，AGPL-3.0）是 Rust + Flutter 的本地优先块编辑器，桌面端一体化工作台的标杆，但 AGPL 同样是分发约束。janhq/jan（历史 MIT，维护状态未核）、open-webui/open-webui（MIT）、CherryHQ/cherry-studio（AGPL-3.0）、lobehub/lobe-chat（MIT，部分目录附加条款）是"桌面 AI 客户端 + 知识库 + 插件市场"的四份完整产品参照，共同点是都做了模型/插件/知识库三合一，差异在插件治理与更新策略；本环境未读其源码，插件加载与签名机制标【未核/未获取到】。

桌面底座：DSH Desktop 实测选择 Electron（`apps/desktop/package.json:3` 描述、:54 `electron-updater`、打包脚本含 `@electron/notarize`、Windows 走 NSIS、有 `verify:mac-signature` 与 `cache:windows-signatures`）【已证实】。Tauri 官方文档【已证实，v2.tauri.app/security/capabilities/】：capabilities 按窗口/webview 授予或拒绝权限，"to granularly enable and constrain the core exposure to the application frontend running in the system WebView"，默认注册的命令对所有窗口开放，需用 `AppManifest::commands` 收窄，安全目标是"Prevent or reduce possible privilege escalation from frontend to backend/system"。对比判断【推断】：DSH 选择 Electron 是因为它要内嵌 Node 运行时与原生插件（node-pty、koffi、node-addon 系列，见 pnpm-workspace.yaml:40-68），Tauri 的 Rust 侧要重做这些能力；Marguerite 若不内嵌 Node harness、只做前端 + 外部进程，Tauri 的按窗口最小权限明显更省安全债；若要内嵌 dsh/pi 这类 Node 运行时，Electron + 严格 contextIsolation 是现成路线。未确证 Marguerite 的技术栈。

反馈的问题【已证实，来自 DSH 发布说明二手转述】：macOS/Windows 桌面版交互问题、安装器与更新通道需专门测试（`test-update-channels`、`test-local-updater`、`test-windows-installer`）。Electron 通用问题（asar 内原生模块、签名公证、自动更新回滚）属行业常识，本环境未取具体 issue。

灵感与启示：桌面端的"画布"应是产物视图而非控制中心——agent 在后台跑，画布只呈现可交互结果（Diff、表格、看板、审批卡），用户点击产生的事件回写会话。桌面端可借鉴点：Excalidraw/Markdown/表格三种产物渲染器先做透，自研画布排到最后；更新走"通道 + 本地回滚包 + 安装器测试"三件套，学 DSH 而非临时脚本。

## 九、F 类：反馈的问题总账（别人说的 vs 我发现的）

本章把反馈按来源分两栏，避免把"我读代码推出来的"误当成"用户报的"。凡无编号、无原帖的，一律不编。

表3：别人反馈过的问题（有出处的）

| 项目 | 反馈内容 | 来源性质 |
|---|---|---|
| OpenClaw | prompt injection 仍为行业未解问题 | 官方博客原句，一手 |
| OpenClaw | 发布含 34 个安全相关提交 | 官方博客原句，一手 |
| OpenClaw | 容器镜像默认暴露绑定，需配认证 | 官方 security 页，一手 |
| OpenClaw | 缺细粒度信任边界控制平面 | 外部安全从业者评论，二手 |
| OpenCode | 引用仓库可无提示被编辑；被引用 AGENTS.md 不加载 | 社区推演 + 官方权限文档可印证 |
| OpenCode | 教程里的 doom_loop 已非 V2 动作 | 官方文档 vs 二手教程冲突，以官方为准 |
| Claude Code | 安全 hook 误用 exit 1 不拦截 | 官方 hooks 文档 + 社区共识 |
| dsh 0.3.0-rc.1 | 切会话丢草稿附件、弱网红连、Linux 预检超时、桌面交互问题 | 官方 release notes 的媒体转述，二手 |
| dsh-tier-router(Bl) | rc.6 waterfall 监听致请求失败；手动模型被覆盖；客户端白屏；浅色主题不可见 | 插件 CHANGELOG，一手 |
| dsh-tier-router(ZZ) | 分类器误读注入快照；README 指向已删脚本；easy 档回落顺序错误 | 插件 CHANGELOG，一手 |
| Langflow / Flowise | 自定义组件与 API 的 RCE / 未授权问题 | 二手汇总，未逐条核 CVE |
| RAG 类桌面项目 | 索引重建慢、删文件留孤儿引用 | 行业常见抱怨，无原帖，未核 |

表4：我从代码/配置/笔记发现的问题（均为推断，除非注明"已证实事实"）

| 编号 | 触发证据（文件+片段） | 发现的问题 | 定性 |
|---|---|---|---|
| F1 | Bl `lib/pure.js:22-23` 注释"sudo、runner 参数、\rm 仍会执行" | 正则守卫可被绕过，只能做 UX 提示 | 致命若当安全边界 |
| F2 | 宿主 `package.json:9` vs Bl `package.json:46` | Node engines 口径不一致，插件易装不易跑 | 次要，可校验拦截 |
| F3 | Bl `lib/index.js:15-17` 改 api-proxy 读取的 header | 依赖私有结构，小版本即破（CHANGELOG 两次事故） | 高维护成本 |
| F4 | preset 笔记"consumer 在 group 外静默解析 host 注册表" | 插件组合错误不报错，只静默失效 | 致命于可维护性 |
| F5 | `sandbox-policy/src/index.ts` "Windows 额外授权只作用文件工具" | 同一设置跨平台语义不同，易被当 bug | 次要，UI 可消除 |
| F6 | `ci.yml:10-12` 禁用遥测，注释指向 cli/cordis.yml 生产端点 | 默认上报，桌面端需显式选择 | 合规项 |
| F7 | apps/cli README:61 发布文档相对链接失效 | 桌面"帮助"页大量死链 | 次要 |
| F8 | ZZ `schema.js:44-48` 默认档位为作者本机 provider | 新用户开箱即全量回落 | 次要，向导可解 |
| F9 | ZZ routing-state 含当前任务与近期对话 | 决策缓冲成为潜在数据面 | 合规项 |
| F10 | OpenCode 官方"last matching rule wins"+ external_directory 默认 allow | 用户看不到有效权限终态 | 致命于信任 |
| F11 | DSH 动态工作流把 background/resume/总超时列为 deferred | 长任务仍依赖调用方生命周期 | 已知边界，非缺陷 |
| F12 | `.github/ISSUE_TEMPLATE/config.yml` 禁用空白 issue | 模糊抱怨被挡在门外，诊断样本变窄 | 次要，治理取舍 |

比例原则上的定性：F1、F4、F10 是"会让人误以为安全/正确"的问题，属致命类，必须在 Marguerite 里用结构性手段（OS 沙箱、slot/service 审计、有效权限展开）解决；F2、F3、F5、F8 是兼容与体验债，用版本校验、向导与 UI 文案即可；F6、F9 是合规项，默认关、显式开；F7、F12 是文档与治理的次要成本。其余项目因未取源码，不作"我发现的问题"断言。

## 十、跨项目横向对比矩阵

矩阵按 Marguerite 桌面端真正要做的九个维度横向比较，"—"表示本环境无证据，不表示项目没有该能力。

表5：九个维度上，DSH 与 OpenClaw 是仅有的"全栈可读"参照

| 维度 | DSH | OpenClaw | OpenCode/Codex/Claude | OpenHands | n8n/Activepieces | Tauri/Electron |
|---|---|---|---|---|---|---|
| 控制面 | Host+Client 双 Cordis 树 | Gateway 单一信源 | 进程内/远程 server | Agent Server | 队列+执行器 | 窗口/托盘/更新 |
| 权限与沙箱 | 三档+原生后端+一次性升级 | 配对/allowlist/scope/loopback | last-match 规则；exit 2 hooks | 可切本地/VM/Cloud | piece 权限声明 | capabilities 按窗口 |
| 插件与 preset | profile+cordis.patch+每会话 preset | 通道/技能插件+ClawHub | 配置+Skills+Hooks+Plugins | Agent SDK 扩展 | 社区节点 | 原生插件 |
| 会话与持久化 | 仅追加 SessionLog+投影+快照回归 | 会话/路由归 Gateway | 会话文件+检查点 | 对话归 Agent Server | 执行记录 | — |
| 协议标准化 | ACP+MCP+Typert 三层 | ACP/通道协议+MCP | ACP/MCP/SDK | Agent SDK | MCP 节点 | IPC |
| 通道与画布 | IM 连接器+Client 插件树+工作流卡 | 20+ 通道+Live Canvas/A2UI | IDE/TUI | Agent Canvas | Web 编辑器 | WebView |
| 工作流 | 脚本工作流(PTC VM)+subagent | 多 agent 路由+定时任务 | 子代理/workflow 脚本 | Automation Server | 节点图一等公民 | — |
| 可观测与计量 | telemetry+决策快照+perf replay | 控制面监控 | 插件侧计量(router) | 跟踪日志 | 执行日志 | — |
| 更新与回滚 | 通道化更新+安装器测试+profile 隔离 | 自托管升级 | 包管理版本锁 | 自托管 | 自托管 | electron-updater/签名 |
| 文档与 i18n | 三語笔记+CI 校验+随包发布 | 文档站+迁移代码 | 官方文档多语言 | 官方文档 | 官方文档 | 官方文档 |

从矩阵读出的三条判断。第一，没有任何单一开源项目在九个维度上都强：DSH 强在运行时、组合与工程纪律，弱在通道生态与画布；OpenClaw 强在通道、常驻与身份，弱在"agent 运行时可替换"的深度；n8n/Activepieces 强在可视化工作流与集成生态，弱在会话与 agent 语义。Marguerite 的正确策略是"抄每家的一层"，而不是押注单一上游。第二，协议层已经不需要决策：ACP 管 agent 接入、MCP 管工具、声明式 UI（A2UI 或等价）管产物，自家只保留一层带生成式类型的内部 RPC（Typert 模式）【已证实 DSH 三层并存】。第三，更新与回滚是桌面端唯一"抄不到现成答案"的维度：DSH 用 profile 隔离 + 通道化更新 + 三套安装测试把风险压住，这是矩阵里最值得整段照搬的工程实践。

## 十一、跨学科启示

### 软件供应链：deny-by-default 与所有权标记

DSH 的 `pnpm-workspace.yaml:32-68` 是本次读到的最实用供应链配置：`strictDepBuilds` 默认开启，未列出的安装/构建脚本是硬错误；`esbuild`、`node-pty`、`koffi` 显式放行并写明原因（`koffi 3.3.2` 在 GCC 13 下源码构建失败，故锁 3.1.1）；`@google/genai`、`protobufjs`、`electron-winstaller`、`msgpackr-extract`、`@larksuite/cli`、`@tencentcloud/tmeet` 显式拒绝并注释"profiles that install the plugin approve it separately"；`minimumReleaseAgeExclude` 对 pi-ai、Codex、Claude Agent SDK、libreoffice-kit 逐版本豁免并给出理由【已证实】。配合 Bl 的 managed marker + 备份覆盖（第五章），得到一条完整原则：第三方代码默认不执行、执行需白名单、它写的文件默认不覆盖用户内容、覆盖前留备份。Marguerite 的插件市场若只做"安装/卸载"而不做这两层，迟早出供应链事故。

### 权限工程：从"规则"到"有效权限"

OpenCode 的 last-match-wins + 默认 allow external_directory【已证实】与 DSH 的 Policy 单一归属点（`ctx.sandboxPolicy`，所有执行后端读同一份解析结果，并在每次请求前写入运行时快照以便回放）【已证实】代表两代思路。前者把复杂度留给规则文件，后者把复杂度收进一个可审计的解析函数。Tauri 的 capabilities 再把"谁能调哪个命令"下沉到窗口/webview 粒度【已证实】。三者叠加给出的桌面端正解是：权限有一个权威解析函数 → 结果写入会话历史 → UI 只展示解析后的终态与命中来源 → 高风险操作走一次性升级且升级也留痕。正则守卫（F1）在这套体系里只能当"提前提醒"，不能当判定。

### HCI 与信息架构：渐进式披露与"决策可回溯"

DSH 的 skill 目录只给模型目录、全文按需加载；设置页用 slot 合并成一个 Plugins 区、tab 首次选中才挂载并保留草稿；ZZ 的设置卡把最近 20 条决策以"标题 + 原因"呈现，并并列 per-request 与 per-turn 两个分母【均已证实】。共同的人机原则：用户不需要看见全部能力，但需要随时能问"刚才为什么这么做"。桌面 Agent 的信任不来自功能多，而来自每一次自动决策都能被展开成一句人话加一条证据。反过来，把路由模式、preset、模型选择三个状态分散在标题栏、设置页和会话里（F4 的静默失效、Bl 的 WeakMap 瞬时态），是信任的直接杀手。

### 双边市场与插件治理：市场不是列表，是合同

deepseekharness.io 页面自述"收录不代表背书，安装前请自行审阅源码"【已证实】；OpenClaw 的 ClawHub、DSH 的 plugin-market-generator（`apps/plugin-market-generator/package.json` 存在于仓库）、Bl 的 preset 自动发现，构成"生成—收录—安装—升级—所有权"的完整链条。治理的最小合同应包含：包声明 `engines.dsh` 与平台、声明 inject 的服务与 slot、声明它要写哪些用户文件（并强制 managed marker）、声明权限需求、提供卸载时的 disposer、以及一份机器可读的兼容矩阵。DSH 的 Fiber/effect/disposer 语义与 preset "不得向 root 发布服务"的硬校验，就是这份合同的执行层【已证实】。反面案例是"画布里写任意代码"的 Langflow/Flowise 式节点（第八章），它把市场变成了 RCE 分发渠道。

### 协议标准化：标准管边界，私有管效率

ACP（agent↔客户端）、MCP（agent↔工具/资源）、A2UI（agent↔界面）已经把三条对外边界标准化；DSH 在这三条之外只用 Typert 生成自家 Client↔Host 契约，且未标注 `@Remote` 的方法"cannot be called through ctx.remote"【已证实】。这意味着桌面端不应再发明"Agent 协议"，而应把精力放在"标准协议之上的产品语义"：会话恢复、审批流、产物引用、跨设备续接。DSH 的 `subagent-acp` 与 `acp` profile 互为客户端/服务端，证明 ACP 足以承载"把别的 harness 当子代理"这一最高级的组合场景。

### 文档工程与 i18n：设计笔记是代码的一部分

DSH 把 `.agents/notes` 做成三语言（`.md` / `.zh.md` / `.i18n.yaml`）、按 archived/implemented/feature/architecture/bug-fix/process 分类、状态字段（Status: implemented / Archived: 日期）、并在 README 里互相深链；CI 有 `doc-typecheck`、`verify-md-links`、`verify-md-wrap`、`verify-doc-site-fragments`，构建最后一步才 stage 文档进 npm 包与 `app.asar`【已证实】。更有意思的是笔记里大量记录"我们否掉了什么以及为什么"（node:vm、isolated-vm、logits 分类器、meta 放脚本里、全局 registry 自查），这使后来者不会重踩。对 Marguerite：每个架构决策留一页"问题—决定—后果—否掉的方案—测试怎么写"，并与代码同 PR 合并；i18n 用一致性记录文件而非人工对齐；面向最终用户的文档与仓库文档分成两份切片，避免死链（F7）。

### 可观测性与计量：两个分母、一棵树、一个 fail-open

ZZ 的双分母（per-request 被步数加权、per-turn 才反映难度结构）与"产出可见内容后不再切路由"的规则【已证实】，是计量设计里最容易做错的两点。DSH 把生效沙箱策略写进模型历史以便回放、把工作流生命周期写进父 Session 的 log-only 事件并由 `ui-workflow-run` 重建为独立会话行【已证实，dynamic-workflows 笔记】，是"可观测即数据"的范式。综合建议：桌面端的用量面板以"任务树"为主视图（任务→子任务→模型调用→工具调用→费用/耗时），每个节点带决策原因与证据 id；任何自动机制（路由、降级、压缩、拉黑路由）必须 fail-open 且留下一条可展开的记录；默认不采集内容，只采集结构与计数，采集内容需二次确认（对应 F6/F9）。

## 十二、对 Marguerite 桌面端的分级建议

以下建议按"立刻可抄 / 需要改造 / 明确别抄"三档给出，每条都挂前文证据锚点，并写明成立条件。这是基于公开生态的判断，不代表对 Marguerite 现有代码库的评审（本环境未获得 Marguerite 源码）。

### 立刻可抄（低风险、高收益、有现成实现）

一是 profile/安装实例隔离 + 升级保留禁用态 + 写锁共享（DSH apps/cli README:36-40）。落地形态：每个工作区/每个渠道（稳定/体验）一个 profile 目录，含组合清单与用户 patch；升级只动 bundle，不动用户 patch；插件管理走同一把锁。

二是 managed marker + 备份再覆盖的系统文件同步（Bl lib/preset-sync.js:65-111）。凡 App 代管的预设、主题、快捷键、工作流文件，都打标记；用户改过且无标记的先备份成 `.backup-<timestamp>`；同步后校验字节一致。

三是每会话 agent 组合（preset）而非全局切换，且只在空白会话允许切换、恢复按历史组合重建（DSH 2026-08-03 笔记）。显示层只读会话投影，不读本地 state。

四是沙箱三档 + 平台原生后端 + 一次性升级审批，且把生效策略写进会话历史（packages/sandbox 与其 policy 源码）。UI 上分列"文件工具可写"与"子进程可写"以消除 Windows 差异（F5）。

五是有效权限展开面板 + 权限模拟框（针对 F10）。默认 external_directory 为 ask，展示命中的是哪条规则、来自哪层配置。

六是决策可回溯：最近 N 条自动决策（路由、降级、压缩、拉黑）带原因与证据 id，per-request 与 per-turn 双分母（ZZ router.js:102-166）。

七是钩子契约对齐 Claude Code（stdin JSON + exit 2 阻断 + matcher + SessionStart/PreToolUse/Stop），拦截时展示 hook 名与 stderr（官方文档 + DSH bash-stdin 笔记）。

八是遥测默认关、采集内容需二次确认、CI 强制禁用上报（ci.yml:10-12 的镜像做法）。

九是设计笔记与代码同仓库、三语言一致性记录、CI 校验文档链接与类型，最终用户文档单独切片（DSH package.json scripts + apps/cli README:57-61）。

十是更新走通道化 + 本地回滚包 + 安装器/更新通道自动化测试 + 签名公证（apps/desktop/package.json scripts）。

### 需要改造（方向对，但不能原样搬）

一是 Cordis 式插件树：DSH 的 Fiber、effect/disposer、scope/isolate 语义非常值得抄，但 Marguerite 若不是 Node/TS 栈，需要在自己的 DI 容器里重建"依赖就绪才激活、卸载递归回滚、子上下文继承"三件事，并补上"slot/service 缺失时显式报错而非静默为空"的审计（F4）。

二是路由：选 ZZ 的 adapter 派做内核能力（registerAdapter + prepareCall + fail-open + contextGuard + cooldown），把 Bl 的 plan 态切换降级为事件订阅策略，不改私有 header（F3）。路由插件必须带 `engines` 区间校验与兼容测试（F2）。

三是危险操作守卫：Bl 的正则只能做"提前提示 + 建议升档"，真正拦截交给 OS 沙箱与审批流（F1）。

四是 Client 端架构：抄"宿主下发插件前端包 + ctx 持有状态 + useSyncExternalStore 投影"，但若追求跨端一致与更小的攻击面，产物层改用 A2UI 式声明式描述，只把开发者设置页留作下发 JS（第七章判断）。

五是工作流：抄 DSH 的"脚本在沙箱化进程内的 VM 执行、meta 纯数据、fatal 穿透、结构化输出必须 commit"，不抄 Langflow/Flowise 的"节点里写任意代码"；后台执行、断点续跑、总超时若需要，要自己补（DSH 明确 deferred，F11）。

六是知识层：以事件流/工作区文件为事实源、索引为可重建缓存；GraphRAG/LightRAG 式编译产物落进工作区可 git diff；引用必须能跳回 文件:行号 或事件 id（第六章）。

七是桌面底座：若内嵌 Node harness（dsh/pi），走 Electron + contextIsolation + 严格 IPC 白名单；若不内嵌、只驱动外部 agent 进程，优先评估 Tauri 的 capabilities 按窗口最小权限（第八章）。这是条件判断，需先定 Marguerite 是否自带运行时。

八是画布：Excalidraw（MIT）做草图/标注，表格与看板用声明式描述渲染，tldraw/AppFlowy 先只做许可评估不嵌入（GPL/AGPL/自定义商用许可的分发约束）。

九是插件市场：把第五章"最小合同"做成安装时校验（engines、inject、写文件声明、权限声明、disposer、兼容矩阵），上架审核 + 签名，页面显著提示"安装即在本机执行第三方代码"。

### 明确别抄（会引入结构性债务）

一是把 Gateway/控制面做成唯一单点且无本地降级路径（OpenClaw 的 loopback 默认好，但容器默认暴露要改；桌面端断网/休眠必须能续）。二是把安全建立在字符串正则、last-match 隐式覆盖或"未注入 fs 就没有文件权限"的假设上（F1/F10，DSH 二手架构解析亦明确 JS 插件仍在宿主进程）。三是自研 Agent 协议、自研画布渲染器、自研向量库。四是把插件/模型/路由状态散落在 UI 本地 state 与全局单例里，而非会话投影。五是允许插件向全局注册表发布服务、允许 preset 文件被 Loader 回写（DSH 笔记里两个会静默损坏数据的坑）。六是把"画布上写任意代码"当卖点。七是把模型评测分数当产品指标（本次范围外，且 ZZ 的 RESULTS.md 已示范"没有人工标签就没有准确率结论"）。八是照搬上游默认：OpenCode 的 external_directory allow、OpenClaw 容器的暴露绑定、ZZ 的作者本机 provider 默认值、DSH 的默认遥测，全部改为保守默认 + 显式开启。

### 建议的落地顺序（推断，需按 Marguerite 实际排期调整）

第一梯队是"立刻可抄"里的 1、2、3、4、5、8，它们不改变产品形态、只降低事故率；第二梯队是 6、7 与路由 adapter 化，它们决定"用户是否信任自动行为"；第三梯队才是 Client 插件化、工作流沙箱脚本、知识编译产物与底座选型，这些需要架构决定，一旦定了就难改，应在第一梯队落地期间并行做设计笔记而非并行写代码。

## 十三、证据与出处总清单

本章按引用编号列出全部外部出处与本地锚点；正文中的【已证实】判断均可在下列出处中复核。本地文件均位于 `/data/workspace/survey/export/{dsh,bl,zz}/` 与 `/data/workspace/survey/repos/deepseek-ai_deepseek-harness`（以 `git show HEAD:<path>` 读取）。

## 引用来源

[1] https://github.com/deepseek-ai/deepseek-harness
> MIT License / Copyright (c) 2026 DeepSeek（LICENSE:1-3）；"version": "0.3.0-rc.1"（package.json:3）

[2] deepseek-ai/deepseek-harness:apps/cli/README.md
> "The `dsh` command is the sole supported Node application launcher: profiles are ordered stacks of plugin-bundle patch layers under the user's own overrides. SDK and ACP are profiles, not separate public bins."

[3] deepseek-ai/deepseek-harness:pnpm-workspace.yaml
> "pnpm 10+ blocks any dependency shipping an install/build script until it is explicitly reviewed here (strictDepBuilds defaults to true: an unlisted script is a hard install error)."

[4] deepseek-ai/deepseek-harness:apps/desktop/package.json
> "Electron desktop shell for a bundled dsh runtime and external plugins"

[5] deepseek-ai/deepseek-harness:packages/sandbox/README.md
> "commands run `read-only`, write only under the session workspace (`workspace-write`), or run unrestricted (`danger-full-access`)… Confinement is same-world only"

[6] deepseek-ai/deepseek-harness:packages/sandbox/sandbox-policy/src/index.ts
> "On Windows, these additional grants apply to file tools only, not sandboxed processes."

[7] deepseek-ai/deepseek-harness:.agents/notes/archived/architecture/2026-08-03-per-session-agent-presets.md
> "Measured cost for a twelve-row composition is ~3ms and ~600KB per session… a preset file is an input, never a persistence target."

[8] deepseek-ai/deepseek-harness:.agents/notes/archived/feature/2026-07-05-dynamic-workflows.md
> "Meta is data: the host never evaluates a metadata literal… replay configurations using a passthrough sandbox do not establish OS enforcement."

[9] deepseek-ai/deepseek-harness:.agents/notes/archived/architecture/2026-08-11-plugin-settings-tabs.md
> "A tab mounts only when first selected and then remains mounted but hidden while the Plugins section stays mounted."

[10] deepseek-ai/deepseek-harness:.agents/notes/archived/architecture/2026-07-19-gui-web-client-architecture.md
> "cordis ctx hosts all runtime facts (services, stores, session scopes) and React is pure projection… subscribe to immutable snapshots via useSyncExternalStore"

[11] deepseek-ai/deepseek-harness:.agents/notes/archived/architecture/2026-06-30-bash-stdin-env-trusted-plugin-api.md
> "The model-facing tool omits `stdin` and `env`… The complete order is scrub(process.env, including DSH_*) → ENV_OVERRIDES → ordinary env → dshEnv."

[12] deepseek-ai/deepseek-harness:.agents/notes/archived/feature/2026-07-07-mcp-client-plugin.md
> "Use the official @modelcontextprotocol/client… The harness does not implement JSON-RPC framing."

[13] deepseek-ai/deepseek-harness:packages/mcp/mcp-client/src/index.ts
> "Stable local namespace for this server's model-facing tool names (`mcp__<serverName>__<rawName>`). Must match `[A-Za-z0-9_-]{1,32}`"

[14] deepseek-ai/deepseek-harness:packages/preset/agent-preset-registry/src/index.ts
> "Registry of YAML-declared presets and the revisions live Agents retain."

[15] deepseek-ai/deepseek-harness:docs/api-gateway.md
> "Unmarked methods do not enter the generated Client types or runtime contributions and cannot be called through `ctx.remote`."

[16] deepseek-ai/deepseek-harness:packages/subagent/README.md
> "subagent-codex/ Runs a real Codex child through the official app-server protocol"

[17] deepseek-ai/deepseek-harness:packages/compaction/README.md
> "older history is condensed into a summary automatically as token pressure builds, on demand with `/compact`"

[18] deepseek-ai/deepseek-harness:packages/skill/README.md
> "Publishes the session skill catalog and the model-facing `skill` loader tool"

[19] deepseek-ai/deepseek-harness:packages/acp/README.md
> "a server that lets programs manage persistent agents over ACP… answer permission prompts; and cancel work without a human in the loop."

[20] deepseek-ai/deepseek-harness:.github/workflows/ci.yml
> "CI runs must never report to the production telemetry endpoint baked into apps/cli/cordis.yml"

[21] deepseek-ai/deepseek-harness:.github/ISSUE_TEMPLATE/config.yml
> "blank_issues_enabled: false"

[22] https://github.com/BruceLanLan/dsh-tier-router
> lib/index.js:15-21 "Main sessions are routed by writing the session request/header before each step (agent/inbox/inserted + plan/mode events)… Subagent children receive their tier directly at creation"

[23] BruceLanLan/dsh-tier-router:lib/pure.js
> "Anchored to command position so prose like "echo rm -rf" does not match. Runner arguments (`env -i rm -rf`) and a backslash escape (`\rm -rf`) still execute rm."

[24] BruceLanLan/dsh-tier-router:lib/preset-sync.js
> "A divergent target WITHOUT the marker is treated as user-owned: it is moved to `tiered.backup-<timestamp>` (never silently deleted)"

[25] BruceLanLan/dsh-tier-router:CHANGELOG.md
> "Removed the `agent/request` waterfall listener: on DSH rc.6 an extra standing-scope waterfall listener makes model requests fail before reaching the adapter"

[26] https://github.com/ZhangZhangCo/dsh-tier-router
> index.js:49 "const registration = ctx.llm.registerAdapter([PROVIDER], router)"

[27] ZhangZhangCo/dsh-tier-router:lib/router.js
> "转发统一走 `ctx.llm.prepareCall({provider, model}).stream(forwarded)`… 档位缺失按阶梯回退，最后回退默认模型，全部失败才产出 error finish chunk（fail-open，绝不静默吞错）"

[28] ZhangZhangCo/dsh-tier-router:lib/classifier.js
> "ASCII keywords therefore need a LEADING word boundary; the one- and two-letter ones get a trailing boundary too, since they are the ones that hide inside longer words."

[29] ZhangZhangCo/dsh-tier-router:lib/jev.js
> "Below this confidence the judgement is treated as an abstention and the heuristic decides."

[30] ZhangZhangCo/dsh-tier-router:benchmarks/RESULTS.md
> "10 个真实样本里 9 个在六种候选顺序下给出了不止一个档位… 没有人工标签，所以**没有任何准确率结论**。"

[31] ZhangZhangCo/dsh-tier-router:CHANGELOG.md
> "Both denominators are kept on purpose… `counts` (per REQUEST)… `turns` (per HUMAN TURN)"

[32] https://docs.openclaw.ai/
> "The Gateway is the single source of truth for sessions, routing, and channel connections."

[33] https://docs.openclaw.ai/gateway/security
> "On a regular host install the Gateway binds to loopback… container images default to an exposed bind (pair that with auth - see the exposure runbook)"

[34] https://openclaw.ai/blog/introducing-openclaw
> "Security: 34 security-related commits to harden the codebase… prompt injection is still an industry-wide unsolved problem"

[35] https://opencode.ai/docs/permissions/
> "The last matching rule wins… The default policy allows `external_directory`, so external paths are not prompted unless you add a rule."

[36] https://docs.claude.com/en/docs/claude-code/hooks
> "When an event fires and a matcher matches, Claude Code passes JSON context about the event to your hook handler. For command hooks, input arrives on stdin."

[37] https://geminicli.com/docs/
> "Gemini CLI has not been optimized for Gemini 4 Neon. To use Gemini 4 Neon, please use Antigravity."

[38] https://docs.all-hands.dev/
> "By default, Agent Canvas starts a backend on your machine. You can also connect it to a VM, Docker, or OpenHands Cloud."

[39] https://v2.tauri.app/security/capabilities/
> "Capabilities define which permissions are granted or denied for which windows or webviews."

[40] https://deepseekharness.io/zh/plugins/dsh-tier-router
> "插件是安装时就在你机器上运行的第三方代码;收录不代表背书——安装前请自行审阅源码。"（社区站，二手导读）

[41] https://deepseekharnessplugins.com/learn/cli-cheatsheet
> "dsh web boots the Web UI at 127.0.0.1:3080… The official automation-only Agent Client Protocol server over JSON-RPC stdio"（社区速查站，二手）

[42] https://tech.ifeng.com/c/8yno8tOwhPu
> "修复了多项问题，包括切换会话时草稿附件丢失、弱网环境下 Web 客户端持续停留在重连状态、部分 Linux 环境中 CLI 启动预检超时"（媒体转述官方 release notes，二手）

[43] https://news.qq.com/rain/a/20260814A062FZ00
> "原生 JavaScript 插件仍在宿主进程中执行，未注入 fs 不代表它在操作系统层面失去文件访问能力。"（二手架构解析，与 DSH 笔记一致）

[44] https://view.inews.qq.com/a/20260824A09W2C00
> "编辑 $DSH_HOME/profiles/<name>/cordis.patch.yml… 显式插件配置优先于环境变量。"（二手运维记录）

[45] https://www.163.com/dy/article/LAJOI3N40511B8LM.html
> "Router 负责承接人类交互、维护全局上下文并分派任务，Worker 则在相互隔离的会话中并发执行具体工作。"（二手报道官方 Super-agent 设计）

[46] https://view.inews.qq.com/k/20260821A0CG8S00
> "Minke v0.1.0 把 DeepSeek Harness 带进了桌面应用… 直接扩展 DSH Web 架构，项目、模型和执行环境仍留在本地电脑。"（二手发布说明）

[47] https://www.tup.tsinghua.edu.cn/upload/books/yz/116816-01.pdf
> "Gateway 启动时自动生成随机 Token，重启后自动更换… 默认:http://127.0.0.1:18789"（出版物，二手）

[48] https://baike.baidu.com/item/Agent%20Harness/69417021
> "2026年8月13日，DeepSeek Harness以 MIT 协议公开源代码… Thread 承载可持续多轮的任务"（百科，二手）

[49] https://finance.sina.com.cn/wm/2026-04-01/doc-inhsywsw1713434.shtml
> "把ACP、subagent、cron、后台CLI四种执行体，全部统一到一个SQLite-backed的任务账本上"（媒体转述，二手；本次未取 OpenClaw 源码核实）

[50] https://baike.baidu.com/item/DeepSeek%20TUI/67758109
> "它提供了在终端中使用的体验… 支持MCP和skills… 并非DeepSeek官方产品"（百科，二手）

[51] https://baike.baidu.com/item/Langflow/67583025
> "Langflow Desktop被披露存在反序列化RCE漏洞，影响1.6.0至1.8.2版本"（百科汇总，二手，CVE 编号未逐条核）

[52] https://baike.baidu.com/item/Excalidraw/67305825
> "AI 功能以插件形式存在，默认关闭… 数据经过 AES-256-GCM 加密后编码进 URL fragment"（百科，二手）

[53] https://baike.baidu.com/item/AnythingLLM/67818613
> "2024年5月，桌面应用版本发布，兼容Windows、macOS和Linux系统… 支持多用户管理和权限控制"（百科，二手）

[54] https://baike.baidu.com/item/RAGFlow
> "RAGFlow提供基于模板的文本切片(Chunking)功能… 文本切片过程可视化，并支持手动调整"（百科，二手）

[55] https://news.qq.com/rain/a/20260319A02SP100
> "单端口复用 WebSocket RPC + HTTP API + Control UI 共用一个端口(默认 18789)"（二手架构解析）

[56] https://view.inews.qq.com/a/20260218A029D900
> "memory_search… semantically search MEMORY.md + memory/*.md before answering questions about prior work"（二手架构解析）

[57] https://news.qq.com/rain/a/20260603A090PM00
> "把默认模式改为 acceptEdits(可信仓库)或 plan(不熟悉的代码库)"（二手调优文章）

[58] https://news.qq.com/rain/a/20260710A028BL00
> "规则按"最后匹配优先"… doom_loop(同一工具重复 3 次)默认"ask""（二手教程，与 [35] 冲突，以官方为准）

[59] https://finance.sina.com.cn/wm/2026-08-14/doc-ininicvf2705842.shtml
> "export const inject = ['tools'] export function apply(ctx: Context) { ctx.tools.register(defineTool({…"（二手插件教程，与 DSH 源码形态一致）

[60] https://tech.ifeng.com/c/8vZ0azYi0Sf
> "DeepSeek Harness开发者预览版(v0.1)正式面向全球开发者开放测试，并同步以MIT协议开源。"（媒体报道官方发布）

[61] https://news.qq.com/rain/a/20260918A08P0K00
> "DeepSeek把Harness这一执行层打开，而LobsterAI则把一个面向真实办公环境的桌面Agent连同其产品/session层、记忆、权限和OpenClaw运行时整合公开出来。"（二手行业评论）

[62] https://finance.sina.com.cn/tech/roll/2026-08-24/doc-inipkvry2930177.shtml
> "Omarchy 4.0 整个桌面环境被重写成一个进程… 系统配置全部改成 Lua 脚本。插件就是一个 Git 仓库。"（二手，OS 级 harness 趋势）

[63] https://new.qq.com/rain/a/20260309A06W3X00
> ".openclaw/agents/ceo/sessions/xxxx.jsonl… memory/YYYY-MM-DD.md… MEMORY.md"（二手架构解析）

[64] https://view.inews.qq.com/a/20260815A04L7400
> "标准模式提供完整的编码工具… PTC模式在此基础上允许模型用 TypeScript 组合多步工具操作"（二手实测）

[65] https://github.com/openclaw/openclaw 、 https://github.com/sst/opencode 、 https://github.com/openai/codex
> 仓库入口（本环境页面抓取受限，未取源码；相关结论以 [32]–[35] 官方文档与 DSH 源码旁证为准）

[66] 其余 A–E 项目仓库入口（本环境未取源码，仅作定位与许可提示）
> https://github.com/QwenLM/qwen-code ；https://github.com/Aider-AI/aider ；https://github.com/OpenInterpreter/open-interpreter ；https://github.com/cline/cline ；https://github.com/continuedev/continue ；https://github.com/block/goose ；https://github.com/charmbracelet/crush ；https://github.com/Hmbown/DeepSeek-TUI ；https://github.com/Kilo-Org/kilocode ；https://github.com/mariozechner/pi-coding-agent ；https://github.com/SWE-agent/SWE-agent ；https://github.com/laude-institute/terminal-bench ；https://github.com/UKGovernmentBEIS/inspect_ai ；https://github.com/ruvnet/ruflo ；https://docs.rs/localharness ；https://agentclientprotocol.com/ ；https://github.com/modelcontextprotocol/servers ；https://github.com/requarks/wiki ；https://github.com/outline/outline ；https://github.com/logseq/logseq ；https://github.com/foambubble/foam ；https://github.com/silverbulletmd/silverbullet ；https://github.com/zadam/trilium ；https://github.com/toeverything/AFFiNE ；https://github.com/infiniflow/ragflow ；https://github.com/Mintplex-Labs/anything-llm ；https://github.com/langgenius/dify ；https://github.com/run-llama/llama_index ；https://github.com/langchain-ai/langchain ；https://github.com/microsoft/graphrag ；https://github.com/HKUDS/LightRAG ；https://github.com/Cinnamon/kotaemon ；https://github.com/QuivrHQ/quivr ；https://github.com/deepset-ai/haystack ；https://github.com/microsoft/autogen ；https://github.com/langchain-ai/langgraph ；https://github.com/n8n-io/n8n ；https://github.com/botpress/botpress ；https://github.com/RasaHQ/rasa ；https://github.com/nonebot/nonebot2 ；https://clawhub.ai ；https://a2ui.org/ ；https://github.com/google/A2UI ；https://github.com/FlowiseAI/Flowise ；https://github.com/langflow-ai/langflow ；https://github.com/activepieces/activepieces ；https://github.com/node-red/node-red ；https://github.com/comfyanonymous/ComfyUI ；https://github.com/tldraw/tldraw ；https://github.com/excalidraw/excalidraw ；https://github.com/AppFlowy-IO/AppFlowy ；https://github.com/janhq/jan ；https://github.com/open-webui/open-webui ；https://github.com/CherryHQ/cherry-studio ；https://github.com/lobehub/lobe-chat ；https://github.com/tauri-apps/tauri ；https://github.com/electron/electron ；https://github.com/lencx/Minke

## 十四、未核事项与补救动作

本章列明本次未能核实的部分及对结论的影响，并给出可执行的补救动作；凡"未获取到"均不等于"不存在"。

表6：未核事项、影响与补救

| 未核事项 | 对结论的影响 | 补救动作 |
|---|---|---|
| 本机是否安装 dsh / Harness 桌面 App | 无法声称已核实用户本机安装状态 | 在目标机执行 `dsh --version`、`ls ~/.dsh/profiles`、`apps/desktop` 安装目录检查 |
| openclaw/openclaw、sst/opencode、openai/codex 源码 | A 类代码级结论只能用官方文档替代 | 在可出网环境 `git clone --depth 1` 后读 `src/gateway`、`packages/opencode/src/permission`、`codex-rs/` |
| ACP 规范站正文 | 协议细节以 DSH 实现为旁证 | 读 agentclientprotocol/agent-client-protocol 的 schema 与 Zed 客户端 |
| C/D/E 类多数项目源码 | 只给设计级判断，无"我发现的问题" | 按 CSV 优先级先补 OpenHands、LangGraph、Activepieces、Excalidraw、Tauri 五个 |
| 各项目 GitHub issue 编号与社区帖原文 | F 章"别人反馈"多为官方自述或二手 | 用 GitHub API 按 `state:all` 拉高赞 issue 与 discussion，存原始 JSON |
| OpenClaw star 数（二手 100k–385k 不一） | 不采用任何数字 | 以 GitHub API 实时值一次性记录并标日期 |
| Langflow/Flowise CVE 编号与影响版本 | 只作"历史上有 RCE 类问题"的定性 | 查 NVD/GHSA 逐条核对，再决定是否写入安全基线 |
| 各项目许可的目录级异化 | 不能替代法务判断 | 对拟嵌入依赖跑 `license-checker` 并人工读 LICENSE |
| ruflo、localharness、Hermes、deepseek-cli 仓库归属 | 仅列线索，未下判断 | 先确认 canonical repo，再决定是否需要深读 |
| Marguerite 自身技术栈与现状 | 分级建议为通用判断，非针对性评审 | 提供 Marguerite 仓库后，按第十二章逐条映射为具体改动项 |

需要特别说明的三点边界。第一，本次"本地安装"部分只能以官方仓库源码、官方文档与插件仓库为一手证据：本环境全盘扫描未检出本地安装的 dsh 或 DeepSeek Harness 桌面 App（仅命中 Python 第三方 `jedi` 的 typeshed 无关目录），因此报告不描述任何"用户机器上实际装了什么、装在哪、版本几何"。第二，DSH 的 26,028 个文件中，本次逐行读取的是约 20 个关键配置/ README/源码文件与 6 篇设计笔记，其余（如 `packages/client` 3883 文件、`experimental` 3841 文件、`snapshots/` 2375 个回归快照）只通过文件清单与索引笔记把握结构，未逐文件审读；由此得出的"静默失效""版本耦合"等判断均已标为推断。第三，`.agents/notes` 中委托方给出的若干路径（如 `archived/feature/2026-08-11-plugin-settings-tabs.md`）在 HEAD 已迁至 `archived/architecture/`，本报告按实际路径读取，并在引用中保留真实路径。

最后一句给决策者：这一轮生态里最稀缺的不是功能，而是"可审计的自动行为"和"升级不毁用户数据"。Marguerite 若能把这两件做扎实，功能上慢半拍并不会输；反过来，功能再全，只要出现一次"插件升级把用户预设清空"或"Agent 静默改了工作区外的文件"，信任就归零了。证据锚点见第四、五、九、十二章。

完整链接清单：[开源项目链接清单.csv](/data/workspace/dr:20261213-marguerite/开源项目链接清单.csv)（72 行项目记录，八列：项目名、类别、主链接、关键文件/代码链接、问题反馈链接、许可、与桌面端关系、备注）。
