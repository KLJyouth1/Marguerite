"""omnipilot：决策能力层与互补学习系统（Python 训练侧）。

结构（对应《多模态模型训练改进与优化》阶段 0 方案）：

- ``decision/``   Choice / Noul / Score 契约 + 可插拔后端 + 主动求知回路
- ``knowledge/``  快层：外部记忆（抗幻觉闸门：无出处不入库）
- ``train/``      决策数据管线 + 慢层：在线增量 LoRA（回放防遗忘）
- ``eval/``       决策评测台（均衡准确率 + 多数类基线 + 退化检测）
- ``agent/``      heuristic / decision / hybrid 三级路由，模型缺失时安全回退
- ``runtime/``    Ollama logprobs 客户端（决策层唯一底层依赖）

接口为 Marguerite 消费预留：见 ``agent.router.to_rpc_payload``。
"""

__all__ = ["decision", "knowledge", "train", "eval", "agent", "runtime"]
