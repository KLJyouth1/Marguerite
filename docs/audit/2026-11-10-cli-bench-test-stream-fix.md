# cli_bench 错误信封取值流修正（2026-11-10）

- **性质**：**修正检查方式**，不是放宽断言。断言强度只增不减（见第三节）。
- **触发**：合并第 5 条线（`Marguerite-wt-cli-bench`，CLI 对标）后，`cargo test -p marguerite-core --test cli_bench` 报 3 failed（`L5_EXIT=101`），失败点是「stdout 必须是合法 JSON」的 panic，而不是业务断言。
- **归属**：这 3 条用例是**该线自己写的**（文件随该线新增），不是主树既有断言。改动由本轮合并方（我）执行，按要求留痕。

## 一、改的是哪几条用例

文件：`core/tests/cli_bench.rs`

| # | 用例 | 原断言 | 改为 |
|---|---|---|---|
| 1 | `continue_without_any_session_is_not_found_not_silent_fresh_start` | `let v = stdout_json(&out);` 后断言 `v["ok"] == false`、`v["error"]["code"] == 4` | 先 `assert!(out.stdout.is_empty(), "错误场景 stdout 必须为空")`，再 `let v = stderr_json(&out);`，业务断言不变 |
| 2 | `resume_unknown_id_is_not_found_even_without_api_key` | `assert_eq!(stdout_json(&out)["error"]["code"], 4);` | `assert_eq!(stderr_json(&out)["error"]["code"], 4);` |
| 3 | `session_show_unknown_id_is_not_found_exit_4` | `assert_eq!(stdout_json(&out)["error"]["code"], 4);` | `assert_eq!(stderr_json(&out)["error"]["code"], 4);` |

新增辅助函数（只加读取流，不改判据）：

```rust
/// 错误信封按 `docs/cli-reference.md`「输出格式契约」走 **stderr**
/// （`stdout = 业务数据；stderr = 错误/日志`），成功信封才走 stdout。
fn stderr_json(out: &Output) -> serde_json::Value { /* serde_json::from_slice(&out.stderr) + panic 提示 */ }
```

## 二、依据（两处，均为仓内权威）

| 依据 | 原文 |
|---|---|
| `docs/cli-reference.md:384` | `失败（stderr）：{"ok":false,"error":{"code","message","hint","retryable"},"meta":{...}}`（同页 `:380` 写明「stdout = 业务数据；stderr = 错误/日志/进度」） |
| `core/src/cli/output.rs:86` | `/// 以 JSON 输出错误到 stderr：{"ok":false,"error":{...},"meta":{...}}`（实现 `print_json_err` 即写 stderr） |

真机对照（不改代码）：`marguerite-core.exe -p '继续上次的任务' --continue --json` → stdout **空**、错误 JSON 在 **stderr**、退出码 **4**。即产品行为与上述两处权威一致，**错的是测试读数方向**。

## 三、为什么不是「放宽断言」

1. 判据一条没删：退出码仍必须 `4`；`ok` 仍必须 `false`；`error.code` 仍必须 `4`。
2. 反而**加严**：新增 `assert!(out.stdout.is_empty())` —— 若错误信封被同时写到 stdout（双写脏流），该用例现在会红，之前不会。
3. 校验对象仍是同一份 JSON 信封，只是从正确的流读取；`stderr_json` 解析失败同样 panic，不存在「读不到就跳过」。

## 四、验证

```
cargo test -p marguerite-core --test cli_bench   →  13 passed; 0 failed
```

## 五、后续规矩

改动他人（或其他线）的断言必须写进本目录，写明：改了哪条、原断言、新断言、依据（file:line）、以及「是修量具还是改语义」。缺这四样视为未完成。
