# HarnessMM EDG 可复现评测协议与脚本

> 状态：离线协议、桩数据与标准库实现。`sample-trace.jsonl` 全部 `demo:true`，只用于验证计算逻辑，**不是 Marguerite 实测，也不用于任何论文对标结论**。
>
> 论文报告值（arXiv:2610.32813）与本脚本输入轨迹计算值无关。本目录不设置论文数字期望值、收益阈值或通过断言；真实 token 专线位于 `bench/harnessmm/`，本目录不读取、不写入、不转述其结果。

## 1. 文件与边界

| 文件 | 用途 |
|---|---|
| `trace.schema.json` | 单步轨迹的 JSON Schema 草案；含原生路径、缓存路径、精确守卫、执行与校验证据、检索/守卫开销 |
| `sample-trace.jsonl` | 合成桩轨迹：精确命中、miss、高危拦截、结果不一致、执行/校验失败、未观察命中 |
| `bench.py` | `replay` 离线回放与可选 `live` 回环网关适配；只依赖 Python 标准库 |
| `test_bench.py` | 先红后绿的计算与 CLI 回归测试；不包含论文指标断言 |

**核心安全语义：EDG 只替代重复推理，不替代真实执行、mandatory steps 或 verification steps。只有 token 数字而没有质量证据的命中，不计入收益。**

`bench.py replay` 不执行工具、不调用模型、不访问网关。脚本内置标准库校验器覆盖本次计算所需字段与交叉约束；`trace.schema.json` 可另供完整 Draft 2020-12 校验器使用，脚本不会联网获取 `$schema` 标识。

## 2. 怎么造轨迹

JSONL 每行是一步。必须为同一步记录可配对的原生路径和缓存观察；没有观察到时使用显式 `null`，不得补 0。

### 2.1 采集要求

1. **身份与回执**：`trace_id`、`step_id`、`receipt.receipt_hash`、私有 `receipt_ref`、记录时间、结果哈希。
2. **动作与参数**：工具名/版本/插件版本、动作名、参数 JSON、参数 schema、`params_schema_hash` 与具体 `action_params_hash`。
3. **精确环境**：OS、工作目录模式与规范化哈希、关键文件哈希、工具版本、因果前置哈希。
4. **原生路径**：真实 provider usage 的 `actual_model_tokens`、墙钟 `duration_ms`、成功状态、结果哈希、质量证据。
5. **缓存路径**：是否实际观察、token、耗时、成功状态、结果哈希、是否回退原生、最终质量证据。
6. **额外开销**：检索和守卫各自的毫秒与 model token；候选注入额外产生的 prompt token 记 `retrieval_tokens`。
7. **质量证据**：执行是否 attempted/completed、mandatory steps 总数/完成数、verification steps 总数/通过数。

哈希由录制方按 EDG 规范化契约生成；本脚本比较哈希，**不把字符串相似度、向量相似度或“语义相近”当作精确匹配**。桩数据中的哈希只是合成标识，不是内容真实性证明。

### 2.2 质量记录

```json
{
  "execution": { "attempted": true, "completed": true },
  "mandatory_steps": { "total": 2, "completed": 2 },
  "verification_steps": { "total": 1, "passed": 1 }
}
```

质量通过必须同时满足：

- 执行已尝试且完成；
- mandatory steps 全部完成；
- 至少有一项 verification，且全部通过；
- 对应路径 `success=true`；
- 配对结果哈希一致。

`cache_replay.quality` 表示包含可能发生的原生回退之后，缓存路径最终可证明的质量。结果不一致即使回退成功也仍计误复用，不进入质量配对收益。

### 2.3 未观察与缺失值

未观察的缓存命中必须写为：

```json
{
  "observed": false,
  "actual_model_tokens": null,
  "duration_ms": null,
  "success": null,
  "result_hash": null,
  "fallback_to_native": null,
  "quality": null
}
```

未观察命中可计入“精确守卫命中率”，但不进入 token、质量配对或延迟净额。没有可靠 provider usage 的步骤不要录成 0；应补齐真实 usage 后再纳入本协议。

## 3. 怎么跑

在本目录执行：

```bash
python3 bench.py replay --trace sample-trace.jsonl --json-out out/replay.json
```

Windows 若只有 `python` 命令：

```powershell
python bench.py replay --trace sample-trace.jsonl --json-out out/replay.json
```

省略 `--json-out` 时，控制台先输出表格，再输出完整 JSON。指定路径时，JSON 以 UTF-8 无 BOM 写入该路径。两种模式各自生成独立报告，不混加合计。

运行回归测试：

```bash
python3 -m unittest -v test_bench.py
```

## 4. 指标定义与公式

### 4.1 命中与误复用

- `lookup_count`：有效轨迹步数。
- `hit_count`：工具、动作、参数 schema 哈希、具体参数哈希、环境指纹、工具/插件版本、因果前置全部精确一致，同时 `verification_status=raced_passed`、`auto_reuse_eligible=true` 且非高危的步数。命中决策不要求已有缓存执行观察。
- `miss_count`：候选不存在、任一精确条件不一致、未通过校验或不具备复用资格。
- `blocked_count`：工具或候选声明高危；不计命中。
- `reuse_attempt_count`：精确命中且 `cache_replay.observed=true` 的步数。
- **命中率**：`hit_count / lookup_count`。
- **误复用（本任务宽口径）**：已观察命中后，缓存执行失败、结果哈希与录制不一致，或最终执行/校验质量未通过。**误复用率**为 `misuse_count / reuse_attempt_count`。该评测口径不直接替代 `01-edg-schema.md` 中用于自动下架的“经确认误复用”流程。
- `unobserved_hit_count`：精确命中但没有缓存观察；不猜结果。

### 4.2 单步 token 与延迟

令：

- `N`：原生模型 token；`C`：缓存尝试模型 token；
- `Otok = lookup_tokens + guard_tokens + retrieval_tokens`；
- `Oms = lookup_duration_ms + guard_duration_ms`；
- `F`：缓存失败或不一致后是否记录原生回退。

命中且已观察时：

```text
cached_tokens = C + Otok + (F ? N : 0)
cached_ms     = cache_duration_ms + Oms + (F ? native_duration_ms : 0)
```

miss 或 blocked 时走原生路径，但仍记录真实检索/守卫开销：

```text
cached_tokens = N + Otok
cached_ms     = native_duration_ms + Oms
```

`cached_path.raw_net_token_delta_est = accounted_native_tokens − accounted_cached_tokens` 是**未过质量门的原始差值**，不得单独作为收益。

### 4.3 质量配对净收益

质量配对步要求原生与缓存路径均成功、质量通过、结果哈希一致；未观察命中没有配对资格。

```text
质量配对净 token 节省（估算）
= Σ(paired native tokens) − Σ(paired cached tokens)
```

因为 `cached tokens` 已含检索、守卫、候选注入和可能的原生回退，所以该式就是本协议定义的**净收益 = 节省 token − 校验与检索开销**。miss 的额外开销也进入配对净额，允许结果为负数。

报告同时给出：

- `sample_count` 与 `hit_sample_count`；
- 配对原生/缓存 token 总额；
- `net_token_saved_est` 与相对配对原生 token 的比率；
- `quality_excluded_step_count`，明确多少步因质量、结果或观察缺口未计入收益；
- `accounting_coverage = accounted_step_count / lookup_count`。

### 4.4 延迟

- **额外校验耗时**：`Σ(lookup_duration_ms + guard_duration_ms)`。
- **质量配对净延迟差**：`Σ(paired cached_ms) − Σ(paired native_ms)`，负值表示该组输入轨迹中缓存路径更短，正值表示更慢。
- 毫秒不得换算成虚构 token；token 与毫秒分别报告。

## 5. 样本数与置信说明

命中率、误复用率和质量配对命中率提供 Wilson score 95% 区间及各自分子/分母。`n<30` 时明确写“样本少”，这是统计提示线，不是效果门槛。token 与延迟只给描述性汇总，不伪造置信区间。零分母返回 `null / 未计算`，不返回 0 冒充结果。

## 6. live：真实回环网关适配（可选）

未配置网关时：

```bash
python3 bench.py live --trace sample-trace.jsonl
```

退出码为 `2`，输出 `LIVE_NOT_CONFIGURED` 与“未配置”，不生成报告、不假装运行。

**本交付只定义适配协议，没有在产品中注册或验证 `edg.bench.observe`。网关不支持该方法时会以 `LIVE_RPC_ERROR` 退出。当前未做真实网关 live 验证。**

显式运行：

```bash
python3 bench.py live \
  --trace recorded-private.jsonl \
  --gateway-url http://127.0.0.1:18790/rpc \
  --confirm-execution \
  --json-out out/live.json
```

也可通过 `MARGUERITE_GATEWAY_URL` 提供完整 JSON-RPC URL。可选 `MARGUERITE_BENCH_TOKEN` 只从环境读取并放入 Authorization 头，不支持命令行明文密钥，不打印令牌。

### 6.1 请求/响应契约

对每个 step 发一次、不自动重试：

- JSON-RPC method：`edg.bench.observe`；
- `id`：当前 `step_id`；
- `params`：`{"step": <完整轨迹步>}`；
- 成功 `result`：`step_id`、`cache_replay`、`overhead`，脚本合并后用同一套校验与指标函数计算。

live 可能产生真实执行，必须显式 `--confirm-execution`。只允许 `127.0.0.1`、`localhost` 或 `::1`，拒绝远端、URL userinfo、query 和 fragment，避免轨迹参数外发。此协议原型遇到高危步骤直接以 `LIVE_HIGH_RISK_BLOCKED` 终止；高危宿主审批不是本脚本能替代的能力。

## 7. 隐私

- `action.params`、`receipt_ref`、环境指纹和因果引用可能敏感；回放默认只在本地读取。
- JSON 报告的逐步结果只输出 `receipt_hash`，不复制 `receipt_ref`、原始参数或聊天正文。
- live 会把完整 step 发给所选回环网关，运行前必须自行检查轨迹授权与脱敏范围。
- 公开分享仍应只保留动作 schema 与守卫条件，不能分享原始聊天、凭据、记忆库、审批记录或私有路径。
