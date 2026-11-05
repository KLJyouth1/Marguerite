# 记忆检索精度回归：分诊 #25 的定性与可修状态（2026-11-04）

## 结论先行

**这是唯一一条 A 类（生产代码错）失败，但它在当前源码里已经修好了；0.520 是「旧二进制」的读数，不是当前工作树的行为。**

- 分诊 `2026-11-03-core-lib-33-triage.md` #25 的实测对象是 **旧二进制**（`E:/mgt-compile-target/debug/deps/marguerite_core-*.exe`，mtime `2026-11-03 18:07:35`）。
- 当前源码 `core/src/memory/scoring.rs` 的 `fuse()` 已是**新逻辑**：零词面重合直接记 0，余弦**不再**抬高截断幅度（`scoring.rs:105-113`）；截断改为**本轮正证据 P60 分位**（`scoring.rs:67, 140-154`）。
- 因此 0.520（旧 `max(coverage, cosine)` 幅度下）应升到约 **0.605**（`scoring.rs:103` 自述），跨过 0.60 棘轮。
- **但本轮没有跑新二进制**（另一会话占用 core target，无法抢静默窗），按铁律**不声称已通过**。

## 1. 根因（为什么旧二进制是 0.520）

| 环节 | 旧行为 | 后果 |
|---|---|---|
| 融合幅度 | `rank = max(coverage, cosine)` | 默认本地后端 `local-hash` 是**特征哈希重合度**，零词面重合的句子也能靠桶碰撞拿到 0.2–0.49 余弦，噪声尾部越过信号中位（`scoring.rs:28-34`：同族改述 p50 0.137 vs 异族 p90 0.247；207/2095 无关对 ≥0.25） |
| 截断 | `cutoff = 0.60 × best` | 被碰撞抬高的 best 会连带抬高截断线，**注入更多噪声行** |
| 结果 | 全库注入精度 **0.520 < 0.60 棘轮**、也低于 loose 基线 0.5575 | 检索质量真实退化（不是测试过时） |

## 2. 源码里的修复（已存在，逐行核对）

| 修复点 | 位置 | 现在的值/行为 |
|---|---|---|
| 零重合闸 | `core/src/memory/scoring.rs:105-113` `fuse()` | `overlap>0 → coverage`；否则 `LOCAL_HASH_IS_SEMANTIC(false) → 0.0`（不再用 cosine） |
| 语义开关 | `scoring.rs:80` `LOCAL_HASH_IS_SEMANTIC = false` | 默认后端无语义，零重合候选不得单独成立 |
| 分位截断 | `scoring.rs:67, 140-154` `cutoff()` | 只取**正证据**分数，P60 最近秩 |
| 保留判定 | `scoring.rs:157-159` `keeps()` | `rank > 0 && rank >= cutoff` |
| 生产接线 | `core/src/memory/tiered.rs:561-566` `keep_by_relative_score` | 用 `scoring::cutoff` + `scoring::keeps`（**已是新逻辑**） |
| 探针接线 | `core/src/memory/recall_probe.rs:350` | rank 用 `scoring::fuse`（不再是 `max`） |

> ⚠️ 注意别改错地方：`recall_probe.rs:369-373` 的 `ratio_cut()` 仍用 `best * 0.60`，那是**拿来对照的 loose 基线**，不是生产截断；不要为了"统一"把它改掉，否则基线对照失真。

## 3. 棘轮断言（判据，不可放宽）

`core/src/memory/recall_probe.rs:1175-1232` `ratchet_floors_hold`：
- `total.prec() >= 0.60`（`1199-1204`，自述"实测 0.65"）
- `total.hit_rate() >= 0.75` 且 `>= loose 基线`
- `total.fill() >= 0.25`（`1205-1210`，挡"什么都不注入刷高精度"）
- 逐档 `TIERED_MIN_HIT`

**禁止**用降低 0.60 / 0.75 来"修绿"——这两个数就是这条 A 类 bug 的防线。

## 4. 可修状态判定

| 项 | 状态 |
|---|---|
| 根因 | ✅ 已定位（旧 `max` 幅度 + 比例截断） |
| 源码修复 | ✅ 已在工作树（`fuse` coverage-only + P60） |
| 新鲜验证 | ❌ **未跑**（并发构建占 target，未抢到静默窗） |
| 残留风险 | ⚠️ **余量薄**：预期 0.605 vs 下限 0.60，只有 5‰；任何语料/分词微调都可能翻红 |

## 5. 唯一验证命令（独占静默窗时执行）

```bash
# 需先确认没有其他 cargo/rustc 占用 core target
cargo test -p marguerite-core --lib memory::recall_probe::ratchet_floors_hold -- --exact --nocapture \
  > artifacts/2026-11-04-recall-ratchet.log 2>&1; echo EXIT=$?
```

- `EXIT=0` 且输出无 "检索质量棘轮被打破" → 这条 A 类关闭。
- 若仍红：**不是** fuse/cutoff 的锅（已是新逻辑），须查 `lexical`（实词口径/双字分词）、`tiered` 池裁剪、或 `TIERED_MIN_HIT` 某档；不得先动断言。
- 同时保留 `--nocapture` 的 `render_table` 六档×五通路表作为本轮证据。

## 6. 本轮未做（诚实边界）

- 未重编译、未跑测试（并发构建占用 target，硬抢会 `os error 5` 或拖慢他会话）。
- 未改任何 `core/src` 生产代码（因为修复已在，改了反而是重复）。
- 未提交。
