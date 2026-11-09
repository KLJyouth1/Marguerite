# 知识库、文档上下文与开发者生态证据矩阵

> 调研范围：Qoder、TRAE、Cursor、Windsurf、Claude Code、GitHub Copilot、Replit。  
> 访问日期统一为 **2026-11-07**。仅采用公开官方文档、官方博客、官方条款、状态页和合作伙伴页面；未用第三方爆料补齐缺口。  
> 本文是研究记录，不是安全、密码学或隐私审计。“官方页未披露”不等于功能不存在。

## 0. 口径与四个时点校正

- **官方口径**：单个官方页面直接陈述。
- **多方交叉**：两类以上官方页面相互印证；不代表独立第三方审计。
- **单一爆料**：媒体或第三方说法；本文未采用。
- **无法核实**：页面失效、需要登录，或官方页面口径冲突且无法从公开资料消解。
- 未额外加入 Kimi/Coze：Qoder 的团队知识工程和 Replit 的生态商业化已提供代表性样本，避免为凑数扩展。

四个容易误判的时点：

1. **TRAE 的 Indexing & Docs 是遗留机制**：2026-10-22 及之后发布的客户端版本停用该功能；旧版本暂不受影响，后续文件问答转向输入框“Upload Attachment”。见 [Codebase indexing](https://docs.trae.ai/ide/codebase-indexing?_lang=en) 与 [@ symbols](https://docs.trae.ai/ide/number-sign?_lang=en)。
2. **GitHub Copilot Knowledge Bases 已于 2025-11-01 退役，由 Copilot Spaces 替代**。见 [Sunset notice](https://github.blog/changelog/2025-08-20-sunset-notice-copilot-knowledge-bases/)。
3. **Cursor 当前检索文档与早期研究博客口径不同**：当前 Search 文档描述本地 Instant Grep、明确“不存储代码库 embeddings”；2026-01 官方博客仍描述云端语义索引及团队索引复用。不能直接把旧语义索引架构当成当前事实。见 [Search](https://cursor.com/docs/agent/tools/search) 与 [Securely indexing large codebases](https://cursor.com/blog/secure-codebase-indexing)。
4. **Replit 的 Extension 分成条款不能套用到 Skills、模板或 MCP**：公开条款更新于 2023 年，只写“指定比例”，未公开固定百分比。见 [Extensions Terms](https://replit.com/site/extensions-terms)。

---

## 1. 知识库、文档上下文与记忆

| 产品 | 机制 | 公开事实原文短摘录 | 权限、更新删除、限制与缺口 | 官方 URL | 访问日期 | 证据等级 |
|---|---|---|---|---|---|---|
| **Qoder** | Workspace Index；`@` 引用 | 索引：“**Only vector data is retained in the cloud.**”；`@` 可引用“**documents, workspace files, or folders**”。 | 少于 10,000 文件可自动创建/更新索引，更大仓库需手动；`.gitignore` 与 `.qoderignore` 可排除文件。上传必要代码生成向量后删除上传代码；云端向量保留期限、删除 SLA、跨项目权限继承未披露。 | [Workspace index](https://docs.qoder.com/qoder/indexing)；[Send messages](https://docs.qoder.com/qoder/conversation-input) | 2026-11-07 | 多方交叉 |
| **Qoder** | Knowledge Base、Repo Wiki、Knowledge Cards、Memory 边界 | KB 可选“**User or Workspace**”；Memory 页区分“Memory = Preferences, context, and experience”“Repo Wiki = Project knowledge generated from a codebase”“Knowledge Base = Team-maintained structured information”。 | KB 支持本地 PDF、Office、Markdown、TXT、CSV、HTML 和图片，可移除或替换过期文件；当前页未披露网页 URL 导入、存储位置、自动重建周期、细粒度 ACL 和档位门控。Repo Wiki 支持提交间增量更新、暂停/恢复、重新生成、Git 导入导出和团队发布；团队拉取会替换当前分支/语言的本地版本；生成/更新消耗 Credits。Memory 是本机长期记忆，可查看、清空，未披露跨设备同步。 | [Knowledge Base](https://docs.qoder.com/qoder/knowledge-base)；[Repo Wiki](https://docs.qoder.com/qoder/repo-wiki)；[Knowledge Cards](https://docs.qoder.com/qoder/knowledge-cards)；[Memory](https://docs.qoder.com/qoder/memory) | 2026-11-07 | 多方交叉 |
| **TRAE** | 遗留 Codebase Index、`@Folder`、`@Doc` | 旧 `@Doc`：“document data will be transmitted … for vectorization”；向量化后服务器删除文档和向量，结果回传本机；删除文档集同步删除本地数据。 | **2026-10-22 及之后发布客户端停用 Indexing & Docs／`@Doc`**；旧版本暂不受影响。旧索引支持自动更新、手动重建和 ignore；替代入口是 Upload Attachment，但新附件的格式上限、索引方式、保留和删除机制未在该页披露。 | [Codebase indexing](https://docs.trae.ai/ide/codebase-indexing?_lang=en)；[@ symbols](https://docs.trae.ai/ide/number-sign?_lang=en) | 2026-11-07 | 官方口径 |
| **TRAE** | Global／Project Memory；Privacy Mode | “**Memory data is stored locally and cannot be shared across devices.**”；记忆可直接编辑 Markdown，或由 AI 自动/按请求增删改。Privacy Mode 开启后，聊天、相关代码片段和输出不用于分析、产品改进或训练。 | Memory 不是团队知识库，不能跨设备共享；敏感信息默认不自动保存，除非用户明确要求。Privacy Mode 仅在登录账户时生效；官方另称无论该开关如何，代码库文件均不用于上述用途。旧索引明文删除口径不能外推到新附件链路。 | [Memories](https://docs.trae.ai/ide/memories?_lang=en)；[Privacy mode](https://docs.trae.ai/ide/privacy-mode?_lang=en) | 2026-11-07 | 多方交叉 |
| **Cursor** | 当前代码检索、`@` 上下文、Rules | 当前 Search：“**Instant Grep builds and queries its index on your machine**”；“**does not store embeddings of your codebase for search**”。`@` 支持文件、目录、终端、历史聊天、Git diff 和 Browser。Rules：“**Large language models don't retain memory between completions.**” | Project Rules 在 `.cursor/rules` 版本化；Team Rules 属 Teams/Enterprise。Rules 是持久提示上下文，不应称为自动记忆。当前 Search 与 2026-01 语义索引博客存在时间口径差异；旧 `@Docs` 和 codebase-indexing 文档 URL 当前为 404。当前索引的显式删除界面和 SLA 未披露。 | [Search](https://cursor.com/docs/agent/tools/search)；[Prompting agents](https://cursor.com/docs/agent/prompting)；[Rules](https://cursor.com/docs/rules)；[历史索引博客](https://cursor.com/blog/secure-codebase-indexing) | 2026-11-07 | 多方交叉，现况部分待复核 |
| **Cursor** | Notion 文档上下文；Cloud Agent 数据边界 | Notion 集成：“Add the **pages, databases, and Notion spaces** your agent needs”；权限“**set per agent in Notion**”。Cloud Agents 的仓库副本“stored temporarily while the agent runs”且“**Deleted after the agent completes**”。 | Notion 侧需 Business/Enterprise；权限不继承自发起运行的人。Cloud Agent 的临时仓库删除承诺不等于旧语义索引的删除承诺。Privacy Mode 可个人或团队强制开启；其“不训练”不覆盖所有第三方 MCP/连接器自身的数据政策。 | [Notion](https://cursor.com/docs/integrations/notion)；[Privacy and Data Governance](https://cursor.com/docs/enterprise/privacy-and-data-governance)；[Security](https://cursor.com/security) | 2026-11-07 | 多方交叉 |
| **Windsurf** | 团队 Knowledge Base；远程仓库索引 | KB（Beta）仅 Teams/Enterprise；管理员 OAuth 连接 Google Drive，最多 50 篇 Google Docs。明确警告：“**These docs do not obey individual user access controls**”，即管理员加入后全团队可见。 | 仅支持 Google Docs；图片不导入，图表、表格和格式化文本支持；未披露文档自动刷新、删除同步和保留期限。远程索引支持 GitHub/GitLab/Bitbucket、分支选择及按天数自动重建；Store Snippets 未勾选时，官方称生成 embeddings 后删除代码和片段，采用单租户实例。 | [Context Awareness](https://docs.windsurf.com/context-awareness/overview)；[Remote Indexing](https://docs.windsurf.com/context-awareness/remote-indexing) | 2026-11-07 | 多方交叉 |
| **Windsurf** | Memories／Rules；`@web`、`@docs`、URL | 自动记忆存于 `~/.codeium/windsurf/memories/`；“**not committed to your repository**”；官方建议可靠且需团队共享的知识写入 Rule 或 `AGENTS.md`。网页阅读：“**page reads happen entirely on your device within your network**”。 | 自动记忆仅本机、按 workspace 隔离；Rules 才能版本化和团队共享。远程索引页面首行写“仅 Enterprise Plugins”，同页正文及 Overview 又写 Teams and Enterprise，档位需复核。并非所有网页均可解析；`@docs` 是查询高质量文档列表，不等于用户私有知识库。 | [Memories & Rules](https://docs.windsurf.com/windsurf/cascade/memories)；[Web and Docs Search](https://docs.windsurf.com/windsurf/cascade/web-search) | 2026-11-07 | 多方交叉 |
| **Claude Code** | 本地代码读取；CLAUDE.md／AGENTS.md；Auto Memory | 本地 FAQ：“Source files are read locally”且“**Nothing is indexed, uploaded as a whole repo**”。CLAUDE.md 支持 user/project/org/local 作用域；Auto memory 是 Claude 自己写的学习笔记。 | 该“无整库索引”口径针对本地 Claude Code；云会话会克隆仓库到隔离 VM。Auto memory 每仓库、本机保存，不跨机器或云环境；启动仅加载 `MEMORY.md` 前 200 行或 25KB，主题文件按需读取。CLAUDE.md 是上下文而非强制策略，强制约束需 Hooks/权限；项目文件可经版本控制共享。 | [User FAQ](https://support.claude.com/en/articles/14554922-claude-code-user-faq)；[Memory](https://code.claude.com/docs/en/memory) | 2026-11-07 | 多方交叉 |
| **Claude Code** | `@path` 导入、WebFetch、数据保留 | CLAUDE.md 可用 `@path/to/import`，最多四跳；WebFetch“fetches the page and converts … to Markdown”，但“**lossy by design**”。商业 Team/Enterprise/API 标准保留 30 天。 | 消费者允许模型改进时保留 5 年，不允许时 30 天；ZDR 仅符合资格的 Enterprise 组织，非标准 Enterprise 默认包含。本地会话转录默认明文缓存 30 天；Auto memory 不随该清理周期自动删除，需编辑或删除。云会话可单独删除；无内建团队精选知识库，通常由文件、Skills 或 MCP 承担。 | [Memory](https://code.claude.com/docs/en/memory)；[Tools reference](https://code.claude.com/docs/en/tools-reference)；[Data usage](https://code.claude.com/docs/en/data-usage) | 2026-11-07 | 多方交叉 |
| **GitHub Copilot** | Copilot Spaces 共享知识 | Spaces 可加入 instructions、GitHub 文件/目录、自由文本和 GitHub URL（含 Issues/PRs）；“**Anyone with a Copilot license can use Spaces**”；附件代码始终取仓库 `main` 最新版本。组织空间支持 admin/editor/viewer/no access。 | Spaces 仍为 public preview；管理员可删除空间，editor 不能修改共享设置或删除。IDE 通过 GitHub MCP 使用 Spaces 时，**不支持 repository context 和 uploaded files**，但支持 GitHub 文件、文本、Issues、PRs 和 instructions。公开空间默认只读，查看者也只能看到自己原本有权访问的来源。旧 Knowledge Bases 已退役。 | [Create Spaces](https://docs.github.com/en/copilot/using-github-copilot/copilot-spaces/creating-and-using-copilot-spaces)；[Use in IDE](https://docs.github.com/en/copilot/how-tos/provide-context/use-copilot-spaces/use-copilot-spaces)；[Collaborate](https://docs.github.com/en/copilot/how-tos/copilot-on-github/customize-copilot/copilot-spaces/collaborate-with-others)；[退役通知](https://github.blog/changelog/2025-08-20-sunset-notice-copilot-knowledge-bases/) | 2026-11-07 | 多方交叉 |
| **GitHub Copilot** | Copilot Memory；仓库语义索引 | Memory 分“**Repository-level facts**”和“**User-level preferences**”；付费计划可用。仓库事实可向协作者共享，并带代码引用；默认到期时间“**90 days**”，组织可将仓库事实设为 7–180 天。索引页：“**Copilot will not use your indexed repository for model training.**” | Memory 是概率性上下文，不是始终遵守的规则；一致约束仍应使用 custom instructions。支持手动删除、秘密检测和自动投票退役；禁用仓库 Memory 不必然删除既有事实。非 GitHub 仓库的 VS Code 语义索引会上传数据到 GitHub，组织/企业策略默认关闭；内容排除是在传给 Chat 前过滤，不应误读为“一定不建立索引”。 | [Copilot Memory](https://docs.github.com/copilot/concepts/prompting-and-context/copilot-memory)；[Repository indexing](https://docs.github.com/copilot/concepts/prompting-and-context/repository-indexing)；[GitHub Intelligence](https://github.blog/changelog/2026-10-28-github-intelligence-puts-your-code-context-and-history-to-work/) | 2026-11-07 | 多方交叉 |
| **Replit** | 文件/网页/集成上下文；`replit.md`；仓库理解 | “plus”菜单可加入文件、Skill、设计系统和集成；也可粘贴链接或要求 Web Search。`replit.md` 自动包含在项目上下文中，承载架构、偏好和编码风格。GitHub/GitLab 工作流可“**Understand your codebase**”。 | 未找到公开资料说明 Replit 是否采用持久向量代码索引、索引重建或删除机制，故不猜测。仓库开发流程标为 early-access，且需要已有仓库授权；连接账户不会扩大原权限。`replit.md` 可人工编辑，Agent 也可随项目学习更新。 | [Add context](https://docs.replit.com/chat/add-context)；[replit.md](https://docs.replit.com/features/project-setup/replit-dot-md)；[Code with Replit](https://docs.replit.com/build/code/code-with-replit) | 2026-11-07 | 多方交叉 |
| **Replit** | Memories、Custom Instructions、Skills 边界 | Memories“**private by default**”，协作者共享默认关闭；官方区分：“Custom Instructions = Always”；“Skills = When relevant”；“Memories = contextual evidence, not executable instructions”。 | 用户记忆属于一个 builder/workspace，项目记忆属于一个 Project；显式请求和 Custom Instructions 优先于 Memory。可查看、更新或关闭，但公开页未披露底层存储位置、精确保留期和彻底删除 SLA。“不保留个人/敏感信息”是官方产品声明，不是独立审计结论。 | [Memories](https://docs.replit.com/chat/memories)；[Memories, Custom Instructions, and Skills](https://docs.replit.com/chat/memories-custom-instructions-and-skills) | 2026-11-07 | 多方交叉 |

---

## 2. 开发者生态与知识/生态转化

| 产品 | 机制与公开事实原文短摘录 | 权限、商业化限制与缺口 | 官方 URL | 访问日期 | 证据等级 |
|---|---|---|---|---|---|
| **Qoder** | Plugins 可将“**rules, skills, agents, commands, MCP servers, and hooks**”打包；Connectors 市场支持 Partner 标识和自定义 MCP。Global Partner Program 路径为申请、审核、洽谈、签约、产品培训认证、合作。 | 插件 ZIP 制作/上传不等于公开发布；公开页未给插件销售或第三方收入分成比例。伙伴页主要面向区域渠道和企业合作，不是明确的插件创作者分成计划。 | [Plugins](https://docs.qoder.com/qoder-plugins)；[Connectors](https://docs.qoder.com/qoder/connectors)；[Partners](https://qoder.com/partners) | 2026-11-07 | 多方交叉 |
| **TRAE** | MCP Marketplace 提供社区服务器；支持本地/cloud MCP、项目 `.trae/mcp.json`。Skills 支持本地上传和市场安装，采用“**Dynamic on-demand loading**”，先读简述、相关时才加载全文。 | 项目 MCP 配置必须信任工作区来源。未找到官方 Skills/Agent 发布者收入分成、大使素材包或公开 API 分成条款。 | [Add MCP servers](https://docs.trae.ai/ide/add-mcp-servers?_lang=en)；[Skills](https://docs.trae.ai/solo/skills?_lang=en) | 2026-11-07 | 多方交叉 |
| **Cursor** | 同时支持 Agent Plugins 开放标准和自有插件格式；Agent SDK 用版本化 Markdown＋TypeScript 定义、测试、评估和部署 Agent。Publisher Terms：“**Anysphere offers the Marketplace to publishers free of charge**”，且插件必须免费，不得直接或间接收费。Ambassadors 提供个人 Credits、论坛标识/moderation、meetup 经费和 Slack 社群；另有公开品牌素材包。 | Marketplace 是免费分发渠道，不是付费插件商店；审批不等于官方安全背书。大使收益主要是 Credits 和社区资源，不是销售分成。插件下架后已安装用户可能继续使用，官方保留禁用/移除权利。 | [Plugins](https://cursor.com/docs/plugins)；[Agent SDK](https://cursor.com/docs/agent-sdk)；[Publisher Terms](https://cursor.com/marketplace-publisher-terms)；[Ambassadors](https://cursor.com/ambassadors)；[Brand](https://cursor.com/brand) | 2026-11-07 | 多方交叉 |
| **Windsurf** | MCP Marketplace 一键安装；官方 MCP 有蓝色标识；deeplink 可嵌入文档直达指定服务器。Teams/Enterprise 可配置自定义 MCP Registry 和白名单。 | Enterprise 用户需先启用 MCP；一旦配置白名单，非白名单服务器全部阻止。未披露 MCP 发布者收入分成或独立插件 SDK 商业机制。 | [MCP](https://docs.windsurf.com/windsurf/cascade/mcp) | 2026-11-07 | 官方口径 |
| **Claude Code** | MCP 连接外部工具；Plugins 打包 Skills、Agents、Hooks、MCP。自建 marketplace 只是含 `.claude-plugin/marketplace.json` 的目录/仓库，“**a catalog, not a hosted store**”。Agent SDK 提供 Python/TypeScript。更大的 Claude Marketplace 同时承载 connectors/plugins、可采购的 agents/products 和 service partners。 | Claude Code 插件 marketplace 与 Claude Marketplace 不是同一概念。后者允许客户用部分 committed Anthropic spend 采购合作产品，但未公开统一第三方分成比例。插件启用后会在每轮暴露名称/描述并产生上下文成本，官方提供成本估计。 | [MCP](https://code.claude.com/docs/en/mcp)；[Plugins](https://code.claude.com/docs/en/plugins)；[Agent SDK](https://code.claude.com/docs/en/agent-sdk/overview)；[Claude Marketplace](https://claude.com/resources/articles/claude-marketplace) | 2026-11-07 | 多方交叉 |
| **GitHub Copilot** | Copilot CLI 内置 GitHub MCP、支持自定义 MCP；`/plugin install owner/repo` 可从 GitHub 仓库安装插件，插件可打包 MCP、agents、skills、hooks。Skills 可跨 Copilot CLI、cloud agent 和 VS Code。Spaces 也能经 GitHub MCP 进入 IDE。 | 公开资料未显示统一的付费插件商店或第三方收入分成；GitHub 仓库分发意味着权限审查、供应链治理仍需用户/组织承担。 | [Copilot CLI GA](https://github.blog/changelog/2026-02-25-github-copilot-cli-is-now-generally-available/)；[Spaces in IDE](https://docs.github.com/en/copilot/how-tos/provide-context/use-copilot-spaces/use-copilot-spaces) | 2026-11-07 | 官方口径 |
| **Replit** | 支持 curated/custom MCP，且提供 Replit MCP Server 给其他客户端。Skills Directory 分官方、Partner 和 Community；官方选择器内 Skills 经安全审查，外部来源未审查。Extensions Terms 规定开发者可获得“**a specified portion of the Net Subscription Revenues**”，以 Cycles 在月末后 30 日内支付。另有 Integration/Solution/Government/Education Partner 和 Creators 计划，提供联合营销、转介、培训等。 | 分成比例未公开且可通知调整；条款较旧，需确认当前适用性。**不得把该条款套用为 Skills/Templates/MCP 分成**。Solution Partner 的具体佣金和 deal registration 仅在 onboarding 说明；Creators 是内容合作计划，不等同开发者市场收入。 | [MCP](https://docs.replit.com/chat/connect-through-mcp)；[Skills directory](https://docs.replit.com/features/agent/skills-directory)；[Extensions Terms](https://replit.com/site/extensions-terms)；[Partners](https://replit.com/partners)；[Creators](https://replit.com/creators) | 2026-11-07 | 多方交叉 |

---

## 3. 官网支撑 IA：各页面承担的角色

下表描述页面内容本身，不把“能提升转化”当作已证实效果。所有链接访问日期均为 **2026-11-07**，证据等级为**官方口径**；多处页面互证的为**多方交叉**。

| 产品 | Docs/Guides：首次成功 | Changelog/Blog/Community | Trust/Security/Status/Support | 官方 URL |
|---|---|---|---|---|
| **Qoder** | Quickstart 以“小仓库＋可运行测试”完成首次可验证任务，最后一步引导把持久知识存入 KB/Repo Wiki；另有分产品安装与企业方案。 | Release Notes 按 Qoder、IDE、CLI、JetBrains 分线；Customer Cases 展示知识工程落地，属于团队采纳佐证。 | FAQ/Troubleshooting 负责故障自愈；Feedback 指导复现信息、截图和诊断材料，崩溃诊断上传逐次征求同意。本轮未核实独立公开 status/trust 中心。 | [Quickstart](https://docs.qoder.com/qoder/quickstart)；[Release Notes](https://docs.qoder.com/release-notes/qoder)；[Feedback](https://docs.qoder.com/qoder/feedback)；[知识工程案例](https://docs.qoder.com/customer-cases/qoder-case-gaode) |
| **TRAE** | Get Started 覆盖安装、导入项目、首个开发任务，并把 Skills、Commands、Rules、Memory 列为后续上下文管理。 | Changelog 承担版本变化；Blog 承担产品理念、安全和最佳实践；首页同时把开放 Agent 生态作为发现入口。 | Privacy Mode 解释训练与本地代码边界；企业页承担安全采购叙事；Troubleshooting 负责网络、客户端等问题。独立公开 status/trust 中心未核实。 | [Get Started](https://docs.trae.ai/ide/get-started-with-trae-desktop?_lang=en)；[Changelog](https://docs.trae.ai/ide/changelog)；[Blog](https://www.trae.ai/blog)；[Privacy Mode](https://docs.trae.ai/ide/privacy-mode?_lang=en) |
| **Cursor** | Quickstart 路径是“解释代码库→小修改→审查 diff→运行检查”，并链接更深入的 Learn Guides。 | Changelog 发布功能，Blog/Research 解释索引等技术机制；Forum 与 Ambassadors 承担新手帮助、meetup 和反馈。 | Security 页汇总认证、子处理方、Privacy Mode、账号删除和漏洞披露；Trust Center 提供报告；状态页公告已迁移到 `status.x.ai`。 | [Quickstart](https://cursor.com/docs/get-started/quickstart)；[Changelog](https://cursor.com/changelog)；[Security](https://cursor.com/security)；[状态迁移通知](https://status.cursor.com/)；[Ambassadors](https://cursor.com/ambassadors) |
| **Windsurf** | Getting Started 覆盖下载、导入 VS Code/Cursor 配置、onboarding 和首个 AI 项目；上下文、MCP、Rules 文档承接进阶。 | Changelog 区分 Editor/Next/JetBrains；Blog 发布 Wave 和产品更新；官方故障文档链接 Reddit、Discord、X 和支持平台。 | Security 页/Trust Center 用于安全资料申请；Status 单列 Cascade、Tab 等组件；Support 处理功能请求和故障。Security 正文本轮抓取 500，内容需复核。 | [Getting Started](https://docs.windsurf.com/windsurf/getting-started)；[Changelog](https://windsurf.com/changelog)；[Security](https://windsurf.com/security)；[Status](https://status.windsurf.com/)；[Common issues](https://docs.windsurf.com/troubleshooting/windsurf-common-issues) |
| **Claude Code** | Quickstart 覆盖安装、登录、探索代码库、首个修改；Best Practices、Prompt Library 和 FAQ 继续指导上下文、权限及记忆。 | Docs Changelog 跟踪客户端变化；Claude Resources 和 Marketplace 同时承担教育、合作产品发现与伙伴转化。 | Trust Center 提供合规资料；Status 有 Claude Code 独立组件；支持 FAQ 按“开始使用→日常→进阶→隐私与信任”组织。 | [Quickstart](https://code.claude.com/docs/en/quickstart)；[Changelog](https://code.claude.com/docs/en/changelog)；[Trust Center](https://trust.anthropic.com/)；[Status](https://status.claude.com/)；[FAQ](https://support.claude.com/en/articles/14554922-claude-code-user-faq) |
| **GitHub Copilot** | Quickstart 从 Copilot Free 和首个问题开始；Spaces tutorials/how-tos 将“创建知识空间→添加上下文→提问→团队共享”串成路径。 | GitHub Blog/Changelog 是功能和弃用通知主入口；Community Discussions 用于集中反馈和发布讨论。 | Docs 提供策略、内容排除、记忆权限；GitHub Status 单列 Copilot 与模型提供方；GitHub Support 处理迁移和账户问题。Trust Center 正文本轮未成功读取。 | [Quickstart](https://docs.github.com/en/copilot/get-started/quickstart)；[GitHub Intelligence](https://github.blog/changelog/2026-10-28-github-intelligence-puts-your-code-context-and-history-to-work/)；[GitHub Status](https://www.githubstatus.com/)；[Support](https://support.github.com/) |
| **Replit** | Get Started 用“咖啡店开业”贯穿调研、连接资料、Routine、建站到发布；Use Cases 和 Templates 提供可复制起点，而非只讲抽象功能。 | Docs Updates 持续发布变化；Blog、Creators、Partners、Certifications 分别承担产品叙事、内容传播、渠道/集成和教育转化。 | Security 文档负责漏洞披露；Status 单列 Replit Agent 等组件；Enterprise/Security Center 资料承担团队采购与治理叙事。 | [Get Started](https://docs.replit.com/home/get-started)；[Updates](https://docs.replit.com/updates)；[Partners](https://replit.com/partners)；[Creators](https://replit.com/creators)；[Security](https://docs.replit.com/legal-and-security-info/security)；[Status](https://status.replit.com/) |

---

## 4. 对独立 AI Agent 工作台值得借鉴的机制

### 4.1 事实层：竞品已经公开展示的模式

| 编号 | 可复用机制 | 公开事实依据 |
|---|---|---|
| **F1** | 把“知识”拆成不同对象，而非一个向量库包打天下 | Qoder 区分 Memory、Repo Wiki、Knowledge Base；Replit 区分 Memories、Custom Instructions、Skills；Windsurf 区分 Memories、Rules、Workflows、Skills；Claude Code 区分 CLAUDE.md 与 Auto memory。 |
| **F2** | 新鲜度、重建、过期和删除是一等生命周期 | Qoder Repo Wiki 按提交增量更新；Copilot Spaces 跟随 `main`，Memory 有引用校验、投票、90 天默认到期和手动删除；TRAE 对停用功能给出数据清理和替代入口。 |
| **F3** | 团队知识的“空间权限”和“来源权限”可能不同 | Copilot Spaces 有 admin/editor/viewer 且查看者仍受原来源权限约束；Windsurf 则明确管理员加入 Google Doc 后，不再遵循每个用户的 Drive 权限。 |
| **F4** | 本地处理与云端处理需要分别说明 | Qoder 云端只留向量；TRAE 旧索引删除上传明文；Cursor 当前 Instant Grep 在本地且不存 embeddings；Claude Code 本地只发送任务所需片段。 |
| **F5** | Git 是团队知识共享和审查的天然载体 | Qoder 可导出 `.qoder/repowiki` 后提交、拉取和导入；CLAUDE.md、Cursor Project Rules、Windsurf Rules 均可版本化。生成知识与人工规则被明确区分。 |
| **F6** | 自动记忆需要可见、可删、可过期，并能晋升为显式规则 | Copilot Memory 有所有权、引用、投票和 TTL；Windsurf 建议可靠团队知识写入 Rule/AGENTS.md；Replit 默认私有、共享默认关闭；Claude Auto memory 本机保存。 |
| **F7** | Skills/Rules/MCP 的组合包与按需加载成为生态标准形态 | Qoder、Cursor、Claude Code、Copilot 均支持多组件插件；TRAE Skills 按需加载；Claude 插件页展示 Context cost；Windsurf 支持文档 deeplink 一键安装 MCP。 |
| **F8** | 首次成功文档不是功能清单，而是“小任务→验证→沉淀→共享”路径 | Qoder 以可验证修改收尾并引导沉淀知识；Cursor 以解释代码库、修改和测试收尾；Replit 以真实咖啡店项目完成研究、发布和持续 Routine。 |
| **F9** | 生态商业模式存在多种而非单一“插件抽成” | Cursor 选择免费插件＋大使社区资源；Replit 同时存在 Extension 收入分成、Solution Partner 转介、Creators 内容合作；Claude Marketplace 连接插件、产品采购和服务伙伴。 |

### 4.2 推断层：对 Marguerite 的建议（不是竞品事实）

1. **建立六层上下文契约**：一次性附件、代码索引、Repo Wiki、精选知识库、个人/项目记忆、Rules/Skills。每层公开 `作用域、写入者、加载时机、TTL、共享范围、删除方式`，避免用户把“记得”误认为“必须遵守”。
2. **做知识对象生命周期，而不仅是上传按钮**：来源 URL/commit/分支、最后同步、内容哈希、索引状态、失败原因、重新索引、导出、彻底删除和停用迁移应统一可见。优先实现“来源仍有效才使用”和显式 TTL。
3. **权限默认从严，明确两种模式**：`继承来源 ACL` 与 `管理员强制团队可见` 必须在 UI 中显著区分；尤其要防止把“加入即全团队可见”做成隐式扩权。
4. **本地优先，云端按源逐项授权**：默认本地索引与本地记忆；需要云端向量时，展示上传文件范围、明文是否删除、向量保留期、删除入口及子处理方。`.gitignore` 之外提供工作台专用 ignore 和 secrets 检测。
5. **Git 可审查知识与自动生成知识双轨并行**：Rules、Skills、团队约定采用 Markdown 和 PR 审查；Repo Wiki/Knowledge Cards 可自动生成和增量更新，但重要回答仍需回查当前代码、配置、测试和运行时。
6. **记忆晋升工作流**：自动记忆先进入“候选/个人”状态，用户确认后才升级为项目规则或团队知识；提供引用、最近验证时间、冲突提示、过期和一键遗忘，不直接把全部历史对话永久向量化。
7. **插件清单同时描述能力和成本**：一个包可含 Skills、Rules、Agents、MCP、Hooks，但安装前应显示权限、网络端点、脚本、上下文占用、审计状态和发布者；文档支持一键安装链接，团队支持私有 registry/allowlist。
8. **围绕首次成功重组 IA**：首页→10 分钟可验证任务→保存为知识/Skill→邀请团队共享；在对应空状态直接链接相关 Guide。Changelog、弃用迁移、Security、Status、Support 应与团队管理/采购入口互相可达，而不是藏在孤立页脚。
9. **商业化分阶段，避免过早“市场抽成”**：先做免费开放 Skills 与伙伴认证，再引入付费 Extension/服务和渠道转介；若开放分成，必须分别写清 Skills、插件、模板、MCP 的适用条款。大使侧可提供品牌素材、Credits、meetup 经费和认证，而非只给 referral link。

---

## 5. 抓取失败与需主会话复核项

| 优先级 | 项目 | 当前结论与待复核内容 | 证据等级 |
|---|---|---|---|
| **P0** | Cursor 当前代码索引 | 当前 Search 文档称本地 Instant Grep、无云端 embeddings；2026-01 博客仍描述语义索引与团队复用。旧 `docs/context/codebase-indexing`、`docs/context/@-symbols/@docs` 已 404。**无法核实**各客户端/档位是否仍存在独立云端语义索引，建议用当前客户端和隐私设置实测。 | 无法核实 |
| **P0** | TRAE 2026-10-22 后附件链路 | 停用通知已确认，但旧客户端不受影响。新 Upload Attachment 的索引、文件上限、向量位置、保留/删除机制公开页未说明；不能把旧 `@Doc` 的“服务器连向量也删除”套到附件。 | 无法核实 |
| **P0** | Windsurf 档位与知识权限 | Remote Indexing 页首“Enterprise only”与正文/Overview 的“Teams and Enterprise”冲突。Knowledge Base 管理位于团队设置，**需人工登录，未能核实**。Security 正文抓取返回 500，认证细节需另取 Trust Center 资料。 | 无法核实 |
| **P1** | Qoder Knowledge Base 后端与商业化 | 公开页未说明 KB 文件实际存储位置、索引刷新 SLA、工作区内细粒度 ACL、跨设备同步和档位限制。Qoder App 与 Qoder IDE 的索引上限/集中管理口径也应按产品形态分别复核。 | 官方页未披露 |
| **P1** | Replit 商业条款时效 | Extension 分成条款为 2023 年版本，百分比未公开；需确认当前 Extensions Store 与新版 Skills/Templates/MCP 的关系。Memory 设置页 `replit.com/settings/knowledge` **需人工登录，未能核实**。 | 无法核实 |
| **P1** | Copilot Spaces/Memory 实际组织策略 | Spaces 为 public preview，Business/Enterprise 可能还受 preview policy 管理；IDE 不支持上传文件和 repository context。组织 Memory 设置、仓库事实管理和个人偏好页 **需人工登录，未能核实**。GitHub Trust Center 正文本轮为空。 | 无法核实 |
| **P1** | Claude Code 本地与云会话边界 | `claude.com/code` 本轮返回区域不可用，但公开 Docs/Support 可读。FAQ 的“不索引整库”针对本地执行；云会话克隆仓库并保存会话数据，不能用同一句话覆盖。ZDR 资格需账户团队确认。 | 部分无法核实 |
| **P2** | 账户内知识/索引管理页 | Windsurf `/team/settings`、Replit Memory 设置、GitHub Copilot Memory 设置等均 **需人工登录，未能核实**；未等待、未尝试绕过。 | 无法核实 |
| **P2** | 未找到分成不等于没有分成 | Qoder、TRAE、Windsurf、GitHub Copilot 的本轮官方生态文档未见统一第三方销售分成；应标“未披露”，不要写成“0%”或“没有商业计划”。 | 官方页未披露 |
| **P2** | 安全表述的证据边界 | “无法从 embeddings 还原源码”“不保留敏感信息”“不训练”等均是厂商官方口径；本调研不是密码学、安全或隐私审计，未将其标为独立验证结论。 | 官方口径 |
