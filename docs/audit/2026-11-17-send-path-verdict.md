# 2026-11-17 chat.send 首动作判定（A1 收口）

> 归属：计划 `docs/plans/2026-11-17-flagship-task-execution.md` Task A1。
> 判定人：项目经理（成员分派连续三次未返回，末段由项目经理依据**已采集证据**独立完成）。
> **零源码改动、零构建、零提交。** 本文只给判定与修复方向，不做修复。

## 0. 一句话判定

**分支 A —— 发送被「活动项目预检」拦下，而且只有弹窗、没有就地提示。**

点 Send/Enter 时 `useChatSend.onSend` 确实进入了，输入也非空，但被
`validateActiveProjectBeforeSend()` 判为 `workspace-required`：因为当前是**未绑定工作区的新草稿会话**，
代码转而**打开「Choose project」选择器**并静默 `return`。用户一旦把选择器关掉（Esc / Cancel），
这次点击就**无声消失**：不发帧、不清草稿、不报错、不 toast。
「chat.send 没接线」与「没有凭据」**均为伪因**（边界：本轮证据仅限该未绑定工作区草稿会话中的这两条推定，不覆盖其它入口或其它会话状态下的发送路径）。

## 1. 证据链（全部为本轮已有的 E2 实测）

### 1.1 后端与传输是好的（排除 C / D 支）
`temp/2026-11-17-send-probe/probe_send.json` → `directRpcProbe`：

```text
ok: true
res.status: "accepted"      res.task_status: "queued"
durationMs: 1040
framesOut[0].method: "chat.send"
framesOut[0].raw: {"type":"req","id":"38","method":"chat.send","params":{...}}
```

页面内直呼同一 `sessionKey` 的 `chat.send` 成功 ⇒ 网关准入、scope、guest 策略、凭据都**不是**原因。

### 1.2 正常点击确实一条 send 帧都不发
同文件 `verdictHints` / `steps`：

| 字段 | 值 |
|---|---|
| `chatSendFrameEmittedByClick` | `false` |
| `chatSendFrameEmittedByEnter` | `false` |
| `composerClearedByClick` | `false` |
| `taAfter` | `"Reply with exactly: OK"`（原样） |
| `mainTextLen` | `549 → 549` |
| `progressbarsAfterClick` | `0` |
| `toastsAfterClick` | `[]` |
| `pageErrorCount` | `0` |
| `steps[0].newSends` | `["workspaces.list", "sandbox.path.list"]` |

`probe_remount.json` 与 `logs/probe4.log` 复现同一结果（重挂载、新建任务、刷新、二次发送全部 `ta` 不变）。

### 1.3 关键旁证：点击后弹出的不是 send，而是项目选择器
同文件 `modals` 中，`tag: "before-enter"` 的条目：

```text
cls:  modal-overlay modal-shell modal-shell--grid
text: Choose project  These paths are on the Gateway host.  Parent directory  Browse
      New folder  .opensquilla  memory  Cancel  Use the default workspace  Choose selected directory
closedBy: Escape
```

而 `steps[0].newSends` 里那两条 `workspaces.list` / `sandbox.path.list` **正是该选择器加载目录树所需的 RPC**。
⇒ 点击 Send 触发的是「打开项目选择器」，不是「发送」。

### 1.4 `isPreviewOnly` 不是原因（先前嫌疑已排除）
`verdictHints.chatStateAt350ms`：`isPreviewOnly: true`，但 `livePhase: "ready"`、
`liveSendBlockedReason: null`、`composerSendBlockedMessage: ""`。
代码里 `liveSendBlockedReason` 在 `livePhase === 'ready'` 时恒为 `null`（`ChatView.vue:2928-2940`），
所以 `sendBlockedReason` 这一关**没有**拦截 —— 拦住的是项目预检这一关。

## 2. 因果链（逐行）

1. `ChatView.vue:3662 onSend` → `await dispatchCurrentInput(...)`（`chatSend.onSend`）。
2. `webui/src/composables/chat/useChatSend.ts:1332-1341`：

   ```ts
   if (hasPayload) {
     if (options.sendBlockedReason?.value) return          // ← 未触发（值为 null）
     if (options.validateActiveProjectBeforeSend) {
       if (await refreshedActiveProjectBlocksSend()) return // ← 在这里静默返回
     }
     ...
   ```

3. `useChatSend.ts:636-653 refreshedActiveProjectBlocksSend()`：`return Boolean(reason)`；
   `catch { return true }`。**任何原因都不带文案、不 toast、不内联错误。**
4. `webui/src/composables/chat/useChatProjectController.ts:216-252`：

   ```ts
   if (!workspaceId) {
     if (defaultWorkspaceAllowedFor.value === key) return null
     if (rpc.canChooseProject) {
       workspaceGateOpen.value = true
       projectPickerOpen.value = true
       return 'workspace-required'      // ← 判定来源
     }
     return activeWorkspaceSendBlockedReason.value
   }
   ```

5. 探针 `activeWorkspaceStatus: "none"`（非 `error`），所以跳过错误恢复分支，直接落到 `!workspaceId`
   → 弹选择器 → 探针 Esc 关掉 → `onSend` 已 `return`，本次点击**不可恢复地丢弃**。

## 3. 这说明了什么（对 P0-1 的修正）

**不是「发送功能坏了」，而是「首次发送的前置条件没有可发现性，且取消路径静默」。**
原运行时审计写「Send 静默无效、界面零反馈」方向是对的，但机制应更正为：

- 界面**有**一次反馈（项目选择器弹出），但它**不在输入框附近**、也没有解释「为什么没发出去」；
- 关掉选择器 = 无声取消，草稿原样保留，用户会认为按钮坏了；
- Send 按钮在未绑定工作区时仍是 `enabled=true`，没有任何前置提示。

严重度维持「阻断首次任务」，但**修复成本远低于「重接 RPC」** —— 不需要碰传输层。

## 4. 修复方向（未实施）

1. **就地反馈**：`refreshedActiveProjectBlocksSend()` 返回 `true` 且 `reason === 'workspace-required'` 时，
   在输入框上方显示一行可行动原因（「先选一个项目目录，或使用默认工作区」）+ 一个「选择项目」按钮；
   选择器被 Esc/Cancel 关闭时补一条 toast，明确「未发送：需要先选择工作目录」。
2. **可发现性前置**：未绑定工作区时，Send 按钮保持可用但带提示文案，或在 composer 里常驻当前工作区状态。
3. **不要**靠 `sendBlockedReason` 解决 —— 它在本场景为 `null`，语义是传输/预览态，与本缺陷无关。
4. 顺手核：`refreshedActiveProjectBlocksSend` 的 `catch { return true }` 会把网络异常也变成静默丢弃，
   应与「需要选项目」区分，至少落一条 warn + toast。

## 5. 隔离性与凭据（如实）

- 网关日志开头：`home=D:/Downloads/Marguerite/temp/2026-11-17-send-probe/gw/home`，
  debug log 在 `temp/.../gw/data/state/logs/` ⇒ **本次网关是隔离的**。
- `logs/real_home_diff.txt` 显示真实 `~/.marguerite` 在 18:29–18:30 有写入（`long_running.db`、`automations`），
  且 `automations/hourly/memory.md` 在 **20:02（探针收工后）仍在写** ⇒ 那些写入由**另一个常驻进程**产生，
  最可能是并发会话的网关（18791 / PID 7488）或本机已装的调度器。**归因到具体 PID 本轮未取证，标「定不了」**，
  需要时用 `Get-CimInstance Win32_Process` + 文件句柄（handle.exe）确认。
- 网关日志有 `env.loaded key=MARGUERITE_API_KEY source=D:\Downloads\Marguerite\.env`（`.env` 已被 `.gitignore:2` 忽略）。
  探针加载了仓库 `.env` 里的真实 key ⇒ **「无凭据」这一支排除**；`directRpcProbe` 因此是真调通。
  本轮**没有**真实支付、没有破坏性操作；模型侧是否产生付费调用未计量（不可评）。

## 6. 未覆盖（不得当作已验证）

- **未在「已绑定工作区」的会话里复测一次完整发送并看到回复** —— 因此「绑定工作区后发送就正常」是
  **强推断（E0）而非实测**。下一步探针：先点「Use the default workspace」，再发同一句，抓 `chat.send` 帧与 `task.*` 终态。
- 未验证选择器的可访问性（焦点陷阱、Esc 语义、键盘可达）。
- 未验证「项目预检 7s 超时」在真实慢网下的表现（`deadlineAt = Date.now() + 7_000`）。
- 隔离性归因未落到 PID（见 §5）。

## 7. 复现命令与退出码

```text
node temp/2026-11-17-send-probe/probe_send.mjs        # 历史运行，PROBE_EXIT=0
pyengine/.venv/Scripts/opensquilla.exe gateway run --bind 127.0.0.1 --port 18802   # 隔离 home
npm run dev -- --host localhost --port 18801          # 必须 localhost，IP 会 403
```

证据根：`temp/2026-11-17-send-probe/`（68 个文件：`probe_send.json` / `probe_send3.json` /
`probe_remount.json` / `logs/`）。探针遗留进程（18801/18802）已由项目经理停止并复核端口释放；
18791（并发会话）未触碰。

## 8. 复测补记（2026-11-17 21:13，§6 第一条未覆盖项已关闭）

新起隔离运行时（网关 18811 / Vite 18812，均 localhost），跑
`temp/2026-11-17-chain5-probe/probe_bind_send.mjs`（`PROBE_EXIT=0`）。结论：

1. **绑定工作区后，发送真的通了。** 弹窗出现 → 点 `Use the default workspace` → 再点 Send，
   出站帧里出现 `chat.send`（`sawChatSend=true`）；同批还出现 `artifacts.list` / `chat.history`。
   ⇒ §2 的因果链**闭环**，A1 判定成立。
2. **回合失败但反馈质量合格。** 界面渲染出完整失败卡：
   `SystemError: No provider available (ref: c2307f4c)` / `Failed · 1s` / `Turn failed` /
   `Rerun this turn` / `Edit and resend` / `View logs` / `Technical details` / `Execution timeline`。
   草稿被清空（已发送成功），且明确写「Your message is saved… no need to send it again」。
   ⇒ 原审计「零反馈」只适用于**未绑定工作区**的状态；发送之后的失败路径反馈是可用的。
3. **失败根因是 provider 未配置，不是代码。** 网关日志：
   - `provider_pending_configuration provider='tokenrhythm' hint='configure an API key'`
   - `provider_deployment.unresolved provider='tokenrhythm' reason='missing_credential'`
   - `provider_deployment.unresolved provider='openrouter' reason='missing_credential'`
   - `turn_runner.no_provider … code='no_provider' turn_outcome={'kind':'failed','reason':'no_provider','retryable':False}`
4. **一个新增的真实缺口**：仓库根 `.env` 里确有 `MARGUERITE_API_KEY` / `MARGUERITE_MODEL`
   且本轮被加载（`env.loaded` 2 次），但默认 provider `tokenrhythm` 仍报 `missing_credential`
   ⇒ **key 存在但没映射到默认 provider**。这就是「配了 key 还是一句话跑不动」的可复现路径，
   属于配置/接线缺陷，应在 B 波单独立项（不要归因到用户没配）。
5. 附带事实：技能目录本轮刷新 `added=103`（不是 56；56 是 `skills/` 顶层条目数，含目录型技能展开后的 103）。

**这次复测仍未覆盖**：真正跑完一个回合（需要可用 provider）、产物落盘、artifact 面板可点开。

