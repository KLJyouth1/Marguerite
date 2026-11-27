# CLI 对标：能力定级 · 差距 · 来源（2026-11-09）

> 一页为准。每条结论都指向本仓文件与行号，或可点击的外部来源。**未核验项单独标注**，
> 不与已验证项混排。外部代码一律只借鉴设计（GPL/AGPL 一行未抄；本仓无新增第三方源码）。 <!-- 边界：仅本次基准涉及的外部仓库，未做全仓许可证扫描 -->

## 1. 本仓 CLI 能力定级（改前 → 改后）

| 能力 | 定级（改前） | 证据（file:line） | 本轮 |
|---|---|---|---|
| 子命令结构 | 已有可用 | `core/src/cli/program.rs:69-101` 注册 21 个子命令；`argv.rs:96` `SUBCOMMANDS` 单一真源 | — |
| 非交互一次性执行 | 已有可用 | `program.rs:222` `handle_direct`（`-p`）；`argv.rs:251` `--pipe` | 补：与 `chat` 共用实现 |
| stdin 管道输入 | 已有可用 | `core/src/cli/pipe_input.rs`（EOF 优先，空闲 5s / 总时长 300s 有界） | — |
| JSON 输出 | 半程 | `core/src/cli/output.rs` 信封 `{ok,data,meta}`；但 `-p` 的模型失败打印 `code=5` 却 `exit(1)` | **补齐**：退出码与 `error.code` 一致 |
| 会话恢复与继续 | 半程 | `core/src/cli/repl.rs` `ReplStore`（SQLite `sessions.db`）；`-p` **完全不解析** resume/continue | **补齐**：`-p -c/--resume` |
| 会话查看（show） | 未建 | 只有 `list` / `delete`（`program.rs:2884`） | **新增** `session show` + `--json` |
| 审批交互 | 空壳 | 审批门齐全（`guard/gateway.rs:196-370`），但 CLI 从未 `install_agent_gate`（`gateway.rs:425`）→ `agent_approval_host_present()` 恒 false（`gateway.rs:460`）→ ask 级工具被自动拒绝 | **新增** 终端审批宿主 `cli/approval_host.rs:79` |
| diff 预览 | 未建 | 无任何 CLI 侧 diff 渲染 | **新增** `cli/preview.rs:20`（unified diff） |
| 图片输入 | 未建 | `-f/--file` 只读文本（`program.rs:222` 内） | 未做（见 §4 优先级） |
| MCP 接入 | 半程 | `program.rs:2499` 仅 `list` / `tools`；无 stdio 桥（不能在 CLI 内直接挂 MCP server） | 未做 |
| 快捷键与补全 | 未建 | 无 `clap_complete`，无 shell completion 生成 | 未做 |
| 错误退出码语义 | 半程 | `output.rs:12` 定义了 0/2/3/4/5/9，但实现有 3 处不一致（`-p` 失败、`session delete` 假成功、用法错误走 1） | **补齐** + 写入 `docs/cli-reference.md` §3 |

## 2. 对标对象（抓取日 2026-11-09）

| 项目 | 仓库 | 许可 | 已核验的 CLI 事实 | 维护/规模判据 |
|---|---|---|---|---|
| OpenAI Codex CLI | github.com/openai/codex | Apache-2.0（仓库页 LICENSE 声明） | `codex exec` 非交互、可流式 JSONL、可续会话；`-a/--ask-for-approval {untrusted,on-request,never}`；`-s/--sandbox {read-only,workspace-write,danger-full-access}`；`-i/--image` 图片输入；`--yolo` | 官方文档标注 `exec`/`resume` 为 **Stable**；有独立 release 渠道与非 npm 安装器 |
| Google Gemini CLI | github.com/google-gemini/gemini-cli | Apache-2.0 | `-p`、`--output-format json`、`--approval-mode`、`--resume <uuid|index|latest>` | ⚠️ **2026-06-18 起改为企业版 Gemini Code Assist 专用**，个人免费额度迁往 Antigravity CLI；README 自称「不为 Gemini 4+ 调优」 |
| opencode | github.com/anomalyco/opencode（原 sst/opencode） | **MIT** | `opencode run "<prompt>"`（脚本/CI）；`--continue/-c`、`--session/-s`、`--fork` | 多包管理器分发 + 桌面端 beta；文档多语种 |
| aider | github.com/Aider-AI/aider | Apache-2.0（PyPI/仓库） | `--message` 一次性执行后退出；`--yes-always`；`--show-diffs` | `aider.chat` 长期维护，脚本化文档完备 |
| Claude Code | 闭源（文档 docs.claude.com / code.claude.com） | 非开源 | `-p`、`--output-format {text,json,stream-json}`、`--input-format {text,stream-json}`、`-r/--resume`、`-c/--continue`、`--permission-mode {default,acceptEdits,plan,auto,dontAsk,bypassPermissions}`、`--fork-session` | 官方 CLI 参考页持续更新（本次抓到的版本号引用到 2.1.x） |

**未核验项（不写进结论）**：opencode `run` 是否有 JSON 事件流输出（本次抓到的文档页未出现该旗标）；
各项目的月活/下载量具体数字（未取到可引用的一手统计）。

## 3. 差距（相对 Codex CLI，具体到行为）

1. **MCP 只能「看」不能「挂」**：`mcp list/tools` 有，但没有 `mcp serve/stdio` 的进程内桥接，
   而 Codex 的 `codex mcp-server` 可以把整个 agent 当 MCP server 暴露出去。
2. **脚本契约弱于 `codex exec`**：Codex 直接吐 JSONL 事件流（含每一步工具调用），
   我们只有「一问一答」的 JSON 信封，长任务的中间过程只能读 stderr 文本。
3. **无 `--output-schema` 类结构化约束**：Codex/Claude Code 都能要求模型按给定 schema 输出，
   我们只能靠提示词。
4. **图片输入缺失**：Codex `-i`、Claude Code 的图片附件都已是一等公民，我们 `-f` 只读文本。
5. **补全/快捷键生态缺失**：无 shell completion，Codex/Claude Code 都有。
6. **审批粒度**：我们本轮做到「写类工具逐个 diff + y/N」；Codex 有 untrusted/on-request/never
   三档 + 沙箱策略正交组合，颗粒度仍更细。

## 4. 本轮落地（4 项，均带用例）

| 项 | 用户能感知到什么 | 以前为什么没有 |
|---|---|---|
| `-p` 会话恢复 | `marguerite -p "继续" --continue --json` 真的接着上次上下文跑，`meta.session_id` 可直接喂给下一次 `--resume`；无历史时**退出码 4** 而不是假装成功 | 旗标只在 `chat` 分支被消费，`-p` 走的是另一条 `process_input` 路径，压根没读这两个字段 |
| `session show` + `--json` | 脚本能 `session list --json \| jq` 拿 id，`session show <短id>` 连消息一起看；`delete` 未命中不再是「打印失败 + 退出 0」 | 只有 `list/delete`，且 `delete` 用精确匹配 + 忽略返回值：8 位短 id 删 0 行也报成功 |
| 退出码语义统一 | `echo $?` 与 `--json` 的 `error.code` 永远一致（3 认证 / 4 未找到 / 5 临时 / 2 用法） | 各 handler 自己 `exit(1)`，与信封里的 code 脱钩 |
| 审批 + diff 预览 | `chat --tools` 在写文件前打印 unified diff 并等 `y/N`；非 TTY 自动 fail-closed | 审批门一直在，但 CLI 没装宿主；`agent_approval_host_present()` 为 false 时 ask 级工具被静默拒绝 |

## 5. 来源

- [openai/codex](https://github.com/openai/codex)（Apache-2.0）；[Codex CLI 参考](https://developers.openai.com/codex/cli/reference)（`exec`/`resume`/`-a`/`-s`/`-i`）
- [google-gemini/gemini-cli](https://github.com/google-gemini/gemini-cli)（Apache-2.0，含 2026-06-18 迁移声明）；[headless 文档](http://raw.githubusercontent.com/google-gemini/gemini-cli/main/docs/cli/headless.md)（`--output-format json`）
- [anomalyco/opencode](https://github.com/anomalyco/opencode)（MIT）；[CLI 文档](https://opencode.ai/docs/cli/)（`opencode run`、`--continue/-c`、`--session/-s`）
- [Aider 选项参考](https://aider.chat/docs/config/options)（`--show-diffs`、`--yes-always`）；[脚本化](https://aider.chat/docs/scripting.html)（`--message`）
- [Claude Code CLI 参考](https://docs.claude.com/en/docs/claude-code/cli-reference)（`-p`、`--output-format`、`--permission-mode`、`-r`、`--fork-session`）

**结论一句话**：现在的 Marguerite CLI 在「一次性脚本契约」上已与 Codex CLI 同档（非交互 + 稳定 JSON + 会话续跑 + 显式退出码），
并多出「终端内建审批 + diff 预览」这一 Codex 只在 TUI 侧提供的组合；**弱在 MCP 进程内桥接、JSONL 事件流、
结构化输出约束、图片输入与 shell 补全** —— 这五项是下一轮的具体待办，不是「还有提升空间」。
