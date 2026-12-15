# webui/e2e —— P0-0 验证收尾契约与隔离网关约定

> 本目录是 Playwright e2e 子集的家。三态判定契约（PASS / FAILED / UNVERIFIED / SKIPPED）
> 的解析与判红在 `scripts/webui_e2e_summary.py`；本文件钉住 P0-0 承诺的阈值下限与
> 「e2e 自起 18877 隔离网关」的运维约定。数值常量的单一真源是
> [`gate-contract.ts`](gate-contract.ts)。

## P0-0 三态阈值（承诺下限）

| 读数 | 承诺 | 现行棘轮 |
|---|---|---|
| `SUMMARY PASS` | ≥ 98（`P0_MIN_PASS`） | `scripts/verify.sh` 的 `WEBUI_E2E_BASELINE`（当前 118），只许收紧 |
| `SUMMARY FAILED` | = 0（`P0_MAX_FAILED`） | 同左，零容忍 |
| `SUMMARY SKIPPED` | ≤ 2（`P0_MAX_SKIP`） | `WEBUI_E2E_MAX_SKIP`（默认 2） |

- 跳过**永远不计入 PASS**；UNVERIFIED（跑完却没有任何 expect 步骤）由三态门禁单独判红。
- 读不出 `SUMMARY` 行 = exit 2 = 判红（「读不出」不是「通过」）。
- 现行棘轮基线**只允许 ≥ 本契约下限**；`playwright.config.ts` 对传入的
  `WEBUI_E2E_BASELINE` 做下限守卫，低于 98 直接抛错（棘轮只许收紧）。

## e2e 自起 18877 隔离网关约定

统一闸门 `scripts/verify.sh` 的 `check_webui_e2e` 每轮**自起一个隔离网关**，约定与默认值：

- **端口**：`18877`（`WEBUI_E2E_PORT` 可覆盖；`playwright.config.ts` 的同款默认值是
  `P0_GATEWAY_PORT`）。显式设 `OPENSQUILLA_WEBUI_BASE_URL` 时以它为准 ——
  不要把 e2e 打到 `18790`（用户常驻网关）或 `18791`（开发端口）上。
- **隔离三件套（缺一不可，否则穿透真实用户数据）**：
  - 临时 `USERPROFILE` / `HOME` / `LOCALAPPDATA`；
  - `MARGUERITE_CONFIG_DIR` / `MARGUERITE_DATA_DIR` 指向该临时目录
    （Windows 上 `dirs::home_dir()` 走 Known Folder API，只改 HOME 不够）；
  - `OPENSQUILLA_STATE_DIR` 指向临时档案的 pyengine profile 目录
    （否则升级预检会对真实 `~/.opensquilla/state` 做冷备）。
- **就绪判定**：Rust 网关 40s 内监听端口即可；带网关 token 轮询 `/api/config`
  至侧车（pyengine）真正接管（冷启动曾到 ~90s）。
- **收尾（铁律）**：按**监听端口**反查 Windows PID
  （`Get-NetTCPConnection -LocalPort <port> -State Listen` → `OwningProcess`），
  再 `taskkill /F /T /PID <pid>` 连 Python 侧车一起收。
  **禁止按进程镜像名杀**（如 `taskkill /IM marguerite-core.exe`）—— 那会杀掉用户
  自己的常驻网关与桌面端。并发跑两份 e2e 会互相收掉对方的隔离网关：
  同机同时只跑一份，或各用独立的 `WEBUI_E2E_PORT`。

## 托管产物纪律

e2e 断言的是**当前源码**的行为：跑之前必须先 `cd webui && npm run build`
（`verify.sh` 已内置），网关二进制必须当轮重链并通过
`scripts/check-binary-freshness.py` 新鲜度核验 —— 拿上一次的 dist 或旧 exe
跑出来的读数不算证据。
