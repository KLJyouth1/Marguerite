# 硬编码基线到期续期（2026-12-16）

## 背景

2026-12-16 的 verify 运行中，`check-hardcoded-values.py` 报 43 条基线到期未处理：
它们的 `expires` 均为 `2026-12-15`、`renew_count` 均为 0、且与 HEAD 的条目完全一致（无既有
change_log 覆盖）。这些是 2026-11-15 加入的 30 天临时豁免，在 2026-12-15 当天仍合法，跨过 12-16 零点即过期。

## 处置

按 `check-hardcoded-values.py` 的既有规则「同一文件同一字面量最多续期一次」逐条续期：

- `expires`: 2026-12-15 → 2027-01-15（+30 天，与上一轮 2026-12-04→2027-01-03 的续期节奏一致）
- `renew_count`: 0 → 1（**续期后不可再续**）
- `renewed_reason`: 写明仍是现存字面量、本次续期一次、后续到期须迁移或剪除
- `change_log`: 每条一个 `action=renew` 记录（键为 file + line_pattern），来源文件 `source_check`、证据即本文

这些字面量分三类，本次续期不改变产品行为：协议/状态码常量（400/403/408/429/504/404 等）、
本地回环与示例/测试地址（127.0.0.1、example.com、schema.org、smoke/fixture 脚本）、以及
`server/app/account_static/index.html` 里的界面省略号样式文本（`https://…`）。
没有一条是新增业务硬编码；本次属于基线维护，不豁免任何新命中。

## 续期清单（43 条）

| file | line_pattern | renew_count（旧） | expires（新） |
|---|---|---:|---|
| `core/src/gateway/custom_providers.rs` | `400` | 0 | 2027-01-15 |
| `core/src/gateway/custom_providers.rs` | `403` | 0 | 2027-01-15 |
| `core/src/gateway/custom_providers.rs` | `408` | 0 | 2027-01-15 |
| `core/src/gateway/custom_providers.rs` | `429` | 0 | 2027-01-15 |
| `core/src/gateway/custom_providers.rs` | `504` | 0 | 2027-01-15 |
| `core/src/gateway/desktop.rs` | `2402` | 0 | 2027-01-15 |
| `core/src/gateway/desktop.rs` | `2403` | 0 | 2027-01-15 |
| `core/src/gateway/desktop.rs` | `2404` | 0 | 2027-01-15 |
| `core/src/gateway/desktop.rs` | `2405` | 0 | 2027-01-15 |
| `core/src/gateway/desktop.rs` | `2406` | 0 | 2027-01-15 |
| `core/src/gateway/desktop.rs` | `2407` | 0 | 2027-01-15 |
| `core/src/gateway/memory_import.rs` | `3` | 0 | 2027-01-15 |
| `core/src/model/preflight.rs` | `127.0.0.1` | 0 | 2027-01-15 |
| `server/app/account_static/index.html` | `example.com` | 0 | 2027-01-15 |
| `server/app/account_static/index.html` | `https://…` | 0 | 2027-01-15 |
| `server/app/admin_static/admin.js` | `example.com` | 0 | 2027-01-15 |
| `server/app/billing/admin_api.py` | `http://admin.local` | 0 | 2027-01-15 |
| `server/app/gateway/console/console.js` | `store.org` | 0 | 2027-01-15 |
| `server/app/gateway/console/index.html` | `127.0.0.1` | 0 | 2027-01-15 |
| `server/app/gateway/console/index.html` | `http://127.0.0.1:8000` | 0 | 2027-01-15 |
| `server/scripts/gateway_smoke.py` | `127.0.0.1` | 0 | 2027-01-15 |
| `server/scripts/gateway_smoke.py` | `http://127.0.0.1` | 0 | 2027-01-15 |
| `server/scripts/gateway_smoke.py` | `https://api.deepseek.com` | 0 | 2027-01-15 |
| `server/scripts/marketplace_purchase_states.py` | `127.0.0.1` | 0 | 2027-01-15 |
| `server/scripts/marketplace_purchase_states.py` | `http://127.0.0.1` | 0 | 2027-01-15 |
| `server/scripts/marketplace_purchase_states.py` | `https://gateway.example.invalid/v1` | 0 | 2027-01-15 |
| `server/scripts/marketplace_smoke.py` | `127.0.0.1` | 0 | 2027-01-15 |
| `server/scripts/marketplace_smoke.py` | `http://127.0.0.1` | 0 | 2027-01-15 |
| `website/activate.html` | `example.com` | 0 | 2027-01-15 |
| `website/activate.html` | `https://schema.org` | 0 | 2027-01-15 |
| `website/assets.html` | `https://schema.org` | 0 | 2027-01-15 |
| `website/changelog.html` | `https://schema.org` | 0 | 2027-01-15 |
| `website/checkout.html` | `example.com` | 0 | 2027-01-15 |
| `website/checkout.html` | `https://schema.org` | 0 | 2027-01-15 |
| `website/docs.html` | `https://schema.org` | 0 | 2027-01-15 |
| `website/download.html` | `https://schema.org` | 0 | 2027-01-15 |
| `website/field-notes.html` | `https://schema.org` | 0 | 2027-01-15 |
| `website/index.html` | `https://schema.org` | 0 | 2027-01-15 |
| `website/license.html` | `https://schema.org` | 0 | 2027-01-15 |
| `website/omnipilot.html` | `https://schema.org` | 0 | 2027-01-15 |
| `website/pro.html` | `https://schema.org` | 0 | 2027-01-15 |
| `website/product.html` | `https://schema.org` | 0 | 2027-01-15 |
| `webui/src/lib/describeError.ts` | `404` | 0 | 2027-01-15 |

## 后续

下一次到期（2027-01-15）前，优先把这些条目按类别迁移到命名常量/配置（状态码、测试 fixture 地址），
能剪除的剪除；不允许第二次续期。若期间新增命中，仍按基线只减不增原则处理。
