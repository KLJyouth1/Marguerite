# 2026-11-04 索引归属、编译阻断与处置审计

> 口径：当前工作区只读快照；归因按 diff 内容与既有任务记录，不把 Git 状态猜成作者身份。除用户明确允许的一次 `CARGO_TARGET_DIR=E:\cargo-target\index-audit cargo check -p marguerite-core --lib` 外，未运行构建或测试；未 `git add`、commit、stash、restore、checkout、clean，未修改源码或脚本。
>
> 完整性均指静态代码形状；**索引态没有独立编译证据**。本次 lib check 只覆盖当前工作树的生产库，不覆盖测试目标、行为、全仓或索引单独状态。

## 1. 结论先行

### 1.1 数量与占用

- 当前 `git status --porcelain=v1`：**`MM` 72 个、`M ` 520 个，合计 592 个**。
- 其中 `core/src`：**180 个**，包括 `MM` 41、`M ` 139。
- 当前索引（`XY` 第一位非空白）共 **765 个路径**，不是题述的 764；本报告全部按本次实测的 765 计算。组成：`A ` 156、`AM` 14、`AD` 1、`D ` 2、`M ` 520、`MM` 72。
- 暂存主体分布：`webui` 399、`core` 260、`docs` 34、`scripts` 26、`pyengine` 18、`gui` 12、`installer` 7、根文件 6，另有 `.github` / `deliverables` / `tui` 各 1。
- “谁在占”只能按工作线回答：底层是既有 G0 多主题原子包；其上有网络续跑、会话加载、禁网、回执、能力包撤线、core 基线、共享状态串行闸、token 账、升级/打包等后续 hunks。**不能据此指认某个人或某个会话。**

### 1.2 建议最先处理的 3 个文件

1. **`core/src/gateway/packs.rs`（`AD`）**：先裁决索引中 466 行新增后端是否撤出；它与五个暂存的前端 packs 文件属于同一撤线决策，直接提交会把已撤能力重新引入历史。
2. **`core/src/agent/tool_cycle.rs`（`MM`）**：冻结并确认第 10 个 `approval_gate` 参数的定义、三个调用点及 subagent/team 传递链同组；它已出现过 9/10 参数半截状态，不能再被无归属地退回或单提交。
3. **`core/src/gateway/chat.rs`（`MM`）**：继续冻结等待统一窗口，不单独提交；它同时承载网络续跑、prompt/token、记忆和共享状态测试，且正是 panic 收尾线的冲突点。

若只在点名的三个 MM 文件（`chat.rs` / `media.rs` / `tool_cycle.rs`）里选首个，**先处理 `tool_cycle.rs`**：当前虽已 lib check 通过，但 9/10 参数错位曾直接阻断 core，必须先固定其归属和原子边界。

### 1.3 建议总体处置

- **当前不直接提交、不批量退回暂存。** 先处理 `AD packs.rs`，再冻结 MM 文件，按任务 hunk 归并，并补齐未跟踪依赖（尤其 `network_recovery.rs`、`test_serialization.rs`、会话读取模块与续跑测试）。
- `git restore --staged` 不会删除工作树内容，但会抹掉 G0 与后续任务的索引边界；在没有逐文件暂存 patch 备份与 owner 确认前，恢复成本同样高。
- 对 MM 文件使用 path-limited commit 会纳入该路径**当前工作树整体**，并非只提交暂存半截；无路径 `git commit` 则会把全部 765 个暂存路径一起卷入。

## 2. 编译阻断实测与归因

### 2.1 `cargo check -p marguerite-core --lib`

命令：

```powershell
$env:CARGO_TARGET_DIR='E:\cargo-target\index-audit'
cargo check -p marguerite-core --lib
```

结果：**exit 0；编译错误总数 0；按文件分布为空；1 个 warning**。未出现 `LNK1104` 或 `os error 5`。

```text
warning: method `owns` is never used
  --> core\src\context\compaction.rs:168:8
warning: `marguerite-core` (lib) generated 1 warning
Finished `dev` profile [unoptimized + debuginfo] target(s) in 1m 15s
INDEX_AUDIT_CARGO_CHECK_EXIT=0
```

因此，题述 E0061 **不在本次当前工作树中**。这不能反推它从未出现；它只能说明在本次快照里，定义和调用点已经重新对齐。该结果也不覆盖 `core/tests/process_turn_resume.rs` 等测试目标。

### 2.2 `tool_cycle.rs` 的 9/10 参数两半

- 暂存半截：既有 G0 的工具可靠性、无人值守、工作区根和统一审批策略；此时 `dispatch_cached()` 为 9 个参数，三个调用点也为 9。
- 工作树半截：共享状态串行闸/审批门隔离，新增 `ToolCycle.approval_gate`、`with_approval_gate()`，在 `dispatch_cached()` 定义中加入第 10 个 `approval_gate` 参数，并在 `:722`、`:781`、`:823` 三处调用同步传入；另有 `preflight_scope()` 的 core 基线修复和多组测试串行锁。
- 传递链：`subagent.rs` 与 `team/real_executor.rs` 的工作树改动把独立门传到团队工具回路；不是缺失未保存文件。
- 结论：定义与调用点属于**同一个未完成任务的上下半截**，目前两半都在工作树且已对齐。曾出现的 E0061 与“只保存了调用方、定义仍是 9 参数”的混合状态一致；当前无法从 Git 证明该瞬时状态由谁造成。
- 最小修复方向：**保留定义的第 10 个参数并确保三个调用与传递链同步**，不要把调用方减回 9；后者会丢掉审批门注入并重新引入测试竞态。当前无需再改。

### 2.3 `process_turn_resume.rs` 的 token 路径

- 测试属**网络恢复与跨进程续跑**线，当前是 `?? core/tests/process_turn_resume.rs`，没有 Git 历史可证明它曾使用别的路径。
- 子进程夹具在两个 spawn helper 中设置 `MARGUERITE_DATA_DIR=<root>/data`；读取点为 `:224` 与 `:451` 的 `<root>/data/gateway-token`。
- 生产写入链为 `GatewayState::new()` → `auth::load_or_create_token(&Config::data_dir())` → `token_path(data_dir)`，即同一 `<root>/data/gateway-token`。
- HEAD 与当前 `Config::data_dir()` 都支持 `MARGUERITE_DATA_DIR`，HEAD 的 `GatewayState::new()` 也已走该路径。**没有“改前 config/gateway-token → 改后 data/gateway-token”的代码证据。** 路径解析本身属于既有 Safe Mode / 配置隔离，不是本次续跑新改。
- 既有 `process-resume-final-2.log` 记录同一路径的跨进程用例通过；题述 NotFound 的当次 `gateway-first.log` 未提供，无法判断是 token 写入失败后内存降级、错误子进程/陈旧二进制，还是健康探测撞到了其他监听者。归因只能写：**夹具属网络续跑；具体 NotFound 原因不可归因，不能伪称路径改名。**

## 3. 三个重点 MM 文件

### 3.1 `core/src/agent/tool_cycle.rs`

见 §2.2。性质为生产逻辑 + 测试 + 少量格式；当前未见明显半截，且当前工作树生产 lib check 为 0 error；索引态仍未独立编译。最可能任务：暂存为 G0/core 基线，工作树为共享状态串行闸 + 编队 scope 基线。

### 3.2 `core/src/gateway/chat.rs`

- 暂存：**2277 增 / 303 删**。包含 `chat.retry`、attempt/turn_attempts、失败轮次去重、prompt contract、token/能量账、记忆楼层与前缀保护、独立调度迁移及测试；不是单任务。
- 工作树：**135 增 / 23 删**，全部在测试模块：tiered `TestGuard` 与清理、记忆配置隔离、两条人工 retry 改 400，以及新增同 attempt 5xx 自动恢复测试；不改生产逻辑。
- 完整性：已核对接口、调用点、RPC 登记与替代实现，未见新增 `todo!()` / `unimplemented!()` 或明显半截；但依赖大量其它暂存/未跟踪文件，不能单文件认定可交付。
- 归因：暂存为网络续跑 + prompt/token + 记忆 + 调度等叠加；工作树为共享状态串行闸/分层记忆 + 网络恢复后续修正。不是同一任务的简单上下两半。
- 建议：留着等待统一冻结窗，按 hunk 归组；不单独提交、不 stash。

### 3.3 `core/src/tools/media.rs`

- 暂存：**570 增 / 23 删**。`ACTIONS` 扩为 13 类并接入 `analyze/plan/cut/render/revise/rollback/state`；`parse_inputs`、`collect_edit_entries`、`execute_edit`、`finish_edit_op` 实现多素材校验、ffmpeg 清单与产物检查；`execute` 分派 `media_edit::EDIT_ACTIONS` 与 slideshow/concat，未知动作改结构化 `MEDIA_UNSUPPORTED_ACTION`；含 schema、路径归一和测试。
- 工作树：**1 增 / 0 删**，只在 `HttpMaterialFetcher::fetch` 的初始 SSRF 后、GET 前加入 `egress_guard::check()`，复用 `SANDBOX_NETWORK_BLOCKED`；没有本文件直接禁网回归测试。
- 完整性：暂存动作均有分派，`media_edit` 模块与声明存在，未见 `todo!()` / `unimplemented!()` 或签名漂移；但真实 ffmpeg E2E 仍为显式 `#[ignore]`，索引态未独立编译，工作树这行 guard 也未做本侧定向验证。
- 归因：暂存为既有 G0 的媒体剪辑/多素材执行链；工作树为**禁网闸门第一期**，不是媒体剪辑功能续作，也不是共享状态测试线。
- 建议：随禁网批次处理这 1 行工作树 hunk；暂存的媒体实现另作独立主题审阅，不能整文件单归“禁网”后一次提交。

## 4. 765 个暂存路径的 8 批划分

> 文件数均为本次全量计算，非抽样。是否能编译/测试是依赖判断，**不是实测**；尤其 B1 当前生产 lib check 通过不等于“仅 B1 的索引内容可独立通过”。

| 批次 | 文件数 | 范围 | 依赖与独立提交判断 |
|---|---:|---|---|
| **B1 core 引擎与清单** | **261** | `core/**` + `Cargo.lock` | 作为 core 原子批处理；仍须先裁决 MM 与 `AD packs.rs`，并补未跟踪 `network_recovery.rs`、`test_serialization.rs` 等。仅当前 staged B1 不宜直接提交。 |
| **B2 WebUI 主壳、对话与其余视图** | **360** | 除 features/locales 外的 `webui/**`，含 `ChatView.vue`、`App.vue`、package-lock | 依赖 B1 RPC 与 B4 文案；还需补未跟踪恢复卡、虚拟滚动和缓存文件。可作为前端主批，但不是现状独立交付。 |
| **B3 WebUI 专项功能** | **32** | formation、packs、media-edit、turn-changeset、turn-summary、cost-visibility | 依赖 B1/B2；packs 子集必须先随 `AD packs.rs` 做留/撤原子裁决，不能单独提交。 |
| **B4 六语种与 i18n** | **7** | 六个 locale + `i18n.test.ts` | 同时含网络续跑、禁网、回执及既有文案；应在 B2/B3 键生产者归并后处理，不能先行独立提交。 |
| **B5 Python 侧车** | **18** | `pyengine/**` | 相对独立，可单独跑 pyengine 门禁；与 Rust 文档/契约需对齐，未实测。 |
| **B6 桌面、安装器与 TUI** | **20** | `gui/**`、`installer/**`、`tui/Cargo.toml` | 依赖 B1/B2/B4 及最新 `webui/dist`；不能脱离前端和 core 单独宣称可打包。 |
| **B7 脚本与 CI** | **27** | `scripts/**` + `.github/workflows/ci.yml` | 文本可分批，但门禁是否通过依赖所有源码批先归并；未运行脚本自测。 |
| **B8 文档、根元数据与交付记录** | **40** | `docs/**`、根 README/CHANGELOG/AGENTS/THIRD_PARTY_NOTICES、`deliverables/**` | 可独立编辑提交，但事实与基线必须最后对齐；其中两份记录疑似误加，见 §5.3。 |
| **合计** | **765** | 全量、每路径只出现一次 | 8 批。 |

## 5. 高风险与疑似误加

### 5.1 共享与高占用文件

- `webui/src/views/ChatView.vue`：`MM`，暂存约 826 行变化、工作树约 143 行；网络续跑 + 会话定位/虚拟滚动 + 既有对话改造，严禁整文件覆盖。
- `webui/src/App.vue`：`MM`，暂存约 739 行、工作树约 13 行；既有壳/packs 与后续 FormationDock 挂载叠加。
- 六个 locale：全部 `MM`；每个暂存约 1785–1913 行、工作树各约 21 行，至少跨 G0、网络续跑、禁网、回执四线。
- `Cargo.lock`、`gui/package-lock.json`、`webui/package-lock.json`：是暂存 numstat 中仅有的 3 个 `Bin` 项；必须与各自 manifest 同批核对，不能当普通二进制资产，也不能手拼。
- 大文件：无超过 1 MiB 的暂存 blob。最大为六个 locale（约 444–564 KiB）；另 `chat.rs` 291,863 B、`ChatView.vue` 245,711 B、`Cargo.lock` 201,972 B。

### 5.2 密钥形态扫描

对暂存新增行做高置信模式扫描，只记录路径和脱敏上下文：

| 文件 | 命中 | 复核结论 |
|---|---|---|
| `core/src/gateway/content_moderation.rs` | PRIVATE KEY 文本 | 截断的测试夹具，非真实私钥。 |
| `core/src/review/mod.rs` | `sk-…`、AKIA 形态 | 脱敏/识别测试字符串，非真实凭据。 |
| `webui/src/views/SkillsView.vue` | `sk-…` | 本仓 `sk-` CSS 类名前缀，非密钥。 |

已知真实风险前缀 `sk-bfd59` / `sk-nous-` 在暂存新增行中 **0 命中**。这只是指定模式扫描，不替代完整 `check-secrets` 门禁。

### 5.3 疑似误加或必须裁决

- **明确未见** `.qa-tmp`、`.log` / `.exit`、截图、数据库、`.exe` / `.msi` / `.zip` 被暂存。
- **旧撤线残留，优先裁决**：`AD core/src/gateway/packs.rs`；以及 `A/AM` 的 `PackPanel.vue`、`intents.ts`、`registry.ts`、`schema.ts`、`store.ts` 五个前端 packs 文件。
- **疑似记录类误加，需 owner 确认而非擅自删除**：`A docs/audit/2026-11-03-untracked-manifest.md`（时点清单）与 `M deliverables/gstack/smoke-gateway-2026-08-17.md`（旧 smoke 记录）。它们不像产品源码，但仅凭路径不能断言一定误加。

## 6. MM 文件三种处置推演

> 全部 72 个 MM 文件，非抽样。“直接提交”指 path-limited 提交当前工作树该路径；三种操作均未执行。

| 文件 | 留着不动 | 退回未暂存（不执行） | 直接提交该路径（不执行） |
|---|---|---|---|
| `.github/workflows/ci.yml` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `AGENTS.md` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但丢掉既定文案批次边界；按任务重拆 hunk 成本中。 | 会把多主题文案/键集合一次带入，可能制造契约或事实漂移；回退与重新翻译对齐成本中。 |
| `README.md` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但丢掉既定文案批次边界；按任务重拆 hunk 成本中。 | 会把多主题文案/键集合一次带入，可能制造契约或事实漂移；回退与重新翻译对齐成本中。 |
| `README.zh-Hans.md` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但丢掉既定文案批次边界；按任务重拆 hunk 成本中。 | 会把多主题文案/键集合一次带入，可能制造契约或事实漂移；回退与重新翻译对齐成本中。 |
| `core/src/agent/mod.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/agent/runtime.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/agent/stream_loop.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/agent/subagent.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/agent/tool_cycle.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/chain/cli.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/chain/executor.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/doctor/mod.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/doctor/tests.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/domain/capabilities.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/events/envelope.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/gateway/approvals.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/gateway/chat.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/gateway/checkpoint_rpc.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/gateway/collab.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/gateway/methods.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/gateway/mod.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/gateway/onboarding.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/gateway/protocol.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/gateway/server.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/gateway/sessions.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/gateway/system.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/guard/approval_registry.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/guard/gateway.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/harness/subagent.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/lib.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/mcp/registry.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/memory/inject.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/memory/long_term.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/memory/recall_probe.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/memory/scoring.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/memory/short_term.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/memory/tiered.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/model/error_taxonomy.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/model/llm.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/persistence/session.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/plan/runner.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/sandbox/policy_store.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/tools/builtin/web.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/tools/media.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `core/src/usage/mod.rs` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但抹掉 G0 与后续工作线边界；按原 hunks 重建索引成本高。 | 会把当前整文件的多任务改动一次带入，可能与未提交依赖断裂；revert 与重拆成本高。 |
| `docs/agents/02-build-and-test.md` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但丢掉既定文案批次边界；按任务重拆 hunk 成本中。 | 会把多主题文案/键集合一次带入，可能制造契约或事实漂移；回退与重新翻译对齐成本中。 |
| `docs/architecture.md` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但丢掉既定文案批次边界；按任务重拆 hunk 成本中。 | 会把多主题文案/键集合一次带入，可能制造契约或事实漂移；回退与重新翻译对齐成本中。 |
| `installer/build.ps1` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但让门禁/打包的既定批次失去边界；重建与复核成本高。 | 会立即改变后续门禁/打包行为并可能波及其他任务；回退及重新验收成本高。 |
| `scripts/package_app.cmd` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但让门禁/打包的既定批次失去边界；重建与复核成本高。 | 会立即改变后续门禁/打包行为并可能波及其他任务；回退及重新验收成本高。 |
| `scripts/package_full.cmd` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但让门禁/打包的既定批次失去边界；重建与复核成本高。 | 会立即改变后续门禁/打包行为并可能波及其他任务；回退及重新验收成本高。 |
| `scripts/verify.sh` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但让门禁/打包的既定批次失去边界；重建与复核成本高。 | 会立即改变后续门禁/打包行为并可能波及其他任务；回退及重新验收成本高。 |
| `webui/src/App.vue` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但破坏 G0 与后续 UI 工作线的分界；重建索引 hunk 成本高。 | 会把共享 UI 的多任务 hunks 一次带入，可能切断路由、状态或测试契约；revert 与重拆成本高。 |
| `webui/src/components/CommandPalette.test.ts` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但破坏 G0 与后续 UI 工作线的分界；重建索引 hunk 成本高。 | 会把共享 UI 的多任务 hunks 一次带入，可能切断路由、状态或测试契约；revert 与重拆成本高。 |
| `webui/src/components/CommandPalette.vue` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但破坏 G0 与后续 UI 工作线的分界；重建索引 hunk 成本高。 | 会把共享 UI 的多任务 hunks 一次带入，可能切断路由、状态或测试契约；revert 与重拆成本高。 |
| `webui/src/components/chat/AssistantMessage.vue` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但破坏 G0 与后续 UI 工作线的分界；重建索引 hunk 成本高。 | 会把共享 UI 的多任务 hunks 一次带入，可能切断路由、状态或测试契约；revert 与重拆成本高。 |
| `webui/src/components/chat/ChatMessageList.vue` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但破坏 G0 与后续 UI 工作线的分界；重建索引 hunk 成本高。 | 会把共享 UI 的多任务 hunks 一次带入，可能切断路由、状态或测试契约；revert 与重拆成本高。 |
| `webui/src/components/chat/DeliveryReceiptCard.vue` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但破坏 G0 与后续 UI 工作线的分界；重建索引 hunk 成本高。 | 会把共享 UI 的多任务 hunks 一次带入，可能切断路由、状态或测试契约；revert 与重拆成本高。 |
| `webui/src/composables/chat/useChatHistory.ts` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但破坏 G0 与后续 UI 工作线的分界；重建索引 hunk 成本高。 | 会把共享 UI 的多任务 hunks 一次带入，可能切断路由、状态或测试契约；revert 与重拆成本高。 |
| `webui/src/composables/chat/useChatRpcEventHandlers.test.ts` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但破坏 G0 与后续 UI 工作线的分界；重建索引 hunk 成本高。 | 会把共享 UI 的多任务 hunks 一次带入，可能切断路由、状态或测试契约；revert 与重拆成本高。 |
| `webui/src/composables/chat/useChatRpcEventHandlers.ts` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但破坏 G0 与后续 UI 工作线的分界；重建索引 hunk 成本高。 | 会把共享 UI 的多任务 hunks 一次带入，可能切断路由、状态或测试契约；revert 与重拆成本高。 |
| `webui/src/composables/chat/useChatSend.ts` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但破坏 G0 与后续 UI 工作线的分界；重建索引 hunk 成本高。 | 会把共享 UI 的多任务 hunks 一次带入，可能切断路由、状态或测试契约；revert 与重拆成本高。 |
| `webui/src/composables/useSessions.ts` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但破坏 G0 与后续 UI 工作线的分界；重建索引 hunk 成本高。 | 会把共享 UI 的多任务 hunks 一次带入，可能切断路由、状态或测试契约；revert 与重拆成本高。 |
| `webui/src/locales/de.json` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但丢掉既定文案批次边界；按任务重拆 hunk 成本中。 | 会把多主题文案/键集合一次带入，可能制造契约或事实漂移；回退与重新翻译对齐成本中。 |
| `webui/src/locales/en.json` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但丢掉既定文案批次边界；按任务重拆 hunk 成本中。 | 会把多主题文案/键集合一次带入，可能制造契约或事实漂移；回退与重新翻译对齐成本中。 |
| `webui/src/locales/es.json` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但丢掉既定文案批次边界；按任务重拆 hunk 成本中。 | 会把多主题文案/键集合一次带入，可能制造契约或事实漂移；回退与重新翻译对齐成本中。 |
| `webui/src/locales/fr.json` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但丢掉既定文案批次边界；按任务重拆 hunk 成本中。 | 会把多主题文案/键集合一次带入，可能制造契约或事实漂移；回退与重新翻译对齐成本中。 |
| `webui/src/locales/ja.json` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但丢掉既定文案批次边界；按任务重拆 hunk 成本中。 | 会把多主题文案/键集合一次带入，可能制造契约或事实漂移；回退与重新翻译对齐成本中。 |
| `webui/src/locales/zh-Hans.json` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但丢掉既定文案批次边界；按任务重拆 hunk 成本中。 | 会把多主题文案/键集合一次带入，可能制造契约或事实漂移；回退与重新翻译对齐成本中。 |
| `webui/src/router/sharedRoutes.ts` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但破坏 G0 与后续 UI 工作线的分界；重建索引 hunk 成本高。 | 会把共享 UI 的多任务 hunks 一次带入，可能切断路由、状态或测试契约；revert 与重拆成本高。 |
| `webui/src/types/rpc.ts` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但破坏 G0 与后续 UI 工作线的分界；重建索引 hunk 成本高。 | 会把共享 UI 的多任务 hunks 一次带入，可能切断路由、状态或测试契约；revert 与重拆成本高。 |
| `webui/src/views/ChatView.vue` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但破坏 G0 与后续 UI 工作线的分界；重建索引 hunk 成本高。 | 会把共享 UI 的多任务 hunks 一次带入，可能切断路由、状态或测试契约；revert 与重拆成本高。 |
| `webui/src/views/PluginsView.vue` | 不破坏其他读写任务，只继续占用该文件；保持现状成本 0。 | 不删工作树内容，但破坏 G0 与后续 UI 工作线的分界；重建索引 hunk 成本高。 | 会把共享 UI 的多任务 hunks 一次带入，可能切断路由、状态或测试契约；revert 与重拆成本高。 |

## 7. `core/src` 全部 MM / M 文件逐文件归因

> 共 180 行，覆盖 180/180；`M ` 的工作树 0/0 表示没有第二份未暂存差异，不是漏读。所有“未见明显半截”均只表示本次静态检查未见新增无主函数、签名调用漂移、新增 `todo!()` / `unimplemented!()` 或注释掉的旧逻辑；索引态均未独立编译。

### 7.1 agent / chain / cli / codeintel（22）

| 状态 | 路径 | 暂存 +/- | 工作树 +/- | 暂存改动涉及函数/结构 | 工作树改动涉及函数/结构 | 性质 | 完整性 | 最可能任务线 |
|---|---|---:|---:|---|---|---|---|---|
| `M ` | `core/src/agent/capability_cards.rs` | +1/-1 | 0/0 | `cards()`：Skill 能力卡工具列表加入 `reuse_search`。 | — | 逻辑 | 未见新增未调用函数或签名漂移；未见明显半截，索引态未独立编译。 | 既有 G0：代码复用检索入口暴露。 |
| `MM` | `core/src/agent/mod.rs` | +6/-2 | +1/-0 | 模块声明 `energy_budget`、`introspection`、`sparse_activation`、`turn_checkpoint`；`multi_strategy` re-export 增加 `tool_strategy_with_session`。 | 增加 `pub mod network_recovery`。 | 逻辑/接线 | 暂存声明均有对应索引内新增文件；工作树声明对应 `?? core/src/agent/network_recovery.rs`，必须同组，单拿该 hunk 会缺模块文件；索引态未独立编译。 | 暂存：既有 G0 模块接线；工作树：网络恢复与续跑。 |
| `M ` | `core/src/agent/multi_strategy.rs` | +26/-2 | 0/0 | `ToolLoopBackend::{with_session, ChatBackend::chat}`；`tool_strategy()` 保持旧入口并委托 `tool_strategy_with_session()`；`run_tool_loop_for_strategy()` 将 session 传入 `ToolCycle`。 | — | 逻辑/文案 | 新入口在 `orchestration` 有调用，旧入口保留；未见签名调用点漂移或明显半截，索引态未独立编译。 | 既有 G0：多策略工具回路的会话/审批事件归因。 |
| `MM` | `core/src/agent/runtime.rs` | +485/-70 | +4/-3 | `compose_guide()`、`session_tool_face()` 接稀疏工具/技能路由；`publish_budget_update()`；`build_model_messages()` 固定/动态/历史/当前输入 token 分类；`run_tool_loop()` 接自适应预算、能量止损、重复/审批重试熔断、自省探测与路由反馈；流式错误事件保留结构化分类；`run_tool_loop_stream[_with_limits]()` 传 `StreamingLoopParams` 与 checkpoint；新增能量测量及预算回归测试。 | `run_tool_loop_stream_with_limits()` 的 `StreamingLoopParams` 增加 `provider_base_url`；能力守卫源码顺序测试改匹配 `_round` 与 `start_round..=max_rounds`。 | 逻辑/测试 | 工作树字段与 `stream_loop.rs` 同步，暂存入口也有对应包装；未见明显半截，索引态未独立编译。 | 暂存：既有 G0 的稀疏激活、token/能量账、自适应预算与回合断点；工作树：网络恢复与续跑。 |
| `M ` | `core/src/agent/store.rs` | +42/-13 | 0/0 | `builtin_agents()` 多类内置代理加入 `reuse_search`；`create()` / `update()` 在空 workspace 时调用 `ensure_bot_workspace()`；新增 `custom_agent_gets_its_own_workspace_directory()` 测试。 | — | 逻辑/测试 | 新建/更新两条路径及测试均在；未见明显半截，索引态未独立编译。 | 既有 G0：复用工具授权 + bot 独立工作区。 |
| `MM` | `core/src/agent/stream_loop.rs` | +1072/-274 | +593/-13 | `AgentEvent::{BudgetExhausted,BudgetUpdate}` 扩展预算原因/快照；新增 `StreamingLoopParams` 与 `run_tool_loop_streaming_with_limits()`；`TurnCheckpointWriter::{claim,save,complete,after_write,note_effect}`、`checkpoint_outcome_to_result()`、`tool_result_to_checkpoint()`、`build_batch_state()`、`ledger_has_completed()`；`run_tool_loop_streaming_inner()` 接入断点认领/续跑、副作用 unknown 防重放、自适应与能量预算、重复/审批重试熔断、稀疏路由反馈及自省探测；补断点与预算测试。 | `partial_retry_messages()` 保存半截 assistant 并构造不重复前缀的续跑请求；`wait_for_provider_network()` 做有界退避、HEAD 恢复探测和状态事件；`StreamingLoopParams.provider_base_url`；`run_tool_loop_streaming_inner()` 增加 `model_attempt` 同 round 重试与断点保存；新增拒连恢复、流中断去重、并行会话独立预算、取消等待等测试。 | 逻辑/测试 | 当前 `StreamingLoopParams` 定义及所有构造点均同步 `provider_base_url`；网络实现依赖未跟踪 `network_recovery.rs`，须同组；未见明显半截，索引态未独立编译。 | 暂存：既有 G0 的 token/能量账、自适应预算、回合断点与副作用台账；工作树：网络恢复与续跑。 |
| `MM` | `core/src/agent/subagent.rs` | +252/-21 | +139/-35 | `scoped_to_root()` 派生 scoped 工具面；`set_unattended()`；`ensure_concurrency()` 改为团队执行并发上限；`set_meter_session()`；spawn/wait 路径记录排队、并发峰值及 `METER_SESSION`；`execute_subagent_task[_spec]()` 传 session/unattended 并保留错误链；新增 12 成员并发 3 的测量测试。 | `ProgressReporter::{trace_call_id,trace_attribution,tool_trace_fields,emit_tool_call,emit_tool_result}` 统一 run/member/call/step 归因；`SubAgentManager::with_approval_gate()` 并向 scoped manager 与 `execute_subagent_task_spec()` 传递审批门；模型调用套 `TRACE_ATTRIBUTION`，工具事件带关联字段和大小；新增 trace 字段/并发钳制测试。 | 逻辑/测试 | `with_approval_gate()` 在团队真实执行器有调用，trace scope 与事件构造均已接上；未见明显半截，索引态未独立编译。 | 暂存：既有 G0 的 token/能量账、并发预算和审批上下文；工作树：token 账 trace 对账 + 共享状态审批门注入。 |
| `M ` | `core/src/agent/task_checkpoint.rs` | +7/-0 | 0/0 | 仅模块级文档：说明计划路径已改用 `plan::checkpoint` 的步骤级续跑，本模块历史“整任务重发”语义不再代表计划路径；无函数体改动。 | — | 文案 | 仅注释，未见新旧实现声明之外的半截；索引态未独立编译。 | 既有 G0：计划步骤级 checkpoint 文案纠偏。 |
| `M ` | `core/src/agent/tool_catalog.rs` | +182/-19 | 0/0 | `TOOL_GROUPS` 加 `reuse_search`；`CapabilitySnapshot.all_skills` 与 `scan_skills()` 保留全量候选；`catalog_text()` 拆为 `catalog_head/legacy_skill_section/catalog_tail`；新增 `catalog_text_scoped()`、`routed_skill_section()` 读取冻结路由并保留核心技能；测试构造同步新字段。 | — | 逻辑/测试/格式 | `catalog_text_scoped()` 在 runtime 有调用，快照字段构造点已同步；未见明显半截，索引态未独立编译。 | 既有 G0：稀疏技能路由 + 复用检索可见性。 |
| `MM` | `core/src/agent/tool_cycle.rs` | +1040/-223 | +33/-1 | `ToolCall.timeout_explicit`；`ToolCycle::{with_unattended,with_workspace}` 及串行/并行/`call_tool` 路径；`OuterTimeout` 与 `dispatch_cached()` 的内层重试预算余量、统一超时；`ApprovalScope`、`suspend_with_risk()` 改走统一审批策略、多 pending、会话/回合/任务归属和裁决事件；`suspend_for_remote_command()`、`emit_policy_denial()`、`publish_approval_event()`、`approval_event_payload()`、`approval_command()`；补可靠性、审批、无人值守和跨工作区测试。 | `ToolCycle.approval_gate` 与 `with_approval_gate()`；三处 `dispatch_cached()` 调用/定义传审批门；执行审批前增加 `registry.preflight_scope()`；多组工具/审批测试加入 `test_serialization::lock()`。 | 逻辑/测试/格式 | 三个 `dispatch_cached` 调用点均同步新参数，审批门由 subagent/team 链接入，`preflight_scope` 有注册表实现；未见明显半截，索引态未独立编译。 | 暂存：既有 G0 中的 core 基线修复（审批策略与工具可靠性）；工作树：**共享状态串行闸/审批门隔离** + 编队 scope 的 core 基线修复。 |
| `M ` | `core/src/agent/tool_schema.rs` | +316/-35 | 0/0 | 首轮预算 19→20、`FIXED_FACE` 加 `reuse_search`；`SessionToolFace::{bootstrap_scoped,extend_scoped}` 以同一次混合路由选择工具/技能并只增不减；`update_available()` 仅回补核心面，`fit_budget()` 保留硬预算安全阀；新增 15 工具三轮 hash 稳定测试，余为格式整理。 | — | 逻辑/测试/格式 | 两个 scoped 入口均由 runtime 调用；未见签名调用点漂移或明显半截，索引态未独立编译。 | 既有 G0：稀疏激活、稳定工具面与复用检索首轮可见。 |
| `M ` | `core/src/agent/turn_budget.rs` | +937/-149 | 0/0 | 以 `BudgetTier`、`BudgetStopReason`、`BudgetDecision` 取代旧硬阈值模型；`TurnBudgetLimits::{for_tier,for_mode,for_request,with_env_overrides}`；`AdaptiveBudget::{new,record_step,record_tool_batch,record_tokens,record_progress,decide,stop_pathological,expand,snapshot}` 等；`context_window_tokens()`、`budget_code_of()`、`budget_message_of()`、`limits_from_env()`、`detect_repeated_call()`、`call_signature()`、`is_approval_blocked()`；补档位、扩容、停滞、重复和审批重试测试。 | — | 逻辑/测试/文案 | 旧 `check_turn_budget`/`BudgetKind` 当前仓内无残留引用；但新增 `for_mode()`、`record_progress()`、`steps_used()`、`tool_calls_used()`、`tokens_used()`、`limits()` 当前仓内未见调用，属于未接线读取/便利 API 面；主决策链已接入，索引态未独立编译。 | token 账 / A1-4 自适应回合预算与病态循环止损（既有 G0）。 |
| `M ` | `core/src/agent/worktree.rs` | +411/-2 | 0/0 | Git 白名单加 `status/show/merge-file`；新增 `MergeConflict`、`MergeReport`；`WorktreeManager::{merge_back,read_head_blob,save_conflict}`；`TempMergeFiles::write()`、`write_bytes_atomic()`；新增不同区域双方合并、冲突不覆盖主树及开销测量测试。 | — | 逻辑/测试 | `merge_back()` 在 `harness/subagent.rs` 有生产调用，非仅测试死代码；未见明显半截，索引态未独立编译。 | 既有 G0：并行子代理 worktree 三方合并回流与冲突保全。 |
| `MM` | `core/src/chain/cli.rs` | +8/-1 | +33/-11 | `run_direct_chain()` 从 `ChainExecutor::new` 改 `new_with_guard(..., config.guard.clone())`。 | `test_run_direct_chain_explain_succeeds()` 与 persona 测试改工作区内唯一相对路径并强化 s2 成功断言；`test_run_direct_chain_search()` 加共享测试串行锁。 | 逻辑/测试 | 新构造器在 executor 中定义；工作树只动测试夹具/断言，未见明显半截，索引态未独立编译。 | 暂存：core 基线的 guard 配置接线；工作树：共享状态串行闸 + 审批环境下的 chain 测试修复。 |
| `MM` | `core/src/chain/executor.rs` | +216/-45 | +66/-13 | `ChainExecutor::{new,new_with_guard,guard_config}` 注入并暴露 `GuardConfig`；执行分发支持多 pending、拒绝原因；`approval_decision(step, params)` 合并模式门与统一参数级策略；大量 mock 工具名适配只读/写规则；新增 guard 接线、策略 deny 和参数 alternation 真实链测试。 | `c1_registry_lock()` 改用全局 `test_serialization::lock()`；`c1_search_and_commit_succeed()` 恢复 `search_code` 并补审批宿主；c3/c7/c9/alternated 等测试加共享锁、真实批准夹具，allow 基线改 Bloom 并强化诊断输出。 | 逻辑/测试 | `approval_decision` 唯一调用点已同步参数；共享锁与审批夹具均落在测试内，未见明显半截，索引态未独立编译。 | 暂存：core 基线的 guard/approval 修复；工作树：共享状态串行闸 + chain 审批测试基线修复。 |
| `M ` | `core/src/cli/argv.rs` | +78/-5 | 0/0 | `SUBCOMMANDS` 加 `ledger`；`SUBCOMMAND_FLAGS_WITH_VALUE` 加 `--state/--session/--turn/--as/--reason`；新增 `test_ledger_subcommand_flags_pass_through()`，并有 rustfmt 换行。 | — | 逻辑/测试/格式 | `ledger` 在 program 路由和帮助中同步；未见明显半截，索引态未独立编译。 | 既有 G0：工具副作用账本运维 CLI（不是 token 账本身）。 |
| `M ` | `core/src/cli/dslash.rs` | +87/-6 | 0/0 | `PetAction` 增加 `Companion/Nudge/Auto`，`parse_pet()` 解析别名与显式开关；`GamesCmd::Play` 增加 `moves`，`parse_games()` 保留尾参；`publish_dslash_event()` 仅注释标点；补 pet/games 解析测试。 | — | 逻辑/测试/文案 | `schedule::execute_slash` 已消费新增 pet 变体和 `moves`；未见签名调用点漂移或明显半截，索引态未独立编译。 | 既有 G0：桌宠助理桥 + 游戏动作参数透传。 |
| `M ` | `core/src/cli/program.rs` | +315/-52 | 0/0 | `Program` 路由注册 `ledger`；`render_top_help()` 与子命令帮助加入账本说明；新增 `ledger_handler()`、`ledger_flag_value()`、`ledger_truncate()`、`ledger_timestamp()`、`ledger_list_cli()`、`ledger_resolve_cli()`（过滤、JSON、人工确认与 resolve）；路由数测试 20→21；其余大量为 rustfmt。 | — | 逻辑/测试/文案/格式 | argv、路由、帮助和 handler 四面同步；未见新增未调用的主 handler 或明显半截，索引态未独立编译。 | 既有 G0：工具副作用账本 list/resolve 运维 CLI。 |
| `M ` | `core/src/cli/repl.rs` | +53/-23 | 0/0 | `handle_slash()` 的 `/usage` 新增统一台账入口，`/games` 删除本地重复执行改走 `schedule::execute_slash`，`/pet` 新增同一执行面；`print_help()` 同步；新增 `test_slash_pet_family_executes_without_panic()`。 | — | 逻辑/测试/文案 | 统一执行面及 pet/games 负载消费均存在；未见明显半截，索引态未独立编译。 | 既有 G0：REPL 斜杠命令统一执行；含 usage/token 台账入口、pet 与 games 接线。 |
| `M ` | `core/src/codeintel/gateway.rs` | +57/-0 | 0/0 | 新增 RPC 包装 `reuse_rebuild()`、`reuse_search()`（空 query 拒绝、kind/limit 解析、审计返回）、`reuse_stats()`、`reuse_decisions()`。 | — | 逻辑 | 四个 `code.reuse.*` 方法在 gateway 分发中有注册；未见新增未调用函数或明显半截，索引态未独立编译。 | 既有 G0：代码复用清单 RPC 与前置检查审计。 |
| `M ` | `core/src/codeintel/index.rs` | +99/-5 | 0/0 | 新增 `index_db_key()`：去 Windows verbatim 前缀、非法字符白名单清洗、可读前缀截断和 SHA-256 防碰撞；`ProjectIndex::open()` 使用新键并确保 reuse schema；新增 `with_db()` 锁内访问；新增非法字符与 canonicalized workspace 真实打开测试。 | — | 逻辑/测试/文案 | `with_db()` 被 CodeIntel reuse 门面调用，旧库名拼接已替换；未见明显半截，索引态未独立编译。 | 既有 G0：reuse 同库扩展 + Windows 索引路径基线修复。 |
| `M ` | `core/src/codeintel/mod.rs` | +117/-1 | 0/0 | 声明 `reuse` 模块并导入审计类型；新增 `REUSE_SEARCH_EVIDENCE_MAX_AGE_SECS`、`ReuseSnapshot`；`CodeIntel::{reuse_rebuild,reuse_search,reuse_stats,reuse_snapshot,reuse_record_decision,reuse_decisions}`，负责懒建清单、检索审计、15 分钟证据窗口和裁决记录。 | — | 逻辑/文案 | gateway、`skill_tools` 均调用这些门面；未见新增未调用主函数或明显半截，索引态未独立编译。 | 既有 G0：代码复用清单/`use_skill` 前置检查取证。 |

风险：网络续跑必须带未跟踪 `network_recovery.rs`；`tool_cycle.rs` 同时含共享状态与 scope 基线；`turn_budget.rs` 若干新增读取/便利 API 仓内未调用，不能把所有公开 API 都视为已接线。

### 7.2 context / desktop / doctor / domain / events / gateway / governance / guard / harness / kb / lib（92）

> C0 = 两侧 diff 未见新增 `todo!()` / `unimplemented!()`、明显半截或明显签名漂移；索引态未独立编译。特殊风险单独标明。

| 状态 | 路径 | 暂存 +/- | 工作树 +/- | 两边分别改了哪些函数 / 静态项 | 性质 | 完整性 | 最可能任务线或不可归因 |
|---|---|---:|---:|---|---|---|---|
| `M ` | `core/src/context/compact_state.rs` | 22/6 | 0/0 | 暂：`collect_for`、`collect_git` | 逻辑、文案、格式 | C0 | G0 / 上下文压缩：活动计划改为真实会话数据源 |
| `M ` | `core/src/context/middle_truncate.rs` | 5/2 | 0/0 | 暂：`truncate_for_context`、`keeps_head_and_tail_and_reports_omitted_count` | 格式 | C0 | G0 / 上下文工具格式化 |
| `M ` | `core/src/context/mod.rs` | 7/0 | 0/0 | 暂：模块声明 `compaction`、`compaction_policy`、`handoff`、`prefix_guard`；导出注释 | 接线、文案 | C0；新模块均为已暂存新增文件 | G0 / 压缩、交接与前缀守卫接线 |
| `M ` | `core/src/context/optimize.rs` | 23/11 | 0/0 | 暂：稳定前缀重排、空内容、cache note 等测试 | 格式、测试 | C0 | G0 / 上下文测试格式化 |
| `M ` | `core/src/context/pressure.rs` | 135/24 | 0/0 | 暂：`sanitize_ladder`、`context_status_from_readings`、新增 `context_status_from_readings_with_provider`、`context_status_payload`、`attach_tier` 及测试 | 逻辑、测试、格式 | C0 | G0 / provider 真实用量纳入窗口压力与 token 来源口径 |
| `M ` | `core/src/context/project_docs.rs` | 43/11 | 0/0 | 暂：`append_progress` 及项目文档测试 | 格式 | C0 | G0 / 项目文档格式化 |
| `M ` | `core/src/context/session.rs` | 622/57 | 0/0 | 暂：`SessionContext`、`ContextLedger::record_provider_usage`、`estimate_tokens_calibrated`、`context_window_of`、`note_provider_tokens`、`EffectiveCompaction`、`effective_compaction_with/for`、`turn_boundary`、`publish_handoff`、`context_status`、`context_compact` 及策略测试 | 逻辑、测试、格式 | C0；已见 `note_provider_tokens`、`turn_boundary`、`context_window_of` 生产调用 | G0 / 窗口比例压缩、先交接后压缩、provider 用量与前缀保护 |
| `M ` | `core/src/context/spool.rs` | 9/2 | 0/0 | 暂：spool 取回与非法指纹测试 | 格式、测试 | C0 | G0 / 上下文 spool 测试格式化 |
| `M ` | `core/src/desktop_automation/mod.rs` | 1/0 | 0/0 | 暂：声明 `pixel_evidence` 模块 | 接线 | C0；实际生产接线缺口见 `recorder.rs` | G0 / 像素证据轨 |
| `M ` | `core/src/desktop_automation/recorder.rs` | 203/6 | 0/0 | 暂：`Recorder::record_step`、新增 `record_step_with_pixel`；测试 `record_and_read` 与三条像素审计用例 | 逻辑、测试、文案 | **真实像素入口只在本文件测试和默认包装中出现；未见 UIA 生产调用，文档还写“请改调”。索引态未独立编译** | G0 / 像素证据；显式 `not_attempted` 已接线，真实采帧未完成生产接线 |
| `M ` | `core/src/desktop_automation/uia_driver.rs` | 3/1 | 0/0 | 暂：既有审计测试改为断言 `before_snapshot.code=not_attempted` | 测试 | C0；该测试也反证 UIA 仍走“未启动像素轨”分支 | G0 / 像素证据断言同步 |
| `M ` | `core/src/doctor/appliance.rs` | 4/5 | 0/0 | 暂：`check_data_dir_write`、`check_resources` | 格式 | C0 | G0 / doctor 格式化 |
| `M ` | `core/src/doctor/auth_probe.rs` | 3/2 | 0/0 | 暂：`probe_auth`、`probe_auth_async`（含文件末换行） | 格式 | C0 | G0 / doctor 格式化 |
| `M ` | `core/src/doctor/backend.rs` | 7/1 | 0/0 | 暂：`probe_docker` | 格式 | C0 | G0 / doctor 格式化 |
| `M ` | `core/src/doctor/connectivity.rs` | 3/1 | 0/0 | 暂：`check_model_api_async` | 格式 | C0 | G0 / doctor 格式化 |
| `M ` | `core/src/doctor/disk.rs` | 20/4 | 0/0 | 暂：`check_disk_free`、`non_empty_lines`、`unix_disk_free` 及乱码测试 | 格式、测试 | C0 | G0 / doctor 格式化 |
| `MM` | `core/src/doctor/mod.rs` | 207/15 | 13/9 | 暂：`run_doctor_with_config*`、`collect_items_async`、新增 `check_bot_scope`、`check_tool_ledger*`、`ledger_archive_line`、`human_bytes`、`ledger_owner_line`、`summarize`；工：`check_bot_scope`、新增 `check_bot_scope_from_report`（归属冲突降级） | 两侧逻辑；core 基线修复 | **当前仍留“聚合全部 11 项”与 `Vec::with_capacity(11)`，实际推入 12 项；索引态未独立编译** | 暂：G0 / orphan/tool ledger/bot 诊断；工：core 基线 / bot owner 冲突 |
| `M ` | `core/src/doctor/router_weights.rs` | 45/15 | 0/0 | 暂：`scan_manifest`、`inspect` 及权重清单测试 | 格式、测试 | C0 | G0 / doctor 格式化 |
| `MM` | `core/src/doctor/tests.rs` | 135/25 | 23/9 | 暂：报告项数改为 11、默认 probe 项数、tool ledger 损坏/归档测试及格式；工：两项报告测试改为 12，新增 `bot_scope_reports_owner_conflicts_as_degraded` | 测试 | **索引态实现已推入 12 项，索引测试却仍断言 11 项，静态口径互相冲突；工作树修正为 12。索引态未独立编译** | 暂：G0 诊断测试；工：core 基线修复 |
| `MM` | `core/src/domain/capabilities.rs` | 44/29 | 1/1 | 两侧均只改 `build_capabilities` 及暂存侧统计测试；工仅把语义记忆文案 P25 改 P60 | 文案、测试 | C0；当前文案与 `memory/scoring.rs` 的 P60 常量一致；索引态未独立编译 | 暂：G0 / 能力声明真实性；工：core 基线 / 记忆评分口径。**当前 diff 不含能力包撤线** |
| `MM` | `core/src/events/envelope.rs` | 54/9 | 66/0 | 暂：`EventType`、`as_str`、新增 `from_wire`，删除 `Plan/MemoryRef`、新增 `ReviewDone` 及测试；工：新增 `Envelope::usage_with_trace` 与无正文归因测试 | 逻辑、测试 | C0；`usage_with_trace` 在当前 `usage/mod.rs` 有生产调用；索引态未独立编译 | 暂：G0 / review 事件与事件契约；工：usage TraceAttribution 用量归因，非回执卡 |
| `M ` | `core/src/events/product.rs` | 5/2 | 0/0 | 暂：`envelope_type`、`emit` | 逻辑、格式 | C0 | G0 / `PLAN_CONFIRMED` 改发 `Status`，去除重复 plan 事件 |
| `M ` | `core/src/gateway/a2a.rs` | 9/2 | 0/0 | 暂：A2A envelope 与 kind 序列化测试 | 格式、测试 | C0 | G0 / gateway 测试格式化 |
| `MM` | `core/src/gateway/approvals.rs` | 96/31 | 1/0 | 暂：`count_pending_in_queue`、`merge_pending`、`pending_item`（归属/策略字段）、`origin_allowed` 与多 pending 测试；工：`dispatch_answers_status_for_rust_raised_approval` 加共享状态锁 | 暂：逻辑、格式、测试；工：测试 | C0；工作树锁依赖 `tests/test_serialization.rs` 与 `lib.rs` 工作树声明，索引态未独立编译 | 暂：G0 / 多 pending 审批；工：共享状态测试串行化 |
| `M ` | `core/src/gateway/artifacts.rs` | 6/7 | 0/0 | 暂：`artifacts_open_in_system`、`artifact_download` / `requested_session_key` | 格式 | C0 | G0 / gateway 格式化 |
| `M ` | `core/src/gateway/assistant.rs` | 41/10 | 0/0 | 暂：scope/prefs/fork/memory 删除等测试 | 格式、测试 | C0 | G0 / gateway 测试格式化 |
| `M ` | `core/src/gateway/auth.rs` | 4/1 | 0/0 | 暂：`token_from_request` | 格式 | C0 | G0 / gateway 格式化 |
| `M ` | `core/src/gateway/cache.rs` | 28/15 | 0/0 | 暂：`router_selflearning_status` 及 cache/selflearning 测试；更新 `dream.autoSchedule` 注释 | 格式、文案、测试 | C0 | G0 / 缓存与自学习状态格式化 |
| `M ` | `core/src/gateway/capability_scan.rs` | 67/22 | 0/0 | 暂：`HIGH_RULES`、`NETWORK_SIGNS`、`WRITE_SIGNS`、`DELETE_SIGNS`、`INSTALL_SIGNS` 与扫描测试 | 格式、测试 | C0 | G0 / 能力扫描格式化 |
| `MM` | `core/src/gateway/chat.rs` | 2277/303 | 135/23 | 暂：`send`、新增 `retry`、`abort`、`memory_stable_prefix_with_layers` 相关、`merged_turn_hint`、`record_turn_persisted*`、`run_turn/_inner`、`TurnUsageGuard`、`done_payload`、`send_response` 及大量测试；工：`phase_b_memory_guard`、`isolated_memory_config`、新增 `cleanup_memory_config`、tiered 测试、两条人工 retry 测试，新增 `test_server_error_auto_recovers_in_same_attempt` | 暂：多线逻辑+测试；工：共享状态/记忆测试与网络恢复测试 | **未见明显半截；暂存本身是多任务混合，工作树依赖 `TestGuard`、`network_recovery`、`stream_loop` 等配套。索引态未独立编译** | 暂：网络续跑、prompt contract、能量/token、记忆楼层、独立调度分开归；工：网络续跑 + 分层记忆/共享状态测试，不能整文件归一线 |
| `MM` | `core/src/gateway/checkpoint_rpc.rs` | 3/1 | 28/0 | 暂：`checkpoint_replay` 仅格式；工：新增 `turn_view`，扩展 `checkpoint_list` 合并运行中 TurnCheckpoint | 工：网络续跑逻辑 | C0；依赖已暂存 `agent/turn_checkpoint.rs`，当前签名相符；索引态未独立编译 | 工：网络恢复与续跑 / checkpoint 可见性 |
| `M ` | `core/src/gateway/clarify.rs` | 177/53 | 0/0 | 暂：`lock_registry`、`dispatch`、`clarify_open`、`publish_stage_and_summary`、`submit_locked`、`value_strings`、`field_json`、`emit_paused`、`forward_to_sidecar`；测试新增同名 `dispatch` 包装 | 格式、测试重构 | C0 | G0 / 澄清链真实 dispatch 测试与格式化 |
| `MM` | `core/src/gateway/collab.rs` | 3/4 | 1/0 | 暂：`remote_exec_is_blocked_before_ssh_spawn_without_approval` 的注释/允许错误码；工：同测试加共享状态锁 | 测试 | C0；工作树锁依赖未跟踪测试模块及 `lib.rs` 工作树声明 | 暂：G0 / 多 pending 审批语义；工：共享状态测试串行化 |
| `M ` | `core/src/gateway/config.rs` | 101/31 | 0/0 | 暂：`config_get`、`config_plan_set`、`config_patch_local`（新增 `apply_f64`、context compaction/handoff 镜像，移除 fixedModel 写读）及测试 | 逻辑、格式、测试 | C0 | G0 / 配置离线镜像与压缩/交接设置 |
| `M ` | `core/src/gateway/content_moderation.rs` | 28/32 | 0/0 | 暂：`ContentModeration::review_output` 适配非 Option 审批请求；`detect_credential_leak` 与测试格式 | 逻辑、格式、测试 | C0；须与 `ApprovalGate::request` 签名改动同组 | G0 / 多 pending 审批适配 |
| `M ` | `core/src/gateway/context_refs.rs` | 13/16 | 0/0 | 暂：`walk`、`recent_sessions`、`session_snippet`、`render_for_turn` | 格式 | C0 | G0 / context refs 格式化 |
| `M ` | `core/src/gateway/desktop.rs` | 59/18 | 0/0 | 暂：desktop 错误码、action receipt、窗口错误等测试 | 格式、测试 | C0 | G0 / desktop RPC 测试格式化 |
| `M ` | `core/src/gateway/devices.rs` | 11/12 | 0/0 | 暂：`devices_call` 去除单 pending 忙分支；危险级别测试格式 | 逻辑、格式、测试 | C0；须与审批门签名改动同组 | G0 / 多 pending 审批适配 |
| `M ` | `core/src/gateway/escalation_rpc.rs` | 2/8 | 0/0 | 暂：`escalation_ack` | 格式 | C0 | G0 / gateway 格式化 |
| `M ` | `core/src/gateway/events.rs` | 4/17 | 0/0 | 暂：pyengine 事件透传/拒绝测试 | 格式、测试 | C0 | G0 / 事件测试格式化 |
| `M ` | `core/src/gateway/goal.rs` | 148/49 | 0/0 | 暂：`GoalGateway::default/new`、`dispatch`、`require_id`、`require_current`、`view`、`objective`、`dispatch_registry` 及测试 | 格式、测试 | C0 | G0 / goal RPC 格式化 |
| `M ` | `core/src/gateway/harness_rpc.rs` | 3/1 | 0/0 | 暂：`harness_ledger_status` | 格式 | C0 | G0 / harness RPC 格式化 |
| `M ` | `core/src/gateway/line.rs` | 100/37 | 0/0 | 暂：`spec_from_params`、`gate_of`、`stage_goal`、`harvest`、`run_stage`、`line_run`、`safe_run_id`、`persist_run`、`line_retro`、`next_hint` 及测试 | 格式、测试 | C0 | G0 / conversation line 格式化 |
| `M ` | `core/src/gateway/llm_profile.rs` | 49/24 | 0/0 | 暂：`llm_profile_upsert/activate`、`activate_profile_by_id`、`reconcile_routing_candidates`、`configure_primary_provider` 及测试 | 格式、测试 | C0 | G0 / 模型档案格式化 |
| `M ` | `core/src/gateway/local_models.rs` | 32/41 | 0/0 | 暂：`detect_gpu`、`probe_gpu`、`spawn_finetune` 等格式；删除 `local_list`、`local_finetune_status`，测试直读两个 store | 逻辑（RPC 收缩）、格式、测试 | C0；`methods.rs` / `protocol.rs` 暂存侧同步删除分发与声明 | G0 / 本地模型 RPC 收缩，不是能力包撤线 |
| `M ` | `core/src/gateway/loopback_tests.rs` | 5/4 | 0/0 | 暂：`ConfirmLoopback` 适配非 Option 审批请求；thinking 测试格式 | 测试、少量逻辑 | C0 | G0 / 多 pending 审批测试适配 |
| `M ` | `core/src/gateway/market.rs` | 15/47 | 0/0 | 暂：删除旧 `market_install`、`market_install_batch`，`semver_gt` 改 `pub(crate)`；`market_harness` 文案及其余格式 | 逻辑、文案、格式 | C0；新实现由已暂存 `market_install.rs` 接管，旧函数当前无残留调用 | G0 / 市场真实安装链迁移 |
| `M ` | `core/src/gateway/market_remote.rs` | 44/108 | 0/0 | 暂：`fetch_text`、`index_entries`、`entry_is_contained`、`remote_search`；`install_url` 改路由到 `market_install::install_by_url`；删除 `manifest_dir`、`write_manifest` | 逻辑、文案、测试 | C0；任意 URL 直拉被索引登记来源校验替代 | G0 / 市场真实安装与来源约束 |
| `M ` | `core/src/gateway/mcp.rs` | 14/39 | 0/0 | 暂：删除 `mcp_list`；`mcp_servers_probe`、`aggregate_tool_list`、`mcp_tools_list` 及测试格式 | 逻辑（RPC 收缩）、格式 | C0；`methods.rs` / `protocol.rs` 暂存侧同步撤声明和分发 | G0 / MCP 重复离线入口撤除，不是能力包撤线 |
| `M ` | `core/src/gateway/mcp_router.rs` | 13/21 | 0/0 | 暂：`McpEndpoint::call_tool` 与 transport 测试 | 格式、测试 | C0 | G0 / MCP router 格式化 |
| `M ` | `core/src/gateway/memory.rs` | 29/2 | 0/0 | 暂：`experience_view`、新增 `bot_owner`、`memory_search` 改 `search_scoped`、`memory_save` 改 `record_meta_scoped` | 逻辑 | C0 | G0 / bot 记忆归属与召回隔离 |
| `MM` | `core/src/gateway/methods.rs` | 1324/248 | 0/12 | 暂：`RUST_OWNED_METHODS`、`PY_FIRST_METHODS`、`ASYNC_ONLY_METHODS`、`RUST_FIRST_METHODS`、`parse_cron_trigger`、`dispatch`、`plans_implement`、新增 `plans_resume_dispatch`、`plans_rollback_value`、配置 overlay/mirror、`channels_degraded*`、`cron_owner`、`dispatch_rust/sync` 与契约测试；工：`ASYNC_ONLY_METHODS` 和 `dispatch` 删除 `packs.execute` | 暂：大量逻辑+测试；工：能力包撤线 | **暂存为多任务巨型混合；工作树撤线须与 `AD packs.rs`、`mod.rs`、`protocol.rs` 同组。索引态未独立编译** | 暂：G0 多主题（网络续跑、计划续跑、市场、沙箱、会话时间轴等）；工：能力包撤线 |
| `MM` | `core/src/gateway/mod.rs` | 20/11 | 4/1 | 暂：登记/重排 `checkpoint_rpc`、`formation`、`market_install`、`packs`、`session_timeline` 等模块，删除 `tools`；工：删除 `packs`，新增 `session_read/session_search/session_load_bench` 声明 | 接线 | C0；工作树三个会话模块当前为未跟踪文件但均存在；索引态未独立编译 | 暂：G0 多主题；工：能力包撤线 + 会话加载，两条线分开 |
| `M ` | `core/src/gateway/mode.rs` | 10/3 | 0/0 | 暂：`models_routing_set` 与模式映射测试 | 格式、测试 | C0 | G0 / mode RPC 格式化 |
| `M ` | `core/src/gateway/mode_route.rs` | 5/6 | 0/0 | 暂：模式路由唯一性与 Bloom/Omni 测试 | 格式、测试 | C0 | G0 / mode route 测试格式化 |
| `M ` | `core/src/gateway/models.rs` | 49/55 | 0/0 | 暂：`models_list` 改读 active 生效档案；`models_profiles_set_capabilities`、`deepseek_*`、`precheck_local_model` 格式；删除 `deepseek_render_reports_tokens_estimate`、`deepseek_parse_rpc_rejects_bad_raw` 两测试 | 逻辑、格式、测试删除 | **未见实现半截，但两条 DeepSeek RPC 测试被删而 RPC 仍保留，覆盖缩减；索引态未独立编译** | G0 / provider 单一事实源；另含测试覆盖收缩 |
| `MM` | `core/src/gateway/onboarding.rs` | 179/62 | 9/0 | 暂：`llm_profile_status`、`onboarding_status`、router/ensemble configure 及新增 mirror/helper、provider configure/probe 与测试；工：`onboarding_provider_probe` 在构造 reqwest client 前加 `egress_guard::check` | 暂：逻辑+格式+测试；工：禁网逻辑 | C0；禁网提前返回带稳定错误码；索引态未独立编译 | 暂：G0 / 离线配置镜像；工：禁网闸门。**本状态交集内禁网线仅 this file；`custom_providers.rs` 为 AM 不入表** |
| `M ` | `core/src/gateway/open_path.rs` | 43/17 | 0/0 | 暂：`BLOCKED_EXTENSIONS`、`open_path_checked`、Unix `launch_checked` 及路径测试 | 格式、测试 | C0 | G0 / open path 格式化 |
| `M ` | `core/src/gateway/ops_dispatch.rs` | 45/9 | 0/0 | 暂：`dispatch_with_executor`、`dispatch_with_config`、`request_from_params` 及测试 | 格式、测试 | C0 | G0 / ops dispatch 格式化 |
| `M ` | `core/src/gateway/orchestrate.rs` | 56/26 | 0/0 | 暂：`route_meta`、`gate_form`、`run`、`dispatch_form`、`role_prompt_for`、`publish_agent_event` 及测试 | 格式、测试 | C0 | G0 / orchestrate 格式化 |
| `M ` | `core/src/gateway/pet.rs` | 25/4 | 0/0 | 暂：皮肤目录、类型、解析与 mood 测试 | 格式、测试 | C0 | G0 / pet 测试格式化 |
| `M ` | `core/src/gateway/plugins_runtime.rs` | 94/55 | 0/0 | 暂：新增 `PluginRuntime::register_installed`、`restore_registry_entry`；其余 open/reload/set_enabled/remove/coverage 与测试格式 | 逻辑、格式、测试 | C0；`register_installed` 在已暂存 `market_install.rs` 有调用 | G0 / 市场安装注册与失败回滚 |
| `MM` | `core/src/gateway/protocol.rs` | 83/16 | 0/3 | 暂：`SUPPORTED_METHODS` 大规模增删与 `SUPPORTED_EVENTS` 注释；工：从 `SUPPORTED_METHODS` 删除 `packs.execute` | 契约接线 | C0；工作树撤线与当前无 `packs.execute` 引用一致；索引态未独立编译 | 暂：G0 多主题 RPC 契约；工：能力包撤线 |
| `M ` | `core/src/gateway/queue_rpc.rs` | 17/9 | 0/0 | 暂：`queue_list`、`queue_enqueue`、队列操作辅助、`queue_move` | 格式 | C0 | G0 / queue RPC 格式化 |
| `M ` | `core/src/gateway/sandbox.rs` | 281/10 | 0/0 | 暂：`sandbox_status`、新增 `local_report`、`docker_report`、`sandbox_capability_status`、`sandbox_provider_capabilities`、`workspace_param`、`local_handle`、`sandbox_snapshot_create/restore`、`sandbox_setup_status` 及测试 | 逻辑、测试、文案 | C0；三类 provider/snapshot RPC 在 `methods.rs` 有分发 | G0 / local-process 与 Docker 能力诚实报告、快照 RPC |
| `M ` | `core/src/gateway/security_seam.rs` | 1/4 | 0/0 | 暂：`SecuritySeam` 危险请求适配非 Option 审批请求 | 逻辑 | C0；须与审批门签名改动同组 | G0 / 多 pending 审批适配 |
| `M ` | `core/src/gateway/security_seam_tests.rs` | 108/109 | 0/0 | 暂：`seam` 与五个 RBAC/审批测试去除多余缩进 | 格式、测试 | C0 | G0 / security seam 测试格式化 |
| `M ` | `core/src/gateway/selfevolve.rs` | 23/8 | 0/0 | 暂：`cycle`、`approve` 及 outcome/promote 测试 | 格式、测试 | C0 | G0 / selfevolve 格式化 |
| `MM` | `core/src/gateway/server.rs` | 276/68 | 1/0 | 暂：`build_router`、`run`（无人值守策略、独立调度、TurnCheckpoint 启动诊断、工具账本初始化）、`ws_handler`、`request_range`、`audit_ws_rejection`、`api_rate_limit_layer` 与大量测试；工：`test_approvals_rest_lists_and_resolves_pending` 加共享状态锁 | 暂：逻辑+格式+测试；工：测试 | C0；工作树锁依赖未跟踪测试模块及 `lib.rs` 工作树声明；索引态未独立编译 | 暂：G0 多主题（独立调度、续跑诊断、可靠性、审批）；工：共享状态测试串行化 |
| `MM` | `core/src/gateway/sessions.rs` | 253/58 | 99/28 | 暂：新增 `idle_seconds_since`、`sessions_list`、`paginate_history`、`chat_history`、`sessions_delete`、新增 `delete_keys`、patch/preview/messages helpers 与测试；工：`sessions_list` 接 `session_read` 和 lightweight，`chat_history` 接分页窄读，`sessions_search` 接索引与 messageId，补搜索测试断言 | 暂：逻辑+格式+测试；工：会话加载逻辑+测试 | C0；工作树依赖未跟踪 `session_read.rs/session_search.rs`，当前函数签名相符；索引态未独立编译 | 暂：G0 / 闲置口径、批量删除等；工：会话加载/搜索/虚拟滚动后端，勿与暂存闲置修复混归 |
| `M ` | `core/src/gateway/sessions_insights.rs` | 97/22 | 0/0 | 暂：`insights_with` 及洞察夹具测试 | 格式、测试 | C0 | G0 / sessions insights 格式化 |
| `M ` | `core/src/gateway/sessions_portability.rs` | 15/5 | 0/0 | 暂：`markdown_for`、`import` 及导入/项目根测试 | 格式、测试 | C0 | G0 / sessions portability 格式化 |
| `M ` | `core/src/gateway/sidecar_proxy.rs` | 35/36 | 0/0 | 暂：`api_proxy`、`forward`、`forward_inner` 与代理测试 | 格式、测试 | C0 | G0 / sidecar proxy 格式化 |
| `M ` | `core/src/gateway/skills.rs` | 26/17 | 0/0 | 暂：`skill_view_with_origin`、`merged_skills`、`skills_set_enabled`、`skills_create` 及测试 | 格式、测试 | C0 | G0 / skills RPC 格式化 |
| `MM` | `core/src/gateway/system.rs` | 130/21 | 8/4 | 暂：`health`、`system_status` 改 active 档案事实源，`host_exit_evidence` 与 doctor/单一事实源测试；工：doctor RPC 测试改 12 项并断言 `bot_scope` | 暂：逻辑+测试；工：core 基线测试 | **当前生产注释仍写“完整 10 项”，索引测试为 11 项而实现已 12 项；工作树只修测试。索引态未独立编译** | 暂：G0 / provider SSOT 与 doctor；工：core 基线修复 |
| `M ` | `core/src/gateway/task_receipt.rs` | 99/19 | 0/0 | 暂：`VERIFY_TOOLS` 与未验证/通过/失败/窗口/文件改动回执测试 | **仅格式、测试** | C0 | **回执后端既有暂存原子包，仅格式化；不含本次 WebUI 回执卡逻辑，勿与回执卡任务线混归** |
| `M ` | `core/src/gateway/team.rs` | 143/72 | 0/0 | 暂：`EXPERT_ROSTERS`、问题构造、`kickoff_questionnaire_for`、`team_run_with/background*`、`latest_orchestration_run_id` 及问卷测试 | 格式、测试 | C0 | G0 / team RPC 格式化 |
| `M ` | `core/src/gateway/trust_rpc.rs` | 4/1 | 0/0 | 暂：`trust_grant` | 格式 | C0 | G0 / trust RPC 格式化 |
| `M ` | `core/src/gateway/workspace.rs` | 47/24 | 0/0 | 暂：`resolve_workspace_file`、`workspace_status`、`tools_catalog_with` 与文件/patch 测试 | 格式、测试 | C0 | G0 / workspace RPC 格式化 |
| `M ` | `core/src/governance/mod.rs` | 41/1 | 0/0 | 暂：声明并 re-export degradation ladder、independent review、persona charter、quality metrics、reliability engine、scenario policy、settlement、task contract | 接线、文案 | C0；对应实现均为已暂存新增文件，默认关闭说明保留 | G0 / 主智能体可靠性引擎与治理模块接线 |
| `MM` | `core/src/guard/approval_registry.rs` | 29/14 | 1/0 | 暂：`ApprovalRegistry::pending_snapshots` 改遍历多 pending 并按 id 去重，适配测试；工：`registry_is_process_singleton` 加共享状态锁 | 暂：逻辑+测试；工：测试 | C0；工作树锁依赖未跟踪测试模块及 `lib.rs` 工作树声明 | 暂：G0 / 多 pending 审批；工：共享状态测试串行化 |
| `MM` | `core/src/guard/gateway.rs` | 350/138 | 13/3 | 暂：`PendingApproval`、`ApprovalRequest`、`ApprovalGate::{record,recorded,request,request_with_origin,request_with,pending,pending_all,live_pendings,live_pending,approve,deny,resolve,timeout,cancel_pending,outcome}` 与多 pending 测试；工：`parallel_pendings_time_out_independently` 新增嵌套 `backdate`，以回填时间替代 sleep | 暂：逻辑+测试；工：core 基线测试去抖 | C0；`request` 返回类型由 Option 改为 PendingApproval，必须与所有适配文件同组；索引态未独立编译 | 暂：G0 / 多 pending、逐条归属/超时/交互快照；工：core 基线 |
| `M ` | `core/src/guard/mod.rs` | 8/0 | 0/0 | 暂：声明 `approval_policy`；`GuardConfig` 新增 `unattended_allowlist` 及默认值 | 接线、配置逻辑 | C0；`server.rs` 暂存侧有运行时注入 | G0 / 无人值守只读白名单 |
| `M ` | `core/src/guard/tool_intent.rs` | 6/2 | 0/0 | 暂：`command_is_destructive` 改公开并补复用说明 | 接线、文案 | C0；供已暂存 `approval_policy.rs` 复用同一词表 | G0 / 审批策略与工具意图共用破坏命令判定 |
| `M ` | `core/src/harness/dsh_bridge.rs` | 1/1 | 0/0 | 暂：`publish_usage_accumulated` 仅补 `status-kind` 内联注释 | 文案、格式 | C0 | G0 / usage.accumulated 事件注释 |
| `M ` | `core/src/harness/ledger.rs` | 32/1 | 0/0 | 暂：`run_exists` 文案；新增 `HarnessLedger::items_for_run` | 逻辑 | C0；`plan/checkpoint.rs` 有生产调用 | G0 / 计划步骤检查点恢复 |
| `M ` | `core/src/harness/meta.rs` | 7/0 | 0/0 | 暂：`observe_recent` 在 behavior 楼层关闭时直接返回空 | 逻辑 | C0 | G0 / 记忆楼层开关覆盖行为信号读取 |
| `M ` | `core/src/harness/mod.rs` | 86/6 | 0/0 | 暂：`HarnessConfig`、`Harness::new`、`worktree_init_error/enabled`、`run_isolated`、新增 `run_isolated_with_hazard`、`infer_write_hazard`、Debug/测试配置 | 逻辑、测试 | **显式 hazard API 仅被本文件 wrapper 调用，未见团队层 `DagNode.write` 生产调用；索引态未独立编译** | G0 / worktree 隔离；文本兜底已接，显式团队 hazard 接线未见 |
| `MM` | `core/src/harness/subagent.rs` | 247/25 | 17/2 | 暂：`IsolatedSpec::with_write_hazard`、`WorktreeRun`、`IsolatedOutcome`、`enable_worktree/worktree_limit`、`run` 的建树/派生 manager/回流、`wait_for` 与测试；工：测试 `manager` 改离线必败端点，写类测试改读管理器规范化 `worktree_root` | 暂：逻辑+测试；工：core 基线测试 | C0；工作树修正与当前 worktree 管理器路径口径一致；索引态未独立编译 | 暂：G0 / 写成员 worktree 隔离与显式回流；工：core 基线 |
| `M ` | `core/src/kb/hybrid.rs` | 456/129 | 0/0 | 暂：`HybridResult`、新增 `MultiRecall`、`embedder`、`retrieve` 改委托、新增 `retrieve_multi`、`rrf_score`、新增 `contribution_of` 与 legacy 对照/多路测试 | 逻辑、测试 | **两路 `retrieve` 已走新融合；多查询 `retrieve_multi` 除单查询委托外仅见测试调用，多形态生产入口未接线。索引态未独立编译** | G0 / 任意路 RRF 融合；多查询能力仍有未接线部分 |
| `M ` | `core/src/kb/mod.rs` | 1/0 | 0/0 | 暂：声明 `fusion` 模块 | 接线 | C0；`hybrid.rs` 有生产使用 | G0 / 通用 RRF fusion 接线 |
| `MM` | `core/src/lib.rs` | 15/0 | 2/0 | 暂：声明 `bot`、`review`、`miniapp`、`platform`、`node`、`team` 与 `team_kernel_e2e`；工：声明 `harness_evo` 与 `tests::test_serialization` | 接线 | C0；工作树两个目标当前均为未跟踪文件但存在，不能把工作树声明与文件拆散；索引态未独立编译 | 暂：G0 多主题；工：Harness Evo + 共享状态测试串行化，两条分开 |

风险：doctor 索引态 12 项实现对 11 项断言；真实像素证据未生产接线；会话加载与共享状态测试依赖未跟踪文件；packs 索引与工作树方向相反；`ApprovalGate::request` 返回类型变化必须跨文件原子验收；`models.rs` 删除两条 DeepSeek RPC 测试属覆盖缩减。

### 7.3 mcp / memory / mode / model / observability / orchestration / persistence（32）

| 状态 | 路径 | 暂存 +/- | 工作树 +/- | 两边函数 / 结构改动 | 性质 | 完整性 | 任务归因 |
|:---:|---|---:|---:|---|---|---|---|
| `M ` | `core/src/mcp/client.rs` | 12 / 0 | 0 / 0 | S：新增 `McpClient::endpoint_identity`，HTTP 用完整 URL、stdio 用 command+args 判重。<br>W：无。 | 生产逻辑 | 新函数在 S 的 `registry.rs` 有两处真实调用；未见无人调用或明显半截；索引态未独立编译。 | 既有 G0／工具面单调性 #72、MCP 端点去重。 |
| `MM` | `core/src/mcp/registry.rs` | 965 / 28 | 35 / 17 | S：`McpToolExecutor` 接可靠性；新增 `OverwriteRecord`、`RemovalRecord`、`ToolVerdict`、`ToolTraceRecord`、`ToolAccessPolicy`、`ToolScopeView`；`ToolRegistry` 增加台账、灰度可靠性、scoped 视图及注册/移除/枚举/执行逻辑；新增大量守卫测试。<br>W：抽出 `preflight_scope`，`execute_local_tool` 复用；供 `tool_cycle` 在审批前调用。 | **生产+测试混合** | `replace_local` 全仓仅测试调用，**无生产调用点**。S 没有审批前预检入口，W 才增加并由 `tool_cycle` 调用，两侧不能当成同一完整预检能力。其余未见明显半截；索引态未独立编译。 | S：既有 G0／#72 工具面单调性、失败防线、编队硬隔离。<br>W：core 基线修复／编队越权预检前置。 |
| `M ` | `core/src/memory/behavior.rs` | 8 / 2 | 0 / 0 | S：仅两个测试断言换行，无函数/结构签名变化。<br>W：无。 | **测试-only（格式）** | 无生产逻辑改动；未见明显半截；索引态未独立编译。 | 既有 G0 格式批；不可归因到具体记忆逻辑。 |
| `M ` | `core/src/memory/compact.rs` | 5 / 0 | 0 / 0 | S：仅给既有 `hybrid_retrieve` 增补“无生产调用点”的文档。<br>W：无。 | 文案-only | 文档所述零生产调用与当前检索一致；它不是本次新增函数，未见明显半截；索引态未独立编译。 | 既有 G0／记忆能力边界说明。 |
| `M ` | `core/src/memory/cross_project.rs` | 9 / 2 | 0 / 0 | S：仅 benchmark 测试的 `println!` 格式化。<br>W：无。 | **测试-only（格式）** | 无生产逻辑改动；未见明显半截；索引态未独立编译。 | 既有 G0 格式批；不可归因到具体记忆逻辑。 |
| `M ` | `core/src/memory/experience.rs` | 272 / 17 | 0 / 0 | S：`Experience`、`ExpIndexRow` 增加 `agent_id`；DB 增列/索引；新增 `record_meta_scoped`、`search_scoped`，旧接口委托 Legacy；同签名幂等键变为 `(agent_id, signature)`；新增 bot 隔离/重开测试。<br>W：无。 | **生产+测试混合** | 两个新 scoped 方法均有 `gateway/memory.rs` 生产调用；当前两个 `Experience` 构造点均同步字段。未见明显半截；索引态未独立编译。 | 既有 G0／分层记忆 bot 归属与跨 bot 隔离。 |
| `M ` | `core/src/memory/flyhash.rs` | 35 / 16 | 0 / 0 | S：排序闭包、集合链与测试断言仅格式化，并补文件尾换行。<br>W：无。 | 格式-only（生产/测试） | 无函数签名或行为改动；未见明显半截；索引态未独立编译。 | 既有 G0 格式批；不可归因到 FlyHash 新逻辑。 |
| `M ` | `core/src/memory/gateway.rs` | 27 / 16 | 0 / 0 | S：`short_term_search`、`long_term_search` 改用 `search_scoped`；`tiered_status` 的 `cutoffRatio` 改为 `cutoffQuantile`；其余为测试格式。<br>W：无。 | **生产+测试混合（测试仅格式）** | **RPC JSON 字段改名**；仓内未检出 `cutoffRatio`/`cutoffQuantile` 消费方，外部兼容性不能由本仓静态检索证明。未见其他明显半截；索引态未独立编译。 | 既有 G0／bot 作用域检索 + 分层截断观测口径。 |
| `MM` | `core/src/memory/inject.rs` | 250 / 38 | 52 / 20 | S：新增 `PersistentSlot`、持久化路径/锁；`remember`、计数、限制、召回改走 `TieredStore`；新增 `recall_with_plan` 并接检索意图；新增持久化/计划测试。<br>W：测试态新增共享路径与 `set_persistent_path_for_test`；`test_guard` 改为统一串行锁的 RAII `TestGuard`，Drop 清理；少量格式。 | **生产+测试混合** | W 的新测试入口在 `gateway/chat.rs` 有调用。W 明确补 S 在 `spawn_blocking` 下读不到线程局部 Config 覆盖的测试隔离路径，并统一共享状态串行闸，**S/W 宜同组，不宜把 S 当作完整测试隔离方案**。未见其他明显半截；索引态未独立编译。 | S：既有 G0／分层记忆 SQLite 持久化、意图召回。<br>W：core 基线修复／共享状态串行闸与分层记忆测试隔离。 |
| `M ` | `core/src/memory/layers.rs` | 110 / 7 | 0 / 0 | S：新增 `LOCKED_FLOORS`、`lock_reason`；`ResolvedLayers::from_config` 强制 sensory 开启；开关 RPC 增加 `locked`/`lockReason` 并显式拒绝关闭；新增锁定测试。<br>W：无。 | **生产+测试混合** | `lock_reason` 有生产调用，新增字段有测试覆盖；未见无人调用新函数或明显半截；索引态未独立编译。 | 既有 G0／分层记忆楼层开关、sensory 必需上下文。 |
| `M ` | `core/src/memory/lexical.rs` | 21 / 9 | 0 / 0 | S：停用词表与函数/测试链式表达式仅格式化。<br>W：无。 | 格式-only（生产/测试） | 无分词或排序行为改动；未见明显半截；索引态未独立编译。 | 既有 G0 格式批；不可归因到词法新逻辑。 |
| `MM` | `core/src/memory/long_term.rs` | 191 / 18 | 2 / 2 | S：`MemoryItem` 增加 `cosine`；索引行和 DB 增加 `agent_id`；新增 `store_scoped`、`search_scoped`、`consolidate_in_scope`；截断接口切到分位；新增 bot 隔离/重开测试。<br>W：仅注释 P25→P60。 | **生产+测试混合；W 文案-only** | 当前全部 `MemoryItem` 构造点均有 `cosine`；新 scoped 方法有生产调用。W 是 `scoring.rs` P60 改动的口径同步，不宜单独解释为新算法。未见明显半截；索引态未独立编译。 | S：既有 G0／长期记忆 bot 隔离、词面优先排序与 P25。<br>W：core 基线修复／P60 文案同步。 |
| `M ` | `core/src/memory/mod.rs` | 4 / 0 | 0 / 0 | S：登记 `projection`、`retrieval_intent`、`temporal`、`tiered_store` 四个模块。<br>W：无。 | 生产模块接线 | 四个模块文件均存在于当前索引新增项；未见悬空声明或明显半截；索引态未独立编译。 | 既有 G0／分层记忆新模块接线。 |
| `MM` | `core/src/memory/recall_probe.rs` | 274 / 18 | 105 / 3 | S：测试模块新增 `RankedCandidate`、`CutMetric`、分位/比例对照、真实 README 分布探针，并同步新 `cutoff` 签名。<br>W：P25→P60 文案；新增 legacy 对照、命中标签与五条分诊测试。 | **测试-only（整个模块 `cfg(test)`）** | 不改生产逻辑；S 与新签名调用一致，W 与 P60 口径同组。未见明显半截；索引态未独立编译。 | S：既有 G0／分层召回常驻测量。<br>W：core 基线修复／P60 与指定查询分诊。 |
| `MM` | `core/src/memory/scoring.rs` | 68 / 66 | 9 / 9 | S：`fuse` 改为纯 coverage；`RELATIVE_KEEP_RATIO` 改 `RELATIVE_KEEP_QUANTILE`；`cutoff(f64)->f64` 改 `cutoff(&[f64])->Option<f64>`，`keeps` 同步改签名；测试改分位。<br>W：分位常量和注释 P25→P60，测试期望同步。 | **生产+测试混合** | S 的签名变化在 S 的 `long_term`、`tiered`、`recall_probe` 中同步。**W 的 P60 必须与 `tiered.rs` 测试期望同组，单独抽取会留下旧断言**；未见其他明显半截；索引态未独立编译。 | S：既有 G0／分层检索融合与 P25 截断。<br>W：core 基线修复／P60 生产逻辑与测试。 |
| `MM` | `core/src/memory/short_term.rs` | 301 / 49 | 1 / 0 | S：DB 增加 `agent_id`；新增 `store_session_scoped`、`search_scoped`、`search_match_scoped`；FTS SQL 在 top-K 前过滤归属；补充分词一致、FTS 注入、bot 隔离/重开测试及格式。<br>W：`search_match` 限为 `#[cfg(test)]`。 | **生产+测试混合** | scoped 方法有生产调用；W 的 `search_match` 当前唯一调用在 `recall_probe` 测试模块，未见可见性漂移或明显半截；索引态未独立编译。 | S：既有 G0／短期记忆 bot 隔离与 FTS 加固。<br>W：core 基线修复／测试专用接口收敛。 |
| `M ` | `core/src/memory/synapse.rs` | 13 / 4 | 0 / 0 | S：`let-else`、条件表达式和测试断言仅格式化，补尾换行。<br>W：无。 | 格式-only（生产/测试） | 无图计算行为改动；未见明显半截；索引态未独立编译。 | 既有 G0 格式批；不可归因到 Synapse 新逻辑。 |
| `MM` | `core/src/memory/tiered.rs` | 354 / 55 | 5 / 9 | S：`TieredEntry` 增加簇/取代/冲突字段，新增 `TieredWrite`、`remember_long_term`、`restore_long`；召回拆 `rank_candidates`，改全局分位截断；新增写入键/冲突识别和测试。<br>W：P25→P60 文档及测试期望。 | **生产+测试混合** | 当前 `TieredEntry` 构造点（含 `tiered_store`）均同步新字段；新写入/恢复方法有调用。W 测试须与 `scoring.rs` P60 同组。未见明显半截；索引态未独立编译。 | S：既有 G0／分层写入裁决、持久化恢复与 P25 召回。<br>W：core 基线修复／P60 测试与文案。 |
| `M ` | `core/src/memory/writeback.rs` | 23 / 5 | 0 / 0 | S：`explicit_cue` 和测试调用/断言仅格式化。<br>W：无。 | 格式-only（生产/测试） | 无写回闸门行为改动；未见明显半截；索引态未独立编译。 | 既有 G0 格式批；不可归因到写回新逻辑。 |
| `M ` | `core/src/mode/mod.rs` | 11 / 16 | 0 / 0 | S：模式的 `SandboxSpec` 构造补 `deny_write_paths`；两条审批测试适配 `request` 不再 `unwrap`。<br>W：无。 | **生产+测试混合** | 当前沙箱结构其他构造点由默认或显式字段覆盖；测试与当前审批签名一致。未见明显半截；索引态未独立编译。 | 既有 G0／沙箱字段与审批 API 同步；更细任务不可归因。 |
| `M ` | `core/src/model/ensemble.rs` | 2 / 0 | 0 / 0 | S：仅两个测试 `TokenUsage` 夹具补 `cache_reported: false`。<br>W：无。 | **测试-only** | 无生产逻辑；与 S 的 `TokenUsage` 新字段同步。未见明显半截；索引态未独立编译。 | 既有 G0／token 缓存上报字段的测试适配。 |
| `MM` | `core/src/model/error_taxonomy.rs` | 453 / 7 | 15 / 2 | S：`ProviderErrorClass` 增加 Quota/RefusedByPolicy；`ProviderError` 增加结构化上下文；新增 `MixedFailoverError`、body 错误码解析、context/downcast helper 与测试。<br>W：新增 `code_override` 和 `sandbox_network_blocked`，稳定码 `SANDBOX_NETWORK_BLOCKED`。 | **生产+测试混合** | S/W 所有 `ProviderError` 构造器均同步 `code_override`；W 构造器在 W 的 `llm.rs` 四处使用。未见无人调用或明显半截；索引态未独立编译。 | S：既有 G0／provider 错误分类、混合 failover 上下文。<br>W：禁网闸门与统一错误码。 |
| `MM` | `core/src/model/llm.rs` | 465 / 63 | 180 / 8 | S：`TokenUsage` 增加 `cache_reported`；provider HTTP/网络/超时/解码错误带 request_id 和模型上下文；自定义 transport/proxy/header；缓存字段解析与测试。<br>W：新增消息字节/`request_trace`；四种请求路径接 `record*_with_trace`；四处接 egress guard；工具结果不再重复拼 Input；新增禁网与字节测试。 | **生产+测试混合，且 W 多任务混合** | 当前 `TokenUsage` 构造点均有字段或 `Default`；私有 helper 签名调用同步。**Anthropic 的 `cache_reported` 仍以非零值判定，与“字段存在即使为 0 也算已上报”的通用口径不同**。W 同时含禁网、token 账、工具结果 payload，不可单归因。未见其他明显半截；索引态未独立编译。 | S：既有 G0／provider 错误上下文、自定义传输、token 缓存账。<br>W：禁网 + token 精确归因 + 工具结果修正。 |
| `M ` | `core/src/model/mod.rs` | 9 / 1 | 0 / 0 | S：登记 `capability_matrix`、`failure_policy`、`prompt_cache_audit`、`prompt_contract`；扩展错误分类 re-export。<br>W：无。 | 生产模块接线 | 新模块均存在于当前索引新增项，re-export 的符号已在 `error_taxonomy.rs` 定义；未见明显半截；索引态未独立编译。 | 既有 G0／模型能力与错误契约接线。 |
| `M ` | `core/src/model/prompt_layout.rs` | 1 / 1 | 0 / 0 | S：`fingerprint` 从私有改为 `pub(crate)`，实现不变。<br>W：无。 | 生产可见性调整 | 新可见性由 `prompt_contract.rs` 使用，不是无人调用新函数；未见明显半截；索引态未独立编译。 | 既有 G0／prompt 契约与缓存指纹复用。 |
| `M ` | `core/src/model/registry.rs` | 6 / 1 | 0 / 0 | S：`ModelProfile::to_llm_config` 按 Base URL 读取自定义 transport，超时由固定 60 改为配置值并 clamp。<br>W：无。 | 生产逻辑 | 无新增函数；调用的 transport 查询在当前源码存在。未见明显半截；索引态未独立编译。 | 既有 G0／自定义 provider 网络传输配置。 |
| `M ` | `core/src/model/router.rs` | 38 / 4 | 0 / 0 | S：`try_failover_chain` 保存原始 `ProviderError`，同类失败保留上下文，异类失败返回 `MixedFailoverError`。<br>W：无。 | 生产逻辑 | 新错误类型在 S 的 `error_taxonomy.rs` 定义并由 `model/mod.rs` 导出；未见悬空类型或明显半截；索引态未独立编译。 | 既有 G0／网络 failover 错误归因；不能单归为禁网。 |
| `M ` | `core/src/model/selector.rs` | 167 / 10 | 0 / 0 | S：新增 `effective_copilot_at` 并接入 `apply_effective_model_at`；删除 `ModelSelector::copilot_config`；新增 copilot 请求链和密钥隔离测试。<br>W：无。 | **生产+测试混合** | 新函数有生产调用；被删除方法当前全仓无调用，未见签名漂移或明显半截；索引态未独立编译。 | 既有 G0／copilot 档案到真实请求链、跨 provider 密钥隔离。 |
| `M ` | `core/src/observability/io_report.rs` | 32 / 6 | 0 / 0 | S：`file_entry` 替换为 `plans_entry`，支持 `plans/` 每会话目录与旧 `plans.json` 回退，并报告 layout/files/bytes。<br>W：无。 | 生产逻辑 | 新 helper 在 `report_at` 有调用，旧 helper 无遗留调用；未见明显半截；索引态未独立编译。 | 既有 G0／计划持久化布局观测。 |
| `M ` | `core/src/orchestration/mod.rs` | 863 / 28 | 0 / 0 | S：`Orchestrator` 增加宪章、team/reliability gate、结算；`dispatch` 拆 core 并接编队/可靠性；新增自省直答、进度生命周期、turn budget、session 归因；`team_specs` 接收 goal；新增多组测试。<br>W：无。 | **生产+测试混合，多任务混合** | 新内部 helper 均有调用，`team_run_context` 有生产 RPC 使用；未见无人调用新函数或明显半截。**不能整文件归为单一任务**；索引态未独立编译。 | 既有 G0／治理宪章、编队灰度、可靠性结算、自省直答、进度事件、turn 预算与 session/token 归因。 |
| `M ` | `core/src/persistence/config.rs` | 144 / 37 | 0 / 0 | S：删除 `DreamConfig::cadence_ms`、`ModelRoutingConfig::fixed_model`；`ContextConfig` 新增 `CompactionConfig`、`HandoffConfig` 及默认值；隔离配置目录时不读工作区 `.env`；其余多为格式。<br>W：无。 | **生产+测试混合（测试仅格式）** | 两个删字段在当前 core 无读取；新增配置有 `Default`/serde default。未见明显签名漂移或半截；索引态未独立编译。 | 既有 G0／上下文压缩与交接配置、死配置清理、copilot 测试环境隔离。 |
| `MM` | `core/src/persistence/session.rs` | 653 / 8 | 34 / 0 | S：新增 `TurnAttempt` 和表；消息增加 `client_message_id` 唯一幂等；新增回合/重试/幂等查询与写入；会话增加 `agent_id` 及绑定/列表/计数 helper；新增测试。<br>W：`bind_agent` 首次绑定前校验 session key 内 owner，并新增错位绑定回归。 | **生产+测试混合** | **S 的首次绑定不校验 `agent:<id>:` 键归属，W 才补拒绝与回归；索引单独不包含这项归属完整性。** `list_sessions_by_agent`、`count_sessions_by_agent`、`ensure_agent_session` 当前全仓仅测试调用；`turn_attempts` 也仅测试调用（注释注明测试/审计）。其余主要幂等方法有生产调用；索引态未独立编译。 | S：既有 G0／网络续跑的发送幂等与 turn attempts + bot 会话归属。<br>W：core 基线修复／bot 首次绑定冲突，不应归成网络续跑。 |

风险：`persistence/session.rs` 的归属校验只在工作树；`mcp/registry.rs` 的审批前预检只在工作树；P60 必须跨 scoring/tiered/long_term/recall_probe 同组；`memory/gateway.rs` 改 RPC 字段名；`llm.rs` 工作树混合禁网、token 账和工具结果修改。

### 7.4 assistant / automation / plan / plugins / pyengine / sandbox / schedule / security / session / skills / tools / tui / usage / workbench（34）

> “未见明显半截†”只指未见明显未完成函数、无人调用的新生产接口或签名漂移；所有索引态均未独立编译/测试。

| 状态 | 路径 | 暂存 +/- | 工作树 +/- | 暂存函数/结构改动 | 工作树函数/结构改动 | 性质 | 完整性 | 任务归因 |
|---|---|---:|---:|---|---|---|---|---|
| `M ` | `core/src/assistant/mod.rs` | +1/-0 | 0/0 | 增加 `pub mod companion`，接入陪伴/主动搭话模块。 | 无 | 结构接线 | `companion` 新文件存在，且被 schedule 等路径调用；未见明显半截† | 既有G0 / core 引擎·陪伴 |
| `M ` | `core/src/automation/ledger.rs` | +144/-1 | 0/0 | `RunStatus` 增 `NotImplemented`；`RunRecord` 增 `error_code/invalid/invalid_reason`；`record_finish` 委托新 `record_finish_with_error`；`load` 调 `mark_legacy_placeholders_invalid`；`save` 输出 INVALID/错误码；新增占位识别与两项测试。 | 无 | 逻辑、台账迁移、测试、文案 | 新字段有 serde 默认，旧记录兼容；被 `automation/mod.rs` 消费；未见明显半截† | 既有G0 / 自动化诚实台账 |
| `M ` | `core/src/automation/mod.rs` | +232/-25 | 0/0 | 增 `pub mod report`、私有 `JobRunOutcome`；`tick_at` 冒泡失败；`run` 先 load 历史，Report 调 `generate_report`，Audit 保留真审计，Distill/Custom 返回 NotImplemented；`record_finish_with_error` 与事件载荷写入错误；新增 5 组回归测试。 | 无 | 逻辑、事件、测试 | **Distill/Custom 是显式未实现降级**；其余链路有测试，未见隐藏占位成功；索引态未独立编译 | 既有G0 / 自动化与报告 |
| `M ` | `core/src/plan/mod.rs` | +2058/-181 | 0/0 | `RunStatus` 增 Partial/Failed 与 `is_terminal`；`PlanRevision/PlanRun` 增会话、迁移、状态版本、回滚/重规划字段；`PlanStore` 改按会话文件、防碰撞命名、异步分文件写、legacy 一次性迁移；新增 `fail_step/resume_run_with/auto_replan/rollback_run`、`plans_resume/plans_rollback/plans_list_for_session`、handoff/预算/终态辅助及大量测试。 | 无 | 逻辑、持久化、结构、测试、文档、格式 | 主要公共 API 在 gateway/runner/context 有调用；`legacy_path` 为注释明示的 dead_code 遗留；未见其他明显半截† | 既有G0 / 长程计划自愈 |
| `MM` | `core/src/plan/runner.rs` | +588/-116 | +2/-0 | 新增 `is_terminal_status/run_tokens/step_kind/same_kind_streak/checkpoint_step/try_auto_replan/publish_resume_event/record_step_failure`；`run_autonomous` 接统一审批策略、会话归属、预算重规划、检查点、失败隔离与真实终态；`run_plan_revision_steps` 接断点续跑；并行步骤写 `run_total` 口径检查点；补测试并格式化。 | `rejected_plan_never_starts_a_run` 与 `approved_plan_starts_the_run` 各加 `test_serialization::lock()`，无生产逻辑变化。 | 暂存：逻辑+测试+文档+格式；工作树：共享状态测试 | 新 helper 均有调用，锁函数存在；未见明显半截；两侧均未独立编译 | 暂存：既有G0；工作树：共享状态测试 |
| `M ` | `core/src/plugins/adaptation.rs` | +39/-4 | 0/0 | `ADAPTATIONS` 增 dsh-miniapp、dsh-code-review；`every_mapped_ui_route_exists` 与 `covers_all_bundled_dsh_manifests` 增加非空计数、缺文件未验证提示、坏 JSON/缺 name panic。 | 无 | 映射数据、测试、文案 | 新条目为静态映射；测试守卫加强，未见明显半截† | 既有G0 / 插件适配与门禁 |
| `M ` | `core/src/plugins/slot.rs` | +39/-5 | 0/0 | `PluginSlot::unregister(name)->bool` 改为 `unregister(name,reason)->Result<bool,String>`，空 reason 拒绝、成功移除记 info；更新原测试并新增拒绝测试。 | 无 | 公共签名、逻辑、测试、文档 | **有签名变化**；仓内 PluginSlot 的 unregister 调用仅见本文件测试，未发现旧签名残留；索引态未独立编译 | 既有G0 / 插件注销审计 |
| `M ` | `core/src/pyengine/event_bridge.rs` | +1/-1 | 0/0 | `run` 内 `Envelope::new` 调用仅插入 `/* status-kind: none */` 注释，参数顺序与逻辑不变。 | 无 | 注释/格式，无逻辑 | 与当前 `Envelope::new(type,payload,session)` 签名一致；未见明显半截† | 既有G0 / Python 事件桥 |
| `M ` | `core/src/pyengine/sidecar.rs` | +33/-17 | 0/0 | `check_health` 改用进程级 `health_probe_client()` 并逐请求 timeout；新 OnceLock client 保留 no_proxy、连接池 idle 60s、每 host 1 空闲连接；`wait_healthy` 路径不变。 | 无 | 逻辑、连接复用、文档 | 新函数被 `check_health` 直接调用，回退 client 存在；未见明显半截† | 既有G0 / 侧车健康检查 |
| `M ` | `core/src/sandbox/mod.rs` | +300/-4 | 0/0 | 声明 docker/path_guard/provider/snapshot；增后端常量、默认排除表、`SandboxCapabilities/Spec/Handle/ExecRequest/ExecResult/SnapshotOptions/SnapshotInfo/RestoreReport`、`SandboxProvider` trait、`SandboxScope`、默认 env 白名单；`validate_cwd` 仅格式化。 | 无 | 结构、trait、逻辑、文档、格式 | 新类型在 provider/docker/snapshot/gateway/security 有使用；未见明显半截† | 既有G0 / 可替换沙箱后端 |
| `M ` | `core/src/sandbox/policy.rs` | +573/-2 | 0/0 | `WorkspaceWrite` 增 `deny_write_paths`；新增 `RootAccess`、`tier_id/from_tier_id`、roots/deny/meet；新增 `SandboxTightening`、`EffectiveSandboxPolicy` 及 roots、网络、审批前缀、运行时匹配、路径包含函数与测试。 | 无 | 逻辑、结构、测试、文档 | **明显接线缺口**：文档所称 `security::exec_policy` 不存在；`EffectiveSandboxPolicy`、`tier_id/from_tier_id`、`meet` 未见生产调用，主要只自测；索引态未独立编译 | 既有G0 / 沙箱策略（未完成接线） |
| `MM` | `core/src/sandbox/policy_store.rs` | +186/-0 | +64/-0 | 增 `EXECUTION_SECTION`、`MANAGED_RUNTIMES`、`to_typed/from_typed` 与 PathBuf 转换，把 UI JSON 映射到策略类型；模块文档宣称执行链消费。 | 新增 `egress_guard` 子模块：`NetworkBlocked`、统一 CODE/MESSAGE、测试用 thread-local data dir、`check()` 每次读取 `blockAllNetwork` 并在请求前拒绝。 | 暂存：逻辑+文档；工作树：禁网逻辑+测试夹具 | **暂存有明显半截**：`effective_with_mode/install_from_store` 仅见于文档，`to_typed/from_typed` 无生产调用；工作树 guard 已被模型/Web/媒体等调用，但不能补上上述执行链；两侧未独立编译 | 暂存：既有G0/沙箱；工作树：禁网 |
| `M ` | `core/src/schedule/mod.rs` | +786/-11 | 0/0 | 声明 runner；增 `DueDelivery`、补跑常量、`Reminder.agent_id`、schedule_runs 表/索引与迁移；`register_for_agent/due_scoped/next_due_at/claim_due_at/claim_due/catch_up_missed/delivered_count`；`execute_slash` 接 Games/Usage/Pet，新增 games_text、usage/range/budget/heatmap、pet 文本与测试。 | 无 | 逻辑、DB 迁移、斜杠命令、测试、文档 | 调度函数由 runner/gateway 调用；usage 读真实台账；未见明显半截† | 既有G0 / 调度、bot routine、命令面 |
| `M ` | `core/src/security/exec.rs` | +137/-0 | 0/0 | `ExecRequest` 增 `env_allowlist` 与 builder；`exec_with` 复用 `exec_direct`；新增 `exec_with_scoped` 在 Off/provider 间分派；`exec_direct` 实施 env_clear+白名单；新增 Windows 开关对照测试。 | 无 | 逻辑、沙箱执行、测试、文档 | scoped 入口被 builtin/web 调用，provider 复用同一执行本体；未见明显半截† | 既有G0 / 沙箱执行 |
| `M ` | `core/src/security/mod.rs` | +2/-2 | 0/0 | re-export 增 `exec_with_scoped`，其余导出仅换行。 | 无 | 结构/格式 | 导出目标存在且有调用；未见明显半截† | 既有G0 / 安全执行面 |
| `M ` | `core/src/security/ssrf_guard.rs` | +5/-2 | 0/0 | `allows_public_https` 将域名改成公网 IP 字面量，避免单测依赖 DNS。 | 无 | 测试、离线隔离 | 仅测试数据变化；未见明显半截† | 既有G0 / 离线测试基线 |
| `M ` | `core/src/session/fork.rs` | +8/-0 | 0/0 | `fork_session` 与测试夹具的 `SessionContext` 初始化补 `provider_tokens=0/provider_tokens_at_ms=None`，避免继承父会话真实用量。 | 无 | 结构兼容、逻辑、测试 | 字段与当前 `SessionContext` 对齐；未见签名漂移或明显半截† | 既有G0 / 会话与 token 上下文 |
| `M ` | `core/src/session/mod.rs` | +1/-0 | 0/0 | 增加 `pub mod turn_anchor`。 | 无 | 结构接线 | turn_anchor 文件存在，agent/gateway/reliability 均有调用；未见明显半截† | 既有G0 / 回合归因 |
| `M ` | `core/src/skills/loader.rs` | +24/-17 | 0/0 | 测试新增 `temp_dir(tag)` 统一 UUID 临时目录，`temp_root` 及 17 处固定目录调用改为使用该 helper。 | 无 | 测试、共享目录隔离 | 生产逻辑未变；未见明显半截† | 既有G0 / 共享状态测试 |
| `M ` | `core/src/skills/mod.rs` | +1/-0 | 0/0 | 增加 `pub mod invocation_policy`。 | 无 | 结构接线 | invocation_policy 文件存在，被 skill_tools 等调用；未见明显半截† | 既有G0 / 技能复用门 |
| `M ` | `core/src/tools/builtin.rs` | +44/-3 | 0/0 | `register_builtin_tools_with_roots` 按 feature 注册 detectorscope/code2video；automation run 工具对 NotImplemented/Failed/Timeout 返回结构化错误并统一 JOB_FAILED；导入 `RunStatus` 与 scoped exec。 | 无 | 工具注册、错误语义、逻辑 | 与 automation 新状态对齐；feature 默认关闭是显式边界；未见明显半截† | 既有G0 / 工具执行与自动化 |
| `MM` | `core/src/tools/builtin/web.rs` | +45/-1 | +95/-0 | `shell_exec_tool` 增 Off/Local/Docker 后端分派，Local 建 scope，Docker 返回 SANDBOX_UNSUPPORTED；补 `SandboxProvider` trait 导入以解阻构建。 | `web_fetch_tool`、`http_request_tool` 在 SSRF 后、发请求前加 `egress_guard::check`；新增 `egress_tests` 与 `ProxyEnv`，真实计数服务器验证 418/200 和阻断后零请求。 | 暂存：沙箱逻辑+注释；工作树：禁网逻辑+测试 | guard 与错误码一致；**ProxyEnv 改进程级 HTTP_PROXY/NO_PROXY 且未见串行锁**，有并行污染风险；两侧未独立编译 | 暂存：既有G0/沙箱；工作树：禁网 |
| `M ` | `core/src/tools/computer_use.rs` | +2/-2 | 0/0 | patch grounding 测试去除不必要 `ch as u32`；桌面工具描述中的 PPT 示例输出路径由作者本机绝对路径改为 `./artifacts/weekly-plan.pptx`。 | 无 | 测试修复、文档/路径卫生 | 无生产逻辑变化；未见明显半截† | 既有G0 / core 基线与文档卫生 |
| `M ` | `core/src/tools/fs_path.rs` | +28/-0 | 0/0 | 新增 `is_within` 对外复用组件级包含判断；新增 `tool_path_arg` 白名单式提取单目标写路径，未知/多目标/只读工具返回 None。 | 无 | 路径安全逻辑 | 两函数分别被 bot workspace、mcp registry 等调用；未见无人调用或明显半截† | 既有G0 / 编队领地与路径安全 |
| `MM` | `core/src/tools/media.rs` | +570/-23 | +1/-0 | `ACTIONS` 从 6 类扩到 13 类；新增 `arg_num`、`parse_inputs`、`collect_edit_entries`、`execute_edit`、`finish_edit_op`；`execute` 分派 `media_edit` 与 slideshow/concat；`manifest_path_text` 归一路径；`map_runner_err` 改 `pub(crate)`；补 schema、测试与文档。 | `HttpMaterialFetcher::fetch` 在初始 SSRF 后、GET 前加 1 行 `egress_guard::check()`。 | 暂存：逻辑+schema+测试+文档；工作树：禁网逻辑 | 暂存未见未接线动作；工作树无本文件直接禁网回归测试；两侧未独立编译 | 暂存：既有G0/媒体剪辑；工作树：禁网 |
| `M ` | `core/src/tools/mod.rs` | +5/-0 | 0/0 | 声明 code2video、detectorscope、media_edit、reliability、timeout_policy 五个模块。 | 无 | 结构接线 | 文件均存在，并有注册或生产调用；未见明显半截† | 既有G0 / 工具能力接线 |
| `M ` | `core/src/tools/skill_tools.rs` | +370/-3 | 0/0 | 新增 reuse 参数解析；`use_skill` 对 UI 生成技能读取 CodeIntel 快照、评估复用、写审计并阻断/放行；注册新 `reuse_search` 工具；扩展 schema 和一项端到端门控测试。 | 无 | 逻辑、工具 schema、审计、测试 | reuse_search 与门控互相调用；**测试修改进程级 Config override，未见串行 guard/复位**；索引态未独立编译 | 既有G0 / UI 复用前置门 |
| `M ` | `core/src/tools/terminal.rs` | +7/-1 | 0/0 | `terminal_tool_round_trip_captures_real_command_output` 增加 `pty_test_lock` 串行 guard，读取轮次 80→200（20s），降低冷启动假红。 | 无 | 测试、共享状态与超时基线 | 锁与时长常量路径存在；未见明显半截† | 既有G0 / core 基线·共享状态测试 |
| `M ` | `core/src/tui/workbench/mod.rs` | +82/-8 | 0/0 | `RealEngine` 自进化受配置、env、 introspection 三重门控；`extract_experiences` 增 session、输入首尾截断、`energy_budget::record_background` 独立配额；新增 `self_evolution_enabled/clip_for_extraction` 与截断测试。 | 无 | 逻辑、token/成本护栏、测试、文档 | 新 helper 与 A 文件模块均有调用；未见明显半截† | 既有G0 / TUI 自进化与 token 账 |
| `M ` | `core/src/tui/workbench/state.rs` | +44/-34 | 0/0 | `WorkbenchState` 事件处理删除旧 Plan 系统消息臂与零构造 MemoryRef 臂；Approval 区分 pending/resolution；MemoryRecall 用 ids/topScore 填右栏；显式忽略 ReviewDone。 | 无 | 事件逻辑、状态结构、文档 | 事件枚举分支同步调整，未见明显半截† | 既有G0 / TUI 状态契约 |
| `M ` | `core/src/usage/attribution_tests.rs` | +1/-0 | 0/0 | TokenUsage 测试夹具补 `cache_reported:false`。 | 无 | 测试结构兼容 | 与 TokenUsage 新字段一致；未见明显半截† | 既有G0 / token 账 |
| `MM` | `core/src/usage/mod.rs` | +101/-2 | +50/-2 | 增 `METER_SESSION`，`current_session/record` 优先节点计量；新增 `SessionUsage/session_usage` SQL 聚合、cache 报告计数；`record_attributed` 同步 provider 上下文压力和 energy budget；测试夹具补 cache_reported。 | 新增 `TraceAttribution` 与 `TRACE_ATTRIBUTION`；`record` 改走 `record_with_trace`；`record_attributed` 包装 `record_attributed_with_trace`；实时事件改用 `Envelope::usage_with_trace`，SQLite 结构不变。 | 暂存：计量逻辑+测试；工作树：trace 归因结构+事件逻辑 | 新接口在 model/llm、agent/subagent、events/envelope 等有调用；未见明显签名漂移；两侧未独立编译 | 暂存：既有G0/token账；工作树：token账/trace |
| `M ` | `core/src/usage/query_service.rs` | +1/-0 | 0/0 | SQL 测试中的 TokenUsage 夹具补 `cache_reported:false`。 | 无 | 测试结构兼容 | 与 TokenUsage 新字段一致；未见明显半截† | 既有G0 / token 账 |
| `M ` | `core/src/workbench/pet.rs` | +65/-0 | 0/0 | `PetStore` 增 serde 默认的 `interacted_at_ms`；`interact` 写真实互动时间；新增 `interacted_at_ms()`；`load_store/status` 不伪造成互动；新增两条时间戳/旧台账测试。 | 无 | 逻辑、持久化兼容、测试、文档 | 新查询被 assistant/companion 使用；**iso_dir 测试改进程级 Config override 且无锁/复位**，有共享状态风险；索引态未独立编译 | 既有G0 / 陪伴与真实互动台账 |

风险：`sandbox/policy.rs` 与 `policy_store.rs` 宣称的执行链不存在或只自测；`automation/mod.rs` 的 Distill/Custom 是显式 NotImplemented；`web.rs::ProxyEnv`、`skill_tools.rs`、`workbench/pet.rs` 仍有进程级共享状态污染风险；`media.rs` 工作树只有禁网 1 行，无本侧直接回归。

## 8. 全部 MM / M 文件清单（按目录）

> 共 592 个，125 个目录组；与 §7 的 180 个 core 文件合并后仍是一整套清单，不是新增另一批文件。

### `.`（6）

```text
MM AGENTS.md
M  CHANGELOG.md
M  Cargo.lock
MM README.md
MM README.zh-Hans.md
M  THIRD_PARTY_NOTICES.md
```

### `.github/workflows`（1）

```text
MM ci.yml
```

### `core`（1）

```text
M  Cargo.toml
```

### `core/src`（1）

```text
MM lib.rs
```

### `core/src/agent`（13）

```text
M  capability_cards.rs
MM mod.rs
M  multi_strategy.rs
MM runtime.rs
M  store.rs
MM stream_loop.rs
MM subagent.rs
M  task_checkpoint.rs
M  tool_catalog.rs
MM tool_cycle.rs
M  tool_schema.rs
M  turn_budget.rs
M  worktree.rs
```

### `core/src/assistant`（1）

```text
M  mod.rs
```

### `core/src/automation`（2）

```text
M  ledger.rs
M  mod.rs
```

### `core/src/chain`（2）

```text
MM cli.rs
MM executor.rs
```

### `core/src/cli`（4）

```text
M  argv.rs
M  dslash.rs
M  program.rs
M  repl.rs
```

### `core/src/codeintel`（3）

```text
M  gateway.rs
M  index.rs
M  mod.rs
```

### `core/src/context`（8）

```text
M  compact_state.rs
M  middle_truncate.rs
M  mod.rs
M  optimize.rs
M  pressure.rs
M  project_docs.rs
M  session.rs
M  spool.rs
```

### `core/src/desktop_automation`（3）

```text
M  mod.rs
M  recorder.rs
M  uia_driver.rs
```

### `core/src/doctor`（8）

```text
M  appliance.rs
M  auth_probe.rs
M  backend.rs
M  connectivity.rs
M  disk.rs
MM mod.rs
M  router_weights.rs
MM tests.rs
```

### `core/src/domain`（1）

```text
MM capabilities.rs
```

### `core/src/events`（2）

```text
MM envelope.rs
M  product.rs
```

### `core/src/gateway`（57）

```text
M  a2a.rs
MM approvals.rs
M  artifacts.rs
M  assistant.rs
M  auth.rs
M  cache.rs
M  capability_scan.rs
MM chat.rs
MM checkpoint_rpc.rs
M  clarify.rs
MM collab.rs
M  config.rs
M  content_moderation.rs
M  context_refs.rs
M  desktop.rs
M  devices.rs
M  escalation_rpc.rs
M  events.rs
M  goal.rs
M  harness_rpc.rs
M  line.rs
M  llm_profile.rs
M  local_models.rs
M  loopback_tests.rs
M  market.rs
M  market_remote.rs
M  mcp.rs
M  mcp_router.rs
M  memory.rs
MM methods.rs
MM mod.rs
M  mode.rs
M  mode_route.rs
M  models.rs
MM onboarding.rs
M  open_path.rs
M  ops_dispatch.rs
M  orchestrate.rs
M  pet.rs
M  plugins_runtime.rs
MM protocol.rs
M  queue_rpc.rs
M  sandbox.rs
M  security_seam.rs
M  security_seam_tests.rs
M  selfevolve.rs
MM server.rs
MM sessions.rs
M  sessions_insights.rs
M  sessions_portability.rs
M  sidecar_proxy.rs
M  skills.rs
MM system.rs
M  task_receipt.rs
M  team.rs
M  trust_rpc.rs
M  workspace.rs
```

### `core/src/governance`（1）

```text
M  mod.rs
```

### `core/src/guard`（4）

```text
MM approval_registry.rs
MM gateway.rs
M  mod.rs
M  tool_intent.rs
```

### `core/src/harness`（5）

```text
M  dsh_bridge.rs
M  ledger.rs
M  meta.rs
M  mod.rs
MM subagent.rs
```

### `core/src/kb`（2）

```text
M  hybrid.rs
M  mod.rs
```

### `core/src/mcp`（2）

```text
M  client.rs
MM registry.rs
```

### `core/src/memory`（17）

```text
M  behavior.rs
M  compact.rs
M  cross_project.rs
M  experience.rs
M  flyhash.rs
M  gateway.rs
MM inject.rs
M  layers.rs
M  lexical.rs
MM long_term.rs
M  mod.rs
MM recall_probe.rs
MM scoring.rs
MM short_term.rs
M  synapse.rs
MM tiered.rs
M  writeback.rs
```

### `core/src/mode`（1）

```text
M  mod.rs
```

### `core/src/model`（8）

```text
M  ensemble.rs
MM error_taxonomy.rs
MM llm.rs
M  mod.rs
M  prompt_layout.rs
M  registry.rs
M  router.rs
M  selector.rs
```

### `core/src/observability`（1）

```text
M  io_report.rs
```

### `core/src/orchestration`（1）

```text
M  mod.rs
```

### `core/src/persistence`（2）

```text
M  config.rs
MM session.rs
```

### `core/src/plan`（2）

```text
M  mod.rs
MM runner.rs
```

### `core/src/plugins`（2）

```text
M  adaptation.rs
M  slot.rs
```

### `core/src/pyengine`（2）

```text
M  event_bridge.rs
M  sidecar.rs
```

### `core/src/sandbox`（3）

```text
M  mod.rs
M  policy.rs
MM policy_store.rs
```

### `core/src/schedule`（1）

```text
M  mod.rs
```

### `core/src/security`（3）

```text
M  exec.rs
M  mod.rs
M  ssrf_guard.rs
```

### `core/src/session`（2）

```text
M  fork.rs
M  mod.rs
```

### `core/src/skills`（2）

```text
M  loader.rs
M  mod.rs
```

### `core/src/tools`（7）

```text
M  builtin.rs
M  computer_use.rs
M  fs_path.rs
MM media.rs
M  mod.rs
M  skill_tools.rs
M  terminal.rs
```

### `core/src/tools/builtin`（1）

```text
MM web.rs
```

### `core/src/tui/workbench`（2）

```text
M  mod.rs
M  state.rs
```

### `core/src/usage`（3）

```text
M  attribution_tests.rs
MM mod.rs
M  query_service.rs
```

### `core/src/workbench`（1）

```text
M  pet.rs
```

### `deliverables/gstack`（1）

```text
M  smoke-gateway-2026-08-17.md
```

### `docs`（9）

```text
M  README.md
MM architecture.md
M  cli-reference.md
M  development.md
M  goal.md
M  heavy-runtime-guide.md
M  mcp.md
M  overview.md
M  后端开发规范_v1.1.md
```

### `docs/agents`（5）

```text
MM 02-build-and-test.md
M  03-invariants.md
M  04-gotchas.md
M  06-doc-cli-drift.md
M  07-third-party.md
```

### `docs/archive`（11）

```text
M  PRD_Marguerite_MVP.md
M  UNIFIED-WORKBENCH-v2.md
M  architecture.md
M  bloom-mode-engineering-standard-v2.0.md
M  cli-integration-plan.md
M  dsd-research-report.md
M  dsh-fusion-v2-2026-08-21.md
M  dsh-fusion-v3-2026-08-21.md
M  ops-dev-workbench-design-v1.md
M  qa_prompt_marguerite.md
M  qa_prompt_marguerite_v2.md
```

### `docs/decisions`（1）

```text
M  B1-task-execution-quality-design.md
```

### `docs/internal`（2）

```text
M  PHASE_D_PROGRESS.md
M  Security_Audit_L3_Sandbox_2026-08-11.md
```

### `docs/planning`（1）

```text
M  cli-tui-optimization-plan.md
```

### `docs/research`（1）

```text
M  ecosystem-025-to-027-delta.md
```

### `gui`（2）

```text
M  package-lock.json
M  package.json
```

### `gui/src-tauri`（3）

```text
M  Cargo.toml
M  build.rs
M  tauri.conf.json
```

### `gui/src-tauri/capabilities`（2）

```text
M  default.json
M  pet-overlay.json
```

### `gui/src-tauri/gen/schemas`（4）

```text
M  acl-manifests.json
M  capabilities.json
M  desktop-schema.json
M  windows-schema.json
```

### `gui/src-tauri/src`（1）

```text
M  lib.rs
```

### `installer`（1）

```text
MM build.ps1
```

### `installer/Marguerite.Downloader`（2）

```text
M  DownloaderWindow.xaml
M  Marguerite.Downloader.csproj
```

### `installer/Marguerite.Setup`（3）

```text
M  Localization.cs
M  MainWindow.xaml
M  Marguerite.Setup.csproj
```

### `installer/Marguerite.Setup/Services`（1）

```text
M  InstallerRunner.cs
```

### `pyengine`（1）

```text
M  THIRD_PARTY_NOTICES.md
```

### `pyengine/src/opensquilla/channels`（10）

```text
M  contract.py
M  dingtalk.py
M  discord.py
M  feishu.py
M  matrix.py
M  qq.py
M  registry.py
M  slack.py
M  telegram.py
M  wecom.py
```

### `pyengine/src/opensquilla/engine`（1）

```text
M  artifact_delivery.py
```

### `pyengine/src/opensquilla/engine/steps`（1）

```text
M  inject_platform_hint.py
```

### `pyengine/src/opensquilla/gateway`（1）

```text
M  boot.py
```

### `pyengine/tests/test_engine`（3）

```text
M  test_agent_llm_budget.py
M  test_agent_max_iterations.py
M  test_prompt_design_stage1.py
```

### `pyengine/tests/test_gateway`（1）

```text
M  test_asyncio_connection_noise_filter.py
```

### `scripts`（9）

```text
M  README.md
M  check-capability-claims.py
M  check-doc-cli-drift.py
M  check-readme-claims.py
M  check_gui_shell_config.py
M  gen-market-index.mjs
MM package_app.cmd
MM package_full.cmd
MM verify.sh
```

### `tui`（1）

```text
M  Cargo.toml
```

### `webui`（3）

```text
M  package-lock.json
M  package.json
M  playwright.config.ts
```

### `webui/e2e`（1）

```text
M  bootSeen.ts
```

### `webui/public`（1）

```text
M  splash.html
```

### `webui/scripts`（3）

```text
M  check-architecture.mjs
M  check-rpc-contract.mjs
M  i18n-cjk-baseline.json
```

### `webui/src`（5）

```text
M  App.sidebar-contract.test.ts
M  App.sidebar-icon-rail.test.ts
MM App.vue
M  main.ts
M  vite-env.d.ts
```

### `webui/src/app`（1）

```text
M  useNavigation.ts
```

### `webui/src/assets`（3）

```text
M  base.css
M  boot.css
M  foundation.css
```

### `webui/src/components`（32）

```text
M  AmbienceLayer.vue
M  AppContextMenu.vue
M  AppStatusBar.vue
M  BgmControl.vue
MM CommandPalette.test.ts
MM CommandPalette.vue
M  ConfirmModal.vue
M  ControlSwitch.vue
M  DataTable.vue
M  DesktopUpdateIndicator.vue
M  DiagnosticsBundleDialog.vue
M  FileQuickOpen.vue
M  GlassBackdrop.vue
M  HistoryLoadSentinel.vue
M  LoadingSpinner.vue
M  ModeBadge.vue
M  ModeHintBar.test.ts
M  ModeHintBar.vue
M  OnboardingOverlay.vue
M  PendingRestartBanner.vue
M  ProjectWorkspaceCreateDialog.vue
M  ProjectWorkspaceEditDialog.vue
M  ProjectWorkspacePickerDialog.vue
M  RouteHubShell.vue
M  SetupNeedList.vue
M  SidebarConversations.rowTime.test.ts
M  SidebarConversations.vue
M  SidebarResizer.vue
M  SupportDiagnosticsMenu.vue
M  ToastHost.vue
M  UpdateBanner.vue
M  UpdateDialog.vue
```

### `webui/src/components/boot`（2）

```text
M  BootOrchestra.vue
M  bootSequence.ts
```

### `webui/src/components/channels`（4）

```text
M  ChannelComposeSurface.vue
M  ChannelConfigEditor.vue
M  ChannelMembersPanel.vue
M  ChannelTypeGallery.vue
```

### `webui/src/components/chat`（72）

```text
M  ActivityDisclosure.vue
M  ActivityNarration.vue
M  ActivityToolDetails.vue
M  AgentPersonaBadge.vue
M  ApprovalCard.vue
M  ArtifactChip.vue
M  ArtifactInlineEditor.vue
M  AssistantActivityTimeline.vue
MM AssistantMessage.vue
M  AudioArtifactCard.vue
M  ChatArtifactList.vue
M  ChatComposer.imageGuard.test.ts
M  ChatComposer.popovers.test.ts
M  ChatComposer.voice.test.ts
M  ChatComposer.vue
M  ChatComposerAddMenu.vue
M  ChatComposerContextBar.vue
M  ChatComposerModelRouting.vue
M  ChatComposerPlanMode.vue
M  ChatComposerRunMode.vue
M  ChatContextMeter.test.ts
M  ChatContextMeter.vue
M  ChatEffortSlider.vue
M  ChatHeaderActions.vue
M  ChatMessageList.layout.test.ts
MM ChatMessageList.vue
M  ChatModelIndicator.vue
M  ChatSessionRecoveryStatus.vue
M  ChatStallNotice.vue
M  ClarifyCard.vue
M  CompactionEvent.vue
M  ComputerUseActivityCard.vue
M  ContentSheet.vue
M  ConversationMinimap.vue
MM DeliveryReceiptCard.vue
M  EmptyStateChips.vue
M  EscalationCard.vue
M  ExecutionTodoMarker.vue
M  ExpertSessionPicker.vue
M  FileChangeCard.vue
M  FileChangeDiffViewer.vue
M  FileChangesDrawer.vue
M  FileExplorerPanel.vue
M  FullMessageModal.vue
M  HandoffNoticeCard.vue
M  HeartbeatWaitIndicator.vue
M  LandingHero.vue
M  MemoryFloorsPopover.test.ts
M  MemoryFloorsPopover.vue
M  MetaPreflightCard.vue
M  MetaRibbon.vue
M  MetaSkillSetupCard.vue
M  ModeMatrix.vue
M  OrchestrationRunCard.vue
M  PlanRunRibbon.test.ts
M  PlanRunRibbon.vue
M  PromptCacheKeepaliveDialog.vue
M  RightSidebar.test.ts
M  RightSidebar.vue
M  RouterFxStrip.test.ts
M  RouterFxStrip.vue
M  RunModePanel.test.ts
M  RunModePanel.vue
M  SharePreviewModal.vue
M  SideChatPanel.test.ts
M  SourcesRow.vue
M  SubagentCard.vue
M  SystemMessage.vue
M  ToolInvocationCard.vue
M  TurnSuggestions.test.ts
M  UserMessage.vue
M  VideoArtifactCard.vue
```

### `webui/src/components/chat/line`（8）

```text
M  CriteriaSheet.vue
M  FiveWhyCard.vue
M  LineComposer.vue
M  LineDock.vue
M  LineRunCard.vue
M  PreflightCard.vue
M  RosterSheet.vue
M  ShapeRail.vue
```

### `webui/src/components/chat/parts`（3）

```text
M  ReasoningPart.vue
M  StatusHistoryPart.vue
M  TextPart.vue
```

### `webui/src/components/cron`（1）

```text
M  CronRunHistory.vue
```

### `webui/src/components/device-twin`（1）

```text
M  DeviceTwinStage.vue
```

### `webui/src/components/fleet`（1）

```text
M  RunNodeCard.vue
```

### `webui/src/components/island`（2）

```text
M  DeviceIslandNode.vue
M  IslandWorld3D.vue
```

### `webui/src/components/island/game`（1）

```text
M  IslandGame2D.vue
```

### `webui/src/components/marguerite`（1）

```text
M  MargueriteRidge.vue
```

### `webui/src/components/model`（1）

```text
M  GateReport.vue
```

### `webui/src/components/multimodal`（1）

```text
M  MaterialSourcePicker.vue
```

### `webui/src/components/overview`（1）

```text
M  AdvancedCliSteps.vue
```

### `webui/src/components/pet`（3）

```text
M  DesktopPet.vue
M  petRenderer.ts
M  skins.ts
```

### `webui/src/components/pet/pet3d`（1）

```text
M  Pet3DScene.ts
```

### `webui/src/components/run`（1）

```text
M  RunTrace.vue
```

### `webui/src/components/sandbox`（1）

```text
M  SandboxSetupDialog.vue
```

### `webui/src/components/sessions`（4）

```text
M  SessionInspectDrawer.vue
M  SessionsAttentionStrip.vue
M  SessionsLedger.vue
M  SessionsTaskInput.vue
```

### `webui/src/components/settings`（18）

```text
M  CrossProjectMemoryPanel.vue
M  GatewayStatusBlock.vue
M  GlassLab.vue
M  KnowledgeBasePanel.vue
M  MemoryLayersPanel.vue
M  MemoryLearningGroup.vue
M  ProfileCard.vue
M  SandboxSettingsPanel.vue
M  SettingsAdvancedPanel.vue
M  SettingsAppearancePanel.vue
M  SettingsDialog.vue
M  SettingsDoctorPanel.vue
M  SettingsExtensionsPanel.vue
M  SettingsKeyboardPanel.vue
M  SettingsMemoryPanel.vue
M  SetupConnectionPanel.vue
M  TaskQueuePanel.vue
M  settings-layering.contract.test.ts
```

### `webui/src/components/setup`（10）

```text
M  ChannelBrandMark.vue
M  SetupCapabilitiesPanel.vue
M  SetupModelCombobox.vue
M  SetupModelStrategyPanel.vue
M  SetupProviderCatalogDialog.vue
M  SetupProviderCredentialCard.vue
M  SetupProviderPanel.test.ts
M  SetupProviderPanel.vue
M  SetupProviderRecommendation.vue
M  SetupTierTable.vue
```

### `webui/src/components/shell`（4）

```text
M  CommandDeck.vue
M  ProvenanceDrawer.vue
M  TitleBarControls.vue
M  topbarStructure.test.ts
```

### `webui/src/components/skills`（3）

```text
M  BaotaCredentialsDialog.vue
M  SkillGroup.vue
M  SkillTile.vue
```

### `webui/src/components/task`（1）

```text
M  ModeImpactCard.test.ts
```

### `webui/src/components/team`（3）

```text
M  TeamBoardRunBar.vue
M  TeamMemberActivity.vue
M  TeamMemberCard.vue
```

### `webui/src/components/usage`（2）

```text
M  UsageSessionsTable.vue
M  UsageSummaryStats.vue
```

### `webui/src/components/workbench`（10）

```text
M  AppWorkbench.vue
M  ArtifactCollectionPanel.vue
M  ArtifactPreviewPanel.vue
M  BrowserCdpPanel.vue
M  EditorPanel.vue
M  GoalPanel.vue
M  RuntimePanel.vue
M  TerminalPanel.vue
M  WorkbenchAddMenu.vue
M  WorkbenchHost.vue
```

### `webui/src/composables`（3）

```text
M  usePanelResize.test.ts
M  usePanelResize.ts
MM useSessions.ts
```

### `webui/src/composables/chat`（10）

```text
M  useChatApprovals.ts
MM useChatHistory.ts
M  useChatPlans.ts
M  useChatRenderedMessages.ts
M  useChatRpcEventHandlers.issue344.test.ts
MM useChatRpcEventHandlers.test.ts
MM useChatRpcEventHandlers.ts
M  useChatRunModeController.ts
MM useChatSend.ts
M  useChatSidebarPanels.ts
```

### `webui/src/composables/setup`（2）

```text
M  settingsSections.ts
M  useSetupCatalog.ts
```

### `webui/src/composables/usage`（1）

```text
M  useUsageData.ts
```

### `webui/src/i18n`（1）

```text
M  i18n.test.ts
```

### `webui/src/lib`（1）

```text
M  rpc.ts
```

### `webui/src/locales`（6）

```text
MM de.json
MM en.json
MM es.json
MM fr.json
MM ja.json
MM zh-Hans.json
```

### `webui/src/platform`（1）

```text
M  desktopBridge.ts
```

### `webui/src/router`（5）

```text
M  desktopRoutes.ts
M  nav.test.ts
M  nav.ts
M  sharedRoutes.test.ts
MM sharedRoutes.ts
```

### `webui/src/stores`（3）

```text
M  rpc.ts
M  shortcuts.test.ts
M  shortcuts.ts
```

### `webui/src/styles`（7）

```text
M  apple-modern.css
M  attention-system.css
M  chat-reading-column.contract.test.ts
M  chat-shared.css
M  chat-view.css
M  control-visual-system.css
M  settings-forms.css
```

### `webui/src/themes/ember`（1）

```text
M  world.css
```

### `webui/src/themes/liquid-glass`（1）

```text
M  world.css
```

### `webui/src/themes/marguerite-night`（1）

```text
M  world.css
```

### `webui/src/themes/miami`（1）

```text
M  world.css
```

### `webui/src/themes/out-of-register`（1）

```text
M  skin.css
```

### `webui/src/themes/synthwave`（1）

```text
M  world.css
```

### `webui/src/themes/vapor`（1）

```text
M  world.css
```

### `webui/src/types`（4）

```text
M  chat.ts
M  plans.ts
MM rpc.ts
M  sandbox.ts
```

### `webui/src/utils`（5）

```text
M  icons.ts
M  messageTime.test.ts
M  messageTime.ts
M  overviewDiagnostics.test.ts
M  overviewDiagnostics.ts
```

### `webui/src/utils/chat`（5）

```text
M  errors.test.ts
M  errors.ts
M  historyMerge.test.ts
M  historyMerge.ts
M  plans.ts
```

### `webui/src/utils/engine`（1）

```text
M  ioHealth.ts
```

### `webui/src/views`（53）

```text
M  AgentsView.vue
M  AppControlView.vue
M  ArtifactsView.vue
M  BrainView.vue
M  BrowserCockpitView.vue
M  CapabilitiesHubView.vue
M  ChangelogView.vue
M  ChannelsView.vue
MM ChatView.vue
M  ComputerUseView.vue
M  ControlCenterView.vue
M  CronView.vue
M  EngineHealthView.vue
M  EvolveView.vue
M  ExpertCenterView.test.ts
M  ExpertCenterView.vue
M  FleetView.test.ts
M  FleetView.vue
M  GamesView.vue
M  GraphView.vue
M  HarnessView.vue
M  IslandGameView.vue
M  IslandView.vue
M  KnowledgePagesView.vue
M  LocalModelsView.vue
M  LogsView.test.ts
M  LogsView.vue
M  McpView.vue
M  NotFoundView.vue
M  OpsView.vue
M  OverviewView.vue
M  PetOverlayView.menu.test.ts
M  PetOverlayView.vue
M  PetView.vue
MM PluginsView.vue
M  PokerView.vue
M  RulesView.vue
M  SandboxView.vue
M  SessionsView.vue
M  SkillsChannelsHubView.vue
M  SkillsView.vue
M  SplashView.test.ts
M  SplashView.vue
M  SshCollabView.vue
M  TacticsView.vue
M  TaskOverlayView.vue
M  TaskWorkspaceView.vue
M  TeamBoardView.vue
M  TerminalView.vue
M  ToolsView.vue
M  UsageView.vue
M  WallpaperView.vue
M  WorkspaceEditorView.vue
```

### `webui/src/workbench`（2）

```text
M  layout.test.ts
M  layout.ts
```

## 9. 原始命令与证据摘要

### 9.1 状态与 stat

```text
status_counts:  M =520, MM=72, A =156, AM=14, AD=1, D =2,  M=17, ??=289（默认 porcelain 目录折叠口径）
MM + M  = 592
core/src MM + M  = 180（MM 41 + M  139）
staged_total = 765

git diff --cached --stat:
765 files changed, 147768 insertions(+), 11026 deletions(-)

git diff --stat:
103 files changed, 3759 insertions(+), 2889 deletions(-)
```

### 9.2 暂存二进制 numstat

```text
-  -  Cargo.lock
-  -  gui/package-lock.json
-  -  webui/package-lock.json
```

### 9.3 只读快照文件

完整原始快照保存在本次审计工作目录，不在仓库内新增第二份产品文档：

```text
E:\agent-work\index-ownership\status.txt
E:\agent-work\index-ownership\cached-stat.txt
E:\agent-work\index-ownership\worktree-stat.txt
E:\agent-work\index-ownership\cached-numstat.txt
E:\agent-work\index-ownership\worktree-numstat.txt
E:\agent-work\index-ownership\cargo-check-lib.log
E:\agent-work\index-ownership\summary.json
E:\agent-work\index-ownership\batches.json
E:\agent-work\index-ownership\staged-blob-sizes.json
E:\agent-work\index-ownership\secret-added-line-candidates.json
```

## 10. 边界与未决项

- 未验证索引单独状态、测试目标、WebUI/Python/桌面端；当前唯一新鲜编译证据是工作树 production lib check exit 0。
- `process_turn_resume.rs` 的 NotFound 需要当次 `gateway-first.log` 和实际 evidence root 才能继续定性；本报告不猜。
- `packs.rs` 留/撤、两份记录类文件是否误加、以及各 MM 的最终 hunk 归属，均需对应工作线 owner 在冻结窗确认。
