# 2026-11-07 开源对标与创新落地计划

> 触发：用户指令——工作台每个功能/页面/逻辑/界面都要「别人有的我创新，别人没有的我创造」；
> 全网开源（GitHub/论坛/源码平台）是知识库、代码库、经验库。
> 本计划每条都给出：对标源（可点击）→ Marguerite 现状（代码证据）→ 差异化落地 → 验收标准。
> 纪律：借鉴 ≠ 照抄；每条落地必须过 `verify.sh --clean --all`；行为级优势须同一任务双跑实测（记忆：竞品对比证据等级）。
>
> **信源核实状态（2026-11-10 补）**：下列星数/插件数中标注「未独立核实」的来自二手报道，
> 未通过 GitHub API 或仓库页面直接确认；标注「实测」的已核实。不拿未核实数字做决策依据。

## 第一梯队：修复即创新（对标直接命中已确诊缺陷）

### I1. Router/Worker 超级智能体架构 → 治好 PlanRun 终态三缺陷（P0-3）
- 对标：[dsh-superagent-prototype](https://github.com/topics/multi-agent)（DeepSeek Harness，MIT，2026-10-31 开源）：Router 只分派、Worker 并行执行；会话是**只追加事件日志**，可恢复/回放/分支；20 需求 p50 12.4min vs 单会话 p95 29.5min（[架构报道](https://m.toutiao.com/article/7703766119043072552/)）。
- 现状：core/src/plan/runner.rs 并行预检早退后 run 永久 running；plans.parallel.run spawn 即返 executed:true；四态分叉（docs/audit/2026-11-06-planrun-terminal-state-diagnosis.md）。
- 落地：PlanRun 状态改为**事件溯源**——run 的终态只能由追加事件推导（预检失败/Worker 完成/超时各发事件），禁止 spawn 即报成功；Router（dispatch）与 Worker（执行）分离后，dispatch 超时与串行 Goal 续跑有天然落点。
- 创新点（别人没有的）：事件日志直接喂给 webui 时间线视图，用户可**回放任意一次运行的决策链**——dsh 原型只有日志，没有面向非程序员的可回放控制台。
- 验收：三缺陷各有一条回归测试；kill -9 后重启 run 可恢复终态；`--clean --all` 绿。

### I2. 工具失败防线 + 沙箱接线 → 对标 codex CLI 的 safety-by-default
- 对标：[openai/codex](https://github.com/openai/codex)（Apache-2.0，Rust，GitHub 134k★ 实测 2026-11-10）：OS 级沙箱（Windows Job Objects / Landlock / Seatbelt）+ 显式审批绑定；[深度分析](http://juejin.cn/entry/7679007554996699151)。
- 现状：core reliability.rs 工具失败防线 enabled/timeout 均 false（默认关闭）；sandbox/rpc.rs:146 serve_http 零调用方；mcp/server.rs 构造点全在 cfg(test)。
- 落地：① reliability 防线默认开启（fail-closed，与 collab.ssh 新审批门同链路）；② Windows Job Object 沙箱包住工具子进程（内存/杀进程树）， codex 用 Job Objects 证明 Windows 可行；③ sandbox serve_http 接线或显式删除（不留死代码）。
- 验收：防线开关有真机 before/after；沙箱内 fork bomb/内存泄漏被钳制（有界测试）；门禁绿。

### I3. 插件槽位真执行 + 插件市场 → 对标 dsh「一切皆插件」生态
- 对标：dsh 插件生态（实测清单 51 个，非传闻的 2 万+；[入门与插件推荐](https://3g.163.com/news/article/LB689JVP05566SCS.html)、[十大必装插件](https://developer.aliyun.com/article/1779708)）；dsh-market 内容寻址分发；插件契约 dsh_plugin_manifest.json + JSON Schema Draft-07。
- 现状：core/src/gateway/server.rs:358-368 插件装配自述「仅状态展示；槽位执行未启用」；scripts/dsh-to-manifest.mjs 已有 dsh 清单转换器雏形。
- 落地：① 插件槽位从占位执行器改为真执行（先只读能力：skill 注入、工具注册）；② 复用 dsh-to-manifest 把 dsh 生态 skill 批量转成 Marguerite 技能包——**别人的 51 个插件变成我们的候选库**；③ webui PluginsView 加「从 GitHub 安装」入口（manifest 校验 + 沙箱冒烟，借鉴 dsh 插件核验标准：静态结构门禁+无头沙箱冒烟）。
- 验收：装一个真实 dsh 转换技能并跑通；卸载可逆；门禁绿。

## 第二梯队：体验与成本创新

### I4. PPT 技能家族 → 对标爆款 PPT skills
- 对标：[awesome-ai-ppt 精选清单](https://github.com/ningzimu/awesome-ai-ppt)；PPT Master（星数未独立核实）、frontend-slides（HTML-first，星数未独立核实）、guizang-ppt-skill（杂志级排版）；[227 个 PPT skill 图鉴](https://m.163.com/dy/article/L9LTO1SK055616X5.html)。
- 现状：Marguerite 有 Presentations 外部插件但产品内无原生 PPT 技能；workbench 有 LLM 实验台可承载生成流水线。
- 落地：原生 `marguerite-slides` 技能：内容结构化（JSON Schema）→ 版式决策 → HTML 渲染 → PPTX 导出双路线；差异化——**与工作台任务系统联动**：任何 PlanRun 的交付物一键转汇报 PPT（别人没有的）。
- 验收：同一份材料双跑对比 PPT Master（行为级证据，不靠 star 数）；产物过 assert-deliverables。

### I5. 模型路由/切换 → 对标 dsh-connect-ai-toolkit 与 Reasonix 成本账
- 对标：[dsh-connect-ai-toolkit](https://devpress.csdn.net/tags/68075751c7c7e505d34a9519)（自动读取本机 WorkBuddy/TRAE/Qoder 代理凭据、同步模型目录、下拉切换）；DeepSeek-Reasonix（星数与「token 降 80%」均未独立核实，[报道](https://juejin.cn/tag/GitHub)）。
- 现状：core 有 sparse_activation/稀疏路由语料与 eval_sparse_classifier.py；custom_providers.rs 密钥明文落盘被审计点名（P1-19）。
- 落地：① 本机已装 AI 工具的模型目录**自动发现**（只读凭据、用户确认后导入，密钥进 .env 不落台账——顺手治 P1-19）；② 路由决策展示「为什么选这个模型」（成本/延迟/能力三维），推理思考过程在 webui 可视化；③ 长会话 prefix caching + 压缩对标 Reasonix 的 token 账。
- 验收：同任务双跑 token 计量（W 组写入放大验收硬门已有先例）；路由决策可回放。

### I6. 记忆 → 类脑演进
- 对标：dsh 记忆类插件（持久记忆、跨会话知识共享、上下文压缩，[插件市场分类](https://dsh-plugin.org/zh)）。
- 现状：S1 记忆底座 P0 已落地、tiered 刻意不开（project-memory-substrate-s1 记忆）。
- 落地：tiered 记忆开一档（热/温/冷），冷层走 workbench 文件智能；差异化——记忆条目带**证据链**（来源会话+文件+时间），可审计可回滚，治「记忆会过期」老坑。
- 验收：记忆召回回归测试（11-04 已修过一次，有基线）；过期条目自动标记。

## 第三梯队：CLI 与界面微创新

### I7. CLI 对标 codex CLI
- 对标：codex 的 exec/review 模式、Vim 模式 undo/redo、扩展可拦截工具结果（rust-v0.151+，[版本记录](https://www.havoptic.com/tools/openai-codex)）。
- 现状：marguerite-core CLI + ratatui TUI；docs/cli-reference.md 权威手册有漂移门禁。
- 落地：① `marguerite exec` 非交互模式（CI 可用，输出 JSON 事件流）；② TUI 会话 undo/redo（事件日志天然支持，依赖 I1）；③ 工具结果拦截钩子（插件化的审计点）。
- 验收：exec 模式进 CI 自举；CLI 漂移门禁绿。

### I8. 界面元素级创新
- 对标：dsh-better-sidebar（侧边栏工作台）、dsh-change-review（逐行 diff+回退）、dsh-cost-meter（费用统计）、Looseleaf 手绘 UI 库（123 组件 MIT，[报道](https://www.xmsumi.com/)）。
- 现状：webui 40 视图；审计发现死控件族（MetaSkill 墓碑、任务球开窗失败等 P2-7）。
- 落地：① 先清死控件（修复）；② 会话内逐行 diff 审查+一键回退（git 快照支撑）；③ 顶栏常驻 cost-meter（token/￥ 实时，接 I5 计量）；④ 侧边栏改「工作台」式多任务面板（接 I1 Router 视图）。
- 验收：真机 before/after 截图；e2e 选择器全命中（UNVERIFIED=0）。

## 执行顺序与依赖

I1（事件溯源）是 I7-undo、I8-多任务面板的地基；I2 与 I1 互不依赖可并行；I3 依赖插件安全契约（I2 沙箱先行）；I4-I6 独立。
**建议首批：I1 + I2**（修复即创新，直接消 P0-3 与默认关闭的防线），次批 I3，其余按梯队推进。

## 信源汇总
- [dsh-superagent 架构报道](https://m.toutiao.com/article/7703766119043072552/) / [DeepSeek 开源 Super-agent（Router/Worker 实测数据）](https://m.toutiao.com/video/7703755929652559872/)
- [openai/codex 深度技术分析](http://juejin.cn/entry/7679007554996699151) / [codex CLI 版本记录](https://www.havoptic.com/tools/openai-codex)
- [dsh 插件生态入门](https://3g.163.com/news/article/LB689JVP05566SCS.html) / [十大必装插件](https://developer.aliyun.com/article/1779708) / [dsh-plugin.org 市场](https://dsh-plugin.org/zh)
- [awesome-ai-ppt](https://github.com/ningzimu/awesome-ai-ppt) / [PPT skill 对比实测](https://m.163.com/dy/article/L9LTO1SK055616X5.html)