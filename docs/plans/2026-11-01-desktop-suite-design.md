# 桌面套件增量 · 架构设计与任务分解（P0：线 A 代码审查 / 线 C 任务悬浮球）

| 项 | 值 |
|---|---|
| 文档 | 架构设计 + 任务分解（增量，非全量重写） |
| 日期 | 2026-11-01 |
| 上游 PRD | `docs/prd/2026-11-01-desktop-suite-increment.md` |
| 范围 | **仅 P0**：线 A（A1–A3）+ 线 C（C1–C4）。线 B / D / A4 面板美化 / C5 设置开关不在本设计之内 |
| 已核实的代码基线 | `core/src/gateway/{protocol,methods,session_changes}.rs`、`core/src/plugins/manifest.rs`、`core/src/tools/{file_change,git}.rs`、`core/src/agent/runtime.rs`、`gui/src-tauri/src/lib.rs`、`webui/src/{views/TaskOverlayView.vue,router,locales}` |
| 主理人口径 | R1 确定性优先 / R2 浮球红线 / R3 注册表 P1 默认关（本轮不设计） |

---

## 0. 先说三处「PRD 与代码事实不符」——本设计按代码事实落，请主理人复核（详见 §7）

| # | PRD 写法 | 代码事实（已逐条核实） | 本设计取舍 |
|---|---|---|---|
| D-1 | 悬浮球窗口 `label="task-ball"`，"无独立窗口" | `gui/src-tauri/src/lib.rs:681` **已有** `TASK_OVERLAY_LABEL = "task-overlay"` + `task_overlay_show/hide/toggle/move` 四命令（`skip_taskbar(true)` 已设），并在 `invoke_handler`（`lib.rs:3619`）注册。**缺的是 RPC 触发与闭环，不是窗口** | 复用 `task-overlay`；不新建第二个球。`taskBall.*` 返回 `label:"task-overlay"` |
| D-2 | A3 验收：`dispatch_sync("commands.list")` 含 `"/review"` | 仓内**不存在** `commands.list` 方法（只有 `commands.list_for_surface`，且由 Python 侧车独占 `gateway/rpc_commands.py:124`）。照写就是幽灵声明，`check-rpc-contract.mjs` 会直接判红 | 改为 `dispatch_sync("plugins.detail", {"name":"dsh-code-review"})` → `manifest.slash_commands[].name` 含 `/review`（`plugins_detail` 已返回整份 manifest 的 serde 值，零改动可达） |
| D-3 | C3 验收：`status.pending` == `sessions.list` 中 `status=="running"` 条数 | `sessions.list` 的 `status` 字段由 `crate::gateway::chat::running_sessions()`（`sessions.rs:119/144/163`）单点决定；前端 `TaskOverlayView` 现有口径把 `running/queued/approval_pending` 三态都算「活动」（`runStatus.ts` 单一事实源） | `pending` 与 `sessions.list` 的 `status=="running"` **同源**（都取 `chat::running_sessions().len()`）→ 相等由构造保证；浮球角标另外可选显示 `queued`（走前端既有词表），不进 `pending` 字段 |

---

## 1. 实现方案总览

1. **线 A 的 diff 数据源只有一个**：`gateway/session_changes.rs::file_changes`。`review.diff` 内部**直接调用它**取 `changes.len()` 填 `stats.files_changed`，杜绝第二份真相。
2. **警告：现有 unified diff 不能喂给 git**。`session_changes::unified_diff` 生成的是**展示用**格式（上下文行前缀是两个空格、无 `@@` hunk header、无 `---/+++` 文件头），`git apply` 必然拒绝。所以 `fix_patch` 必须由新模块 `review/patchgen.rs` 从 `FileChange.before/after` **重新生成**标准 git 补丁。
3. **确定性优先（R1 落地）**：`review.diff` 是**纯函数级规则引擎**——无 LLM、无网络、无子进程，`dispatch_sync` 可直接跑，输出可复现。语义类问题本轮**不产出**（引入时只能出 `warn/info` 且 `fix_patch` 恒 `null`，见 §5）。
4. **补丁可信度分两段守**：生成期做**结构自校验**（hunk 行数与 header 对得上、路径在 root 内、目标文件存在）；应用期做**真校验** `git apply --check`，不过则 `skipped`，工作区零副作用（`--check` 不写盘）。
5. **浮球窗口由宿主（Tauri 壳）造，core 只发指令**：core 与 Tauri 同进程（`gui/src-tauri/src/lib.rs:14` 直接 `use marguerite_core::gateway`，`lib.rs:3456` 调 `gateway::run`），故用 **宿主 hook trait** 注入：core 定义 `TaskBallHost`，Tauri 侧实现并在 `gateway::run` 之前 `install_host()`。`taskBall.show` **同步**拿到真实 `created`，不猜、不撒谎；没装宿主则明确回 `HOST_UNAVAILABLE`。
6. **C4 不新造事件**：任务结束走既有 `Envelope::sessions_changed(…, "turn_end")`（`chat.rs:762/778/924`）；熔断走既有 `Envelope::error_structured(…, "CIRCUIT_TRIPPED", …)`（`runtime.rs:1265`，**已带 `paused/checkpoint_id/reason`**）。core 侧只加一个 `ingest_envelope(&Envelope)` 纯函数把这两类帧翻译成通知，可单测、不需要 tokio。
7. **RPC 双写 + 三名单的一个坑**：`check-rpc-contract.mjs` 的「幽灵声明」判定只认 `methods.rs` / `goal.rs` / `ops_dispatch.rs` 里的 `"name" =>` 臂，**以及** `ASYNC_ONLY_METHODS` / `RUST_FIRST_METHODS` 两个名单。因此**新逻辑可以放新模块，但 `=>` 臂必须落在 `methods.rs`**，否则 8 条新声明全被判幽灵。
8. `review.*` / `taskBall.*` 都**不命中** `PY_ENGINE_PREFIXES`（`methods.rs:101`）→ 天然 Rust 独占，无需登记 `RUST_OWNED_METHODS`，也不会被双实现守卫判新增。
9. 前端只改 `webui/src`（出货产物）+ 壳 `gui/src-tauri/src/*.rs`；**不碰 `gui/src`（React）**（`verify:no-frontend` 守卫）。

> 配套文件（与本文同目录）：`2026-11-01-desktop-suite-components.mermaid`（组件图）· `2026-11-01-desktop-suite-review-sequence.mermaid`（线 A 调用时序）· `2026-11-01-desktop-suite-taskball-sequence.mermaid`（线 C 调用时序）。

```mermaid
graph LR
  subgraph Core["core（网关，进程内）"]
    P["gateway/protocol.rs<br/>SUPPORTED_METHODS +8"]
    M["gateway/methods.rs<br/>dispatch / dispatch_sync 臂"]
    RV["review/{mod,rules,patchgen,apply}.rs"]
    TB["gateway/task_ball.rs<br/>6 RPC + 通知台账"]
    SC["gateway/session_changes.rs<br/>file_changes（既有，唯一 diff 源）"]
    FC["tools/file_change.rs<br/>FileChange{before,after}（台账）"]
    BUS["events/bus.rs<br/>EventBus"]
    HOST["TaskBallHost trait<br/>（core 定义，壳实现）"]
    P --> M
    M -->|review.diff| RV
    M -->|review.applyFix async| RV
    M -->|taskBall.*| TB
    RV --> SC --> FC
    TB --> BUS
    TB --> HOST
  end
  subgraph Gui["gui/src-tauri（Tauri 壳，同进程）"]
    TH["TauriTaskBallHost<br/>install_host() @ gateway::run 前"]
    W1["窗口 task-overlay（复用既有）"]
    W2["窗口 conversation-float（新增）"]
    TH --> W1
    TH --> W2
  end
  HOST -.->|运行期注入| TH
  subgraph Web["webui/dist（Vue3 出货 UI）"]
    V1["ReviewReportView.vue<br/>/review"]
    V2["TaskOverlayView.vue（改）<br/>/task-overlay"]
    V3["ConversationFloatView.vue<br/>/conversation-float"]
    R["stores/rpc.ts<br/>supportsMethod / call"]
    V1 --> R
    V2 --> R
    V3 --> R
  end
  R -->|WS JSON-RPC 127.0.0.1| M
  W1 -->|加载 http://localhost:PORT/control/task-overlay| V2
  W2 -->|加载 /control/conversation-float| V3
```

---

## 2. RPC 契约表（本次最重要产出）

> 约定：所有 `ok:true` 的返回体**顶层必带 `ok`**（与 `session_changes::file_changes` / `pet.status` 同风格）；`ok:false` 一律走 `RpcError`（`protocol.rs:670`，`code` + `message` + 可选 `details`），**不返回 `ok:false` 的 200 载荷**（与 `review` 族保持一致，不与 `sessions_create` 的旧风格混用）。`severity` / `status` 词表见 §5。

### 2.1 线 A

| 方法 | 归属 | 同步/异步 | 入参 shape |
|---|---|---|---|
| `review.diff` | Rust 独占 | **同步**（`dispatch_sync` 可达） | `{ session: string（必需，trim 后非空）, root?: string, rules?: string[], maxIssues?: u32 }` |
| `review.applyFix` | Rust 独占 | **异步**（`ASYNC_ONLY_METHODS`，需 `spawn_blocking` 跑 git） | `{ session: string, issue_ids: string[]（1..=50）, dryRun?: bool（缺省 false） }` |

**`review.diff` 出参**

```jsonc
{
  "ok": true,
  "session": "web.8f3…",
  "root": "D:\\work\\proj",              // canonicalize 后的绝对工作区根
  "issues": [ /* Issue[]，按 severity(error>warn>info) 再按 file/line 升序 */ ],
  "stats": {
    "files_changed": 7,                  // == sessions.fileChanges 同会话 changes.len()（同源取值）
    "files_scanned": 7,
    "issues_total": 12,
    "by_severity": { "error": 1, "warn": 6, "info": 5 },
    "truncated": false                   // maxIssues 截断时 true
  },
  "note": ""                             // 无改动时的中文解释（对齐 file_changes 的 note 风格），可为空
}
```

**`Issue`（9 字段，全部必填，`fix_patch` 可为 `null`）**

| 字段 | 类型 | 约束 |
|---|---|---|
| `id` | `string` | `"rev:{rule}:{path}:{line}"`，**确定性可复算**（无 uuid/时间戳），同一工作区同一改动两次调用恒等 |
| `file` | `string` | 相对 `root`，非空，过 `canonicalize` 前缀校验（越界即整条丢弃并计入 `skipped_scope`，见 `note`） |
| `line` | `u32` | 1-based，**指向 `after` 侧**（`git apply` 打的就是当前文件），恒 `> 0` |
| `severity` | `"error" \| "warn" \| "info"` | 规则码 → severity 静态映射（§2.3），语义类（本轮无）只允许 `warn/info` |
| `rule` | `string` | `R001`…`R008` 白名单内 |
| `message` | `string` | 中文，一行为一句，面向开发者 |
| `suggestion` | `string` | 修法一句话；无建议时为空串（**不允许 `null`**，前端直接渲染） |
| `fix_patch` | `string \| null` | 标准 unified diff：`--- a/<path>` / `+++ b/<path>` / `@@ -l,c +l,c @@`；`null` = 不可自动修 |
| `source` | `"rule"` | 保留字段：本轮恒 `"rule"`（语义类引入时不改形状） |

**`review.diff` 错误码**

| code | 触发条件 |
|---|---|
| `INVALID_REQUEST` | `session` 缺失/空白；`rules` 含未知码；`maxIssues` 为 0 或 > 500 |
| `WORKSPACE_UNRESOLVED` | 会话未绑定项目根且未传 `root`（不猜 CWD） |

**`review.applyFix` 出参**

```jsonc
{
  "ok": true,
  "applied": [ { "id": "rev:R005:a.rs:12", "file": "a.rs", "patch_sha256": "9f2c…" } ],
  "skipped": [ { "id": "rev:R003:b.ts:41", "reason": "PATCH_CHECK_FAILED" } ],
  "failed":  [ { "id": "rev:R002:c.rs:7", "reason": "git apply 退出码非 0", "exit_code": 1, "stderr_tail": "error: patch does not apply" } ],
  "checked": 3
}
```

`skipped.reason` 枚举：`PATCH_ABSENT`（`fix_patch` 为 `null`）· `PATCH_CHECK_FAILED`（`git apply --check` 非 0）· `ALREADY_APPLIED`（`--check --reverse` 为 0，说明已在工作区）· `OUT_OF_SCOPE`（路径越界）· `DRY_RUN`（`dryRun:true`）。

**`review.applyFix` 不变式（验收直接断言这些）**

1. `applied.len() + skipped.len() + failed.len() == issue_ids.len()`。
2. 只有 `git apply --check` 退出码 0 的条目才可进 `applied`；进入 `applied` 后才执行真正的 `git apply`。
3. `issue_ids` 含任一未知 id → **整体拒绝**，`code == "NOT_FOUND"`，**一条都不应用**，`git status --porcelain` 前后逐字节一致。
4. `dryRun:true` → `applied` 恒空，全部落 `skipped`（`DRY_RUN` / `PATCH_CHECK_FAILED`）。
5. git 不可执行 → `code == "GIT_UNAVAILABLE"`，工作区零改动。

**`review.applyFix` 错误码**：`NOT_FOUND` · `INVALID_REQUEST`（`issue_ids` 空/非数组/长度 > 50；`session` 空白）· `GIT_UNAVAILABLE` · `WORKSPACE_UNRESOLVED` · `INTERNAL_ERROR`（补丁写盘失败，带 `stderr_tail`）。

### 2.2 线 C（6 条，全部同步）

> ⚠️ 「成功出参」列已按落盘代码订正为**实际字段**（见 §4.3 的表）。两处口径订正：
> ① 缺宿主的错误是 `{ok:false, code:"UNAVAILABLE", reason:"HOST_UNAVAILABLE"}` —— `code` 只用契约钉版的四码之一，`HOST_UNAVAILABLE` 在 `reason` 里；
> ② `focusConversation` 的入参 `session` 为**可选**（缺省 = 浮窗的「新建任务」形态），不再要求必填。

| 方法 | 入参 | 成功出参 | 错误码 |
|---|---|---|---|
| `taskBall.show` | `{}` | `{ ok:true, created:boolean, label:string }` | `UNAVAILABLE`+`reason:"HOST_UNAVAILABLE"`（未装宿主，纯 CLI/测试态）· `WINDOW_BUILD_FAILED`（壳侧 `Err` 透传） |
| `taskBall.hide` | `{}` | `{ ok:true, closed:true, existed:boolean, label:string }` | `UNAVAILABLE`+`reason:"HOST_UNAVAILABLE"` |
| `taskBall.status` | `{}` | `{ ok:true, exists:boolean, enabled:boolean, pending:number, notifications:Notification[], floating:boolean, label:string }` | 无（只读，永不用错误码掩盖空态） |
| `taskBall.focusConversation` | `{ session?:string }` | `{ ok:true, label:"conversation-float", created:boolean, focused:true }` | `UNAVAILABLE`+`reason:"HOST_UNAVAILABLE"` · `WINDOW_BUILD_FAILED` |
| `taskBall.createTask` | `{ title:string, projectPath?:string }` | `{ ok:true, session:string（会话键）, created:boolean（false=键已存在） }` | `INVALID_REQUEST`（`title` 空白 / 长度 > 200 / 含控制字符） |
| `taskBall.openResult` | `{ session:string }` | `{ ok:true, method:"task.receipt", session:string, read:true }` | `INVALID_REQUEST`（`session` 空白）· `NOT_FOUND`（该会话无未读通知） |

**`Notification` 形状**：`{ id:string, session:string, kind:"completed"|"failed"|"circuit", severity:"info"|"warn", title:string, ts:number（unix 秒）, read:boolean }`。

**线 C 不变式**

1. `taskBall.show` 幂等：第一次 `created:true`，之后 `created:false`；`taskBall.status.exists` 与之一致。
2. `status.pending` 与 `sessions.list` 中 `status=="running"` 的条数**同源相等**（都取 `chat::running_sessions().len()`，§0 D-3）。
3. `status.notifications` 上限 20 条（LRU 丢最旧，**丢弃计数进 `details.dropped`，不静默**）；同 `(session, kind)` 在 60 秒内重复只留最新一条（防 `Error` + `sessions_changed(error)` 双帧造双通知）。
4. `openResult` 之后该 `id` 的 `read:true`，再次 `status` 不含该条（PRD 口径：已读即出列）。
5. 熔断通知 `kind:"circuit"` 且 `severity:"warn"`，`title` 含 `checkpoint_id`。

### 2.3 规则码 → severity 静态映射（8 条，全部确定性）

| 规则 | 语义 | severity | 可出 `fix_patch` |
|---|---|---|---|
| `R001` | 新增行含危险调用（`Command::new` / `eval(` / `innerHTML` / `shell=True` / `rm -rf`） | `error` | 否 |
| `R002` | 新增行疑似硬编码密钥（`sk-…`、`AKIA…`、`-----BEGIN … PRIVATE KEY-----`、`password\s*=\s*"…"`） | `error` | 否 |
| `R003` | 新增行 `.unwrap()` / `.expect(`，且该文件非 `#[cfg(test)]`/`_test.`/`tests/` | `warn` | 否 |
| `R004` | 新增行残留调试输出（`dbg!` / `println!` / `console.log` / `console.debug`） | `warn` | **是**（删除该行） |
| `R005` | 新增行含 `TODO` / `FIXME` / `XXX` | `info` | 否 |
| `R006` | 新增行行尾空白 | `info` | **是**（去尾空白） |
| `R007` | 改动文件数 > 0 但改动集内无任何测试文件（`*_test.*` / `*.test.*` / `tests/**`） | `info` | 否 |
| `R008` | 单文件 `added+removed > 800`（超大改动，人工必看） | `warn` | 否 |

规则实现纪律：**输入只有 `FileChange{path,kind,before,after}`，输出 `Vec<Issue>`，纯函数**（不读盘、不读 config）。`line` 一律由 `after.lines()` 的 1-based 下标给出。

### 2.4 归属与名单登记（双写点，逐条）

| 位置 | 改动 | 为什么必须在这 |
|---|---|---|
| `protocol.rs::SUPPORTED_METHODS` | +8 条：`review.diff`、`review.applyFix`、`taskBall.show/hide/status/focusConversation/createTask/openResult` | 前端 `supportsMethod` 唯一依据；漏写 = 入口永远不可见 |
| `methods.rs::ASYNC_ONLY_METHODS` | +1 条 `review.applyFix` | 它跑 `git` 子进程；留同步路径会占住 tokio worker（对齐 `desktop.*` 的既有理由） |
| `methods.rs::dispatch()`（async） | +2 处臂块：`"review.applyFix" =>` 与 `"taskBall.*" =>`（同步族在 async 路径也走 Rust 实现，与 `rules.*` 同范式） | `dispatch` 是 WS 唯一入口 |
| `methods.rs::dispatch_rust()`（sync） | +2 处臂块：`"review.diff" =>` 与 `"taskBall.*" =>` | `dispatch_sync` 单测与 CLI 路径；**幽灵声明守卫只认 `methods.rs`/`goal.rs`/`ops_dispatch.rs` 的臂** |
| `RUST_OWNED_METHODS` / `RUST_FIRST_METHODS` | **不改** | 8 个方法名都不含 `PY_ENGINE_PREFIXES` 里的任何前缀 → 不会被代理，也不会被判双实现 |
| `events/envelope.rs::EventType` | +`ReviewDone`（`as_str → "review_done"` + `from_str` 表）3 处 | `review.diff` 成功后广播 `session.event.review_done`（前端刷新面板用）；不改 `SUPPORTED_EVENTS`（`session.event.*` 已通配） |

---

## 3. 文件清单

### 3.1 新增（11 个）

| # | 路径 | 职责（一句话） | 预估行数 |
|---|---|---|---|
| N1 | `core/src/review/mod.rs` | 类型定义（`Issue`/`Stats`/`Report`）+ `review.diff` 入口 + 工作区解析 + severity 排序 + 报告组装 | ~430 |
| N2 | `core/src/review/rules.rs` | R001–R008 八条纯函数规则 + 规则码白名单 + 单测 | ~320 |
| N3 | `core/src/review/patchgen.rs` | 从 `before/after` 生成 git 可应用的 unified diff（hunk 分组 + 3 行上下文）+ 结构自校验 | ~210 |
| N4 | `core/src/review/apply.rs` | `review.applyFix`：`PatchApplier` trait（`System` / `Recording` 两实现）、`--check` 先验、`--reverse` 已应用判定、逐条结果 | ~240 |
| N5 | `core/src/gateway/task_ball.rs` | 6 个 `taskBall.*` 实现 + `TaskBallHost` trait + 通知台账（`ingest_envelope` 纯函数）+ 单测 | ~340 |
| N6 | `plugins/manifests/dsh-code-review.plugin.json` | 插件清单：`dependencies:["dsh-harness-core"]`、`capabilities:["dsh.review.diff","dsh.review.apply_fix"]`、`slash_commands:[{name:"/review"}]`、`events:["review.done"]`、`permissions:[{"kind":"exec","allow":["git"]},{"kind":"fs","scope":["workspace"],"write":true}]` | ~62 |
| N7 | `webui/src/views/ReviewReportView.vue` | `/review` 面板：生成报告 / 按 severity 分组列表 / 全选修复 / 导出 Markdown 四要素 | ~340 |
| N8 | `webui/src/views/ConversationFloatView.vue` | `/conversation-float` 居中浮窗：追加指令输入框 + 「新建任务」+ 最近结果列表 | ~170 |
| N9 | `webui/src/composables/useReviewReport.ts` | 封装 `review.diff`/`review.applyFix` 调用、选中集、结果归并、错误码文案映射 | ~130 |
| N10 | `webui/src/types/review.ts` | 契约类型（`ReviewIssue`/`ReviewReport`/`ApplyFixResult`/`TaskBallStatus`） | ~85 |
| N11 | `webui/src/utils/reviewMarkdown.ts` | 报告 → Markdown（纯函数，含 severity 表格，可单测） | ~70 |

### 3.2 修改（12 个文件，逐处点明）

| # | 路径 | 具体改哪几处 |
|---|---|---|
| M1 | `core/src/lib.rs` | 模块表 `+ pub mod review;`（1 行，字母序插在 `research`/`router` 之间） |
| M2 | `core/src/gateway/mod.rs` | `+ pub mod task_ball;`（1 行，与 `plugins_rpc` 同段） |
| M3 | `core/src/gateway/protocol.rs` | `SUPPORTED_METHODS` 追加 8 条（放在 `sessions.fileChanges`/`task.receipt` 之后，带注释块说明「同源于 file_changes」） |
| M4 | `core/src/gateway/methods.rs` | ① `async fn dispatch` 内 `+2` 处臂块；② `dispatch_sync` 尾部 `+2` 处臂块；③ `ASYNC_ONLY_METHODS` `+1` = `"review.applyFix"`；④ 测试模块 `+4` 个用例（`review_diff_*` ×2、`task_ball_*` ×2） |
| M5 | `core/src/events/envelope.rs` | `EventType` `+ReviewDone`；`as_str()` `+1` 臂；`from_str` 表 `+1` 元组 |
| M6 | `gui/src-tauri/src/lib.rs` | ① `task_overlay_show` **改返回 `PetOverlayOp`**（现在是 `Result<(), String>`，拿不到 `created`，C1 幂等断言无从落地）；② `+CONVERSATION_FLOAT_LABEL/W/H` + `conversation_float_url/show/focus/hide`（~90 行）；③ `+struct TauriTaskBallHost` + `impl marguerite_core::gateway::task_ball::TaskBallHost`（~70 行）；④ 在 `gateway::run(state, DEFAULT_PORT)` **之前** `task_ball::install_host(Arc::new(TauriTaskBallHost{ app: gw_app.clone() }))`（`lib.rs:3453` 那段 3 行）；⑤ `invoke_handler` `+4` 条命令；⑥ 单测 `+3`（label 常量、default position、`conversation-float` URL 含 `surface=conversation-float`） |
| M7 | `webui/src/views/TaskOverlayView.vue` | ① 角标改读 `taskBall.status`（`pending` + 未读通知数），保留 `sessions.list` 作为降级；② 点击从 `invokeTauri('task_overlay_hide')` 改为 `rpc.call('taskBall.focusConversation')`（**不再隐藏自己**，闭环核心）；③ 长按/右键 → `rpc.call('taskBall.hide')`；④ **删除全部 Tauri `invoke` 弱探测代码**（`invokeTauri` / `TauriInvokeApi`，`:88-111`）—— 壳内动作一律经 RPC，与「桌面能力必须走 gateway RPC」一致；⑤ 有未读时红点 + `severity==="warn"` 时描边；⑥ 事件订阅沿用 `sessions.changed` + 新增 `session.event.review_done` |
| M8 | `webui/src/router/desktopRoutes.ts` | `+ConversationFloatView` 懒加载 + `/conversation-float` 路由（`viewKey:'conversation-float'`、`platforms:['web','desktop']`、不设 `meta.group`，与 `/pet-overlay` 同契约） |
| M9 | `webui/src/router/sharedRoutes.ts` | `+ReviewReportView` + `/review` 路由（`meta: { group:'Work', icon:'listChecks', nav:'primary', navOrder: 39（与 artifacts 38 相邻且唯一）, platforms:['web','desktop'] }`） |
| M10 | `webui/src/App.vue` | `overlaySurface` 计算里 `viewKey === 'conversation-float'` 也返回 surface（`App.vue:697`），并在 `watch` 的清理分支（`:704`）补该值 |
| M11 | `webui/src/components/chat/FileChangeDiffViewer.vue` | 顶部工具条 `+1` 个「生成审查报告」按钮（`supportsMethod('review.diff')` 门控）→ `router.push('/review?session=<key>')` |
| M12 | `webui/src/locales/{de,en,es,fr,ja,zh-Hans}.json` | **6 份同加**：顶层 `review` 命名空间 27 键 + `taskOverlay` 补 4 键（键名见 §5）。en 为权威集，其余 5 份逐键翻译；`zh-Hans` 不得与 en 同值（`check-i18n.mjs` 会判「未翻译」） |

> ⚠️ **不改** `README.md` / `README.zh-Hans.md`：`check-readme-claims.py` 只比对两份 README **彼此**的事实（当前都写「6297 keys」而实测 6767，早已陈旧），locale 增键不触发该守卫；顺手「修正」数字属越界改动。

---

## 4. 任务分解

### 4.1 任务表（5 条，上限内；每条 ≥3 文件）

| ID | 任务 | 工作包 | 依赖 | 优先级 | 落点文件 |
|---|---|---|---|---|---|
| **T01** | **接线骨架（串行唯一入口）**：8 条 `SUPPORTED_METHODS` 声明 + `methods.rs` 4 处臂块 + `ASYNC_ONLY` + 2 个 `pub mod` + `EventType::ReviewDone` + **两个模块的签名与诚实桩** + **6 份 locale 的新键一次写完** | 共享 | 无 | P0 | `protocol.rs`、`methods.rs`、`lib.rs`、`gateway/mod.rs`、`events/envelope.rs`、`core/src/review/mod.rs`(桩)、`core/src/gateway/task_ball.rs`(桩)、6×locale |
| **T02** | **WP-A · 规则引擎与补丁生成**：R001–R008 + `patchgen`（git 兼容 unified diff + 自校验）+ `review.diff` 实体 | WP-A | T01 | P0 | `core/src/review/mod.rs`、`rules.rs`、`patchgen.rs` |
| **T03** | **WP-A · 补丁应用 + 插件清单 + 审查面板**：`apply.rs`（`PatchApplier` trait、`--check` 先验）+ manifest + `/review` 面板 + 类型 + 导出 Markdown + 对话页入口 + `/review` 路由 | WP-A | T02 | P0 | `core/src/review/apply.rs`、`plugins/manifests/dsh-code-review.plugin.json`、`ReviewReportView.vue`、`useReviewReport.ts`、`types/review.ts`、`utils/reviewMarkdown.ts`、`sharedRoutes.ts`、`FileChangeDiffViewer.vue` |
| **T04** | **WP-C · 悬浮球 RPC 与宿主桥**：`task_ball.rs` 实体（6 RPC + `TaskBallHost` + 通知台账 + `ingest_envelope`）+ 壳侧 `TauriTaskBallHost` + `conversation-float` 窗口 + `task_overlay_show` 返回 `created` | WP-C | T01 | P0 | `core/src/gateway/task_ball.rs`、`gui/src-tauri/src/lib.rs` |
| **T05** | **WP-C · 浮球闭环前端**：`TaskOverlayView` 改点击闭环 + 角标接 `taskBall.status` + `ConversationFloatView.vue` + 两条路由/`App.vue` | WP-C | T04 | P0 | `TaskOverlayView.vue`、`ConversationFloatView.vue`、`desktopRoutes.ts`、`App.vue` |

### 4.2 每条任务的验收断言（可直接抄成测试名）

**T01**
- `cargo test -p marguerite-core`：`SUPPORTED_METHODS` ⊇ 8 个新名且**无重复**（`duplicateDeclarations` 为 0）。
- `node webui/scripts/check-rpc-contract.mjs` → 幽灵声明 0、双实现新增 0（8 个新名全在 `methods.rs` 有臂）。
- `node webui/scripts/check-i18n.mjs` → 六份键集完全相等。
- 诚实桩断言：`dispatch_sync(&c,"review.diff",&json!({}))` → `Err(code=="NOT_IMPLEMENTED")`（**不是** `ok:true` 空报告 —— 桩不许假成功）。

**T02**
- `review_diff_rejects_empty_session`：`dispatch_sync(&c,"review.diff",&json!({}))` → `Err(INVALID_REQUEST)`。
- `review_diff_issues_are_well_formed`：对一个注入 3 条 `record_file_change_for` 的会话，`issues.iter().all(|i| !i.file.is_empty() && i.line>0 && ["error","warn","info"].contains(severity))`。
- `review_diff_files_changed_matches_file_changes`：`report.stats.files_changed == session_changes::file_changes(&json!({"session":sk}))["changes"].as_array().len()`（**同源相等**）。
- `patchgen_emits_git_applicable_diff`：对 `before="a\nb\nc\n"` → `after="a\nB\nc\n"` 生成补丁含 `--- a/x` / `+++ b/x` / `@@ -1,3 +1,3 @@`，且用同一份补丁跑 `git apply --check`（临时 git 仓库 fixture）退出码 0。
- `patchgen_self_check_rejects_bad_hunk`：人为把 hunk 行数写错 → `is_self_consistent()==false`，`fix_patch` 降级为 `null`（而非产出坏补丁）。

**T03**
- `review_apply_fix_counts_add_up`：3 个 id（1 可应用 / 1 补丁不存在 / 1 上下文不匹配）→ `applied.len()+skipped.len()+failed.len()==3`，且 `applied[0]` 对应文件内容真的变了。
- `review_apply_fix_unknown_id_has_no_side_effect`：传不存在 id → `Err(code=="NOT_FOUND")`，且 `git status --porcelain` 前后**逐字节相等**。
- `review_apply_fix_dry_run_never_writes`：`dryRun:true` → `applied.is_empty()` 且 `git status` 不变。
- `dsh_code_review_manifest_loads`：`PluginManifest::from_json(include_str!(...))` 成功、`dependencies` 含 `dsh-harness-core`、`validate()` 无 `manifest.empty_shell`；既有 `load_all_dsh_manifests_success`（下界 16）仍绿。
- `review_slash_command_is_visible`：`dispatch_sync(&c,"plugins.detail",&json!({"name":"dsh-code-review"}))` → `manifest.slash_commands[0].name == "/review"`（替代 PRD 的 `commands.list`，见 §0 D-2）。
- `npm run typecheck`（含 `check:architecture`）通过。

**T04**
- `task_ball_show_is_idempotent`：装 `RecordingHost` → 第一次 `created:true`、第二次 `created:false`；`status.exists==true`；`hide` 后 `status.exists==false`。
- `task_ball_pending_matches_running_sessions`：`status.pending == sessions.list 里 status=="running" 的条数`（同源构造）。
- `task_ball_create_task_validation`：`{title:""}` → `Err(INVALID_REQUEST)`；`{title:"x"}` → `ok:true` 且 `session` 键随后出现在 `sessions.list`。
- `task_ball_ingest_turn_end_adds_notification`：`ingest_envelope(&Envelope::sessions_changed("s","idle","turn_end"))` → `notifications.len()+1` 且元素 `session=="s"`。
- `task_ball_ingest_circuit_is_warn`：`ingest_envelope(&Envelope::error_structured("s","CIRCUIT_TRIPPED","m",json!({"checkpoint_id":"cp1"})))` → `kind=="circuit" && severity=="warn"` 且 `title` 含 `cp1`。
- `task_ball_open_result_marks_read`：`openResult {session}` → `read:true`，再次 `status` 不含该 id；无该会话通知时 `Err(NOT_FOUND)`。
- 壳侧单测：`TASK_OVERLAY_LABEL=="task-overlay"`、`conversation_float_url().contains("surface=conversation-float")`、`conversation_float_default_position` 居中于 `workarea`。
- `cargo check -p marguerite-gui` + 壳 clippy 绿（`verify.sh --gui`）。

**T05**
- `TaskOverlayView` 单测：点击球体 → `rpc.call('taskBall.focusConversation')` **被调用且不调用** `invoke('task_overlay_hide')`（PRD：点一下回到对话，不再自隐）。
- `taskBall.status` 不可达（`supportsMethod` 为 false）→ 降级为既有 `sessions.list` 口径，不显示 0 号红点、不报错。
- 路由测试：`/conversation-float` 与 `/task-overlay` 均 `meta.group === undefined`（不进侧栏），`/conversation-float` 的 `viewKey` 使 `App.vue` 的 `overlaySurface` 生效。
- `npm run typecheck` 绿；`verify.sh --clean --all` 无新增 FAIL/SKIP。

### 4.3 两个工作包（可并行，文件集合不相交）

| | **WP-A · 插件线（T02+T03）** | **WP-C · 桌面线（T04+T05）** |
|---|---|---|
| 独占文件 | `core/src/review/{mod,rules,patchgen,apply}.rs`、`plugins/manifests/dsh-code-review.plugin.json`、`webui/src/views/ReviewReportView.vue`、`webui/src/composables/useReviewReport.ts`、`webui/src/types/review.ts`、`webui/src/utils/reviewMarkdown.ts`、`webui/src/router/sharedRoutes.ts`、`webui/src/components/chat/FileChangeDiffViewer.vue` | `core/src/gateway/task_ball.rs`、`gui/src-tauri/src/lib.rs`、`webui/src/views/TaskOverlayView.vue`、`webui/src/views/ConversationFloatView.vue`、`webui/src/router/desktopRoutes.ts`、`webui/src/App.vue` |
| 交集 | **零** | **零** |
| 共享前置 | T01（串行，一次做完；locale 6 份也在此一次性写死，之后两人都不再碰） | T01 |

**冲突文件与串行顺序（唯一）**：`core/src/gateway/protocol.rs`、`core/src/gateway/methods.rs`、`core/src/lib.rs`、`core/src/gateway/mod.rs`、`core/src/events/envelope.rs`、`webui/src/locales/*.json` —— 这 6 组全部收拢进 **T01**，由**一人先做完并跑绿门禁**，之后再并行。若主理人希望 T01 也并行，则必须改用「按方法名分块、由 WP-A 先提交、WP-C rebase」的串行方案，不建议。

**模块契约（收口评审后的落盘形状，以代码为准）**

> 本节曾写过一版「设计期签名」，收口时已按落盘代码订正。**差异要点**：trait 不再传 label（label 是壳侧常量，core 无从得知）、`focus_conversation` 的 `session` 改为**可选**、错误从 `RpcError` 改为载荷 `{ok:false, code, reason}`（见附录 B1）。

```rust
// core/src/review/mod.rs
pub fn review_diff(params: &Value) -> Value;                      // 载荷式错误 {ok:false, code, error}
// core/src/review/apply.rs
pub fn apply_fixes(params: &Value) -> Value;
pub fn apply_fixes_in_root(params: &Value, root_override: Option<&Path>) -> Value; // 单测注入工作区

// core/src/gateway/task_ball.rs
pub trait TaskBallHost: Send + Sync {
    /// 显示悬浮球；返回「本次是否真的新建了窗口」（幂等：已存在回 false）
    fn show(&self) -> Result<bool, String>;
    /// 收起悬浮球；返回「之前是否存在」
    fn hide(&self) -> Result<bool, String>;
    /// 唤起居中对话浮窗；返回「本次是否真的新建了窗口」
    fn focus_conversation(&self, session: Option<&str>) -> Result<bool, String>;
    /// 可见性快照 (悬浮球, 对话浮窗)，仅供 taskBall.status 展示
    fn visible(&self) -> (bool, bool);
}
pub fn install_host(host: Arc<dyn TaskBallHost>);   // 壳在 gateway::run 之前调用一次
pub fn clear_host();                                // 测试 / 壳退出
#[cfg(test)] pub fn install_permissive_host();      // 契约可达性用例用哑宿主

pub fn classify_terminal(env: &Envelope) -> Option<(&'static str, String)>; // 纯函数（原 ingest_envelope）
pub fn install_bus_subscription(bus: &Arc<EventBus>);
pub fn notify_task_finished(session: &str, title: &str, status: &str) -> Notification;
pub fn notify_circuit_open(session: &str, title: &str) -> Notification;
fn  publish_notify(_note: &Notification) {}         // 有意为空：见 F3(i)，不发第二个事件源

pub fn status(ctx: &GatewayContext) -> Value;
pub fn show(params: &Value) -> Value;
pub fn hide(params: &Value) -> Value;
pub fn focus_conversation(params: &Value) -> Value;
pub fn create_task(ctx: &GatewayContext, params: &Value) -> Value;
pub fn open_result(params: &Value) -> Value;
```

**三条落地事实（F1 的判据，评审按这三条核）**

1. **未装宿主 → 明确拒绝，不假装成功**：回 `{ok:false, code:"UNAVAILABLE", reason:"HOST_UNAVAILABLE", error:"…没有桌面宿主…"}`。注意 `code` 用的是契约钉版的四码之一 `UNAVAILABLE`，`HOST_UNAVAILABLE` 放在 `reason` 里 —— **不是** `code:"HOST_UNAVAILABLE"`（早先的 §2 措辞按此订正，前端按 `code` 分支时别去找第五个码）。
2. **`status.exists` / `status.floating` 的唯一来源是 `host.visible()`**：`registry` 里**不再存**任何可见性布尔（初版的 `ball_visible` / `float_visible` 是「假成功」的根：翻个 bool 就回 `created:true`，屏幕上却没有窗口）。现存同名标识只允许出现在三处：模块文档里解释「为什么不存」的注释、`status()` 内的局部绑定、`mod tests` 里 `FakeHost` 的自有记账。
3. **`focus_conversation` 的 `session` 是可选参数（本裁决为最终口径）**：缺省 = 打开浮窗的「新建任务」形态；传了 = 直接落在该会话。设计期写过「必填否则 `INVALID_REQUEST`」，**作废**，以本条为准 —— 理由是浮球入口的常见动作就是「先开窗口再决定做什么」，强制带 session 会把「点一下回到对话」这个主路径卡在参数校验上。

**`taskBall.*` 出参（落盘形状，替换 §2.2 对应行）**

| 方法 | 成功载荷 |
|---|---|
| `taskBall.show` | `{ok:true, created:boolean, label:"<壳侧常量>"}` |
| `taskBall.hide` | `{ok:true, closed:true, existed:boolean, label}`（`existed` 为权威；`closed` 保留兼容） |
| `taskBall.status` | `{ok:true, exists, enabled, pending, notifications[], floating, label}` |
| `taskBall.focusConversation` | `{ok:true, created:boolean, focused:true, label:"conversation-float"}` |
| `taskBall.createTask` | `{ok:true, session:"<会话键>", created:boolean}` |
| `taskBall.openResult` | `{ok:true, method:"task.receipt", session, read:true}` |

---

## 5. 共享知识（工程师必读）

### 5.1 状态 / 分级词表（复用既有，不造新词）

| 场景 | 词表 | 单一事实源 |
|---|---|---|
| 审查严重度 | `error` / `warn` / `info` | 本设计 §2.3（新增，但**只有这三个**） |
| 补丁应用结果 | `applied` / `skipped` / `failed` | 本设计 §2.1（对齐 PRD A2 原文） |
| 会话运行态 | `queued` / `running` / `approval_pending` / `interrupted` / `failed` / `timeout` / `cancelled` / `idle` | `webui/src/utils/chat/runStatus.ts::CANONICAL_RUN_STATUS_VALUES`（**不要**在浮球里再写一份） |
| 「活动」判定 | `running` / `queued` / `approval_pending` | `TaskOverlayView.vue:36` 现有 `ACTIVE_RUN_STATUSES`（保留） |
| `pending` 字段 | 只数 `chat::running_sessions()` | `core/src/gateway/chat.rs:855` + `sessions.rs:119` |
| 插件激活态 | `declarative-only` / `native`，`restart` / `hot` | `gateway/plugin_status.rs`（不要新造） |

### 5.2 新增 i18n 键（6 语言同名，`review` 30 + `taskOverlay` 4 = **34 键**）

`review.*`（30）：`title` `navLabel` `subtitle` `generate` `generating` `regenerate` `empty` `emptyHint` `severityError` `severityWarn` `severityInfo` `colFile` `colLine` `colRule` `colMessage` `colSuggestion` `colFix` `selectAll` `clearSelection` `applySelected` `applyResult` `fixUnavailable` `fixApplied` `fixSkipped` `fixFailed` `exportMarkdown` `statFiles` `statIssues` `statTruncated` `workspaceUnknown`

`taskOverlay.*` 新增（4）：`notifications` `newTask` `openResult` `focusHint`

> 写键时**必须**一次六份齐平：en 权威、zh-Hans 必须真翻译（同值会被 `check-i18n.mjs` 判泄露）、其余 4 份只校验键集合。键名一经 T01 落地即冻结，T02–T05 只允许改**值**不允许改**名**。

### 5.3 事件名（前端订阅口径）

| 事件帧 | 来源 | 用途 |
|---|---|---|
| `session.event.review_done` | 新增 `EventType::ReviewDone`，`review.diff` 成功后 `ctx.bus.publish` | 审查面板/浮球刷新（`payload: {session, issues_total, by_severity}`） |
| `sessions.changed` | 既有 `Envelope::sessions_changed` | 浮球刷新 `taskBall.status` 的触发器 |
| `session.event.error`（`code=="CIRCUIT_TRIPPED"`） | 既有 `runtime.rs:1265` | **不新增**；core 侧 `ingest_envelope` 认这个码出 `warn` 通知 |

**埋点/审计**：`review.diff` 与 `review.applyFix` 均**不新增**审计事件（避免污染 `product::PRODUCT_EVENTS` 的 12 条口径）；只在 `tracing` 里打 `session/root/issues/applied/skipped/failed` 结构化字段（可用 `details` 键名对齐）。

### 5.4 全仓级纪律（踩过的坑）

1. **`git apply` 不走 shell**：patch 一律经 **stdin** 传给子进程，argv 只含 `["apply","--check"]` / `["apply"]` / `["apply","--check","--reverse"]`。**不把 `"apply"` 加进 `tools/git.rs::ALLOWED_SUBCOMMANDS`**（那会扩大通用工具攻击面）；`review/apply.rs` 自带 `PatchApplier` trait（`System` / `Recording`），测试注入 `Recording` 即不依赖机器装没装 git。
2. **`--check` 必须在写盘之前**：`applied` 的判定顺序是「`--check` 通过 → 真 `apply`」，而不是「先 apply 再回滚」。
3. **不新增 `RUST_OWNED_METHODS` 条目**：新增 8 个方法名均不命中 `PY_ENGINE_PREFIXES`；若未来有人给 `review.` 加了前缀，双实现守卫会立刻红 —— 那时才需要二选一。
4. **浮球不占任务栏、不做点击穿透、不压全屏**（R2）：`skip_taskbar(true)` 必须显式写；**不**调 `set_ignore_cursor_events(true)`；`always_on_top(true)` 只跟随主显示器（`app.primary_monitor()`），多显示器不做跟随。窗口创建失败**必须**回 `WINDOW_BUILD_FAILED`（带 `details.stage`），禁止静默。
5. **窗口状态一律由宿主回答**：core 不缓存「窗口是否存在」的第二份真相；`taskBall.status.exists` 每次现问 `TaskBallHost::exists()`。
6. **`stats.files_changed` 与 `sessions.fileChanges` 同源**：用同一个 `file_changes()` 调用取值，**不要**用 `FileChange` 台账的 `total`（后者是截断前的数）。
7. **`git status --porcelain` 是「无副作用」的唯一证据**：写盘类测试前后各取一次做逐字节比对，别用「文件内容没变」代替。
8. **`webui/src` 里不出现 Tauri API**：浮球/浮窗的一切动作（显示、隐藏、聚焦、新建、打开回执）都走 `rpc.call('taskBall.*')`。`TaskOverlayView.vue` 现有的 `__TAURI__` 弱探测（`:88-111`）在 T03/T05 一并删掉 —— 它正是「壳内动作绕过 RPC」这条断链的来源。

---

## 6. 任务依赖图

```mermaid
graph TD
  T01["T01 接线骨架<br/>protocol + methods + envelope<br/>+ 2 桩模块 + 6 locale<br/>（串行，一人）"]
  T02["T02 WP-A · 规则引擎与补丁生成<br/>review/{mod,rules,patchgen}.rs"]
  T03["T03 WP-A · 补丁应用+插件清单+审查面板<br/>review/apply.rs + manifest + /review"]
  T04["T04 WP-C · 悬浮球 RPC 与宿主桥<br/>task_ball.rs + gui/src-tauri/lib.rs"]
  T05["T05 WP-C · 浮球闭环前端<br/>TaskOverlayView + ConversationFloat + 路由"]
  T01 --> T02
  T01 --> T04
  T02 --> T03
  T04 --> T05
  T02 -.->|契约已定，可先写前端壳| T03
  T04 -.->|契约已定，可先写浮窗壳| T05
  subgraph WPA["WP-A（一人）"]
    T02
    T03
  end
  subgraph WPC["WP-C（一人）"]
    T04
    T05
  end
```

**并行窗口**：T01 完成（`check-rpc-contract.mjs` + `check-i18n.mjs` + `cargo test` 绿）后，T02 与 T04 可**同时开工**且互不阻塞；T03 与 T05 分别在各自链上串行。

---

## 7. 待明确事项（3 条，只有这些需要主理人拍板）

| # | 事项 | 本设计的默认取舍 | 需要拍板的原因 |
|---|---|---|---|
| Q1 | 浮球窗口 label 用 PRD 的 `task-ball` 还是仓内既有的 `task-overlay`？ | **沿用 `task-overlay`**（复用已跑通的四命令 + 不造第二个球），`taskBall.*` 返回 `label:"task-overlay"` | PRD C1/C2 的验收断言里写死了 `label:"task-ball"` 字面量；选默认即需**同步改 PRD 那两行验收**，否则 QA 会照 PRD 判红 |
| Q2 | A3 的「`/review` 在命令表中可见」用什么方法证明？ | 用 `plugins.detail {name:"dsh-code-review"}` 的 `manifest.slash_commands`（`commands.list` 在仓内不存在，写了就是幽灵声明） | 属验收口径变更；若产品要求 `/review` 真的出现在侧车斜杠菜单里，则需额外改 `pyengine`（超出 P0「零外部依赖」边界），需确认是否接受延后 |
| Q3 | C5（设置页「永久关闭浮球」）与 `config.get` 里的 `taskBall.enabled` 是否本轮做？ | **不做**（PRD 标 P1）；`taskBall.status.enabled` 本轮恒 `true`，`settings.taskBall.*` 的 6 语言键也**不写** | 它要改 `config.*`（`PY_FIRST_METHODS`，读写同源是历史雷区），混进 P0 会拖慢验证；确认不做即可把 T04 的 scope 收死 |

---

## 附录 A：与 PRD 预估改动面的偏差（供评审对账）

| 项 | PRD 预估 | 本设计 | 说明 |
|---|---|---|---|
| `core/src/review/mod.rs` | ~450 行 | ~430 行 + `rules.rs` 320 + `patchgen.rs` 210 + `apply.rs` 240 | PRD 只估了 1 个文件；**patchgen 是必须新增的**（既有 unified diff 不可应用，§1-2） |
| `gateway/task_ball.rs` | ~220 + 120 行 | ~340 行 | 多出 `TaskBallHost` trait + `install_host` + `ingest_envelope`（宿主桥与可测性） |
| `gui/src-tauri/src/lib.rs` | ~120 行 | ~190 行 | 多出 `conversation-float` 窗口与 `task_overlay_show` 返回值改造 |
| 6 份 locale | 各 +18 / +6 行 | 各 +34 键 | PRD 的 A4(+18) 与 C5(+6) 两处估算合并计；C5 本轮不做，故 `settings.taskBall.*` 的 6 键不写 |
| 新增文件数 | 2 core + 1 manifest + 1 view | 11（核心 5 + 前端 5 + manifest 1） | 前端拆出 types/composable/util 以保可单测 |

---

## 附录 B：实施期偏差登记（评审确认后接受的改法，2026-11-01）

> 主理人已拍板 Q1/Q2/Q3（沿用 `task-overlay`、`plugins.detail` 证可见性、C5 不做）。以下为实现期实际做法与本设计的**已接受偏差**，后续评审以本表为准。

| # | 偏差 | 实测 | 处置 |
|---|---|---|---|
| B1 | `review.diff` / `review.applyFix` 的错误**走载荷** `{ok:false, code, error}`，不走 `RpcError` | 与 `sessions.fileChanges` / `pet.status` 同风格，且 PRD A2 断言原文就是 `ok==false && code=="NOT_FOUND"` | **接受**，§2.1 的「一律 RpcError」以本条为准 |
| B2 | 规则码不用 `R001…R008`，改用语义名：`unwrap-in-lib` / `panic-in-lib` / `todo-macro` / `hardcoded-secret` / `dbg-println` / `oversized-fn`（6 条） | 可读性更好；`severity` 仍只有 `error/warn/info` | **接受**；不要求补 R006 行尾空白 / R007 无测试 两条（收益低） |
| B3 | `rules` 并入 `review/mod.rs`、`patchgen` 并入 `review/apply.rs`，未拆 `rules.rs` / `patchgen.rs` | 模块边界变化不影响任何门禁 | **接受**（可测性略降，见 F7） |
| B4 | `review.diff` 出参同时给顶层字段与 `data` 镜像；`stats` 用 `{files_changed, additions, deletions, issues, skipped}`，截断信息进 `notes` 文案 | 未提供 `by_severity` / `files_scanned` / `truncated` | **接受**（PRD A1 只断言 `files_changed`）；前端**不要**依赖 `by_severity` |
| B5 | `applyFix` 入参用 `ids` + `dry_run`（非 `issue_ids` / `dryRun`） | `ids` 与 PRD 原文一致 | **接受**；建议兼容 `dryRun` 别名（见 F6） |
| B6 | i18n 命名用嵌套 `review.severity.{error,warn,info}`（非 `severityError` 三键） | 更贴合本仓嵌套命名风格 | **接受**，§5.2 的键名表以本条为准；`review.*` 键名从此冻结 |
| B7 | `TaskBallHost` 落盘形状与设计期不同：trait 四方法**不传/不回 label**（label 是壳侧常量，core 无从得知），`show/hide/focus_conversation` 只回 `Result<bool, String>`，`exists()` 合并为 `visible() -> (bool, bool)` | 单一真值来源：窗口状态只能由宿主回答，label 由宿主与 core 各自持有常量必然漂移，索性不进协议 | **接受**；§4.3 已按落盘写 |
| B8 | 缺宿主的错误回 `{ok:false, code:"UNAVAILABLE", reason:"HOST_UNAVAILABLE"}`，**不是** `code:"HOST_UNAVAILABLE"` | `gateway/methods.rs` 的契约钉版把错误码限死在 `INVALID_REQUEST / NOT_FOUND / UNAVAILABLE / INTERNAL` 四码；多一个码就多一条前端漏判路径 | **接受**；§2.2 / §4.3 已订正，前端请按 `code` 分支、`reason` 仅作展示与日志 |
