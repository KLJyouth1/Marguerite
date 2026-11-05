# 2026-11-04 可执行提交分组（G0–G7）

> 依据：`docs/audit/2026-11-04-closeout-prep.md`（12:32 快照，2915 脏路径）+ `docs/audit/2026-11-03-commit-candidates.md`（765 文件 / 22,729,047 B 冻结清单）。
> 本文件只给**可执行分组与风险**，不执行提交。

## 0. 铁律（照抄，别商量）

1. **禁止 `git add -A` / `git add .`**：会把 `.qa-tmp`(含 10 个 `.db`)、`target*`、`*.exe`、`*.msi`、`*.log`、截图与 404MB 的 docs 粘贴稿一起吞进去。
2. **只按路径/目录显式 add**；共享文件（下 §3）必须 hunk 级处理。
3. 每组提交前跑该组的**最小闸门**，全绿才提交；`[SKIP]` 不算通过。
4. 提交阻断现场先裁决：`core/src/gateway/packs.rs` 当前是 `AD`（索引有 466 行、工作树已删），**不能当普通删除，也不能只提交一半**。
5. **G-pack 组禁止单独提交**：`packs.rs` 是 AD、webui `packs/` 5 个生产文件 + 1 个测试文件在，二者必须在同一个原子提交里要么一起补齐、要么一起撤干净；**单个提交里出现「界面指向已删后端」一律视为失败**。
6. **e2e 判据补一档「未验证」**：`waitForSelector` 超时导致断言一条都没执行时，报告必须标 **`未验证`**，**不许写 `failed`**，也**不许算通过**。
7. **竞品快照作废**：2026-08-13 那份 clone 已陈旧 82 天，**未重新拉取前禁止引用为基线**。

## 1. 顺序（依赖在前，自上而下）

| 组 | 目的 | 主要文件范围（冻结清单计数） | 关键文件 | 风险 | 提交前验证 |
|---|---|---|---|---|---|
| **G0** 既有暂存原子包 | 先冻结索引里已成包的 766 路径 | 全目录（见 commit-candidates） | 索引态 | `AD packs.rs` 若原样提交会**先引入后端、再由 G4 撤掉**，产生无意义历史 | `git diff --cached --stat` 核对；确认是否要在提交前重排 packs hunks |
| **G1** 网络恢复与续跑 | 断网等待/退避/续跑 + 前端恢复卡 | 22 路径 | `core/src/agent/network_recovery.rs`、`agent/stream_loop.rs`、`gateway/chat.rs`、`core/tests/process_turn_resume.rs`、`ChatTurnRecoveryBanner.vue` | 与 G3 共享 `network_recovery.rs`；`ChatView.vue` 与 G2 共享 | `cargo test -p marguerite-core --lib agent::`（或定向 `process_turn_resume`） |
| **G2** 会话读取与虚拟滚动 | 分页/搜索索引/动态窗口 | 27 路径 | `gateway/session_read.rs`、`session_search.rs`、`session_load_bench.rs`、`useDynamicWindow.ts`、`ChatMessageList.vue` | `App.vue` 与 G4 共享；虚拟滚动契约测试易碎 | `npm run test:unit -- chat` + typecheck |
| **G3** 禁网闸门 + 六语种部分覆盖 | `egress_guard` 20 入口 | 21 路径 | `sandbox/policy_store.rs`、`model/llm.rs`、`tools/builtin/web*.rs`、6 个 locale | 与 G1 共享 `network_recovery.rs`；**UI 文案须改「部分覆盖」** | `cargo test -p marguerite-core --lib model::`(egress 对照) |
| **G4** 能力包撤线 + Formation | 撤 `packs.*` 后端、前端诚实降级 | 16 路径 | `gateway/packs.rs`(AD)、`gateway/methods.rs`、`capabilities/packs/store.ts`、`FormationDock.vue` | **必须与 G0 的 packs 注入解耦**，否则撤不干净 | `cargo check -p marguerite-core` + 前端 build |
| **G5** 回执卡 | 真实证据不再被 `turnOutcome` 否决 | 12 路径 | `AssistantMessage.vue`、`DeliveryReceiptCard.vue`、2 条测试、6 locale | 与 G1/G3 共享 locale | `npm run test:unit -- receipt` |
| **G6** core 基线修复 | 33 分诊中的确定性失败 | core 若干 | `chain/executor.rs`、`guard/approval_policy.rs`、`memory/*`、`doctor/*` | **不得放宽断言**；`memory::recall_probe` 见另文 | `cargo test -p marguerite-core --lib <模块>` |
| **G7** 文档/门禁/官网/打包 | 分别成组，不可混提交 | docs 33 + scripts 26 + website 1 + installer 7 | `scripts/verify.sh`、`scripts/package*.cmd`、`website/*` | 官网数字须过 `check-website-claims`；打包脚本保 GBK/CRLF | 各脚本单独跑 |

## 2. 共享文件纪律（hunk 级，禁止整文件覆盖）

| 文件 | 被哪些组改 |
|---|---|
| `webui/src/views/ChatView.vue` | G1 + G2 |
| `webui/src/App.vue` | G2 + G4 |
| `webui/src/locales/{de,en,es,fr,ja,zh-Hans}.json` | G1 + G3 + G5 |
| `core/src/agent/mod.rs` / `core/src/gateway/mod.rs` | G0 + 各组新模块声明 |
| `core/src/agent/network_recovery.rs` | G1 + G3 |

做法：`git add -p <file>` 逐 hunk，或 `git diff <file> > /tmp/x.patch` 手工拆；**不要**用 `git checkout/restore`（工作区有 2915 脏路径，用户明令不 commit）。

## 3. 绝不入库（先确认 .gitignore 已覆盖，未覆盖则先补）

- `target*` / `*-target` / `.qa-tmp`（含 `.db`）/ `*.exit` / `*.log` / `*.exe` / `*.msi` / 截图 `*.png`（除 docs/audit 证据）
- docs 下 20+ 个 5–29MB 粘贴稿（当前未跟踪、未被 ignore，见 `2026-11-04-docs-hygiene-secret-triage.md`）

## 4. 收口后的唯一完成依据

分组提交完成后，抢独占静默窗跑一次：

```bash
bash scripts/verify.sh --clean --all > artifacts/2026-11-04-verify-clean-all.log 2>&1; echo EXIT=$?
```

**`EXIT=0` 且每条 `[PASS]`** 才算完成；`[SKIP]` 不算。当前该命令**从未跑过**（见 `artifacts/2026-11-03-verify-clean-all-wait.log:STATUS: NOT STARTED`）。
