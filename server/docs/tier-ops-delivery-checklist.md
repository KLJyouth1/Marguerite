# 档位级运营能力交付清单（2026-11-14）

范围：`server/` 与后台管理前端（`server/app/admin_static/`）。未改 `website/`、`webui/`，未 commit。

结论先说：**档位发卡节奏、额度重置周期、设备上限与超限处置、群体发卡批次/幂等/重试/记录、充值送叠加与单用户上限，均已端到端生效**（配置 → 真实表 → 裁决 → 后台可读写 → 测试可复现）。仍有明确边界，列在「未做 / 仅部分」。

---

## 一、已端到端生效

| 能力 | 配置入口 | 真实生效位置 | 证据 |
| --- | --- | --- | --- |
| 每档位每次发多少张重置卡 | 后台「档位权益」→ `monthly_reset_cards` | 支付发卡 `rewards.grant_plan_rewards`；周期发卡 `rewards.grant_period_cards` | `tests/test_admin_ops.py::test_paid_plan_grants_monthly_stars_and_reset_cards` |
| 发放周期：自然日/周/月/季/年 | `reset_card_period` + `reset_card_interval`（每 N 个周期） | `rewards.plan_period_key` / `period_bounds_for` | `tests/test_tier_ops.py::test_period_grant_supports_interval_and_rolling_window` |
| 发放周期：滑动窗口 | `reset_card_period='rolling'`，`reset_card_interval=窗口天数` | 窗口锚点取组织首次获得该档位权益时间（`rewards._org_anchor_ms`） | 同上 |
| 同周期不重复发 | 无需配置，周期键 + 唯一约束 + 首单发卡去重 | `mt_reset_cards (org_id, source_id, source_index)`；购买当月已发则 `skipped=already_granted_by_order` | `tests/test_entitlements.py::test_period_grant_is_idempotent_and_period_scoped` |
| `reset_card_period='none'` 真的不发 | 档位配置 | 支付发卡与周期发卡同时跳过 | `tests/test_tier_ops.py::test_plan_period_none_really_disables_card_grants` |
| 额度自动重置周期 | `quota_period`（日/周/月） | `QuotaService.ensure_period` → `period_bounds`，下次用量/查询时自动切周期并按权益重新授予 | 既有配额测试 + `tests/test_entitlements.py` 档位字段回读 |
| 设备绑定上限 | `max_devices` | `desktop_license.poll` 签发桌面 token 前统计未吊销设备 | `tests/multitenant/test_device_limit.py` |
| 设备超限处置 | `device_limit_policy`：`reject` / `evict_oldest` | `desktop_license.poll`：拒绝或自动吊销最早一台并写审计 | `test_device_limit_policy_evicts_oldest_and_admin_can_revoke` |
| 设备绑定规则 | 需组织 owner/admin 在 `/api/v1/desktop/approve` 批准 | `desktop_license.poll`（未批准不签发） | 既有桌面授权流程 |
| 设备解绑 | 个人中心 `DELETE /api/v1/desktop/devices/{id}`；后台 `POST /api/admin/billing/orgs/{org_id}/devices/{device_id}/revoke` | 吊销设备与 activation token，写审计 | 同上 |
| 群体筛选 | 档位 code、组织状态、组织 ID、创建时间窗、成员数上下限 | `admin_api._segment_org_ids`（SQL 直接筛选） | `tests/test_tier_ops.py` 批量发卡用例 |
| 批量发卡 + 幂等 | 后台「执行群体发卡」，`idempotency_key` | `mt_reset_card_grants.idempotency_key` 唯一；重复提交回读原批次 | `test_bulk_grant_is_idempotent_recorded_and_retryable` |
| 失败隔离与重试 | 批次列表「重试失败项」 | 每组织一个 SAVEPOINT；`mt_reset_card_grant_items` 记录 `attempts/error_code/error_message`；`POST .../grants/{id}/retry` | 同上 |
| 发放记录可查 | 批次列表 / 明细 | `GET /api/admin/billing/reset-cards/grants`、`.../grants/{id}` | 同上 |
| 充值送门槛/赠送/时间窗 | 后台「充值送规则」 | `billing/recharge_bonus.select_rules` → 实际充值接口 | `tests/test_tier_ops.py::test_recharge_bonus_stacks_and_respects_per_user_limit` |
| 是否叠加 | `stackable` | 不叠加只取门槛最高一条；叠加时只叠加所有 `stackable=1` 的命中规则 | 同上 |
| 单用户上限 | `per_user_limit`（0=不限） | 按活动窗口内 `mt_recharge_bonus_redemptions` 计数；账本主体是组织，记录保留 `user_id` | 同上 |
| 活动上下线 | `POST /api/admin/billing/recharge-bonuses/{id}/active` | 只改 `active`，历史兑换记录保留 | 同上 |
| 有记录禁删 | 删除接口校验 | 409 `BONUS_HAS_REDEMPTIONS`，引导下线 | 同上 |
| 迁移可执行 | `003_tier_ops.sql` 注册进 `MIGRATIONS` | 新库/老库均创建 3 张表；启动时动态补 5 个配置列 | 已用真实 `server/data/site.db` 副本迁移验证，版本到 `003_tier_ops` |
| 权限与审计 | 全部写接口 `require_roles("owner","operator")` | `mt_audit_log`：plan.update / reset_card.bulk_grant(.retry) / recharge_bonus.* / desktop.device.admin_revoke / device-policy.evict_oldest | — |
| 校验与错误码 | Pydantic 范围 + 业务校验 | `PLAN_PERIOD_INVALID`、`PLAN_INTERVAL_INVALID`、`PLAN_DEVICE_POLICY_INVALID`、`PLAN_QUOTA_PERIOD_INVALID`、`SEGMENT_INVALID`、`GRANT_NOT_FOUND`、`BONUS_HAS_REDEMPTIONS`、`BONUS_NOT_FOUND`、`DEVICE_LIMIT_REACHED` | — |

验证结果（本次实际运行）：

- `python -m pytest -q`：**210 passed**。
- 迁移验证：复制真实库到临时目录执行 `Database.migrate()`，`mt_reset_card_grants`、`mt_reset_card_grant_items`、`mt_recharge_bonus_redemptions` 三表存在，`mt_plans` 新增 `reset_card_interval`、`device_limit_policy`，`mt_recharge_bonuses` 新增 `stackable`、`per_user_limit`，迁移版本 `001_init/002_billing/003_tier_ops`。

---

## 二、只做了存储或只做了界面（不要当成已闭环）

1. **`monthly_stars` 仍是「按订单发一次」**：后台可改、支付时入账，但没有按月自动补发。本次需求未要求星辰周期发放，故未改。
2. **后台表单未暴露部分 API 能力**：批量发卡 API 支持 `org_ids`、`created_after_ms/created_before_ms`、`limit_orgs`，后台表单只暴露档位/状态/成员数/张数/有效期/原因/幂等键。需要精确点名组织时应走 API 或再加表单。
3. **批次列表默认只取 20 条、明细最多 500 条**：够运营日常查，但没有分页/导出。
4. **充值送记录可查但不可导出**：`GET /api/admin/billing/recharge-bonuses/{id}/redemptions` 返回最近 100–500 条。
5. **充值送只作用于「余额充值」**：购买套餐订单走的是 `grant_plan_rewards`，不会触发充值送规则。若要做「买套餐也送」，需要新增规则类型，当前未做。
6. **单用户上限按组织计**：同一组织内不同成员共享上限（余额与账本本来属于组织），兑换记录保留具体 `user_id`，但没有按自然人再限一层。
7. **免费档 `personal_noncommercial` 不在本页配置**：无有效商业计划时回退免费档，其设备上限/策略/发卡周期读取代码默认值（见第三节）。

---

## 三、未做 / 明确边界

1. **没有内置常驻调度器**：周期发卡需要外部定时任务调用
   `python scripts/run_tier_grants.py` 或 `POST /api/admin/billing/period-cards/run-due`。
   服务进程本身不会自己“到点就发”。
2. **`run-due` 单事务扫描全部有效组织**：组织量大时会长时间持锁，没有游标分批与断点续跑。
3. **设备侧没有硬件指纹/一机一码**：绑定身份仍以授权时 `device_name` 与一次性 device code 为准；同一台机器重复授权会产生多条设备记录（各自占额度），本次未引入指纹去重。
4. **没有设备被自动下线的用户通知**：`evict_oldest` 只写审计并在 poll 响应里回传 `evicted_device`；被下线设备下次轮询会失败，但没有邮件/站内信。
5. **免费档规则不在后台可视化编辑**：`license_tiers`（免费/授权档）与 `mt_plans`（商业计划）是两张表；本次只把商业计划的运营字段做进后台。
6. **没有灰度/生效时间窗**：档位配置保存即生效，不能预约未来某个时间点切换。
7. **切换周期类型/间隔的过渡期可能补发一次**：历史发放只按旧周期键记账，例如从「每 2 月」改成「每月」后，新键可能在同一自然月再发一次。需要严格零补发时，应先把该档 `monthly_reset_cards` 设为 0，等过渡周期过去再设回。当前没有自动迁移旧周期键。
8. **`once` 的续费拦截靠已有计划卡判断**：若历史上该组织删除了卡记录（无物理删除接口，仅作边界说明），`once` 可能重新发放一次。
9. **额度是「懒重置」**：`quota_period` 到期后，第一次配额消费/确保周期时才创建新周期并授予额度；没有后台定时任务在零点主动重置。对用户可见效果是「下一次请求进入新周期」，账本不会提前变化。

---

## 四、写死的数值 → 应改成配置项的位置

| 位置 | 当前写死值 | 建议 |
| --- | --- | --- |
| [tier_gate.py](../app/billing/tier_gate.py#L16) | `TRIAL_RPM_CAP = 30` | 试用档 RPM 上限进 `license_tiers` 或独立试用策略表 |
| [tier_gate.py](../app/billing/tier_gate.py#L125-L131) | 免费档回退 `max_devices=1`、`device_limit_policy='reject'`、`reset_card_period='month'`、`quota_period='month'` | 给 `license_tiers` 增加同名运营列，由后台「授权档位」页配置 |
| [rewards.py](../app/rewards.py#L364) | 单次发卡 `1–100` 张 | 若要支持更大批量，需同时放宽 API `le=100`、DB CHECK 与分批返回明文 |
| [rewards.py](../app/rewards.py#L160)、[rewards.py](../app/rewards.py#L198) | 账期时区固定东八区 | 多地区运营时改为配置项（如 `BILLING_TIMEZONE`） |
| [admin_api.py](../app/billing/admin_api.py#L104) | `monthly_reset_cards ≤ 100` | 与上一行联动，改为策略配置 |
| [admin_api.py](../app/billing/admin_api.py#L106) | `max_devices ≤ 100` | 若企业档需要更多设备，放宽并评估许可证签发成本 |
| [admin_api.py](../app/billing/admin_api.py#L112) | `reset_card_interval ≤ 365` | 支持更长的季度/年度间隔时放宽 |
| [admin_api.py](../app/billing/admin_api.py#L129) | 批量发卡有效期 `≤ 3650` 天 | 按卡券生命周期策略配置 |
| [admin_api.py](../app/billing/admin_api.py#L131) | 单批最多 `5000` 个组织、默认 `500` | 做成运营策略配置或游标分批 |
| [admin_api.py](../app/billing/admin_api.py#L149) | 充值单单用户上限 `≤ 100000` 次 | 按活动运营策略配置 |
| [recharge_bonus.py](../app/billing/recharge_bonus.py) | 命中策略固定为「门槛最高优先、同门槛看 priority、可叠加则叠加全部 stackable」 | 若要做「最优组合/互斥组」，需要规则引擎字段（互斥组 ID、叠加优先级） |
| [desktop_license.py](../app/desktop_license.py#L240) | 免费档默认 1 台 | 同免费档配置项 |
| [run_tier_grants.py](../scripts/run_tier_grants.py) | 无批大小/并发控制 | 组织量大时加 `--limit/--cursor` 与分批提交 |

---

## 五、关键文件

- 迁移：[003_tier_ops.sql](../app/billing/migrations/003_tier_ops.sql)
- 发卡/周期：[rewards.py](../app/rewards.py)
- 充值送：[recharge_bonus.py](../app/billing/recharge_bonus.py)
- 后台接口：[admin_api.py](../app/billing/admin_api.py)
- 设备策略：[desktop_license.py](../app/desktop_license.py)
- 定时脚本：[run_tier_grants.py](../scripts/run_tier_grants.py)
- 后台页面：[admin.js](../app/admin_static/admin.js) 的 `entitlements`
- 测试：[test_tier_ops.py](../tests/test_tier_ops.py)、[test_entitlements.py](../tests/test_entitlements.py)、[test_device_limit.py](../tests/multitenant/test_device_limit.py)

---

## 六、业务时区、账本与退款口径（2026-11-15 收口）

### 6.1 统一业务时区：Asia/Shanghai（UTC+8）

- 配额周期（`QuotaService.period_bounds`）与重置卡周期（`rewards.period_bounds_for` / `plan_period_key`）现在**都**按 `Asia/Shanghai` 切分，常量见 `app/multitenant/quota.py` 的 `BUSINESS_TIMEZONE` / `BUSINESS_TZ`。
- 边界定义：周期起点是**北京时间自然日/周/月 00:00**，换算成 UTC 是**前一日 16:00**；周期区间为左闭右开 `[start, end)`。
- 账单输出带时区字段：`GET /api/admin/billing/.../finance/usage` 与 `GET /api/v1/orgs/{org_id}/quota/balances` 返回 `billing_timezone="Asia/Shanghai"` 与 `period_boundary` 文案，前端/对账不必再猜口径。
- 跨边界用例：`tests/multitenant/test_quota.py::test_period_boundary_uses_business_timezone` 覆盖两组时刻——
  - UTC `23:30` 与次日 UTC `00:30`（北京同一天 07:30 / 08:30）属于**同一个**北京自然日；旧 UTC 口径会把它们拆到两天；
  - 北京 `23:30`（UTC 15:30）与北京次日 `00:30`（UTC 16:30）属于**不同**北京自然日，分界在 UTC 16:00。

### 6.2 配额账本：允许负 `consumed_delta`

- 迁移 `005_quota_ledger_negative_consumed` 重建 `mt_quota_ledger`，去掉 `consumed_delta >= 0`，保留 `delta = granted_delta - consumed_delta`、唯一约束与外键。
- 网关 `refund` 冲正消费时写 `(granted_delta=0, consumed_delta=-R, delta=+R)`，余额侧 `consumed -= R`，两侧同向。
- 不变量：对任意 `(org_id, unit, period_start_ms)`，`SUM(delta) == granted - consumed`；用例 `tests/gateway/test_metering_split.py::test_refund_keeps_ledger_and_balance_in_sync` 在冲正前后各断言一次。

### 6.3 退款只回收剩余额度

- `QuotaService.recover_grant` 与 `trials._revoke_quota` 一致：只回收 `granted - consumed`（未使用部分），不再按 `plan.quota` 全量扣减。
- 旧断言（`tests/multitenant/test_payments.py` 的全额退款用例）期望退款后 `granted=0, consumed=4`，等价于允许 `granted < consumed`，会让下一次授予的额度被负余额吞掉，属于错误口径；现改为 `granted=4, consumed=4`（剩余为 0），账本 `delta` 净额 0。

### 6.4 客户端自报用量仍是缺口

- `POST /orgs/{org_id}/quota/{unit}/consume` 的用量由客户端上报，服务端只做鉴权与幂等；代码处已加 `TODO(#14 ...)`。关闭它依赖 API Key 体系（网关侧计量），列为未闭环缺口。
