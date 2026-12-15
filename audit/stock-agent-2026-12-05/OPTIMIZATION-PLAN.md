# 旧 stock-agent → 仓库 stock_research / official_mcp 收编计划（2026-12-05）

> 只读审计结论。依据：`C:\Users\Administrator\.marguerite\mcp\stock-agent\`（未跟踪本机包）与仓库 `server/app/stock_research/`、`server/app/official_mcp/`、`docs/design/mcp-catalog-2026-11-29.md`。

## 1. 旧包是什么

| 项 | 实测 |
|---|---|
| 位置 | `C:\Users\Administrator\.marguerite\mcp\stock-agent`（backend/ + config/ + storage/） |
| 代码量 | 13 个 .py 共 3,641 行；`engine/signal_engine.py` 1,123 行是核心 |
| 依赖 | pandas / numpy / openai / PyYAML / fastapi / uvicorn（`backend/requirements.txt`） |
| 工具面 | 文档记载 8 个 stdio MCP 工具：get_kline / get_signal / scan_watchlist / get_latest_signals / trade_links / search_news / multi_factor_rank / stress_test；**无下单工具** |
| 测试 | 无测试目录；`find -iname '*test*'` 只命中 backtest.py 本身 |
| 数据 | 自带 SQLite（stock_agent.db + WAL），扫描会写本地库 |

## 2. 仓库内已有对应物（不要重复造）

| 旧能力 | 仓库现状 | 位置 |
|---|---|---|
| K 线/行情 | 已重写为纯标准库 + Decimal，腾讯适配器 | `server/app/stock_research/tencent.py`、`contracts.py` |
| 回测 | 无未来函数的 t 信号 / t+1 开盘 SMA 回测，有测试 | `server/app/stock_research/backtest.py` + `server/tests/stock_research/` |
| 模拟盘 | 账户/订单状态机/会计回读 | `server/app/stock_research/paper.py` + `schema.sql` |
| 指标 | 已实现指标集 | `server/app/stock_research/indicators.py` |
| 官方 MCP 暴露 | 协议/申请/Key/领取/审计/stock_tools | `server/app/official_mcp/`（测试 4 文件，2026-12-05 全绿） |
| 申请页 | 登录→验证→申请→一次性领取 | `website/mcp-apply.html|.js`、`mcp-claim.html|.js` |

## 3. 差距与处置

| # | 差距 | 处置 | 优先级 |
|---|---|---|---|
| G1 | 旧 `signal_engine` 的信号组合/打分未等价移植 | 先做**规则等价性对照**（同一批快照，旧包 vs `indicators`），不等价就不移植；避免把无测试的 1.1k 行直接搬进来 | P0 |
| G2 | `scan_watchlist` / `get_latest_signals` 仓库侧无对应 | 在 `stock_research` 增加批量扫描服务（纯函数 + 测试），再由 `official_mcp/stock_tools.py` 暴露；扫描结果写库要有上限与 retention | P1 |
| G3 | `search_news` 依赖旧 `news_collector` | 仅接**有来源与许可**的新闻源；抓取失败返回明确错误；不把新闻当价格事实 | P1 |
| G4 | `multi_factor_rank` / `stress_test` 依赖 WorkBuddy 三个模块 | 维持「未列入发行清单前不承诺可用」；要做就在仓库内重写并加 fixture | P2 |
| G5 | 旧包 pandas/openai 依赖与 Python 3.14 环境 | 不迁依赖；仓库实现坚持标准库 + 显式 Decimal | P0 |
| G6 | 旧包无测试、无审计 | 新能力一律先写测试；MCP 调用记 key_id/工具/耗时/request_id，不记明文 | P0 |

## 4. 模型增强（GBDT 等）的准入条件

用户提到 GBDT/提升树等。结论：**模型可以加，但不能先于量具**。

1. 先有走查基准：同一批固定快照 + walk-forward 切分 + 无未来函数断言（`backtest.py` 已定成交约定）。
2. 特征只来自 `bars[0:t]`；标签用 t+1 开盘后的可成交收益；停牌/涨跌停/流动性冲击必须显式建模或声明不覆盖。
3. 基线必须包含：买入持有、SMA 择时、随机信号（负对照）。GBDT 只有稳定跑赢基线且样本外不崩才准入。
4. 任何「预测买入/卖出」输出必须附风险声明（`RISK_DISCLOSURE` 已存在），不得表述为投资建议。
5. 模型文件与训练脚本分离：仓库只放推理契约与 fixture；大模型走 LFS/外部制品，避免再把 37MB 模型塞进 git。

## 5. 产品化路径（官网 MCP）

1. `official_mcp/stock_tools.py` 暴露只读工具：`market.kline`、`market.signal`、`market.scan`（有界）、`paper.positions`。
2. scope：`market.read` / `backtest.run` / `paper.trade` 分离；`paper.trade` 需显式申请与更高审核。
3. 申请页四态已具备；补齐生产挂载与邮件投递后，按 `docs/design/mcp-catalog-2026-11-29.md` 的能力矩阵对外。
4. 宣传页只写已实测能力；`multi_factor_rank`/`stress_test` 在重写完成前保持「未承诺」。
