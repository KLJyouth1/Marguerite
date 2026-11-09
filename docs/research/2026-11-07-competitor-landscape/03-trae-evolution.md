# Trae 官方版本演进研究

**统一访问日期：2026-11-07。**  
以下日期由官方英文日期标题规范化为 `YYYY-MM-DD`；版本号、区间和 `& / and / ~ / ～` 尽量保留官方写法。英文引文均为官方原文短摘录，未把中文译文冒充原文。

## 一、日志索引、覆盖范围与缺口

| 官方通道 | 实际读取范围 | 分页/归档情况 | 缺口与注意事项 |
|---|---|---|---|
| [TRAE IDE Changelog](https://docs.trae.ai/ide/changelog) | **182 条**，2025-01-20 `v1.0.0` 至 2026-10-15 `v3.6.1 ~ 3.6.4` | 单页完整归档，每条有锚点；未发现分页 | 国际 IDE 文档线止于 2026-10-15；编号存在跳号，不能据此断言对应版本从未发布 |
| [国际 SOLO / TraeWork Changelog](https://docs.trae.ai/solo/changelog) | **18 条**，2026-03-31 `v0.1.0` 至 2026-08-11 `v0.1.47 ~ 0.1.48` | 单页归档，每条有锚点 | 不含中国版 2026-08-21 条目；部分早期正文被 retroactively 改成 TRAE Work |
| [中国版 TraeWork 更新日志](https://docs.trae.cn/work_changelog) | **19 条**，2026-03-31 至 2026-08-21 `v0.1.49 ~ 0.1.52` | 单页归档 | 与国际版在计费、办公助理、活动等条目上存在地区差异 |
| [中国版主站更新日志](https://www.trae.cn/changelog) | 直接呈现最近 **10 条**，2026-10-21 `v3.4.6` 至 2026-11-03 `v3.4.15` | HTML 中未发现公开分页链接 | 2026-10-21 之前的中国主站 `v3.4.x` 历史不能由该页补齐；缺失字段为早期日期、版本、完整条目 |
| [国际主站 Changelog](https://www.trae.ai/changelog) | 动态读取到 2026-10-20 `v3.6.5` 等近期条目 | 动态页面 | 同一直接静态 HTML 却显示 **“No update record yet.”**，因此 `v3.6.5` 只列为动态官方结果，不与文档归档混写 |
| 官方博客、定价和迁移文档 | Agent 2.0、SOLO GA、新 SOLO、Cue-Pro、计费及 TraeWork 融合 | 一手补充通道 | 定价文档未标发布日期，无法仅凭现行页面确定每次计费切换的准确日期 |

**证据等级说明：**

- 下文时间线每行均为 **官方口径**，访问日期均为 **2026-11-07**，版本号本身即官方条目 URL。
- **多方交叉**在本文中指两个或以上官方通道相互印证，并不代表独立媒体验证。
- 未使用“单一爆料”作为事实依据；无法确认的地方明确写为“未披露”或“无法核实”。
- 未遇到登录、验证码或授权拦截，因此没有“需人工登录，未能核实”的页面。

---

## 二、主站近期补充：不与 IDE 文档版本线混排

### 2.1 国际主站动态条目

| 日期 | 版本与官方 URL | 分类 | 官方原文短摘录 | 证据 |
|---|---|---|---|---|
| 2026-10-20 | [v3.6.5](https://www.trae.ai/changelog) | IDE/Agent、企业 | “Added configurable chat send shortcut”；“Improved the desktop floating entry with TRAE Bot Pet mode” | 官方动态口径；静态页面交叉不一致，访问 2026-11-07 |

### 2.2 中国主站版本线

| 日期 | 版本与官方 URL | 分类 | 官方原文短摘录 |
|---|---|---|---|
| 2026-11-03 | [v3.4.15](https://www.trae.cn/changelog) | Agent、模型、插件 | “支持将排队消息作为并行子任务发送，无需中断当前任务【灰度中】”；“支持在模型选择器中通过独立开关切换 Auto 模式” |
| 2026-11-02 | [v3.4.14](https://www.trae.cn/changelog) | 免费层 | “与个人助手共享同一剩余免费次数状态。” |
| 2026-10-31 | [v3.4.13](https://www.trae.cn/changelog) | 免费层/积分 | “额度用尽后会提示后续使用将消耗积分。” |
| 2026-10-30 | [v3.4.12](https://www.trae.cn/changelog) | 悬浮助手、Skill | “支持在插件详情页中单独开关插件的各项 Skill 能力。” |
| 2026-10-28 | [v3.4.11](https://www.trae.cn/changelog) | 同步/通知 | “优化窗口重新获得焦点时的实时同步策略” |
| 2026-10-26 | [v3.4.10](https://www.trae.cn/changelog) | 模型、工作台 | “支持为自定义模型配置推理强度选项。”；“[Beta] 支持助手工作台面板” |
| 2026-10-26 | [v3.4.9](https://www.trae.cn/changelog) | 更新/工具入口 | “支持在更新提示中预览目标版本的更新日志” |
| 2026-10-23 | [v3.4.8](https://www.trae.cn/changelog) | 企业 Hook | “修复企业版 HTTP Hook 返回非标准格式响应时可能误判为失败” |
| 2026-10-22 | [v3.4.7](https://www.trae.cn/changelog) | MCP/动态 UI | “支持 MCP 插件在对话中展示交互式应用界面” |
| 2026-10-21 | [v3.4.6](https://www.trae.cn/changelog) | 浮窗/撤回 | “修复 macOS 上浮动对话窗口可能被意外拖入全屏分屏布局的问题。” |

> 中国主站的 `v3.4.x` 与国际文档的 `v3.6.x` 是不同发布线，不能按数字大小判断先后或功能高低。

---

## 三、国际 IDE 完整时间线：182 条

### 3.1 2026-01-06 至 2026-10-15：57 条

| 序 | 日期 | 版本与官方条目 URL | 分类 | 官方原文短摘录 |
|---:|---|---|---|---|
| 0 | 2026-10-15 | [v3.6.1 ~ 3.6.4](https://docs.trae.ai/ide/changelog#5aa9ba92) | 融合/迁移、上下文 | “Added one-click agent data migration from TraeWork to New TRAE” |
| 1 | 2026-10-08 | [v3.6.0](https://docs.trae.ai/ide/changelog#716fcf2b) | Agent 窗口、多项目 | “Launched the Agent window” |
| 2 | 2026-09-20 | [TraeCode v3.5.97 ~ 3.5.104](https://docs.trae.ai/ide/changelog#0bdb21a4) | 插件市场 | “Launched the Marketplace” |
| 3 | 2026-09-01 | [TraeCode v3.5.93 ~ 3.5.96](https://docs.trae.ai/ide/changelog#61b85047) | 任务搜索 | “Supported searching queries with key words.” |
| 4 | 2026-08-20 | [v3.5.84 ~ 3.5.92](https://docs.trae.ai/ide/changelog#7b6a20bb) | 移动端、Max 模式 | “Supported connecting TRAE to TRAE Mobile.” |
| 5 | 2026-07-30 | [v3.5.81 ~ 3.5.83](https://docs.trae.ai/ide/changelog#85a2c96b) | Hotfix | “Fixed known issues.” |
| 6 | 2026-07-23 | [v3.5.80](https://docs.trae.ai/ide/changelog#f5409e0e) | Hotfix | “Fixed known issues.” |
| 7 | 2026-07-21 | [v3.5.79](https://docs.trae.ai/ide/changelog#78030c82) | 安全 | “Improved security capability and fixed known security issues.” |
| 8 | 2026-07-17 | [v3.5.77 ~ 3.5.78](https://docs.trae.ai/ide/changelog#dee7879c) | Hotfix | “Fixed known issues.” |
| 9 | 2026-07-16 | [v3.5.76](https://docs.trae.ai/ide/changelog#7919c1aa) | Hotfix | “Fixed known issues.” |
| 10 | 2026-07-13 | [v3.5.75](https://docs.trae.ai/ide/changelog#eebfb08e) | Hotfix | “Fixed known issues.” |
| 11 | 2026-07-08 | [v3.5.74](https://docs.trae.ai/ide/changelog#bc520b6b) | 浏览器控制 | “Added a centralized browser configuration panel” |
| 12 | 2026-07-06 | [3.5.73](https://docs.trae.ai/ide/changelog#5c6f2fcd) | Hotfix | 英文原文版本号无 `v`；“Fixed known issues.” |
| 13 | 2026-07-02 | [v3.5.72](https://docs.trae.ai/ide/changelog#48584ccf) | Hotfix | “Fixed known issues.” |
| 14 | 2026-06-29 | [v3.5.71](https://docs.trae.ai/ide/changelog#80fc55d4) | Browser Use | “Added screenshot previews to Browser Use cards.” |
| 15 | 2026-06-23 | [v3.5.69 ~ 3.5.70](https://docs.trae.ai/ide/changelog#efc8995f) | Agent 合并 | “only the built-in ‘Chat’ and ‘Agent’ agents are retained.” |
| 16 | 2026-06-18 | [v3.5.68](https://docs.trae.ai/ide/changelog#663ee878) | Hotfix | “Fixed known issues.” |
| 17 | 2026-06-17 | [v3.5.67](https://docs.trae.ai/ide/changelog#95ecafc6) | 企业版、Subagents | “Launched TRAE Enterprise.” |
| 18 | 2026-06-10 | [v3.5.66](https://docs.trae.ai/ide/changelog#98f0a057) | Hooks、删除工具 | “Supported hooks.” |
| 19 | 2026-06-09 | [v3.5.64 ～ 3.5.65](https://docs.trae.ai/ide/changelog#abf986f0) | Hotfix | “Fixed known issues.” |
| 20 | 2026-06-04 | [v3.5.63](https://docs.trae.ai/ide/changelog#aa9f3050) | Subagent 修复 | “subagent cards could not be expanded or collapsed” |
| 21 | 2026-05-29 | [v3.5.61 ～ 3.5.62](https://docs.trae.ai/ide/changelog#e9ff19d2) | Hotfix | “Fixed known issues.” |
| 22 | 2026-05-21 | [v3.5.59 ～ 3.5.60](https://docs.trae.ai/ide/changelog#3a675bb5) | 终端 | “Improved the stability and compatibility of terminal command execution.” |
| 23 | 2026-05-15 | [v3.5.58](https://docs.trae.ai/ide/changelog#43d6981f) | 模型/视频理解 | “The Kimi K2.5 / K2.6 models supported video understanding.” |
| 24 | 2026-05-11 | [v3.5.57](https://docs.trae.ai/ide/changelog#9cf870ba) | Hotfix | “Fixed known issues.” |
| 25 | 2026-05-08 | [v3.5.56](https://docs.trae.ai/ide/changelog#03706d85) | 改名/合并 | “Merged the Builder and Builder with MCP agents into Agent” |
| 26 | 2026-04-30 | [v3.5.55](https://docs.trae.ai/ide/changelog#fbd5870e) | Hotfix | “Fixed known issues.” |
| 27 | 2026-04-28 | [v3.5.54](https://docs.trae.ai/ide/changelog#28a960bd) | 自定义命令 | “Supported addding slash commands.” |
| 28 | 2026-04-20 | [v3.5.53](https://docs.trae.ai/ide/changelog#ec603eb3) | 性能修复 | “Fixed issues with high CPU usage and UI lag” |
| 29 | 2026-04-15 | [v3.5.52](https://docs.trae.ai/ide/changelog#d341f2ea) | Hotfix | “Fixed known issues.” |
| 30 | 2026-04-14 | [v3.5.51](https://docs.trae.ai/ide/changelog#28840d5b) | 规则、MCP OAuth | “Optimized the rules feature” |
| 31 | 2026-04-14 | [v3.5.50](https://docs.trae.ai/ide/changelog#78bfa8f0) | Hotfix | “Fixed known issues.” |
| 32 | 2026-04-09 | [v3.5.47](https://docs.trae.ai/ide/changelog#61b2637a) | 终端交互 | “Added the ‘Auto-open terminal on command execution’ setting” |
| 33 | 2026-04-02 | [v3.5.44](https://docs.trae.ai/ide/changelog#1614dfa8) | Skills、规则 | “Supported loading skills from the .agents/skills directory.” |
| 34 | 2026-03-31 | [v3.5.43](https://docs.trae.ai/ide/changelog#7a55015e) | 启动修复 | “Fixed the issue that the IDE failed to start normally.” |
| 35 | 2026-03-28 | [v3.5.42](https://docs.trae.ai/ide/changelog#bedea5af) | 插件/企业修复 | “some plugins relying on Worker capabilities failed to start” |
| 36 | 2026-03-26 | [v3.5.41](https://docs.trae.ai/ide/changelog#17d67908) | 只读终端重构 | “Refactored agent's terminal execution to read-only” |
| 37 | 2026-03-24 | [v3.5.40](https://docs.trae.ai/ide/changelog#a49bf815) | 只读终端重构 | 同上；保留恢复旧执行机制的入口 |
| 38 | 2026-03-21 | [v3.5.39](https://docs.trae.ai/ide/changelog#495b88fd) | 资源诊断、终端 | “Added AI diagnostics for CPU and memory” |
| 39 | 2026-03-14 | [v3.5.38](https://docs.trae.ai/ide/changelog#4750b16f) | 沙箱修复 | “Fixed a sandbox-related issue for Windows terminal.” |
| 40 | 2026-03-11 | [v3.5.37](https://docs.trae.ai/ide/changelog#3eb68fe7) | SOLO/Markdown | “opening a Markdown file defaults to a live editable preview.” |
| 41 | 2026-03-09 | [v3.5.36](https://docs.trae.ai/ide/changelog#b6cca5a7) | Hotfix | “Fixed issues affecting the production environment.” |
| 42 | 2026-03-05 | [v3.5.35](https://docs.trae.ai/ide/changelog#42903eb0) | 编辑器/终端 | “the original terminal is no longer opened automatically.” |
| 43 | 2026-02-28 | [v3.5.34](https://docs.trae.ai/ide/changelog#72a08a0b) | Hotfix | “Fixed issues affecting the production environment.” |
| 44 | 2026-02-26 | [v3.5.33](https://docs.trae.ai/ide/changelog#e4b8ed89) | 输入上限 | “Increased the default character limit for the input box.” |
| 45 | 2026-02-14 | [v3.5.32](https://docs.trae.ai/ide/changelog#a63c7704) | Hotfix | “Fixed issues affecting the production environment.” |
| 46 | 2026-02-12 | [v3.5.31](https://docs.trae.ai/ide/changelog#c71b59a0) | Spec/Plan | “Removed the Plan mode toggle”；“added /plan and /spec” |
| 47 | 2026-02-09 | [v3.5.30](https://docs.trae.ai/ide/changelog#82997ddc) | Hotfix | “Fixed issues affecting the production environment.” |
| 48 | 2026-02-04 | [v3.5.29](https://docs.trae.ai/ide/changelog#057c8552) | Hotfix | “Fixed issues affecting the production environment.” |
| 49 | 2026-02-02 | [v3.5.27 & 3.5.28](https://docs.trae.ai/ide/changelog#1757aa56) | CUE 修复 | “Fixed an autocompletion performance issue for CUE.” |
| 50 | 2026-01-30 | [v3.5.26](https://docs.trae.ai/ide/changelog#a10a1b53) | 终端/对话回退 | “copy, delete, and revert the current message during task execution.” |
| 51 | 2026-01-23 | [v3.5.24 & v3.5.25](https://docs.trae.ai/ide/changelog#2d665bcf) | Skills、MCP、工具下线 | “Removed the Fast Apply tool of the Document Agent” |
| 52 | 2026-01-19 | [v3.5.23](https://docs.trae.ai/ide/changelog#fb7bc9d4) | 索引修复 | “Fixed code indexing failure.” |
| 53 | 2026-01-13 | [v3.5.21](https://docs.trae.ai/ide/changelog#e15750d3) | Skills、记忆 | “Supported creating skills and using them in SOLO mode” |
| 54 | 2026-01-13 | [v3.5.20](https://docs.trae.ai/ide/changelog#aba3ebbd) | Hotfix | “Fixed issues affecting the production environment.” |
| 55 | 2026-01-13 | [v3.5.19](https://docs.trae.ai/ide/changelog#4a6b5768) | Hotfix | “Fixed issues affecting the production environment.” |
| 56 | 2026-01-06 | [v3.5.18](https://docs.trae.ai/ide/changelog#4c2af157) | 规则、上下文 | “Supported creating and using multiple rules” |

### 3.2 2025-09-29 至 2025-12-31：46 条

| 序 | 日期 | 版本与官方条目 URL | 分类 | 官方原文短摘录 |
|---:|---|---|---|---|
| 57 | 2025-12-31 | [v3.5.16 & 3.5.17](https://docs.trae.ai/ide/changelog#e6d8b555) | 优化 | “Optimized user experience in some scenarios.” |
| 58 | 2025-12-29 | [v3.5.14 & 3.5.15](https://docs.trae.ai/ide/changelog#70743154) | Hotfix | “Fixed issues affecting the production environment.” |
| 59 | 2025-12-26 | [v3.5.13](https://docs.trae.ai/ide/changelog#4619e07d) | 优化 | “Optimized user experience in some scenarios.” |
| 60 | 2025-12-26 | [v3.5.12](https://docs.trae.ai/ide/changelog#95730f30) | Hotfix | “Fixed issues affecting the production environment.” |
| 61 | 2025-12-25 | [v3.5.11](https://docs.trae.ai/ide/changelog#fa18dad3) | 上下文修复 | “files could not be selected as context” |
| 62 | 2025-12-24 | [v3.5.10](https://docs.trae.ai/ide/changelog#e5bfbde8) | SOLO/模型网关 | “Added Vercel AI Gateway as an AI service provider for SOLO mode.” |
| 63 | 2025-12-22 | [v3.5.9](https://docs.trae.ai/ide/changelog#443116e8) | SSH/WSL 修复 | “the AI chat panel failed to open when using remote SSH or WSL” |
| 64 | 2025-12-20 | [v3.5.6 ~ 3.5.8](https://docs.trae.ai/ide/changelog#8c69a0a1) | SSH/WSL 修复 | 同上 |
| 65 | 2025-12-18 | [v3.5.5](https://docs.trae.ai/ide/changelog#5d706c64) | 稳定性 | “TRAE abnormally exited on certain devices.” |
| 66 | 2025-12-18 | [v3.5.4](https://docs.trae.ai/ide/changelog#5e9c11c0) | 插件/WSL | “Fixed the slow connection of WSL.” |
| 67 | 2025-12-17 | [v3.5.2 and 3.5.3](https://docs.trae.ai/ide/changelog#5c4588f2) | Hotfix | “Fixed issues affecting the production environment.” |
| 68 | 2025-12-17 | [v3.5.1](https://docs.trae.ai/ide/changelog#5740741b) | 插件/终端修复 | “the terminal was not displayed in the chat panel.” |
| 69 | 2025-12-17 | [v3.5.0](https://docs.trae.ai/ide/changelog#09d8447a) | 沙箱/命令安全 | “You can configure one of the following three command execution modes” |
| 70 | 2025-12-12 | [v3.4.3](https://docs.trae.ai/ide/changelog#a977ee7b) | Hotfix | “Fixed issues affecting the production environment.” |
| 71 | 2025-12-11 | [v3.4.2](https://docs.trae.ai/ide/changelog#ecc5cc4d) | Hotfix | 同上 |
| 72 | 2025-12-10 | [v3.4.1](https://docs.trae.ai/ide/changelog#9c7d25a4) | Hotfix | 同上 |
| 73 | 2025-12-10 | [v3.4.0](https://docs.trae.ai/ide/changelog#575ed495) | 对话/Code Review | “Optimized the user experience of the Code Review feature.” |
| 74 | 2025-12-04 | [v3.3.2](https://docs.trae.ai/ide/changelog#c426d0e0) | Hotfix | “Fixed issues affecting the production environment.” |
| 75 | 2025-12-03 | [v3.3.1](https://docs.trae.ai/ide/changelog#f807505c) | Hotfix | 同上 |
| 76 | 2025-12-03 | [v3.3.0](https://docs.trae.ai/ide/changelog#861a7a83) | 改名/代码审查 | “Changed the ‘Automatically Accept Changes’ feature to ‘Code Review’” |
| 77 | 2025-11-26 | [v3.2.2](https://docs.trae.ai/ide/changelog#4f671840) | 模型 | “Added Gemini-3-Pro-Preview (Beta)” |
| 78 | 2025-11-25 | [v3.2.1](https://docs.trae.ai/ide/changelog#9b95ebad) | Hotfix | “Fixed issues affecting the production environment.” |
| 79 | 2025-11-25 | [v3.2.0](https://docs.trae.ai/ide/changelog#24998c63) | 资源管理 | “Displayed ‘Disk’ information in Resource Explorer.” |
| 80 | 2025-11-19 | [v3.0.3](https://docs.trae.ai/ide/changelog#061ada8d) | Hotfix | “Fixed issues affecting the production environment.” |
| 81 | 2025-11-14 | [v3.0.2](https://docs.trae.ai/ide/changelog#493be435) | 文件写入修复 | “Fixed the garbled text issue when writing files” |
| 82 | 2025-11-12 | [v3.0.1](https://docs.trae.ai/ide/changelog#444d09db) | Hotfix | “Fixed issues affecting the production environment.” |
| 83 | 2025-11-11 | [v3.0.0](https://docs.trae.ai/ide/changelog#674a0cf3) | SOLO GA、多智能体 | “SOLO Coder, specialized in handling complex programming projects.” |
| 84 | 2025-11-07 | [v2.11.1](https://docs.trae.ai/ide/changelog#146bca4a) | 输出修复 | “the AI got stuck during the output process.” |
| 85 | 2025-11-05 | [v2.11.0](https://docs.trae.ai/ide/changelog#a337df14) | xAI/命令模式 | “Added xAI as a model provider.” |
| 86 | 2025-11-04 | [v2.10.2](https://docs.trae.ai/ide/changelog#7cb5aa58) | Hotfix | “Fixed issues affecting the production environment.” |
| 87 | 2025-10-30 | [v2.10.1](https://docs.trae.ai/ide/changelog#d55432bf) | SOLO 优化 | “Optimized the SOLO mode for a better user experience.” |
| 88 | 2025-10-29 | [v2.10.0](https://docs.trae.ai/ide/changelog#9d5241ec) | SSH/插件商店 | “Replace the UI of extension store with the UI of the native VS Code extension marketplace.” |
| 89 | 2025-10-25 | [v2.9.4](https://docs.trae.ai/ide/changelog#a0adf4ab) | Hotfix | “Fixed issues affecting the production environment.” |
| 90 | 2025-10-24 | [v2.9.3](https://docs.trae.ai/ide/changelog#9bda1f27) | Hotfix | 同上 |
| 91 | 2025-10-23 | [v2.9.2](https://docs.trae.ai/ide/changelog#a5a1f51a) | 错误提示修复 | “incorrect error messages were prompted” |
| 92 | 2025-10-21 | [v2.9.1](https://docs.trae.ai/ide/changelog#7f3454c4) | Hotfix | “Fixed issues affecting the production environment.” |
| 93 | 2025-10-21 | [v2.9.0](https://docs.trae.ai/ide/changelog#393c9179) | CUE/自动接受 | “supported enabling Auto Accept Changes for Builder, Builder with MCP, or custom agents.” |
| 94 | 2025-10-18 | [v2.8.4](https://docs.trae.ai/ide/changelog#bb369a74) | SOLO 修复 | “the top bar might not be displayed in SOLO mode.” |
| 95 | 2025-10-17 | [v2.8.3](https://docs.trae.ai/ide/changelog#c6d1bbec) | Hotfix | “Fixed issues affecting the production environment.” |
| 96 | 2025-10-16 | [v2.8.2](https://docs.trae.ai/ide/changelog#96392010) | 插件/兼容性 | “plugin installation failures from the extension store” |
| 97 | 2025-10-14 | [v2.8.1](https://docs.trae.ai/ide/changelog#f8c31ff5) | Hotfix | “Fixed issues affecting the production environment.” |
| 98 | 2025-10-14 | [v2.8.0](https://docs.trae.ai/ide/changelog#3d40ea7c) | CUE | “Upgraded the UI of CUE (Context Understanding Engine)” |
| 99 | 2025-10-10 | [v2.7.4](https://docs.trae.ai/ide/changelog#312d7660) | 模型稳定性 | “Improved the stability of models in some scenarios.” |
| 100 | 2025-10-09 | [v2.7.3](https://docs.trae.ai/ide/changelog#9886e37a) | 登录修复 | “Fixed login failures in some scenarios.” |
| 101 | 2025-09-30 | [v2.7.2](https://docs.trae.ai/ide/changelog#75f558e0) | 优化 | “Optimized some features.” |
| 102 | 2025-09-29 | [v2.7.1](https://docs.trae.ai/ide/changelog#f97598ab) | 优化 | 同上 |

### 3.3 2025-06-24 至 2025-09-28：41 条

| 序 | 日期 | 版本与官方条目 URL | 分类 | 官方原文短摘录 |
|---:|---|---|---|---|
| 103 | 2025-09-28 | [v2.7.0](https://docs.trae.ai/ide/changelog#6ff75bf2) | 模型/上下文窗口 | “Kimi-K2-0905 and GPT-5”；“200k and 272k tokens respectively.” |
| 104 | 2025-09-26 | [v2.6.2](https://docs.trae.ai/ide/changelog#db4e81bb) | Hotfix | “Fixed issues affecting the production environment.” |
| 105 | 2025-09-25 | [v2.6.1](https://docs.trae.ai/ide/changelog#f69a7b14) | 优化 | “Optimized some features.” |
| 106 | 2025-09-23 | [v2.6.0](https://docs.trae.ai/ide/changelog#643daa59) | 任务通知 | “Supported setting custom sound effects for task status notifications.” |
| 107 | 2025-09-19 | [v2.5.1](https://docs.trae.ai/ide/changelog#13376afc) | 优化 | “Optimized some features.” |
| 108 | 2025-09-17 | [v2.5.0](https://docs.trae.ai/ide/changelog#6591106b) | 自动运行/上下文 | “Optimized the ‘Auto-Run’ feature” |
| 109 | 2025-09-15 | [v2.4.4 and 2.4.5](https://docs.trae.ai/ide/changelog#93ffeedc) | Hotfix | “Fixed issues affecting the production environment.” |
| 110 | 2025-09-12 | [v2.4.3](https://docs.trae.ai/ide/changelog#1a93ca38) | CUE | “Optimized the user experience of cue.” |
| 111 | 2025-09-10 | [v2.4.2](https://docs.trae.ai/ide/changelog#97bdae9f) | Hotfix | “Fixed issues affecting the production environment.” |
| 112 | 2025-09-09 | [v2.4.1](https://docs.trae.ai/ide/changelog#3daca520) | Hotfix | 同上 |
| 113 | 2025-09-09 | [v2.4.0](https://docs.trae.ai/ide/changelog#5ad0104c) | MCP/SOLO | “Supported enabling or disabling tools in MCP servers when creating agents.” |
| 114 | 2025-09-02 | [v2.3.0](https://docs.trae.ai/ide/changelog#689c02b0) | Max 模式 | “a larger context window and extended automated tool calls.” |
| 115 | 2025-09-01 | [v2.2.3](https://docs.trae.ai/ide/changelog#9e24fafe) | 优化 | “Optimized some features.” |
| 116 | 2025-08-28 | [v2.2.2](https://docs.trae.ai/ide/changelog#0e316585) | AI 面板修复 | “the AI panel could not be opened” |
| 117 | 2025-08-27 | [v2.2.1](https://docs.trae.ai/ide/changelog#7d26f28f) | Hotfix | “Fixed issues affecting the production environment.” |
| 118 | 2025-08-27 | [v2.2.0](https://docs.trae.ai/ide/changelog#9e92029a) | 任务/Chat Agent | “Chat can now function as an agent” |
| 119 | 2025-08-23 | [v2.1.2](https://docs.trae.ai/ide/changelog#0a9be45a) | Hotfix | “Fixed issues affecting the production environment.” |
| 120 | 2025-08-22 | [v2.1.1](https://docs.trae.ai/ide/changelog#91f7d33b) | 优化 | “Optimized some features.” |
| 121 | 2025-08-21 | [v2.1.0](https://docs.trae.ai/ide/changelog#dc6f1209) | 隐私/任务列表 | “Added the Privacy mode” |
| 122 | 2025-08-15 | [v2.0.13](https://docs.trae.ai/ide/changelog#06a2be30) | Apply/资源管理 | “Faster application speed, more prominent diff display” |
| 123 | 2025-08-13 | [v2.0.12](https://docs.trae.ai/ide/changelog#85f31829) | 输入优化/SOLO | “Added smart optimization for the input content” |
| 124 | 2025-08-11 | [v2.0.11](https://docs.trae.ai/ide/changelog#af119137) | 优化 | “Optimized some features.” |
| 125 | 2025-08-08 | [v2.0.10](https://docs.trae.ai/ide/changelog#7eaec6cf) | CUE | “Added the Smart Import feature.” |
| 126 | 2025-08-05 | [v2.0.9](https://docs.trae.ai/ide/changelog#4195ef41) | 优化 | “Optimized some features.” |
| 127 | 2025-08-04 | [v2.0.8](https://docs.trae.ai/ide/changelog#a2a29ff4) | 优化 | 同上 |
| 128 | 2025-08-01 | [v2.0.7](https://docs.trae.ai/ide/changelog#47956014) | 性能/终端上下文 | “Optimized AI's reuse of the resources from terminal during long chats.” |
| 129 | 2025-07-30 | [v2.0.5](https://docs.trae.ai/ide/changelog#58d58916) | 性能 | “Optimized performance issues under certain boundary conditions.” |
| 130 | 2025-07-25 | [v2.0.4](https://docs.trae.ai/ide/changelog#18389ee9) | CUE/插件版本 | “Supported temporarily disabling Tab-Cue” |
| 131 | 2025-07-21 | [v2.0.2](https://docs.trae.ai/ide/changelog#682ad3e8) | 交互 | “Improved the interactive experience.” |
| 132 | 2025-07-19 | [v2.0.1](https://docs.trae.ai/ide/changelog#50f1a21b) | UI 修复 | “Fixed UI compatibility issues for certain themes.” |
| 133 | 2025-07-18 | [v2.0.0](https://docs.trae.ai/ide/changelog#180e008a) | SOLO 首发 | “Launched the all-new SOLO Mode” |
| 134 | 2025-07-15 | [v1.4.18](https://docs.trae.ai/ide/changelog#cb077867) | Markdown/优化 | “nested code blocks are rendered in Markdown” |
| 135 | 2025-07-09 | [v1.4.17](https://docs.trae.ai/ide/changelog#e50017ec) | 预览权限/终端 | “Supported managing permissions for the services used by the Preview tool” |
| 136 | 2025-07-08 | [v1.4.16](https://docs.trae.ai/ide/changelog#3dd23c10) | 插件修复 | “Fixed extension activation failure” |
| 137 | 2025-07-07 | [v1.4.15](https://docs.trae.ai/ide/changelog#04407ac6) | 优化 | “Optimized some features.” |
| 138 | 2025-07-04 | [v1.4.14](https://docs.trae.ai/ide/changelog#dd7df4c6) | MCP/Agent UI | “Fixed the compatibility issues of MCP servers” |
| 139 | 2025-07-02 | [v1.4.13](https://docs.trae.ai/ide/changelog#22db2b16) | 优化 | “Optimized some features.” |
| 140 | 2025-07-01 | [v1.4.12](https://docs.trae.ai/ide/changelog#ec36b6c1) | CPU/UI 修复 | “Intel chips cause high CPU usage by AI processes” |
| 141 | 2025-06-30 | [v1.4.11](https://docs.trae.ai/ide/changelog#6b4949f3) | 终端兼容性 | “Fixed the compatibility issues of the AI terminal with Windows PowerShell.” |
| 142 | 2025-06-27 | [v1.4.10](https://docs.trae.ai/ide/changelog#a045f593) | OpenAI/资源管理 | “Added OpenAI as a model provider.” |
| 143 | 2025-06-24 | [v1.4.8](https://docs.trae.ai/ide/changelog#807dd473) | 插件/VS Code | “Upgraded the VS Code kernel to 1.100.3.” |

### 3.4 2025-01-20 至 2025-06-17：38 条

| 序 | 日期 | 版本与官方条目 URL | 分类 | 官方原文短摘录 |
|---:|---|---|---|---|
| 144 | 2025-06-17 | [v1.4.4](https://docs.trae.ai/ide/changelog#505a73c4) | WSL 修复 | “Trae AI cannot be used during WSL-based remote development.” |
| 145 | 2025-06-13 | [v1.4.3](https://docs.trae.ai/ide/changelog#fc6d55c5) | Gemini | “Added Gemini as a provider of custom models.” |
| 146 | 2025-06-11 | [v1.4.2](https://docs.trae.ai/ide/changelog#f67d4af9) | CUE/插件下线 | “Removed the built-in Vue-Official extension.” |
| 147 | 2025-06-05 | [v1.4.1](https://docs.trae.ai/ide/changelog#c472b9fb) | MCP | “Supported Streamable HTTP transport.” |
| 148 | 2025-05-27 | [v1.4.0](https://docs.trae.ai/ide/changelog#7def708b) | 计费/Agent 2.0 | “Introduced subscription plans and extra packages.” |
| 149 | 2025-05-21 | [v1.3.10](https://docs.trae.ai/ide/changelog#257f7d01) | SSH/VSIX | “Supported installing extensions by importing local VSIX packages.” |
| 150 | 2025-05-16 | [v1.3.9](https://docs.trae.ai/ide/changelog#62bd95b3) | 优化 | “Optimized some features.” |
| 151 | 2025-05-13 | [v1.3.8](https://docs.trae.ai/ide/changelog#84ee463d) | 优化 | 同上 |
| 152 | 2025-05-09 | [v1.3.7](https://docs.trae.ai/ide/changelog#69e36031) | 优化 | 同上 |
| 153 | 2025-04-28 | [v1.3.5](https://docs.trae.ai/ide/changelog#cbeba924) | 插件/Agent UI | “Improved the stability of the Extension Store.” |
| 154 | 2025-04-27 | [v1.3.4](https://docs.trae.ai/ide/changelog#3c8e6c16) | 稳定性 | “Improved stability.” |
| 155 | 2025-04-25 | [v1.3.3](https://docs.trae.ai/ide/changelog#1fb14321) | Agent/插件源 | “Supported customizing avatars for agents.” |
| 156 | 2025-04-23 | [v1.3.2](https://docs.trae.ai/ide/changelog#b76a05a7) | 稳定性 | “Improved stability.” |
| 157 | 2025-04-22 | [v1.3.1](https://docs.trae.ai/ide/changelog#a00dade5) | 面板合并/MCP | “Merged the Chat and Builder panels.” |
| 158 | 2025-04-16 | [v1.2.11](https://docs.trae.ai/ide/changelog#4f4c733a) | C 语言 | “Improved the programming experience for C language.” |
| 159 | 2025-04-15 | [v1.2.10](https://docs.trae.ai/ide/changelog#eed1246a) | 网络/反馈 | “Improved the stability of network connection.” |
| 160 | 2025-04-11 | [v1.2.9](https://docs.trae.ai/ide/changelog#7126b535) | 问题反馈 | “Added an issue reporting window.” |
| 161 | 2025-04-03 | [v1.2.7](https://docs.trae.ai/ide/changelog#a897c608) | 插件/SSH | “Fixed compatibility issues for some extensions.” |
| 162 | 2025-04-02 | [v1.2.6](https://docs.trae.ai/ide/changelog#bb88ebea) | AI/UI 修复 | “Trae AI always shows ‘Thinking’” |
| 163 | 2025-04-01 | [v1.2.5](https://docs.trae.ai/ide/changelog#dc8806c4) | VS Code/SSH | “Upgraded the VS Code kernel to 1.98.2.” |
| 164 | 2025-03-28 | [v1.2.4](https://docs.trae.ai/ide/changelog#3bd71299) | UI 修复 | “Fixed some styling issues.” |
| 165 | 2025-03-27 | [v1.2.3](https://docs.trae.ai/ide/changelog#58e6ef6b) | 通知修复 | “Fixed some issues related to the notification functionality.” |
| 166 | 2025-03-26 | [v1.2.2](https://docs.trae.ai/ide/changelog#69913d86) | OpenRouter/WSL | “Supported adding the AI models provided by OpenRouter as custom models.” |
| 167 | 2025-03-19 | [v1.2.1](https://docs.trae.ai/ide/changelog#f0d6f76b) | 合并/Commit | “prevent code from being truncated due to excessive length” |
| 168 | 2025-03-17 | [v1.2.0](https://docs.trae.ai/ide/changelog#7e365be2) | 日语/主题 | “Added Japanese as a user interface language.” |
| 169 | 2025-03-13 | [v1.1.2](https://docs.trae.ai/ide/changelog#64039bff) | 主题 | “Optimized the code colors for the light theme.” |
| 170 | 2025-03-12 | [v1.1.1](https://docs.trae.ai/ide/changelog#730ab74c) | Builder/Snapshot | “Optimized the reasoning performance of the Builder mode.” |
| 171 | 2025-03-11 | [v1.1.0](https://docs.trae.ai/ide/changelog#8c08919f) | 自定义模型/SSH | “Supported adding custom models by using your own API keys.” |
| 172 | 2025-03-06 | [v1.0.11](https://docs.trae.ai/ide/changelog#888dccb9) | UI/补全 | “Optimized the interaction design of the activity bar.” |
| 173 | 2025-03-04 | [v1.0.10](https://docs.trae.ai/ide/changelog#d4188e17) | Chat/Builder 修复 | “Optimized the error prompts in Chat / Builder.” |
| 174 | 2025-03-03 | [v1.0.9](https://docs.trae.ai/ide/changelog#8b050cb4) | DeepSeek/VS Code | “Integrated DeepSeek R1 as a built-in model.” |
| 175 | 2025-02-27 | [v1.0.8](https://docs.trae.ai/ide/changelog#3a4e4ea9) | Claude | “Supported Claude 3.7 Sonnet” |
| 176 | 2025-02-26 | [v1.0.7](https://docs.trae.ai/ide/changelog#3e9b2a74) | 延迟 | “reduced latency for users.” |
| 177 | 2025-02-25 | [v1.0.6](https://docs.trae.ai/ide/changelog#384adc8c) | Accept/回退修复 | “abnormal deletions during rollback” |
| 178 | 2025-02-22 | [v1.0.5](https://docs.trae.ai/ide/changelog#355cd381) | 搜索/错误提示 | “Enhanced the search functionality” |
| 179 | 2025-02-17 | [v1.0.2](https://docs.trae.ai/ide/changelog#d89e0978) | Windows/Builder | “Supported the 64-bit version of Windows.” |
| 180 | 2025-01-23 | [v1.0.1](https://docs.trae.ai/ide/changelog#43b4b0e6) | UI 优化 | “Enhanced user interface interactions” |
| 181 | 2025-01-20 | [v1.0.0](https://docs.trae.ai/ide/changelog#d9c552ae) | Builder/免费 Beta | “Provides the Builder mode”；“During the beta test period, Trae is available to all users, and you can use it for free.” |

---

## 四、独立 SOLO → TraeWork 时间线：19 个日期条目

下表以国际条目锚点为主；中国版新增或不同内容单独标注。所有事实均为官方口径、访问日期 2026-11-07。

| 日期 | 版本与官方条目 URL | 分类 | 关键原文及地区差异 |
|---|---|---|---|
| 2026-08-21 | [TraeWork v0.1.49 ~ 0.1.52（中国版）](https://docs.trae.cn/work_changelog) | Computer Use/Design | “支持 ‘电脑控制’ 功能”；“支持编辑 Design 模式中生成的图片。”国际 SOLO 归档未收录此条 |
| 2026-08-11 | [v0.1.47 ~ 0.1.48](https://docs.trae.ai/solo/changelog#7a9b756b) | 产物管理 | “Launched the ‘My Crafts’ feature.”；中国版称“我的文件” |
| 2026-08-07 | [Work v0.1.44 ~ 0.1.46；App v0.0.16](https://docs.trae.ai/solo/changelog#e0c8d8d6) | 插件/输入/视频 | “Phased rollout of automatic plugin recommendation.”；中国版另增对话分享和办公助理 |
| 2026-07-31 | [v0.1.40 ~ 0.1.43](https://docs.trae.ai/solo/changelog#93a3e9ef) | 修复/中国版计费 | 国际版仅 “Fixed known issues.”；[中国版](https://docs.trae.cn/work_changelog)明确“上线以积分为核心的计费模式”和模板库 |
| 2026-07-27 | [App v0.0.15](https://docs.trae.ai/solo/changelog#4a2e8ffc) | 移动插件 | “Supported adding plugins to use when creating tasks.” |
| 2026-07-21 | [Work v0.1.35 ~ 0.1.39；App v0.0.14](https://docs.trae.ai/solo/changelog#f3242444) | 插件市场/视频 | “Launched the plugin marketplace.”；“Supported video generation.” |
| 2026-07-14 | [Work v0.1.24 ~ 0.1.34；App v0.0.12 ~ 0.0.13](https://docs.trae.ai/solo/changelog#6535d9d2) | 图片/任务管理 | “Supported sharing HTML artifacts”；“search your task history” |
| 2026-07-07 | [App v0.0.10 ~ 0.0.11](https://docs.trae.ai/solo/changelog#fabe042c) | 语音/移动上下文 | “Supported minimizing voice discussions”；“taking photos or uploading images and files” |
| 2026-06-24 | [Work v0.1.21 ~ 0.1.23；App v0.0.9](https://docs.trae.ai/solo/changelog#7ea399fc) | Design/记忆 | “Released Design mode.”；“Supported memories.” |
| 2026-06-18 | [v0.1.19 ~ 0.1.20](https://docs.trae.ai/solo/changelog#3a40760c) | Agent 删除工具 | “Gradually rolling out automatic execution of the agent's delete tool.” |
| 2026-06-09 | [v0.1.18](https://docs.trae.ai/solo/changelog#2825d084) | 改名/企业 | “Renamed TRAE SOLO to TRAE Work.” |
| 2026-06-08 | [SOLO v0.1.16 ~ 0.1.17](https://docs.trae.ai/solo/changelog#d5878a76) | Hotfix | “Fixed known issues.” |
| 2026-06-01 | [SOLO v0.1.13 ~ 0.1.15](https://docs.trae.ai/solo/changelog#8767e9cd) | 浏览器元素上下文 | “Supported selecting elements in the built-in browser and adding them to a chat/comment” |
| 2026-05-25 | [SOLO v0.1.10 ~ 0.1.12](https://docs.trae.ai/solo/changelog#1a4a5b5a) | Hotfix | “Fixed known issues.” |
| 2026-05-05 | [SOLO v0.1.8 ~ 0.1.9](https://docs.trae.ai/solo/changelog#56da4646) | 移动端/Worktree/语音 | “Supported worktrees”；“Supported the Voice Discussion feature.” |
| 2026-04-30 | [SOLO v0.1.6 ~ 0.1.7](https://docs.trae.ai/solo/changelog#9fafe793) | Hotfix | “Fixed known issues.” |
| 2026-04-16 | [SOLO v0.1.5](https://docs.trae.ai/solo/changelog#6083aced) | Hotfix | 同上 |
| 2026-04-14 | [SOLO v0.1.1 ~ 0.1.4](https://docs.trae.ai/solo/changelog#ae6b30aa) | Hotfix/活动 | 国际版仅修复；中国版另有“上线优速通抽奖活动” |
| 2026-03-31 | [SOLO v0.1.0](https://docs.trae.ai/solo/changelog#896e0cb6) | 独立 Agent/双端双模式 | “Cross-Platform Workflow”；“Dual Modes”；国际正文已回写为 TRAE Work，中国版仍保留 TRAE SOLO 首发口径 |

---

## 五、演进主线

### 5.1 从 Builder 自动执行，到可编排的多 Agent 工作台

1. **2025-01：`v1.0.0`** 以 Builder 的自动分析、规划、执行和实时预览为起点。
2. **2025-04：`v1.3.1`** 合并 Chat/Builder 面板，引入自定义 Agent、工具集、自动运行、MCP 和规则。
3. **2025-05：`v1.4.0`** 取消固定 Proposal，扩展自主工具调用；[同日周期官方博客](https://www.trae.ai/blog/product_thought_0526)称其为 Agent 2.0，强调自动压缩上下文和主动选择工具。
4. **2025-07 至 11 月：SOLO** 把编辑器、浏览器、终端、文档等工具纳入可视化工作区；GA 增加 SOLO Coder、SOLO Builder、Plan、子 Agent 和并行任务。
5. **2026 年：**Skills、Rules、Memories、Hooks、Subagents、项目级 MCP 等机制逐步沉淀为可配置工程层。
6. **2026-10：`v3.6.0`** 形成跨项目、多 Agent、云端/定时任务和统一产物的 Agent 窗口，并与 IDE 双向切换。

**主线判断：**竞争焦点已从“聊天生成代码”转为“任务分解、工具执行、上下文治理、并行调度、结果审查和产物沉淀”。  
证据：官方日志与官方博客交叉，访问 2026-11-07，**多方交叉**。

### 5.2 上下文机制不是单纯扩大窗口，而是“检索—压缩—规则—记忆—共享”

- `v1.3.1`：`#Web`、`#Doc`、个人/项目规则。
- 2025-05 Agent 2.0：官方原文为 **“We automatically uses auto-compact when the context exceeds a certain capacity.”**
- `v2.3.0`：Max 模式提供更长的上下文和更多自动工具调用。
- `v2.7.0`：Kimi-K2-0905、GPT-5 最大上下文分别写为 **200k、272k tokens**。
- 2025-11 SOLO GA：官方明确说 **“Precision over size”**，反对简单堆砌大窗口，强调选择性保留和压缩。
- 2026 年：Rules 嵌套、Skills、Memories、历史对话与统一 `@` 引用成为持续上下文层。

**主线判断：**Trae 同时走过“扩大窗口”和“上下文精简”两条路，最终更偏向可观察、可压缩、可复用的上下文工程，而非仅追求 token 数字。  
证据等级：**多方交叉**；访问 2026-11-07。

### 5.3 产品形态：IDE 内 SOLO → 独立 SOLO/Work → 新 TRAE 双模式融合

- **2025-07-18**：SOLO 是 IDE 的新模式。
- **2025-11-04**：官方博客宣布 SOLO out of beta；**2025-11-11 `v3.0.0`** 是对应全面开放版本，两个日期分别是公告和版本发布，不应混为一天。
- **2026-03-31**：[“New SOLO”](https://www.trae.ai/blog/new_solo_beta_0331)被明确称为 **“a new standalone product”**，面向 Code 与 MTC（More Than Coding），Desktop/Web 双端。
- **2026-06-09**：独立 SOLO 改名为 TRAE Work。
- **2026-10**：官方[融合迁移文档](https://docs.trae.cn/work_traework-to-traecode-data-migration)明确宣布 **“TraeWork 与 TraeCode 将融合升级为全新的 TRAE”**，保留 Agent 与 IDE 两种模式，并支持聊天记录、账号、积分和本地数据迁移。

**主线判断：**官方先验证“编程之外”的独立通用 Agent，再把办公/内容生成与专业编码重新合并为一个入口。  
证据等级：**多方交叉**；访问 2026-11-07。

### 5.4 自动化与控制权同步增强

路径不是单向“越来越自动”：

- 自动运行和黑名单：`v1.3.1`、`v2.5.0`。
- 四种命令执行模式和高风险检测：`v2.11.0`。
- 沙箱默认、手动和自动三种模式：`v3.5.0`。
- 只读终端、后台命令管理：`v3.5.39` 至 `v3.5.41`。
- Hooks、删除文件进入系统回收站：`v3.5.66`。
- 自动接受文件变更升级为三种 Code Review：`v3.3.0`。

**主线判断：**核心不是放任 Agent，而是将自动化置于权限、沙箱、可恢复、可审计和人工纠偏机制内。  
证据等级：**官方口径，部分多方交叉**。

---

## 六、回退、转向、下线与改名信号

| 日期/版本 | 原文事实与 URL | 为什么构成信号 | 置信度与边界 |
|---|---|---|---|
| 2025-04-22 `v1.3.1` | [“Merged the Chat and Builder panels.”](https://docs.trae.ai/ide/changelog#a00dade5) | 从两个并列面板转向统一 Agent 入口 | **中**：可判定交互整合；官方未披露原面板方案失败 |
| 2025-05-27 `v1.4.0` | [“The fixed, pre-defined proposal in the Builder agent has been removed.”](https://docs.trae.ai/ide/changelog#7def708b)；[博客称 “No More Proposal Bottlenecks”](https://www.trae.ai/blog/product_thought_0526) | 这是最有直接证据的路线修正：固定审批被官方明确视为等待和人工干预瓶颈 | **高**：可判断固定 Proposal 路被放弃；不能外推为整个 Builder 失败 |
| 2025-06-11 `v1.4.2` | [“Removed the built-in Vue-Official extension.”](https://docs.trae.ai/ide/changelog#f67d4af9) | 从内置分发转为用户自行从商店安装 | **低**：官方原因未披露 |
| 2025-10-29 `v2.10.0` | [扩展商店 UI 换成原生 VS Code marketplace UI](https://docs.trae.ai/ide/changelog#9d5241ec) | 形态上向既有 VS Code 使用习惯靠拢 | **低**：可称替换，不可称原商店失败 |
| 2025-12-03 `v3.3.0` | [“Automatically Accept Changes” 改为 “Code Review”](https://docs.trae.ai/ide/changelog#861a7a83)，提供三种审查方式 | 从二元自动接受转为更细的审查控制；SOLO GA 同时强调速度与可见控制 | **中**：控制粒度增强有证据；旧功能失败原因未披露 |
| 2026-01-23 `v3.5.24 & v3.5.25` | [移除 SOLO Builder Document Agent 的 Fast Apply](https://docs.trae.ai/ide/changelog#2d665bcf) | 明确工具下线 | **低**：没有替代关系或下线原因，官方未披露 |
| 2026-02-12 `v3.5.31` | [移除 Plan 开关，改为 `/plan` 和 `/spec`](https://docs.trae.ai/ide/changelog#c71b59a0) | 不是取消 Plan，而是从 UI 开关迁到命令式模式切换 | **高**（交互迁移）；原开关为何不足未披露 |
| 2026-03-05 至 04-09 | [`v3.5.35` 不再自动打开原始终端](https://docs.trae.ai/ide/changelog#42903eb0)；[`v3.5.47` 又提供自动打开设置](https://docs.trae.ai/ide/changelog#61b2637a) | 默认自动行为改为用户可选，属于可验证的交互回摆 | **中**：说明默认策略被重估；不能断言是用户投诉导致 |
| 2026-03-21 至 03-26 | [`v3.5.39`](https://docs.trae.ai/ide/changelog#495b88fd)、[`v3.5.40`](https://docs.trae.ai/ide/changelog#a49bf815)、[`v3.5.41`](https://docs.trae.ai/ide/changelog#17d67908)连续灰度只读终端，并保留恢复旧机制 | 底层重构采用灰度和回退通道，而非一次性切换 | **中**：是谨慎迁移信号；旧机制是否失败未披露 |
| 2026-05-08 `v3.5.56` | [Builder 与 Builder with MCP 合并为 Agent；SOLO Coder 改名 SOLO Agent](https://docs.trae.ai/ide/changelog#03706d85) | 减少平行 Agent 名称和能力分栏 | **中**：命名/入口简化明确，官方原因未披露 |
| 2026-06-09 Work `v0.1.18` | [“Renamed TRAE SOLO to TRAE Work.”](https://docs.trae.ai/solo/changelog#2825d084) | 独立产品从编程品牌转向通用工作品牌 | **高**（改名事实）；**中**（扩大任务范围的解释） |
| 2026-06-23 `v3.5.69 ~ 3.5.70` | [内置 Agent 只保留 Chat 和 Agent](https://docs.trae.ai/ide/changelog#efc8995f) | 是继 5 月合并后的进一步入口收敛 | **中**：可判断产品分类简化；不等于多 Agent 执行能力被撤销 |
| 2026-10 | [`v3.6.0` Agent+IDE](https://docs.trae.ai/ide/changelog#716fcf2b)；[TraeWork/TraeCode 融合及可选卸载](https://docs.trae.cn/work_traework-to-traecode-data-migration) | 独立 Work 与 IDE 重新融合。官方解释为真实任务不会天然分成“办公”和“写代码” | **高**：融合及官方理由均明确；“独立 SOLO 路线失败”则**未披露，不能下结论** |

### 明确不能误判为回退的一项

`v3.5.66` 的英文 IDE 文档写作：

> “Gradually rolling out the **deprecation of automatic execution** for the Agent Delete Tool.”

但[中文 IDE 文档](https://docs.trae.ai/ide/changelog?_lang=zh)写“逐步灰度 Agent 删除工具的自动执行”，[国际 TraeWork 2026-06-18 条目](https://docs.trae.ai/solo/changelog#3a40760c)也写：

> “Gradually rolling out **automatic execution** of the agent's delete tool.”

因此这里存在**官方英文 IDE 文案与其他两个官方通道不一致**。较稳妥的事实是“删除工具自动执行灰度、文件进回收站”；不能把英文 IDE 的 `deprecation` 单独当作功能下线证据。  
证据等级：**官方来源冲突，准确英文措辞无法核实**；访问 2026-11-07。

---

## 七、定价、计量与免费层变化

| 时间 | 官方事实 | 证据与判断 |
|---|---|---|
| 2025-01-20 | [`v1.0.0` Beta 期间向所有用户开放并完全免费](https://docs.trae.ai/ide/changelog#d9c552ae) | 官方口径；初始免费获客阶段 |
| 2025-05-27 | [`v1.4.0` 引入订阅套餐和限时容量包，可查看模型问答次数](https://docs.trae.ai/ide/changelog#7def708b) | 官方口径；从免费 Beta 进入按请求次数/队列权益计量 |
| 2025-05-26 | [Agent 2.0 新能力同时面向 free 和 Pro](https://www.trae.ai/blog/product_thought_0526)，Pro 提供更多 fast requests | 官方博客；与新订阅制度相互印证 |
| 2026-03-31 | [新 SOLO Beta 采用邀请码，邀请码用户免费，Ultra 免邀请码](https://www.trae.ai/blog/new_solo_beta_0331) | 官方口径；是“免费但有准入门槛”，不是无条件免费 |
| 2026-07-31，中国版 | [TraeWork 上线以积分为核心的计费模式](https://docs.trae.cn/work_changelog) | 官方口径；国际同日期条目未披露此变化，不应推广到全球 |
| 2026-10-31 至 11-03，中国版 | [`v3.4.13` 限免额度耗尽后消耗积分](https://www.trae.cn/changelog)；[TRAE 宝限免至 2026-11-08 23:59，额度有限](https://docs.trae.cn/ide_use-trae-bao-for-free-with-no-credits-required) | 官方口径；属于限时、限量免费，不是永久免费层扩张 |
| 截至访问日的中国版 | [Free 每月 500 积分、所有功能可免费使用、2 个云端任务并行](https://www.trae.cn/pricing)；[计费文档](https://docs.trae.cn/ide_plans-and-billing)另列注册、签到和邀请积分 | 当前快照，不能反推这些权益从何时开始 |
| 截至访问日的国际版 | [旧计费页](https://docs.trae.ai/ide/billing?_lang=zh)仍可见 Free/Pro、请求次数与容量包，但已标为 **Legacy**；[新计费页](https://docs.trae.ai/ide/new-plans-and-billing)改为 Free/Lite/Pro/Pro+/Ultra、Token × 模型刊例价、Dollar Usage 和 On-Demand Usage | 官方明确发生计量体系替换；**准确全量切换日期未披露** |

### 免费层的实质变化

- 旧国际 Free：代码补全 5000 次/月；超级模型快速 10 次、慢速 50 次；高级模型 1000 次/月。
- 新国际 Free：有限 Dollar Usage、**仅 Auto 模式**、代码补全有限、2 个云任务并行，且表格标明 **SOLO 模式不包含在 Free**。
- 新国际付费档：Lite/Pro/Pro+/Ultra 才提供手选模型；Pro 及以上定位更多 Agent 用量。
- 中国 Free 则写“所有功能均可免费使用”，与国际 Free 权益不同，不能跨区比较。

**有证据的推断：**国际版从“请求次数权益”转为“Token 成本与模型价格直接挂钩”，使计量更贴近实际模型成本；同时把手动模型选择权变为付费权益。  
**置信度：中。**机制变化是官方事实，成本对齐是直接机制推断；官方没有说旧请求制“走不通”，也未公布切换的完整商业原因。

另有一项明确退出安排：[中国计费文档](https://docs.trae.cn/ide_plans-and-billing)称原“优速通 Express”会切为“会员 Express”，**不再开放购买，并将在存量套餐到期后下架**。这是明确下线计划，证据等级为官方口径。

---

## 八、补充产品信号

- **Cue-Pro**：IDE `v3.5.13` 日志只写泛化优化，但[2025-12-29 官方博客](https://www.trae.ai/blog/product_update_1229)明确称 Cue-Pro 在 `v3.5.13` 全量发布，增加仓库级编辑序列图；官方 Beta 数据为代码接受率提高 19%、CPO 提高 20%。这些是**官方自报指标，非独立评测**。
- **SOLO GA 的控制权定位**：[2025-11-04 官方博客](https://www.trae.ai/blog/product_solo_1112)把行业矛盾写成“Autonomous coding agents…you can't see what they're doing”，因此强调实时审查、上下文可见、多 Agent 可见并行。这为后续 Code Review、沙箱和统一工作区提供了官方解释，而不是事后猜测。
- **从代码工具到全产品生命周期**：[2026-03-31 新 SOLO 博客](https://www.trae.ai/blog/new_solo_beta_0331)明确说“coding is only one part of the story”，这是独立通用 Work 形态最直接的战略依据。

---

## 九、知识库与索引路线的专项补充

- **Indexing & Docs 已明确停用**：[Codebase indexing](https://docs.trae.ai/ide/codebase-indexing?_lang=en) 与 [@ symbols](https://docs.trae.ai/ide/number-sign?_lang=en) 说明，**2026-10-22 及之后发布的客户端版本停用 Indexing & Docs／`@Doc`**，旧版本暂不受影响，后续文件问答转向输入框“Upload Attachment”。这是明确的机制退出，不应继续把旧 `@Doc` 当作当前主路径。证据等级：官方口径，访问 2026-11-07。
- **旧链路的数据承诺不能套到新链路**：旧文档描述文档上传向量化、服务器删除文档和向量、结果回传本机；新 Upload Attachment 的格式上限、索引方式、保留和删除机制未在该页披露。因此只能确认“入口和机制改变”，不能推断新旧实现相同，也不能宣称已经查清新附件的数据边界。证据等级：官方口径 + 新链路无法核实。
- **Memory 不是团队知识库**：[Memories](https://docs.trae.ai/ide/memories?_lang=en) 写明 “**Memory data is stored locally and cannot be shared across devices.**”；[Privacy Mode](https://docs.trae.ai/ide/privacy-mode?_lang=en) 另说明聊天、相关代码片段和输出不用于分析、产品改进或训练。Trae 把本地记忆、项目规则与附件上下文分开，而不是用一个向量库承担全部知识。证据等级：多方官方页面交叉，访问 2026-11-07。
- **路线判断**：停用 Indexing & Docs 是“原知识入口被替换”的高置信事实；官方没有公开说明是成本、隐私、使用率还是产品战略导致，因此不能写成“索引路线失败”。对 Marguerite 的约束是：知识库必须同时提供生命周期、迁移与数据删除说明，不能只提供上传和检索。

---

## 十、抓取限制与未披露项

1. **国际主站动态/静态不一致**：动态读取出现 `v3.6.5`，直接静态 HTML 却为“No update record yet.”。已保留该差异，没有将 `v3.6.5` 当作经第二通道交叉确认的事实。
2. **中国主站历史缺口**：公开页只直接呈现最近 10 条，未找到公开分页；2026-10-21 之前的 `v3.4.x` 中国主站条目未完整取得。不能拿国际 `v3.6.x` 填补。
3. **版本跳号不等于缺版本**：例如 `v1.0.3/v1.0.4`、`v1.3.0/v1.3.6`、`v2.0.3/v2.0.6`、`v3.5.48/v3.5.49` 等未在日志单列。官方是否发布、是否合并或仅未记录，**无法核实**。
4. **大量 Hotfix 缺少细节**：官方只写“Fixed known issues”或“Fixed issues affecting the production environment”，具体缺陷、影响面和回归原因均未披露。
5. **定价页面无发布日期**：可以确认 Legacy 与新体系并存所揭示的机制变化，但不能把现行页面内容倒填到某一版本日期。新计费文档中 9 月 17 日等日期出现在老用户示例中，不能直接当作全球上线日。
6. **地区差异显著**：国际 Work 2026-07-31 仅写修复，中国版却披露积分计费；国际 Free 与中国 Free 权益也不同。报告未跨地区拼接。
7. **文档存在回写和翻译漂移**：国际 SOLO 首发正文已使用 TRAE Work；删除工具英文 IDE 的 `deprecation` 又与中文及 Work 英文冲突。相关条目已单独标注。
8. **下线原因大多未披露**：Fast Apply、Vue-Official 内置移除、扩展商店 UI 替换等均只能记录事实，不能硬解释为“旧路线失败”。
9. **独立 SOLO 是否失败：未披露。**官方只明确说明任务连续性促使其与 TraeCode 融合；没有公开收入、留存、用户反馈或复盘数据支持“独立产品失败”的结论。
10. **证据边界**：本研究只采用官方日志、官方文档和官方博客，没有以第三方爆料补缺；因此“官方口径”不等于经独立第三方验证。

## Sources:

- [cite:1] [TRAE IDE Changelog](https://docs.trae.ai/ide/changelog)
- [cite:2] [TRAE SOLO / Work Changelog](https://docs.trae.ai/solo/changelog)
- [cite:3] [中国版 TraeWork 更新日志](https://docs.trae.cn/work_changelog)
- [cite:4] [中国版主站更新日志](https://www.trae.cn/changelog)
- [cite:5] [国际主站 Changelog](https://www.trae.ai/changelog)
- [cite:6] [More Agentic — Agent 2.0](https://www.trae.ai/blog/product_thought_0526)
- [cite:7] [TRAE SOLO GA Release](https://www.trae.ai/blog/product_solo_1112)
- [cite:8] [Introducing The New SOLO](https://www.trae.ai/blog/new_solo_beta_0331)
- [cite:9] [Introducing Cue-Pro](https://www.trae.ai/blog/product_update_1229)
- [cite:10] [TraeWork 与 TraeCode 融合迁移说明](https://docs.trae.cn/work_traework-to-traecode-data-migration)
- [cite:11] [国际版旧套餐与计费（Legacy）](https://docs.trae.ai/ide/billing?_lang=zh)
- [cite:12] [国际版新套餐与计费](https://docs.trae.ai/ide/new-plans-and-billing)
- [cite:13] [中国版套餐与计费](https://docs.trae.cn/ide_plans-and-billing)
- [cite:14] [中国版定价](https://www.trae.cn/pricing)
- [cite:15] [TRAE 宝限时免费说明](https://docs.trae.cn/ide_use-trae-bao-for-free-with-no-credits-required)
- [cite:16] [Codebase indexing](https://docs.trae.ai/ide/codebase-indexing?_lang=en)
- [cite:17] [@ symbols](https://docs.trae.ai/ide/number-sign?_lang=en)
- [cite:18] [Memories](https://docs.trae.ai/ide/memories?_lang=en) 与 [Privacy Mode](https://docs.trae.ai/ide/privacy-mode?_lang=en)
