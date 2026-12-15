# Lead 独立核查发现（只读）

快照：2026-12-05 06:xx America/Los_Angeles（工作树当时仍在被其他会话写入）
基线：HEAD 55c28b78（2026-12-02），分支 muse-bridge，领先 origin/master 166 提交。
工作树：527 modified + 180 untracked + 10 added；diff +44,858 / -15,703。

| ID | 严重度 | 类别 | 位置 | 证据 | 长期运行影响 | 建议 |
|---|---|---|---|---|---|---|
| L-01 | P1 | 验证证据 | artifacts/verify-logs/20261204-221233-all_clean-263/ | 2026-12-04 22:12 启动 `--all --clean`，日志止于 22:57（workbench）；之后 server/webui/e2e/gui/build 无日志也无 SUMMARY。最近一次**完整**全绿是 2026-11-29 17:01 release 档（70 项），对应更早 HEAD。`artifacts/verify-stamp.json` 只是 2026-12-04 22:08 的 workbench 档（3 项）。 | 当前树没有可信的“全量通过”证据；上线后出问题无法归因。 | 在冻结的代码快照上重跑 `bash scripts/verify.sh --clean --all`，保留 4 元戳记（MODE/STARTED/HEAD/WORKTREE_DIRTY）。 |
| L-02 | P1 | 交付溯源 | 全仓 git status | 44,858 行未提交新增；HEAD 与 origin/master 分叉 166/0；`git status` 715 条。 | 无法从任何提交复现线上二进制；回滚只能靠工作树快照。 | 冻结快照（不要求 commit）：记录 HEAD+工作树哈希+构建产物哈希；发布从冻结快照构建。 |
| L-03 | P2 | 仓库卫生 | docs/design/harnessmm/04-bench/real-results/**、bench/harnessmm/results/**、pyengine/.../models/** | 1,032 个 tracked 生成物：767 个 benchmark 结果、90 个 bench 产物、85 个 .db-wal + 85 个 .db-shm、4 个 log、1 个 zip；45 个 >1MB 文件共 181.6MB，其中 ML 模型 71.7MB（lgbm_main.bin 37.8MB、model.onnx 22.8MB、svd.pkl 7.6MB）。 | clone/CI 慢；陈旧 WAL/基准数据被当源码发布；模型来源/许可不明。 | 生成物移出仓库或 LFS；基准结果只保留摘要；确认模型许可与校验和。 |
| L-04 | P2 | 半成品 | bench/tasks/01-refactor.json | 0 字节；bench/tasks 其余任务非空。 | 该 bench 任务解析必失败，基准结果不可信。 | 补内容或删除并在 bench 入口拒绝空任务。 |
| L-05 | P3 | 死代码 | webui/src/components/island/DeviceIslandNode.vue、splash/MargheritaCrest.vue、workbench/BrowserPreviewPanel.vue | 全 webui（含测试）0 引用；无 `import.meta.glob` 覆盖这些目录。 | 维护噪音；可能误导“能力已存在”。 | 删除或接线并在路由/面板注册。 |
| L-06 | P2 | 未实现能力 | gui/src-tauri/src/commands/mcp_oauth_keyring.rs:1-18,51,73,94,113 | 四个命令均为骨架，注释明写“未接线”；未注册进 invoke_handler。 | 桌面端 MCP OAuth 无法保存/读取凭据；若 UI 调用会硬失败。 | 明确在 UI 禁用并显示“未接线”，或补 keyring 实现与测试。 |
| L-07 | P2 | 运行期异常 | pyengine/src/opensquilla/scheduler/handlers.py:64-67,226,453 | `SessionTarget.MAIN` 在 `_resolve_session_key` 抛 NotImplementedError，而 agent_run/static_message 两个 handler 都调用它；rpc_cron 允许 sessionTarget=main。 | 若校验未拦住，main 目标的 cron 会在执行时抛错。 | 加一条 main-target cron 的回归测试，确认被路由到 heartbeat/system-event 或显式拒绝。 |
| L-08 | P2 | 半成品 | pyengine/src/opensquilla/skills/creator/proposer.py:655-659 | 传 llm_chat 时抛 NotImplementedError（真实 LLM fixture-gen 未接线）。 | 开启该路径即崩。 | 在入口拒绝该组合并报可诊断错误，或补实现。 |
| L-09 | P2 | 半成品 | pyengine/src/opensquilla/skills/meta/orchestrator.py:1473-1479 | 非 pass-through kind 在 `_dispatch_one_step` 抛 NotImplementedError，注释称仅测试 harness 使用。 | 若生产路径复用该方法会崩。 | 加断言/测试证明生产不调用，或实现分支。 |
| L-10 | P3 | 质量 | gui/src-tauri/src/tray_menu.rs:295 | panic 文案含字面 U+FFFD：“首项应���「当前：…」”；该文件为未跟踪新增，未出现在任何 claims。 | 不影响编译，但说明该文件经过一次损坏编辑；归属不明。 | 修文案；补归属登记。 |
| L-11 | P2 | 测试缺口 | core/src 67 处 `#[ignore]` | 45 个 core lib 测试被 ignore，均为 live（Chromium/ffmpeg/API key/真机）。 | 浏览器、动画渲染、真实 LLM 链路不在门禁内。 | 增加“可离线替身”测试或独立的 nightly live 门禁并在发布前跑。 |
| L-12 | P2 | CI 缺口 | .github/workflows/ci.yml | 8 个 job（docs/rust/webui/gui/pyengine/workbench），无 server job；CI 不跑 `verify.sh --all`。 | CI 绿不等于可发布；server 层无 CI 回归。 | 增加 server job；发布前强制 `--clean --all` 而不是只信 CI。 |
| L-13 | P2 | 凭据卫生 | .env（未跟踪、已 ignore） | 存在真实形态的 MARGUERITE_API_KEY（sk-b…，35 字符）。当前未入库。 | 一旦误提交即泄露；长期运行需轮换策略。 | 确认 ignore 生效；把密钥移入 OS keyring；如有外泄史则轮换。 |
| L-14 | P2 | 已知未完成 | docs/design/open-problem-board-2026-11-30.md | 39 条公开未完成项（P-01..P-39）+ 盘点 185 份设计稿中 107 份可实现、22 份被外部条件卡住；快照基准是旧 HEAD e6b8157d。 | 这些是“已承认的缺口”，但状态可能过期，不能当现状。 | 逐条复核状态，形成当前版本的 open-problem 台账。 |
| L-15 | P3 | 流程债 | COORDINATION.md | 快照停在 2026-11-17；记录了多线并发写、未知写入方、claims 过期。 | 多人/多 agent 并发时归属与冲突不可追踪。 | 用 git worktree 隔离或强制 claims；过期条目归档。 |
| L-16 | P2 | 供应链 | skills/codebuddy/**（3,463 文件）、deploy/baota/wheels/*.whl（28 个） | 体量大、来源/许可证未在本次核实；skills 总 4,246 文件。 | 许可与安全审计面大；加载器扫描成本高。 | 核验来源与许可证；必要时移出主仓或按需下载。 |
| L-17 | P3 | 文档卫生 | core/src/assistant/scope.rs:5 | 文档注释里嵌入作者本机路径 D:\Downloads\Marguerite。 | 无运行影响。 | 改成占位路径。 |

## 正面证据（避免只报坏消息）

- `scripts/verify.sh`：SKIP 计入 UNVERIFIED 并 exit 1，NOT_RUN 阻断，四态汇总，写 stamp；不是“静默变绿”的门禁。
- core 生产代码（剔除 test 模块与 *test*.rs）：`.unwrap()` 71、`.expect(` 129、`panic!(` 8；其中多数是启动期不变量（如 OnceLock 只能初始化一次），未见请求路径上的裸 panic。
- pyengine 39 个 rpc_* 模块全部在 gateway/rpc/__init__.py 显式导入，并 `validate_classification()` fail-fast。
- 侧车 supervisor 有指数退避（0.5s→30s）、崩溃循环熔断、/api/health 探活。
- 可观测性有按大小轮转与目录封顶；pyengine 有 memory/retention、meta_run_writer 等保留策略。
