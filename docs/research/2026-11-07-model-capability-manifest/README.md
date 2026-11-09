# 模型能力数据清单（2026-11-07）

## 1. 范围与文件

本目录把本轮规格核查整理为可机器读取的数据资产，不修改 `core/`，也不把传闻写成模型事实。

- `manifest.json`：54 个型号条目。
  - 截图涉及的非 Anthropic 型号：18 条。
  - Anthropic：36 条，其中 15 条 `active`、2 条 `deprecated`、19 条 `retired`。
  - 全部合计：33 条 `active`、2 条 `deprecated`、19 条 `retired`。
- `schema.json`：JSON Schema Draft 2020-12。所有嵌套对象均使用 `additionalProperties: false`，并约束必填字段、类型和枚举。
- `README.md`：证据、来源、空值原因、命名冲突和使用边界。

数据访问日期统一为 **2026-11-07**。没有使用付费账号调用 API；实际账号可购状态、区域、限额和路由不在本清单的证明范围内。

## 2. 快速校验

在本目录执行（需要 Python 包 `jsonschema`）：

```powershell
python -c "import json,jsonschema,pathlib; p=pathlib.Path('.'); s=json.loads((p/'schema.json').read_text(encoding='utf-8')); m=json.loads((p/'manifest.json').read_text(encoding='utf-8')); jsonschema.Draft202012Validator.check_schema(s); v=jsonschema.Draft202012Validator(s,format_checker=jsonschema.FormatChecker()); v.validate(m); print('manifest valid:',len(m['models']),'models')"
```

Schema 只能验证单条结构；条目 ID 唯一性、来源引用完整性和反向测试还需执行额外检查。本目录交付时的验证结果见第 10 节。

## 3. 数据结构和空值语义

### 3.1 标识

- `entry_id` 与 `api_id`：以官方 API ID 为准。
- `official_name`：官方展示名称。
- `aliases`：已知的客户端写法、API 别名或快照别名。
- `related_model_ids`：相关但不能直接混用规格的权重库、快照或衍生型号。它不是“同义词列表”。
- `version_or_snapshot`：版本或快照标识，不保证等于 API ID。
- `lifecycle`：`active` 不等于“当前主推”；`deprecated` 表示仍可能可用但已不建议使用；`retired` 表示官方 API 已不可调用。

### 3.2 Token 限制

`context.default`、`context.max`、`context.max_input` 和 `max_output` 均为：

```json
{"value": null, "display": "1M"}
```

- `value`：只有官方明确给出整数时才填写，例如 `1048576`、`131072`。
- `display`：保留官方原始口径，例如 `1M`、`256k`、`128K`。
- 不自行把 `1M` 换算成 `1000000` 或 `1048576`，避免制造假精确。
- 两者均为 `null`：未核实或官方未公开，不能解释成 0 或“无限制”。

### 3.3 思考和工具

- `thinking.protocol_behaviors` 按协议分别记录参数名、可选档位和省略参数时的行为。
- `omission_behavior`：`on`、`off`、`always_on`、`unknown`。
- `effort_options: []`：未核实档位或不支持，不表示“可传任意值”。
- `tool_calling.dialects` 记录请求、助手工具调用和工具结果的真实字段形态。
- `computer_use.supported: null`：未核实；官方宣传“可操作电脑”不自动等于存在独立 Computer Use API。

### 3.4 价格

- 所有 `points` 都以每百万 tokens 为单位；币种在每个 `schedule` 上单独声明，不做汇率转换。
- `input/output/cache_read`：输入、输出、缓存读取。
- `explicit_cache_read`：Qwen 等显式缓存读取价；不能与隐式缓存价合并。
- `cache_writes`：5 分钟、1 小时或显式缓存创建价格。
- `cache_storage_price`：缓存存储费用，单位由 `cache_storage_unit` 声明。
- `batch_discount_multiplier`：只有官方明确公布时填写；未填写不表示没有 Batch 功能。
- `peak/off_peak/batch/flex/fast/long_context/legacy` 等价格点保留各自条件，不求平均价。

### 3.5 空值分类

每条型号的 `evidence` 都包含：

- `unpublished_fields`：公开官方资料未披露，或官方明确说明未公开。
- `unverified_fields`：本轮没有重新核验，尤其是历史排除项；不能据此断言官方从未公开。
- `inferred_fields`：推断字段。本版 **0 条包含推断字段**。
- `notes`：补充边界。

数组形式的字段路径是逻辑路径，用于说明缺失原因，不是可直接执行的 JSON Pointer。

## 4. 证据等级与字段覆盖

### 4.1 证据等级

| 等级 | 条目数 | 含义 |
|---|---:|---|
| `official_confirmed` | 54 | 条目身份、生命周期或所列规格至少有一项官方直接证据；不代表所有字段完整 |
| `multi_source` | 0 | 本版未用该等级填充额外型号 |
| `single_rumor` | 0 | 传闻没有进入型号规格表 |
| `unverifiable` | 0 | 无法核实的传闻不创建正式型号条目 |

每条型号的 `source_refs` 指向第 9 节来源表。除 tokenizer 补充来源外，所有链接访问日期均为 **2026-11-07**；第 9 节新增的 6 个 tokenizer 产物来源访问日期为 **2026-11-09**（已在来源行标注）。

### 4.2 当前字段覆盖

以下计数由当前 `manifest.json` 直接统计，分母均为 54：

| 字段或口径 | 有条目数 | 说明 |
|---|---:|---|
| provider / API ID / 版本或快照 | 54 | 全部具备 |
| 正式发布日期 | 32 | 其余保留 `null`；快照日期不冒充发布日 |
| 默认上下文 / 最大上下文 | 34 / 34 | `value` 或 `display` 至少一项非空 |
| 最大输出 | 32 | 未把 `K/k` 自行换算成整数 |
| 输入输出模态 | 34 | 历史排除项多为未重新核验 |
| 已明确的思考模式 | 33 | `thinking.mode != unknown` |
| 至少一协议有默认思考行为 | 33 | 省略参数为 on/off/always_on |
| 已明确的工具调用方言 | 34 | `tool_calling.supported = true` |
| 至少一个价格点 | 38 | 含仍列价格的 4 个退役型号 |
| 输入/输出/缓存读取完整价格点 | 38 | 不含只有部分历史价格的信息 |
| 缓存写入价格 | 24 | 限时免费但无分档的信息只写备注 |
| 明确 Batch 折扣倍率 | 26 | 未核实统一折扣的一律为 `null` |
| 训练或版本机制摘要 | 17 | Claude 训练配方未公开，不补写 |
| tokenizer 名称（或官方产物标识） / 版本 | 7 / 1 | 7 条由官方分发包或开放权重产物给出可核对标识；唯一的「版本」是 DeepSeek 分发包版本，不是词表版本；其余 47 条标「未核实」 |
| tokenizer 口径备注 | 54 | 包括 Claude 新旧 tokenizer 说明与各家族「补不上」的原因 |
| 至少一项官方未公开字段 | 28 | 常见为训练配方、发布日或协议参数；7 条 tokenizer 已由官方产物补上标识 |
| 至少一项本轮未重新核验字段 | 31 | 主要包括历史排除项与 7 条 tokenizer 的 API 服务端等价性 |
| 包含推断字段 | 0 | 未用推断值填表 |

## 5. 截图写法和官方口径的冲突

| 截图或第三方写法 | 官方口径 |
|---|---|
| `DeepSeek-V4.1-Flash`、顶部“1017版本” | 正式版本为 **DeepSeek-V4.1-Flash-1017**；推荐 API ID 是 `deepseek-flash`。`deepseek-v4-flash` 和 `deepseek-v4-flash-vision-exp` 是仍接受的旧 API 名，但由当前版本服务。 |
| 第三方截图中的 `DeepSeek-Flash` | 不是另一正式模型；对应 API 别名 `deepseek-flash`，当前指向 V4.1-Flash-1017。 |
| `DeepSeek-V4-Pro` | 正式版本为 **DeepSeek-V4-Pro-0813**，API ID 为 `deepseek-v4-pro`。 |
| `Kimi-K3.1-Pro`、`Kimi-K3` | 官方展示名使用空格：Kimi K3.1 Pro、Kimi K3；API ID 使用连字符。 |
| `Seed-2.1-Pro-0915` | 对应 `doubao-seed-2-1-pro-260915`。`260915` 是版本标识；未找到独立日级发布通告，因此 `release_date = null`。 |
| `Seed-Evolving` | 是官方名称和统一滚动 API ID；不表示模型在用户会话内自主重训权重。 |
| `GLM-5.3-FlashX` | 是独立官方 API 和计费型号，不是客户端速度开关；确切发布日未公开。 |
| `Step-5-Preview` | 官方展示名为 Step 5 Preview，API ID 为 `step-5-preview`。 |
| `Qwen3.8-Max` | 当前 `qwen3.8-max` 别名指向 `qwen3.8-max-0902`；另有日期快照别名 `qwen3.8-max-2026-09-02`。 |

## 6. 不能混用的四种口径

### 6.1 API ID 与版本名

API ID 是请求时使用的标识，版本名或快照是模型发布/固定版本标识。二者可能相同，也可能不同：

- `deepseek-flash` → 当前 DeepSeek-V4.1-Flash-1017。
- `qwen3.8-max` → 当前 qwen3.8-max-0902 快照。
- `doubao-seed-evolving` → 服务端滚动升级，没有固定快照承诺。
- Claude 4.5 的日期型 ID 是固定快照；别名可能指向其他快照，不能自行假定永远固定。

### 6.2 API 版与开源权重版

相关权重 ID 放在 `related_model_ids`，不当作 API 别名，也不继承 API 规格。

- `qwen3.8-max` API：1M、多模态、混合思考。
- `Qwen/Qwen3.8-2.4T-A95B`：纯文本、只能思考、原生 262,144，可扩至 1,010,000。
- `qwen3.8-flash` 生产 API 默认 1M；`Qwen/Qwen3.8-Flash-Next` 权重原生 262,144、YaRN 扩至 1M。

### 6.3 客户端“更大上下文（Max）”

截图只证明客户端展示“开启后扩展至 1M”。其技术实现未公开，无法判断是原生长上下文、YaRN、切换版本、检索、压缩还是组合机制。因此：

- 不创建 `client_max = 1M` 来覆盖官方模型上下文字段。
- 不把客户端开关解释成模型固定能力。
- 不把不同模型的“默认/扩展”写成统一规则。

### 6.4 积分倍率与上游 API 价格

客户端积分倍率、会员折扣、闲时折扣和上游 API token 价格属于不同计费层。公开客户端价格页没有给出二者换算公式。本清单只保存官方模型 API 价格，不把截图倍率换算成美元或人民币。

## 7. 官方未公开与本轮未核验的重点

| 范围 | 字段及原因 |
|---|---|
| 全部当前条目 | API 文档普遍未公开 tokenizer 名称与版本；7 条可由官方分发包/开放权重产物给出可核对标识（写入 `tokenizer.name`），其余 47 条标「未核实」并逐家族写明原因；不以本地 tokenizer 推算服务端计费。 |
| Claude Active 及 Sonnet 4.5 | 逐款可复现训练配方未公开，`training.summary = null`；只保留官方场景定位。 |
| GLM-5.3-FlashX | 确切发布日、独立训练说明、独立权重及 Responses/Anthropic 逐款协议支持未公开或未核得。 |
| Seed-2.1-Pro-0915 | 日级发布公告未检得；只有版本标识和模型详情。 |
| Seed-Evolving | 独立训练配方、Batch/Flex 价格未公开。滚动升级机制有官方说明，不能与训练配方混为一谈。 |
| Step 5 Preview | 官方推荐 medium，但未明确省略参数时的默认档和开关行为。 |
| MiniMax M3.1 Flash | 完整预训练/RL 配方、缓存写入价格未公开。 |
| Qwen API 型号 | Anthropic 协议的 effort 参数名未逐项核实；Batch 功能存在，但未核到统一折扣。 |
| DeepSeek API 型号 | Responses 省略参数时的思考行为本轮未核实，已标 `unknown`。 |
| 历史 Claude 排除项 | 生命周期为官方确认；除当前价格页仍列的价格外，多数历史规格本轮未重新核验，放在 `unverified_fields`。 |

## 8. Claude 排除项完整清单

以下条目保留在 `manifest.json` 是为了防止误接入，不是当前推荐型号。

| API ID | 状态 | Deprecated 日期 | 退役日期 | 官方建议替代 |
|---|---|---|---|---|
| `claude-mythos-preview` | deprecated | 2026-06-09 | 待公告，故为 `null` | `null` |
| `claude-sonnet-4-5-20250929` | deprecated | 2026-09-30 | 2026-11-30 | `claude-sonnet-5-5` |
| `claude-opus-4-1-20250805` | retired | 2026-06-05 | 2026-08-05 | `claude-opus-4-8` |
| `claude-opus-4-20250514` | retired | 2026-04-14 | 2026-06-15 | `claude-opus-4-8` |
| `claude-sonnet-4-20250514` | retired | 2026-04-14 | 2026-06-15 | `claude-sonnet-5-5` |
| `claude-3-7-sonnet-20250219` | retired | 2025-10-28 | 2026-02-19 | `claude-sonnet-5-5` |
| `claude-3-5-haiku-20241022` | retired | 2025-12-19 | 2026-02-19 | `claude-haiku-4-5-20251001` |
| `claude-3-haiku-20240307` | retired | 2026-02-19 | 2026-04-20 | `claude-haiku-4-5-20251001` |
| `claude-3-5-sonnet-20240620` | retired | 2025-08-13 | 2025-10-28 | `claude-sonnet-5-5` |
| `claude-3-5-sonnet-20241022` | retired | 2025-08-13 | 2025-10-28 | `claude-sonnet-5-5` |
| `claude-3-opus-20240229` | retired | 2025-06-30 | 2026-01-05 | `claude-opus-4-8` |
| `claude-2.0` | retired | 2025-01-21 | 2025-07-21 | `claude-opus-4-8` |
| `claude-2.1` | retired | 2025-01-21 | 2025-07-21 | `claude-opus-4-8` |
| `claude-3-sonnet-20240229` | retired | 2025-01-21 | 2025-07-21 | `claude-sonnet-5-5` |
| `claude-1.0` | retired | 2024-09-04 | 2024-11-06 | `claude-haiku-4-5-20251001` |
| `claude-1.1` | retired | 2024-09-04 | 2024-11-06 | `claude-haiku-4-5-20251001` |
| `claude-1.2` | retired | 2024-09-04 | 2024-11-06 | `claude-haiku-4-5-20251001` |
| `claude-1.3` | retired | 2024-09-04 | 2024-11-06 | `claude-haiku-4-5-20251001` |
| `claude-instant-1.0` | retired | 2024-09-04 | 2024-11-06 | `claude-haiku-4-5-20251001` |
| `claude-instant-1.1` | retired | 2024-09-04 | 2024-11-06 | `claude-haiku-4-5-20251001` |
| `claude-instant-1.2` | retired | 2024-09-04 | 2024-11-06 | `claude-haiku-4-5-20251001` |

## 9. 官方来源索引

以下来源访问日期均为 **2026-11-07**。页面没有统一发布日期时标为“动态文档页”。每个型号条目通过 `evidence.source_refs` 引用本表。

### 9.1 DeepSeek、Kimi、MiMo、MiniMax

| source_ref | 来源与发布/更新日期 |
|---|---|
| `deepseek_pricing` | [DeepSeek Models & Pricing](https://api-docs.deepseek.com/quick_start/pricing)，动态文档页 |
| `deepseek_1017` | [DeepSeek-V4.1-Flash-1017 发布页](https://api-docs.deepseek.com/news/news261017/)，2026-10-17 |
| `deepseek_thinking` | [DeepSeek Thinking Mode](https://api-docs.deepseek.com/guides/thinking_mode)，动态文档页 |
| `deepseek_pro_card` | [DeepSeek-V4-Pro-0813 模型卡](https://huggingface.co/deepseek-ai/DeepSeek-V4-Pro-0813)，2026-08-13 |
| `kimi_release_index` | [Moonshot 官方研究索引](https://www.moonshot.cn/)，K3.1 Pro 为 2026-10-24、K3 为 2026-07-16 |
| `kimi_k31_guide` | [Kimi K3.1 Pro API 指南](https://platform.kimi.com/docs/guide/kimi-k3-1-pro-quickstart)，动态文档页 |
| `kimi_k3_guide` | [Kimi K3 API 指南](https://platform.kimi.com/docs/guide/kimi-k3-quickstart)，动态文档页 |
| `kimi_pricing` | [Kimi Model Inference Pricing](https://platform.kimi.ai/docs/pricing/chat)，动态定价页 |
| `mimo_release` | [Introducing MiMo-V2.6 series](https://mimo.xiaomi.com/mimo-v2-6)，2026-09-22 |
| `mimo_api` | [MiMo OpenAI Chat Completions API](https://mimo.mi.com/docs/zh-CN/api/chat/openai-api)，动态文档页 |
| `mimo_responses` | [MiMo Responses API](https://mimo.mi.com/docs/zh-CN/api/chat/responses)，动态文档页 |
| `mimo_pricing` | [MiMo API 定价](https://mimo.mi.com/docs/zh-CN/price/pay-as-you-go)，更新 2026-10-20 |
| `mimo_report` | [MiMo-V2.6 技术报告](https://arxiv.org/abs/2610.11959)，2026-10-08 |
| `deepseek_tokenizer_pkg` | [deepseek-tokenizer 0.3.0（PyPI）](https://pypi.org/project/deepseek-tokenizer/)，数据核验 2026-06-28，访问 2026-11-09 |
| `kimi_k3_weights` | [moonshotai/Kimi-K3 开放权重](https://huggingface.co/moonshotai/Kimi-K3)，更新 2026-09-02，访问 2026-11-09 |
| `kimi_k31_weights` | [moonshotai/Kimi-K3.1-Pro 开放权重](https://huggingface.co/moonshotai/Kimi-K3.1-Pro)，访问 2026-11-09 |
| `mimo_models_api` | [Xiaomi MiMo 模型列表 API](https://platform.xiaomimimo.com/api/v1/models)，动态 API 页，访问 2026-11-09 |
| `minimax_m31_blog` | [MiniMax M3.1 Flash 发布](https://www.minimaxi.com/blog/minimax-m31f)，2026-10-19 |
| `minimax_m3_blog` | [MiniMax M3 发布](https://www.minimaxi.com/blog/minimax-m3)，2026-06-01 |
| `minimax_text` | [MiniMax Text Generation](https://platform.minimax.io/docs/guides/text-generation)，动态文档页 |
| `minimax_pricing` | [MiniMax Pricing](https://platform.minimax.io/docs/guides/pricing-paygo)，动态定价页 |

### 9.2 Seed、Step、GLM、Qwen

| source_ref | 来源与发布/更新日期 |
|---|---|
| `seed_blog` | [Seed2.1 正式发布](https://seed.bytedance.com/zh/blog/seed2-1-officially-released-advancing-ai-productivity)，2026-06-23 |
| `seed_pro` | [Doubao-Seed-2.1-Pro 模型详情](https://ark.volcengine.com/region:cn-beijing/model/detail?name=doubao-seed-2-1-pro)，动态文档页 |
| `seed_turbo` | [Doubao-Seed-2.1-Turbo 模型详情](https://ark.volcengine.com/region:cn-beijing/model/detail?name=doubao-seed-2-1-turbo)，动态文档页 |
| `seed_evolving` | [Seed-Evolving 模型页](https://docs.volcengine.com/docs/ark/latest-model?lang=zh)，更新 2026-11-05 |
| `seed_code` | [Doubao-Seed-Code 模型页](https://www.volcengine.com/docs/82379/1949118?lang=zh)，首次发布 2025-11-11 |
| `seed_pricing` | [火山方舟模型价格](https://ai.volcengine.com/docs/ark-aihub/2646927?lang=zh)，动态定价页 |
| `step_model` | [Step 5 Preview 模型文档](https://platform.stepfun.com/docs/zh/guides/models/step-5-preview)，动态文档页 |
| `step_release` | [Step 5 Preview 发布页](https://www.stepfun.com/news/step-5-preview)，2026-09-20 |
| `step_training` | [Inside Step 5 Preview: Architecture and Training](https://platform.stepfun.ai/blog/inside-step-5-preview)，2026-10-15 |
| `step_pricing` | [StepFun API 定价](https://platform.stepfun.com/docs/zh/guides/pricing/details)，含 2026-10-14 调价规则 |
| `step_tools` | [StepFun 工具调用](https://platform.stepfun.com/docs/zh/api-reference/tool-call)，动态文档页 |
| `glm_releases` | [Z.AI New Released](https://docs.z.ai/release-notes/new-released)，GLM-5.3 为 2026-08-18、Flash 为 2026-08-26 |
| `glm_53` | [GLM-5.3 文档](https://docs.z.ai/guides/llm/glm-5.3)，动态文档页 |
| `glm_flash` | [GLM-5.3-Flash/FlashX 文档](https://docs.z.ai/guides/vlm/glm-5.3-flash)，动态文档页 |
| `glm_pricing` | [Z.AI Pricing](https://docs.z.ai/guides/overview/pricing)，动态定价页 |
| `glm_53_weights` | [zai-org/GLM-5.3 开放权重](https://huggingface.co/zai-org/GLM-5.3)，更新 2026-09-04，访问 2026-11-09 |
| `glm_53_flash_weights` | [zai-org/GLM-5.3-Flash 开放权重](https://huggingface.co/zai-org/GLM-5.3-Flash)，访问 2026-11-09 |
| `qwen_max_blog` | [Qwen3.8-Max 发布博客](https://qwen.ai/blog?id=qwen3.8)，2026-08-03 |
| `qwen_max_update` | [Qwen3.8-Max-0902 升级通知](https://docs.qwencloud.com/changelog/model-updates/qwen3.8-max-upgrade)，快照日 2026-09-02、切换日 2026-09-05 |
| `qwen_max_model` | [Qwen3.8-Max API 规格与价格](https://www.qwencloud.com/models/qwen3.8-max)，页面更新 2026-08-02 |
| `qwen_max_weights` | [Qwen3.8-2.4T-A95B 模型卡](https://huggingface.co/Qwen/Qwen3.8-2.4T-A95B)，官方权重页 |
| `qwen_flash_next_blog` | [Qwen3.8-Flash-Next 发布博客](https://qwen.ai/blog?id=qwen3.8-flash-next)，2026-08-26 |
| `qwen_flash_model` | [Qwen3.8-Flash API 规格与价格](https://www.qwencloud.com/models/qwen3.8-flash)，页面更新 2026-08-25 |
| `qwen_thinking` | [QwenCloud Thinking](https://docs.qwencloud.com/developer-guides/text-generation/thinking)，动态文档页 |

### 9.3 Claude

| source_ref | 来源 |
|---|---|
| `claude_models` | [Claude Models overview](https://platform.claude.com/docs/en/models/overview)，当前主推四款及核心规格 |
| `claude_model_pages` | 下方逐款官方模型页，提供发布日期和定位 |
| `claude_pricing` | [Claude Pricing](https://platform.claude.com/docs/en/about-claude/pricing)，价格、缓存、Batch、区域和 tokenizer 说明 |
| `claude_lifecycle` | [Model deprecations](https://platform.claude.com/docs/en/about-claude/model-deprecations)，Active/Deprecated/Retired 完整生命周期 |
| `claude_thinking` | [Claude Thinking](https://platform.claude.com/docs/en/build-with-claude/thinking)，思考类型和协议行为 |
| `claude_effort` | [Claude Effort](https://platform.claude.com/docs/en/build-with-claude/effort)，effort 档位和默认值 |
| `claude_computer` | [Computer use tool](https://platform.claude.com/docs/en/agents-and-tools/tool-use/computer-use-tool)，工具版本、沙箱和 Managed Agents 限制 |

`claude_model_pages` 包含：

- [Fable 5.1](https://platform.claude.com/docs/en/models/fable-5-1/overview)、[Mythos 5.1](https://platform.claude.com/docs/en/models/mythos-5-1/overview)、[Fable 5](https://platform.claude.com/docs/en/models/fable-5/overview)、[Mythos 5](https://platform.claude.com/docs/en/models/mythos-5/overview)。
- [Opus 5.5](https://platform.claude.com/docs/en/models/opus-5-5/overview)、[Opus 5](https://platform.claude.com/docs/en/models/opus-5/overview)、[Opus 4.8](https://platform.claude.com/docs/en/models/opus-4-8/overview)、[Opus 4.7](https://platform.claude.com/docs/en/models/opus-4-7/overview)、[Opus 4.6](https://platform.claude.com/docs/en/models/opus-4-6/overview)、[Opus 4.5](https://platform.claude.com/docs/en/models/opus-4-5/overview)。
- [Sonnet 5.5](https://platform.claude.com/docs/en/models/sonnet-5-5/overview)、[Sonnet 5](https://platform.claude.com/docs/en/models/sonnet-5/overview)、[Sonnet 4.6](https://platform.claude.com/docs/en/models/sonnet-4-6/overview)、[Sonnet 4.5](https://platform.claude.com/docs/en/models/sonnet-4-5/overview)。
- [Haiku 5.5](https://platform.claude.com/docs/en/models/haiku-5-5/overview)、[Haiku 4.5](https://platform.claude.com/docs/en/models/haiku-4-5/overview)。

## 10. 交付验证记录

2026-11-07 使用 Python 3.14.0、`jsonschema` 4.26.0 实测：

- Schema 自身合法，`manifest_errors = 0`。
- 54 个 `entry_id` 全部唯一，且均与对应 `api_id` 一致。
- 46 个 `source_refs` 均能在本 README 找到来源记录，`missing_source_docs = []`。
- 五组反向用例均被拒绝：缺少必填字段、字段类型错误、枚举越界、额外未声明字段、非法日期。
- 生命周期计数为 33 Active / 2 Deprecated / 19 Retired；Anthropic 为 15 Active / 2 Deprecated / 19 Retired。
- 覆盖统计与第 4.2 节一致：34 条含官方未公开项，27 条含本轮未重新核验项，0 条含推断字段。
- 目录内只有 `manifest.json`、`schema.json`、`README.md` 三个交付文件。

2026-11-09 实测补充（tokenizer 补全）：

- 7 条 tokenizer 由官方产物给出可核对标识并移除 `tokenizer.name/version` 的「未公开」标记；新增 6 个 `source_refs`（`deepseek_tokenizer_pkg` / `kimi_k3_weights` / `kimi_k31_weights` / `mimo_models_api` / `glm_53_weights` / `glm_53_flash_weights`），总数 46 → 52。
- 覆盖统计更新为：28 条含官方未公开项（原 34，7 条 tokenizer 字段已补上）、31 条含本轮未重新核验项（原 27，含 7 条新增 `tokenizer.api_serving_equivalence`）。
- 余下 47 条 tokenizer 标「未核实」；各家族原因记录在条目 notes 与第 7 节，未用本地 tokenizer 推算官方计费口径（见第 4.2 节与第 7 节）。

验证范围只覆盖这三份数据/文档；未运行全仓 Rust、Web、Python 或桌面端测试，避免清理和构建步骤与当前并发工作区互相干扰。
