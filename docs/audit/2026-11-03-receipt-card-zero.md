# 交付回执卡不出现：根因与真机验证

> 结论：**C —— 回执数据已产出、RPC 可读取，但前端未渲染。**
> 根因不是 `task.receipt` 未实现，也不是数据为空，而是父组件把挂载条件硬绑定到 `showTurnOutcome`；Rust `chat.history` 又不返回前端所读的 `turn_outcomes`，导致真实工具回合结束后 `showTurnOutcome=false`，`DeliveryReceiptCard` 根本没有挂载。
> 修复日期：2026-11-04（文件名按任务指定保留）。本任务未修改 `core/src`，未新增页面。

## 1. 已落地 / 还差

| 已落地 | 还差 / 诚实边界 |
|---|---|
| 渲染链、数据链逐行定位；A/B/C 三态用原始 RPC 与 DOM 证据判定 | 全仓 `scripts/verify.sh --clean --all` 未运行：共享工作树有多条并发线，不能抢占 core target，也不能把别人的红灯算作本任务结果 |
| 前端最小修复 + 空证据六语种降级 + 两条回归 | 最新全量前端测试与最新 `vue-tsc` 仍有并发线引入的失败，见第 8 节；本任务相关 44 条测试全绿 |
| 真实 `write_file` / `read_file` 成功任务，真实文件 27 字节 | 模型云账号返回 HTTP 402，本机 Ollama 离线；最终真机任务使用临时 mock LLM 仅驱动工具调用，工具、文件、台账和 RPC 均为真实生产路径，未手工构造回执或产物 |
| 修前 `.receipt=0`，修后成功会话 `.receipt=1`；960×632 真机截图 | `task.receipt` 的相对路径产物回查仍误报 `present=false`，截图中因此显示 `no longer on disk`；实际文件已由独立 Read 证实存在。该问题在 core 侧，未越界修改 |

## 2. 渲染链（文件:行号）

1. `webui/src/views/ChatView.vue:266-322`：`ChatMessageList` 接收真实 `renderedMessages`、`sessionKey`。
2. `webui/src/components/chat/ChatMessageList.vue:45-92`：渲染 `AssistantMessage`；`:show-turn-outcome="isTurnTip(index)"`、`:turn-started-at="turnStartTs(index)"` 在当前工作树的 `:76-78`。
3. `webui/src/components/chat/ChatMessageList.vue:266-268`：`isTurnTip` 的第一道条件是 `if (!message?.turnOutcome || !message.turnKey) return false`。没有 `turnOutcome` 就一定不会把 `showTurnOutcome` 传给助手消息。
4. `webui/src/components/chat/AssistantMessage.vue:219-224`：`DeliveryReceiptCard v-if="showReceipt"`，传入 `sessionKey / since / until`；组件 import 在 `:418`。
5. 修前 `showReceipt` 的第一项就是 `!!props.showTurnOutcome`（本次 diff 可直接看到被移除的该行）。因此第 3 步为 false 时，卡片连 `onMounted` 都不会执行。
6. `webui/src/components/chat/DeliveryReceiptCard.vue:271-289`：挂载后调用 RPC；参数含 `sessionKey`、`limit:50`，以及可选 `since/until`。

## 3. 数据链（文件:行号）

- 前端：`DeliveryReceiptCard.vue:283` 调 `rpc.call<TaskReceipt>('task.receipt', params)`。
- 后端 dispatch（只读核对，未修改）：`core/src/gateway/methods.rs:2291` → `task_receipt`。
- 后端聚合（只读核对，未修改）：`core/src/gateway/task_receipt.rs:146`，聚合会话工具行、文件改动、产物和用量。
- 历史水合（只读核对，未修改）：`core/src/gateway/sessions.rs:349` 的 `chat_history`。真实返回没有 `turn_outcomes` 顶层字段；前端 `useChatHistory.ts:300-315` 只有从该字段才能附加 `message.turnOutcome`。

## 4. A / B / C 三态证据

| 判定 | 原文证据 | 结论 |
|---|---|---|
| A：数据未产出 | 成功会话 `agent:main:webchat:rcptfinal2` 的 `task.receipt` 返回：`"counts":{"userTurns":1,"assistantTurns":1,"toolCalls":2,"toolFailures":0,"changes":1,"artifacts":1}`；`"changes":[{"path":"receipt-card-real-proof.txt","kind":"modify","tool":"write_file"}]` | **排除 A**。工具、文件改动和产物数据均已产出 |
| B：产出但未送达 | 同一 RPC 直接返回 `changes` 和 `artifacts`，且修后组件原样读取并显示这些字段 | **排除 B**。RPC 数据可达；阻塞发生在父组件挂载之前 |
| C：送达但未渲染 | 修前真实工具回合 DOM：`receiptCount:0`、`turnOutcomeCount:0`，同时页面有 `Tools 2 call(s)`；`chat.history` 的工具行有 `write_file/read_file`，但没有 `turn_outcomes` | **确认 C**。`showTurnOutcome=false` 导致 `v-if` 不挂载卡片 |

### 成功任务的原始工具片段（脱敏，未改写语义）

```json
{
  "role": "assistant",
  "text": "已真实创建并读取核对 receipt-card-real-proof.txt。",
  "tool_calls": [
    {
      "name": "write_file",
      "input": "{\"path\":\"receipt-card-real-proof.txt\",\"content\":\"receipt-real-proof-20261104\"}",
      "result": "wrote 27 bytes to receipt-card-real-proof.txt",
      "elapsedMs": 17,
      "ok": true
    },
    {
      "name": "read_file",
      "input": "{\"path\":\"receipt-card-real-proof.txt\"}",
      "result": "receipt-real-proof-20261104",
      "elapsedMs": 11,
      "ok": true
    }
  ]
}
```

该 `chat.history` 响应只有 `messages / has_more / cursors / canonical_* / returned / total`，没有 `turn_outcomes`。

## 5. 最小修复

1. `webui/src/components/chat/AssistantMessage.vue:669-683`
   - 新增 `hasReceiptEvidence`：真实 `artifacts / toolCalls / timeline tool-group` 均可证明交付；
   - `showReceipt` 改为收尾条件不变，但证据条件为 `showTurnOutcome || hasReceiptEvidence`，不再让缺失的可选终态字段单独否决真实交付。
2. `webui/src/components/chat/DeliveryReceiptCard.vue:32-34,178-187`
   - RPC 已返回对象时保留卡片；
   - `emptyReceipt` 时显示 `chat.receipt.noReceipt`，徽标为 `unavailable`，不伪造文件、验证或用量；
   - 方法不存在（旧后端）仍按既有版本差异处理，不制造错误回执。
3. `webui/src/locales/{zh-Hans,en,ja,fr,de,es}.json:5486`
   - 补齐六语种 `noReceipt`；中文为“本次未生成回执。”
4. `webui/src/components/chat/AssistantMessage.receipt.test.ts:122,148`
   - 正例：没有 `turnOutcome`、有真实工具记录时必须出现，并能展开文件名和耗时；
   - 反例：RPC 有响应但没有交付证据时必须显示降级文案，`.receipt` 不得静默消失。
5. `webui/src/components/chat/AssistantMessage.tool-state-scope.test.ts:4,113`
   - 旧测试环境补装生产必需的 Pinia；未修改任何既有断言。

## 6. 修前 / 修后真机证据

### 修前

真实工具回合结束后的 DOM 查询：

```text
receiptCount: 0
turnOutcomeCount: 0
assistantCount: 2
页面同时包含: Tools 2 call(s)
```

新增回归修前运行：`npx vitest run src/components/chat/AssistantMessage.receipt.test.ts`

```text
Test Files  1 failed (1)
Tests       2 failed (2)
exit code: 1
```

第一条 `task.receipt` 调用次数为 0；第二条 `.receipt` 数量为 0，准确覆盖两个断点。

### 修后

最终成功会话：`agent:main:webchat:rcptfinal2`。

```text
receiptCount: 1
turnOutcomeCount: 0
assistantCount: 1
receiptTexts: ["Delivery receiptNot verified1 files · 1 artifacts · 2 tool calls"]
expanded: true
fileRows: ["receipt-card-real-proof.txt", "receipt-card-real-proof.txt"]
```

独立文件读取也确认 `E:\agent-work\formation-dock\runtime-data\receipt-card-real-proof.txt` 内容为 `receipt-real-proof-20261104`。

截图：`docs/audit/2026-11-03-receipt-card-zero.png`

- 分辨率：**960×632**，DPR=1；
- 抓取方式：TRAE 浏览器自动化操作真实 Vite 源码页 `http://127.0.0.1:5183/control/chat?session=agent:main:webchat:rcptfinal2`，展开 `.receipt__head` 后截图；
- 原始截图由浏览器工具落盘，再复制到上述审计路径；未拼接、未设计复刻、未改 DOM。

## 7. 测试与守卫

### 本任务最终相关回归

命令：

```text
npx vitest run src/components/chat/AssistantMessage.tool-state-scope.test.ts src/components/chat/AssistantMessage.receipt.test.ts src/components/chat/DeliveryReceiptCard.changes.test.ts src/components/chat/receiptViewModel.test.ts src/components/chat/AssistantMessage.activity-fold.test.ts
```

原文与退出码：

```text
Test Files  5 passed (5)
Tests       44 passed (44)
exit code: 0
```

### 类型与架构守卫

- `npm run typecheck`：在并发线改坏 `ChatMessageList/useDynamicWindow` 之前运行，exit 0；包含 `vue-tsc --noEmit`。
- `npm run check:architecture`：exit 0；i18n 六语种全键对齐、无英文泄漏，RPC 合同守卫通过。
- 最新 `npx vue-tsc --noEmit`：exit 2，错误全部指向并发改动的 `ChatMessageList.vue` 与缺失的 `useDynamicWindow`；本任务文件没有新增类型错误。
- `git diff --check`（本任务文件）：exit 0。

## 8. 全量测试的诚实边界

一次 `npx vitest run` 全量运行得到：

```text
Test Files  6 failed | 574 passed | 1 skipped (581)
Tests       6 failed | 5563 passed | 1 skipped (5570)
exit code: 1
```

其中 `AssistantMessage.tool-state-scope.test.ts` 的 Pinia 兼容问题由本次新挂载路径触发，已修复并在第 7 节复验通过。其余失败为当前共享工作树的并发问题：

- `useDynamicWindow.test.ts`：被测模块不存在；
- `primaryRail.test.ts`：路由数 58/59、`/formation` 目的地缺路由；
- `contractParity.test.ts`：`packs.execute` 声明漂移；
- `ChatComposer.workspace.test.ts`、`SetupProviderCredentialCard.test.ts`：与回执无关的既有/并发断言失败；
- 随后 `ChatMessageList.layout.test.ts` 又出现 `virtualized/displayedMessages` 未定义，本任务未修改该文件。

因此：**可以证明回执缺陷已按根因修复并取得真机证据，但不能声称当前共享工作树全量测试或全仓门禁全绿。**

## 9. 另一个独立 core 缺口（不在本次越界修复）

真实文件存在，但 `task.receipt` 对相对路径产物返回 `present:false`。可选修复方案（需 core 侧 owner 另行实施）：

1. 在 `task_receipt` 回查时按会话绑定的工作区根解析相对路径，而不是按网关进程 cwd；
2. 在工具登记产物时保存规范化绝对路径，回查使用该路径，并保留越界校验与脱敏规则。
