# 用量接口约定：`GET /api/v1/account/usage`（已实现，P3 补积分块）

> 分支：`muse-bridge`，核查时分支头 `b6b06c4e`（2026-11-30）。
> 状态：**接口已实现**（`server/app/account_api.py:93-177`，04471bd8）。
> P3（2026-11-30）新增 `credits` 块：token 汇总之外另给积分口径，
> 官网用量页有积分块时只显示积分。`website/usage.html` + `website/usage.js`
> 已按本约定写好；后端提供接口后页面直接可用。原注“待后端实现 /
> 接口不存在”已过时。本文件是给后端 / Noah 的约定稿，
> 不是“接口已存在”的声明——现在接口确实已存在，约定以实现为准。

## 1. 为什么需要这个接口

现状（已核实）：

- 官网首页 `#usage` 是全站累计的营销口径（“约 3 万亿 token”，数据来源为
  所有者提供的汇总口径，更新时间 2026-11-13），不是个人用量，也没有
  任何接口读数。
- `account.html` 有订单 / 许可 / 设备三个同源接口，没有用量。
- `license.html` / `pricing.js` 的档位与价格只来自 `/api/license-tiers`
  与 `/api/plans`，不含用量。
- 桌面端（webui）没有任何已核实的许可 / 用量视图（本次因 GitHub 连接器
  429 未能全仓检索，见缺口文档 §5——“没有”仅指已读文件范围）。

因此个人用量在官网与桌面端都是空白；本约定补的是“前端读什么”，
后端实现仍待定。

## 2. 请求

| 项 | 约定 |
|---|---|
| 方法与路径 | `GET /api/v1/account/usage`，同源，`credentials: 'same-origin'` |
| 认证 | 与三个账户接口一致：同一套登录会话；未登录返回 **401**（不返回 200 + 空数据） |
| 查询参数 | 无必选参数。周期筛选（如 `?period=2026-11`）由后端决定是否支持；不支持时忽略参数、不报错 |
| 幂等 / 写操作 | 无。本接口只读 |

## 3. 响应（前端按“宽容读取”实现）

前端（`usage.js`）接受以下任意一种形状，按优先级取分项：

```jsonc
// 形状 A（推荐）：汇总 + 分项
{
  "totals": { "used": 123456, "limit": 1000000, "remaining": 876544, "unit": "tokens" },
  "unit": "tokens",
  // P3 新增：积分口径（与 totals 并列；底层账本仍是 token，换算只做展示）
  "credits": { "used": 62, "limit": 500, "remaining": 438, "unit": "credits",
               "basis": "按公布换算表折算，仅供展示" },
  "period_start": "2026-11-01",
  "period_end": "2026-11-30",
  "resets_at": "2026-12-01T00:00:00+08:00",
  "items": [
    { "label": "对话", "model": "marguerite-chat", "used": 80000, "limit": 600000,
      "remaining": 520000, "unit": "tokens", "updated_at": "2026-11-30T02:00:00+08:00" }
  ]
}

// 形状 B：只有分项数组（前端只渲染分项，汇总区写“接口未返回汇总用量”）
[ { "label": "对话", "used": 80000, "unit": "tokens" } ]

// 形状 C：只有汇总（前端渲染汇总，分项区写“接口未返回分项”，不写“暂无用量记录”）
{ "totals": { "used": 123456, "limit": 1000000, "unit": "tokens" } }
```

### 3.1 字段表

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `totals.used` / `totals.limit` / `totals.remaining` | number | 否 | 汇总用量；缺失时前端逐格写“接口未返回该字段”，不补 0 |
| `totals.unit` / 顶层 `unit` | string | 否 | 单位（如 `tokens`）；缺失时写“接口未返回该字段” |
| `credits.used` / `credits.limit` / `credits.remaining` | number | 否 | **P3 新增**：积分口径汇总。按公布换算表输出口径折算（1 积分 = 2000 token）：已用向上取整、额度与剩余向下取整；没有 token 账面行时不返回 `credits`（与 `totals` 同规则，不用 0 冒充） |
| `credits.unit` | string | 否 | **P3 新增**：恒为 `"credits"` |
| `credits.basis` | string | 否 | **P3 新增**：折算说明（如“按公布换算表折算，仅供展示”）；不含换算率数字 |
| `items[].credits` | object | 否 | **P3 新增**：token 分项的积分子对象（`{used, limit, remaining, unit: "credits"}`）；edg_cache 分项不带 |
| `period_start` / `period_end` | string | 否 | 统计周期；两者都有才渲染“周期：A 至 B”，否则只渲染返回了的那端 + “接口未返回” |
| `resets_at` | string | 否 | 额度重置时间；无周期时渲染它 |
| `items[]` | array | 否 | 分项；缺失 ≠ 空数组——缺失写“接口未返回分项”，空数组写“暂无用量记录” |
| `items[].label` / `model` / `used` / `limit` / `remaining` / `unit` / `updated_at` | string/number | 否 | 分项各列；缺失逐格写“接口未返回该字段” |
| 金额 / 价格字段 | — | **禁止** | 用量接口不返回金额；价格只由 `/api/license-tiers` 与市场接口给；换算率本身也不进 API（`credits` 只含折算后的积分数字） |

### 3.2 状态码

| 状态 | 前端表现 |
|---|---|
| 200 | 按 §3.3 渲染 |
| 401 | 登录引导（“未登录：请先登录后再查看用量”），不显示错误堆栈 |
| 404 | “用量接口未部署（HTTP 404）”，不写成“暂无用量” |
| 其他 4xx/5xx | 显示状态码原文 |
| 网络不可达 / 返回体不是 JSON | “接口不可达” / 汇总区按缺失处理；200 但体不是 JSON 时 `r.json()` 抛错走 catch → “接口不可达”（注：这是前端现有实现的行为；后端应始终返回 JSON） |

## 4. 后端实现前需要 Noah / 后端定夺的事

> P3 补充（2026-11-30）：中转调用的口径已定——底层账本记 token
> （`QuotaService.consume`），用户侧按公布换算表折算成积分展示
> （`credits` 块，见 §3.1）；超支按账面 `overage_policy` 三档
> （reject 409 / throttle / degrade 走 BYOK）。以下第 2、3 项仍待定
> （订阅内用量与中转调用是否分开算，由财务系统定；档位与额度的关系
> 见定价文档 §11），第 1 项的“超额后是停用还是降级”对中转调用已有答案。

1. **用量口径**：按什么计（token？请求次数？模型分开计还是合并计？）、
   周期是自然月还是滚动 30 天、超额后是停用还是降级——这三点不定，
   前端只能做到“如实显示返回的数字”，不能替后端定口径。
2. **数据来源**：用量事件现在记在哪里（网关日志？模型调用记录？），
   汇总是实时算还是定时聚合；没有事件源就谈不上接口。
3. **档位与额度的关系**：`limit` 从哪来（档位配置？`/api/license-tiers`
   的 features？单独的订阅表？）；`license-tiers.json` 是只读导出物，
   禁止手改，额度语义只认后台 `features / feature_keys`。
4. **隐私**：分项是否含模型名与时间戳即可，不含对话内容；`label`/`model`
   不得出现用户输入原文。

## 5. 与现有页面的关系

- `account.html`（staging 补丁版）：只加了一个指向 `usage.html` 的入口卡片，
  不动三个账户接口、不动 `account.js`、不在本页补用量计数。
- 首页 `#usage` 的“约 3 万亿 token”营销口径不动；`usage.html` 已在文案里
  写明两者区别，避免用户把全站累计当成个人用量。
- `control.html` 的 `ops-status.js` 会把 `/api/v1/account/usage` 列入
  接口状态检查（401 对访客是正常状态，404 是未部署），部署后可在控制台
  一眼看到它是否可用。
