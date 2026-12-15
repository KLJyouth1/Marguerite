# STK-03 股票 MCP 对外表述合规对账清单（2026-12-10 · 只读盘点，不改代码）

> 台账落点：`artifacts/task-ledger-2026-12-10.md` §一C STK-03（红线：`RESEARCH_DISCLAIMER` 随任何新增工具响应出现；
> 宣传禁收益承诺；验收 `python scripts/check-mcp-honesty.py` 绿——脚本存在已核实：`scripts/check-mcp-honesty.py`，
> **本轨未运行任何门禁**，运行属另一会话的 --clean --all 范围）。
> 盘点对象：`server/app/official_mcp/`（9 文件）、`server/app/stock_research/`、挂载点 `server/app/main.py:886-921`、
> 对外文案 `website/mcp.html` / `mcp-apply.html` / `mcp-claim.html`。所有 path:line 为 2026-12-10 实测。

## 1. 工具注册台账（9 个，全部只读或模拟盘，无真实下单链路）

| 工具 | scope | 注册点 |
|---|---|---|
| `market.ping` / `account.whoami` | market.read / account.read | `protocol.py:115-128` |
| `market.daily_bars` / `market.indicators` / `backtest.sma` / `paper.account.create` / `paper.account.snapshot` / `paper.order.place` / `paper.order.cancel` | market.read / backtest.run / paper.trade | `stock_tools.py:203-227` |
| 挂载 | — | `main.py:920-921`（`register_stock_tools(builtin_tools())` + include_router） |

## 2. 免责声明覆盖矩阵（红线判据：任何工具响应都应带免责声明）

| 工具 | 响应内免责字段 | 实际文本 | 判定 |
|---|---|---|---|
| `market.ping` | `disclaimer` | `RESEARCH_DISCLAIMER`（`protocol.py:34`，注入点 `:101`） | ✅ 唯一字面命中红线的工具 |
| `market.daily_bars` | `risk_disclosure` | `RISK_DISCLOSURE`（`stock_tools.py:107` → `backtest.py:32-36`）——**与 RESEARCH_DISCLAIMER 是两条不同文本**，缺「不提供真实券商下单或代客理财」字样 | ⚠️ 近似覆盖 |
| `market.indicators` | `risk_disclosure` | 同上（`stock_tools.py:131`） | ⚠️ 近似覆盖 |
| `backtest.sma` | `risk_disclosure` | 经 `run_backtest` 返回（`backtest.py:374`） | ⚠️ 近似覆盖 |
| `paper.account.snapshot` | `risk_disclosure` | 第三条独立内联文本（`paper.py:811`） | ⚠️ 文本三套并存 |
| `paper.account.create` | **无** | 返回 `get_account(...)`（`paper.py:182`→`:200-208`），无免责字段 | ❌ 缺口 |
| `paper.order.place` | **无** | 返回 `_order_dict(row)`（`paper.py:347`） | ❌ 缺口 |
| `paper.order.cancel` | **无** | 返回 `get_order(...)`（`paper.py:462`→`:367-373`） | ❌ 缺口 |
| `account.whoami` | **无** | `protocol.py:104-113`（非行情数据，风险较低，但违反「任何工具响应」字面红线） | ❌ 缺口 |

会话级兜底：`initialize` 的 `instructions` 含「仅供研究，不构成投资建议」（`protocol.py:175-178`）——
但 MCP 客户端可跳过 initialize 直接 `tools/call`，**不能替代响应级注入**。

**修复建议（不在本轨执行）**：在 `protocol._tool_result`（`protocol.py:182-188`）单点为所有 dict 结果补
`disclaimer` 字段，统一两套文本为一套，即可一次覆盖 9/9 工具。

## 3. 对外宣称 vs 证据（哪些宣称无证据）

| # | 宣称 | 出处 | 证据状态 |
|---|---|---|---|
| C-1 | 「**真实行情**」（页首 H1 + meta description） | `website/mcp.html:54`、`:7`、`:14` | ⚠️ **自相矛盾**：默认源是腾讯公开接口、`delayed=True`（`tencent.py:86`）、许可未核实（`tencent.py:4`）；且 `stock_tools.py:64-68` 文档字符串明言「避免把未核实的腾讯/雪球接口当成已验收数据源」，而 `_source()` 默认分支（`stock_tools.py:55-60`）**恰恰就是**未核实的腾讯。页面 :161 自己承认「数据不是实时 Level-2」，与 H1 的「真实」构成口径拉扯 |
| C-2 | 「6 首版工具面：行情/回测/模拟/**研究**/审计/客户端」 | `mcp.html:57`、RESEARCH 卡 `:92` | ❌ 注册表**没有任何 `research.*` 工具**（§1 清单为全量）；卡片文案「沿用旧 stock-agent 的因子与新闻情绪思路」在 `official_mcp`/`stock_research` 两包内无对应实现——**宣称无证据**（卡片自标「线索级」可减责但不免责） |
| C-3 | 「调用审计：每次 Key 调用记录工具、状态、耗时与 request_id；不记录明文 Key」 | `mcp.html:93` | ✅ 有证据：`http_api.py:316-325`（mcp.request 审计）、`:391-396`（成功含 duration_ms）、`:327-339`（拒绝也留痕且不记 Authorization） |
| C-4 | 「低风险用途自动批准，异常用途转人工」 | `mcp.html:122` | ✅ 有证据：`applications.py:276-322`（auto_approve 参数故意不读取、服务端风控 `detect_high_risk:60` 决定）、`:376`（auto_approve 审计动作） |
| C-5 | 「轮换后旧 Key 立即失效」 | `mcp.html:147` | ✅ 有证据：`keys.py:336-344`（「立即吊销旧 Key 并签发同族新 Key」） |
| C-6 | 「Marguerite 端内提供预设与真实握手诊断」 | `mcp.html:94` | ✅ 有证据：`webui/src/views/McpView.vue:186-225`（official 预设按钮 `:192`、诊断按钮 `:221`）+ `McpView.official.test.ts` |
| C-7 | 端点 `https://marguerite.gxggm.com/api/mcp/v1` 硬编码 | `mcp.html:134` | ⚠️ 服务端 endpoint 由 `SITE_BASE_URL` 派生、可 env 覆盖（`main.py:904-908`），页面写死域名 → 预发/测试环境配置邮件会指向生产域名的漂移面（`main.py:901-903` 注释正是为此）；该域名实际部署状态**未核实** |
| C-8 | 「明文只显示一次，服务端只保存哈希」 | `mcp.html:123`、`mcp-claim.html:23` | ⚠️ 与 claim 加密设计一致（`http_api.py:219-230` fail-closed），但「只保存哈希」依赖运营正确配置 `MCP_CLAIM_CIPHER`；cipher 未配置时允许网页当场显示一次（`http_api.py:224-227`）——文案未提这个例外分支 |

## 4. 数据源许可存疑清单

| # | 数据源 | 用途 | 许可状态 |
|---|---|---|---|
| L-1 | 腾讯 `https://web.ifzq.gtimg.cn/appstock/app/fqkline/get`（`tencent.py:17`） | **默认**日线行情源（`stock_tools.py:55-60`） | ❌ 存疑：`tencent.py:4` 原文「公开行情的使用/再分发许可仍需运营核实；不保证 SLA」——即当前生产默认路径跑在一个许可未核实的接口上 |
| L-2 | qfq 前复权口径 | `tencent.py:44-45` 仅声明 qfq | ⚠️ 复权算法由上游定义、无书面口径来源；`RISK_DISCLOSURE` 文本已要求「真实数据需另行核验来源、许可、复权与延迟口径」（`backtest.py:35`），但这是免责而非核实 |
| L-3 | 运营自配 `MARGUERITE_MARKET_DAILY_URL` | 替代源（`stock_tools.py:63-85`） | ⚠️ 代码层要求「已授权的」URL（`:73`），但**无授权凭证登记机制**——「已授权」三个字纯靠运营自觉；且该路径把 `delayed=True` 写死（`:85`），若上游实际提供实时数据，标记口径也未经核验 |
| L-4 | UA 伪装度 | `tencent.py:57` UA=`MargueriteResearch/0.1 (+low-frequency public quote)` | ℹ️ 如实自报，无爬取规避痕迹（无 cookie/签名伪造），低频只读——合规姿态良好，但见 L-1 根本问题 |

## 5. 收益承诺扫描（宣传禁收益承诺）

- `mcp.html` / `mcp-apply.html` / `mcp-claim.html` 全文 grep「保证|承诺收益|胜率」：无正面收益承诺；
  反向表述均在位（`mcp.html:66`「不承诺收益」、`:149`「严禁……保证收益」、`:92`「不直接采信历史『胜率』」、
  `mcp-apply.html:41` 同意条款含「不用于……保证收益」、`:65` footer 免责）。✅
- 服务端文本：`RESEARCH_DISCLAIMER`（`protocol.py:34`）、`RISK_DISCLOSURE`（`backtest.py:33`）均含「不承诺收益」。✅

## 6. 结论与派工输入

1. **红线未达项（P1）**：3 个 paper 写工具 + `account.whoami` 响应零免责（§2 ❌ 行）；免责文本三套并存（§2 ⚠️ 行）。
2. **宣称无证据（P1）**：C-2「研究」工具面（注册表无 research.*）；C-1「真实行情」与 L-1 许可未核实构成表述风险。
3. **许可存疑（P1，属用户/运营项）**：L-1 默认源许可核实是 STK-03 的硬前置——建议并入台账 §二 用户项口径办理。
4. **有证据、无需动**：C-3/C-4/C-5/C-6、收益承诺扫描全绿。
5. 本清单为静态只读盘点；`check-mcp-honesty.py` 与 STK-02 测试基线**均未在本轨运行**（[SKIP] 不算通过——本轨连跑都没跑，更不得据此声称合规通过）。
