# RPC 契约钉版（2026-11-01 · 主理人签发，两名工程师共用）

> 本文件优先于任何推测。WP-A（core 侧）与 WP-C（桌面壳 + 前端）**并行**开发，
> 两边都按本表写代码；谁想改表，先找主理人，不许自行放宽字段。

## 0. 文件归属（并行不冲突的边界）

| 工作包 | 独占文件集 | 禁止触碰 |
|---|---|---|
| **WP-A（core）** | `core/src/review/**`（新）· `core/src/gateway/task_ball.rs`（新）· `core/src/gateway/protocol.rs` · `core/src/gateway/methods.rs` · `plugins/manifests/dsh-code-review.plugin.json`（新）· `core/src/plugins/**`（仅在必要时） | `gui/src-tauri/**` · `webui/**` |
| **WP-C（壳+前端）** | `gui/src-tauri/src/lib.rs` · `webui/src/views/TaskBallView.vue`（新）· `webui/src/views/ConversationFloatView.vue`（新）· `webui/src/router/desktopRoutes.ts` · `webui/src/App.vue` · `webui/src/locales/*.json`（6 份）· 对应 `*.test.ts` | `core/**` · `plugins/**` |

> 两人都**只写自己那一列**。跨列需求写进留言，不自己动手。

## 1. 通用约定

- 所有方法名进 `SUPPORTED_METHODS`（protocol.rs）**且**在 `methods.rs` 有**显式 match 臂**（不是 match 之后的 if），
  否则 `webui/scripts/check-rpc-contract.mjs` 判幽灵声明。
- 全部登记进 `RUST_OWNED_METHODS`（这批由 Rust 独占，不代理侧车），避免被判「新增双实现」。
- 统一响应信封（与既有 `dispatch_sync` 一致）：`{ "ok": bool, "data": {...} }`；失败走 `RpcError`，
  `code` 只用这几个：`INVALID_REQUEST` / `NOT_FOUND` / `UNAVAILABLE` / `INTERNAL`。
- 语义类失败（例如"没有可修项"）**不许**用 error，返回 `ok:true` + 空数组，理由写进 `notes`。

## 2. 线 A · 审查（WP-A 独占实现）

### `review.diff`
```jsonc
// 入参
{ "session": "<sessionKey>", "include": ["rust","ts"], "max_issues": 200 }   // 后两个可选
// 出参 data
{
  "session": "<sessionKey>",
  "stats": { "files_changed": 3, "additions": 42, "deletions": 7, "issues": 5, "skipped": 1 },
  "issues": [
    {
      "id": "rev-0001",                 // 稳定 ID：同一次输入重复调用必须一致
      "file": "core/src/x.rs",
      "line": 128,                      // 新增侧行号，> 0
      "severity": "error",              // error | warn | info
      "rule": "unwrap-in-lib",          // 稳定规则名，kebab-case
      "message": "库代码里 unwrap() 会在 None 上 panic",
      "suggestion": "改用 ? 或 unwrap_or_default()",
      "fix_patch": "--- a/... +++ b/... @@ ..."   // 合法 unified diff 或 ""
    }
  ],
  "notes": ["…"]                        // 语义说明（例如某文件被跳过及原因）
}
```
- `stats.files_changed` **必须等于**同会话 `sessions.fileChanges` 的条数（同一数据源）。
- `severity` 仅这三值；规则里**确定性**的（unwrap/panic/todo/硬编码密钥/超长函数）才允许 `error`，
  语义类一律 `warn|info`。
- `fix_patch` 非空时**必须**通过 `git apply --check`（在临时目录先验），否则置 `""` 并在 `notes` 记一行。

### `review.applyFix`
```jsonc
// 入参
{ "session": "<sessionKey>", "ids": ["rev-0001","rev-0002"], "dry_run": false }
// 出参 data
{
  "applied": ["rev-0001"],
  "skipped": [{ "id": "rev-0002", "reason": "patch-not-appliable" }],
  "failed":  [{ "id": "rev-0003", "error": "…" }],
  "workspace_dirty_before": false,
  "workspace_dirty_after": true
}
```
- 不变式：`applied.len() + skipped.len() + failed.len() == ids.len()`。
- 不存在的 id → 该方法整体 `ok:false, code:"NOT_FOUND"`，**且不得有任何写盘**。
- `dry_run:true` 时只验补丁，不落盘（`applied` 里放"可应用"的 id）。

## 3. 线 C · 悬浮球（WP-A 出 RPC，WP-C 消费）

### `taskBall.status`
```jsonc
// 入参 {}
// 出参 data
{ "exists": true, "enabled": true, "pending": 2,
  "notifications": [ { "session": "<key>", "title": "…", "status": "done", "severity": "info", "at": 1730000000 } ] }
```
- `pending` = `sessions.list` 中 `status=="running"` 的条数（同一口径，前端不自己算）。

### `taskBall.show` / `taskBall.hide`
```jsonc
// show 出参
{ "created": true, "label": "task-ball" }   // 幂等：已存在则 created:false
// hide 出参
{ "closed": true }
```

### `taskBall.focusConversation`
```jsonc
// 入参 { "session": "<key>" }   // 可选
// 出参 { "created": false, "focused": true, "label": "conversation-float" }
```

### `taskBall.createTask`
```jsonc
// 入参 { "title": "…", "prompt": "…" }      // title 空 → INVALID_REQUEST
// 出参 { "session": "<新会话键>" }
```

### `taskBall.openResult`
```jsonc
// 入参 { "session": "<key>" }
// 出参 { "method": "task.receipt", "session": "<key>" }   // 前端据此切到回执页
// 副作用：该条 notification 标记已读，再次 status 不再返回它
```

## 4. 事件（WS 广播，WP-A 发，WP-C 收）

| 事件名 | 载荷 | 触发点 |
|---|---|---|
| `taskBall.notify` | `{ session, title, status, severity }` | 任务结束（done/failed/熔断）时 |
| `review.done` | `{ session, issues, stats }` | `review.diff` 成功后 |

## 5. i18n 键（WP-C 负责，6 语言同名同数）

```
taskBall.title / taskBall.idle / taskBall.running / taskBall.newTask / taskBall.openResult
taskBall.aria / taskBall.notify.done / taskBall.notify.failed
review.title / review.generate / review.severity.error / review.severity.warn / review.severity.info
review.applyFix / review.applied / review.skipped / review.export
```

## 6. 验收命令（两名工程师自测用，QA 复跑）

```bash
# core 侧
cargo test -p marguerite-core --lib -- review:: task_ball
node webui/scripts/check-rpc-contract.mjs            # 幽灵 0 · 双实现不新增
# 前端侧
cd webui && npm run typecheck
cd webui && npx vitest run src/views/TaskBallView.test.ts
# 六语言齐平（六份计数必须相等）
cd webui && for f in de en es fr ja zh-Hans; do echo -n "$f "; jq '[keys[]|select(startswith("taskBall."))]|length' src/locales/$f.json; done
```
