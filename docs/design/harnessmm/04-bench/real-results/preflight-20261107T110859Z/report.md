# 模型接入前回环预检 · preflight-20261107T110859Z

> 真实网关与产品代码，fake provider 仅在 127.0.0.1；未使用真实凭证或外部网络。usage 数字为人工构造，不是模型成本，不进入 13 条基线。

| 探针 | 结果 | 证据 |
|---|---|---|
| 假 key 401 | PASS | 请求数=1；fake key 到达=True；终态=session.event.error |
| 流式 TTFT | PASS | TTFT=532.893ms；采集点=adapter: chat.send call start -> first session.event.text_delta with non-empty text |
| usage 落库 | PASS | 行={"session": "preflight-stream-1794049740202", "model": "scripted-no-model", "prompt_tokens": 11, "completion_tokens": 7, "total_tokens": 18}；来源=usage.db |
