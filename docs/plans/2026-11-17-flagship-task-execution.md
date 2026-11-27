# 旗舰任务执行链（对话页一句话驱动）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: 用 `superpowers:subagent-driven-development` 逐任务实施（本仓由项目经理派发团队成员执行）。步骤用 `- [ ]` 勾选跟踪。
> **本仓覆盖**：技能模板里的「Commit」步骤**一律替换为验证步骤** —— 用户明确要求工作区保持不提交，禁止 `git commit` / `push` / `checkout` / `restore` / `stash`（边界：本条仅限技能模板的 Commit 步骤替换，不覆盖仓库其它流程）。

**Goal:** 让用户在对话页发一句话（如「帮我用画布编排工作流完成 30 集短剧剧本并自动生成与管理资产」），玛格丽特能真正路由到能力、并行执行、把进度实时显示出来、把产物落盘并可回看 —— 而不是静默失败或伪完成。

**Architecture:** 先修**系统性阻塞**（事件面终态推送、首动作可发性判定、入口可发现性、统一进度契约），再按旗舰场景做**垂直切片**（每片自带端到端验收）。事件面是总闸：Rust `envelope_to_frame` 把侧车终态事件拍平成 `session.event.status`，导致 11 类任务族的「完成/失败/取消」全部只能靠轮询兜底 —— 不修这条，任何垂直切片的执行可视化都是假的。

**Tech Stack:** Rust（`core/`，serde_json / tokio / 事件总线）、Python 侧车（`pyengine/`，opensquilla gateway）、Vue3 + Vite + Pinia + vue-i18n（`webui/`）、Playwright e2e + vitest + cargo test、统一门禁 `scripts/verify.sh`。

**Spec:**
- `docs/audit/2026-11-17-pm-integrated-findings.md`（整合台账：根因 R1–R15、批次 B0–B8、文件归属）
- `docs/audit/2026-11-17-runtime-interaction-audit.md`（真机取证：P0-1…P2-8，证据根 `temp/2026-11-17-runtime-audit/`）
- `docs/audit/2026-11-17-four-surface-experience-and-execution-audit.md`（静态审计）

## Global Constraints

每个任务的要求都隐含包含本节全部条款。

- **无新鲜验证证据，不得声称完成。** 完成声明须附本次运行输出；`[SKIP]` 永远不算通过。权威档 `bash scripts/verify.sh --clean --all`（60 项，单一真源 `scripts/gate-facts.json`）。
- **退出码不得经管道取。** 一律 `cmd > /tmp/x.log 2>&1; echo NAME_EXIT=$?`，或 `set -o pipefail`。报告引用这个退出码，不是管道尾部输出。
- **禁止提交类操作。** 不 `git add`/`commit`/`push`/`tag`/`publish`；不 `git checkout`/`restore`/`stash`/`clean`。撤销只能用编辑法或 `git show HEAD:<path>` 手工比对。
- **并发脏树。** 工作区长期有约 870–1490 条他会话改动。只改本任务归属文件；`scripts/audit-wiring.py --update-baseline` **禁止**；不得为了让门禁变绿而放宽基线、删测试、加 skip。
- **Rust 构建隔离（契约 R9）。** 每个施工单用独立 `CARGO_TARGET_DIR`（例：`export CARGO_TARGET_DIR=D:/Downloads/Marguerite/temp/target-<taskid>`），不得指向 E 盘（`check_drive_policy` 会判红）。不得因此跳过 `--clean --all`。
- **探针隔离。** 真实 `~/.marguerite` 一律不读不写：用隔离 `--data-dir` / `--config-dir` / `HOME`。不放真实凭据、不触真实支付。
- **不碰他会话进程。** 18791 端口 / node PID 7488 属并发会话，禁止 kill。自选空闲端口（先 `netstat -ano` 落盘再挑）。
- **证据落点。** 截图/日志/JSON 一律落 `temp/<日期-任务>/`（`.gitignore:171` 的 `/temp/` 命中）。**不要**落 `artifacts/` —— `.gitignore:297-303` 的反否定规则会把 `*.png`/`*.log` 重新纳入 git 可见面（边界：本条仅限证据文件落点约定，不覆盖其它产物路径）。
- **界面文案纪律。** 禁止把内部方法名（`sandbox.terminal.spawn`）、本机绝对路径、未翻译中文串直接甩到 en 界面。错误必须是人话 + 可行动下一步。
- **前端只有一处。** 只改 `webui/`（Vue）。`gui/src` React 已归档，禁止复活（`verify:no-frontend` 守卫）。
- **新增「坑」写 `docs/agents/04-gotchas.md`，新增门禁/命令写 `docs/agents/02-build-and-test.md`，架构不变量写 `docs/agents/03-invariants.md`。** 不往 `AGENTS.md` 堆细节。

---

## 波次与依赖

```
A1 判定探针（测试工程师）──┐
A2 事件面修复（全栈）──────┼─→ B* 系统性阻塞 ─→ C* 旗舰垂直切片
A3 任务链调研（调研员）────┘
```

- **A1 / A2 / A3 并行**，文件归属互不重叠（见各任务 Files）。
- **B 波入口闸**：A1 给出「Send 静默」的判定结论（是业务缺陷 / 环境陷阱 / 无凭据预期行为），A2 事件面绿。
- **C 波入口闸**：A3 给出每条旗舰链的「已有能力 / 缺口 / 可执行路径」映射，且 B3 统一进度契约落地。
- 未过闸不得开工下游 —— 否则会去修一个不存在的问题，或做出没有真源进度的假可视化。

---

## Task A1: chat.send 首动作判定探针 + 可复用隔离运行时夹具

**归属成员：** 测试工程师
**Files:**
- Create: `temp/2026-11-17-send-probe/probe_send.mjs`（探针，落 temp，不入 git 可见面）
- Create: `temp/2026-11-17-send-probe/harness.md`（可复用起服务步骤 + 端口/隔离目录约定）
- Create: `docs/audit/2026-11-17-send-path-verdict.md`（判定结论文档，唯一入 git 可见面的交付物）
- Modify: 无源码改动（**本任务零源码改动**）

**Interfaces:**
- Consumes: `docs/audit/2026-11-17-runtime-interaction-audit.md` §1 的环境事实与 §3 P0-1 的复现步骤
- Produces: 判定结论三选一 + 证据路径；B 波「首动作可发性」施工单以此为前置

**背景（必须先读，避免重复已否证的假设）：**
- 真机实测：新 profile 打开 `/control/chat`，Esc 关首启弹窗，输入 `Reply with exactly: OK`，Send `enabled=true`，点击后 4s 内**无任何 send 类 WS 帧**，输入框不清空，`main` 文本 55s 恒 551 字符，无 toast / 无 Stop / 无错误。Enter 同样 `newFrames: []`。
- 静态两侧**都已接线**：`webui/src/composables/chat/useChatSend.ts:1811` 与 `:2338` 都有 `await options.rpc.call<ChatSendResponse>('chat.send', params)`；`webui/src/stores/rpc.ts:290-336` 的 `call()` 未初始化会 throw、否则 `waitForConnection(..., {abortAction:'reject', timeoutAction:'reject'})` —— **不可能静默 no-op**。Python 侧 `pyengine/src/opensquilla/gateway/rpc_chat.py:566` 有 `@_d.method("chat.send", scope="operator.write")`。
- ⇒ 「没接线」已被否证，「能用」未被证明。**本任务就是来判定这个矛盾的**，不是来修的。
- 已知环境陷阱：`--host 127.0.0.1` 起 Vite 时 `/ws` 握手 **403**（`pyengine/src/opensquilla/gateway/origin_guard.py:240-246` 跨端口只放行 `localhost` 主机名；`webui/vite.config.ts:87` 的 `/ws` 代理没像 `/api`（82-84 行）那样剥 Origin）。**必须用 `http://localhost:<port>` 访问**，否则测的是环境不是产品。
- 已知 guest 策略：`pyengine/src/opensquilla/gateway/guest_rpc_policy.py:120-128` 会抛 `GuestRpcPolicyError`（method not allowed / guest identity unavailable），`:132-148` 对 chat.send 做归一化。`auth_mode='none'` 下的身份判定是重点怀疑对象。

- [ ] **Step 1: 起隔离运行时并落盘证据**

```bash
mkdir -p temp/2026-11-17-send-probe/{gw/{config,data,home},logs,shots}
netstat -ano > temp/2026-11-17-send-probe/logs/netstat.txt 2>&1; echo NETSTAT_EXIT=$?
# 从 netstat 里挑两个空闲端口（记为 WEB_PORT / GW_PORT），不要用 18791
```

网关（**不要**用 `uv run opensquilla`，仓库根没有 `pyproject.toml`，实测 exit 2）：

```bash
HOME=D:/Downloads/Marguerite/temp/2026-11-17-send-probe/gw/home \
pyengine/.venv/Scripts/opensquilla.exe gateway run --bind 127.0.0.1 --port <GW_PORT> \
  > temp/2026-11-17-send-probe/logs/gateway.log 2>&1 &
curl -s -o temp/2026-11-17-send-probe/logs/health.json -w '%{http_code}' \
  http://127.0.0.1:<GW_PORT>/health > temp/2026-11-17-send-probe/logs/health.code 2>&1; echo HEALTH_EXIT=$?
```

Vite（`OPENSQUILLA_GATEWAY_URL` 指向网关），浏览器**用 localhost 主机名**打开 `http://localhost:<WEB_PORT>/control/chat`。

- [ ] **Step 2: 写探针， instrument 到能区分四种失败**

探针必须同时采集下列信号（缺一项就无法判定）：
1. `page.on('console')` 全量 + `page.on('pageerror')` 全量（含 stack）；
2. `page.on('websocket')` 的 **framessent / framereceived 原文**（不是数量）；
3. 点击前后 `document.querySelector('textarea').value`、`main.innerText.length`、toast 文本、`[role=progressbar]` 计数、Stop/Cancel/Retry 控件计数；
4. 在页面里 hook `WebSocket.prototype.send`，记录**每一次** send 的 method 名与时间戳（区分「rpc.call 没被调用」与「调用了但连接没就绪被 reject」）；
5. 网关日志里 grep `chat.send`、`GuestRpcPolicyError`、`guest`、`scope`、`operator.write` 的原文行。

判定分支（写进结论文档，逐条给证据）：
- **A. handler 没进入** → 前端事件绑定/禁用态缺陷（`useChatSend` 的调用方）；
- **B. handler 进入但 rpc.call 抛异常** → 连接/超时/未初始化，属**错误被吞**（UX 缺陷 + 可能有真连接问题）；
- **C. 帧发出但网关拒** → guest 策略 / scope / 身份，属后端准入缺陷；
- **D. 帧发出且网关接受但无回复** → 无模型凭据的**预期**行为，缺陷仅在「零反馈」。

- [ ] **Step 3: 跑探针，取退出码**

```bash
node temp/2026-11-17-send-probe/probe_send.mjs > temp/2026-11-17-send-probe/logs/probe.log 2>&1; echo PROBE_EXIT=$?
```

- [ ] **Step 4: 写判定文档**

`docs/audit/2026-11-17-send-path-verdict.md` 必须含：判定分支（A/B/C/D，可多选但要说清主因）、每条结论对应的**原文证据行**（文件 + 行号或日志原文）、复现命令与退出码、隔离性核验（`find temp/.../gw -type f | wc -l` 与真实 `~/.marguerite` 未被触碰的证明）、以及**明确列出仍未覆盖的**。
⚠️ 无论判定为哪一支，「首动作静默失败、零用户可见反馈」本身已确认为 UX 缺陷 —— 这条直接进 B 波，不等判定。

- [ ] **Step 5: 清理并核验（替代 Commit）**

只 kill 本轮自己起的进程（先 `Get-Process -Id <pid> | Select Id,ProcessName` 逐个确认归属），复核端口释放；`git status --porcelain -- docs/audit` 只应新增本文档。不 commit。

**验收标准：** 判定文档给出可执行结论（能直接据此开施工单），四路信号齐全，退出码不经管道，零源码改动，零真实凭据，未碰他会话进程。

---

## Task A2: 事件面终态推送修复（R1）+ 跨语言守卫补盲

**归属成员：** 全栈工程师
**Files:**
- Modify: `core/src/gateway/events.rs`（白名单 `:61-75`、守卫 `:227-323`、新增测试）
- Modify: `core/src/events/envelope.rs`（`EventType` 枚举 `:42`、`as_str` `:104-130`、解析 `:140-170`、roundtrip 表 `:840-850`）
- Modify: `core/src/gateway/orchestrate.rs:626-634`（`publish_agent_event`）
- Modify: `core/src/tui/workbench/state.rs:1180-1195`（仅当编译器报 non-exhaustive match 时补分支）
- Modify: `webui/src/composables/useSessionListSubscription.ts:100-117`（补两个订阅）
- Modify: `webui/src/composables/useSessions.ts:1139-1147`（补一条状态映射）
- Test: `core/src/gateway/events.rs` 内 `#[cfg(test)] mod tests`；`webui/src/composables/useSessionListSubscription.test.ts`（若无则新建）
- **不得改**：`webui/src/views/FleetView.vue`（它已订阅 `agent.started`/`agent.stopped`，修好事件面即自动生效）；`scripts/wiring-baseline.json`；任何门禁脚本

**Interfaces:**
- Consumes: `Envelope::new(EventType, serde_json::Value, impl Into<String>)`（`envelope.rs:312`）、`envelope_to_frame(&Envelope, u64) -> serde_json::Value`（`events.rs:82`）
- Produces: 线格式事件名 `task.succeeded` / `task.failed` / `task.cancelled` / `task.timeout` / `task.abandoned` / `task.budget_exhausted` / `agent.started` / `agent.stopped` 原样到达前端；`PYENGINE_TOP_LEVEL_EVENTS` 为白名单单一真源

**已核实的前置证据（不用再查）：**
- 侧车发射点：`pyengine/src/opensquilla/gateway/task_runtime.py:4534` → `await self._emit(task.envelope.session_key, f"task.{status.value}", payload)`；`:1569` `"task.queued"`；`:4319` `"task.running"`。
- 状态枚举：`pyengine/src/opensquilla/session/models.py:65-76` `AgentTaskStatus` = queued / running / succeeded / failed / cancelled / timeout / abandoned / budget_exhausted（8 个）。
- Rust 白名单只放行 queued / running（`events.rs:61-75`），其余走 `other => format!("session.event.{other}")`（`:93`）被拍平成 `session.event.status`。
- 前端订阅了 6 个（`useSessionListSubscription.ts:100-117`），其中 **4 个永远收不到**；`task.abandoned` / `task.budget_exhausted` **没订阅**。
- `useSessions.ts:1139-1147` 的 `eventStatus` 已有 `task.abandoned → interrupted`，**缺** `task.budget_exhausted`。
- 守卫盲区：`WEBUI_SUBSCRIPTIONS`（`events.rs:237-243`）只 concat 了 `useChatRpcSubscriptions.ts` + `useChatApprovals.ts`，**不含** `useSessionListSubscription.ts` ⇒ 结构上不可能报出这个缺口。
- `orchestrate.rs:626-634` 把 `agent.started` 塞进 `EventType::Status`、`agent.stopped` 塞进 `EventType::Done` ⇒ 线名变成 `session.event.status` / `session.event.done`，`FleetView.vue:308-318` 的两个订阅是死的（同文件的 `models.changed` 是活的）。

- [ ] **Step 1: 隔离构建环境**

```bash
export CARGO_TARGET_DIR=D:/Downloads/Marguerite/temp/target-a2
cargo --version > /tmp/a2_toolchain.log 2>&1; echo TOOLCHAIN_EXIT=$?
```

若 cargo 不在 PATH，按 `rust-verify-clean-build` 技能显式 export 工具链路径；**不得**因此跳过测试。

- [ ] **Step 2: 写失败测试（终态任务事件）**

在 `core/src/gateway/events.rs` 的 `mod tests` 内追加（`pyengine_envelope` 辅助函数已存在于 `:139`）：

```rust
    /// R1：侧车终态任务事件必须原样透传。此前白名单只有 queued/running，
    /// 其余被 `other => session.event.{other}` 拍平成 status —— 前端泳道
    /// 永远停在 running，成功/失败/取消只能靠轮询兜底。
    #[test]
    fn pyengine_terminal_task_events_are_forwarded() {
        for name in [
            "task.succeeded",
            "task.failed",
            "task.cancelled",
            "task.timeout",
            "task.abandoned",
            "task.budget_exhausted",
        ] {
            let frame = envelope_to_frame(&pyengine_envelope(json!(name), "pyengine.s1"), 1);
            assert_eq!(
                frame["event"], name,
                "{name} 被拍平，前端收不到终态，任务泳道永远停在 running"
            );
        }
    }

    /// R1b：编排事件是 Rust 自己发的顶层名，不能被 Status/Done 信封吞掉。
    #[test]
    fn agent_lifecycle_events_keep_top_level_names() {
        for (ty, expected) in [
            (EventType::AgentStarted, "agent.started"),
            (EventType::AgentStopped, "agent.stopped"),
        ] {
            let env = Envelope::new(ty, json!({ "agent": "a1" }), "ws.s1");
            assert_eq!(envelope_to_frame(&env, 1)["event"], expected);
        }
    }
```

- [ ] **Step 3: 跑测试确认红**

```bash
cargo test -p marguerite-core --lib gateway::events > /tmp/a2_red.log 2>&1; echo A2_RED_EXIT=$?
```

期望：`pyengine_terminal_task_events_are_forwarded` **断言失败**（实际 `session.event.status`）；`agent_lifecycle_events_keep_top_level_names` **编译失败**（`EventType::AgentStarted` 不存在）。两种红都要在报告里贴原文。

- [ ] **Step 4: 扩白名单（最小实现，第一部分）**

`core/src/gateway/events.rs:61-75` 的 `PYENGINE_TOP_LEVEL_EVENTS` 追加六项，并写清为什么：

```rust
    // R1：终态任务事件。侧车 `task_runtime.py:4534` 以 `f"task.{status.value}"`
    // 发射 AgentTaskStatus 全部 8 个取值；只放行 queued/running 会让泳道永远
    // 停在 running。每一项都必须在前端有真实订阅（下方守卫会逐条核）。
    "task.succeeded",
    "task.failed",
    "task.cancelled",
    "task.timeout",
    "task.abandoned",
    "task.budget_exhausted",
```

- [ ] **Step 5: 补前端订阅与状态映射**

`webui/src/composables/useSessionListSubscription.ts` 在 `task.succeeded` 订阅之后追加（`onRunStatus` 签名是 `(event: string, payload: SessionEventPayload) => void`，无需改类型）：

```ts
      options.rpc.on('task.abandoned', payload =>
        options.onRunStatus?.('task.abandoned', payload as SessionEventPayload),
      ),
      options.rpc.on('task.budget_exhausted', payload =>
        options.onRunStatus?.('task.budget_exhausted', payload as SessionEventPayload),
      ),
```

`webui/src/composables/useSessions.ts` 的 `eventStatus` 表追加（复用已有可渲染状态，不新造 UI 词汇； dedicated 预算态留给 B3）：

```ts
      'task.budget_exhausted': 'interrupted',
```

- [ ] **Step 6: 加 EventType 变体并接线（第二部分）**

`core/src/events/envelope.rs`：枚举加 `AgentStarted` / `AgentStopped`（serde 是 `rename_all = "snake_case"`，线键为 `agent_started` / `agent_stopped`）；`as_str` 加两臂返回 `"agent_started"` / `"agent_stopped"`；解析函数加两臂；roundtrip 测试表（`:840-850`）加两行。

`core/src/gateway/events.rs::envelope_to_frame` 的 match 加两臂（放在 `desktop_action_done` 之后、`other` 之前）：

```rust
        // 编排生命周期（R1b）：顶层名，前端 FleetView 直接订阅。
        "agent_started" => "agent.started".to_string(),
        "agent_stopped" => "agent.stopped".to_string(),
```

`core/src/gateway/orchestrate.rs:626-634` 改为按 kind 选对信封类型：

```rust
fn publish_agent_event(bus: &EventBus, session: &str, kind: &str, payload: Value) {
    // 此前一律塞 Status/Done，线名被拍平成 session.event.status/done，
    // FleetView 的 agent.started/agent.stopped 订阅是死的。
    let ty = match kind {
        "agent.stopped" => EventType::AgentStopped,
        _ => EventType::AgentStarted,
    };
    bus.publish(Envelope::new(ty, payload, session));
}
```

编译器会列出所有需要补分支的 `match`（已知 `core/src/tui/workbench/state.rs:1180-1195` 可能命中）。逐一显式补齐，**不得**用 `_ =>` 兜底吞掉新类型。

- [ ] **Step 7: 补守卫盲区（防复发，这一步不能省）**

`core/src/gateway/events.rs` 的 `WEBUI_SUBSCRIPTIONS` 加入真实订阅文件，并新增侧车状态枚举源：

```rust
    const PY_SESSION_MODELS: &str =
        include_str!("../../../pyengine/src/opensquilla/session/models.py");
    const WEBUI_SUBSCRIPTIONS: &str = concat!(
        include_str!("../../../webui/src/composables/chat/useChatRpcSubscriptions.ts"),
        include_str!("../../../webui/src/composables/chat/useChatApprovals.ts"),
        // R1：任务终态的真实订阅点在这里。此前守卫只嵌了上面两个文件，
        // 结构上不可能报出「侧车发 8 个、前端只收 2 个」这个缺口。
        include_str!("../../../webui/src/composables/useSessionListSubscription.ts"),
    );
```

在 `pyengine_event_subscriptions_match_across_languages` 里追加**枚举驱动**的断言（不是手抄名单 —— 侧车将来加第 9 个状态也要能红）：

```rust
        // 侧车 AgentTaskStatus 的每个取值都必须能穿过白名单到达前端。
        assert!(
            PY_TASK_RUNTIME.contains("f\"task.{status.value}\""),
            "task.* 的 f-string 发射点消失了，守卫失去锚点"
        );
        for status in [
            "queued", "running", "succeeded", "failed",
            "cancelled", "timeout", "abandoned", "budget_exhausted",
        ] {
            assert!(
                PY_SESSION_MODELS.contains(&format!("= \"{status}\"")),
                "AgentTaskStatus.{status} 在侧车枚举里不存在，守卫名单已漂移"
            );
            let name = format!("task.{status}");
            assert!(
                PYENGINE_TOP_LEVEL_EVENTS.contains(&name.as_str()),
                "{name} 不在白名单，会被拍平成 session.event.status"
            );
            assert!(
                WEBUI_SUBSCRIPTIONS.contains(&format!("'{name}'")),
                "{name} 在前端没有订阅，放行它只会扩大伪造面"
            );
        }
```

- [ ] **Step 8: 跑测试确认绿（Rust + 前端）**

```bash
cargo test -p marguerite-core --lib gateway::events > /tmp/a2_green.log 2>&1; echo A2_GREEN_EXIT=$?
cargo test -p marguerite-core --lib events::envelope > /tmp/a2_env.log 2>&1; echo A2_ENV_EXIT=$?
cd webui && npx vitest run src/composables/useSessionListSubscription.test.ts > /tmp/a2_vitest.log 2>&1; echo A2_VITEST_EXIT=$?
npx vue-tsc --noEmit -p tsconfig.json > /tmp/a2_tsc.log 2>&1; echo A2_TSC_EXIT=$?
```

前端测试要断言：喂 `task.abandoned` / `task.budget_exhausted` 事件后 `onRunStatus` 被以对应事件名调用（用 mock rpc 的 `on` 注册表触发，不要靠真实网关）。

- [ ] **Step 9: 负例自证守卫真的会红（防「守卫是摆设」）**

临时把白名单里的 `"task.succeeded"` 注掉，重跑 Step 8 第一条，**必须**红且报错文案指向 `task.succeeded`；确认后**用编辑法改回**（禁止 `git restore`）。把这一步的红/绿两次退出码都写进报告。

- [ ] **Step 10: 全量门禁（替代 Commit）**

```bash
bash scripts/verify.sh --clean --all > /tmp/a2_gate.log 2>&1; echo A2_GATE_EXIT=$?
grep -c '\[PASS\]' /tmp/a2_gate.log; grep -n '\[FAIL\]\|\[SKIP\]' /tmp/a2_gate.log
```

任一 `[FAIL]` 即禁止声称完成。`[SKIP]` 逐条说明原因，不计入通过。若因他会话脏树导致某项红，**必须**区分「本次改动引入」与「开工前既有」：用 `git stash` 是禁止的，改用 `git show HEAD:<path>` 比对 + 只回退自己那几行的编辑法来定责。

**验收标准：** 六个终态任务事件 + 两个编排事件线名原样到达前端（单测证据）；守卫加入真实订阅文件且枚举驱动；负例自证守卫会红；`--clean --all` 本次运行输出齐全；零提交；只改归属文件。

---

## Task A3: 十条旗舰任务链的能力映射调研

**归属成员：** 调研员
**Files:**
- Create: `docs/audit/2026-11-17-flagship-task-chains.md`
- Modify: 无源码改动（**零源码改动、零构建**）

**Interfaces:**
- Consumes: 整合台账 `docs/audit/2026-11-17-pm-integrated-findings.md`（R1–R15 已确认，不要重复调查）
- Produces: 每条链的「chat 意图 → 能力路由 → 编排/鼠标集群 → 执行 → 产物落盘」五段映射 + 缺口清单 + 最小可执行切片建议；C 波据此开单

**十条链（用户原话场景，逐条都要有结论）：**
1. 画布前端设计稿 + 画板设计前后端与数据流程图，启用鼠标集群多智能体并行完成
2. 3D 建模：按图片或文本 1:1 还原与渲染
3. 鼠标集群操控电脑，可视化剪辑某目录素材（内置剪辑器 / 剪映 / Adobe）
4. 画布编排工作流做 30 集短剧剧本（或情绪短片，自动 Q&A 与用户互动生成剧本），自动生成与管理资产，用导演台 + 场务提升质量
5. 按提示词生成图片
6. 把图片变成可编辑 PSD 且不损伤主体
7. 操控电脑用 WPS 做国赛级竞赛 PPT（精致商业团队审美）+ SWOT 分析 + 财务报表放进 Word
8. 完整 ERP 系统（前端 + 后端 + 数据库），满足 50 人公司
9. iOS 风格情感陪伴 APP（创新）
10. 小程序游戏：吸引人、简单、能靠充值与广告变现，素材自己生成

**已知锚点（省时间，但仍需自己核实路径与现状）：**
- WPS / Office：`scripts/smoke_wps_desktop.py`、`scripts/dev/build_wps_ppt.ps1`（注意 `scripts/dev/README.md` 明示该目录**不受维护、不被任何门禁跑**，其中的脚本**不能当质量信号**）
- 3D：`blender/`、`island3d/`、`webui/src/components/island/world3d/`
- 类 PSD 分层：pyengine（2026-11-16 已有一轮「分层改图去残留」工作，需核实落到哪些方法/文件）
- 鼠标集群 / 电脑操作：`core/src/tools/computer_use.rs`、`desktop.*` 方法族（Rust 侧，本轮真机未起 ⇒ 现状为「不可评」而非「不存在」）
- 工作流：整合台账已确认**网关侧零方法、无 DAG**；`/studio` 只有面板
- 小程序：`/control/miniapp` 是面向 wechat/douyin/alipay 的**生成器**，且自陈产物不落盘

- [ ] **Step 1: 逐链定位五段，给 path:line 证据**

每条链输出一张表：段位 / 现状（已实现·部分·缺失·不可评）/ 证据 path:line / 缺口 / 补法。
**证据分级必须标注**：E2 实测 / E1 静态 path:line / E0 推断 / 不可评。禁止把「grep 没命中」当「不存在」——  absence 断言必须做别名位置扫描（例如 3D 要同时扫 `blender`/`gltf`/`glb`/`mesh`/`three`/`world3d`）。

- [ ] **Step 2: 判定每条链的最小可执行切片**

给「一句话输入 → 最少需要补哪几处 → 产物落在哪 → 怎么验」的四元组。优先级排序按「用户可感知的完成度 / 施工成本」，并明确指出哪些链**当前根本不可能端到端**（例：需要真实模型凭据、需要商业软件许可证、需要 iOS 签名）。

- [ ] **Step 3: 第三方与开源边界**

剪映 / Adobe / WPS 的自动化可行性（有无 CLI / COM / UIA 可达路径，许可证与 ToS 边界）；候选高星开源项目（例：分层编辑、3D 重建、DAG 编排）给 star 量级、许可证、接入成本与**法律边界**。不下载、不安装、不改依赖 —— 本任务只给结论。

- [ ] **Step 4: 速度与准确率专项**

已确认可复现证据：网关日志 `No module named 'joblib'` → `squilla_router.strategy_unavailable` → `local ML routing is disabled ... using default-tier routing`。核实缺失依赖的完整清单与安装口径（**只给命令，不执行安装**），以及路由命中率/降级率有无界面化量具。

- [ ] **Step 5: 交付（替代 Commit）**

```bash
bash scripts/assert-deliverables.sh docs/audit/2026-11-17-flagship-task-chains.md > /tmp/a3_assert.log 2>&1; echo A3_ASSERT_EXIT=$?
git status --porcelain -- docs/audit > /tmp/a3_status.log 2>&1; echo A3_STATUS_EXIT=$?
```

**验收标准：** 10 条链全部有结论（含「不可评」也要说清缺什么前提）；每条断言带证据分级与 path:line；absence 断言附别名扫描口径；给出可直接开单的最小切片；零源码改动、零安装、零提交（边界：本条是 A3 审计链的验收要求，未覆盖实现与实测结论）。

---

## B 波：系统性阻塞（入口闸 = A1 判定 + A2 绿）

以下每项是独立可验收的施工单，**详细步骤在派发前按 A1/A3 结论补全**（现在写死步骤等于猜接口，违反本仓「不猜代码位置与接口形状」的规矩）。文件归属已锁定，互不重叠。

| 单号 | 目标 | 归属文件（独占） | 验收证据 |
|---|---|---|---|
| B1 | 首动作可发性：无凭据/未连接时 Send 就地内联报错 + 指回接入模型商，按钮 disabled 带原因，草稿不清空但可见「为什么没发出去」 | `webui/src/composables/chat/useChatSend.ts`、`webui/src/components/chat/*Composer*` | 新 profile e2e：点 Send 后 3s 内出现可读原因 + 下一步入口；零静默 |
| B2 | 入口可发现性：左栏 4 条硬编码 vs 34 条 primary 路由；用户点名的 11 族全部无持久入口 | `webui/src/router/nav.ts:134-137`、`webui/src/router/sharedRoutes.ts` | 11 族均可从持久导航到达；`/graph` 有 group/nav；能力搜索可命中 PPT/Word/图片生成 |
| B3 | 统一执行契约：11 族统一 `%` / 耗时 / 阶段 / 取消 / 失败原因；预算耗尽有专属态 | 新建 `webui/src/composables/useRunProgress.ts` + 各族面板接入 | 每族至少一条真跑或注入事件的 e2e：进度递增、耗时递增、取消生效 |
| B4 | 马卡龙默认 + token 契约 + 375 适配 | `webui/src/themes/registry.ts:58`、`webui/src/themes/macaron/*`、`webui/src/styles/*` | 716 元素取样达标（渐变/毛玻璃/圆角/低饱和）；375 下 `/design` 无粘连断字；视觉守卫全绿 |
| B5 | 连接与错误面：`/ws` 代理剥 Origin、e2e 网关入口修复、错误脱敏 + i18n、studio 自相矛盾态收敛 | `webui/vite.config.ts:87`、`webui/playwright.config.ts:18`、studio 错误渲染处 | IP 访问不再 403；`uv run` 入口可用或改成可用入口；en 界面无中文串/无本机路径；提交与可用性互斥 |
| B6 | 官网 splash 不吃点击 + 后台危险操作确认 + 报价单一真源 | `website/index.html`、`server/app/admin_static/*`、`website/pro-catalog.json` | 首屏 600ms CTA 可点（`elementFromPoint` 命中自身）；危险写有二次确认；停用文件不再作为报价源 |
| B7 | 工作流 DAG + 协作在场态走 WS（当前轮询导致 stale 冻结） | 网关工作流方法族（新）、`webui/src/views/DesignView.vue` 光标层 | DAG 可编排可执行；光标有活动态与新鲜度；拖拽 ops 计数真增 |
| B8 | 速度与准确率：joblib 路由降级、`/api/health` 404 无退避、33 RPC/加载含 ≥5 必失败、Computer Use 执行前截图/窗口校验 | `pyengine` 路由依赖声明、health 轮询处、`core/src/tools/computer_use.rs` | 路由不再默认兜底（或界面显式告知降级）；health 有退避与负缓存；首屏无效往返收敛 |

**B 波共同验收：** 每单结束跑对应隔离档（`--webui` / `--core` / `--pyengine` / `--website` / `--server`），整波收口跑一次 `bash scripts/verify.sh --clean --all`，退出码不经管道。

---

## C 波：旗舰垂直切片（入口闸 = A3 映射 + B3 契约）

每条链一个切片，**每片必须端到端可验**：对话页发一句话 → 看到阶段与进度 → 产物落盘 → 可回看。产物断言一律用 `bash scripts/assert-deliverables.sh <路径...>`，不接受「调用了工具」当完成。

排序（按用户可感知完成度 / 成本，A3 结论可调整）：
1. **C5 图片生成**（最短链，先打通「一句话 → 产物落盘」范式）
2. **C6 图片 → 可编辑 PSD**（已有 11-16 基础，主体不损伤需量化验收）
3. **C1 设计稿 + 架构/数据流图 + 鼠标集群并行**
4. **C4 短剧工作流 + 导演台/场务 + 资产管**（依赖 B7 DAG）
5. **C7 WPS PPT + SWOT + Word 报表**（依赖 Computer Use 真机）
6. **C2 3D 1:1 还原与渲染**
7. **C3 素材剪辑（内置 / 第三方）**
8. **C8 ERP / C9 陪伴 APP / C10 小程序游戏**（工程量最大，需先定技术路线与产物形态）

**C 波硬约束：** 需要真实凭据 / 商业软件许可 / 平台签名的链，**必须**在切片里显式声明前提，并用可复现的替代验收（例：假 provider 的回放夹具 + 产物结构断言），不得用「不可评」冒充完成。

---

## 需要用户拍板的事项（不阻塞 A/B 波，项目经理不代决）

| 事项 | 为什么必须用户定 |
|---|---|
| APP 端路线（PWA / 跨端壳 / 原生） | 四端闭环缺端，路线决定后续全部工程量与发布渠道 |
| 真实报价与设备数上限 | `website/license-tiers.json` tier 0 是 `price:0` + `note:"示例值，待所有者确认"`，`max_devices` 0 处 —— 商业条款不能由施工方编 |
| 是否接真实支付 | 涉及资金与合规，探针一律不触 |
| 后台鉴权升级（当前单密码 + 公网挂载） | 安全边界变更 |
| 开源引入的法律边界（tldraw / OmniParser 权重等） | 许可证与商用合规 |
| 更新通道 manifest 的发布方 | 已修「版本提示链到 opensquilla 仓库」（`update_check.py` 回退页改为 Marguerite-Releases）；但 `DEFAULT_UPDATE_CHANNEL_ROOT` 仍指向 `opensquilla-releases.oss-cn-beijing.aliyuncs.com`，而 Tauri 更新器用的真源是 `KLJyouth1/Marguerite-Releases/releases/latest/download/latest.json`（schema 与 pyengine 的 channel manifest **不兼容**）。要让 Python 侧更新检查报出正确版本，必须由发布流程额外产出 `stable.json`（channel schema）；这是发布流水线决策，不能靠改代码猜 |
| 安装遥测是否默认上报 | 现状：公开构建默认上报（`network_policy.network_observability_disabled` 仅在 internal edition / 显式 opt-out / 配置关闭时为真），而首启写「Runs locally — your data stays on your machine」。改默认会同时影响 update check 语义与 `test_install_telemetry.py` 一批用例，属隐私策略决策；我方不擅自翻转默认值，建议由所有者定「默认关 / 明确告知 + 可见开关」二选一 |

## 未覆盖项与风险（诚实列出）

- Rust core 网关本轮**从未启动**（`target/` 为空，审计轮禁用 cargo）⇒ PPT/Word/电脑操作/Terminal 的端到端与产物落盘**全部未验证**。A2 会首次真构建，届时才能把这些从「不可评」转为可评。
- 无真实模型凭据 ⇒ 所有「质量」类断言目前只能验结构与流程，不能验输出品质。
- 竞品源 8 个中 7 个未抓取；视觉守卫阈值未读；18 条路由未逐条真渲染；离线/长任务续跑/审批实机流/真实下单未测。
- 并发脏树（约 870–1490 条他会话改动）使「门禁红」的定责成本升高；`useSessions.ts` 等热点文件有被他会话同时编辑的风险 —— 施工前后都要 `git diff --stat -- <file>` 确认只有自己的改动。
- 所有门禁项数（60）目前是台账读数，**尚未本轮实跑复核**（边界：仅限台账转述，未覆盖本轮实测）。