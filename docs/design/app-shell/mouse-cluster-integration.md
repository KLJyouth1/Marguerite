# 鼠标集群 / 电脑操控集成规格（APP 跨端壳消费侧）

- 日期：2026-11-19
- 状态：**规格草案**。全部 core 引用为只读 path:line，不重造、不修改；新增 RPC 门面为设计提案，实现归属 core/gateway（石磐安对齐），本任务禁碰。
- 上游设计：`docs/design/remote-control-protocol.md`（远程业务面，未实现）、`docs/design/remote-control-threat-model.md`。

## 1. 现有能力盘点（单一事实源，只读引用）

### 1.1 鼠标集群（已实装，CLI 触达）

| 能力 | 事实源 |
|---|---|
| 逻辑指针模型：`OwnerKind`（Main/Expert/Team/Subagent/Swarm）+ 颜色/标签，`owner` 是归属唯一真源 | `core/src/desktop_automation/mouse_cluster.rs:31-61` |
| 所有者解析 `parse_owners`（`main,expert:<n>,team,sub:<id>,swarm:<n>`，同屏 ≤9 指针） | `mouse_cluster.rs:80-130` |
| 屏幕边界兜底 `bounds_or_default`（非 Windows 退假想屏，仅干跑） | `mouse_cluster.rs:133-135` |
| 轨迹 `trajectory`（smoothstep，末点严格落目标） | `mouse_cluster.rs:160-171` |
| 事件/帧契约：`ClusterEvent`（Started/Moved/Clicked/Finished）、`Frame{tick,positions}` | `mouse_cluster.rs:174-185` |
| 编排入参 `ClusterSpec`：**默认 dry-run**，`live` 与 `clicks` 必须显式同开才注入/点击 | `mouse_cluster.rs:187-199`（`:192-195`） |
| 执行 `run`：逐帧回调；点击在末帧逐 worker「先移到位再点」（硬件光标只有一个） | `mouse_cluster.rs:208-295`（点击语义 `:264-281`） |
| ASCII 可视化 `render_ascii`（终端多光标动画 + 图例） | `mouse_cluster.rs:298-332` |
| CLI 入口 `marguerite mouse cluster [--owners …] [--live] [--clicks] [--json]` | `core/src/cli/program.rs:3797-3898`；帮助 `:749`、`:945-960` |
| 键鼠注入原语 `pointer::move_to` / `pointer::click` | `mouse_cluster.rs:256`、`:271-273` → `core/src/desktop_automation/pointer.rs` |

**缺口 G7**：`mouse_cluster` 无网关 RPC 方法（`core/src/gateway/protocol.rs` 的 `desktop.*` 清单 `:334-349` 不含 cluster），Frame/Event 流当前只有 CLI 一个出口。

### 1.2 电脑操控框架（已实装，网关触达）

| 能力 | 事实源 |
|---|---|
| 驱动注册/启动/附着/动作/停止：`AppRegistry::{global,register,launch,attach,run_action,stop_all,list_apps}` | `core/src/desktop_automation/registry.rs:38,59,67,94,100,129,157` |
| 敏感动作闸门：`Policy::{set_enabled,require_confirmation,confirmation_reason,point,sensitive_target,scan_command_text}`，前端确认 + 后端兜底拒绝 | `core/src/desktop_automation/policy.rs:138,152,162,183,203,233`；全局 `:277` |
| Windows UIA 真实后端 `WindowsUiaSource`（零状态 Send+Sync；每次调用新建 STA 线程 + mpsc 超时回传；绝不编造控件树，失败返回 Unavailable/OsFailure/NodeNotFound/Unsupported） | `core/src/desktop_automation/windows_uia.rs:757,765`；线程模型 `:12-26`；失败语义 `:28-32` |
| 平台边界：COM/UIA 仅 Windows 编译；非 Windows 不注册，`desktop.launch` 返回 2401；键鼠兜底走 `tools::computer_use`，结构化优先 | `core/src/desktop_automation/mod.rs:20-21,27-28,42-43` |
| 网关方法面：`desktop.list_apps/launch/attach/action/windows/a11y/snapshots/stop/automation.set` + 事件 `desktop.action_done` | `core/src/gateway/protocol.rs:334-349,753`；分发 `core/src/gateway/methods.rs:1198-1200,3653-3658` |
| 审计：所有动作经 Recorder 落快照，写动作带 before/after 回执 | `mod.rs:24-26`；`core/src/desktop_automation/recorder.rs` |

## 2. 集成方案（提案，不改 core）

### 2.1 链路

```mermaid
flowchart LR
  subgraph Phone["移动薄壳（Android/iOS）"]
    UI["集群可视化视图\n消费 Frame/ClusterEvent"]
    Pair["配对/会话\nremote.session.open"]
  end
  subgraph Host["Windows 宿主"]
    RG["远程业务面监听器\n(LAN TLS, 缺口 G1)"]
    GW["统一网关 127.0.0.1:18790"]
    MC["mouse_cluster::run\n(dry-run 默认)"]
    REG["AppRegistry + Policy + UIA"]
  end
  Pair -->|"Ed25519 签名信封"| RG
  UI -->|"desktop.cluster.* (提案)"| RG --> GW
  GW --> MC -->|"Frame/Event 流"| RG --> UI
  GW --> REG -->|"ActionReceipt + 审计"| RG --> UI
```

### 2.2 新增 RPC 门面（设计提案，命名沿用 `desktop.*` 风格）

| 方法 | 入参（映射 ClusterSpec） | 出参 | 备注 |
|---|---|---|---|
| `desktop.cluster.run` | `owners`（parse_owners 规格串）、`seconds`、`fps`、`targets?`（`x,y;…`）、`live=false`、`clicks=false` | `{runId, ticks}` + 事件流 | 远程会话**强制 live=false/clicks=false**（见 §3）；参数校验复用 `parse_owners` 错误文案 |
| `desktop.cluster.stop` | `runId` | `{stopped}` | 中断编排（run 循环需支持取消，实现时评估） |
| 事件 `desktop.cluster.frame` | — | `Frame{tick,positions[]}` + workers 图例（id/label/color） | 按 fps 节流；WS 出站沿用连接级 `seq` |
| 事件 `desktop.cluster.event` | — | `ClusterEvent` 四态 | 审计/时间线消费 |

电脑操控复用**现有** `desktop.a11y / desktop.action / desktop.windows`（`methods.rs:1198-1200`），不新增；移动端只订阅 `desktop.action_done`（`protocol.rs:753`）渲染回执。动作证据要求遵守 `check_action_evidence` 门禁语义：成功路径须带外部副作用证据 token，回读不算证据。

### 2.3 移动端渲染（消费侧，webui 归属，规格仅约定契约）

- 集群视图按 `Frame.positions` 逐帧画胶囊指针：取 `worker.color` 上色、旁标 `owner.label`、半透明轨迹尾（`mouse_cluster.rs:14-18` 覆盖层设计已定，Windows 端由置顶小窗绘制，移动端在 webview 内 canvas 绘制，同一份帧数据）。
- 归属不做二次推断：`owner` 是唯一真源（`mouse_cluster.rs:17-18`）。
- 降级：WS 断流 → 定格最后一帧 + 「连接已断」横幅；无帧数据 → 空态引导，不渲染假指针。

## 3. 平台差异与安全（硬边界）

1. **注入只在宿主**：`live/clicks` 只允许宿主本地管理面开启；远程业务面（手机）一律 dry-run 可视化 + 经确认的 `desktop.action` 写动作。理由：`mouse_cluster.rs:22-23` 的误点防护 + 手机无宿主硬件光标。
2. **写动作双闸**：`Policy.require_confirmation`（`policy.rs:152`）触发时，移动端弹确认 UI，宿主后端兜底拒绝未确认请求；`sensitive_target`/`scan_command_text`（`:203,233`）命中的目标/命令文本在确认框原样展示。
3. **非 Windows 宿主**：UIA/COM 不注册（`mod.rs:27-28`），`desktop.launch` 2401 → 移动端能力卡显示「宿主不支持桌面操控」，集群仍可 dry-run（`bounds_or_default` 假想屏，`mouse_cluster.rs:133-135`）。
4. **鉴权**：全部经 remote-control-protocol 会话（Ed25519 设备签名 + session token + scope + 防重放 seq）；集群/操控方法需列入远程白名单 scopes 提案，**协议扩项回抛石磐安**，本规格不私自定稿。
5. **UIA 线程模型不可绕**：任何实现不得把 COM 指针跨线程传递（`windows_uia.rs:12-26`）；移动端永远不直接触碰该层。

## 4. 测试要点

- 契约测试：`desktop.cluster.run` 默认 dry-run 断言（对齐 `mouse_cluster.rs:397-418` 现有干跑单测语义：不触 OS、必产帧、Started/Finished 齐全）。
- 远程拒绝面：远程会话携带 `live=true` 必须被拒（fail-closed），负例进契约族测试。
- 点击落点：多 worker 点击各自目标点（回归 `mouse_cluster.rs:264-266` 记载的「全落最后指针」缺陷）。
- 确认闸门：敏感动作未确认 → 后端拒绝 + 移动端提示；确认后 `ActionReceipt` 带 before/after 与证据 token。
- 降级：断网/宿主休眠/非 Windows 宿主三态截图证据；`[SKIP]` 不算通过（AGENTS.md §8）。
- 实现落地时的完成声明须过 `bash scripts/verify.sh --clean --all`（本任务禁跑，留给实现批次）。