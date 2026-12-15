# VM-01 决策记录：本地 VM 走路径 A（零新 RPC，探测既有 sandbox.*）（2026-12-10）

> 台账落点：`artifacts/task-ledger-2026-12-10.md` §一C VM-01（「决策记录写入
> `docs/design/2026-12-03-local-vm-architecture.md` 状态行**或新册**」——本会话受「禁止修改任何既有文件」
> 约束，故选**新册**；原架构册 §4 的 `vm.*` 契约草案维持「草案未实现」原状，本文件是其决策接续）。
> 来源：《Marguerite桌面端全量改造》只读规划报告 S34（附件 `9be3b954…_Marguerite桌面端全量改造_2026-12-10_12-06.md:2190-2193`）。
> 本文所有 path:line 均为 2026-12-10 只读实测；未核实项显式标注。

## 1. 决策

**选定路径 A。** 即：不注册任何 `vm.*` RPC，前端 `webui/src/stores/vm.ts` 的 absent 判定与状态读数
改为探测**既有** `sandbox.*` 方法；`vm.*` 生命周期按钮在网关未提供对应方法前保持禁用并写明原因。

两条路径的定义（规划报告 :2191-2192 原文口径）：

| 路径 | 内容 | 代价 |
|---|---|---|
| **A（选定）** | 改 `vm.ts` 探测既有 `sandbox.setup.status` / `sandbox.provider.capabilities` / `sandbox.snapshot.*` / `sandbox.policy.update` / `sandbox.run_mode.preference.set`（均已在 `core/src/gateway/protocol.rs` 声明） | 零 core 改动、零 `SUPPORTED_METHODS` 变更，`check-rpc-contract.mjs` 不会红 |
| B（否决） | `protocol.rs` 加 10 条 `vm.*` + `methods.rs:2956 dispatch_rust` 加 10 个转发分支 | 必须走「RPC 契约官」串行（protocol+methods+消费端三处齐全），否则 `check_wiring_claims` 判幽灵声明（规划报告 :2678 10.3 条：只写 protocol 不写实现即 G8 反向红） |

## 2. 理由（逐条带证据）

1. **A 已部分落地，B 从零开始**：`vm.ts:146-165` 的 `SANDBOX_METHODS` 注释即写明「路径 A：`vm.*` 尚未上线……直接读既有通道」；
   `vm.ts:332` `sandboxBacked`、`vm.ts:343-351` `restorePointChannel` / `restorePointOwnedElsewhere` 已实现；
   `vm.test.ts:284`（provider.capabilities 边界探针）与 `vm.test.ts:378-430`（sandbox.status 真实读取、无通道时不发调用）已有测试锁死。
2. **B 的串行成本**：架构册 `docs/design/2026-12-03-local-vm-architecture.md:47-64` 的 10 方法契约全部标注「草案未实现」，
   且错误码 2410–2419 实施前还须对照网关错误码台账核碰撞（:50-51）；台账 G2/G3 轨已声明 protocol.rs 写入须单点串行。
3. **诚实口径不变**：`vm.ts:9-19` 红线（absent 态、不合成假数据、`check-rpc-contract.mjs` 门控刻意不写字面量）在 A 下原样保留；
   `vm.ts:167-197` `SandboxStatusProbe` 明确「回包没有 ready 字段，绝不合成 ready 布尔」。
4. **叙事边界**：sandbox 不是虚拟机（`vm.ts:149-153` 注释、架构册 §3 B 档口径 :41-45）；A 不改变这一点，B 也不会——
   真 hypervisor 属架构册 §8 的 A 档预研，与本决策正交。

## 3. 决策后的现状差异（VM-02 派工须吸收）

| 项 | 台账 VM-02 原文 | 实测现状 | 处置 |
|---|---|---|---|
| absent 判定探测对象 | 「探测 `sandbox.setup.status` 等」 | `vm.ts` 实际接线的是 **`sandbox.status`**（:332/:520-566 区段）与 **`sandbox.provider.capabilities`**（:32-36 import）；`sandbox.setup.status` 仅在 `SANDBOX_METHODS:159` 登记、**未见调用点** | 派工时二选一：补 `setup.status` 探测，或修订 VM-02 措辞；本文不裁定 |
| `vm.pause/resume` 恒 `VM_UNSUPPORTED` | VM-02 验收项 | 路径 A 下 `vm.*` 整体缺席，按钮由 `actionAvailability`（`vm.ts:362-385`）以 `vm.reasons.gatewayPending` 置灰；「恒 VM_UNSUPPORTED 结构化报错」条款**仅在方法被注册后才有意义** | 保留为「若未来转 B」的前置约束（架构册 :57、:84-85、:114） |
| UI 写「还原点（工作区级）」 | VM-02 验收项 | 「还原点」字样已在 `vm.ts`（7 处）、`components/vm/VmStatusCard.vue`、`locales/zh-Hans.json` 出现；**六语 locale 与 VmConsoleView.vue 全文未逐条核验** | 未核实——VM-02 执行时补查 |

## 4. 反转条件

若产品坚持对外命名空间必须是 `vm.*`（例如第三方 MCP 客户端按 `vm.*` 集成），则转路径 B，
且必须同批满足：`protocol.rs` + `methods.rs` 分派臂 + 真实消费端三处齐全、错误码避开 2401–2407/2505、
`methods.rs` 内 RUST_OWNED/RUST_FIRST/ASYNC_ONLY 不变量单测（台账 DSH-02 同款要求）、RPC 契约官串行。

## 5. 状态行

- VM-01：**已决策（路径 A）**，本文件即决策记录；决策本身零代码改动，不触发任何门禁。
- VM-02：待做，按上表差异修订后派工；验收判据仍以 `check-rpc-contract.mjs` 绿 + `vm.test.ts` 更新绿为准。
