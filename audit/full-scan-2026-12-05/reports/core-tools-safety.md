# core-tools-safety 审计报告

> 范围：core/src/{tools,sandbox,guard,security,terminal,browser,vision,automation,devices,rbac,credentials,vault,codeintel,desktop_automation}（172 个文件）
> 快照：2026-12-05 06:1x–08:xx（America/Los_Angeles），HEAD 55c28b78，分支 muse-bridge
> 性质：**只读审计**。未运行任何 cargo / npm / pytest / verify.sh / 构建；未修改仓库内任何文件；未 kill 任何进程；唯一写入是本报告。
> 说明：为了在生成链路里避免转义歧义，本报告不使用 Markdown 行内代码反引号；所有路径:行号、标识符均按原样书写。

## 1. 范围与方法

### 1.1 规模

| 项 | 数值 |
|---|---|
| scope 文件数 | **172**（清单 audit/full-scan-2026-12-05/scopes/core-tools-safety.txt，逐行比对：0 缺失） |
| 总行数 | **103,664**（Get-Content -Raw 原始换行统计；Measure-Object -Line 口径为 96,572，差额是空行，两口径都记录在此） |
| 含内嵌 #[cfg(test)] 的文件 | 141 / 172 |
| 含 Command::new / std::process / tokio::process 的文件 | 59 / 172 |
| 含 unsafe 的文件 | 12（security/win_spawn.rs 84 处、desktop_automation/windows_uia.rs 17、windows.rs 13） |
| 未提交改动（scope 内） | **2 个文件**：core/src/tools/media_workflow.rs（+635/−29）、core/src/rbac/policy.rs（+5）；scope 内无 untracked 文件 |

### 1.2 覆盖档位（诚实口径）

| 档位 | 数量 | 含义 |
|---|---|---|
| **deep** | **24** | 完整读了主逻辑（含错误路径）；本报告 P0/P1 结论几乎全部来自这一档 |
| **medium** | **17** | 读了接口/结构/关键段，或用定向 grep 验证了某个具体行为 |
| **scan-only** | **131** | 仅机器扫描（行数、stub 标记、unwrap/panic 密度、是否 spawn 进程）+ 目录级判断。**不等于"已逐文件审计"** |
| 未读 | 0 | 所有 172 个文件都存在且至少被统计；"scan-only"是深度不足，不是"没读到" |

- deep(24)：tools/builtin.rs、tools/mod.rs、tools/builtin/{web,fs,file_ops,browser}.rs、tools/fs_path.rs、security/{exec,command_guard,ssrf_guard,mod,preflight,scanner_l3}.rs、sandbox/{policy,job}.rs、terminal/pty.rs、browser/mod.rs、desktop_automation/recorder.rs、vault/{mod,derive}.rs、rbac/{policy,mod}.rs、guard/approval_policy.rs、automation/long_running.rs
- medium(17)：tools/{terminal,trash,reliability,file_change,media_edit,media_workflow,layered,ooxml,cli_anything}.rs、tools/builtin/helpers.rs、sandbox/{provider,policy_store,docker}.rs、credentials/mod.rs、guard/{gateway,trust}.rs、vision/client.rs
- scan-only(131)：其余（含 tools/computer_use.rs 3,062 行、tools/media.rs 2,132、tools/reliability.rs 4,265、sandbox/runtime.rs 1,185、security/win_spawn.rs 1,879、desktop_automation/uia_driver.rs 1,635、automation/audit.rs 1,027、codeintel/reuse.rs 1,409 等）

### 1.3 手法

- read：对上表 deep/medium 文件按行号读源码；长文件读关键段（如 security/exec.rs 1–1400、guard/approval_policy.rs 1–1180、tools/terminal.rs 660–1320）。
- git grep -n/-c：跨 14 个目录做定向检索（panic!、unwrap、expect、Command::new、NOT_IMPLEMENTED、kill_tree、egress_guard、walk_files 等）。**只搜 tracked 文件**；scope 内 172 个文件全部 tracked（git status --porcelain 只有 2 条 " M"），故检索面完整。
- git status --porcelain -- <scope> / git diff --stat：未提交改动规模与半成品判断（只读）。
- 调用链核对：对"注册了但没实现 / 实现了但没注册 / 文档宣称但代码没有"三类，一律用 git grep 反查调用方，零调用才写"死亡/未接线"。
- 机器特征扫描（内联脚本，未落盘到仓库）：每文件行数 + #[cfg(test)] + panic!( 数 + .unwrap()/.expect( 数 + 进程创建 + unsafe + stub 标记。
- 未使用 codegraph（本会话未建索引；建索引需写入工作区，且对"零调用方"判定的价值不高于直接 git grep）。

## 2. 结论摘要（10 条，按严重度）

1. **P0 — find_files/grep/codebase_search 的文件遍历跟随符号链接，且无深度/数量上限**：工作区里一个 link -> . 就能让递归无限展开，栈溢出直接杀掉整个引擎进程（栈溢出不可捕获）；同时符号链接可把扫描带到工作区之外（读走任意文件内容）。
2. **P0 — 交互终端 terminal(action=input) 把整行原样写入 PTY，完全没有 L1/L2/L3 任何一层护栏**，而工具描述明写"写入的每一行都要过 L1/L2/L3"。审批规则里"破坏性命令"只匹配 command|cmd|code 三个参数名，终端的 data 不在其中，而 terminal 本身在 allow 表 —— 结果是 rm -rf / del /s /q 经此路径**零审批且零拦截**通过。
3. **P1 — sandbox 策略链是幻象**：sandbox/policy.rs 与 sandbox/policy_store.rs 反复声明"由 security::exec_policy 在每次 exec_with 前判定边界"，但**该模块根本不存在**（core/src/security/ 下无此文件、security/mod.rs 未声明）。UI 的 customDenyWritePaths / blockAllNetwork / disabledRuntimes / requireApprovalPrefixes 与 OS 级沙箱（Landlock/Seatbelt）在执行链上没有任何落点。
4. **P1 — 命令执行的"成功路径"会把管道读取挂死**：子进程退出后先 tree.disarm() 再无超时地等 stdout/stderr 读到 EOF；cmd /C start /B node app.js 这类"孙进程继承管道"的常见写法会让工具挂到外层 30s 超时，报"超时"却**已解除杀树武装**，留下孤儿进程。
5. **P1 — 文件工具在 async 函数里直接同步读盘且无大小上限**：read_file / grep / codebase_search 把整文件 read_to_string 进内存（GB 级日志即 OOM），同步 IO 又让 tokio::time::timeout 形成的工具超时失去抢占能力。
6. **P1 — 写文件非原子，且 edit_file 是"读-改-写"**：无 temp+rename、无 fsync、无并发冲突检测；崩溃/断电可得到空文件，用户编辑器与 Agent 同时改同一文件时后写覆盖前写（版本快照是 let _ = 尽力而为，失败即无兜底）。
7. **P1 — delete_file_permanent 缺"不得删除工作区根"校验**：回收站路径（trash.rs）有这条硬校验，永久删除路径没有；path="." 会 remove_dir_all 掉整个工作区且不可恢复。
8. **P1 — 长任务重启后无法续跑**：加载时把所有 Running 一律改 Interrupted，而 resume 只接受 Paused、unfinished() 又不含 Interrupted —— "7×24 / 跨会话续跑"在真实重启场景下不成立。
9. **P1 — 两个 PRD 模块全仓零执行路径**：tools/media_workflow.rs（含 **+635 行未提交**的 next_plan/take_failure_action/resume_actions）与 tools/layered.rs 在 Rust 侧无任何调用方（前者只有前端 TS 镜像在注释里点名）。这是"做了、测了、没接线"的典型。
10. **P2 — 一批只增不减的落盘面**：回收站无配额/保留期、桌面审计快照无轮转且列表每次全目录解析、长任务每次状态变更全表重写（含全部 checkpoints）、浏览器空闲会话无后台回收（只在下次调用工具时才清理）。

## 3. 发现清单

> 29 条，按 P0 > P1 > P2 > P3 排序；同一条不在多处重复计数。
> 证据格式 路径:行号（相对仓库根；行号取自当前工作树，即含未提交改动后的内容）。

| ID | 严重度 | 类别 | 位置 | 证据 | 对长期运行的影响 | 建议修复 |
|---|---|---|---|---|---|---|
| CORE-RT-01 | P0 | 崩溃/越界 | core/src/tools/builtin/helpers.rs:133-151 | walk_files 用 p.is_dir()（**跟随符号链接**）递归，无 symlink_metadata、无深度上限、无文件数上限；调用方 core/src/tools/builtin/fs.rs:324（find_files）、:407（grep）、:473（codebase_search）。对照：core/src/tools/file_change.rs:565-582 用 entry.file_type()（不跟随）+ SNAPSHOT_MAX_DEPTH=8 + SNAPSHOT_MAX_FILES=20000 | 工作区存在目录符号链接环（ln -s . loop、Windows junction）→ 无限递归 → 栈溢出 abort，长驻网关/CLI 直接死；符号链接指向根外 → 扫描/读取工作区之外的文件（配合 grep 把内容回给模型） | 改 entry.file_type() 判定、跳过 is_symlink()；补 MAX_DEPTH/MAX_FILES（与 file_change 同口径）；加一条"工作区内 link -> ."的回归用例 |
| CORE-RT-02 | P0 | 审批绕过/注入 | core/src/tools/terminal.rs:718-735、:1181、:1090 | terminal_input 直接把 params["data"] 交给 session.write(data)，**没有** CommandGuard / Preflight 调用；工具描述 :1090"写入的每一行都要过 L1/L2/L3 分层护栏"与 :1013"必须过 L1/L2/L3 护栏"是**事实相反**的宣称。旁路同源：core/src/gateway/methods.rs:1263-1264（RPC 也直连）。审批层：core/src/guard/approval_policy.rs:987-995 破坏性命令只匹配 command|cmd|code，终端的参数名是 data；:783-800 把 terminal 放进 **Allow** 表 | 模型可绕开所有命令护栏与"破坏性命令需确认"的规则执行任意命令（rm -rf、del /s /q，以及参数层同样匹配不到 data 的关机/分区类）；护栏与审批的可信度整体归零 | 在 terminal_input（而非只在一处工具层）统一过 CommandGuard::check + PREFLIGHT.check_exec_multi；给审批参数层补 data/input 键；把该测试从"函数名存在"改成"未带护栏的输入必然被拒"（见 §6） |
| CORE-RT-03 | P1 | 幻象防护/未接线 | core/src/sandbox/policy.rs:21-27、:255-257、:268；core/src/sandbox/policy_store.rs:16-18 | 两处文档都称"由 security::exec_policy 在每次 exec_with 前判定实际边界 / install_from_store 安装进执行链"；实测 core/src/security/ 下**无 exec_policy.rs**，core/src/security/mod.rs:11-21 的模块表也没有它，git grep exec_policy 命中全部是注释。exec_with 实际只做 guard.check（core/src/security/exec.rs:141-144、:173-174）。os_sandbox::apply_for_current_platform 除自身测试外零调用 | UI 上的"禁止写入路径 / 阻断全部网络 / 禁用运行时 / 需审批前缀"在执行层完全不生效；声称的"四层沙箱策略"只有 CommandGuard 一层是真的。运营方按开关配置安全边界会得到虚假安全感 | 要么实现 security::exec_policy（在 exec_direct_with_mode spawn 前判定 roots/deny_write/prefix/runtime）并接线，要么把 UI 开关与文档降级为"未实现"；补一条"配置 deny 路径后 exec 必被拒"的端到端用例 |
| CORE-RT-04 | P1 | 挂死/泄漏 | core/src/security/exec.rs:357-365、:385 | 成功分支：spawned.wait() 返回后立刻 tree.disarm()（:359），随后 out_task.await / err_task.await（:360-365）**没有任何超时**。子进程退出但孙进程继承管道时读到 EOF 前一直阻塞；外层 tokio::time::timeout（core/src/agent/tool_cycle.rs:1153）到点 drop future，此时守卫已解除武装 → 不杀树 | shell_exec("start /B node app.js") 这类命令：每次都要等满 30s 才返回"超时"，而 node 继续在后台跑（伪超时 + 孤儿进程），反复调用会累积后台进程 | 读完管道也套超时（例如剩余预算）；disarm 移到两个读任务都收完之后；超时分支里先杀树再收尸；补一条"孙进程持管道"的用例 |
| CORE-RT-05 | P1 | 无界内存/超时失效 | core/src/tools/builtin/fs.rs:134-139、:427、:487 | read_file：std::fs::read_to_string(&abs) 整文件读入后才 lines().take(limit)，无大小上限；grep / codebase_search 对每个文件同样整体 read_to_string。三者都在 async fn 内直接同步 IO，而工具超时是 tokio::time::timeout（core/src/agent/tool_cycle.rs:1153），对阻塞在同步 IO 的 task 无法抢占 | 一个 2GB 日志（或网络盘挂死）就能让引擎 OOM / 卡死整个 worker；limit 参数给人的"只读 N 行"错觉与实际内存占用无关 | 读前 metadata().len() 设上限（如 8MB）+ 流式按行读；同步 IO 移入 spawn_blocking；错误文案提示用 grep / count_lines 替代 |
| CORE-RT-06 | P1 | 数据损坏 | core/src/tools/builtin/fs.rs:192、:247-251、:543-552 | write_file 用 std::fs::write（create-truncate 后写入，无 temp+rename、无 fsync）；edit_file 是 read_to_string → replace → fs::write 的读改写，无锁、无 mtime 校验、无冲突检测；版本快照 let _ = vm.snapshot_file(&abs)（:188-190、:540-542）失败被静默吞掉 | 断电/崩溃在 truncate 与写满之间 → 目标文件变空/半截；用户在前端编辑器里改同一文件、Agent 同时 edit_file → 后写整体覆盖前写（内容永久丢失，且"快照"可能没落盘） | 写临时文件 + rename + 可选 fsync；edit_file 读时记 (mtime,size,hash) 并在写前复核，不等则报冲突；快照失败要报错而不是 let _ = |
| CORE-RT-07 | P1 | 数据销毁 | core/src/tools/builtin/file_ops.rs:181-187 | delete_file_permanent 只过 L3 路径裁决（工作区根 starts_with 自身 → Allow），然后对目录直接 std::fs::remove_dir_all(&abs)。对照 core/src/tools/trash.rs:113-125：delete_file（回收站）显式拒绝"删除包含工作区根的路径"与"删除回收站自身" | delete_file_permanent(path=".") 一次调用抹掉整个项目且不可恢复；审批层是 Ask（交互需点一次确认），但只要该工具被自动化路径调用或用户误批即灾难 | 把 trash.rs 的两条硬校验上提到 file_ops 共享函数并在永久删除路径复用；拒绝 abs == root 或 root.starts_with(abs) |
| CORE-RT-08 | P1 | 恢复缺失 | core/src/automation/long_running.rs:555-569、:731-792、:439-441、:572-585 | restore_from_sqlite 末尾调 recover_unfinished_on_startup，把 Running 一律改 Interrupted（:557-569）；resume_from_checkpoint 要求 status == Paused（:439-441）；unfinished() 只包含 Pending/Running/Paused/Resumed（:572-585），排除 Interrupted。long_running.resume RPC（core/src/gateway/long_running.rs:59-71）只走这条路径 | 进程重启（升级、崩溃、断电）后所有在途长任务永久停在 Interrupted：既不在"未完成"列表里，也不能 resume，只能重新开一条 —— "跨会话续跑/7×24"名不副实 | 增加 Interrupted + 有 checkpoint → 允许 resume 的转移；或恢复时按心跳新鲜度区分 Paused/Interrupted；补"重启后 resume 成功"的用例 |
| CORE-RT-09 | P1 | 死代码/半成品 | core/src/tools/media_workflow.rs:1-26、core/src/tools/layered.rs:1-18 | git grep 全仓反查：media_workflow 在 Rust 侧 0 调用方（仅 core/src/tools/mod.rs:32 的 pub mod 声明 + 自身；webui/src/studio/mediaWorkflow.ts:4 只是"同一契约的 TS 镜像"注释）；layered / ArtifactTrio 全仓 0 引用。该文件当前有 **+635/−29 未提交改动**，新增 next_plan / take_failure_action / resume_actions 等"执行序"函数（git diff 摘要：pub fn next_runnable、pub fn take_failure_action、pub fn next_plan） | 2 千行"编排层"没有任何执行路径消费；契约在前端另有一份 TS 实现 → 两端会各自漂移；未提交的 +635 行属于典型"做一半没接线"，长期无人接就会腐烂 | 要么接一个网关 RPC/工具入口（唯一真源在 Rust），要么删除并让 TS 侧成为唯一实现；未提交部分先冻结在分支或回退 |
| CORE-RT-10 | P1 | 安全 fail-open | core/src/tools/builtin/web.rs:401 | guarded_http_client 的 reqwest::Client::builder()…build().unwrap_or_else(|_| reqwest::Client::new())：构造失败时静默退回**无 30s 超时、无逐跳 SSRF 复检**的裸 client（模块头 :377-384 正是为了修这两个洞） | TLS/后端初始化异常的环境里，SSRF 防护与超时同时失效，且无任何日志；攻击者用 302 到 169.254.169.254 即可绕过 | 构造失败必须返回错误（fail-closed），或至少在退回前 tracing::error! 并保留 timeout()；补单测注入构造失败 |
| CORE-RT-11 | P1 | 无界内存 | core/src/tools/builtin/utils.rs:25-38、core/src/tools/builtin/helpers.rs:154-168 | diff 工具把模型给的两段文本直接交给 diff_lines；后者建 vec![vec![0usize; m+1]; n+1]（O(n·m) usize），无任何长度上限 | 两段各 2 万行（约 1–2MB 输入）→ 4 亿个 usize ≈ 3.2GB → 进程 OOM/abort。工具在只读 allow 表里，模型一次误用即可打挂引擎 | 按行数上限拒绝（如各 5k 行）或改用 Myers/Hunt-Szymanski（O(ND)）；超限时降级为"只报首处差异" |
| CORE-RT-12 | P1 | 性能/长期运行 | core/src/tools/builtin/web.rs:158-159、:206-207；core/src/tools/file_change.rs:554-597 | 每条 shell_exec 前后各做一次**全工作区快照**（snapshot_all_roots → 逐根 snapshot_workspace，深度 8、上限 2 万文件），只为登记产物差分 | 大仓（数万文件）里每条命令固定多付两次全树 stat；cargo build 之类的命令本身几分钟，前后扫描再叠加数十秒；find_files 也全量遍历 | 差分改为"只扫命令 cwd + 常用产物目录"或按 mtime 窗口增量；给快照加"单次 ≤ N 文件则跳过差分"的快速路径 |
| CORE-RT-13 | P2 | 资源泄漏 | core/src/tools/builtin/browser.rs:14-28、:143；core/src/tools/builtin/web.rs:487 | purge_stale 只在 browser_tool 被调用时执行一次（:143）；模块头 web.rs:487 宣称"空闲 10 分钟自动回收，上限 8 个"。没有任何后台清理任务 | 用户/Agent 打开浏览器会话后不再调用 browser 工具 → Chromium 子进程 + WS + renderer 常驻内存直到进程退出；多个会话叠加可吃 GB 级内存 | 起一个低频（60s）后台清扫任务，或在会话 Drop/回合结束时显式 close；TTL 常量与文档对齐 |
| CORE-RT-14 | P2 | 并发串行化 | core/src/tools/builtin/browser.rs:142-192 | let mut guard = browser_sessions().lock().await; 之后**跨 await** 执行 open_page_for（起 Chromium，最多 ~15s）与 run_browser_action（CDP 每条命令 30s、vision_click 还要调视觉模型）；锁一直持有到函数返回 | 所有会话、所有子智能体的浏览器调用被全局串行化：一个卡住的 CDP 调用（30s×N）会阻塞全部浏览器动作；多 Agent 并发时表现为"浏览器工具随机卡住" | 锁只保护 HashMap 的取/存；把页面操作移到锁外（Arc<Mutex<PageSession>> 或每会话独立锁），并给单会话操作加总超时 |
| CORE-RT-15 | P2 | 无界增长 | core/src/tools/trash.rs:101-186 | 回收站条目只增不减：delete 只分配 ID、移动 payload、写 index；git grep quota/retention/prune/rotate 在 trash.rs 零命中；清空只能靠显式 empty_trash（core/src/tools/builtin/file_ops.rs:271-308，需 confirm=true） | Agent 每次"删除"都按原大小移动进 .marguerite/trash，长期运行后工作区里出现一个与源文件等大的影子目录，可把磁盘吃满（且这些文件在被 empty_trash 前会一直被 snapshot_workspace 遍历） | 加配额（如 2GB / 30 天）与 LRU 淘汰，超限时先删最旧条目并留痕；把 trash 目录加入 SNAPSHOT_SKIP_DIRS 与 walk_files 跳过表 |
| CORE-RT-16 | P2 | 无界增长/慢查询 | core/src/desktop_automation/recorder.rs:131-152、:156-174 | 每个写动作落一个 JSON（<ts>_<nanos>.json），无轮转、无配额、无压缩；list_snapshots 每次 RPC 把目录内所有 json 读入并解析后整体排序 | 长期自动化（桌面 RPA 每次点击一步）→ 目录里数万小文件；desktop.snapshots 的延迟随步数线性增长，最终一次列表调用要读几十 MB | 按月/会话分片 + 上限淘汰；列表只读最近 N 个（用文件名排序即可，不必解析全部 JSON） |
| CORE-RT-17 | P2 | 写放大/静默丢失 | core/src/automation/long_running.rs:693-728、:797-801 | persist 对 self.tasks.values() 全表 upsert，每行带 checkpoints_json（checkpoint_json(&t.checkpoints) 全量序列化，:721）；register/save_checkpoint/pause/complete/fail 每次变更都调 persist_quiet；persist_quiet 失败只 tracing::warn | 任务与检查点都不裁剪：单任务 7×24 跑下来 checkpoints 可达上千条，每次心跳/检查点都要重写全部任务的全部检查点 → O(总任务×总检查点) 的写放大；落库失败无补偿 → 重启后丢状态（与 CORE-RT-08 叠加） | 检查点增量写入（单独表，按 (task_id, seq) 追加）；只 upsert 变更行；对已完成任务与旧检查点做保留策略；失败要冒泡到 RPC 而非 warn |
| CORE-RT-18 | P2 | 凭据落盘 | core/src/vault/mod.rs:59-79、:114-126、:128-141；core/src/credentials/mod.rs:328-331 | vault.json 同时存 salt/iterations/verify 和**派生密钥本身**（key，base64 明文）。set_0600 在非 Unix 上是空实现（:136-139，let _ = path;），Windows 上该文件没有任何 ACL 收紧；credentials.json 用同一把 key 加密，且 Grant 载荷是**明文**（:122-124、:328-330 自述） | 任何能读到数据目录的进程/备份/同步盘都能拿到主密钥 → 再解出所有 API key；Windows 上连 0600 这层"心理安慰"都没有。对"单机个人使用"是可接受设计，对"长期运营/多用户"不成立 | 文档显式标注"等同混淆，非密钥托管"；Windows 用 icacls 收 ACL（或 DPAPI 保护 model.key）；Grant 载荷加密或明确"不得放敏感物" |
| CORE-RT-19 | P2 | 功能缺失（已诚实报错） | core/src/gateway/queue_rpc.rs:99-121；core/src/automation/task_queue.rs:272 | queue.start 明确返回 QUEUE_NO_EXECUTOR 并自述"TaskQueue::next_pending() 除自身测试外全仓零消费者"（git grep 证实：仅测试引用） | 队列只记账不执行：用户可以一直往队列里排任务，永远不会跑；队列本身无上限（未见 max 常量），长期运行会变成一份越来越长、永远不消化的人工待办清单 | 在 UI 上标注"仅记录，不执行"，或接一个真正消费 next_pending 的调度器；给队列加容量上限 |
| CORE-RT-20 | P2 | 陈旧读 | core/src/tools/builtin/fs.rs:45-53、:118、:121-131 | 去重指纹 = (mtime_nanos, len)；命中即返回 [FILE_UNCHANGED] 存根。文件被"同长度、同 mtime 刻度"改写（脚本按固定大小覆写、FAT/粗粒度时间戳、某些同步工具保留 mtime）时指纹不变 | 模型会拿到"内容没变"的存根，据此做出错误编辑（以为旧内容还在）→ 改错文件；force=true 是唯一出口，但模型不知道要传 | 指纹加入内容 hash（读一次的成本已经付了）或 inode/version；或对 edit_file 之后同一路径强制失效缓存 |
| CORE-RT-21 | P2 | 熔断失效 | core/src/tools/builtin/web.rs:20-54 | 熔断状态是**单槽** Mutex<Option<(String,u32)>>；record_shell_outcome 里 key 不同就 _ => Some((key,1))（:50-53） | 交替执行两条都失败的命令（A,B,A,B…）时计数互相清零，永远到不了 SHELL_FAIL_LIMIT=3 → 模块头描述的"同一条命令重试 16 次"事故仍可复现（只是换成两条） | 改成 HashMap<key,count> + 上限/LRU；或对"总失败次数"另设阈值 |
| CORE-RT-22 | P2 | 审批旁路 | core/src/guard/approval_policy.rs:708-717；core/src/tools/builtin/utils.rs:61-76 | read_env 的 Allow 规则是"参数 name 匹配 glob *model*"，glob_match 大小写不敏感（:616-643）；而 read_env 原样返回环境变量值 | 任何名字同时含 model 与密钥语义的变量（*_MODEL_API_KEY、MODEL_TOKEN、用户自定义 FOO_MODEL_SECRET）**免审批**直接进模型上下文；与 read_file 对 .env/credentials.json 的严格拦截形成反差 | 改为精确白名单（MARGUERITE_MODEL、ANTHROPIC_MODEL…）或加"名字命中 KEY/TOKEN/SECRET/PASSWORD 即 Ask"的否决规则 |
| CORE-RT-23 | P2 | 授权未接线 | core/src/rbac/mod.rs:1-15；core/src/gateway/kb/gateway.rs:582-584 | rbac::check 只有 memory.* / kb.* 等少数处理器逐点调用；模块头自述"actor role is a local, declarative claim today"；kb 网关注释直说"SecuritySeam 尚未接进 dispatch" | 网关 dispatch 层没有统一鉴权点：新增危险方法（如 sandbox.terminal.input、sandbox.policy.update、desktop.action）默认谁都能调；一旦网关被绑到非回环地址（或反向代理暴露），RBAC 不会提供任何保护 | 在 dispatch 入口统一 rbac::check（未知方法默认 deny），并给回环+token 之外的监听模式加显式拒绝 |
| CORE-RT-24 | P2 | 安全姿态 | core/src/browser/mod.rs:306-315、:403-438 | 启动参数固定含 --no-sandbox（:310）；relay 连接用户真实 Chrome 的 --remote-debugging-port 并新建标签页（:403-438），复用其登录态/cookies | 被驱动的页面一旦是恶意站点，Chromium 沙箱缺失会放大渲染进程逃逸面；relay 模式下 Agent/提示注入可读取用户真实浏览器里的已登录会话（该能力在 browser 工具有 Ask 审批，但一次批准即对后续所有动作生效——审批粒度是"工具"不是"目标站点"） | 默认去掉 --no-sandbox（仅在没有沙箱的环境降级并告警）；relay 动作单独审批并在返回里显式标注"已接管用户真实浏览器" |
| CORE-RT-25 | P2 | 资源常驻 | core/src/tools/terminal.rs:42、:581-602 | MAX_SESSIONS=16，仅在 register_session 超限时淘汰"最早启动"的一个；**无空闲 TTL、无后台清扫**（Drop for PtyTerminal 只在 Arc 释放时生效，注册表里的会话不会被释放） | 用过的 16 个 PTY 会话（每个 = 1 shell 进程 + reader/waiter 2 线程 + 512KB 输出环）会一直活到进程退出或被新会话挤掉；闲置 shell 还会占着 cwd 与文件句柄 | 加空闲 TTL（如 60 分钟）与定期清扫；或在回合结束时关闭本回合创建的终端 |
| CORE-RT-26 | P2 | 功能不可用（骨架） | core/src/devices/mqtt.rs:1-8、:44-63 | 默认 UnconnectedBus：publish 恒返回 "mqtt broker not connected (WP1 skeleton…)"、observed_topics 恒空；模块头自述"本模块**不真正连接 broker**" | 设备控制域在 Rust 侧没有任何真实后端；若 UI/文档把它当已交付能力展示，就是"点了没反应"（诚实错误码能兜住，但功能不存在） | 在能力台账/UI 标注"骨架/未接 broker"，或接真实 MQTT client（含重连退避） |
| CORE-RT-27 | P2 | 编码/可用性 | core/src/tools/builtin/fs.rs:134-135 | read_file / grep / edit_file / count_lines 全部 std::fs::read_to_string：非 UTF-8 文件（GBK/CP936 的中文遗留文件）直接返回 stream did not contain valid UTF-8；对照 core/src/security/exec.rs:621-636 的命令输出已做 OEM 代码页回退解码 | 中文 Windows 上的 .txt/.csv/.ini（GBK）**读不了也改不了**：模型通常理解成"文件不存在/没权限"并反复重试；与仓库已知坑（GBK 伪装成合法 UTF-8）是同一族问题 | 读取失败时回退 GetOEMCP 解码（复用 decode_console 的同一实现）；或提供 encoding 参数并在错误里点名"疑似 GBK" |
| CORE-RT-28 | P3 | 性能/质量 | core/src/tools/builtin/web.rs:267、:293、:295、:306、:313、:327 | strip_noise_tags / extract_tag_content / extract_meta_description / tag_zone / extract_paragraphs / strip_html_tags 每次调用都 regex::Regex::new(...).expect(...)，在 web_fetch 抓大页时被调用多次 | 每次抓取重复编译 6+ 条正则（微秒级×多次），无正确性问题；属于热路径上的无谓开销 | 改成 LazyLock<Regex> 静态量 |
| CORE-RT-29 | P3 | 文档漂移 | core/src/automation/long_running.rs:10 | 模块头写"设计为内存态、同步、离线可测；持久化钩子（SQLite）作为后续增量接入"，但 :693-794 已实现 SQLite 全量持久化与恢复 | 读者（含后续 Agent）会以为长任务不落盘，从而误判"重启全丢"是已知取舍而非缺陷（真正的缺陷是 CORE-RT-08 的 Interrupted 不可续跑） | 更新模块头，写清"已落盘 + 重启转 Interrupted + 当前不可 resume" |

## 4. 半成品 / 未接线清单

| 能力/模块 | 状态 | 证据 | 判定 |
|---|---|---|---|
| sandbox 执行策略（roots / deny_write / runtime 禁用 / 审批前缀 / OS 隔离） | **文档宣称已接入，代码不存在** | core/src/sandbox/policy.rs:21-27,255-257、policy_store.rs:16-18 指向 security::exec_policy；security/mod.rs:11-21 无该模块；git grep exec_policy 全为注释 | 幻象防护（P1，CORE-RT-03） |
| tools/media_workflow.rs（1,227 行 + 未提交 +635） | Rust 侧零调用；TS 有镜像 | git grep media_workflow → tools/mod.rs 声明 + 自身 + webui/src/studio/mediaWorkflow.ts:4（注释） | 死/半成品（P1，CORE-RT-09） |
| tools/layered.rs（359 行） | 全仓零引用 | git grep "tools::layered|ArtifactTrio" = 0 | 死代码（P1，CORE-RT-09） |
| task_queue 执行器 | 只有记账，无消费者 | core/src/gateway/queue_rpc.rs:99-121（自述 + QUEUE_NO_EXECUTOR）；task_queue.rs:272 next_pending 仅测试引用 | 未接线（P2，CORE-RT-19） |
| devices/MQTT 适配器 | 骨架，永不连 broker | core/src/devices/mqtt.rs:1-8,44-63 | 骨架（P2，CORE-RT-26） |
| rbac 授权缝 | 未接 dispatch | core/src/rbac/mod.rs:1-15；core/src/gateway/kb/gateway.rs:582-584 | 未接线（P2，CORE-RT-23） |
| sandbox OS 级隔离（os_sandbox） | 未在任何执行路径应用 | git grep apply_for_current_platform → security/mod.rs:29 的 re-export + os_sandbox.rs 自身测试（:254-267） | 未接线（并入 CORE-RT-03） |
| docker 沙箱后端 | 诚实 unsupported（探测 + 拒绝） | core/src/sandbox/docker.rs:10-11,128-236 | 非缺陷（正面：不伪装） |
| automation 的 Distill/Custom 作业 | 诚实 not_implemented | core/src/automation/mod.rs:359,416-428 | 非缺陷（正面：不伪装成功） |
| external-detectorscope / external-code2video | feature gate 默认关闭（未启用即不注册） | core/src/tools/builtin.rs:240-247 | 设计选择；发布构建若未开 feature，这两族工具在工具面不存在（需在能力声明里如实标注） |

### 4.1 工具注册表交叉核对（结论：**未发现"注册了却无实现"的工具**）

- 生产注册入口唯一：core/src/orchestration/mod.rs:980-1010（register_builtin_tools_with_roots + register_skill_tools + register_host_tools）；CLI/REPL/ACP 三处同源（cli/program.rs:1838-1849、cli/repl.rs:394-402）。
- register_builtin_tools 内每个 *_tool() 都有对应实现函数（逐条核对 core/src/tools/builtin.rs:142-235），且 blender 已按"可选注册"处理（:256-264，注释记录了过去"一个工具失败导致全部不注册"的事故）。
- 反向（实现了却没注册）：**media_workflow/layered 不属于工具**（无 ToolExecutor），是库模块，问题归入 4 表；detectorscope/code2video 属 feature gate（有意识关闭）。
- 存在一个**能力宣称与实现相反**的例子：terminal 工具描述宣称过三层护栏，实现没有（CORE-RT-02）。它不是"没注册"，而是"注册了、也实现了、但安全语义与描述不符"。

## 5. 长期运行稳定性专项

| 维度 | 结论 | 证据 |
|---|---|---|
| **panic / abort** | **有风险（P0）** | walk_files 符号链接环 → 栈溢出 abort（CORE-RT-01）。其余 190 处 panic!、141 个内嵌测试模块中的 unwrap/expect 多在测试或"锁 poison 兜底 / 正则必可编译"语境；生产热路径未发现裸 unwrap 崩溃点（与 findings-lead.md 的 L 系列口径一致） |
| **子进程泄漏** | **有风险** | 超时/取消路径设计良好（Job Object + taskkill /T + 进程组，exec.rs:713-811、sandbox/job.rs），但**成功路径的 disarm 时机**会留下孙进程（CORE-RT-04）；PTY 会话无 TTL（CORE-RT-25）；浏览器会话无后台清扫（CORE-RT-13） |
| **句柄/线程泄漏** | 部分已缓解 | PTY 每会话 2 个线程 + 1 个进程，有 16 会话上限但没有回收（CORE-RT-25）；DevToolsEndpoint Drop 会 child.start_kill()（browser/mod.rs:51-55）——只杀直接子进程，Chromium 的 renderer/GPU 子进程依赖浏览器进程自行收尾，**待验证**（验证方法：起一个 headless 会话→close→Get-Process chrome 计数）。COM 侧 CoInitializeEx 无配对 CoUninitialize（desktop_automation/com.rs:198,392、windows_uia.rs:673），线程退出时由系统回收，泄漏风险低 |
| **无界内存** | **有风险** | read_file/grep/codebase_search 整文件读（CORE-RT-05）；diff 的 O(n·m) LCS（CORE-RT-11）；walk_files 无界收集 Vec<PathBuf>（CORE-RT-01） |
| **无界磁盘增长** | **有风险** | 回收站无配额（CORE-RT-15）；桌面审计快照无轮转（CORE-RT-16）；长任务 checkpoints 无裁剪（CORE-RT-17）。**正面**：context/spool 有预算淘汰（core/src/context/spool.rs:112-155）、file_change 有 200 条/session 上限、codeintel 有 1MB/文件上限、审批结果表有 64 条上限（guard/gateway.rs:142） |
| **阻塞调用/超时** | **有风险** | 工具级超时存在且按工具分档（agent/tool_cycle.rs:186-209，外层 tokio::time::timeout 在 :1153），但**同步 IO 在 async 里不可抢占**（CORE-RT-05）；exec 的管道读取无超时（CORE-RT-04）；reqwest 客户端有 30s 总超时（web.rs:388）——除非构造失败走 fail-open（CORE-RT-10） |
| **重试/退避** | 设计存在但**默认关闭** | tools/reliability.rs:11-18 自述：MARGUERITE_FEATURE_TOOL_TIMEOUT_POLICY=1 与 MARGUERITE_FEATURE_FAILURE_POLICY=1 都开才生效，关时"退化为 exec().await"。即：默认构建没有工具级重试、没有副作用账本（tool-ledger.db）、没有"已开始未完成"检测。副作用账本本身的语义（非幂等写 fail-closed、跨 boot 提升 unknown）在启用后是可靠的（:20-38） |
| **崩溃后恢复** | **有风险** | 长任务：重启后 Interrupted 不可续跑（CORE-RT-08）；文件写：非原子，崩溃可留空文件（CORE-RT-06）；审批挂起项只存内存（PendingApproval 无持久化），重启后挂起审批全部消失（无残留风险，但用户可能不知道被丢弃） |
| **并发/竞态** | 部分已缓解 | 回收站有按 root 的互斥锁 + 先 rename 后写索引 + 失败回滚（trash.rs:59-70,133-186）；edit_file 无冲突检测（CORE-RT-06）；浏览器全局锁跨 await（CORE-RT-14）；LongRunningScheduler 是全局 Mutex，RPC 全程持锁（gateway/long_running.rs:49-70）——单次 persist 是同步 SQLite 写，持锁期间阻塞其他长任务 RPC |
| **幂等性** | 部分缺失 | Automation 的 run 台账有 RunStatus 与 not_implemented 诚实状态（automation/ledger.rs:28-41）；工具级幂等键只在 failure policy 打开时存在（见上） |

## 6. 测试与门禁缺口

1. **P0 无测试**：没有任何用例覆盖 walk_files 的符号链接行为。现有 fs_path.rs 测试只覆盖 safe_resolve 的软链逃逸（fs_path.rs:377-417），与"遍历器跟随链接"是两条路径。
2. **P0 无测试，且有一条"反向测试"**：core/src/tools/terminal.rs:1281-1313 的 every_terminal_action_maps_to_an_existing_rpc_handler 只断言源码里**出现了函数名字符串**（include_str! + contains），不验证护栏是否被调用。它无法挡住 CORE-RT-02，反而给人一种"终端安全有测试"的错觉。
3. **exec 的管道语义缺用例**：现有测试覆盖超时杀树（exec.rs:902-947、:1083-1109）与引号（:967-1013），但没有"子进程先退出、孙进程持管道"的用例 —— 这正是 CORE-RT-04 的场景。
4. **长任务恢复缺用例**：long_running 有"stale → paused"（:1121-1129）与 SQLite roundtrip（:1172-1244），但没有"重启（recover_unfinished_on_startup）后 resume"的用例 —— 也正因此 CORE-RT-08 一直没被发现。
5. **diff 无边界用例**：没有大输入拒绝/OOM 防护测试（CORE-RT-11）。
6. **delete_file_permanent 缺"删根"用例**：tests_trash.rs 覆盖回收站，永久删除路径没有对应的"拒绝删除工作区根"断言（CORE-RT-07）。
7. **live 测试全部 #[ignore]**：tools/builtin/tests_live.rs 与 findings-lead.md 的 L-11 一致；浏览器/ffmpeg/桌面自动化不在默认门禁内。
8. **审批旁路无负控**：审批规则表有 computer_use 的分档测试（approval_policy.rs:1120-1157），但没有"参数名不在 command|cmd|code 里的执行类工具不得放行破坏性命令"的守卫 —— 这正是 CORE-RT-02/22 的漏洞面。
9. **门禁层面的正面证据**：tool_catalog 自带"目录名字必须能在真实注册表解析"的单测（core/src/agent/tool_catalog.rs:840-1010）；security/exec.rs:1123-1239 有 provider 开关的等价性/收紧对照用例（开关关=逐字节旧行为），这是本 scope 里质量最高的测试之一。

## 7. 未覆盖边界（明确声明）

| 文件/子系统 | 行数 | 深度 | 为什么没深读 | 风险 |
|---|---|---|---|---|
| core/src/tools/computer_use.rs | 3,062 | scan-only | 56 个 action 的分发器，本次只核对"注册与审批分档"（OBSERVE_ACTIONS/MUTATE_ACTIONS 在审批表里被引用） | **高**：它是模型操控桌面的主入口，54 个 action 的失败路径/坐标校验/proc 泄漏未逐一核 |
| core/src/tools/reliability.rs | 4,265 | medium(前 150 行) | 默认关闭的可靠性层，语义已在模块头完整自述；深读性价比低于排查默认路径 | 中：一旦有人打开两个 flag，重试/账本/超时语义才生效，届时需再审 |
| core/src/security/win_spawn.rs | 1,879（84 处 unsafe） | scan-only | 只核对了开关默认值与"受限令牌 opt-in"（exec.rs:198-218）；未逐条审 HANDLE 生命周期与 quoting | **高**：84 处 unsafe + 自建命令行 quoting，是最可能藏 UAF/句柄泄漏的文件 |
| core/src/sandbox/runtime.rs | 1,185 | scan-only | 仅通过 grep 确认它不在 exec 默认路径上（默认 backend=Off） | 中：若启用 local-process 后端，此文件是执行边界 |
| core/src/desktop_automation/uia_driver.rs | 1,635 | scan-only | 只读了 registry.rs 的"不得注册桩驱动"约定与 a11y 错误语义 | 中高：UIA 调用是阻塞 COM，长时运行下的超时/卡死面未审 |
| core/src/tools/media.rs / media_edit.rs / code_video.rs / web_video.rs / manim_video.rs | 2,132 / 3,099 / 1,710 / 768 / 1,018 | scan-only / medium(接口) | 媒体族主要是"调 ffmpeg + 校验产物"，本次只核对了 egress_guard 调用点与工具注册 | 中：ffmpeg 参数拼接是命令注入的老面（media.rs 有 11 处进程创建） |
| core/src/automation/audit.rs | 1,027 | scan-only | 10 维审计的扫描器，与"命令执行/文件/sandbox"专项关系较弱 | 低中：它自己 spawn 进程（15 处）与写报告 |
| core/src/codeintel/* | 2,905（合计） | scan-only | 只核对了索引大小上限（index.rs:24 MAX_INDEX_BYTES）与 SQLite 打开路径 | 中：索引/缓存增长与并发写未审 |
| core/src/tools/baota*.rs | 1,909 | scan-only | 第三方面板桥，本次未评估其凭据与命令面 | 中：baota 会带凭据调远端 |
| core/src/security/scanner_l2.rs / skill_scan.rs / spotlight.rs | 1,260 | scan-only | 只通过 preflight.rs 的调用侧了解了它们的行为（L2 内容扫描、技能安装扫描） | 低中：L2 是"最后一道内容闸"，其规则覆盖度未审 |
| core/src/guard/{permission_matrix,escalation,escalation_registry,elevated,repair,semantic,syntax,fact,device_perms,contract,approval_store,approval_registry,tool_intent}.rs | 4,451（合计） | scan-only | 逐个反查了调用点，确认 ApprovalGate/approval_policy 是主链路；这些是辅助/展示面 | 中：escalation/elevated 若存在"提权"路径需单独审 |
| 其余 ~110 个文件（含 8 个测试文件） | — | scan-only | 机器扫描 + 目录级判断 | 低到中（详情见各文件的行数/unwrap 密度，未逐一核逻辑） |

> **本次审计的结论强度**：P0/P1 每条都基于 deep 档源码 + 可复核行号；P2 中的"磁盘无界增长/无后台回收"基于"全仓无相关关键字"的否证式证据（git grep quota|retention|prune|rotate 零命中），这类证据比"我读到一个 bug"弱一档，但方向明确、可复核。

## 8. 建议的下一步（按 ROI 排序，最多 10 条）

1. **立刻修 CORE-RT-01**（10 行内可改）：walk_files 改用 entry.file_type() 跳过 symlink + 加深度/数量上限。这是唯一"一条命令就能让引擎进程消失"的缺陷。
2. **立刻关掉 CORE-RT-02 的旁路**：在 terminal_input 内过 CommandGuard + Preflight，并给审批参数层加 data/input 键；顺手把终端那条"函数名存在"的测试换成行为测试。
3. **给 sandbox 策略一个明确答复**（CORE-RT-03）：要么实现 security::exec_policy 并在 exec_direct_with_mode 接线，要么把 policy.rs/policy_store.rs/os_sandbox 的宣称改成"未实现"，并从 UI 隐藏无效开关。**这条决定"安全边界"能不能对外讲。**
4. **修 exec 的成功路径**（CORE-RT-04）：读完管道再 disarm，读加超时；补"孙进程持管道"用例。
5. **文件 IO 三件套**（CORE-RT-05/06/07 同一批改动）：读前 size 上限 + spawn_blocking；写走 temp+rename；edit_file 加 mtime/hash 冲突检测；delete_file_permanent 复用 trash 的"不得删根"校验。
6. **长任务恢复闭环**（CORE-RT-08 + 17）：允许 Interrupted 续跑、检查点增量落库、persist 失败冒泡。这是"7×24"能不能兑现的分水岭。
7. **给无界增长面上限**（CORE-RT-15/16）：回收站配额 + 审计快照保留期 + 长任务 checkpoint 裁剪，并在 doctor 里暴露占用。
8. **把死代码处理掉**（CORE-RT-09）：media_workflow/layered 要么接入口要么删；未提交的 +635 行先落分支再决定。
9. **补浏览器生命周期**（CORE-RT-13/14）：后台清扫 + 锁粒度收窄。
10. **把审批参数层做成矩阵**（CORE-RT-02/22 的根因）：approval_policy 的 DestructiveCommand 与 read_env 白名单都按"参数名 → 语义"穷举，并加一条"新增执行类工具必须登记参数名"的门禁测试。

---

### 附：本报告未做的事（避免误读）

- 没有跑任何测试或构建（不跑 cargo/npm/verify.sh/pytest），因此"某模块有测试"是我**读到的测试代码**，不是"测试通过"。
- 没有测过运行期行为（不启动引擎、不起浏览器、不点桌面）；所有 P0/P1 都是静态证据 + 调用链推断，标注为"待验证"的行为面（如 Chromium 子进程是否残留）已在正文给出验证方法。
- 没有对 server/、pyengine/、webui/ 做审计（其他 scope 负责）；本报告只在需要说明接线关系时引用了 webui/src/studio/mediaWorkflow.ts 与 core/src/gateway/*。
