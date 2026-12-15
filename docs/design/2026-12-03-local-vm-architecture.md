# 本地桌面端自带虚拟机 · 架构与落地（2026-12-03）

> 状态：设定落地文档 + **本轮已定口径**（UI 接真实探测，由并行会话实现 webui `VmConsole` 与 APP 卡片）。
> 产品叙事变更：从「agent 的电脑操控跑在 7×24 云电脑」改为「**桌面端自带本地虚拟机**」——
> 电脑操控在桌面端内置的本地隔离环境里执行，不影响用户自己的机器。
> 原则同 `marguerite-next-ia-2026-12-02.md`：**先真实后装饰**——所有面板数字读本地/网关真实状态，
> 断连显示「—」，不造假；本文所有 path:line 均为 2026-12-03 实测。

---

## §1 设定与用户价值

桌面端内置一个本地隔离执行环境（叙事名「本地虚拟机」）：agent 的鼠标键盘操作、脚本执行、
软件试用都发生在这个环境里，**你继续用你的电脑，它干它的活，互不打扰**；不需要账号、
不需要云端租机，**断网可用**，操作痕迹与数据**不出本机**——这与 README.zh-Hans.md:8
「不经云端中转，不带遥测」是同一条产品主线，不是新增承诺。

## §2 现状真实盘点（逐条带证据）

| # | 事实 | 证据 |
|---|---|---|
| 1 | 沙箱现有**两个后端标识**：`local-process`（明确注释「不是容器/虚拟机隔离」）与 `docker`（「本轮仅探测，不实现执行」） | `core/src/sandbox/mod.rs:32-35` |
| 2 | 本地进程后端**无内核级隔离**：能力报告 `isolated=false`，且以单测锁死「本地进程后端不得声称有隔离边界」 | `core/src/sandbox/provider.rs:15-17,100,285` |
| 3 | Docker 后端 `provision/exec/snapshot/restore/destroy` **一律返回错误**，绝不假装成功；`supported=false` 恒成立 | `core/src/sandbox/docker.rs:1-11,169,251` |
| 4 | **真实可复用件**：pyengine 已实现的 Windows 原生隔离（离线本地账户 + 防火墙/WFP + 文件 ACL），Rust 侧只做**零联网只读探测**，输出四态 `not_installed / cannot_install / broken / ready`（`runtime.rs:73` 映射到 webui 五态 `not_setup/setting_up/ready/failed/unavailable`）；WSL2 与 Docker 仅列为「需提权+重启、不随包分发」的可选替代 | `core/src/sandbox/runtime.rs:1-16,31-41,55-61,73-80` |
| 5 | 现有「快照」= **工作区文件快照**（tar + zstd + 逐文件 sha256 校验），**不是 VM 整机快照**——文档与 UI 必须如实区分，本文一律称「还原点（工作区级）」 | `core/src/sandbox/snapshot.rs:1-8` |
| 6 | 网关已注册 **27 个** `sandbox.*` RPC 方法名（2026-12-03 `grep '"sandbox\.' core/src/gateway/` 实数，含 `sandbox.setup.status/ensure`、`sandbox.snapshot.*`、`sandbox.terminal.*`、`sandbox.policy.*`）；分派点 `methods.rs:562-573`（同步）、`:1162-1215`（异步）、`:2871`（`sandbox.status`）、`:3787-3805`（policy/capability/setup 族）；`sandbox.setup.ensure` 因提权安装耗时走单列 900s 预算（`methods.rs:1452,3799-3802`） | `core/src/gateway/methods.rs` |
| 7 | 后端选择分支现状：`sandbox.provider.capabilities` 的 match 只有 `local / docker / auto` 三路，auto 恒落本地进程并如实报 `isolated:false` | `core/src/gateway/sandbox.rs:195-217` |
| 8 | 电脑操控链路：`desktop.windows/a11y/action/attach/list_apps/launch/snapshots/stop` 契约与错误码 2401–2407/2505；`computer_use.action` 在 `methods.rs:1276` 分派；审批门为 REST `GET /api/approvals` + `POST /api/approvals/resolve`（WS 只做推送） | `core/src/gateway/desktop.rs:8-15,26-35`、`methods.rs:1218-1220,1276`、`gateway/approvals.rs:1-6` |
| 9 | **全仓 0 处虚拟化代码**：`hyperv|qemu|virtualbox` 在 `core/src` `pyengine/src` `webui/src` `gui/src-tauri/src` grep 均无命中——当前不存在任何 hypervisor 层实现 | 本次实测 grep（0 命中） |
| 10 | 话术面核查：`website/` 无「云电脑/7×24」营销话术（grep 0 命中，无需改）；`core/src/automation/long_running.rs:3` 的「7×24 持续运行」指**长时任务调度器心跳**，非云电脑宣称；`docs/archive/nexustar-api-capability-review.md:31` 同义；`docs/research/2026-11-07-competitor-landscape/03b-qoder-evolution.md:540,542` 的「云电脑」是竞品 changelog 记述。**归档与竞品记述一律不改**（历史事实） | 上列各文件 |

## §3 A/B/C 三档方案与本轮取舍

| 档 | 内容 | 工作量 | 判定 |
|---|---|---|---|
| **A 全量真 VM** | 随包分发 hypervisor（Hyper-V/QEMU）+ guest 镜像 + 显示流 + 生命周期管理 | 数周级，涉安装包体积、提权重启、许可 | **本轮不可行**，另立专项 |
| **B 原型（选定）** | 复用 §2#4 的 WindowsNative 当「VM 边界」+ 现有四态探测机当状态机 + `sandbox.snapshot.*` 当还原点 | 中等（探测/开关/后端报告全真实，无新执行链） | **本轮落地其最小子集**：UI 接真实 `sandbox.*` 探测 |
| **C 纯界面** | 只有面板没有后端读数的空壳 | 小 | **否决**——空壳会被 `check_wiring_claims` / capability-claims 门禁盯上（无消费端的注册方法、假宣称直接判红） |

**B 档口径（UI 必须如实呈现）**：当前实现**不是真 hypervisor 虚拟机**，是 Windows 原生隔离环境
（独立本地账户 + 防火墙/WFP + 文件 ACL，同一内核）。UI 叙事名可以叫「本地虚拟机」，但状态区必须
读真实探测值，并在说明文案里给出这个边界；`isolated` 字段口径不变（见 §5#3）。四态到界面的映射
直接复用 `runtime.rs:73-80` 的现成映射（not_installed→「可开通」、cannot_install→「本机不支持」、
broken→「需修复」、ready→「运行就绪」），不另造一套状态词。

## §4 目标契约草案（vm.* 方法组，**草案未实现**）

命名空间 `vm.*` 为叙事层薄封装，**不新增执行能力**；实现全部映射到 §2 已核验的既有件。
错误码族拟用 2410–2419（避开 desktop.rs 已占用的 2401–2407/2505，`gateway/desktop.rs:26-35`；
实施前须对照网关错误码台账核碰撞）。

| 方法 | 参数 | 返回 | 映射到（既有实现） |
|---|---|---|---|
| `vm.status` | `{refresh?:bool}` | `{state, runtime, capabilities, updatedAt}` | `sandbox.setup.status` + `sandbox.provider.capabilities`（`gateway/sandbox.rs:195-234`） |
| `vm.start` | `{confirm:true}` | `{state, progress, uacRequired}` | `sandbox.setup.ensure`（pyengine 提权安装，900s 预算，`methods.rs:1452,3799-3802`） |
| `vm.pause` / `vm.resume` | `{}` | 本轮恒 `VM_UNSUPPORTED` | 无对应件（WindowsNative 无常驻 VM 进程）——**如实报错，不装死** |
| `vm.stop` | `{}` | `{state:"not_installed"\|"ready"}` | 会话级退出（注销隔离会话，不卸载环境）；无持久 VM 可「关机」 |
| `vm.snapshot.create` | `{label?}` | `{id, files, bytes, sha256}` | `sandbox.snapshot.create`（**工作区级还原点**，`snapshot.rs:1-8`） |
| `vm.snapshot.restore` | `{snapshotId}` | `{RestoreReport}` | `sandbox.snapshot.restore` |
| `vm.snapshot.list` | `{}` | `[{id,label,createdAt,bytes}]` | snapshot 清单台账（`snapshot.rs:39` manifest） |
| `vm.session.list` | `{}` | `[{requestId,kind,sessionKey,status}]` | 审批队列（`gateway/approvals.rs:1-6`） |
| `vm.session.approve` | `{requestId, decision}` | `{ok, receipt}` | `POST /api/approvals/resolve` 的 RPC 等价面 |
| `vm.settings.update` | `{policy?, runMode?}` | 更新后全量 | `sandbox.policy.update` / `sandbox.run_mode.preference.set`（`methods.rs:1162,3789-3795`） |

状态机（B 档真实可迁移态，节点即 `RuntimeState` 四态）：

```mermaid
stateDiagram-v2
    direction LR
    not_installed: not_installed（未开通，本机可装）
    cannot_install: cannot_install（平台能力缺失）
    broken: broken（marker 损坏或版本不符）
    ready: ready（隔离环境就绪）
    [*] --> not_installed: 启动只读探测
    [*] --> cannot_install: 本平台无安装链
    not_installed --> ready: vm.start 安装成功
    ready --> broken: marker 缺失或版本不符
    broken --> ready: 重装修复
    ready --> not_installed: 显式卸载
    ready --> ready: vm.snapshot.create / restore
```

注：`vm.pause/resume` 属 A 档语义（真 VM 挂起/恢复），本轮**不进状态机**；UI 按钮置灰并给原因，
而不是接一个假成功。

## §5 B 档实施计划

1. **新增 provider 实现**：`core/src/sandbox/windows_native.rs`，实现 `SandboxProvider` trait
   （`mod.rs:598-629`：kind/capabilities/provision/exec/snapshot/restore/destroy），
   `kind()="windows-native"`；snapshot/restore 直接委托 `sandbox::snapshot`，
   provision/exec 委托 pyengine `windows_default_setup` 链路（`gateway/sandbox.rs:236-249` 已写明归属）。
2. **后端选择分支**：`gateway/sandbox.rs:206-217` 的 match 增加 `windows-native` 臂，`auto` 的
   providers 数组追加其报告（ready 时优先选中，探测未 ready 则回落 local-process 并写明原因）。
3. **isolated 口径如实上报**：`isolated` 定义是「宿主机之外的隔离边界」（`mod.rs:383`），同一内核的
   账户级隔离**不满足**，故 `isolated=false` 保持不变（`finalize()` 纪律 `mod.rs:416-427`）；
   新增机器可读字段 `isolationLevel: "os-native" | "none"` 承载「原生隔离」语义，webui
   `SandboxSetupStatusPayload` 契约同步扩字段。UI 文案用「本地隔离环境（Windows 原生）」。
4. **需要更新的门禁与文档清单**（改一处漏一处即红）：`scripts/check-capability-claims.py`
   （禁止假宣称 VM）、`scripts/gate-facts.json` + `check-gate-facts.py`（RPC 计数台账）、
   `scripts/check-doc-cli-drift.py` + `docs/cli-reference.md`（若开 CLI 面）、
   `scripts/audit-wiring.py` / `wiring-baseline.json`（新方法必须有真实消费端）、
   webui i18n 六语言对齐、两份 README 事实对账（`check-readme-claims.py`）。

## §6 红线与纪律

- **回环监听不变**：网关/Web UI 仅 `127.0.0.1`（`docs/agents/03-invariants.md:5`），VM 叙事不得引出
  任何公网监听或云中转。
- **导航约束不违反**（`03-invariants.md:13`）：「数据源仅限既有 RPC、不得新增后端契约」约束的对象是
  `/control/control-center` 仪表；`VmConsole` 是**新增深链视图**，只需按该条前半段设
  `meta.group` 进侧栏分组，其数据源即既有 `sandbox.setup.status` / `sandbox.provider.capabilities`
  两个真实探测 RPC，不触碰 control-center 的既有契约清单。
- **不许假宣称**：capability-claims / wiring 守卫在位（§5#4），UI 未接真实探测前不得出现
  「虚拟机已运行」字样；`vm.pause/resume` 一类无实现方法必须回结构化错误，不得返回 `ok:true`
  （这正是 gotchas 07 册「判据坏了」的典型形态）。
- 历史文档（archive/research 竞品记述）不回改（§2#10）。

## §7 移动端卡片数据源

APP 的「本地虚拟机」卡片（Today 支柱位，见 `marguerite-next-ia-2026-12-02.md`）走**同一网关契约**：
`desktop.*`（电脑操控会话）+ `sandbox.setup.status`（环境四态）。配对现状如实：手机依赖
`adb reverse tcp:18790 tcp:18790` USB 转发，网关只有回环地址，**局域网配对尚不可用**
（`mobile/android/README.md:55`）——未连接时卡片显示「—」，不伪造在线态。

## §8 下一轮（A 档预研项，不在本轮范围）

Hyper-V 能力探测（`microsoft-windows-hyperv` optional feature 状态）、guest 镜像体积与分发策略、
显示协议选型；届时 `vm.*` 契约保持不变，仅把 pause/resume 从 `VM_UNSUPPORTED` 换成真实现。
