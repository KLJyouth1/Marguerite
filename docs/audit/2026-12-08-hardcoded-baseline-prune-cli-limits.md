# 硬编码基线剪除：CLI `--limit` 默认值（2026-12-08）

## 背景

`scripts/check-hardcoded-values.py` 在 2026-12-08 报出两条**到期未处理**的基线条目：

| file | line_pattern | expires | renew_count |
|---|---|---|---|
| `core/src/cli/program.rs` | `100` | 2026-12-07 | 0 |
| `core/src/cli/program.rs` | `20` | 2026-12-07 | 0 |

两条的原始 reason 分别是「CLI ledger `--limit` 可被调用方覆盖，100 是展示默认值」
与「usage ledger `--limit` 可被调用方覆盖，clamp 上界，20 是展示默认值」——
即：它们是**临时豁免**，到期必须迁移到配置/常量，而不是续期。

## 处置：迁移为命名常量（不是续期）

`core/src/cli/program.rs` 顶部新增：

```rust
/// `marguerite ledger list --limit` 缺省条数：调用方可覆盖，未传时取最近 100 条。
const LEDGER_LIST_DEFAULT_LIMIT: usize = 100;
/// `marguerite usage ledger --limit` 缺省条数：调用方可覆盖，未传时取最近 20 条。
const USAGE_LEDGER_DEFAULT_LIMIT: i64 = 20;
/// `marguerite usage ledger --limit` 的钳制下界与上界。
const USAGE_LEDGER_MIN_LIMIT: i64 = 1;
const USAGE_LEDGER_MAX_LIMIT: i64 = 200;
```

两处调用点改为引用常量：

- `ledger_list_cli`：`unwrap_or(100)` → `unwrap_or(LEDGER_LIST_DEFAULT_LIMIT)`
- usage ledger：`.unwrap_or(20).clamp(1, 200)` →
  `.unwrap_or(USAGE_LEDGER_DEFAULT_LIMIT).clamp(USAGE_LEDGER_MIN_LIMIT, USAGE_LEDGER_MAX_LIMIT)`

**行为零变化**：常量值与原字面量逐一相等，默认条数与钳制区间不变。

## 为什么 `20` 这条剪除会连带暴露 `200`

基线条目按 `(file, line_pattern)` 匹配，而 `line_pattern` 是**前缀匹配**：
剪除 `20` 之后，原先被它顺带覆盖的 `200`（`.clamp(1, 200)`）不再有任何条目命中，
门禁会报 `core/src/cli/program.rs:2263 / magic / 200 / new`。

因此钳制上下界必须**同时**提为常量，否则剪除一条会顶出另一条新红项。

## 门禁取证

| 步骤 | 结果 |
|---|---|
| 迁移前 | `SUMMARY hits=1474 baseline=1474 new=1`（`200` 新命中）+ 2 条到期 + 2 条基线失效 |
| 只提 `unwrap_or` 两处 | `new=1`（`200`） |
| 四个常量全部落地 | `SUMMARY hits=1474 baseline=1474 new=0` |
| 剪除两条 + 补 change_log | `new=0`，无到期、无失效 |

注意 `--prune-stale` 在此场景**无法使用**：`load_baseline()` 把「到期未处理」计入
`baseline_errors`，而剪除分支的条件是 `args.prune_stale and not baseline_errors`，
于是「已到期的条目」恰好让剪除路径被跳过——先有鸡后有蛋。本次按等价语义手工剪除
（删两条 entries + 追加两条 `action=prune` 的 change_log + `baseline_cap` 同步为条目数）。

## 影响面

- 只改 `core/src/cli/program.rs` 的两个 CLI 默认值读取点，不涉及业务逻辑。
- 未改任何 CLI 参数语义、未改输出格式、未改钳制区间。
- 服务器（`/opt/marguerite-server`）不跑 Rust 引擎，本次改动不影响线上。
