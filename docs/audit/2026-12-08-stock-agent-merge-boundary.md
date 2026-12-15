# 独立股票项目 `stock-agent` 的合并边界评估

> 本文是十板块多轨改造 Track 0 第 3 条（全盘搜索）与 Track H 第 1 条的交付物。
> 关联：[`2026-12-08-persona-experience-stock-audit.md`](2026-12-08-persona-experience-stock-audit.md)。

## 0. 口径

| 标记 | 含义 |
|---|---|
| 【事实】 | 本轮经文件系统实读核到 |
| 【评估】 | 基于已核事实的边界判断，尚未实施 |
| 【待确认】 | 需产品或用户拍板 |

**本文不含任何「已实现 / 已通过」声明，也不构成搬入决定。**
Spec 纪律：找到独立项目时**先评估合并边界，不直接搬入**。

## 1. 搜索范围与命中【事实】

授权范围为 `D:\`、`E:\`、`C:\Users\Administrator`；关键词 `stock` / `quant` / `回测` / `预测` /
`交易` / `因子` / `paper trad` / `backtest`；目录名匹配，深度 2。

| 根 | 命中 |
|---|---|
| `D:\` | 无（仓库内 `server/app/stock_research` 在更深层，未计入本层扫描） |
| `E:\` | 无 |
| `C:\Users\Administrator` | **1 个独立项目** + 3 个本机会话产物 |

- **独立项目**：用户主目录下 `.marguerite/mcp/stock-agent`（31 个条目，含 221 KB SQLite 库）。
- 会话产物（不纳入评估）：`.workbuddy/tasks/copilot-stock-agent`、`.workbuddy/teams/copilot-stock-agent`、
  `WorkBuddy/2026-11-26-22-17-41/stock-agent`。

**该独立项目此前未在任何审计文档中登记**（对既有审计文档检索 `stock-agent` / `signal_engine` /
`news_collector` / `独立项目` 均为 0 命中）。

## 2. 两套能力对照【事实】

### 2.1 仓库已有（`server/app/`）

| 模块 | 文件 | 体量 |
|---|---|---|
| 回测 | `stock_research/backtest.py` | 17,676 B |
| 模拟盘 | `stock_research/paper.py` | 41,025 B |
| 指标 | `stock_research/indicators.py` | 2,467 B |
| 数据源 | `stock_research/tencent.py` | 3,553 B |
| 契约 | `stock_research/contracts.py` | 9,436 B |
| 存储 | `stock_research/schema.sql` | 4,876 B |
| 官方 MCP 申请链路 | `official_mcp/{applications,claims,keys,http_api,protocol,stock_tools}.py` | 9 文件 |

### 2.2 独立项目（`.marguerite/mcp/stock-agent`）

| 模块 | 文件 | 体量 |
|---|---|---|
| MCP server | `backend/mcp_server.py` | 9,011 B |
| 应用入口 | `backend/app.py` | 22,258 B |
| **信号引擎** | `backend/engine/signal_engine.py` | **58,125 B** |
| 回测 | `backend/engine/backtest.py` | 6,335 B |
| 增强指标 | `backend/engine/enhanced.py` | 7,622 B |
| **新闻信号** | `backend/engine/news_signal.py` | 7,931 B |
| **行情适配** | `backend/adapters/market_data.py` | 15,650 B |
| **新闻采集** | `backend/adapters/news_collector.py` | 7,037 B |
| **自动搜索** | `backend/agent/autosearch.py` | 6,997 B |
| **DeepSeek 客户端** | `backend/agent/deepseek_client.py` | 14,143 B |
| **数据字典** | `backend/storage/DATA_DICTIONARY.md` | 28,075 B |
| 存储 | `backend/storage/schema.sql` | 30,510 B |
| 运行时库 | `backend/storage/stock_agent.db` | 221,184 B |
| 配置 | `config/news_sources.yaml` | 34,481 B |
| 配置 | `config/agent_search.yaml` | 3,484 B |

## 3. 能力互补矩阵【评估】

| 能力 | 仓库 `stock_research` | 独立 `stock-agent` | 归属判断 |
|---|---|---|---|
| 回测 | 有（17.7 KB） | 有（6.3 KB） | **重复**，以仓库为真源 |
| 模拟盘 | 有（41 KB） | 无 | 仓库独有 |
| 基础指标 | 有（2.5 KB） | 有增强版（7.6 KB） | 需逐项对表后再定 |
| 行情数据源 | 腾讯（3.6 KB） | 自建适配（15.7 KB） | 需评估数据口径与合规 |
| **信号引擎** | **无** | **有（58 KB）** | 仓库缺口 |
| **新闻采集与情绪信号** | **无** | **有** | 仓库缺口 |
| **智能体自动搜索** | **无** | **有** | 仓库缺口 |
| **DeepSeek 客户端** | **无** | **有** | 与仓库引擎的模型层可能重叠 |
| 官方 MCP 申请/授权/发信链路 | 有（9 文件） | 无 | 仓库独有 |
| 研究免责声明 | 有（`official_mcp/protocol.py` 的 `RESEARCH_DISCLAIMER`） | 未核 | **红线，见 §5** |

## 4. 合并边界建议【评估】

**不整体搬入**。理由：
1. 两套在回测、指标、行情三个面**重复**，整体搬入会制造双真相源（Spec 已否决「重复造第二套」）；
2. 独立项目带 221 KB 运行时库与 30 KB schema，直接入库会把运行期数据带进发布面；
3. 独立项目未核是否含研究免责声明，而仓库侧该声明是**合规红线**。

**建议按能力而非按目录合并**，且每项单独拍板：

| 候选迁入项 | 前置条件 |
|---|---|
| 信号引擎 | 先核算法口径与数据依赖；确认不引入未授权数据源；补研究免责声明 |
| 新闻采集 + 情绪信号 | **必须**先做数据源合规审查（`news_sources.yaml` 34 KB 列出外部源）；确认不违反抓取条款 |
| 智能体自动搜索 | 需评估是否与既有 `selfevolve.*` / 技能面重叠 |
| DeepSeek 客户端 | 与本项目自研 Rust 引擎的模型层重叠，**倾向不迁入**，只借鉴接口形态 |
| 数据字典 | 可作为文档参考迁入（纯文档，无运行期依赖） |

**明确不迁入**：运行时 `stock_agent.db`、`__pycache__`、`config/` 中的外部源清单（需先合规审查）。

## 5. 合规红线（任何迁入都不得越过）

1. `server/app/official_mcp/protocol.py` 的 `RESEARCH_DISCLAIMER`
   （「仅用于研究与模拟，不构成投资建议，不承诺收益；不提供真实券商下单或代客理财」）
   **必须随任何新增工具出现在响应里**。
2. 宣传不得出现收益承诺、`全网第一` / `业界领先` / `遥遥领先` / `最强` / `颠覆性`、
   无出处两位小数百分比、HTML 硬编码价格。
3. 下单 / 模拟盘是**非幂等写** → 恒 0 次重试（`core/src/tools/reliability.rs` 红线）。
4. 股票查询（只读）可缓存可重试。

## 6. 未核实项

| 项 | 状态 |
|---|---|
| 独立项目的许可与数据源授权 | 【未核实】本轮未读到 LICENSE 或数据源条款 |
| `news_sources.yaml` 的外部源是否允许抓取 | 【未核实】**迁入前必须先审** |
| 独立项目的信号引擎算法口径 | 【未核实】 |
| 独立项目是否含研究免责声明 | 【未核实】 |
| 独立项目与仓库 `paper.py` 的模拟盘语义是否可对齐 | 【未核实】 |
| 独立项目由谁维护、是否仍在更新 | 【未核实】 |

## 7. 开工纪律

- 本文是评估结论，**不是搬入授权**；任何迁入需先过 §5 红线与 §6 未核实项。
- 迁入若发生，必须在 `scripts/change-ownership.json` 逐条登记来源与证据。
- 退出码不得经管道取：`> <log> 2>&1; echo NAME_EXIT=$?`。
- 工作区长期有未提交改动：`git checkout` / `restore` / `stash` 一律禁止。
- 不写本机绝对路径；本文对独立项目一律用「用户主目录下的 `.marguerite/mcp/stock-agent`」表述。
