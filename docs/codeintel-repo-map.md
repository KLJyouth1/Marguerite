# 代码上下文：预算内 repo map（Aider / Graphify 适配）

> 目标：让模型在长上下文里先看“最值得看的文件与符号”，而不是把整仓源码、
> 或一份过期文档塞进 prompt。**不新增页面**；入口是现有 `code_intel` 工具与
> `codeintel.repo_map` RPC。

## 上游来源

| 项目 | 年份 / stars（抓取时） | 许可证 | 本轮采用 | 没有照搬 |
| --- | --- | --- | --- | --- |
| [`Aider-AI/aider`](https://github.com/Aider-AI/aider) `aider/repomap.py` | 2023 / 50,209 | Apache-2.0 | 定义/引用图、PageRank、焦点 personalization、token 预算裁剪 | NetworkX / Python 运行时 / 其 tags 缓存 |
| [`Graphify-Labs/graphify`](https://github.com/Graphify-Labs/graphify) | 2026 / 151,492 | Apache-2.0 | “边要有置信口径”和“查询要带预算”的纪律 | 32 语言 extractor、vis-network、MCP server |
| [`All-Hands-AI/OpenHands`](https://github.com/All-Hands-AI/OpenHands) | 2024 / 93,953 | MIT | 只做核实；其 condenser 思路已被现有 `context/` 覆盖 | 不复制其 Python agent 运行时 |
| [`OSU-NLP-Group/HippoRAG`](https://github.com/OSU-NLP-Group/HippoRAG) | 2024 / 4,138 | MIT | 只做核实；PPR 记忆检索方向记录为后续候选 | 不在本轮引入图数据库/嵌入模型 |
| [`DietrichGebert/ponytail`](https://github.com/DietrichGebert/ponytail) | 2026 / 196,130 | MIT | 只做核实；复用预检已在 `codeintel/reuse.rs` 存在 | 不抄其 2KB 正则地图 |

五个项目都在近十年内；stars 只是抓取时的元数据，不作为选型依据。

上游源码放在 `third_party/external/{aider,graphify,openhands}`（仅研究用，不参与构建）。

## 本地实现

文件：`core/src/codeintel/repo_map.rs`

1. **定义**：复用 `codeintel/index.rs` 的 tree-sitter 符号索引（函数/结构体/类/模块等），
   不重新解析 AST。
2. **引用**：对已索引的源码分块做标识符计数，形成 `文件 → 标识符` 的近似引用。
   这类边在输出中明确标为 **INFERRED**，只用于排序，不能当作调用关系事实。
3. **图**：文件为节点，引用为有向边；高频通用名（`get` / `new` 等）做频率惩罚。
4. **PageRank**：固定 24 次迭代、阻尼 0.85，无 NetworkX 依赖；悬空节点按
   personalization 分配，结果做归一化，保证相同输入逐字节稳定。
5. **焦点**：`focus` 可以是当前文件、符号或需求词。先进入 personalization，
   再在最终排序乘 `focus_boost`；否则 `src/lib.rs` 这类 mod 汇总文件会靠出边数量
   把真正的焦点文件挤出预算（在真实 `core/` 上实测过：只出 4 个文件，焦点文件不在内）。
6. **预算**：默认 1024 token，硬上限 8192；按字符预算裁剪，单文件最多 16 个符号，
   预算不足时明确 `truncated=true`，不偷偷超预算。
7. **缓存**：进程内按 `workspace + focus + 预算 + 索引代数` 缓存最多 64 份地图；
   `refresh()` 先自增代数，旧地图立即失效。命中时 `cached=true`，首次为 `false`。
   缓存不跨进程、不跨 workspace，也不替代 `codeintel.index` 的新鲜度。
   **空索引不进缓存**：否则第二次调用会被标成 `hit`，与 provenance 的
   「空索引不伪造缓存命中」矛盾。
8. **终态所有权（R0/R1）**：`repoMap.provenance` 由 `CodeIntel::repo_map` 单点盖章，
   `build` 只做纯派生。字段包括 `stage=R1`、`upstream=ProjectIndex(R0)`、
   `terminalOwner=CodeIntel::repo_map(R1)`、`indexGeneration`、`cache=miss|hit|empty`、
   `edgeKinds=["inferred_identifier"]`、`structuralEdges=false`、`semanticEdges=false`。
   出现第二个派生实现时 `terminalOwner` 会分叉，RPC 回归测试即可发现。

## 入口

### 工具

```json
{"action":"repo_map","focus":"agent runtime tool","maxTokens":1024}
```

`code_intel` 也支持 `index` / `symbols` / `search`；`workspace` 缺省主根。

### 编辑器

现有 `WorkspaceEditorView` 的 `codeintel` 区块新增 `codeintel.repo_map` 按钮：
输入框里的查询词作为 `focus`，留空则按全仓结构排序；结果直接显示 `repoMap.text`。
没有新增路由或页面。

### RPC

```json
{"method":"codeintel.repo_map","params":{"focus":"agent runtime","maxTokens":1024}}
```

输出是 `{ok, repoMap}`；`repoMap.text` 可直接注入上下文，
`repoMap.files[].rank` 是 `PageRank × focus_boost × 1000`，`repoMap.notes` 说明
引用是 INFERRED 或预算已截断。

## 会话自动注入（网关 chat.send）

`core/src/gateway/chat.rs` 在**已绑定项目**且本轮是代码任务时，自动把 repo map
放进本轮的动态提示，不需要模型先主动调用工具：

- 触发：路由档为 `Coder`，或文本出现代码词/路径（`代码`、`函数`、`编译`、
  `src/`、`.rs`、`.vue`、`bug` 等）；纯闲聊不触发。
- 位置：plan / Bloom / 单轮三条路径都接入；legacy 与 prompt-contract 两种组装都带。
  **只进动态半区**（`experience_hint` / volatile slice），不进 KV 稳定前缀。
- 预算：512 token；在 `spawn_blocking` 里生成，最多等 5s；失败、超时、未绑定项目
  一律空串，不阻断回合（超时后后台建完，下一轮命中缓存）。
- 未建索引：不自动全盘扫描，只注入一句「先 `code_intel action=index`」。
- 开关：`MARGUERITE_CODE_MAP_HINT=0`（或 `false/off/no`）关闭；默认开。

这条注入不是“替模型读源码”：它只给排序后的文件/符号和行号，正文仍由
`read_file` / `code_intel search` 读取。

## 实测（本机，2026-11-22）

在真实 `core/` 上运行：

```text
REPORT files=768 symbols=24657 map_files=10 total_symbols=24657 tokens=1023 truncated=true elapsed_ms=2682
FILE rank=676.914000 path=src/agent/runtime.rs
FILE rank=80.990000 path=src/agent/tool_cycle.rs
FILE rank=56.768000 path=src/sandbox/runtime.rs
FILE rank=50.082000 path=src/agent/tool_compress.rs
```

复跑命令：

```bash
cargo test -p marguerite-core --test repo_map_live -- --ignored --nocapture
```

冷构建实测约 4.7s；上面 2.68s 是已预热索引后的生成耗时。进程内缓存命中会走
`cached=true` 分支，索引 `refresh()` 后自动回退到重建。

## 结构边 vs 语义边评测

`bench/edge-eval/` 用 ast-grep 结构边与 rust-analyzer 语义边做离线 precision/recall：
本机 7 个定义、5 条语义边，结构边 P=0.8 / R=0.8 / F1=0.8（同名闭包误报 1 条，
trait 动态派发漏报 1 条）。因此当前只保留 `inferred_identifier`，**不**把结构边
升级成调用事实；只有离线 P/R 均 ≥0.95 才允许 `semanticEdges=true`。
详见 [`bench/edge-eval/README.md`](../bench/edge-eval/README.md)。

## 测试

- `codeintel::repo_map::tests::focus_file_and_its_referenced_definitions_rank_first`
- `...::budget_is_a_hard_character_cap_and_reports_truncation`
- `...::same_input_is_byte_deterministic`
- `...::empty_index_returns_empty_map_not_fake_symbols`
- `codeintel::gateway::tests::repo_map_rpc_returns_budgeted_text`（RPC、预算、缓存命中与 refresh 失效）
- `repo_map_live`（默认 `#[ignore]`，手动跑真实仓库）

当前 `cargo test -p marguerite-core codeintel --lib`：22 passed / 0 failed / 1 ignored；
`gateway::chat::tests`：74 passed / 0 failed / 1 ignored；其中代码地图注入用例 5/5；
`repo_map_live` 单独 1/1；接线审计确认 `codeintel.repo_map` 有发运前端消费者。
新增 `empty_repo_map_is_never_reported_as_cache_hit` 覆盖空索引二次调用。

## 诚实边界

- 引用边是**文本标识符扫描**，不是 AST 调用图；动态派发、宏、别名会漏。
  因此它只能做“导航/排序”，不能回答“谁调用了谁”。
- 没有向量检索、没有跨仓 monorepo resolver；语义相近但命名不同的文件不会自动被选中。
- 首次/冷索引耗时明显（真实 `core/` 约 4.7s 生成地图；索引另计）；缓存只在进程内，
  且必须靠 `refresh()` 代数失效，不能替代代码新鲜度检查。
- 索引已存在时不会自动增量刷新；改了代码后先调 `codeintel.index`。
- 预算内只列文件、符号签名和行号，**不包含函数体正文**；需要正文时再用现有
  `read_file` / `code_intel search`。
