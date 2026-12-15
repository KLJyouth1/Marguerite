# 智谱免费顾问模型（GLM-4-Flash 系）服务器注册 Runbook

- 日期：2026-12-10
- 范围：生产服务器 `/opt/marguerite-server` 上的超脑自定义模型注册与顾问模式配置。
  本地仓库侧改动（厂商预设表、注册校验、顾问重试/降级、离线桩测试）已完成并通过
  `python -m pytest app/superbrain/tests -q`（51 passed）。
- 依据：`free-model-advisor-plan-2026-12-10.md` §1.3（接入值）、§2（接口核查）。

## 0. 密钥纪律（先读）

- 智谱 API Key 只在注册/轮换那**一次** curl 请求体里出现（下文占位符
  `<ZHIPU_KEY>`），由服务端 `sealer`（`app.gateway.secrets.seal`，GW_SECRET_KEY
  信封加密）当场密封落库；**绝不**写进仓库文件、shell 历史脚本、日志、截图或汇报。
- API 响应只回显掩码引用（`••••` + 后 4 位），密封串与明文密钥永不返回。
- 执行前把含真实 Key 的命令跑完后，建议 `history -c` 或改用环境变量临时承载，
  避免明文留在 `~/.bash_history`。
- Key 由 Noah 本人在智谱开放平台创建并输入；本文档不记录任何真实值。

## 1. 前置条件（服务器上逐项确认）

1. 路由已挂载：`GET /api/superbrain/models` 返回 200/401（401=已挂载未登录，属正常）。
   若 404，说明 `main.py` 未 include `superbrain_models_router`，先补挂载。
2. `GW_SECRET_KEY` 已配且 ≥16 字符（`server/.env`）。未配时 `vault` 注册会 503
   `GW_SECRET_KEY_MISSING`，本步必须先过。
3. 管理员凭据：Bearer token（`Authorization: Bearer <ADMIN_TOKEN>`）。若用后台
   session，则写操作还须带 `X-Admin-CSRF` 头。
4. 下文以服务器本机 `http://127.0.0.1:18800` 为例；走公网改用
   `https://marguerite.gxggm.com`（需确认 nginx 已代理 `/api/superbrain/` 前缀）。

## 2. 注册主力模型 glm-4-flash

接入值（官方核实，OpenAI 兼容 `POST /chat/completions`，Bearer 认证）：

| 字段 | 值 |
|---|---|
| base_url | `https://open.bigmodel.cn/api/paas/v4` |
| model_name | `glm-4-flash` |
| protocol | `openai-compatible` |
| provider | `zhipu` |

```bash
curl -sS -X POST 'http://127.0.0.1:18800/api/superbrain/models' \
  -H "Authorization: Bearer <ADMIN_TOKEN>" \
  -H 'Content-Type: application/json' \
  -d '{
    "id": "glm4f",
    "name": "智谱 GLM-4-Flash（主力/兜底）",
    "provider": "zhipu",
    "protocol": "openai-compatible",
    "base_url": "https://open.bigmodel.cn/api/paas/v4",
    "model_name": "glm-4-flash",
    "purpose_tags": ["primary", "advisor-fallback"],
    "credential_kind": "vault",
    "credential_secret": "<ZHIPU_KEY>",
    "monthly_call_limit": 0
  }'
```

期望：`201`，响应 `credential_ref` 为 `••••` 掩码，无密钥明文。
`monthly_call_limit: 0` = 无上限（Noah 2026-12-08 已定默认）。

## 3. 注册顾问模型 glm-4.5-flash

```bash
curl -sS -X POST 'http://127.0.0.1:18800/api/superbrain/models' \
  -H "Authorization: Bearer <ADMIN_TOKEN>" \
  -H 'Content-Type: application/json' \
  -d '{
    "id": "glm45f",
    "name": "智谱 GLM-4.5-Flash（顾问深度复核）",
    "provider": "zhipu",
    "protocol": "openai-compatible",
    "base_url": "https://open.bigmodel.cn/api/paas/v4",
    "model_name": "glm-4.5-flash",
    "purpose_tags": ["advisor"],
    "credential_kind": "vault",
    "credential_secret": "<ZHIPU_KEY>",
    "monthly_call_limit": 0
  }'
```

期望：`201`。两个模型可共用同一个智谱 Key（同一账号）；Key 仍只走本请求体密封。

**坑（注册校验已在代码里拦死）**：`glm-4-flashx` 名字像 Flash 但**不是免费模型**
（调用返回余额不足），provider 为 zhipu 时注册会 422 `MODEL_INVALID`，不要填。
智谱 `/models` 接口列不出免费模型，免费 ID 以官方《模型概览》为准
（仓库侧 `models.py:PROVIDER_PRESETS` 已登记 `glm-4-flash` /
`glm-4-flash-250414` / `glm-4.5-flash` / `glm-4.7-flash`）。

## 4. 切换生效模型 + 配置顾问模式

```bash
# 主力设为生效模型（记审计事件）
curl -sS -X POST 'http://127.0.0.1:18800/api/superbrain/models/glm4f/activate' \
  -H "Authorization: Bearer <ADMIN_TOKEN>"

# 顾问模式：主力 glm4f + 顾问 glm45f，默认只对 high_risk / high_cost 双跑
curl -sS -X PUT 'http://127.0.0.1:18800/api/superbrain/models/advisor/config' \
  -H "Authorization: Bearer <ADMIN_TOKEN>" \
  -H 'Content-Type: application/json' \
  -d '{
    "primary_model_id": "glm4f",
    "advisor_model_id": "glm45f",
    "enabled": true,
    "task_types": ["high_risk", "high_cost"]
  }'
```

期望：activate 返回 200；config 返回 200 且回显两 id 与 task_types。
两模型不能是同一个 id（422）。扩 `task_types`（如加 `general`）= 对该类型
双倍调用费用，须 Noah 定。

## 5. 验证清单（按顺序）

1. `GET /api/superbrain/models` → 两个模型都在，`credential_ref` 为掩码，
   响应体不含密钥明文与密封串。
2. `GET /api/superbrain/models/active` → 返回 `glm4f`。
3. `GET /api/superbrain/models/glm4f/budget` 与 `.../glm45f/budget` →
   `period` 为当前 UTC 自然月，`calls.unlimited=true`。
4. `GET /api/superbrain/models/advisor/config` → 200，两 id 正确。
5. 冒烟（**会真实计费**，各一次）：
   ```bash
   curl -sS -X POST 'http://127.0.0.1:18800/api/superbrain/models/advisor/review' \
     -H "Authorization: Bearer <ADMIN_TOKEN>" \
     -H 'Content-Type: application/json' \
     -d '{"task_type": "high_risk", "draft": "测试草稿：重启 nginx 前先备份配置"}'
   ```
   期望 201、`advisor_invoked=true`、`verdict ∈ {agree, amend, reject}`。
   - 返回 501 `ADVISOR_CALL_NOT_WIRED`：真实模型调用未接线
     （`app.state.superbrain_model_caller` 未注入），不是模型不通，先补接线。
   - `verdict=unparsed`：顾问回了但解析不出明确意见——**绝不默认通过**，
     由 Noah 人工判读后终裁。
6. 终裁：`POST /api/superbrain/models/advisor/review/{review_id}/decide`
   （`decision` ∈ `accept_draft|accept_advisor|reject_both|custom`），
   重复终裁应被拒。
7. 重启后端服务后重复 1、4 → 确认持久化已接线（丢失 = `main.py` 未做
   snapshot 落盘/恢复，见调研计划 §2.6 步骤 3）。

## 6. 调用侧注意（部署方 caller 接线时）

仓库侧 `advisor.py` 已内置：429/超时指数退避重试（默认 4 次尝试，1s→2s→4s…
封顶 30s）、`glm-4.5-flash` 连续失败后**串行**降级 `glm-4-flash`（须两模型
都已注册，即本 runbook 第 2、3 步）、非 429/超时错误立即上抛。接线方注入的
`superbrain_model_caller` 需负责：

- 用 `app.gateway.secrets.open_sealed` 解封 `sealed_credential` 后按 Bearer 认证调用；
- `glm-4.5-flash` 的 `max_tokens` 给足 **≥2048**（思考内容会吃光小额度导致正文为空）、
  请求超时放宽到 **60–120s**（参考值在 `models.py:PROVIDER_PRESETS[*].call_hints`）；
- 限速异常尽量以带 `status_code=429` 属性或 `TimeoutError` 的异常抛出，
  以便 `is_retryable_call_error` 正确识别重试；
- 顾问复核保持串行，不要并行发多个顾问请求（免费档并发限额未公布）。

## 7. 轮换 / 回滚

- 轮换 Key：`PATCH /api/superbrain/models/{id}` 传新 `credential_secret`
  （重新密封，旧串直接替换）。
- 删除：生效模型须先切换再删（否则 409 `MODEL_ACTIVE`）。
- 停用顾问：`PUT .../advisor/config` 传 `"enabled": false`（模型注册保留）。
