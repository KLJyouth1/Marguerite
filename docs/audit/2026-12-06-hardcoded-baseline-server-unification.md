# 硬编码基线登记（2026-12-06 · 本地与服务器双向统一）

## 背景

本轮把本地未提交改进与生产服务器 `45.207.195.85` 上 `/opt/marguerite-server` 的**实际带外改动**做成统一：
取回服务器独有的 `deploy_api.py` / `ops_api.py`，并回服务器版的 `main.py` / `sqlcompat.py` /
`extended.py` / `billing/migrate.py` / `site_migrate.py` / `multitenant/db.py`，同时恢复运营后台
`admin_static/index.html` 的 `eco-bridge` / `pay-bridge` 区块与服务器版 `admin.js`。

这些文件此前不在本地工作树里，因此它们的字面量从未进入 `scripts/check-hardcoded-values.py` 的
基线；统一后门禁实测报 `new=25` 个唯一 `(file, line_pattern)` 键。按基线策略逐条 `add` 登记，
并写 `change_log`；`baseline_cap` 随条目数等量上调并填写 `raised_by` / `raised_reason`。

## 逐条登记（25 条）

| 文件 | 类别 | 字面量 | 首次命中行 |
|---|---|---|---|
| `server/app/admin_static/admin.js` | domain | `marguerite.example.com` | 1864 |
| `server/app/admin_static/index.html` | url | `https://api.hyperswitch.io` | 201 |
| `server/app/admin_static/index.html` | url | `https://域名/api/payments/alipay/callback` | 197 |
| `server/app/admin_static/index.html` | url | `https://域名/api/payments/wechat/callback` | 191 |
| `server/app/deploy_api.py` | magic | `1048576` | 179 |
| `server/app/deploy_api.py` | magic | `120` | 93 |
| `server/app/deploy_api.py` | magic | `15` | 69 |
| `server/app/deploy_api.py` | magic | `200` | 124 |
| `server/app/deploy_api.py` | port | `22` | 55 |
| `server/app/deploy_api.py` | magic | `30` | 123 |
| `server/app/deploy_api.py` | magic | `300` | 190 |
| `server/app/deploy_api.py` | port | `512` | 57 |
| `server/app/deploy_api.py` | magic | `60` | 213 |
| `server/app/deploy_api.py` | magic | `600` | 203 |
| `server/app/deploy_api.py` | port | `64` | 56 |
| `server/app/deploy_api.py` | port | `65535` | 55 |
| `server/app/extended.py` | magic | `600` | 1031 |
| `server/app/ops_api.py` | magic | `124` | 44 |
| `server/app/ops_api.py` | magic | `15` | 142 |
| `server/app/ops_api.py` | port | `20` | 80 |
| `server/app/ops_api.py` | magic | `20000` | 42 |
| `server/app/ops_api.py` | magic | `30` | 37 |
| `server/app/ops_api.py` | magic | `60` | 97 |
| `server/app/ops_api.py` | magic | `600` | 127 |
| `webui/src/components/settings/MemoryLayersPanel.vue` | magic | `0` | 476 |

## 分类理由

- **运维端点边界常量**（`deploy_api.py` / `ops_api.py` / `extended.py`）：SSH 端口默认值、连接与子进程超时、
  主机名/密钥路径长度上限、输出截断字节数、分页与回显条数上限。它们是接口契约的一部分，改动需与
  前端校验同步，暂无配置化必要。扫描器把其中部分数值归到 `port` 类（例如字节上限 `64` / `512` / `65535`
  与条数上限 `20`），本文件按语义而非扫描器类别描述，条目 `reason` 已注明该归类差异。
- **运营后台占位符 URL / 示例域名**（`admin_static/index.html` / `admin.js`）：`https://域名/api/payments/*`
  与 `https://api.hyperswitch.io`、`marguerite.example.com` 都是**填写提示**，不是可访问地址；它们随
  服务器版 `pay-bridge` 区块与 `admin.js` 一起恢复。
- **展示兜底值**（`webui/src/components/settings/MemoryLayersPanel.vue`）：维护接口缺省字段时回退到 `0`。

## 边界

- 登记只代表「该字面量已被审计纳入棘轮」，**不代表它应当长期保留**；新代码应优先使用常量、配置或设计令牌。
- 本文件不声称这些字面量已治理，也不改变扫描器、豁免规则或任何既有基线条目。
- 服务器端 `deploy_api.py` 的 `paramiko` 依赖此前未在 `server/requirements.txt` 声明，已在本轮补钉
  （`paramiko==5.1.0`，与生产 venv 实测一致），并改为函数内延迟导入；这属于依赖声明修复，不在本基线范围内。

## 恢复 HEAD 原有基线条目（3 条，非新增）

`server/app/admin_static/index.html` 的三个支付渠道占位符 URL 在 HEAD 基线里已登记
（`since=2026-11-22` / `expires=2026-12-22`）。此前本地未提交改动删除了 `pay-bridge` 区块，
导致这三条在工作树中失去命中并被 `--prune-stale` 释放；本轮恢复服务器版区块后它们重新命中，
因此**按 HEAD 原条目逐字节恢复**，不重新登记、不改 `since`/`expires`/`renew_count`，
也不保留针对它们的 prune / add 记录（这些记录不在 HEAD 的 `change_log` 里）。

| 文件 | 字面量 |
|---|---|
| `server/app/admin_static/index.html` | `https://api.hyperswitch.io` |
| `server/app/admin_static/index.html` | `https://域名/api/payments/alipay/callback` |
| `server/app/admin_static/index.html` | `https://域名/api/payments/wechat/callback` |
