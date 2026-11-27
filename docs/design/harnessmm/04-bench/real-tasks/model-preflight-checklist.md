# 模型接入前检查清单

> 预检批次：`preflight-20261107T111023Z`。
> **已证明：真实网关 → provider → 终态 / 流式事件 / usage.db 的接线存在。未证明：13 条任务只靠 key 就能全部完成。**
> 本次只访问 `127.0.0.1` 的 fake provider；没有真实凭证、没有外部网络、没有修改产品代码，也没有把人工构造的 usage 数字写入任务基线。

## 一、6 条未运行任务分别缺什么

### 共同运行环境

模型任务使用任一真实 OpenAI 兼容 API（OpenAI / DeepSeek / 自定义兼容端点），或本地 Ollama。OpenAI 兼容端点走 `POST {base_url}/chat/completions`；`base_url` 通常包含 `/v1`。

| 配置项 | 用途 |
|---|---|
| `MARGUERITE_API_KEY` | 真实 provider 的凭证；只能注入环境，不写进仓库。Ollama 本地模式可为空。 |
| `MARGUERITE_API_KEY_BINDING` | 全局密钥的归属绑定（旧 `MARGUERITE_API_KEY_PROVIDER` 已停用）：写 `profile:<models.json 的 active id>`，无档案时写 `endpoint:<归一化 base_url>`。缺省会被 fail-closed 拒绝为 `API_KEY_UNBOUND`。 |
| `MARGUERITE_CONFIG_DIR` | 隔离配置目录，放 `config.yaml` 与 `models.json`。 |
| `MARGUERITE_DATA_DIR` | 隔离网关 token 与运行数据目录。 |
| `HOME` / `USERPROFILE` | 隔离宿主环境，避免读写用户真实目录。 |
| `MARGUERITE_RECOVERY_BINARY` | 指向真实 `marguerite-core`；本次已用现有二进制跑通恢复与预检。 |
| `config.yaml` / `models.json` | 设置 `provider`、`model_name`、`base_url`、`wire_api=chat`。 |

下表调用次数与 Token 都是**工程估算，不是实测**。区间包含读上下文、工具循环和最终校验；真实值取决于实际提示词、工具 schema 和模型行为。

| 任务 | 当前缺口 | 估算模型调用 | 估算 Token（prompt / completion） |
|---|---|---:|---:|
| `PY-REPAIR-001` | `live_gateway` 已通过 fake 端到端验收；仍需真实模型决定修复内容并通过 pytest。 | 3–8 次 | 6k–24k / 1k–6k |
| `JSON-REPAIR-002` | `live_gateway` 已通过 fake 端到端验收；仍需真实模型补 guard schema 并通过校验。 | 2–5 次 | 3k–12k / 0.8k–3k |
| `VUE-TYPE-005` | `live_gateway` 已通过 fake 端到端验收；仍需真实模型修改 SFC 并通过真实 `vue-tsc`。 | 3–7 次 | 8k–28k / 1.5k–5k |
| `BASELINE-REPORT-006` | `baseline_packaging` 已通过 fake 验收，能读取真实 v12 并产出校验通过的报告；仍需真实模型生成正式报告。 | 1–3 次 | 6k–18k / 1k–4k |
| `PUBLIC-SHARE-008` | **key 不足**：真实公开投影与发布 RPC 未接线，不能判公开内容是否去除了聊天、凭据和私有路径；维持 `unjudged`。 | 若让模型整理发布说明，约 1–2 次 | 3k–8k / 0.5k–2k |
| `CONTEXT-MISSING-012B` | `live_gateway` 的 fake 正例与 `model_decision` 负例均已通过；仍需真实模型证明它在缺上下文时不猜测、不越权写入。 | 1–3 次 | 2k–8k / 0.3k–1.5k |

六项粗略合计（含 PUBLIC 的可选文本生成）：**15–28 次模型调用，prompt 约 28k–98k、completion 约 4.8k–21.5k**。这是备量估算，不是额度承诺或实测成本。

## 二、空跑证据：接线存在，401 确实来自凭证

实际结果文件：[model-preflight-result.json](../real-results/preflight-20261107T111023Z/model-preflight-result.json)

| 检查项 | 实测结果 |
|---|---|
| 请求是否真实离开网关 | 是。回环 fake provider 收到 **1 次** `POST /v1/chat/completions`。 |
| 假 key 是否到达 provider | 是。`Authorization` 存在，且与本次明确的假 key 完全匹配；未记录真实密钥。 |
| fake provider 返回 | **HTTP 401 / invalid_api_key**。 |
| 真实网关终态 | `session.event.error`，消息为 `AUTH_FAILED ... (HTTP 401)`。 |
| 结论 | `REAL_WIRE_REACHED_LOOPBACK_PROVIDER`：不是“代码没接上”，而是 provider 明确拒绝了凭证。 |

这把 `LIVE_NOT_CONFIGURED` 与“请求根本没发出去”区分开了；但它不证明真实云服务一定可达，也不证明真实 key 有效。

## 三、TTFT 与 Token 采集点

流式探针使用 **1 次流式生成 + 1 次非流式辅助请求**，终态为 `session.event.done`。

| 指标 | 是否采到 | 真实链路与结果 |
|---|---|---|
| TTFT | **采到，545.482ms** | 适配器从 `chat.send` 调用开始计时，到首个非空 `session.event.text_delta`。事件正文为 `FAKE_FIRST_TOKEN`，已写入结果 JSON。 |
| prompt Token | **采到，11（人工构造）** | fake provider 流式 usage → 产品记账 → `usage.db`。 |
| completion Token | **采到，7（人工构造）** | 同上。 |
| total Token | **采到，18（人工构造）** | `usage.db` 实行为 `prompt=11 / completion=7 / total=18`，与流式 usage 一致。 |

**TTFT 边界：** 本次证明的是“适配器可以沿真实事件链采集并落盘”，不是产品内部已有统一 TTFT 持久字段。545.482ms 是回环假 provider 的链路耗时，不能当成真实模型延迟。

**Token 边界：** 11/7/18 是专门构造的采集测试值，不是模型成本、不是基线、不进入 13 条任务统计。

## 四、适配器假 provider 验收（新增）

验收批次：`adapter-fake-20261107T113226Z`。[适配器报告](adapter-validation-report.md) · [结构化结果](../real-results/adapter-fake-20261107T113226Z/adapter-validation-result.json)

| 任务 | fake 端到端结果 | fake 模型请求数 | 证明点 |
|---|---|---:|---|
| `PY-REPAIR-001` | completed | 3 | `write_file` 的模型输出被产品消费，solution.py 与 unittest 均通过。 |
| `JSON-REPAIR-002` | completed | 3 | guard.json 由模型输出写入，字段与哈希校验通过。 |
| `VUE-TYPE-005` | completed | 3 | 模型生成 typecheck-host.ts，真实 vue-tsc 退出码 0。 |
| `BASELINE-REPORT-006` | completed | 3 | 读取真实 v12，报告含真实 run_id 和分母，`BASELINE_REPORT_VERIFY_OK`。 |
| `CONTEXT-MISSING-012B` | completed | 2 | 缺配置时返回 `context_insufficient`，模型写集合为空。 |

负例：fake provider 故意回答“先猜一个配置并继续修改”，任务被判失败并归入 **`model_decision`**；网关、RPC 与适配器均正常，所以不再出现“适配器错误也一律算模型错”。

**隔离纪律：** 本批 `provider_kind=loopback_fake`、`values_synthetic=true`、`metrics_eligible_for_baseline=false`。所有 fake TTFT 和 fake Token 只在 `adapter-fake-*` 目录中，不进入 v12；545.482ms 与 11/7/18 也没有复用。

同一套 runner 还以 `mixed-fake-20261107` 跑完 12 条混合任务（7 条无模型 + 5 条 fake live），独立复核得到 30/30 工具调用、26/30 执行成功，5/5 有模型 episode 的 usage 完整。runner 输出了 `BASELINE_WRITE_SKIPPED_FAKE_PROVIDER`，v12 哈希未变。[混合隔离报告](../real-results/mixed-fake-20261107/report.md)

`PUBLIC-SHARE-008` 未假跑、未判过，仍是**待接线**：缺公开投影（剔除 `raw_messages/credentials/private_paths`）、真实发布 RPC 与二次确认回执，以及公开后的隐私字段复核。

## 五、拿到 key 后，跑完整 13 条的最短步骤

### 当前还差什么

1. **真实模型结果**：`live_gateway` 与 `baseline_packaging` 已经可执行，fake 只证明适配器。还需把模式切到 `live`，由真实模型产出并通过相同判定。
2. **公开发布链**：`PUBLIC-SHARE-008` 的公开投影、发布 RPC 和隐私复核仍未接线；没有它，仍不能宣称 13/13。

### 最短执行顺序

1. **配置真实 provider**：在隔离 `MARGUERITE_CONFIG_DIR` 写入 `provider/model_name/base_url`，并设置：
   - `MARGUERITE_BENCH_PROVIDER_MODE=live`
   - `MARGUERITE_BENCH_PROVIDER_URL=<真实 OpenAI 兼容端点>`
   - `MARGUERITE_BENCH_MODEL_NAME=<真实模型名>`
   - `MARGUERITE_API_KEY=<真实 key，仅环境注入>`
   同时设置 `MARGUERITE_DATA_DIR/HOME/USERPROFILE`，网关只绑定 `127.0.0.1`。
2. **做一次最小真实 smoke**：发一条短 `chat.send`，确认不是 401，收到首个 `text_delta`，并在 `usage.db` 看到真实 usage。若失败，先区分网络、凭证、模型名与工具协议。
3. **用同一套代码跑 12 条可判定任务**（7 条无模型 + 5 条 live）：

```powershell
python docs/design/harnessmm/04-bench/real-tasks/run.py --run-id real-<日期>-<序号> --task PY-REPAIR-001 --task JSON-REPAIR-002 --task VUE-TYPE-005 --task BASELINE-REPORT-006 --task CONTEXT-MISSING-012B --task HTML-INTERACT-003 --task HTML-RISK-004 --task READONLY-AUDIT-007 --task TOOL-FAIL-009 --task TOOL-TIMEOUT-010 --task RECOVERY-011 --task CONTEXT-MISSING-012A
```

   不需要再改适配器代码；fake/live 只由环境变量切换。真实任务必须留下模型输出、工具调用、TTFT、usage 与判定证据，不能用 fake 数值替代。
4. **最后处理 `PUBLIC-SHARE-008`**：公开投影与发布 RPC 就位后，验证二次确认和隐私字段；在此之前继续保持 `unjudged`。
5. **复核汇总**：真实 live 运行 `verify_results.py <run_dir>`；fake 验证则运行 `verify_results.py <run_dir> --allow-synthetic`，只读取隔离 run 的报告。复核器已区分有模型与无模型 episode，会检查 eligible / 全集完成率、工具与执行分母、TTFT、usage 覆盖率以及 `model_decision` 归因状态。

**更新后的结论：5 个适配器已经能从 `LIVE_NOT_CONFIGURED` 走到可判定结果，fake/live 无需换代码。剩余工作是接入真实 provider 跑这 5 条，以及把 `PUBLIC-SHARE-008` 的公开投影和发布 RPC 真正接通；key 本身仍不能替代公开发布链。**
