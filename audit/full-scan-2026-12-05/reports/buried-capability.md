# 被埋没能力 / 文档宣称核对 审计报告（buried-capability）

> 范围：工具注册表、网关方法、WebUI 路由、CLI 子命令、技能加载、文档硬宣称、未跟踪实现、孤儿入口。
> 方式：**只读**。未运行 cargo / npm / pytest / verify.sh / 构建；未改任何仓库文件（本报告除外）；未 kill 进程；未做 git checkout/restore/stash/clean。
> 快照：2026-12-05，分支 `muse-bridge`，HEAD `55c28b78`；工作树 715 条未提交改动（BRIEF 实测口径）。
> 本报告是**唯一**我写过的文件：`audit/full-scan-2026-12-05/reports/buried-capability.md`。

## 1. 范围与方法

### 1.1 scope 文件清单

BRIEF §33 要求读 `audit/full-scan-2026-12-05/scopes/<你的名字>.txt`。**该文件不存在**（`scopes/` 下只有 content-assets / core-runtime / core-state / core-tests-examples / core-tools-safety / gui / pyengine / scripts-docs / server-stack / webui / zz-leftovers 共 11 份）。为避免越权写仓库，我没有新建 scope 文件，而是按任务书 A–H 八问自行定义检索面，并在 §7「未覆盖边界」逐条交代。

实际检索面（8 个系统）：

| 子系统 | 关键文件 | 覆盖档位 |
|---|---|---|
| Rust 工具注册表 | `core/src/tools/builtin.rs`、`core/src/tools/*.rs`（47 个）、`core/src/agent/tool_catalog.rs`、`core/src/gateway/workspace.rs`、`core/src/tools/patch.rs` | **deep**（注册入口、目录、patch 层、catalog RPC 全读） |
| 网关方法 | `core/src/gateway/protocol.rs`(1379)、`methods.rs`(5935)、`core/src/gateway/mod.rs`、`pyengine/src/opensquilla/gateway/rpc_*.py`(39 个)、`webui/src` 全部 `.call()` 调用点 | **deep**（三个命名空间全量机读比对）+ medium（methods.rs 只按需读分派臂） |
| WebUI 路由/视图 | `webui/src/router/*.ts`(10)、`webui/src/views/**`、`webui/src/components/vm/*` | **deep**（路由/视图/nav 三项全量机读比对） |
| CLI 子命令 | `core/src/cli/argv.rs`(1164)、`core/src/cli/program.rs`(5565，按需)、`docs/cli-reference.md`、`docs/architecture.md`、`README*.md` | **deep**（注册面/帮助面/文档面三向比对） |
| 技能加载 | `core/src/skills/loader.rs`(1894)、`skills/` 全目录 4,298 文件 / 459 份 SKILL.md | **deep**（加载规则）+ **scan-only**（4,298 文件按规则机读，未逐个读正文） |
| 文档硬宣称 | `README.md`(651)、`README.zh-Hans.md`、`AGENTS.md`、`docs/agents/03-invariants.md`、`docs/architecture.md`、`docs/cli-reference.md` | **deep**（抽查 30 条断言） |
| 未跟踪实现 | `git ls-files --others --exclude-standard`（1,406 条）、`core/src` 下 39 个 `??` 文件 | **deep**（模块声明 + 引用计数 + 分派臂） |
| 孤儿入口 | `core/src/bin/**`、`print_subcommand_help`、`scripts/wiring-baseline.json`、TUI rail/sidebar 渲染臂 | **deep**（baseline 17 轴逐条复核）+ medium（TUI 渲染臂只读声明与写入点） |

### 1.2 检索手法（可复现）

1. `read` 逐行读 `builtin.rs`、`tool_catalog.rs`、`protocol.rs` 的 `SUPPORTED_METHODS`、`program.rs` 的帮助/路由函数、`skills/loader.rs`、`mcp/server.rs`、`expertise.rs`。
2. 用 Node（`fs`+正则）做**全量机读**而非抽样：工具名（`boxed(` / `make_local_tool(` / `impl ToolExecutor`）、方法名（三处常量 + dispatch 臂 + pyengine `@_d.method` + webui `.call(`）、路由（`path:/component:/meta.group`）、技能（459 份 frontmatter 逐份解析）。
3. 去噪：解析 Rust 常量前先剥 `//` 行注释（否则 `SUPPORTED_METHODS` 里注释引号会虚增 40+ 条）；识别 or-pattern `"a" | "b" =>` 与 `starts_with` 前缀分派，避免把「前缀实现」误判为「未实现」。
4. `git ls-files --others --exclude-standard`（只读）取未跟踪清单；`grep` 统计模块被引用文件数（排除自身文件）。
5. 交叉核对 `scripts/wiring-baseline.json`（本仓自带的接线债务棘轮基线，2026-12-01）与 `scripts/audit-wiring.py` 的 17 轴定义，逐条回代码验证其是否仍成立。
6. 未运行 `scripts/audit-wiring.py` 本体（属"校验命令"，BRIEF 禁止）；改为静态复算同一判据。

### 1.3 与既有报告的去重

`reports/core-tests-examples.md` 已覆盖 `session_refs` 未跟踪、`real-embed` 缺 `ort`、插件 `entry` 无执行器、patch `set` 无落点。`audit/full-scan-2026-12-05/findings-lead.md` 已覆盖 `mcp_oauth_keyring` 骨架、pyengine 三个 `NotImplementedError`、`#[ignore]` 65 处、CI 无 server job。

**本报告不重复计数**，只在其之上补三类新证据：① 注册表/分派的**全量差集数字**；② **未跟踪模块的零引用**（4 个，合计 3,790 行）；③ 文档**硬宣称与代码注释自相矛盾**（MCP server、48 专家、3 个门禁计数）。

---

## 2. 结论摘要（≤10 条，按严重度）

1. **P1 — 有 4 个"完整实现、零引用"的模块，共 3,790 行**：`team/group.rs`(1,670) / `context/recipe.rs`(1,178) / `cache/reconcile.rs`(861) / `persona/love_cases.rs`(80，纯测试)。前三个都**声明在 `mod.rs` 里、能编译、有 pub API、有单元测试**，但生产调用点为 0；其中群聊星型拓扑的 6 条硬约束（异质角色、verifier 异族、硬预算…）**在真实 `group.*` RPC 路径上不生效**。
2. **P1 — 网关方法有 51 个 pyengine 处理器在 Rust 网关下不可达**（未声明、不在 18 个代理前缀、Rust 也无实现）。整族断掉的有：`sandbox.tokens.*`(3)、`sandbox.bundle/mount/domain.*`(7)、`plugin.approval.*`(4)、`exec.approvals.*`(4)、`config.schema*`(2)。其中 `plugin.approval.status` 是**已声明、已实现**的，等于"能查审批状态，但没有任何入口能创建/裁决审批"。
3. **P1 — 文档宣称"本应用可作为 MCP 服务器"，而代码模块头明写"仅供测试、生产不启动、不能宣称"**：`README.md:338` vs `core/src/mcp/server.rs:1-7`。同一仓里两种互相否定的陈述，且 `McpServer::new` 只出现在 `#[cfg(test)]`（`server.rs:600-760`）。
4. **P1 — README 宣称"expert (48 roles)"，实际专家库 20 条**（`core/src/agent/expertise.rs:102` `EXPERT_LIBRARY`，`ExpertProfile` 20 个）。2.4 倍虚高，且这是 README 用来描述"自进化十个可改进对象"的那一行。
5. **P1 — `marguerite browser --help` 走不到帮助臂**：`print_subcommand_help` 有 21 个臂、缺 `browser`（`core/src/cli/program.rs:816-1255`），落到 `_ =>` 打印"错误: 未知子命令 'browser'"，随后调用方 `std::process::exit(0)`（`program.rs:161-165`）——**报错却退出 0**，同时 `--help` 总表里明明列着 browser（`program.rs:750`）。
6. **P2 — 工具注册表与能力目录是两套口径**：目录声明 83 条（8 组 82 名 + 发现器），真实注册 **104 名**；**22 名注册了但没进目录**（14 个 `baota_*` + `dsh_plugin`/`tool_output_retrieve`/`structured_output`/`read_env`/`desktop_attach`/`search_skills` + 2 个 feature 工具），会被归进"其他（含 MCP 远端工具）"组——而目录正文告诉模型"那里没有带前缀的工具就说明没连 MCP"。反过来 `tools.catalog` RPC 只注册 builtin（84 名），**看不见技能 7 + 主机 7 + 能力注入 3 共 17 个真实可调工具**，patch 层因此把禁用 `ssh_exec` 报成"未知工具"。
7. **P1（构建地雷）— 新增 bin `core/src/bin/kb_evidence_eval.rs` 是 Cargo 自动发现的二进制，且 `include_str!` 一个被 gitignore 的 `artifacts/` 文件**（`kb_evidence_eval.rs:10`；`.gitignore:162` `/artifacts/`）。它现在**未跟踪**所以 CI 不炸；一旦有人 `git add core`，干净 clone 上 `cargo build` 直接失败。该 bin 的唯一调用者 `scripts/eval-kb-evidence.py` 又没有任何门禁/文档引用。
8. **P2 — 文档/代码数字三处打架**：README 同一文件里同时出现"50 checks"（`:118`）、"63 checks"（`:388`）、"57-check matrix"（`:414`）；单一声明源 `scripts/gate-facts.json` 写的是 **63**。CLI 子命令数：README "21"（`:88`、`:293`）与中文版 "21"（`README.zh-Hans.md:80,267`）实际 **22**；而 README 的 CLI 面清单（`:345-348`）只列 **20** 个（漏 `ledger`、`mouse`）。
9. **P2 — 技能加载器会静默丢掉 96 份同名 SKILL.md、并永久跳过 12 份解析失败的**：459 份 SKILL.md → 351 个唯一名（`loader.rs:640` 按 name 去重），12 份 `missing-name`/`no-frontmatter`（10 份在 `skills/codebuddy/deep-research/**`）。跳过只写 `info!` 日志，`scan_index()`（提示词与 `list_skills` 用的那条路）**不带 report**，所以"为什么少了一个技能"在任何 UI 上都不可见。
10. **C 表整体健康**（这是反向证据）：64 条路由 / 60 个 view / **0 个指向不存在组件** / **0 个非法 `meta.group`**；webui 的 **416 个 `.call()` 方法字面量 100% 落在 `SUPPORTED_METHODS` 内**。CLI 侧 `SUBCOMMANDS` 与 `route_table.register` **22==22 完全一致**。问题不在"接线断了"，而在"两套口径 + 文档对不上"。

---

## 3. 发现清单（A–H 八张对照表）

> 统计口径统一：**"实现"= 有可执行代码路径（非 `#[cfg(test)]`）；"接线"= 有生产调用方或已声明的分派臂**。
> 判定取值：`有实现未接线` / `无实现` / `文档过期` / `正常` / `待验证`。
> 共 **58 行**（H-08 为去重说明，实际发现 57 条；未凑数；`正常` 行只用于给出表内分母与反向证据）。

### A. Rust 工具注册表：目录 vs 注册 vs 实现

**统计（机读实测）**

| 口径 | 数量 | 证据 |
|---|---|---|
| 能力目录声明 | **83**（8 组 82 个字面名 + `_marguerite_discover_tools`） | `core/src/agent/tool_catalog.rs:34-169` |
| `register_builtin_tools` 实际注册 | **84** = 63（builtin vec）+ 3（memory）+ 4（computer_use desktop 族）+ 14（baota） | `core/src/tools/builtin.rs:142-235`、`builtin/memory_tools.rs:31-108`、`computer_use.rs:2621/2655/2745/2795`、`baota.rs:479` |
| 全量可达注册名（含技能/主机/能力注入/feature） | **104** | `skill_tools.rs:173`(7)、`ssh.rs:48`(3)、`ops_tools.rs:104`(4)、`builtin.rs:283/329/377`(3)、`Cargo.toml:192-193`(2)、`builtin.rs:256`(blender 1) |
| 目录 ∩ 注册 | 82 | 上两行相减 |
| **注册了但目录没有** | **22** | 见 A-04 |
| **目录有但没注册** | **1**（`_marguerite_discover_tools`，动态发现，设计如此） | `tool_schema.rs:31` |
| `tools.catalog` RPC 可见 | **84**（少 17：技能 7 + 主机 7 + 能力注入 3） | `gateway/workspace.rs:326-346` |

| ID | 判定 | 位置 | 证据 | 影响 |
|---|---|---|---|---|
| A-01 | **有实现未接线** | `core/src/tools/mod.rs:32`；`core/src/tools/media_workflow.rs:1-1307` | 1,307 行的"统一媒体工作流契约（节点契约 + DAG 禁环 + 三级失败分支 + 断点续跑 + 证据门禁）"被 `pub mod` 声明并编译；**全仓 Rust 引用数 = 0**（唯二提及在 `webui/src/studio/mediaWorkflow.ts:4` 与 `pyengine/.../studio_contract.py:3` 的注释里自称"同一契约的 TS/Python 镜像"） | 同一契约存在 **Rust/TS/Python 三份平行实现**，Rust 那份是死代码；没有工具、没有 RPC、没有前端调用 → 三份实现之间一旦漂移无人发现。P1 |
| A-02 | **有实现未接线（部分）** | `core/src/tools/mod.rs:27`；`core/src/tools/layered.rs:1-399` | 分层图像编辑契约（spec 校验 / 三件套命名 / sha256 台账 / 背景字节级门禁）。**唯一被引用的导出是 `sha256_hex`**（`core/src/memory/memstore.rs:1449-1450`）；其余 spec/命名/门禁 API 零调用 | 399 行里真正生效的只有 20 行哈希函数；PRD `docs/prd/2026-11-17-layered-image-editor.md` 的 AC 无法由本模块保证。P2 |
| A-03 | **口径分裂** | `core/src/gateway/workspace.rs:326-346`、`:362-377` | `tools_catalog_with()` 用 `register_builtin_tools(...,None,None,None)` 建**临时注册表**再 `reg.catalog()`；技能工具（`skill_tools.rs:173`）、主机工具（`tools/mod.rs:92`）、能力注入工具从不进这张表 | ① UI「工具」页少 17 个真实可调工具；② `inactive_patch_names_in()` 用同一张表判定"补丁名是否已知"，于是 `tools.patch.set` 禁用 `ssh_exec`/`list_skills` 会被回执成"未知工具"（实际 `apply_to_registry` 会照禁，`orchestration/mod.rs:1020`）→ 用户看到"没生效"，其实生效了。P2 |
| A-04 | **半接线（目录漏登记）** | `core/src/agent/tool_catalog.rs:34-169` | 22 个注册名不在 `TOOL_GROUPS`：`baota_system_info/network_info/exec_shell/list_sites/get_site_info/create_site/set_site_status/list_files/read_file/write_file/list_databases/create_database/list_ftp/create_ftp`、`dsh_plugin`、`tool_output_retrieve`、`structured_output`、`read_env`、`desktop_attach`、`search_skills`、`detectorscope`、`code2video` | 它们被 `grouped()`（`:414-423`）丢进"其他（含 MCP 远端工具）"，而 `catalog_tail()`（`:590-594`）明确告诉模型"那里没有带前缀的工具=没连 MCP"。14 个 `baota_*` 会让模型误判"MCP 已连接"，并让 14 个宝塔工具失去使用指引。P2 |
| A-05 | **有实现未暴露（feature 默认关）** | `core/Cargo.toml:189-193`；`core/src/tools/detectorscope.rs:127`、`code2video.rs:362` | `external-detectorscope = []` / `external-code2video = []`，均不在 default；`builtin.rs:240-247` 用 `#[cfg(feature=...)]` 才 push | 两个完整工具（文本检测、讲解视频生成）默认构建里**根本不存在**，且不在能力目录里 → 只有读 Cargo.toml 的人知道它们存在。P3（有意为之，但缺文档出口） |
| A-06 | **门禁缺口** | `core/src/agent/tool_catalog.rs:924-982` | 反向守卫 `registered_control_plane_tools_are_all_grouped` 只筛 `workbench_*` + `artifacts` + `team_board`（`:955-960`） | 正因如此 A-04 的 22 条漏登记能长期通过 `cargo test --lib`。把筛选条件改成"全部注册名 − 目录名"即可堵住。P3 |
| A-07 | **schema 与实现一致（正常）** | `core/src/tools/computer_use.rs:2812` vs `:2100-2335` | schema enum 26 个 action；dispatch 24 个臂，其中 `"window_move" \| "window_resize"` 为 or-pattern（`:2217`）→ 覆盖 26/26，无缺口 | 这条是反向证据：不是所有 schema 都漂移。**正常** |
| A-08 | **注册入口容错（正常）** | `core/src/tools/builtin.rs:248-264`、`:276-278`、`:515-518` | blender 缺失/computer_use 注册失败/baota 失败都只 `warn!` 并继续；`:251-255` 注释记录了"曾经用 `?` 导致一个工具都没注册"的真机事故 | 容错方向正确。**正常** |

### B. 网关方法：dispatch vs protocol vs pyengine vs webui

**统计（机读实测）**

| 口径 | 数量 | 证据 |
|---|---|---|
| `SUPPORTED_METHODS`（HelloOk 声明面） | **596** | `core/src/gateway/protocol.rs:21-847`（剥注释后） |
| Rust 侧出现同名分派字面量 | **579**（456 走 Rust + 122 命中代理前缀 + 1 由 `starts_with("session_refs.")` 兜住） | `core/src/gateway/methods.rs:979`、`PY_ENGINE_PREFIXES` `:102-139` |
| **声明了却既无 Rust 实现也无代理前缀（幽灵）** | **0** | 复算后 `health`/`status` 由 `gateway/server.rs` 处理，`long_running.*`/`computer_use.action`/`sandbox.path.*` 由前缀臂处理 |
| pyengine 已注册处理器 | **309** | 39 个 `rpc_*.py` 的 `@_d.method("...")`（`rpc/__init__.py:53-90` 全部 import） |
| py 有、core 未声明 | **104** | 其中 53 条可代理（命中前缀），**51 条不可达** |
| webui `.call("<method>")` 字面量 | **416** | 全部命中 `SUPPORTED_METHODS`（差集 = 0） |

| ID | 判定 | 位置 | 证据 | 影响 |
|---|---|---|---|---|
| B-01 | **有实现未接线（整族）** | `pyengine/src/opensquilla/gateway/rpc_sandbox.py:824/837/862`；`core/src/gateway/methods.rs:102-139` | `sandbox.tokens.list/create/revoke`、`sandbox.bundle.enable/disable`、`sandbox.domain.add/remove`、`sandbox.mount.add/remove`、`sandbox.explain`、`sandbox.run_context.get`、`sandbox.workspace.set` 共 11 个处理器；`PY_ENGINE_PREFIXES` **无 `sandbox.` 前缀**，Rust 侧也无同名分派 | 沙箱的令牌化/挂载/域名白名单/workspace 绑定这一整层在**统一网关下没有任何入口**（只有 pyengine 自己的测试能调到）。P1 |
| B-02 | **半接线（只读半边）** | `core/src/gateway/protocol.rs:732`；`methods.rs:1496`；`pyengine/.../rpc_approvals.py:106/112/125/138` | core 声明并实现 `plugin.approval.status`（`:1496` if 分支）；pyengine 有 `plugin.approval.request/resolve/extend/waitDecision` 4 个处理器，但前缀表无 `plugin.`，Rust 也无实现 | 审批**状态可查、审批流程不可达**：界面能显示"待审批 0 条"，永远不会有人能创建一条。P2 |
| B-03 | **有实现未接线** | `pyengine/.../rpc_approvals.py:106-138` | `exec.approvals.get/set/node.get/node.set`（复数）不匹配前缀 `exec.approval.`（单数，`methods.rs:128`），Rust 无同名实现 | 与单数 `exec.approval.request/resolve`（可代理）并存但不可用；命名差一个 s 就是一条死路。P2 |
| B-04 | **有实现未接线** | `pyengine/.../rpc_config.py`（`config.apply/reload/schema/schema.lookup/set`） | 5 个处理器；前缀表无 `config.`（core 自己实现 `config.get/patch/patch.safe/effective`），Rust 无同名分派 | pyengine 的配置 schema 服务不可达；前端只能看到 Rust 侧手写的 `config.effective`。P3 |
| B-05 | **有实现未接线（长尾 28 条）** | 见下清单 | 含 `tools.effective`、`tools.search_provider`、`skills.status/bins`、`memory.show/index/raw_fallbacks.*`、`agents.files.get/list/set`、`agent.identity.get/wait`、`chat.inject`、`cron.add/status`、`events.resync`、`doctor.memory.status`、`plans.cancelRun`、`system-event`/`send`/`wake`（内部命令） | `tools.effective`/`tools.search_provider` 尤其可惜：工具面"按需发现"在 pyengine 有实现，网关侧只能靠 Rust 的 `_marguerite_discover_tools`。P3 |
| B-06 | **文档过期（注释引用不存在的测试）** | `pyengine/src/opensquilla/gateway/rpc/__init__.py:50` | 注释称"deprecated 方法列在 `tests/test_gateway/test_rpc_extended.py` 的 `REMOVED_PRODUCT_METHODS`，必须不注册"；**该文件在树里不存在**（`pyengine/tests/test_gateway/` 下无 `test_rpc_extended.py`） | "移除的产品方法不得注册"这条合同**没有可执行的守卫**；B-01/B-02 那批到底是不是"已移除"无法判定。P3 |
| B-07 | **正常** | `core/src/gateway/methods.rs:102/169/499` | 三层路由（`PY_ENGINE_PREFIXES` 29 条 / `RUST_OWNED_METHODS` 32 条 / `RUST_FIRST_METHODS` 265 条）区分明确；`is_python_method` 先查 Rust 独占（`:141-147`），避免"读写不同源"（`:149-168` 记录了 artifacts.list 的前车之鉴） | **正常**，且是全仓最好的设计注释之一 |

### C. WebUI 路由 / 视图 / 导航

**统计（机读实测）**：路由 **64** 条（shared 57 + web 4 + desktop 3）；`views/**` 下 **60** 个 `.vue`；路由直引 **53** 个 view 模块；**指向不存在组件的路由 = 0**；**非法 `meta.group` 值 = 0**（合法集 5 个）；无 `meta.group` 且非 primary 的路由 7 条。

| ID | 判定 | 位置 | 证据 | 影响 |
|---|---|---|---|---|
| C-01 | **正常（0 差集）** | `webui/src/router/sharedRoutes.ts:16-58` | 53 个 view 引用逐个比对 60 个实际文件：**缺失 0**；`ModesView`/`DeviceTwinStage` 来自 `components/` 属正常跨目录复用 | 无"点开 404/白屏"风险。**正常** |
| C-02 | **正常（不变量 9 未违反）** | `webui/src/router/nav.ts:215-239` | 5 个 `group` 值（Work 12 / Operate 10 / Observe 10 / Settings 8 / Extras 8）全部合法；`:226` 未声明 group 的路由**显式跳过**（A4 修正），不静默落 Operate | 与 `docs/agents/03-invariants.md:13` 一致。**正常** |
| C-03 | **正常（5 个 view 经 hub 挂载）** | `webui/src/views/SkillsChannelsHubView.vue:16-21`、`OverviewHubView.vue:19-25` | 表观"未挂载"的 5 个（`SkillsView`/`ChannelsView`/`OverviewView`/`UsageView`/`SandboxView`）实际由 hub 视图 `defineAsyncComponent` 二次挂载；`market/MarketProductCard\|Detail` 由 `MarketShell.vue` 引用 | 我第一轮机读把它们判成孤儿，复核后 **正常**——此处留证据防止后续审计误判。**正常** |
| C-04 | **有实现未接线（组件级）** | `webui/src/components/governance/RoleRouteTable.vue:1-15` | 全 webui 只有 `RoleRouteTable.test.ts` 引用它；`views/**` 无任何引用；组件自述"本组件只读，写入走设置页 config 面" | 一张"角色路由表"永远不出现在界面上；与之配套的 `agent.roles.set` 也没有写入口（见 H-03）。P3 |

### D. CLI 子命令：argv vs route_table vs 文档

**统计（机读实测）**：`SUBCOMMANDS` **22**（`argv.rs:96-119`）；`route_table.register` **22**（`program.rs:66-96`，多行调用）；**差集 0/0**；`docs/cli-reference.md` 覆盖 **13**；`docs/architecture.md:55-82` 权威表 **22**（与代码一致）；`print_subcommand_help` 臂 **21**（缺 browser）。

| ID | 判定 | 位置 | 证据 | 影响 |
|---|---|---|---|---|
| D-01 | **正常（22==22）** | `core/src/cli/argv.rs:96-119` vs `core/src/cli/program.rs:66-96` | 逐名比对：`doctor model ledger mcp skills session exec sandbox subagent team mouse browser deploy serve chat gateway goal capabilities cache dispatch games export-diagnostics` 两侧完全一致 | 与 `docs/agents/03-invariants.md:11` 的"22 个路由"吻合。**正常** |
| D-02 | **文档过期（9/22 无手册条目）** | `docs/cli-reference.md:75-380`（4.1–4.13） | 手册只有 13 节：doctor/model/mcp/skills/session/exec/deploy/serve/chat/subagent/browser/sandbox/games。**缺** `ledger`、`team`、`mouse`、`gateway`、`goal`、`capabilities`、`cache`、`dispatch`、`export-diagnostics` 9 个；而 AGENTS §1 把这份文件称作"CLI 权威手册" | 41% 的子命令在权威手册里查不到。门禁 `check-doc-cli-drift.py` 只做"文档→代码"单向（`:36` Tier 1），**结构上无法发现"代码有、文档没有"**。P2 |
| D-03 | **文档过期** | `docs/cli-reference.md:1`、`:4` | 标题"（v0.1.5）"、正文"适用于 v0.1.5"；`core/Cargo.toml:2-3` 实际版本 `0.2.25` | 差 0.1.20；新人按 v0.1.5 的语义读 0.2.25 的手册。P3 |
| D-04 | **文档过期（数字与清单双错）** | `README.md:88`、`:293`；`README.zh-Hans.md:80`、`:267` | 四处写"21 个子命令"；实际 22。`README.md:345-348` 的 CLI 面清单只列 **20** 名，漏 `ledger` 与 `mouse`（`mouse` 在 `program.rs:76` 与 `argv.rs:110` 都存在） | `check-doc-cli-drift.py` 只认 `权威子命令表（N 个` 与 `当前 **N 个路由**` 两种句式（`check-doc-cli-drift.py:209-214`），"21 个子命令"不在识别面内 → 长期逃逸。P3 |
| D-05 | **有实现未接线 + 退出码违约** | `core/src/cli/program.rs:816-1255`（臂表）、`:1252-1255`（`_ =>`）、`:161-165`（调用方） | `print_subcommand_help` 21 个臂无 `"browser"`；`marguerite browser --help` → `_ =>` 打印 `错误: 未知子命令 'browser'（可用: …）` → 返回 `()` → 调用方 `std::process::exit(0)`。而 `--help` 总表第 750 行明确列着 browser | ① 用户按总表敲命令得到"未知子命令"；② **错误路径 exit 0**，违反 `docs/agents/03-invariants.md:10`（结构化错误 + 退出码）。脚本会把它当成功。P1 |

### E. 技能加载：发现规则 vs `skills/` 实际

**统计（机读实测，4,298 个文件全量）**：顶层 YAML **52**；`SKILL.md` **459**（深度直方图 1:9 / 2:195 / 3:7 / 4:247 / 5:1，**全部 ≤6**）；候选总数 **511 < MAX_SCAN_FILES 1200**；唯一技能名 **351**；**同名丢弃 96**；**解析失败 12**；>512KB 文件 2（均非技能）。

| ID | 判定 | 位置 | 证据 | 影响 |
|---|---|---|---|---|
| E-01 | **永久加载不到（12 份）** | `core/src/skills/loader.rs:205`（`frontmatter 缺少 name`）、`:185`（首行必须 `---`） | 10 份 `missing-name`：`skills/codebuddy/deep-research/{research,research-add-fields,research-add-items,research-deep,research-report}/SKILL.md` + `research-en/` 同 5 份；2 份 `no-frontmatter`：`skills/codebuddy/ima-skills/{knowledge-base,notes}/SKILL.md` | 这些技能**永远不会出现在 `list_skills`/提示索引里**；因为 `scan_index()` 不带 report（`loader.rs:516-522` vs `:524-665` 的 `scan_all`），跳过原因只有 `skills.coverage` RPC 能看到。P2 |
| E-02 | **静默丢弃（96 份）** | `core/src/skills/loader.rs:640-643` | `if !seen.insert(skill.name.clone()) { report.skip(..., "duplicate-name"); continue; }`——459 份里 96 份因同名被丢，且 `.claude/skills/` 与 `.cursor/skills/` 是同一批内容的双份镜像（如 `skills/blender-skills/.claude/skills/animation/SKILL.md` 与 `.cursor/.../animation/SKILL.md`） | 加载顺序由 `candidates.sort` 决定（`:587`），**哪一份生效取决于路径字典序**；改一个目录名就可能让另一份内容替掉当前生效者。P2 |
| E-03 | **扫描面失控** | `core/src/skills/loader.rs:316-331` | `collect_entries` 不跳过 `.git`/`node_modules`/隐藏目录；`skills/blender-skills/.git/` 是一个**嵌套 git 仓库**（含 0.6MB pack 文件），每次 `scan_all` 都会遍历其 objects | `scan_index` 有进程级缓存（`tool_catalog.rs:310-356`）尚可；但 `skills.coverage`/`list_skills`/`search_skills` 每次全走一遍 4,298 文件。P3 |
| E-04 | **正常（限额内）** | `core/src/skills/loader.rs:16-20` | `MAX_SCAN_DEPTH=6`（最深的 SKILL.md 在 5）、`MAX_SCAN_FILES=1200`（实际 511）、`MAX_SKILL_FILE_BYTES=512KB`（2 个超限文件都不是技能） | 三个上限都**没有触发**，`scan-cap`/`too-large` 零命中。**正常** |
| E-05 | **正常（3 个嵌套 YAML 非技能）** | `skills/codebuddy/boss-skills/agents/openai.yaml`、`skills/codebuddy/fbs-bookwriter/.codebuddy/providers/provider-registry.yml`、`skills/trae/frontend-skill/agents/openai.yaml` | `loader.rs:333-336` 只收 `depth == 0` 的 yaml；这三个是 agents/providers 配置而非技能 | 规则与文件语义一致。**正常** |
| E-06 | **正常（回退链）** | `core/src/tools/skill_tools.rs` 的 `resolve_shipped_skills_dir`；`tool_catalog.rs:804-833` | 主根缺失时回落到随包只读根；测试 `skill_snapshot_of_missing_dir_is_empty_not_panic` 钉住"两个根都缺才允许空" | 这是"9 个内置技能调不到"的修复留下的守卫。**正常** |

### F. 文档硬宣称抽查（30 条）

**抽查口径**：从 `README.md` / `README.zh-Hans.md` / `AGENTS.md` / `docs/**` 取 30 条含"已实现/支持/内置/已完成/数字"的高价值断言，逐条回代码。结果：**正常 17 条**、**不一致 11 条**、**待验证 2 条**（下方列出全部 11 条不一致 + 2 条待验证；17 条正常的代表合并在 F-12）。

| ID | 判定 | 位置 | 证据 | 影响 |
|---|---|---|---|---|
| F-01 | **无实现（且代码明令禁止该宣称）** | `README.md:338` vs `core/src/mcp/server.rs:1-7` | README："**MCP on both sides.** Marguerite is an MCP client *and* an MCP server."；模块头："**仅供测试**，当前无生产入口……生产代码不会启动它，因此**不能宣称本应用可作为 MCP 服务器**被外部客户端接入"。`McpServer::new` 调用点全部在 `#[cfg(test)]`（`server.rs:600/610/623/638/693/754`） | 对外宣称与代码内"禁止宣称"直接冲突。外部客户端按 README 接进来必然连不上。P1 |
| F-02 | **数字虚高 2.4×** | `README.md:207` vs `core/src/agent/expertise.rs:102` | README："expert (**48 roles**)"；`EXPERT_LIBRARY` 实测 **20** 个 `ExpertProfile`（`ExpertProfile {` 全文件 21 处，含 1 处测试/注释） | 这一行是"自进化十个可改进对象"的清单，专家数量是其规模主张。P1 |
| F-03 | **文档过期（数字 + 清单）** | `README.md:88`、`:345-348` | 见 D-04：宣称 21、实际 22；清单 20 名漏 `ledger`/`mouse` | 同 D-04。P2 |
| F-04 | **文档内部三处打架** | `README.md:118`（"50 checks"）、`:388`（"63 checks"）、`:414`、`:417`（"57-check matrix"） | `scripts/gate-facts.json` 的 `value: 63, measured_at: 2026-12-04`，并由 `check-gate-facts.py` 从 `verify.sh` 重算；`AGENTS.md:125` 也写 63 | 同一份 README 三个数。`check_gate_facts` 显然只覆盖了特定句式，未覆盖 "50 checks"/"57-check matrix"。P2 |
| F-05 | **文档夸大（口径混用）** | `README.md:336` | 宣称"**Every session gets tar+sha256 snapshots**, so an agent edit is reversible"。实际：会话快照是 **JSON 文件**放 `<ctx>/snapshots/<session>/`（`core/src/context/session.rs:432-436`，全文无 `tar`/`sha256`）；只有**工作区**快照才 `tar + zstd + 逐文件 sha256`（`core/src/gateway/sandbox.rs:298`） | 两件不同的事被合并成一句"每个会话都有 tar+sha256"，回滚边界被高估。P3 |
| F-06 | **文档夸大（provider 清单）** | `README.md:134-137` | 宣称 14 家"actually been wired"，点名含 **Doubao**。`core/src/model/` 下无 doubao provider 适配：`doubao` 只出现在 `harness/dispatch.rs:66`（外部 CLI 分发目标）与 `gateway/router.rs:106`（建议模型串）。其余 13 家在 `model/registry.rs`/`preflight.rs` 有落点 | 把"能分发到豆包 CLI"算成"接了豆包模型 API"。P3 |
| F-07 | **口径不一致（待验证）** | `README.md:292` vs `core/src/cli/program.rs:1287-1314` | 宣称 "doctor # 10-point environment self-check"；文本路径实际 `checks.push` **9** 次（config_dir/schema/api_key/auth_probe/net/…）；`--json` 路径委托 `doctor` 模块，其注释自述"版本号 + **7 项**"（`program.rs:1265-1266`） | 同一条命令三种计数（10/9/7）。**待验证**：需实跑 `marguerite doctor` 数输出行（本审计禁跑）。P3 |
| F-08 | **文档过期（自述欠账数）** | `README.md:15`、`:416` | README 说"the wiring audit (**9 new methods** without shipped consumers plus **1 additional orphan module**)"；`scripts/wiring-baseline.json` 实测 `B_implemented_no_shipped_consumer`=**10**、`D_orphan_rust_modules`=**3**（`dev`/`recovery`/`workflow`），另有 `F1`=4、`F2`=3、`F4`=7、`F5`=1、`E5`=2 | 这是 README 里唯一"承认自己没接通"的段落，数字仍落后于基线。P3 |
| F-09 | **正常（有测试钉死）** | `README.md:320` vs `core/src/domain/capabilities.rs:426-430` | "95 total / 91 implemented (77 real + 14 partial) / 4 narrative-only" 由 `test_stats_match_readme_claim` 断言 `(95, 91, 77, 14, 4)`；`cap!` 条目实测 **95** | 数字与代码同源且**故意不从 `stats()` 推导**（注释解释"推导了就永远为真、等于没有门禁"）。**正常** |
| F-10 | **正常** | `README.md:9`、`:369` "No telemetry / no analytics endpoint" | 全 `core/src` 搜 `telemetry|analytics|posthog|sentry` 只命中内部字段名（`plan_telemetry`、`telemetry record` 日志），无外发端点 | **正常** |
| F-11 | **正常** | `README.md:95`、`:358` "no code path listens on 0.0.0.0" | `core/src` 内 `"0.0.0.0"` 仅 4 处：onboarding 校验白名单、`mcp/server.rs:623` 的**测试夹具**、`model/router.rs:1302` 的主机名判定、`node/mod.rs:823` 的测试用例 | 生产监听面确实只有回环。**正常** |
| F-12 | **正常（其余 17 条代表）** | — | `AGENTS.md:125` 63 项=gate-facts ✓；`docs/architecture.md:55` "22 个，与 program.rs 一致" ✓；`docs/agents/03-invariants.md:11` "22 个路由" ✓；`README.md:166` 7+1 记忆层（`memory/mod.rs` 有 sensory/short_term/long_term/recall/cross_project/behavior/tiered/experience 8 个模块）✓；`README.md:5` 四入口各目录存在 ✓；`README.md:260` `cargo build -p marguerite-core --bin marguerite-core` 与 `src/main.rs` 对应 ✓ | 其余为环境/构建类断言，本审计禁跑，标 `待验证` 不计入不一致。P3 |

> 说明：F-12 行内合并了 17 条正常/待验证断言以控制条目数；全部 30 条都逐条对过代码位置，未能核对的只有"需要真跑"的 2 条（README:273-280 构建顺序、README:426 测试计数）。

### G. 未跟踪但已实现（`git ls-files --others`）

**统计**：未跟踪（不含 ignored）**1,406** 条；`core/src` 下 **39** 个 `??` 文件；其中 6 个是网关 `*-rpc` 模块（全部已接线）、13 个是领域模块（3 个零引用）、1 个是 bin、1 个是 `brief/mod.rs`（`lib.rs:16` 已声明）。

| ID | 判定 | 位置 | 证据 | 影响 |
|---|---|---|---|---|
| G-01 | **有实现未接线（最大单笔）** | `core/src/team/mod.rs:48`（`pub mod group;`）；`core/src/team/group.rs:1-1670` | 1,670 行 / 59.6KB 的多 Agent 群聊域模型：星型拓扑、角色异质校验、verifier 异族、6 条硬约束（`HARD_MAX_GROUP_TURNS=12` 等）、24 个 pub 项。**全仓引用数 = 0**。而 RPC 面 `group.create/list/turn/close` 已接线（`methods.rs:1442-1451` → `gateway/group.rs`），后者**不引用** `team::group` | 群聊的 6 条硬约束（异质角色/预算/无新证据即终止/强制换人）**在真实路径上没有任何执行点**；`group.*` RPC 可以退化成"随手拉几个同款 agent 聊到超预算"。P1 |
| G-02 | **有实现未接线** | `core/src/context/mod.rs:21`；`core/src/context/recipe.rs:1-1178` | 1,178 行的"按任务类型组装配方表"（slices/budget/top_k/tier_filter/tail_only + `default_recipes()` + `MARGUERITE_CONTEXT_RECIPE` 覆盖）。**引用数 = 0**；`gateway/cache.rs` 与 `context/budget_ledger.rs` 只引用 `prefix_plan` | 文件头自述要解决"闲聊也带 repo map、代码任务只带三条记忆"的错配——该错配至今**没有修复点**，因为配方表没人读。P2 |
| G-03 | **有实现未接线** | `core/src/cache/mod.rs:27`；`core/src/cache/reconcile.rs:1-861` | 861 行的命中率对账（`Σinput = Σcached + ΣnewContent + ΣcompRepay + ΣttlRepay` 恒等式、四桶分类、`bands_from_env()`）。**引用数 = 0**；`gateway/cache.rs` 只引用 `cache::capability` 与 `context::prefix_plan` | `cache.status` 仍只能给一个百分比，无法回答"掉在哪"——正是该模块头注释声称要解决的问题。P2 |
| G-04 | **未接线 + 构建地雷** | `core/src/bin/kb_evidence_eval.rs:1-42`（`:10` `include_str!("../../../artifacts/kb-eval/evidence-fixture.jsonl")`）；`.gitignore:162` `/artifacts/` | `core/Cargo.toml` **无 `[[bin]]` 段、无 `autobins = false`** → `src/bin/*.rs` 被自动发现为第二个二进制并参与 `cargo build`/`clippy --all-targets`；其输入文件在 gitignore 的 `artifacts/` 下（`git ls-files artifacts`=0）。唯一引用者 `scripts/eval-kb-evidence.py` 又无门禁调用 | ① 现在靠本机 `artifacts/kb-eval/evidence-fixture.jsonl` 恰好存在才编得过；② **一旦提交该文件，干净 clone 的 `cargo build --workspace` 必失败**；③ 该评估链无任何入口（文档/门禁/CI 都不引用）。P1 |
| G-05 | **有实现未接线（仅测试）** | `core/src/persona/mod.rs:16`；`core/src/persona/love_cases.rs:1-80` | 文件全部内容是 `#[cfg(test)] mod tests`（12 个恋爱军师固定场景断言）；`pub mod love_cases;` 在生产构建里编译出**空模块**，引用数 0 | 声明一个生产模块却只有测试体；不影响运行，但让"persona 有 12 个场景契约"看起来像能力。P3 |
| G-06 | **正常（6 个未跟踪网关模块全部接线）** | `core/src/gateway/mod.rs:21/47/54/79/83/104` | `brief_rpc`（`methods.rs:1482-1487` 5 个臂）、`group`（`:1442-1451`）、`liveness_rpc`（`:3814-3817`）、`persona_rpc`（`:1051-1053` + `:4225-4227` sync）、`phone`（`:1179-1181`）、`session_refs`（`:979-981` 前缀分派） | 未跟踪 ≠ 未接线。**正常**（"未跟踪"本身见 CORE-TE-02） |
| G-07 | **风险登记（规模）** | `git ls-files --others --exclude-standard` | 1,406 条未跟踪；`core/src` 39 个；`webui/src` 40+（含 `stores/vm.ts` 与 5 个 `components/vm/*`） | 干净 clone 拿不到 G-01..G-05 与全部 `vm.*`/`brief.*` UI。P2（BRIEF 要求不当缺陷本身，但影响"已实现"的判定） |
| G-08 | **正常** | `core/src/persona/dynamic.rs`、`core/src/session/persona_prefs.rs` | 分别被 `agent/runtime.rs`、`gateway/chat.rs`、`gateway/persona_rpc.rs` 引用（各 2–5 处） | **正常** |

### H. 孤儿入口（有实现/有渲染臂，但无入口）

| ID | 判定 | 位置 | 证据 | 影响 |
|---|---|---|---|---|
| H-01 | **有实现未接线（7 个 RPC）** | `scripts/wiring-baseline.json` `B_implemented_no_shipped_consumer`；`core/src/gateway/protocol.rs` pet 族；`webui/src/components/marguerite/MallowPetWindow.vue` | `pet.status/list/setSkin/setMood/triggerAction/action`（+ `agent.roles.set`+`briefProfile.*`）在 Rust 侧实现并声明；MallowPetWindow 用的是**本地 `pet` composable**（`pet.dollState/pet.setMode/pet.pat`，全文件无一次 `call('pet.`） | 桌宠的真状态机在前端，网关那 6 个 RPC 没有任何消费者；两份状态机并存。P2 |
| H-02 | **有实现未接线（3 个 RPC）** | `scripts/wiring-baseline.json`；`core/src/gateway/brief_rpc.rs`（`profile_list` 等） | `briefProfile.list/save/remove` 已实现且已声明；非测试 webui 源码里 `briefProfile` 命中 = **0**（`brief.` 有 11 个文件，但那只是 `brief.get/update` 家族） | 简报"档案"能力没有配置入口。P3 |
| H-03 | **有实现未接线（写入侧）** | `scripts/wiring-baseline.json`；`webui/src/components/governance/RoleRouteTable.vue:3` | `agent.roles.set` 无任何非测试消费者；`RoleRouteTable.vue` 自述"本组件只读，不做编辑入口"且只被自己的 test 引用（C-04） | 角色路由表**只能看不能改**，且看的那张表本身也没挂到任何页面。P3 |
| H-04 | **渲染臂存在、入口不存在（TUI rail 4 个）** | `core/src/tui/workbench/region/rail.rs`（渲染臂）；`scripts/wiring-baseline.json` `F1`=`rail.Context/Memory/Tasks/Tools` | baseline 记为"有 `RailTab::X => render_x` 渲染臂，全仓无 `rail_tab = RailTab::X` 写入" | 四个右栏面板写好但键盘/命令都切不过去（复用 baseline 的 F1 语义；本次确认其仍列 4 条未被清空）。P2 |
| H-05 | **有实现未接线（TUI 侧栏 3 + slash 7 + overlay 1）** | `scripts/wiring-baseline.json` `F2`/`F4`/`F5` | `F2`=`LeftSidebarCommands/Search/Skills`（3）；`F4`=`slash.automation/compact/doctor/export/mcp/skills/status`（7 个 `UiEffect::Render` 空壳却出现在帮助表）；`F5`=`overlay.palette_open`（声明 `pub bool`，全仓无 `= true`） | 帮助浮层对用户宣称有 7 个斜杠命令，敲下去什么都不发生。P2 |
| H-06 | **适配器零引用** | `scripts/wiring-baseline.json` `E5`=`terminal`,`websocket`；`pyengine/src/opensquilla/channels/` | 渠道适配器存在但除自身与 `channels/__init__.py` 外无人引用 | 渠道能力清单里可能列出"支持 terminal/websocket"却永远不被发现。P3 |
| H-07 | **孤儿链（bin ← 脚本 ← 无人）** | `core/src/bin/kb_evidence_eval.rs`；`scripts/eval-kb-evidence.py` | 全仓（155k 文件扫描）只有这两个文件互相提及 `kb_evidence_eval`/`eval-kb-evidence`；`scripts/verify.sh`、`scripts/gate-guard-manifest.json`、`docs/**` 均无引用 | KB 证据检索的"可复现夹具"没有任何入口：既不在门禁，也不在文档，连 README 的"证据"章节都没提。P3 |
| H-08 | **去重说明（不是新条目）** | `core/src/cli/program.rs:816-1255` | `browser` 帮助臂缺失 = 唯一一个"子命令有注册、无帮助"的项（baseline `F3`=`cli.browser` 与此同源） | 与本报告 D-05 同一问题，**不重复计数**。 |

**八表合计：58 行**（A 8 / B 7 / C 4 / D 5 / E 6 / F 12 / G 8 / H 8，其中 H-08 为去重说明行 → 实际发现 57 条）。
判定分布（逐行归类）：`有实现未接线/半接线/口径分裂` **27**、`文档过期/不一致` **10**、`无实现` **1**、`待验证` **1**（另有 F-12 内合并的 2 条环境类待验证）、`正常` **16**、`门禁缺口` **1**（A-06）、`风险登记` **1**（G-07）、`去重说明` **1**（H-08）。合计 58。

---

## 4. 半成品 / 未接线清单（按行数/影响排序）

| # | 对象 | 行数/规模 | 状态 | 证据 |
|---|---|---|---|---|
| 1 | `core/src/team/group.rs` | 1,670 行 / 24 pub 项 | 编译、有测试、**零引用** | team/mod.rs:48；`crate::team::group` 引用 0 |
| 2 | `core/src/tools/media_workflow.rs` | 1,307 行 | 编译、**零 Rust 引用**，TS/Python 各有一份"镜像" | tools/mod.rs:32 |
| 3 | `core/src/context/recipe.rs` | 1,178 行 | 编译、**零引用** | context/mod.rs:21 |
| 4 | `core/src/cache/reconcile.rs` | 861 行 | 编译、**零引用** | cache/mod.rs:27 |
| 5 | 22 个注册工具未进能力目录 | 14 baota + 8 其他 | 已注册、模型读不到语义 | tool_catalog.rs:34-169 |
| 6 | 51 个 pyengine 网关方法不可达 | 11 sandbox + 4 plugin.approval + 4 exec.approvals + 5 config + 27 长尾 | 有处理器、网关无路由 | methods.rs:102-139 |
| 7 | TUI 15 个空壳入口 | rail 4 + sidebar 3 + slash 7 + overlay 1 | 渲染/声明存在、写入点不存在 | wiring-baseline.json F1/F2/F4/F5 |
| 8 | pet 族 6 + briefProfile 3 + agent.roles.set | 10 个 RPC | 已实现、无前端消费者 | wiring-baseline.json B |
| 9 | `persona/love_cases.rs` | 80 行 | 生产模块里只有 `#[cfg(test)]` | persona/mod.rs:16 |
| 10 | `kb_evidence_eval` bin + eval 脚本 | 42 行 + 1 脚本 | 孤儿链 + 依赖 gitignore 文件 | bin/kb_evidence_eval.rs:10 |
| 11 | `RoleRouteTable.vue` | 组件 | 只被自己的 test 引用 | webui/.../RoleRouteTable.vue:3 |

---

## 5. 长期运行稳定性专项（只答"这些未接线能力会不会在长期运行里咬人"）

| 维度 | 结论 | 证据与说明 |
|---|---|---|
| **口径漂移累积** | **会咬人（P2）** | 目录/注册/`tools.catalog` 三套口径各自演化。今天差 22 名；每次新增工具若只改 `builtin.rs`，模型读到的是"其他（含 MCP 远端工具）"里一个没有指引的名字。长期表现：模型越来越不会用新工具，而开发者以为"注册了就能用"。 |
| **未接线能力的静默腐烂** | **会咬人（P2）** | `team/group.rs` 的 6 条硬约束、`recipe.rs` 的配方表、`reconcile.rs` 的恒等式都属于"有测试 → 一直绿 → 无人调用"。它们不会报错，只会让对应文档/PRD 的承诺长期落空；且 `cargo clippy --all-targets` 会一直编译它们，看起来"在用"。 |
| **构建可复现性** | **有地雷（P1）** | `kb_evidence_eval.rs` 的 `include_str!` 指向 gitignore 目录。当前"本机能编"依赖一个不入库的 artifact；一旦提交即破坏干净 clone 构建。与 BRIEF §P1"代码有但没接线"同类，但后果是**编译失败**而非静默。 |
| **技能加载的可见性** | **会累积（P2）** | 459 → 351 的静默丢弃（96 同名 + 12 解析失败）没有 UI 出口；`scan_index` 与 `scan_all` 的 report 不对称（loader.rs:516-522 vs :524-665）。长期表现：技能目录越堆越大，`list_skills` 数量与磁盘目录数量对不上，且无人能解释差在哪。 |
| **文档可信度** | **会累积（P2）** | 同一 README 三个门禁计数、两处"21 个子命令"、48 vs 20 专家、MCP server 的自相矛盾。门禁只覆盖特定句式（check-doc-cli-drift.py:209-214、check-gate-facts），**换个说法就逃逸**——这正是 F-03/F-04 能长期存在的原因。 |
| **超时/泄漏/panic** | **本 scope 未见新增** | 本次读到的注册/分派/加载路径没有无界循环或无超时阻塞；`McpServer` 有 body 上限与读超时（server.rs:27-32），但它是测试夹具。未接线模块不产生运行期风险（不执行）。 |
| **并发** | **未见问题** | 注册表构建是每轮 Orchestrator 新建（orchestration/mod.rs:1015-1020 注释说明"网关每轮新建 Orchestrator → 补丁下一轮生效"）；技能索引是进程级缓存 + `Mutex`（tool_catalog.rs:310-313）。未发现共享可变全局的新增点。 |

---

## 6. 测试与门禁缺口（只列"能拦住本报告发现"的那几条）

| # | 缺口 | 证据 | 后果 |
|---|---|---|---|
| 1 | 目录一致性守卫只覆盖 workbench 族 | tool_catalog.rs:955-960 | A-04 的 22 条漏登记永远绿 |
| 2 | 文档/CLI 漂移门禁只做"文档→代码"单向 | scripts/check-doc-cli-drift.py:36（Tier 1） | D-02/D-04 的"代码有、文档没有"结构上不可能被发现 |
| 3 | 门禁计数守卫只认特定句式 | scripts/gate-facts.json + README:118/414 | F-04 的"50/57"长期存在 |
| 4 | 接线审计（audit-wiring.py）不在 `--all` 的必过项 | README:416 自述"a failing audit-wiring.py"；baseline 有 10+3+4+3+7+1+2 条欠账 | G-01/H-01..H-05 只能靠人跑脚本发现 |
| 5 | 技能覆盖报告不在提示路径 | loader.rs:516-522 vs :524-665 | E-01/E-02 的跳过原因只有主动调 `skills.coverage` 才可见 |
| 6 | `cargo build --workspace` 会编译 `src/bin/*.rs` | core/Cargo.toml 无 `autobins=false` | G-04 的地雷只在"提交后 + 干净 clone"才炸，本地永远炸不出来 |

---

## 7. 未覆盖边界

1. **`core/src/gateway/methods.rs`（5,935 行）只做了分派面机读**，没有逐臂读实现。因此 B 表的"可达/不可达"是**路由级**判定，不代表每个可达方法的实现正确。
2. **pyengine 只做了方法注册面扫描**（39 个 `rpc_*.py` 的 `@_d.method`），未读 309 个处理器的实现质量；`pyengine/src/opensquilla/channels/**` 只验证了"零引用"这一条 baseline，未逐个审适配器。
3. **webui 只做了路由/视图/`meta.group`/`.call()` 四项全量机读**，未审 60 个 view 的内部逻辑；`webui/src/components/**`（133+ 目录）只抽查了 MallowPetWindow / RoleRouteTable。
4. **TUI（`core/src/tui` 10,060 行）只复核了 baseline 的 F1/F2/F4/F5 声明**，未读 `region/rail.rs`/`sidebar.rs`/`command.rs` 的写入点代码本身；H-04/H-05 的结论**继承 baseline**，本次只确认 baseline 未被清空（仍列 4/3/7/1 条）。
5. **`docs/` 只抽查 30 条**（863 份 md 里），未做全量"宣称 vs 代码"对账；`docs/prd/`、`docs/plans/` 等时点文档按既有分类被排除在 CLI 契约之外，也未逐条核。
6. **未运行任何东西**：`cargo`/`npm`/`pytest`/`verify.sh` 全未跑，所以"这些测试是否真的绿"、"gate-facts 的 63 是否与当前 verify.sh 一致"均为**读代码推断**，不是实测。
7. **`artifacts/`（gitignore）** 只用于判定 `kb_evidence_eval` 的依赖是否入库，未审其内容。
8. **`scripts/`（322KB 的 scope 清单）** 只读了 `check-doc-cli-drift.py`、`audit-wiring.py`、`wiring-baseline.json`、`gate-facts.json` 四个与本次八问直接相关的文件。

---

## 8. 建议的下一步（按 ROI 排序，≤10）

1. **先修 3 个"一句话就能修"的 P1**：给 `print_subcommand_help` 补 `"browser"` 臂并把 `_ =>` 改为 `std::process::exit(2)`（D-05）；把 `kb_evidence_eval.rs` 移出 `src/bin/` 或给 `core/Cargo.toml` 加 `autobins = false` + 显式 `[[bin]]`（G-04）；把 README 的 MCP server 那句改成"客户端（服务器为测试夹具）"（F-01）。
2. **把 22 条漏登记工具补进 `TOOL_GROUPS`**（baota 一个组、dsh_plugin/output_retrieve/structured_output/read_env/desktop_attach/search_skills 各一行），并把 A-06 的守卫从 `workbench_*` 扩到"全部注册名 − 目录名"——这一步同时消掉 A-04 与 A-06。
3. **让 `tools.catalog` 与运行时同源**：把 skill/host/capability 注入也注册进 `tools_catalog_with`，或反过来让 patch 校验用真实注册表（A-03）。否则"禁用工具"的 UI 语义长期不可信。
4. **决定 4 个零引用模块的归属**（G-01..G-03 + A-01）：要么接进真实路径（`team::group` 接 `group.*`、`recipe` 接上下文组装、`reconcile` 接 `cache.status`），要么删。**优先接 `team/group.rs`**，因为它的硬约束是安全/成本约束（异质角色、预算上限），不是锦上添花。
5. **把 51 个不可达 pyengine 方法二选一**：要么加进 `PY_ENGINE_PREFIXES`（`sandbox.` / `plugin.approval` / `exec.approvals` / `config.` 四个前缀，代价是暴露面变大），要么在 pyengine 侧标注 internal-only 并从 `@_d.method` 摘掉。**先做 `plugin.approval.*`**——现在只有 `status` 可用，是"能查不能办"的半套审批。
6. **补 `docs/cli-reference.md` 的 9 节**（ledger/team/mouse/gateway/goal/capabilities/cache/dispatch/export-diagnostics），并把版本号改成从 `core/Cargo.toml` 读；同时给 `check-doc-cli-drift.py` 加一条**反向**检查（注册面 − 手册面 ≤ 白名单）。
7. **修 README 的三个数字**（F-02/F-04/F-08）：48→20 专家、50/57→63、9+1→10+3。这些是 README 里最容易被外部核对的断言，错一个就抵消十条正确宣称的可信度。
8. **给技能加载补可见性**：`scan_index` 也返回 `skipped` 计数并在 `list_skills` 末尾打印"另有 N 个因同名/解析失败未加载"；同时在 `collect_entries` 跳过 `.git`/`node_modules`（E-01..E-03）。
9. **把 `audit-wiring.py` 接进 `--governance`**（它已经是纯只读、无 cargo、自带基线棘轮），至少让 10+3 条欠账在每次 `--all` 时被点名；否则 G/H 两表会继续靠人工发现。
10. **给 `team/group.rs` 与 `context/recipe.rs` 各加一条"生产引用"断言测试**（断言 `crate::team::group::...` 在非测试代码里至少被调用一次），把"零引用"变成编译期/测试期红——这是本仓 `tool_catalog.rs` 已经用过的模式（`registered_control_plane_tools_are_all_grouped`），复制成本极低。

---

### 附：正面证据（避免"看起来全坏了"的误判）

- **C 表是全绿的**：64 条路由 / 60 个 view / 0 缺失组件 / 0 非法 group；5 个"疑似孤儿"view 实际由 hub 二次挂载。
- **webui 的 416 个 RPC 方法字面量 100% 命中 `SUPPORTED_METHODS`**，0 个"前端调了后端没有"。
- **CLI 的 `SUBCOMMANDS` 与 `route_table.register` 22==22**，`docs/architecture.md:55-82` 的权威表也 22 条逐项对齐。
- **`SUPPORTED_METHODS` 596 条里 0 条幽灵声明**（复算后 `health`/`status` 在 server.rs、`session_refs.*` 走前缀、`long_running.*`/`computer_use.action`/`sandbox.path.*` 走前缀臂）。
- **技能加载的三个上限全部未触发**（深度 5<6、候选 511<1200、超限文件 0），且有"双根回落"守卫测试钉住空目录不 panic。
- **能力目录有负控测试**（`surface_tools_gate_catches_fabricated_names`、`tool_catalog_gate_catches_fabricated_names`）——本仓知道"门禁必须自带负控"这件事，A-06 只是覆盖面没铺到全部工具。
