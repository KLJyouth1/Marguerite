# omnipilot — 决策能力层与互补学习系统（Python 训练侧）

> 落地《多模态模型训练改进与优化》阶段 0 方案：Choice / Noul / Score 决策契约 +
> 可插拔后端 + 决策评测台 + 互补学习系统。接口为 Marguerite 消费预留。

## 结构

```
omnipilot/
├── decision/            # 决策层
│   ├── schema.py        #   Choice/Noul/Score 契约；build_prompt（训练/推理同构唯一来源）
│   ├── engine.py        #   LetterLogitBackend（Ollama prefill-only 概率 + 诚实诊断）
│   │                    #   HeuristicBackend（基线）；DecisionEngine 门面（缺失→None 安全回退）
│   ├── active.py        #   主动求知：不确定→查记忆→检索→闸门校验→入库→再决策
│   └── external_search.py#  外部检索契约（可注入，测试不发真实请求）
├── knowledge/
│   └── store.py         # 快层外部记忆：抗幻觉闸门（无出处/内容过短/数值无证据 → 拒绝入库）
├── train/
│   ├── decision_data.py # 数据管线：10 任务族；Noul 均衡配额 48.4% true；去污染切分
│   └── online.py        # 慢层在线增量 LoRA：强制回放防遗忘；版本化目录可回滚
├── eval/
│   └── decision_eval.py # 评测台：均衡准确率 + 多数类基线 + 退化检测 + 预测分布 + A/B
├── agent/
│   └── router.py        # heuristic/decision/hybrid 三级路由；决策不可信时安全回退
├── runtime/
│   └── llm.py           # Ollama logprobs 客户端（num_predict>=2 硬闸门）
└── tests/               # 离线单测（无 GPU / 无网络；正式验证走统一门禁）
```

## 已钉死的事实（违反即 bug）

1. `num_predict=1` 会让 Ollama 丢 logprobs → 客户端强制 `>=2` 并显式报错。
2. 思考型模型首 token 是推理词（`We`/`First`）→ `letter_ok=False`，诚实报失败。
3. 未按字母约定训练的模型首 token 是候选原文 → 同样 `letter_ok=False`，
   绝不按字母硬匹配后假装成功。
4. Score 判分取 argmax 等级精确匹配，不得换算浮点期望值。
5. 只看 accuracy 会被退化答案欺骗（恒答多数类）→ 结论必须给
   `balanced_accuracy` + `majority_baseline` + 退化标记。

## Marguerite 消费接口（预留）

- 路由结果序列化：`agent.router.to_rpc_payload(result)` → 纯 JSON
  （domain / source / probabilities / diagnostics），可直接放进网关 RPC 响应。
- 决策契约：`decision.schema.DecisionRequest/DecisionResponse` 字段形状对齐
  官方 Jev `example_request.json`，将来换成官方模型或经网关代理时调用方零改动。
- 预留接入点：`core/src/model/router.rs` 的档位治理（`chain_for_call` /
  `tier_governance`）已在 Rust 侧实现；决策层可作为 `ModelSelector` 候选链的
  端侧补充信号接入。

## 快速使用

```python
from omnipilot.decision.schema import DecisionRequest
from omnipilot.decision.engine import DecisionEngine, LetterLogitBackend
from omnipilot.runtime.llm import OllamaClient
from omnipilot.agent.router import DomainRouter, RouteMode

engine = DecisionEngine(LetterLogitBackend(OllamaClient(), model="omnipilot16"))
router = DomainRouter(engine=engine)
result = router.route("帮我剪辑这段视频", mode=RouteMode.HYBRID)
# 决策层缺失/不可信时 result.source == "heuristic"；两级都失败时 result is None
```

## 测试

离线单测位于 `omnipilot/tests/`。**完成声明以仓库统一门禁
（`bash scripts/verify.sh`）为准**；本目录的开发期冒烟见
`experiments/decision/README.md` §5。
