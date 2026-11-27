# OPEN-DECISIONS — Marguerite 悬而未决登记册

> 依据项目 SOP（memory 系统 · 通道二）维护。只追加 + 就地关闭（OPEN → RESOLVED，补 Resolution）。
> 每次 Phase 开始时自动复现未决项到工作上下文最前面，逐条判断能否关闭。

## 2026-11-06 用户拍板（就地关闭）

| Date | Decision | Constraints | Resolution | Status |
|------|----------|-------------|------------|--------|
| 2026-11-06 | 把「单机桌面 + 静态官网」扩展为带登录 / 支付 / 配额的多租户后端 | 原 `session-asset-architecture.md:13/:166` 静态官网红线；HarnessMM 硬条件：省 token 但不省必要部署 / 执行效果，产出质量还要提高 | 本地优先 + 云端控制面混合；tenant 三层 RLS 隔离；质量守恒写成不可交易的硬约束 I1/I2/I3 | RESOLVED（见 [质量守恒架构设计 §0](../design/2026-11-06-multitenant-quality-harness.md)） |

| Date | Source | Open Item | Related Constraints | Current Leaning | Blocked By | Resolves When | Status |
|------|--------|-----------|---------------------|-----------------|------------|---------------|--------|
| 2026-08-07 | Phase E 收尾 | A 桶：KB 三件套(graph/denoiser/integrity) + security L2/L3(malware/guardrail) 落地登记 | 治理双闭环 + 编排器离线 analyze | 已实装并补登记到能力注册表 | — | 代码勘察 + 测试判定完成 | RESOLVED |
| 2026-08-07 | Phase E 收尾 | B 桶：auto_fix / auto_review / verifier（自动修复/自动评审/验证器） | 依赖 LLM 后端闭环；经 2026-08-08 勘察 model.cloud/router=Real、model.dual=Partial、仅 model.local=Narrative，不再硬阻塞 | 已实装三引擎（依赖注入式 apply/verify，离线可测），注册为 Partial | — | 三引擎单测全过 + 接入能力注册表 | RESOLVED（2026-08-08） |
| 2026-08-07 | Phase E 收尾 | C 桶：browser_bridge（浏览器自动化原生桥） | 重型原生桥，需本机 Chromium | 代码已完整实装并接入 GUI | — | 2026-08-08 代码勘察确认 | RESOLVED |
| 2026-08-08 | Phase D 后续推进 | tool.terminal（终端操控）：Narrative → 实装 | 行模式命令执行器 + ANSI 安全剥离；PTY/ConPTY 交互式待补 | 已实装行模式 + Windows ConPTY 交互式（desktop/src/conpty.rs + terminal_panel PTY 模式 + vt100 渲染），注册表升 Real | — | 单测全过（含 ConPTY 实跑 echo 回显） | RESOLVED（2026-08-08，PTY 交互式实装） |
| 2026-08-08 | 终端增强 | tool.terminal 行模式补强：持久工作目录(cd/cd /d 切换并跨命令生效) + 命令历史上/下回溯 | 不引入新依赖、可离线测试 | 已实装（core handle_cd 持久化 + 面板 history_index 回溯） | — | 单测全过 | RESOLVED（增强部分） |
| 2026-08-08 | 记忆系统增强 | mem.persistent（跨会话记忆持久化）：User/Feedback/Auto 三类 JSON 落盘 | 原仅 project(BM25) 持久，其余会话级内存；recall.rs 注释预留持久层入口 | 已实装 PersistentKV + KbBackedMemory::with_persistence，ACP serve 注入 workspace 目录 | — | 单测全过（持久化往返） | RESOLVED |
| 2026-08-31 | 任务执行质量（B1） | 预算按任务类型分档（C2）：按 intent/complexity 映射不同 max_steps/step_timeout | 当前默认 max_steps=12 / step_timeout=120s 全局统一；无真实分布数据 | 倾向 C2 分档可调 | 待 C1 遥测产出真实 LLM 耗时/轮次分布后由数据驱动决定 | 出数据后 | OPEN |
| 2026-08-31 | 版本一致性 | 产品发布版本（v0.1.5-dev / wxs 0.1.5 / gui/package.json 0.1.5）vs Rust crate 语义版本（core/gui 0.2.6、tui 0.1.6、tauri.conf 0.2.6）两个维度不一致 | Cargo 语义版本用于 Rust 依赖解析，产品版本用于安装包/用户可见。Tauri 打包时 tauri.conf.json + Cargo.toml version 驱动运行时升级检查 | 产品统一 0.1.5（安装包维度），Rust crate 语义版本保持独立（脱敏 0.x.y 递增）。不强行统一两维度（会破坏 crate 依赖解析） | —（用户已拍板） | 用户拍板后 | RESOLVED（2026-08-31，产品头 v0.1.5） |

## 关闭记录

### C 桶 browser_bridge → RESOLVED（2026-08-08）
- **判定**：`core/src/browser/mod.rs`（CDP 桥：launch/navigate/evaluate/screenshot，含离线测试）+ `desktop/src/browser_control.rs`（双模式控制面板，16 单测）已完整实现并接线（`lib.rs` 声明、`capabilities.rs` 注册 `tool.browser`、被 `cli/program.rs`/`desktop/src/tools_market.rs` 引用）。
- **前置误判修正**：此前记忆称"browser_bridge 仍 OPEN（依赖重型原生桥）"——实际代码早已实装且集成，仅运行期需本机 Chromium（本机无 Chromium，故未做 live 验证，但离线测试全绿）。故登记为 RESOLVED。
- **残留约束**：运行期依赖本机 Chromium 可执行文件，能力级维持 `Partial`（非 `Real`）。

### tool.terminal → 实装并升 Partial（2026-08-08）
- 新增 `core/src/terminal/mod.rs`（行模式提交命令经 OS shell 执行、捕获输出、`strip_ansi` 剥离 ANSI 供 egui 安全显示；9 单测含 Windows cmd + 离线路径）+ `desktop/src/terminal_panel.rs`（终端面板，2 单测）+ 接入 `tools_market.rs` "终端" 标签页。
- 能力注册表 `tool.terminal` 先由 `Narrative` 升 `Partial`（行模式 Real，PTY 交互式待补）；PTY 实装后于 2026-08-08 升 **Real**（行模式跨平台 + Windows ConPTY 交互式）。

### tool.terminal PTY 交互式（ConPTY）→ RESOLVED（2026-08-08，重型 Phase 收口）
- **新增原生依赖**：`desktop/Cargo.toml` 引入 `windows-sys = 0.59`（ConPTY API：CreatePseudoConsole/ResizePseudoConsole/ClosePseudoConsole + CreateProcessW + PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE）+ `vt100 = 0.15`（终端屏幕解析）。
- **实装 `desktop/src/conpty.rs`**：`CreateFileW("CONIN$"/"CONOUT$")` 取双向管道 → `CreatePseudoConsole` 建伪控制台 → `InitializeProcThreadAttributeList`+`UpdateProcThreadAttribute(PSEUDOCONSOLE)` → `CreateProcessW(cmd.exe)` 带 `EXTENDED_STARTUPINFO_PRESENT` 启动；后台线程 `ReadFile` 从 conout 阻塞读取经 `mpsc` 推上层，`write_input` 写 conin，`resize` 调 `ResizePseudoConsole`；`Drop` 终止子进程 + 回收句柄。实跑集成测试 `conpty_spawn_cmd_and_read_output` 经伪控制台启动 cmd 并成功读到 `echo PTY_HELLO_123` 回显——证明原生集成真实可用（非摆设）。
- **`desktop/src/terminal_panel.rs` 双模式重构**：`TerminalMode{Line,Pty}` 切换；PTY 模式每帧把 conout 字节喂 `vt100::Parser`，逐格绘制屏幕（等宽 12px、xterm 16/256 调色板、背景块按需绘制），尺寸自适应调 `ResizePseudoConsole`+`parser.set_size`；子进程退出自动回到安全态。行模式逻辑与历史/测试完全保留。
- **能力注册表**：`tool.terminal` 由 `Partial` 升 **Real**（行模式跨平台、PTY 限 Windows 10 1809+）。
- **质量门禁**：desktop **71 passed** 零回归（68 原 + 默认模式测试 + 2 ConPTY 集成测试）；release 构建通过（exe 23.9 MB），打包 `marguerite-desktop-v0.2.0-win64.zip`(8.25 MB)。本回合一并交付 B 桶 + GUI 审计 + PTY 三块，三大 OPEN 全部收口。

### tool.terminal 行模式补强 → RESOLVED（增强部分，2026-08-08）
- 在已实装行模式基础上补强两项 agent 高频痛点，**零新依赖、可离线测试**：
  - **持久工作目录**：`handle_cd` 拦截 `cd [dir]` / `cd /d [dir]`（含 Windows 开关），`canonicalize` 后直接更新 `session.cwd`，后续命令在新目录执行；支持引号路径（`cd "C:\path with space"`）；无参 `cd` 打印当前目录。
  - **命令历史上/下回溯**：面板 `history_index` 游标 + `recall_prev`/`recall_next`，输入框上/下箭头回填历史；提交后复位游标。
- 单测覆盖：`cd_persists_working_directory` / `cd_supports_d_flag_windows` / `test_panel_history_recall_walks_back_and_forth` / `test_panel_submit_resets_history_cursor` 等全过。desktop 68 passed、core lib 1018 passed 零回归。

### mem.persistent 跨会话记忆持久化 → RESOLVED（2026-08-08）
- **新增 `PersistentKV`**（`core/src/memory/recall.rs`）：HashMap + JSON 文件落盘，零外部依赖；落盘失败静默保证主流程健壮；`user.json`/`feedback.json`/`auto.json` 落盘到指定目录，启动时加载既有记忆。
- **`KbBackedMemory` 升级**：User/Feedback/Auto 三类由 `RwLock<HashMap>` 改为 `RwLock<PersistentKV>`；新增 `with_persistence(dir)`，`new()`/`from_project_kb()` 保持纯内存向后兼容；`MemoryBackend` trait 接口完全不变，上层（ACP `memory.*`、编排器）零改动。
- **CLI 注入**：`cli/program.rs` 的 serve 两条路径（health + listener）改用 `with_persistence(&memory_dir())`，`memory_dir()` 优先读环境变量 `MARGUERITE_MEMORY_DIR`，回退 `当前目录/.marguerite/memory`。
- **注册表**：新增 `mem.persistent`（Real）。
- **收口"记忆 5 层仅 project 实装"差距**：原 User/Feedback/Auto 进程退出即丢，现跨会话持久沉淀。
- **单测**：`persistent_kv_survives_restart` / `kb_backed_memory_persists_user_across_instances` 全过；core lib 1020 passed、desktop 68 passed 零回归。

### B 桶（auto_fix/auto_review/verifier）→ RESOLVED（2026-08-08）
- **阻塞误判修正**：此前登记"硬阻塞于 LLM 后端（model.* 全 Narrative）"。经代码勘察，`model.cloud`(`core/src/model/llm.rs`，OpenAI 兼容客户端，已真接 DeepSeek，流式/function calling/重试全有)=**Real**、`model.router`=**Real**、`model.dual`=**Partial**，仅 `model.local`=Narrative。auto_fix/auto_review/verifier 只需云端 LLM 即可闭环，不再硬阻塞。
- **实装三引擎（依赖注入式，离线可测，沿用 `llm.rs` mock server 模式）**：
  - `core/src/automation/autofix.rs`：错误上下文 → LLM 生成修复完整文件 → 注入式 `FixApplier` 安全落盘 → 结构化裁决（`parse_fix` 提取 ``` 代码块 + 说明；4 单测覆盖解析/应用/无块不应用）。
  - `core/src/governance/review.rs`：diff → LLM 结构化评审裁决（`ReviewVerdict{pass,issues[]}`；`extract_json_object` 容错截 JSON，解析失败降级为 advisory 不静默通过；`pass = pass && blocking_count==0` 信任模型但强制阻断 blocking；4 单测）。
  - `core/src/governance/verifier.rs`：变更 + 验收标准 + 可选 `VerifyRunner` shell 校验命令 → LLM 判定达标 → `Verdict{satisfied,reasoning,evidence[]}`；复用 review 的 JSON 解析；离线 fake runner（3 单测）。
- **接线**：`automation/mod.rs` 声明 `autofix`、`governance/mod.rs` 重导出 `review`/`verifier`；能力注册表升 `auto.fix`/`gov.review`/`gov.verifier` 均为 **Partial**（运行期依赖 model.cloud 出真回复）。
- **收口"B 桶零代码"差距**：三引擎从零实装，解锁 auto_fix/auto_review/verifier 闭环，使编排器/完成门可在运行期启用自动修复与评审。
- **质量门禁**：core lib 1035 passed / 0 failed / 2 ignored（mcp 环境 flake）、desktop 68 passed 零回归；release 构建通过，exe 23.8 MB，打包 `marguerite-desktop-v0.2.0-bbucket-win64.zip`（8.22 MB）。

### 版本一致性 → RESOLVED（2026-08-31，产品头 v0.1.5）
- **用户拍板**：「产品统一 0.1.5，Crate 独立」。
- **实勘结论（机械证据）**：
  - **产品/安装包维度 = 0.1.5**：CHANGELOG 第 2 行 `Version v0.1.5 · Build 2026-08-23`（原 `v0.1.5-dev`，仅改产品头，历史 entry `[0.1.5-dev]` 保留以保历史事实准确）；`gui/package.json` 0.1.5；`Marguerite_0.1.5_x64_en-US.wxs` 0.1.5。
  - **Rust crate 语义维度（独立）= core 0.2.6 / gui 0.2.6 / tui 0.1.6 / tauri.conf 0.2.6**，保持不动（Cargo.lock 依赖解析）。
  - **WebUI（`webui/package.json` 0.2.1）判为嵌入式控制面**：`gui/src-tauri/build.rs` 经 `bundle.resources webui/dist/**` 打进安装壳，但**不对外呈现版本号**（无 `__APP_VERSION__`、vite `define` 仅 vue-i18n flags、无 About footer 读取 package.json version）——属 build artifact 而非用户可见产品版本，**不强制统一**。登记为既有设计边界（非缺陷）。
- **无遗漏**：`0.1.5-dev` 在 gui 层零残留（仅 CHANGELOG 历史 entry）；README 无版本行、cli-reference 无版本头；webui 版本无任何脚本消费。

## 仍 OPEN 项
- **版本一致性已收口**（RESOLVED 2026-08-31）。
- **剩余 OPEN（1 条）**：B1 预算按任务类型分档（C2）——Blocked By C1 遥测产出真实 LLM 耗时/轮次分布后由数据驱动决定。C1 遥测已实装（llm_call_count/total_elapsed_ms 回填 + bus plan_telemetry），待真实任务跑出分布数据。
- **外部依赖项（非 OPEN，属前置条件缺失）**：真实主机 SSH 端到端实测（需真实主机+密钥）；代码签名（需 EV 证书）。两者均等用户具备前置条件后再推进，非本项目悬而未决决策。

## M1 安全底座复验登记（2026-09-01）

### 已亲跑通过（0 回归，2410 passed / 0 failed / 17 ignored）
- **M1.1 RBAC**（`core/src/rbac/`）6 passed
- **M1.2 独立 audit.db**（`core/src/audit_store/`）5 passed
- **M1.3 凭据加密闭环**（`core/src/credentials/`）23 passed
- **M1.4 安全接缝 SecuritySeam**（`gateway/security_seam.rs`）5 passed
- **M1.5 限流 RateLimiter**（`gateway/rate_limit.rs`）8 passed

### 剩余 M1 缺口（2 条，均非阻断，等派发）
| Date | Source | Open Item | Related Constraints | Current Leaning | Blocked By | Resolves When | Status |
|------|--------|-----------|---------------------|-----------------|------------|---------------|--------|
| 2026-09-01 | M1 复验 | M1.6 设置页「RBAC 防误操作不防本地恶意用户」权限边界告知文案未落位 | Q10 决策；webui settings 组件齐全但无此文案 | 补一条提醒文案到 SettingsPrivacyPanel/SetupConnectionPanel | — | 派发前端落位 | RESOLVED（2026-09-01，总监亲做） |
| 2026-09-01 | M1 复验 | M1.3 主口令 PBKDF2 + 首启解锁 UI/doctor 未完成 | 当前加密主密钥为本地 key（`model.key`）非用户口令派生；首启解锁与 doctor 体检缺证据 | 补 PBKDF2 派生 + 首启 UI/doctor 闭环 | — | 用户确认主口令方案后 | OPEN |

### M1.6 权限边界告知 → RESOLVED（2026-09-01，项目总监亲自落位）
- **落点**：`webui/src/components/settings/SetupConnectionPanel.vue`（网关 token/鉴权边界，语义上最贴切）+ `setup.connection.rbacBoundaryNote` 六语言 key。
- **文案**：zh-Hans「角色访问控制用于防止误操作，但无法防御可修改网关配置或进程本身的本地恶意用户。」（en/ja/fr/de/es 同义译文）。
- **复验（亲跑）**：i18n parity EXIT 0（6 locale key 对齐）；`rbacBoundaryNote` 6 locale 全 present + 组件 `t()` 正确解析到 `setup.connection.*`（避开 check-i18n 只查奇偶不查解析的盲区）；P0 扫描我的改动 0 emoji / 0 渐变 / 0 hex（全量 gate 仅报 `ops_dispatch.rs` 345 行——**M3 既有未跟踪文件，非本次改动**）；vue-tsc EXIT 0；webui vitest **3129 passed / 301 文件** 零回归。
- **文件**：SetupConnectionPanel.vue 218 行（≤300）。

> 注：M1.1/M1.5「接入全量 methods.rs dispatch」为**设计边界**（IMPL-PLAN 明示「尚未接入全量 dispatch，真实认证未实现」），非缺陷。`gateway/methods.rs` 的 4518 行未归属重构 diff 禁止触碰。

### 项目总监方向决策（2026-09-01，M2/M3 探明后）
- **M2（降本内核）**：契约完成（usage 40 / omni 20 / dev 8 / routing 8 / prompt_layout 6 / hitcache 6 / bloom_failover 6 / selfcheck 3），但**核心价值 −40% 降耗不可证明**——`bench-30.json`（30 条/25 编程）与 `bench-30-runner.cjs --validate` 均就绪、校验通过，但**零 baseline/optimized 实测数据**（无测量记录）。属**测量缺口**，非代码缺口。
- **M3（运维闭环）**：契约很强（ops 64 / rollback_policy 8 / ops_dispatch 6），但剩余缺口为**真实 SSH/WS 传输 + 主机池**——需真实主机（外部前置条件）。
- **综上**：M2、M3 的主价值均被**外部/难证因子**卡住（M2 需真实 LLM 测量运行；M3 需真实主机）。**当前最有价值、纯代码、立即可证的增量**是第二批 backlog **F22 左栏 workspace（分组/新建任务/ pin/archive）**——已基本实装（SidebarConversations.workspaces 13 + ProjectWorkspaceCreateDialog 3 + PickerDialog 20 = 36 passed），方向定为「补齐 F22 收口 + 复验」。

### 待拍板：多租户双实现收敛与证据更正（2026-11-06 23:05 新增）

> 状态：**待主控 / 用户裁决**。只读对比见 `docs/audit/2026-11-06-multitenant-design-convergence.md`；测量缺口登记见 `docs/audit/2026-11-06-measurement-gap-register.md`。

**证据更正**：此前「仓库确无任何多租户代码」的结论只在 Rust `core/` 层成立 —— 侦察漏扫了 `server/`，那里已有 FastAPI（`server/app/main.py`）、`server/db/schema.sql`、`server/app/auth.py`、`server/scripts/migrate.py` 与 `server/tests/multitenant/`。登录 / 支付 / 配额应**复用既有 FastAPI 扩展**，而非「从零建」。另：`prompt_cache_audit` 的判定早已由 `prompt_contract.rs::PromptAssembly::diff()` 消费，「未接线」为声明漂移，已由 `scripts/check_wiring_claims.py` 对账守卫修复。

同一概念现有两套落盘设计：本会话上轮 `docs/design/multitenant-v1.sql`（Rust core / SQLite 十表）与并行会话 `docs/design/multitenant/00–08` + 既有 `server/`（`mt_*` 表）。四项待拍板：

1. 租户主键以 `mt_orgs.id` 还是另立全局 `tenant_id` 为准？质量回执域如何映射？
2. `quota_ledger` 的「验证预算」并入 `mt_quota_ledger` 的方式（新增 unit / 独立列 / 独立账本）？
3. 本会话 DDL 的前五表是「废弃」还是「保留为本地离线降级态」？离线时本地执行是否需要最小租户标识？
4. 支付渠道与结算主体、付费锚点组合、断网时推理算力来源与权益吊销窗口（沿用上轮未拍板项）。

**裁决前不得**：把任一套表作为全量租户模型提交、让官网或 RPC 引用其中一套、合并成第三套「统一 schema」（那只会制造第三份权威）。

**另需主控裁决（独立评审 D2，2026-11-06 23:05 追加）**：本轮新增的 `scripts/check_wiring_claims.py`、`scripts/calibrate_quality_gate.py`、`scripts/check_quality_gate.py`、`scripts/verify_multitenant_ddl.py` **均未接入 `scripts/verify.sh` 的任何模式**，当前靠一次性人工执行，把声明改回去时 `--all` 全绿也不会发现。是否接入共享门禁、或以「新增 H 轴」方式并入 `audit-wiring.py` 棘轮（会改 `RATCHET_KEYS` 与 `--update-baseline` payload），属共享门禁变更，需主控裁决；裁决前不得把守卫称作「持续生效的硬闸」。见 `docs/audit/2026-11-06-measurement-gap-register.md` G9。

## 待裁决：插件展示元数据 `interface` 块（2026-11-12 新增）

> 状态：**待裁决（本轮明确不做）**。裁决理由：`marguerite.harness/v1` 没有展示元数据语义，硬塞进清单就是新增第二个字段族——正是既定裁决禁止的事。本条只登记，不落代码。

**背景**：B1-05 原卡片写「`PluginManifest` 加 `interface: Option<PluginInterface>`（16 子字段全可选）+ `author` dict」。本轮已按新裁决收口为「`interface` 映射 v1 的 `kind`（八值枚举）+ `author` 兼容 `"str"` / `{"name":...}`」，展示元数据整块留到本条。

**实测字段清单（14 个，不是卡片写的 16）**：从本机 `c:\Users\Administrator\.trae-cn\plugins\trae-remote-official\*\*\".trae-plugin\plugin.json` 实测 `interface` 键并集：

| 字段 | 语义 | v1 现状 |
|---|---|---|
| `displayName` | 展示名（可 i18n） | 无对应；v1 只有 `id`/`description` |
| `shortDescription` / `longDescription` | 短/长描述 | 无；v1 `description` 只有一份 |
| `developerName` | 开发者展示名 | 无；v1 `author` 是字符串 |
| `category` | 分类（如 `Developer Tools`） | 无；v1 无分类概念 |
| `capabilities` | 展示用能力标签（如 `Interactive`/`Read`/`Write`） | **与 v1 `capabilities[]` 对象同名字段冲突**，语义完全不同 |
| `websiteURL` / `privacyPolicyURL` / `termsOfServiceURL` | 外链 | 无；且 v1 §7 只允许六类内置控件，外链渲染方式需定义 |
| `defaultPrompt` | 预置提示词数组 | 无；v1 §4.2 Skill `triggers` 语义不同 |
| `brandColor` | 品牌色（`#RRGGBB`） | 无 |
| `screenshots` | 截图数组 | 无；图片资源如何受 fs 授权约束未定义 |
| `composerIcon` / `logo` | 图标资源相对路径 | 无；同样需定资源授权与路径规则 |

**影响消费方（一次裁决要同步的四处）**：
1. `core/src/plugins/manifest.rs`：新增字段族 + 校验（颜色/URL/路径规则）。
2. `core/src/gateway/plugins_rpc.rs` + `core/src/gateway/plugin_status.rs`：`plugins.status` / 插件详情要输出该块。
3. `webui/src/views/PluginsView.vue`（含 `PluginsView.test.ts`）：卡片从纯文字升级为图标/品牌色/分类/截图。
4. `scripts/validate_plugin_manifest.py`：其 `TOP_LEVEL` 白名单「未知顶层字段一律拒绝」，不同步加键会让带该块的清单整份失败；`docs/design/harness-plugin-interface.md` §1.1 / §12 需写明这是 v1 可选字段还是 v2 破坏性变更。

**为什么值得另立一次裁决**：
- 现在插件页与市场只有文字，14 个字段里的 `logo`/`composerIcon`/`brandColor`/`category` 直接决定辨识度与分类浏览；
- 上游生态（Trae `.trae-plugin`）普遍携带该块，将来做清单互转时若没有承接位，只能按 v1 §10「禁止静默丢弃」全部记成 losses，转换产物在视觉上不可用；
- 但 v1 现在明确「无隐式权限、未知字段拒绝、UI 只允许六类控件」，图片/外链要新增授权与渲染规则，属于会改规范语义的决定，不能由代码侧顺手加。

**裁决前不得**：在 `PluginManifest` 上先加 `display_name`/`brand_color` 之类的平铺字段；也不得把上游 `interface` 块原样透传。

## 相关 ADR
- ADR-001: 原生 egui 桌面 + ratatui TUI 双前端（Phase D，已 Accepted）
- ADR-002: 字母徽标为项目锁定图标方案（替代 SVG 图标库，满足 P0-1 精神；egui 难直嵌 SVG）— 2026-08-08

## 口径变更记录
- [2026-11-12 B1-01 权限段验收口径变更](2026-11-12-b1-01-permissions-acceptance-change.md)：never 档不再点名 `sandbox_permissions`，改为中文「不要试图绕过」+ 全档位 fail-closed；后续对账不得记为回归。
