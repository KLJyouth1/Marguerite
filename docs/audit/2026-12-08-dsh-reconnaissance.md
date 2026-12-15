# 2026-12-08 板块 3 · DeepSeek Harness 只读侦察结论

本文件是计划 §7 第 1 条要求的侦察产出：`E:\DeepSeek\` **只读**盘点，产出能力清单、
历史错误清单与可复用点。侦察过程未修改 `E:\DeepSeek\` 下任何文件。

## 一、实例形态

| 项 | 值 | 证据 |
|---|---|---|
| 内核 | `@deepseek-ai/dsh@0.2.2-rc.5`（canary 通道） | `启动-DSH-灰度版-4568.bat` 第 3 行、`DSH-0.2.2升级与能力装配-20261205.md` §一 |
| 端口 | `127.0.0.1:4568` | 启动脚本 `SET PORT=4568` / `SET HOST=127.0.0.1` |
| 隔离方式 | 独立安装 + 独立 `DSH_HOME`（`dsh-canary\dsh-home`），与 4567 主环境并存 | 启动脚本第 5–7 行 |
| bundles | base + web-app + agent-team + workbuddy + rea + artcraft | 启动脚本第 6 行 |
| profile 组合条目 | 236 → 249 | 装配报告 §一 |
| 启动命令 | `node "%CANARY_BIN%" web --port %PORT% --host %HOST%` | 启动脚本第 123 行 |

**4567 原生实例已不可用**：`D:\Downloads\Marguerite\dsh-data\profiles\web` 是空目录，
启动脚本的 profile 预检会直接中止；其 `dsh-launcher` 仍停在 0.2.1-rc.5（装配报告 §八.1）。

## 二、能力清单（13 个插件）

| 能力域 | 插件 | 版本 | 提供什么 |
|---|---|---|---|
| 后端审计 | `dsh-plugin-codegraph` | 0.6.5 | tree-sitter 代码图谱：声明、调用者/被调用者、改动影响面、调用路径（18 种语言） |
| 代码审查 | `dsh-command-code-review` | 0.6.0 | `/code-review`：五个审查视角并行 + 逐发现置信度 |
| 漏洞发掘 | `dsh-code-security` | 0.10.5 | `secure_scan` / `secure_deps` / `secure_diff` / `secure_report` / `secure_export` 等 10 个工具 |
| 测试闭环 | `dsh-test-autofix` | 0.1.3 | `run_tests`：把失败输出压成「文件 + 行 + 断言」，同签名重复即停 |
| 验收纪律 | `dsh-oracle-gate` | 0.2.0 | `oracle_gate_*`：动手前冻结验收判据，事后只认真实执行回执 |
| 设计审美 | `dsh-ui-ux-pro-max` | 1.5.0 | 84 种设计风格 / 192 套配色 / 74 组字体 / 99 条 UX 规范 |
| 网站复刻 | `dsh-web-clone` | 1.7.0 | 复刻方法论 + 13 个零依赖脚本：CDP 侦察、素材抓取、路由爬取、source map 挖掘、像素 diff |
| 整站维护 | `dsh-read-url` | 1.9.4 | `read_url` / `read_url_batch` / `read_url_links` / `read_url_site` |
| 专注力 | `dsh-dialog-fence` | 0.15.2 | 规则围栏：行为规则按会话注入，可逐条启停 |
| 防打转 | `dsh-better-debug` | 0.3.8 | 从事件流识别盲改、重复报错、验证振荡、补丁链并纠偏 |
| 上下文治理 | `dsh-context` | 0.90.1 | 上下文构成面板与 `/context`，看清 token 被谁占用 |
| 营销/运营 | `@jojonadam/dsh-opc-ops` | 0.1.1 | 一人公司运营 SOP |
| 升级自愈 | `dsh-plugin-health` | 3.3.0 | 升级后插件兼容体检：试装试启动，能启动才写可撤销的精确版本豁免 |

**6 个领域技能**（按需加载，不占常驻上下文）：`backend-audit`、`security-audit`、
`frontend-maintenance`、`design-taste`、`growth-marketing`、`site-replication`。

## 三、主智能体作业契约（`cordis.patch.yml`，20 节）

保留原有 1–15 节（证据纪律、完成四态、根因修复、元素级审计等），新增 5 节：

| 节 | 语义 |
|---|---|
| 16 意图契约 | 每轮解析「目标/交付物/约束/验收」四元组；任务分型（咨询/诊断/实现/审查/创作/运维）；质量词换算成可测项；改口即重开契约 |
| 17 专注力纪律 | 目标账本单一 in_progress；禁止未请求的扩展；同一信息不重复取；每 8–10 次工具调用回看账本；回合收口 |
| 18 能力路由 | 先判断有没有专用工具/技能，逐项对应到具体插件 |
| 19 完成度标准 | 实现/审查/设计/营销/复刻五类各自的 Definition of Done |
| 20 把模型能力用满 | 先列 2–3 条路径再选；计划结构化落盘；独立轨道并行；自校验挑最可能错的一处实测；禁止空转 |

## 四、历史错误清单（4 条，均有根因与修复）

| # | 现象 | 根因 | 修复 | 教训 |
|---|---|---|---|---|
| 1 | `dsh-workbuddy-connect@0.7.9` 在 0.2.2 下被拒绝加载 | peer 依赖锁在 `0.2.1-rc.2` | 按官方机制授予精确版本豁免，写入 `compatibility.json` | 版本豁免要可撤销；后续冲突应替换而非继续加豁免 |
| 2 | 「新会话」报 `agent-preset/invalid: … never started`，标准模式显示「加载失败」 | `cordis.patch.yml` 的 `preset-standard` 是对官方预设的**整份覆盖而非增量**；0.2.2 删掉了 `dsh-tool-subagent-control` 的子路径 `./list-agents` | 以官方 `standard.patch.yml` 为底重建，只替换 `persona.prefix`；新增 `sync-dsh-preset.js` 做 `--check` / 自动重建 | **「整份覆盖」是陷阱**：上游删一个子路径，本地就永久起不来。守卫脚本要能 `--check` 出漂移 |
| 3 | 首轮运行 `404 Unknown endpoint` | 配置写 `api: anthropic-messages`，实际该站是 OpenAI 兼容协议；且缺 `contextWindow` / `maxTokens` | 改 `api: openai-completions`，补 `contextWindow: 198000` / `maxTokens: 32768` | **协议与窗口都要实测**，不能按文档猜；缺窗口值会让服务端按默认上限发 `max_tokens` 被拒 |
| 4 | 每 1–2 分钟一次 `npm error ENOENT … package.json`，`server exit code=4294963238`（-4058） | 启动器三级解析落到 npx 分支，而 npx 缓存目录只剩 `node_modules`、缺 `package.json`（上次安装在进入 MCP 长驻阶段被中断）；且 REA 6.9.0 要求 Node `^22.23.4 \|\| ^24.22.1`，宿主是 24.11.1 | 复用已落盘产物预置到 `~/.rea/dsh/agents/6.9.0/node_modules` + `~/.rea/dsh/node/node.exe`（22.23.4），命中 `local-install` / `provisioned` 分支 | 缓存残骸不会自愈；引擎版本要在预置前核对 |

## 五、可复用点（对齐 Marguerite 既有接缝）

| DSH 做法 | Marguerite 对应 | 结论 |
|---|---|---|
| 端口被占用时**只报告占用者，绝不终止任何进程**（启动脚本第 8、85–99 行） | 计划 §1「外部进程：不 kill、不干扰外部已在跑的 `cargo`/`marguerite_core`」 | 纪律一致，无需新机制 |
| `node dsh-locks.js clean` 清理孤儿写锁（启动脚本第 103–105 行，注释「被强杀遗留的锁会永久阻塞启动，DSH 自身不会自愈」） | 审计 R13「跨进程无数据目录互斥锁」（`UPGRAD_GUARD_READ_ONLY` 根因） | **语义同源**：孤儿锁不自愈是 R13 的同类问题。DSH 用「启动时 clean」兜底；Marguerite 侧 R13 仍只登记未实施 |
| `dsh-plugin-health`：升级后试装试启动，能启动才写可撤销的精确版本豁免 | `scripts/check-gate-facts.py` 的 6 声明点漂移守卫、`check-change-ownership.py` 的双向对账 | 同为「升级后自检漂移」，思路可参考但**不新造门禁** |
| 作业契约 16–20 节（意图契约 / 专注力纪律 / 能力路由 / 完成度标准 / 把模型能力用满） | 计划 §5 第 9 条「J-space 提示词加工工作流：结构化思考 + 分布验证 + 错误回退，作为 prompt 组装层的一个 layer」 | 契约语义可作为 prompt layer 的**参考素材**；落地方式必须是「既有 prompt 组装层加一层」，不新增运行时概念 |
| `dsh-context` 的上下文构成面板 | Track C3 新增的 `core/src/model/context_probe.rs`（窗口探测） | DSH 解决「token 被谁占用」，Marguerite 解决「窗口到底多大」，互补 |

## 六、未实施（附原因）

| 事项 | 原因 |
|---|---|
| 13 个插件的原生化 / 去第三方信息化 | 计划 §7 第 2 条要求「只保留能力语义，不引入 DSH 的 node_modules 依赖树」。逐个插件把语义搬进 Marguerite 是独立的一轮工作量，且需要逐个判定与既有能力的边界（例：`dsh-plugin-codegraph` 与 `core/src/codeintel`、`dsh-ui-ux-pro-max` 与既有设计令牌门禁）。本轮只完成侦察与边界盘点，未搬移任何语义。 |
| 桌面端可视化 / 卡片化 / 胶囊化 | 计划 §7 第 4 条要求复用 `docs/design/2026-12-05-superbrain-feedback-and-capsule-ui.md` 的四原子 + 一条运动词汇；约束含「禁新增 `webui/src/views/*.vue` 与新 `path:`（页面预算 53）」+ 六语 locale 同批 + 定时器 `onUnmounted` 清理 + 不新增独立 WebSocket。改动面跨 webui 多个组件与六语文件，需单独一轮实施。 |
| 跨智能体协作通道 | 计划 §7 第 5 条要求先读 `docs/design/2026-12-08-work-mode-opc.md` §2.8「现成但未接线的资产」，复用 `collab.ssh.*` 与 `core/src/harness/{ledger,dispatch_contract,subagent}.rs`。本轮未读该设计稿。 |
| 28 MB 归档 `Marguerite-DeepSeekHarness-全量归档.md` 分段读 | 计划 §3 A1 明确「绝不整读、绝不搬入仓库」。本轮侦察已从 `DSH-0.2.2升级与能力装配-20261205.md` 与启动脚本取得足够材料，未读该归档。 |
| 排版 / 动效 / 视觉要点（`dsh-ui-*.png`、`DSH升级与插件加固报告.html`） | 本轮未读图片与 HTML；视觉要点需看图，属于设计侧输入，与胶囊化同一轮处理。 |

## 七、诚实边界

- 侦察是**只读**的：`E:\DeepSeek\` 下没有任何文件被修改。
- 「可复用点」是**边界盘点**，不是已实施：除 R13 的孤儿锁语义同源这一条外，
  本轮未把任何 DSH 能力搬进 Marguerite。
- DSH 侧的历史错误都发生在 `E:\DeepSeek\` 的隔离实例里，**与 Marguerite 运行时无关**；
  列在这里是因为它们的失败模式（整份覆盖、协议猜错、缓存残骸、孤儿锁）在 Marguerite 侧有同构风险。
- 装配报告 §八.1 记录的「4567 原生实例已不可用」是 DSH 侧状态，
  Marguerite 不依赖该实例。
