# 2026-11-15 hardcoded 基线：失效条目 prune 与 300 个新键逐条分类

> 本文件同时是本次 `prune`（44 条）与 `add`（47 条）的**审查证据**：
> `check-hardcoded-values.py` 要求每条基线变更都在 `change_log` 里带 `evidence`，
> 且 `evidence` 必须是真实存在的 `docs/` 文件，故先记录判定再改基线。

## 1. 触发与复现

```
C:/Python314/python.exe scripts/check-hardcoded-values.py
# 修复前：SCANNED=1734 hits=1598 baseline=1167 new=431 fixture=172，基线失效 43 条
# 本轮机械修复后：SCANNED=1734 hits=1576 baseline=1166 new=410 fixture=172，基线失效 44 条
```

机械修复（先在源码里改，再重跑门禁）共 21 个新键：

| 位置 | 原字面量 | 处理 |
|---|---|---|
| `website/main.js` | `700` / `8000` / `16000` / `90` | 提取 `SEND_CLICK_DELAY_MS` / `REDUCED_MOTION_CLICK_DELAY_MS` / `SPLASH_REMOVE_FALLBACK_MS` / `MOBILE_SPLASH_GUARD_MS` / `DESKTOP_SPLASH_GUARD_MS` |
| `website/market.js` | `8000` | 提取 `CATALOG_TIMEOUT_MS` |
| `website/site-auth.js` | `3000` | 提取 `SESSION_PROBE_TIMEOUT_MS` |
| `webui/.../SessionsLedger.vue` | `1000` / `48` | 提取 `NOW_TICK_MS` / `TERMINAL_MESSAGE_PREVIEW_CHARS` |
| `webui/.../LicensePanel.vue` | `3` / `1000` | 提取 `MIN_DEVICE_POLL_SECONDS` / `MS_PER_SECOND` |
| `webui/.../MarketShell.vue` | `200` | 提取 `MARKET_DEBOUNCE_MS` |
| `webui/.../useMarketCatalog.ts` | `180` / `120` | 提取 `MOCK_LIST_DELAY_MS` / `MOCK_DETAIL_DELAY_MS` |
| `server/app/account_static/account.css` | `700ms` / `500ms` / `0.01ms` | 新增令牌 `--dur-chart` / `--dur-progress` / `--dur-instant` |
| `server/app/admin_static/admin.css` | `160ms` / `150ms` / `180ms` / `0.01ms` | 新增令牌 `--dur-base` / `--dur-fast` / `--dur-slow` / `--dur-instant` |
| `server/app/gateway/console/console.css` | `4.2s` | 新增令牌 `--dur-pulse` |
| `core/src/model/preflight.rs` | `https://…）` | 文案改为「补全协议头：在地址前加 http 或 https 前缀」，不再含 URL 片段 |

`website/main.js` 的 `16000` 原本在基线上，提取常量后成为失效条目，随本轮 prune 一并清理（见 §2 最后一行）。

## 2. 失效条目 prune：44 条逐条归因

判据：`file + line_pattern` 在工作树里已无**非测试**命中。归因只有六类，
全部是正常衰减，没有一条是「为了变绿而删」。

| # | 文件 | 字面量 | 归因 | 依据 |
|---|---|---|---|---|
| 1 | `core/src/agent/tool_cycle.rs` | `120` | 注释/测试残留 | 生产侧改走预算解析与具名常量；当前 120 只出现在 `#[cfg(test)]` 区（L2800 错峰表、L2826 循环、L3354/L3366 注释）。 |
| 2 | `core/src/agent/tool_cycle.rs` | `2` | 注释残留 | 只出现在注释（L207 等），已无生产命中。 |
| 3 | `core/src/agent/tool_cycle.rs` | `3` | 注释残留 | 只出现在注释（L89/L169 等）。 |
| 4 | `core/src/agent/tool_cycle.rs` | `50` | 注释/测试残留 | 只出现在注释（L2058）与测试（L997 `take(500)`），生产已改常量。 |
| 5 | `core/src/agent/tool_cycle.rs` | `60` | 注释残留 | 生产按工具类型改用 `Duration::from_secs(600)` 等取值，`60` 只留在注释（L184/L194）。 |
| 6 | `core/src/agent/tool_cycle.rs` | `800` | 注释/测试残留 | 只剩测试夹具：L2798 `ApprovalGate::new(Duration::from_millis(800))` 在 `#[cfg(test)]` 区内。 |
| 7 | `core/src/browser/collect.rs` | `threejs.org` | 注释残留 | 只剩文档注释里的实测记录（L57/L151），不是可配置地址。 |
| 8 | `core/src/chain/executor.rs` | `50` | 源码已改 | 文件现状是 500ms 指数退避（L230）与 501 注释，`50` 已无命中。 |
| 9 | `core/src/gateway/market_install.rs` | `127.0.0.1` | 注释残留 | 只剩注释（L507）说明回环必须绕开系统代理。 |
| 10 | `core/src/gateway/onboarding.rs` | `https://api.openai.com` | 源码已改 | 默认地址改为带 `/v1` 的 `https://api.openai.com/v1`（L69），裸域只留在注释与单测（L805/L1246/L1317）。 |
| 11 | `core/src/gateway/plugins_runtime.rs` | `managed.local` | 判定口径 | 现为 Rust 字段访问 `managed.local`（L699，`json!` 宏内）；域名扫描只覆盖字符串区间，该标识不是网络域名。 |
| 12 | `core/src/gateway/plugins_runtime.rs` | `scan.local` | 判定口径 | 同上：`scan.local += 1`（L829）是结构体字段，不是域名。 |
| 13 | `core/src/gateway/server.rs` | `http://localhost:18790/control/` | 注释残留 | 只剩 SO 注释（L949/L1687）。 |
| 14 | `core/src/gateway/server.rs` | `http://user@host` | 注释残留 | 只剩注释（L998）说明 userinfo 不是合法 WS Origin。 |
| 15 | `core/src/gateway/server.rs` | `https://evil.example` | 注释残留 | 只剩注释（L954）。 |
| 16 | `core/src/mcp/client.rs` | `0` | 判定口径 | `resolve("[[budget:standard]]", 1, 0)`（L32）仍在，但该处上下文不含强 magic 关键词，当前判据不再计入；字面量未修复。 |
| 17 | `core/src/mcp/client.rs` | `1` | 判定口径 | 同上：`resolve(..., 1, 0)` 的成员数哨兵仍在 L32，属判定口径变化。 |
| 18 | `core/src/model/media_capability.rs` | `https://api.openai.com/v1` | 注释/测试残留 | 只剩注释与单测（L112/L216-221）。 |
| 19 | `core/src/pyengine/sidecar.rs` | `http://127.0.0.1:18792` | 注释残留 | 只剩文档注释（L1156）。 |
| 20 | `core/src/security/exec.rs` | `chcp.com` | 注释残留 | 只剩注释（L554/L596）。 |
| 21 | `core/src/team/real_executor.rs` | `50` | 源码已改 | 预算改为基点值 `budget_bp: 5000`（L560），`50` 已无命中。 |
| 22 | `core/src/tools/detectorscope.rs` | `401` | 源码已改 | 错误特征已收进字符串数组 `"401","403","404"`（L393）；数字位于字符串内，不计 magic。 |
| 23 | `core/src/tools/detectorscope.rs` | `403` | 源码已改 | 错误特征已收进字符串数组 `"401","403","404"`（L393）；数字位于字符串内，不计 magic。 |
| 24 | `core/src/tools/detectorscope.rs` | `404` | 源码已改 | 错误特征已收进字符串数组 `"401","403","404"`（L393）；数字位于字符串内，不计 magic。 |
| 25 | `core/src/tools/media.rs` | `169.254.169.254` | 注释残留 | 只剩注释（L205/L560）说明 SSRF 只校验首跳。 |
| 26 | `server/app/multitenant/db.py` | `5000` | 常量提取 | 已提取为 `DEFAULT_BUSY_TIMEOUT_MS = 5_000`（L11），字面量形态也随之改变。 |
| 27 | `server/app/multitenant/device.py` | `5` | 常量提取 | 已提取为 `POLL_INTERVAL_SECONDS = 5`（L14）。 |
| 28 | `server/app/multitenant/postgres_verify.py` | `127.0.0.1` | 常量提取 | 已提取为 `LOOPBACK_IP = "127.0.0.1"`（L18），常量上下文不再命中。 |
| 29 | `server/app/multitenant/postgres_verify.py` | `30000` | 常量提取 | 已提取为 `VERIFY_BUSY_TIMEOUT_MS = 30_000`（L17）。 |
| 30 | `server/app/multitenant/postgres_verify.py` | `http://127.0.0.1` | 常量提取 | 已提取为 `LOOPBACK_BASE_URL`（L19）。 |
| 31 | `server/app/multitenant/quality.py` | `30` | 常量提取 | 已提取为 `MIN_CALIBRATION_SAMPLES = 30`（L9）。 |
| 32 | `server/app/multitenant/quality.py` | `8000` | 常量提取 | 已提取为 `DEFAULT_QUALITY_FLOOR_BP` / `DEFAULT_ACTOR_Q_BP`（L7-L8）。 |
| 33 | `website/index.en.html` | `127.0.0.1` | 文件改版 | 英文首页已退化为 `meta refresh` 跳转页（canonical 改为相对 `index.html`），原下载/OG/回环探测内容整段移除。 |
| 34 | `website/index.en.html` | `https://github.com/KLJyouth1/Marguerite-Releases/releases` | 文件改版 | 英文首页已退化为 `meta refresh` 跳转页（canonical 改为相对 `index.html`），原下载/OG/回环探测内容整段移除。 |
| 35 | `website/index.en.html` | `https://github.com/KLJyouth1/Marguerite-Releases/releases/latest/download/MargueriteDownloader.exe` | 文件改版 | 英文首页已退化为 `meta refresh` 跳转页（canonical 改为相对 `index.html`），原下载/OG/回环探测内容整段移除。 |
| 36 | `website/index.en.html` | `https://kljyouth1.github.io/Marguerite/` | 文件改版 | 英文首页已退化为 `meta refresh` 跳转页（canonical 改为相对 `index.html`），原下载/OG/回环探测内容整段移除。 |
| 37 | `website/index.en.html` | `https://kljyouth1.github.io/Marguerite/assets/og-card.jpg` | 文件改版 | 英文首页已退化为 `meta refresh` 跳转页（canonical 改为相对 `index.html`），原下载/OG/回环探测内容整段移除。 |
| 38 | `website/index.en.html` | `https://kljyouth1.github.io/Marguerite/index.en.html` | 文件改版 | 英文首页已退化为 `meta refresh` 跳转页（canonical 改为相对 `index.html`），原下载/OG/回环探测内容整段移除。 |
| 39 | `website/index.html` | `https://api.github.com/repos/KLJyouth1/Marguerite-Releases/releases/latest` | 文件改版 | 首页不再由浏览器直连 GitHub API 取版本，该请求已移除。 |
| 40 | `website/index.html` | `https://github.com/KLJyouth1/Marguerite-Releases` | 文件改版 | 裸仓库地址只作为下载直链前缀出现（L313/L387 的完整 `.../releases/latest/download/...` 是另一条仍在册的条目）。 |
| 41 | `website/index.html` | `https://kljyouth1.github.io/Marguerite/` | 文件改版 | 站点改相对路径后已无该绝对地址。 |
| 42 | `webui/src/components/CommandPalette.vue` | `https://example.com` | 源码已改 | 占位示例链接已移除。 |
| 43 | `webui/src/components/workbench/WorkbenchAddMenu.vue` | `https://example.com` | 源码已改 | 占位示例链接已移除。 |
| 44 | `website/main.js` | `16000` | 本轮改常量 | 本轮把开屏兜底改为 `MOBILE_SPLASH_GUARD_MS` / `DESKTOP_SPLASH_GUARD_MS`（L19-L22 声明），文件内不再出现 16000。 |

归因统计：注释残留 11 条，文件改版 9 条，源码已改 8 条，常量提取 7 条，注释/测试残留 4 条，判定口径 4 条，本轮改常量 1 条。

条目数：954 → 954 − 44 = 910（prune 后、add 前）。`baseline_cap` 同步写为 910，
**不接受**比条目数大的 cap。

## 3. 新键逐条分类（300 个）

### 3.1 判据（单一、可复核）

- **必须登记**：命中无法用「命名常量 / 设计令牌 / i18n」消除的字面量——外部规范 URI、
  RFC 2606 保留示例域、参与 `socket.bind` 或 host 比较的回环地址、协议状态码与错误码、
  类型级长度、字符串模板里的 HTML 结构数、词法误报。登记是承认「它就该是字面量」。
- **改常量/令牌/i18n**：可以用命名常量、CSS 令牌或 i18n 文案消除的字面量。**本轮不改源码，
  因此保留红灯**；这是待办，不是已修复。
- 没有一条判为「待定」：上述判据对每个键都能给出确定结论；不确定的不是分类，而是改常量时
  常量的名字与归属文件（属源码线，不影响「是否登记」）。

### 3.2 统计

门禁最初报 **300 个新键**；本轮机械修复消掉其中 21 个（§1），
剩余 **280 个**进入逐条分类：

| 目录 | 新键（去重） | 判为「必须登记」 | 判为「改常量/令牌/i18n」 |
|---|---|---|---|
| core | 156 | 13 | 143 |
| server | 105 | 18 | 87 |
| website | 15 | 15 | 0 |
| webui | 4 | 1 | 3 |
| 合计 | 280 | 47 | 233 |

### 3.3 明细

#### core（156 条）

| # | 位置 | 字面量 | 类型 | 判定 | 理由 |
|---|---|---|---|---|---|
| 1 | `core/src/agent/budget_policy.rs:114` | `0` | magic | 改常量/令牌/i18n | 超时：应提取为超时常量或配置项。 |
| 2 | `core/src/agent/budget_policy.rs:119` | `30` | magic | 改常量/令牌/i18n | 取值上下界：上/下界应提取为 `MIN_*`/`MAX_*` 常量。 |
| 3 | `core/src/agent/budget_policy.rs:201` | `24` | magic | 改常量/令牌/i18n | 预算/策略默认值元组：应提取为具名策略常量。 |
| 4 | `core/src/agent/budget_policy.rs:201` | `240` | magic | 改常量/令牌/i18n | 预算/策略默认值元组：应提取为具名策略常量。 |
| 5 | `core/src/agent/budget_policy.rs:201` | `3` | magic | 改常量/令牌/i18n | 预算/策略默认值元组：应提取为具名策略常量。 |
| 6 | `core/src/agent/budget_policy.rs:201` | `300` | magic | 改常量/令牌/i18n | 预算/策略默认值元组：应提取为具名策略常量。 |
| 7 | `core/src/agent/budget_policy.rs:288` | `1` | magic | 改常量/令牌/i18n | 缺省值：应提取为 `DEFAULT_*` 常量。 |
| 8 | `core/src/agent/energy_budget.rs:622` | `100.0` | magic | 改常量/令牌/i18n | 百分比换算（×100）：应提取为比例常量，或直接以 0..1 表示。 |
| 9 | `core/src/agent/sparse_activation.rs:1312` | `3` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 10 | `core/src/agent/team.rs:842` | `100.0` | magic | 改常量/令牌/i18n | 百分比换算（×100）：应提取为比例常量，或直接以 0..1 表示。 |
| 11 | `core/src/agent/tool_catalog.rs:457` | `2048` | magic | 改常量/令牌/i18n | 预分配容量：应提取为 `*_CAPACITY` 常量或改用 `len()` 推导。 |
| 12 | `core/src/agent/tool_catalog.rs:619` | `768` | magic | 改常量/令牌/i18n | 预分配容量：应提取为 `*_CAPACITY` 常量或改用 `len()` 推导。 |
| 13 | `core/src/agent/tool_cycle.rs:637` | `0` | magic | 改常量/令牌/i18n | 哨兵值（初值/步长/下界）：可命名 `INITIAL_*`/`MIN_*` 常量，命名后仍有语义价值，故不登记。 |
| 14 | `core/src/agent/tool_cycle.rs:643` | `5` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 15 | `core/src/agent/tool_schedule.rs:60` | `1` | magic | 改常量/令牌/i18n | 取值上下界：上/下界应提取为 `MIN_*`/`MAX_*` 常量。 |
| 16 | `core/src/agent/turn_checkpoint.rs:315` | `7` | magic | 改常量/令牌/i18n | SQL 结果集列下标：应按列名取值或提取 `COL_*` 常量。 |
| 17 | `core/src/agent/turn_checkpoint.rs:316` | `8` | magic | 改常量/令牌/i18n | SQL 结果集列下标：应按列名取值或提取 `COL_*` 常量。 |
| 18 | `core/src/agent/turn_checkpoint.rs:506` | `0` | magic | 改常量/令牌/i18n | 缺省值：应提取为 `DEFAULT_*` 常量。 |
| 19 | `core/src/agent/worktree.rs:554` | `4` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 20 | `core/src/agent/worktree.rs:936` | `20` | magic | 改常量/令牌/i18n | 轮询/退避间隔：应提取为 `*_INTERVAL_MS` 常量。 |
| 21 | `core/src/assistant/companion.rs:182` | `720` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 22 | `core/src/assistant/companion.rs:183` | `20` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 23 | `core/src/automation/long_running.rs:634` | `5` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 24 | `core/src/browser/gateway.rs:46` | `60` | magic | 改常量/令牌/i18n | 轮询/退避间隔：应提取为 `*_INTERVAL_MS` 常量。 |
| 25 | `core/src/cache/selfcheck.rs:78` | `0` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 26 | `core/src/cache/selfcheck.rs:79` | `2` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 27 | `core/src/cache/selfcheck.rs:104` | `1` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 28 | `core/src/chain/executor.rs:926` | `30` | magic | 改常量/令牌/i18n | 轮询/退避间隔：应提取为 `*_INTERVAL_MS` 常量。 |
| 29 | `core/src/chain/templates.rs:243` | `1` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 30 | `core/src/chain/templates.rs:244` | `60` | magic | 改常量/令牌/i18n | 超时：应提取为超时常量或配置项。 |
| 31 | `core/src/deploy/precheck.rs:68` | `20` | magic | 改常量/令牌/i18n | 轮询/退避间隔：应提取为 `*_INTERVAL_MS` 常量。 |
| 32 | `core/src/desktop_automation/windows_uia.rs:273` | `1` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 33 | `core/src/desktop_automation/windows_uia.rs:692` | `0` | magic | 改常量/令牌/i18n | 哨兵值（初值/步长/下界）：可命名 `INITIAL_*`/`MIN_*` 常量，命名后仍有语义价值，故不登记。 |
| 34 | `core/src/doctor/tests.rs:634` | `30` | port | 改常量/令牌/i18n | 端口：应提取为 `DEFAULT_*_PORT` 常量或配置项。 |
| 35 | `core/src/gateway/attachments.rs:241` | `4` | magic | 改常量/令牌/i18n | 预分配容量：应提取为 `*_CAPACITY` 常量或改用 `len()` 推导。 |
| 36 | `core/src/gateway/attachments.rs:710` | `2` | magic | 改常量/令牌/i18n | 预分配容量：应提取为 `*_CAPACITY` 常量或改用 `len()` 推导。 |
| 37 | `core/src/gateway/attachments.rs:751` | `3` | magic | 改常量/令牌/i18n | 预分配容量：应提取为 `*_CAPACITY` 常量或改用 `len()` 推导。 |
| 38 | `core/src/gateway/chat_turn_recovery.rs:306` | `5` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 39 | `core/src/gateway/clarify.rs:787` | `800` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 40 | `core/src/gateway/custom_providers.rs:1314` | `403` | magic | 必须登记 | HTTP 状态码分支 `403 => {...}`；值是协议约定，扫描器的 status 上下文豁免未覆盖该行。 |
| 41 | `core/src/gateway/custom_providers.rs:1328` | `408` | magic | 必须登记 | HTTP 状态码分支 `408 \| 504 => ("timeout", "retry_later")`；值是协议约定，扫描器的 status 上下文豁免未覆盖该行。 |
| 42 | `core/src/gateway/custom_providers.rs:1328` | `504` | magic | 必须登记 | HTTP 状态码分支 `408 \| 504 => ("timeout", "retry_later")`；值是协议约定，扫描器的 status 上下文豁免未覆盖该行。 |
| 43 | `core/src/gateway/custom_providers.rs:1329` | `429` | magic | 必须登记 | HTTP 状态码分支 `429 => ("rate_limited_or_quota", "check_quota")`；值是协议约定，扫描器的 status 上下文豁免未覆盖该行。 |
| 44 | `core/src/gateway/custom_providers.rs:1330` | `400` | magic | 必须登记 | HTTP 状态码分支 `400 if lower.contains("model")`；值是协议约定，扫描器的 status 上下文豁免未覆盖该行。 |
| 45 | `core/src/gateway/custom_providers.rs:1412` | `10` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 46 | `core/src/gateway/custom_providers.rs:1572` | `0` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 47 | `core/src/gateway/desktop.rs:52` | `2402` | magic | 必须登记 | 桌面桥错误码 `UNSUPPORTED_ACTION`：与 `DesktopError` 变体一一对应，值由协议约定。 |
| 48 | `core/src/gateway/desktop.rs:53` | `2403` | magic | 必须登记 | 桌面桥错误码 `ACTION_DENIED`：与 `DesktopError` 变体一一对应，值由协议约定。 |
| 49 | `core/src/gateway/desktop.rs:54` | `2404` | magic | 必须登记 | 桌面桥错误码 `WINDOW_NOT_FOUND`：与 `DesktopError` 变体一一对应，值由协议约定。 |
| 50 | `core/src/gateway/desktop.rs:55` | `2405` | magic | 必须登记 | 桌面桥错误码 `ACTION_TIMEOUT`：与 `DesktopError` 变体一一对应，值由协议约定。 |
| 51 | `core/src/gateway/desktop.rs:56` | `2406` | magic | 必须登记 | 桌面桥错误码 `ELEMENT_NOT_FOUND`：与 `DesktopError` 变体一一对应，值由协议约定。 |
| 52 | `core/src/gateway/desktop.rs:57` | `2407` | magic | 必须登记 | 桌面桥错误码 `DESKTOP_NOT_RUNNING`：与 `DesktopError` 变体一一对应，值由协议约定。 |
| 53 | `core/src/gateway/ledger.rs:30` | `100` | magic | 改常量/令牌/i18n | 缺省值：应提取为 `DEFAULT_*` 常量。 |
| 54 | `core/src/gateway/local_models.rs:547` | `4` | magic | 改常量/令牌/i18n | 缺省值：应提取为 `DEFAULT_*` 常量。 |
| 55 | `core/src/gateway/market_install.rs:494` | `5` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 56 | `core/src/gateway/memory_import.rs:426` | `3` | magic | 必须登记 | 类型级数组长度 `[(&str, &str, &[String]); 3]`，长度参与类型，无法用常量表达。 |
| 57 | `core/src/gateway/methods.rs:1438` | `900` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 58 | `core/src/gateway/methods.rs:2384` | `3` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 59 | `core/src/gateway/methods.rs:2388` | `800` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 60 | `core/src/gateway/methods.rs:2867` | `100` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 61 | `core/src/gateway/methods.rs:3485` | `50` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 62 | `core/src/gateway/onboarding.rs:951` | `15` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 63 | `core/src/gateway/session_search.rs:163` | `1` | magic | 改常量/令牌/i18n | 取值上下界：上/下界应提取为 `MIN_*`/`MAX_*` 常量。 |
| 64 | `core/src/gateway/session_search.rs:163` | `50` | magic | 改常量/令牌/i18n | 取值上下界：上/下界应提取为 `MIN_*`/`MAX_*` 常量。 |
| 65 | `core/src/gateway/session_timeline.rs:240` | `0` | magic | 改常量/令牌/i18n | SQL 结果集列下标：应按列名取值或提取 `COL_*` 常量。 |
| 66 | `core/src/gateway/session_timeline.rs:723` | `1` | magic | 改常量/令牌/i18n | 取值上下界：上/下界应提取为 `MIN_*`/`MAX_*` 常量。 |
| 67 | `core/src/gateway/team.rs:763` | `5` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 68 | `core/src/gateway/team.rs:1136` | `6` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 69 | `core/src/gateway/vision.rs:73` | `30` | magic | 改常量/令牌/i18n | 超时：应提取为超时常量或配置项。 |
| 70 | `core/src/governance/completion_gate.rs:516` | `0.5` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 71 | `core/src/governance/settlement.rs:223` | `1` | magic | 改常量/令牌/i18n | 取值上下界：上/下界应提取为 `MIN_*`/`MAX_*` 常量。 |
| 72 | `core/src/governance/settlement.rs:223` | `200` | magic | 改常量/令牌/i18n | 取值上下界：上/下界应提取为 `MIN_*`/`MAX_*` 常量。 |
| 73 | `core/src/guard/gateway.rs:422` | `1` | magic | 改常量/令牌/i18n | 等待毫秒数：应提取为 `*_MS` 常量（含抖动/余量）。 |
| 74 | `core/src/guard/gateway.rs:440` | `60` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 75 | `core/src/harness/checkpoint.rs:325` | `20` | magic | 改常量/令牌/i18n | 轮询/退避间隔：应提取为 `*_INTERVAL_MS` 常量。 |
| 76 | `core/src/harness/dispatch.rs:315` | `600` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 77 | `core/src/harness/subagent.rs:293` | `1` | magic | 改常量/令牌/i18n | 超时：应提取为超时常量或配置项。 |
| 78 | `core/src/harness/subagent.rs:756` | `20` | magic | 改常量/令牌/i18n | 轮询/退避间隔：应提取为 `*_INTERVAL_MS` 常量。 |
| 79 | `core/src/mcp/catalog.rs:316` | `300` | port | 改常量/令牌/i18n | 端口：应提取为 `DEFAULT_*_PORT` 常量或配置项。 |
| 80 | `core/src/memory/behavior.rs:289` | `1` | magic | 改常量/令牌/i18n | 取值上下界：上/下界应提取为 `MIN_*`/`MAX_*` 常量。 |
| 81 | `core/src/memory/behavior.rs:289` | `200` | magic | 改常量/令牌/i18n | 取值上下界：上/下界应提取为 `MIN_*`/`MAX_*` 常量。 |
| 82 | `core/src/memory/cross_project.rs:310` | `6` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 83 | `core/src/memory/cross_project.rs:389` | `1` | magic | 改常量/令牌/i18n | 取值上下界：上/下界应提取为 `MIN_*`/`MAX_*` 常量。 |
| 84 | `core/src/memory/gateway.rs:121` | `20` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 85 | `core/src/memory/gateway.rs:141` | `400` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 86 | `core/src/memory/recall_probe.rs:1567` | `16` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 87 | `core/src/memory/tiered.rs:260` | `0` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 88 | `core/src/model/bloom_failover.rs:103` | `0` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 89 | `core/src/model/bloom_failover.rs:125` | `1` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 90 | `core/src/model/capability_matrix.rs:245` | `0` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 91 | `core/src/model/failover.rs:69` | `1` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 92 | `core/src/model/fleet.rs:134` | `1` | magic | 改常量/令牌/i18n | 哨兵值（初值/步长/下界）：可命名 `INITIAL_*`/`MIN_*` 常量，命名后仍有语义价值，故不登记。 |
| 93 | `core/src/model/fleet.rs:149` | `3` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 94 | `core/src/model/llm.rs:197` | `0` | magic | 改常量/令牌/i18n | 超时：应提取为超时常量或配置项。 |
| 95 | `core/src/model/persona.rs:198` | `2048` | magic | 改常量/令牌/i18n | 预分配容量：应提取为 `*_CAPACITY` 常量或改用 `len()` 推导。 |
| 96 | `core/src/model/preflight.rs:448` | `25` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 97 | `core/src/model/preflight.rs:751` | `127.0.0.1` | ip | 必须登记 | 回环判定 `matches!(host, "127.0.0.1" \| "localhost" \| "::1")` 需要字面量参与比较。 |
| 98 | `core/src/node/mod.rs:239` | `64` | magic | 改常量/令牌/i18n | 预分配容量：应提取为 `*_CAPACITY` 常量或改用 `len()` 推导。 |
| 99 | `core/src/ops/mod.rs:77` | `0` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 100 | `core/src/orchestration/mod.rs:1632` | `20` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 101 | `core/src/persistence/session.rs:2061` | `2` | magic | 改常量/令牌/i18n | SQL 结果集列下标：应按列名取值或提取 `COL_*` 常量。 |
| 102 | `core/src/persistence/session.rs:2062` | `3` | magic | 改常量/令牌/i18n | SQL 结果集列下标：应按列名取值或提取 `COL_*` 常量。 |
| 103 | `core/src/persistence/session.rs:2063` | `4` | magic | 改常量/令牌/i18n | SQL 结果集列下标：应按列名取值或提取 `COL_*` 常量。 |
| 104 | `core/src/persistence/task_queue.rs:86` | `0` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 105 | `core/src/persistence/task_queue.rs:87` | `2` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 106 | `core/src/plan/runner.rs:42` | `0` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 107 | `core/src/plan/runner.rs:42` | `1` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 108 | `core/src/plan/runner.rs:678` | `5` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 109 | `core/src/pyengine/sidecar.rs:1080` | `12` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 110 | `core/src/pyengine/sidecar.rs:1290` | `200` | magic | 改常量/令牌/i18n | 轮询/退避间隔：应提取为 `*_INTERVAL_MS` 常量。 |
| 111 | `core/src/research/pipeline.rs:133` | `10.0` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 112 | `core/src/research/pipeline.rs:188` | `0` | magic | 改常量/令牌/i18n | 哨兵值（初值/步长/下界）：可命名 `INITIAL_*`/`MIN_*` 常量，命名后仍有语义价值，故不登记。 |
| 113 | `core/src/review/base_branch.rs:231` | `10` | magic | 改常量/令牌/i18n | 轮询/退避间隔：应提取为 `*_INTERVAL_MS` 常量。 |
| 114 | `core/src/sandbox/provider.rs:244` | `30` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 115 | `core/src/sandbox/runtime.rs:164` | `3` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 116 | `core/src/sandbox/runtime.rs:499` | `20` | magic | 改常量/令牌/i18n | 轮询/退避间隔：应提取为 `*_INTERVAL_MS` 常量。 |
| 117 | `core/src/schedule/mod.rs:124` | `5` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 118 | `core/src/schedule/runner.rs:62` | `50` | magic | 改常量/令牌/i18n | 取值上下界：上/下界应提取为 `MIN_*`/`MAX_*` 常量。 |
| 119 | `core/src/schedule/runner.rs:281` | `5` | magic | 改常量/令牌/i18n | 轮询/退避间隔：应提取为 `*_INTERVAL_MS` 常量。 |
| 120 | `core/src/security/exec.rs:378` | `3` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 121 | `core/src/skills/loader.rs:538` | `1` | magic | 改常量/令牌/i18n | 预分配容量：应提取为 `*_CAPACITY` 常量或改用 `len()` 推导。 |
| 122 | `core/src/skills/plugin_bridge.rs:270` | `1` | magic | 改常量/令牌/i18n | 预分配容量：应提取为 `*_CAPACITY` 常量或改用 `len()` 推导。 |
| 123 | `core/src/tactics/sim.rs:247` | `1.0` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 124 | `core/src/tactics/sim.rs:309` | `1` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 125 | `core/src/tactics/sim.rs:321` | `0.5` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 126 | `core/src/team/bridge.rs:422` | `1` | magic | 改常量/令牌/i18n | 取值上下界：上/下界应提取为 `MIN_*`/`MAX_*` 常量。 |
| 127 | `core/src/team/bridge.rs:422` | `64` | magic | 改常量/令牌/i18n | 取值上下界：上/下界应提取为 `MIN_*`/`MAX_*` 常量。 |
| 128 | `core/src/tools/audio.rs:72` | `512` | magic | 改常量/令牌/i18n | 预分配容量：应提取为 `*_CAPACITY` 常量或改用 `len()` 推导。 |
| 129 | `core/src/tools/audio.rs:122` | `300` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 130 | `core/src/tools/audio.rs:148` | `180` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 131 | `core/src/tools/baota.rs:145` | `20` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 132 | `core/src/tools/builtin/browser.rs:33` | `1200` | magic | 改常量/令牌/i18n | 轮询/退避间隔：应提取为 `*_INTERVAL_MS` 常量。 |
| 133 | `core/src/tools/builtin/browser.rs:101` | `9222` | port | 改常量/令牌/i18n | 端口：应提取为 `DEFAULT_*_PORT` 常量或配置项。 |
| 134 | `core/src/tools/builtin/web.rs:105` | `1` | magic | 改常量/令牌/i18n | 取值上下界：上/下界应提取为 `MIN_*`/`MAX_*` 常量。 |
| 135 | `core/src/tools/builtin/web.rs:105` | `900` | magic | 改常量/令牌/i18n | 取值上下界：上/下界应提取为 `MIN_*`/`MAX_*` 常量。 |
| 136 | `core/src/tools/code.rs:151` | `120` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 137 | `core/src/tools/computer_use.rs:1417` | `1024` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 138 | `core/src/tools/computer_use.rs:1417` | `256` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 139 | `core/src/tools/frame_diff.rs:95` | `1024` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 140 | `core/src/tools/frame_diff.rs:95` | `256` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 141 | `core/src/tools/frame_diff.rs:109` | `4` | magic | 改常量/令牌/i18n | 预分配容量：应提取为 `*_CAPACITY` 常量或改用 `len()` 推导。 |
| 142 | `core/src/tools/manim_video.rs:735` | `100` | magic | 改常量/令牌/i18n | 轮询/退避间隔：应提取为 `*_INTERVAL_MS` 常量。 |
| 143 | `core/src/tools/manim_video.rs:763` | `30` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 144 | `core/src/tools/media.rs:569` | `15` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 145 | `core/src/tools/media.rs:570` | `120` | magic | 改常量/令牌/i18n | 超时/等待秒数：应提取为 `*_TIMEOUT_SECS` 常量。 |
| 146 | `core/src/tools/media.rs:572` | `5` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 147 | `core/src/tools/reliability.rs:1216` | `255` | magic | 改常量/令牌/i18n | SQL 结果集列下标：应按列名取值或提取 `COL_*` 常量。 |
| 148 | `core/src/tools/reliability.rs:1216` | `5` | magic | 改常量/令牌/i18n | SQL 结果集列下标：应按列名取值或提取 `COL_*` 常量。 |
| 149 | `core/src/tools/reliability.rs:1217` | `6` | magic | 改常量/令牌/i18n | SQL 结果集列下标：应按列名取值或提取 `COL_*` 常量。 |
| 150 | `core/src/tools/reliability.rs:1218` | `7` | magic | 改常量/令牌/i18n | SQL 结果集列下标：应按列名取值或提取 `COL_*` 常量。 |
| 151 | `core/src/tools/video_gen.rs:391` | `5000` | magic | 改常量/令牌/i18n | 缺省值：应提取为 `DEFAULT_*` 常量。 |
| 152 | `core/src/tools/video_gen.rs:395` | `480` | magic | 改常量/令牌/i18n | 缺省值：应提取为 `DEFAULT_*` 常量。 |
| 153 | `core/src/tools/workbench_control.rs:234` | `20` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 154 | `core/src/tools/workbench_control.rs:234` | `200` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 155 | `core/src/usage/query_service.rs:252` | `1` | magic | 改常量/令牌/i18n | 哨兵值（初值/步长/下界）：可命名 `INITIAL_*`/`MIN_*` 常量，命名后仍有语义价值，故不登记。 |
| 156 | `core/src/vision/system_ocr.rs:163` | `0` | magic | 改常量/令牌/i18n | 缺省值：应提取为 `DEFAULT_*` 常量。 |

#### server（105 条）

| # | 位置 | 字面量 | 类型 | 判定 | 理由 |
|---|---|---|---|---|---|
| 1 | `server/app/account_static/account.js:875` | `5` | magic | 必须登记 | HTML 字符串内的 `colspan="5"`，列数由表格结构决定，字符串模板里无法引用常量。 |
| 2 | `server/app/account_static/account.js:1466` | `http://www.w3.org/2000/svg` | url | 必须登记 | SVG 命名空间 URI，W3C 规范值。 |
| 3 | `server/app/account_static/index.html:93` | `example.com` | domain | 必须登记 | RFC 2606 保留示例域，邮箱输入框占位符。 |
| 4 | `server/app/account_static/index.html:318` | `https://…` | url | 必须登记 | 占位符文案 `https://… 或留空清除` 中的省略号示意，不是网络地址；门禁按 URL 前缀命中。 |
| 5 | `server/app/admin_static/admin.js:521` | `https://api.deepseek.com` | url | 必须登记 | 运营台「上游地址」输入框的示例占位符，需与真实供应商域名一致。 |
| 6 | `server/app/admin_static/admin.js:659` | `1000` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 7 | `server/app/admin_static/admin.js:979` | `example.com` | domain | 必须登记 | RFC 2606 保留示例域，授权邮箱占位符。 |
| 8 | `server/app/admin_static/admin.js:1068` | `12` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 9 | `server/app/billing/accounts.py:258` | `200` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 10 | `server/app/billing/admin_api.py:71` | `1000` | magic | 改常量/令牌/i18n | 校验边界：`ge`/`le`/`max_length` 应提取为边界常量。 |
| 11 | `server/app/billing/admin_api.py:72` | `40` | magic | 改常量/令牌/i18n | 校验边界：`ge`/`le`/`max_length` 应提取为边界常量。 |
| 12 | `server/app/billing/admin_api.py:106` | `1000000000000` | magic | 改常量/令牌/i18n | 校验边界：`ge`/`le`/`max_length` 应提取为边界常量。 |
| 13 | `server/app/billing/admin_api.py:107` | `100000000` | magic | 改常量/令牌/i18n | 校验边界：`ge`/`le`/`max_length` 应提取为边界常量。 |
| 14 | `server/app/billing/admin_api.py:108` | `100` | magic | 改常量/令牌/i18n | 校验边界：`ge`/`le`/`max_length` 应提取为边界常量。 |
| 15 | `server/app/billing/admin_api.py:116` | `365` | magic | 改常量/令牌/i18n | 校验边界：`ge`/`le`/`max_length` 应提取为边界常量。 |
| 16 | `server/app/billing/admin_api.py:135` | `500` | magic | 改常量/令牌/i18n | 校验边界：`ge`/`le`/`max_length` 应提取为边界常量。 |
| 17 | `server/app/billing/admin_api.py:135` | `5000` | magic | 改常量/令牌/i18n | 校验边界：`ge`/`le`/`max_length` 应提取为边界常量。 |
| 18 | `server/app/billing/admin_api.py:137` | `200` | magic | 改常量/令牌/i18n | 校验边界：`ge`/`le`/`max_length` 应提取为边界常量。 |
| 19 | `server/app/billing/admin_api.py:153` | `100000` | magic | 改常量/令牌/i18n | 校验边界：`ge`/`le`/`max_length` 应提取为边界常量。 |
| 20 | `server/app/billing/admin_api.py:190` | `30000` | magic | 改常量/令牌/i18n | 超时：应提取为超时常量或配置项。 |
| 21 | `server/app/billing/admin_api.py:362` | `50` | magic | 改常量/令牌/i18n | 分页缺省值/上限：应提取为分页常量。 |
| 22 | `server/app/billing/admin_api.py:429` | `0` | magic | 改常量/令牌/i18n | 设备上限缺省：应提取为 `DEFAULT_MAX_DEVICES` 常量。 |
| 23 | `server/app/billing/admin_api.py:429` | `1` | magic | 改常量/令牌/i18n | 设备上限缺省：应提取为 `DEFAULT_MAX_DEVICES` 常量。 |
| 24 | `server/app/billing/admin_api.py:661` | `http://admin.local` | url | 必须登记 | 内部幂等作用域的合成基址（不是可配置端点），换成常量只是把假域名搬到别处。 |
| 25 | `server/app/billing/admin_api.py:1208` | `0.8` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 26 | `server/app/billing/admin_api.py:1633` | `300` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 27 | `server/app/billing/migrate.py:468` | `1` | magic | 改常量/令牌/i18n | 哨兵值（初值/步长/下界）：可命名 `INITIAL_*`/`MIN_*` 常量，命名后仍有语义价值，故不登记。 |
| 28 | `server/app/billing/migrate.py:469` | `0` | magic | 改常量/令牌/i18n | 哨兵值（初值/步长/下界）：可命名 `INITIAL_*`/`MIN_*` 常量，命名后仍有语义价值，故不登记。 |
| 29 | `server/app/billing/migrate.py:469` | `0.8` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 30 | `server/app/billing/receipts.py:18` | `0` | magic | 改常量/令牌/i18n | 哨兵值（初值/步长/下界）：可命名 `INITIAL_*`/`MIN_*` 常量，命名后仍有语义价值，故不登记。 |
| 31 | `server/app/billing/recharge_bonus.py:45` | `0` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 32 | `server/app/billing/referrals.py:95` | `200` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 33 | `server/app/billing/tier_gate.py:48` | `0` | magic | 改常量/令牌/i18n | 哨兵值（初值/步长/下界）：可命名 `INITIAL_*`/`MIN_*` 常量，命名后仍有语义价值，故不登记。 |
| 34 | `server/app/billing/tier_gate.py:130` | `1` | magic | 改常量/令牌/i18n | 哨兵值（初值/步长/下界）：可命名 `INITIAL_*`/`MIN_*` 常量，命名后仍有语义价值，故不登记。 |
| 35 | `server/app/commerce/api.py:192` | `200` | magic | 改常量/令牌/i18n | 分页缺省值/上限：应提取为分页常量。 |
| 36 | `server/app/commerce/api.py:192` | `50` | magic | 改常量/令牌/i18n | 分页缺省值/上限：应提取为分页常量。 |
| 37 | `server/app/commerce/console/console.js:36` | `4200` | magic | 改常量/令牌/i18n | 超时：应提取为超时常量或配置项。 |
| 38 | `server/app/commerce/console/console.js:536` | `0` | magic | 改常量/令牌/i18n | 哨兵值（初值/步长/下界）：可命名 `INITIAL_*`/`MIN_*` 常量，命名后仍有语义价值，故不登记。 |
| 39 | `server/app/commerce/console/console.js:542` | `100` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 40 | `server/app/commerce/store.py:34` | `200` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 41 | `server/app/commerce/store.py:173` | `80` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 42 | `server/app/commerce/store.py:176` | `400` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 43 | `server/app/commerce/store.py:282` | `64` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 44 | `server/app/commerce/store.py:478` | `0` | magic | 改常量/令牌/i18n | 哨兵值（初值/步长/下界）：可命名 `INITIAL_*`/`MIN_*` 常量，命名后仍有语义价值，故不登记。 |
| 45 | `server/app/commerce/store.py:629` | `120` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 46 | `server/app/commerce/store.py:631` | `1000000` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 47 | `server/app/commerce/store.py:690` | `50` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 48 | `server/app/commerce/store.py:694` | `1` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 49 | `server/app/desktop_license.py:240` | `0` | magic | 改常量/令牌/i18n | 设备上限缺省：应提取为 `DEFAULT_MAX_DEVICES` 常量。 |
| 50 | `server/app/desktop_license.py:240` | `1` | magic | 改常量/令牌/i18n | 设备上限缺省：应提取为 `DEFAULT_MAX_DEVICES` 常量。 |
| 51 | `server/app/extended.py:552` | `30000` | magic | 改常量/令牌/i18n | 超时：应提取为超时常量或配置项。 |
| 52 | `server/app/gateway/api.py:56` | `0` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 53 | `server/app/gateway/api.py:487` | `50` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 54 | `server/app/gateway/auth.py:79` | `0` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 55 | `server/app/gateway/auth.py:88` | `1` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 56 | `server/app/gateway/auth.py:88` | `60` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 57 | `server/app/gateway/channels.py:44` | `4.0` | magic | 改常量/令牌/i18n | 超时：应提取为超时常量或配置项。 |
| 58 | `server/app/gateway/channels.py:44` | `8.0` | magic | 改常量/令牌/i18n | 超时：应提取为超时常量或配置项。 |
| 59 | `server/app/gateway/channels.py:46` | `1000` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 60 | `server/app/gateway/channels.py:76` | `15.0` | magic | 改常量/令牌/i18n | 超时：应提取为超时常量或配置项。 |
| 61 | `server/app/gateway/console/console.js:173` | `store.org` | domain | 必须登记 | 词法误报：`store.org` 是 JS 对象属性访问，不是域名；改成 `store['org']` 只会降低可读性。 |
| 62 | `server/app/gateway/console/index.html:193` | `127.0.0.1` | ip | 必须登记 | 控制台连接向导的示例基址，属 UI 文案。 |
| 63 | `server/app/gateway/console/index.html:193` | `http://127.0.0.1:8000` | url | 必须登记 | 同上：整条示例 URL 用于说明本机网关地址。 |
| 64 | `server/app/gateway/metering.py:62` | `0` | magic | 改常量/令牌/i18n | 哨兵值（初值/步长/下界）：可命名 `INITIAL_*`/`MIN_*` 常量，命名后仍有语义价值，故不登记。 |
| 65 | `server/app/gateway/store.py:310` | `100` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 66 | `server/app/gateway/store.py:317` | `1` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 67 | `server/app/gateway/store.py:317` | `500` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 68 | `server/app/gateway/store.py:334` | `0` | magic | 改常量/令牌/i18n | 条数上限/缺省：应提取为分页/条数常量。 |
| 69 | `server/app/main.py:233` | `30000` | magic | 改常量/令牌/i18n | 超时：应提取为超时常量或配置项。 |
| 70 | `server/app/marketplace/api.py:372` | `100` | magic | 改常量/令牌/i18n | 分页缺省值/上限：应提取为分页常量。 |
| 71 | `server/app/marketplace/api.py:372` | `20` | magic | 改常量/令牌/i18n | 分页缺省值/上限：应提取为分页常量。 |
| 72 | `server/app/marketplace/api.py:391` | `1` | magic | 改常量/令牌/i18n | 哨兵值（初值/步长/下界）：可命名 `INITIAL_*`/`MIN_*` 常量，命名后仍有语义价值，故不登记。 |
| 73 | `server/app/multitenant/api.py:535` | `200` | magic | 改常量/令牌/i18n | 分页缺省值/上限：应提取为分页常量。 |
| 74 | `server/app/multitenant/api.py:535` | `50` | magic | 改常量/令牌/i18n | 分页缺省值/上限：应提取为分页常量。 |
| 75 | `server/app/rewards.py:168` | `1` | magic | 改常量/令牌/i18n | 哨兵值（初值/步长/下界）：可命名 `INITIAL_*`/`MIN_*` 常量，命名后仍有语义价值，故不登记。 |
| 76 | `server/app/rewards.py:214` | `8` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 77 | `server/app/rewards.py:385` | `300` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 78 | `server/app/rewards.py:385` | `4` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 79 | `server/scripts/gateway_smoke.py:46` | `127.0.0.1` | ip | 必须登记 | 回环地址字面量：`sock.bind(("127.0.0.1", 0))` 需要它。 |
| 80 | `server/scripts/gateway_smoke.py:92` | `http://127.0.0.1` | url | 必须登记 | 本机服务基址，运行期再拼端口。 |
| 81 | `server/scripts/gateway_smoke.py:97` | `120` | magic | 改常量/令牌/i18n | 超时：应提取为超时常量或配置项。 |
| 82 | `server/scripts/gateway_smoke.py:152` | `0.1` | magic | 改常量/令牌/i18n | 轮询/退避间隔：应提取为 `*_INTERVAL_MS` 常量。 |
| 83 | `server/scripts/gateway_smoke.py:188` | `10000` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 84 | `server/scripts/gateway_smoke.py:201` | `https://api.deepseek.com` | url | 必须登记 | 冒烟脚本里的上游示例地址，需与真实供应商域名一致。 |
| 85 | `server/scripts/gateway_smoke.py:340` | `0` | magic | 改常量/令牌/i18n | 哨兵值（初值/步长/下界）：可命名 `INITIAL_*`/`MIN_*` 常量，命名后仍有语义价值，故不登记。 |
| 86 | `server/scripts/gateway_smoke.py:475` | `5` | magic | 改常量/令牌/i18n | 超时：应提取为超时常量或配置项。 |
| 87 | `server/scripts/marketplace_purchase_states.py:37` | `127.0.0.1` | ip | 必须登记 | 回环地址字面量，用于在本机起临时服务。 |
| 88 | `server/scripts/marketplace_purchase_states.py:98` | `http://127.0.0.1` | url | 必须登记 | 本机服务基址，运行期再拼端口。 |
| 89 | `server/scripts/marketplace_purchase_states.py:105` | `30` | magic | 改常量/令牌/i18n | 超时：应提取为超时常量或配置项。 |
| 90 | `server/scripts/marketplace_purchase_states.py:112` | `0.1` | magic | 改常量/令牌/i18n | 轮询/退避间隔：应提取为 `*_INTERVAL_MS` 常量。 |
| 91 | `server/scripts/marketplace_purchase_states.py:133` | `https://gateway.example.invalid/v1` | url | 必须登记 | RFC 2606 保留测试域（`.invalid`），用来构造不可达上游。 |
| 92 | `server/scripts/marketplace_purchase_states.py:295` | `10` | magic | 改常量/令牌/i18n | 超时：应提取为超时常量或配置项。 |
| 93 | `server/scripts/marketplace_smoke.py:32` | `127.0.0.1` | ip | 必须登记 | 回环地址字面量，用于在本机起临时服务。 |
| 94 | `server/scripts/marketplace_smoke.py:93` | `http://127.0.0.1` | url | 必须登记 | 本机服务基址，运行期再拼端口。 |
| 95 | `server/scripts/marketplace_smoke.py:100` | `30` | magic | 改常量/令牌/i18n | 超时：应提取为超时常量或配置项。 |
| 96 | `server/scripts/marketplace_smoke.py:107` | `0.1` | magic | 改常量/令牌/i18n | 轮询/退避间隔：应提取为 `*_INTERVAL_MS` 常量。 |
| 97 | `server/scripts/marketplace_smoke.py:154` | `1000` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 98 | `server/scripts/marketplace_smoke.py:154` | `365` | magic | 改常量/令牌/i18n | 数值参数：应提取为命名常量或配置项。 |
| 99 | `server/scripts/marketplace_smoke.py:284` | `10` | magic | 改常量/令牌/i18n | 超时：应提取为超时常量或配置项。 |
| 100 | `server/scripts/run_tier_grants.py:47` | `30000` | magic | 改常量/令牌/i18n | 超时：应提取为超时常量或配置项。 |
| 101 | `server/scripts/run_tier_grants.py:77` | `1` | magic | 改常量/令牌/i18n | 哨兵值（初值/步长/下界）：可命名 `INITIAL_*`/`MIN_*` 常量，命名后仍有语义价值，故不登记。 |
| 102 | `server/scripts/spawn_server.py:21` | `5` | magic | 改常量/令牌/i18n | 超时：应提取为超时常量或配置项。 |
| 103 | `server/scripts/spawn_server.py:27` | `3` | magic | 改常量/令牌/i18n | 文本字段下标（命令输出解析）：应改用命名下标或结构化解析。 |
| 104 | `server/scripts/spawn_server.py:31` | `4` | port | 改常量/令牌/i18n | 文本字段下标（命令输出解析）：应改用命名下标或结构化解析。 |
| 105 | `server/scripts/spawn_server.py:84` | `0.2` | magic | 改常量/令牌/i18n | 轮询/退避间隔：应提取为 `*_INTERVAL_MS` 常量。 |

#### website（15 条）

| # | 位置 | 字面量 | 类型 | 判定 | 理由 |
|---|---|---|---|---|---|
| 1 | `website/activate.html:18` | `https://schema.org` | url | 必须登记 | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 2 | `website/activate.html:87` | `example.com` | domain | 必须登记 | RFC 2606 保留示例域，作为收件邮箱输入框的 `placeholder` 文案。 |
| 3 | `website/assets.html:18` | `https://schema.org` | url | 必须登记 | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 4 | `website/changelog.html:18` | `https://schema.org` | url | 必须登记 | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 5 | `website/checkout.html:18` | `https://schema.org` | url | 必须登记 | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 6 | `website/checkout.html:107` | `example.com` | domain | 必须登记 | 同上：结算页收件邮箱占位符。 |
| 7 | `website/docs.html:18` | `https://schema.org` | url | 必须登记 | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 8 | `website/download.html:18` | `https://schema.org` | url | 必须登记 | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 9 | `website/field-notes.html:18` | `https://schema.org` | url | 必须登记 | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 10 | `website/index.html:23` | `https://schema.org` | url | 必须登记 | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 11 | `website/license.html:18` | `https://schema.org` | url | 必须登记 | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 12 | `website/market.html:18` | `https://schema.org` | url | 必须登记 | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 13 | `website/omnipilot.html:18` | `https://schema.org` | url | 必须登记 | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 14 | `website/pro.html:18` | `https://schema.org` | url | 必须登记 | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 15 | `website/product.html:18` | `https://schema.org` | url | 必须登记 | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |

#### webui（4 条）

| # | 位置 | 字面量 | 类型 | 判定 | 理由 |
|---|---|---|---|---|---|
| 1 | `webui/src/composables/useToasts.ts:31` | `0` | magic | 改常量/令牌/i18n | 下界钳制：`Math.max(0, ...)` 的 0 表示「不设下限」，可命名 `MIN_WAIT_MS`。 |
| 2 | `webui/src/lib/describeError.ts:67` | `404` | magic | 必须登记 | HTTP 404 作为错误文本识别特征写在正则里（`/not found\|no such\|404/i`），属协议常量。 |
| 3 | `webui/src/utils/chat/historyAutoRetry.ts:37` | `0` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |
| 4 | `webui/src/utils/chat/historyAutoRetry.ts:47` | `1` | magic | 改常量/令牌/i18n | 重试参数：应提取为重试策略常量。 |

### 3.4 边界判断：待定 = 0，但有 3 条需要写明依据

「待定」用于**判断依据不足**的条目；本轮 280 条都能落到确定判据上，所以没有待定。
但下面 3 条是可争议的，依据写在这里，便于复核时直接推翻：

| 位置 | 判定 | 依据 | 反方意见与代价 |
|---|---|---|---|
| `core/src/doctor/tests.rs:634`（`30`，测试里的 sleep） | 改常量 | 它在 `#[cfg(test)]` 模块内，不是产品常量；命名常量不会误导谁。 | 若认为测试代码本就不该进门禁，应改**扫描器口径**（排除 `tests.rs`），而不是在基线里登记一条永久噪声。 |
| `server/app/billing/admin_api.py:661`（`http://admin.local`） | 必须登记 | 它是幂等作用域的合成基址，不是可配置端点；提成常量只是把假域名换个位置写死。 | 若后续把它改成配置项/环境变量，本条应立刻 `prune`，不要续期。 |
| `server/app/account_static/account.js:875`（`colspan="5"`） | 必须登记 | 列数写在 HTML 字符串模板里，模板内引用不到 JS 常量。 | 若表格改为由数组渲染（列数可推导），本条应 `prune`。 |

## 4. 只登记判为「必须登记」的 47 条

| # | 文件 | 字面量 | 理由 |
|---|---|---|---|
| 1 | `core/src/gateway/custom_providers.rs` | `403` | HTTP 状态码分支 `403 => {...}`；值是协议约定，扫描器的 status 上下文豁免未覆盖该行。 |
| 2 | `core/src/gateway/custom_providers.rs` | `408` | HTTP 状态码分支 `408 \| 504 => ("timeout", "retry_later")`；值是协议约定，扫描器的 status 上下文豁免未覆盖该行。 |
| 3 | `core/src/gateway/custom_providers.rs` | `504` | HTTP 状态码分支 `408 \| 504 => ("timeout", "retry_later")`；值是协议约定，扫描器的 status 上下文豁免未覆盖该行。 |
| 4 | `core/src/gateway/custom_providers.rs` | `429` | HTTP 状态码分支 `429 => ("rate_limited_or_quota", "check_quota")`；值是协议约定，扫描器的 status 上下文豁免未覆盖该行。 |
| 5 | `core/src/gateway/custom_providers.rs` | `400` | HTTP 状态码分支 `400 if lower.contains("model")`；值是协议约定，扫描器的 status 上下文豁免未覆盖该行。 |
| 6 | `core/src/gateway/desktop.rs` | `2402` | 桌面桥错误码 `UNSUPPORTED_ACTION`：与 `DesktopError` 变体一一对应，值由协议约定。 |
| 7 | `core/src/gateway/desktop.rs` | `2403` | 桌面桥错误码 `ACTION_DENIED`：与 `DesktopError` 变体一一对应，值由协议约定。 |
| 8 | `core/src/gateway/desktop.rs` | `2404` | 桌面桥错误码 `WINDOW_NOT_FOUND`：与 `DesktopError` 变体一一对应，值由协议约定。 |
| 9 | `core/src/gateway/desktop.rs` | `2405` | 桌面桥错误码 `ACTION_TIMEOUT`：与 `DesktopError` 变体一一对应，值由协议约定。 |
| 10 | `core/src/gateway/desktop.rs` | `2406` | 桌面桥错误码 `ELEMENT_NOT_FOUND`：与 `DesktopError` 变体一一对应，值由协议约定。 |
| 11 | `core/src/gateway/desktop.rs` | `2407` | 桌面桥错误码 `DESKTOP_NOT_RUNNING`：与 `DesktopError` 变体一一对应，值由协议约定。 |
| 12 | `core/src/gateway/memory_import.rs` | `3` | 类型级数组长度 `[(&str, &str, &[String]); 3]`，长度参与类型，无法用常量表达。 |
| 13 | `core/src/model/preflight.rs` | `127.0.0.1` | 回环判定 `matches!(host, "127.0.0.1" \| "localhost" \| "::1")` 需要字面量参与比较。 |
| 14 | `server/app/account_static/account.js` | `5` | HTML 字符串内的 `colspan="5"`，列数由表格结构决定，字符串模板里无法引用常量。 |
| 15 | `server/app/account_static/account.js` | `http://www.w3.org/2000/svg` | SVG 命名空间 URI，W3C 规范值。 |
| 16 | `server/app/account_static/index.html` | `example.com` | RFC 2606 保留示例域，邮箱输入框占位符。 |
| 17 | `server/app/account_static/index.html` | `https://…` | 占位符文案 `https://… 或留空清除` 中的省略号示意，不是网络地址；门禁按 URL 前缀命中。 |
| 18 | `server/app/admin_static/admin.js` | `https://api.deepseek.com` | 运营台「上游地址」输入框的示例占位符，需与真实供应商域名一致。 |
| 19 | `server/app/admin_static/admin.js` | `example.com` | RFC 2606 保留示例域，授权邮箱占位符。 |
| 20 | `server/app/billing/admin_api.py` | `http://admin.local` | 内部幂等作用域的合成基址（不是可配置端点），换成常量只是把假域名搬到别处。 |
| 21 | `server/app/gateway/console/console.js` | `store.org` | 词法误报：`store.org` 是 JS 对象属性访问，不是域名；改成 `store['org']` 只会降低可读性。 |
| 22 | `server/app/gateway/console/index.html` | `127.0.0.1` | 控制台连接向导的示例基址，属 UI 文案。 |
| 23 | `server/app/gateway/console/index.html` | `http://127.0.0.1:8000` | 同上：整条示例 URL 用于说明本机网关地址。 |
| 24 | `server/scripts/gateway_smoke.py` | `127.0.0.1` | 回环地址字面量：`sock.bind(("127.0.0.1", 0))` 需要它。 |
| 25 | `server/scripts/gateway_smoke.py` | `http://127.0.0.1` | 本机服务基址，运行期再拼端口。 |
| 26 | `server/scripts/gateway_smoke.py` | `https://api.deepseek.com` | 冒烟脚本里的上游示例地址，需与真实供应商域名一致。 |
| 27 | `server/scripts/marketplace_purchase_states.py` | `127.0.0.1` | 回环地址字面量，用于在本机起临时服务。 |
| 28 | `server/scripts/marketplace_purchase_states.py` | `http://127.0.0.1` | 本机服务基址，运行期再拼端口。 |
| 29 | `server/scripts/marketplace_purchase_states.py` | `https://gateway.example.invalid/v1` | RFC 2606 保留测试域（`.invalid`），用来构造不可达上游。 |
| 30 | `server/scripts/marketplace_smoke.py` | `127.0.0.1` | 回环地址字面量，用于在本机起临时服务。 |
| 31 | `server/scripts/marketplace_smoke.py` | `http://127.0.0.1` | 本机服务基址，运行期再拼端口。 |
| 32 | `website/activate.html` | `https://schema.org` | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 33 | `website/activate.html` | `example.com` | RFC 2606 保留示例域，作为收件邮箱输入框的 `placeholder` 文案。 |
| 34 | `website/assets.html` | `https://schema.org` | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 35 | `website/changelog.html` | `https://schema.org` | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 36 | `website/checkout.html` | `https://schema.org` | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 37 | `website/checkout.html` | `example.com` | 同上：结算页收件邮箱占位符。 |
| 38 | `website/docs.html` | `https://schema.org` | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 39 | `website/download.html` | `https://schema.org` | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 40 | `website/field-notes.html` | `https://schema.org` | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 41 | `website/index.html` | `https://schema.org` | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 42 | `website/license.html` | `https://schema.org` | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 43 | `website/market.html` | `https://schema.org` | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 44 | `website/omnipilot.html` | `https://schema.org` | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 45 | `website/pro.html` | `https://schema.org` | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 46 | `website/product.html` | `https://schema.org` | JSON-LD 的 `@context` 必须是 Schema.org 规范的绝对 URI，既不能相对化也不能令牌化。 |
| 47 | `webui/src/lib/describeError.ts` | `404` | HTTP 404 作为错误文本识别特征写在正则里（`/not found\|no such\|404/i`），属协议常量。 |

`change_log` 里这 47 条每条都有独立的 `action=add` 记录（`source_check` 指向该行，
`evidence` 指向本文件 §4）。它们与「一次入账 300 条」的区别：

- 300 是门禁报出的**所有**新键；47 是逐条判断后确认「无法通过源码改写消除」的子集；
- 剩余 233 条全部判为「改常量/令牌/i18n」，**保持红灯**，不写进基线；
- 同时 prune 掉 44 条失效条目，基线总量 954 → 957，净增 3 条，而不是 +300。

## 5. 最终读数

```
C:/Python314/python.exe scripts/check-hardcoded-values.py
# exit=1  SCANNED=1734
# hits=1576  baseline=1244  new=332（实例）/ 233（去重键）  fixture=172
# 基线失效 0 条（prune 前 43 + 本轮改常量新增 1 = 44 条已全部清理）
# BASELINE_CAP entries=957 cap=957

C:/Python314/python.exe scripts/check-hardcoded-values.py --self-test
# [SELFTEST OK]，exit=0
```

红灯的成因是明确的：233 个新键全部判为「改常量/令牌/i18n」，源码尚未改，
所以 `new=332`（实例）不为 0，脚本按设计返回 1。这不是放宽失败，也不是登记遗漏——
没有一条「必须登记」的键留在 new 里（47 条已入基线，复核见 `BASELINE_CAP` 与 `[FAIL]` 行数 0）。

### 5.1 第二轮：把 233 条判为「改常量/令牌/i18n」的键真正改掉之后的读数

只改源码（提取具名常量 / CSS 令牌），未新增任何基线条目，未上调 `baseline_cap`，
未使用 `--prune-stale`：

```
C:/Python314/python.exe scripts/check-hardcoded-values.py
# exit=0  SCANNED=1734
# hits=1239  baseline=1239  new=0  fixture=170，基线失效 0 条
# BASELINE_CAP entries=956 cap=956
```

逐目录（每批改完即重跑，不是只在最后跑一次）：

| 批次 | 改动键数 | 改动后 hits | baseline | new | fixture | 失效 | entries/cap |
|---|---|---|---|---|---|---|---|
| 起点 | — | 1576 | 1244 | 332 | 172 | 0 | 957/957 |
| webui | 3 | 1569 | 1244 | 325 | 172 | 0 | 957/957 |
| server | 87 | 1432 | 1244 | 188 | 172 | 0 | 957/957 |
| core | 143 | 1239 | 1239 | 0 | 170 | 0 | 956/956 |

合计实改 233 条（core 143 / server 87 / webui 3 / website 0），仍红 0 条。
website 的 15 条在 §3.2 中已全部判为「必须登记」，本来就不在「改常量」清单里，故无可改项。

`entries` 只减 1（957 → 956）：唯一新增 prune 见 §6。47 条「必须登记」条目一条未动。

`fixture` 172 → 170 是 core 批次的副产物：`tools/*` 与 `plan/runner` 里被替换的字面量
有两处落在 `#[cfg(test)]` 区，模块级 `const` 对测试同样可见，于是这两处从 `test-fixture`
计数里消失。`fixture` 不参与 `hits`/`baseline` 匹配，对结论无影响，但它确实变了，
所以在此显式记下，而不是让它静默漂移。

## 6. 第二轮源码治理引起的 prune（2026-11-15）

把 `core/src/agent/tool_cycle.rs` 的 `resolve("[[budget:standard]]", 1, 0)` 改成
`resolve(..., ONE_MEMBER, NO_MEMBERS)` 之后，该文件里不再出现裸 `1`，基线里的
`tool_cycle.rs / 1` 失去命中。按「基线只收缩」的语义移除，`baseline_cap` 同步 957 → 956。

| 文件 | 字面量 | 归因 |
|---|---|---|
| `core/src/agent/tool_cycle.rs` | `1` | 本轮改为具名哨兵 `ONE_MEMBER` / `NO_MEMBERS`，裸 `1` 消失 |

这不是「为了变绿而删」：该条目的源码命中已被常量替代，保留它只会让 `baseline` 计数虚高。
