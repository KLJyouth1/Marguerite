# 2026-12-08 板块 5 · 知识库类脑升级实施结论

本文件记录板块 5（知识库类脑升级）的实施结果。动手前先按计划要求核对了「是否已存在」，
再决定补什么；结论按「已存在 / 本轮补齐 / 未实施（附原因）」三段写。

## 一、动手前核对：既有资产

| 能力 | 状态 | 证据 |
|---|---|---|
| K1 证据锚点 `kb.evidence.get` | 已存在并接线 | `core/src/gateway/methods.rs` |
| K2 编译式知识卡 + 矛盾检测 | 已存在 | `core/src/kb/knowledge_card.rs`（`LintKind::ContradictoryClaims`、显式 supersede 链、证据断言 lint） |
| 关系图 `kb.graph.view/related` | 已存在 | `core/src/kb/graph.rs` |
| 「库里没有就说没有」的 citation 纪律 | 已存在 | `core/src/kb/hybrid.rs`：citation 为空不得伪造 `kb://` |

## 二、本轮补齐（新增代码）

| 缺口 | 落点 | 关键约束 |
|---|---|---|
| K2 缺 `anchors` / `contradictions` | `core/src/kb/knowledge_card.rs` | 两字段均 `#[serde(default)]`，旧卡缺字段仍可反序列化；`anchors` 非 `kb://` 形态按 `UnanchoredEvidence` 报出；`contradictions` 指向不存在的卡按 `BrokenLink` 报出；`render_markdown` 追加两个小节，不改既有 `## Claims` / `## Evidence` 解析约定 |
| 入库预算护栏 | `core/src/kb/ingest_budget.rs` | 单批 ≤32 chunk、单文档 ≤8 次模型调用、墙钟上限 120000 ms；超预算落部分摘要并如实标 `summary_complete = false`；计时只进日志与计数，模块内无任何耗时断言；关系图与时间线分库 `kb-graph.db` / `kb-timeline.db` |
| 时间线问答 | `core/src/kb/timeline.rs` | 未锚定事件直接丢弃（给不出 `kb://` 就不给结论）；排序键 `(at_ms, anchor)` 确定性；`citation()` 给出 `kb://… @ <ISO8601>`，时间是**证据的时间**而非回答的时间 |
| 双轨标注 | `core/src/kb/dual_track.rs` | 通用知识可联网但必须带来源；业务数据强制本地库，带外链判为 `NetworkLeak`；空输入返回 `Absent` 而不是「0 条断言」；云端整理默认 `Local`，业务数据即使选了云端也强制本地并在证据里写明原因 |

四个模块都只做纯逻辑，**不进 `protocol.rs`**（避免 RPC 幽灵声明与门禁漂移），
由网关既有 KB 方法消费。

## 三、未实施（附原因）

| 缺口 | 原因 |
|---|---|
| 多 Agent MCP 共享（`core/src/mcp/server.rs` 生产入口） | 该模块自述「仅供测试，当前无生产入口」。补生产入口等于**新增对外网络监听**，需要先定三件事：默认是否开启、绑定地址与端口的来源、谁能连（鉴权模型）。计划 §6 未给实施规格，§17 也未把它列为待确认项 —— 属产品与安全决策，不擅自接线。端口本身是 `McpServer::new` 的参数而非硬编码，接线时不会触碰硬编码基线。 |
| 模块化 MCP 扩展 | `ToolRegistry` 已有 scope / 编队视图（编队路径不放行任何 MCP 工具，因为远端写副作用无法按领地核验）。「模块化」具体指按什么维度分组、暴露给谁，计划未给规格 —— 与上一项同属待决策。 |
| `relationships` / `timeline` 的网关 RPC | 本轮刻意不做：`webui/scripts/check-rpc-contract.mjs` 反向要求每条声明必须有实现臂，新增 RPC 家族会牵动契约表与门禁台账。 |

## 四、验证状态

- `check-hardcoded-values.py`：EXIT=0，`hits=1477 baseline=1477 new=0`，`BASELINE_CAP entries=1120 cap=1120`。
- `check-wallclock-assertions.py`：EXIT=0，`SCANNED_FILES=2804`，26 处已登记、无新增（新增的四个模块均无耗时断言）。
- `check-change-ownership.py`：EXIT=0，51 个文件全部标注且与现实一致。
- **编译与单测**：本环境缺少 `cl.exe`，`cargo check` 无法完成链接。
  本轮新增的四个模块与 `knowledge_card.rs` 改动**只有语法复核证据**（`rustfmt` 可解析、无 parse error），
  **没有编译证据，也没有单测执行证据**。新增的测试用例（时间线 10 项、双轨 11 项、预算护栏 8 项、
  知识卡 3 项）尚未运行。

## 五、诚实边界

- `summary_complete = false` 是**如实状态**，不是错误：调用方必须透出，不允许把没跑完的摘要说成完整摘要。
- 时间线丢弃未锚定事件，而不是把它们留在结果里 —— 给不出锚点就不给结论。
- 双轨校验里，「库里没有」返回 `Absent` 而不是空数组，避免界面显示成「查到了但没有结论」。
- 云端整理默认本地；用户已授权云端，但默认值不因此改变，选择本身落成证据。
