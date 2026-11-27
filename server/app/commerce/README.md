# Commerce（对外售卖层）

把网关的"上游渠道"包装成可对客户直接售卖的自有商品：模型身份、订阅档位、权益矩阵、
Token 包与发放记录。与 `license_tiers`（授权档位）正交：授权管能不能用，本模块管云端的量与价。

## 数据表（migrations/001_storefront.sql）

| 表 | 作用 |
| --- | --- |
| `sf_models` | 对外模型身份：ID、展示名、版本、阶段、上下文、目录价、上下架 |
| `sf_model_aliases` | 别名 → 对外模型 ID（`gpt-4o` 等旧名可直接映射） |
| `sf_plans` | 订阅档位：月/年价、额度、RPM、并发、席位、密钥上限、可用模型 |
| `sf_rights` | 权益字典，`key` 与工作台入口一一对应（如 `workbench.kb`） |
| `sf_plan_rights` | 档位 × 权益 |
| `sf_token_packs` | Token 商品：基础量 + 赠送量、售价、有效期、适用范围 |
| `sf_pack_orders` | 发放流水，`idempotency_key` 唯一 |
| `sf_audit` | 后台操作审计 |

迁移幂等，首次启动自动写入 5 档套餐、21 条权益、5 个模型、5 个 Token 包。
官网 `website/pro-catalog.json` 是同一份目录的静态兜底，两边数值需保持一致。

## 公开接口（无需鉴权）

- `GET /api/store/catalog`：模型 + 套餐 + 权益 + Token 包 + vendor，官网一次拉全
- `GET /api/store/models`：仅模型目录
- `GET /api/store/token-packs`：仅 Token 商品

公开响应不包含渠道、上游模型名、成本价。

## 管理接口（`Authorization: Bearer <ADMIN_TOKEN>`）

前缀 `/api/commerce/admin`：`overview`、`models`（增改/上下架/别名/从渠道同步）、
`rights`、`plans`（改价改权益）、`packs`（增改/发放）、`orders`、`audit`。

发放 Token 包要求组织存在当期 `mt_quota_balances`（`unit='token'`），否则返回
409 `QUOTA_PERIOD_MISSING`；同一 `idempotency_key` 重复调用返回 `duplicate: true` 并回带当前额度。

后台页面：`/store-admin/`（Token 输入后连接，前端只持有管理员 Token）。

## 网关身份注入

- `/v1/models` 只列 `sf_models` 中已发布的身份，不返回上游模型名。
- 回包 `model`、`system_fingerprint` 改写为目录里的对外身份；流式 SSE 同样处理。
- 响应头附带 `X-Marguerite-Request-Id` 等品牌身份头。
- 真实上游只留在 `gw_usage` 等内部表，便于对账与排障。
- 设置 `MGW_EXPOSE_UPSTREAM=1` 可恢复在 `/v1/models` 暴露上游（仅限内网排障）。

## 计价

`sf_models` 的目录价 > 0 时覆盖渠道计价，即"零售价"；填 0 则沿用渠道配置。
金额一律用最小货币单位（分）与 micros/Mtok 表示，前端只做展示换算。

## 测试

```bash
cd server
.venv/Scripts/python -m pytest tests/test_commerce_store.py tests/gateway -q
```
