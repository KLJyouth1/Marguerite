# 硬编码门禁基线失效处置（2026-11-09）

> 范围：`scripts/check-hardcoded-values.py` 的「基线失效」exit 2。本轮只动基线数据与本文档，
> **不改任何业务代码**（`core/src`、`webui/src`、`gui/` 零改动）。
> 结论：11 条基线失效全部定位到成因；7 条是**判定规则变化**（`rule_change`），3 条字面量只剩在
> 测试夹具里，1 条字面量真的消失。处置为 `prune` 11 条，`change_log` 逐条留痕。

## 1. 取证方法（三份扫描器对照）

同一份工作区源码，用三个扫描器版本各跑一次：

| 扫描器版本 | 命令 | 结果 |
|---|---|---|
| HEAD 版 | `git show HEAD:scripts/check-hardcoded-values.py > <tmp> && python <tmp>` | `SUMMARY hits=1333 baseline=1316 new=17`；基线失效 **4 条**：`chat.rs/25`、`chat.rs/3`、`llm.rs/5`、`ComposerMentionPopover.vue/180`。**7 条 capacity 条目不失效**。 |
| 工作区版（本轮判据） | `python scripts/check-hardcoded-values.py` | `SUMMARY hits=1188 baseline=1188 new=0`；基线失效 **11 条**，`exit 2`。 |
| 临时修词法副本（未落盘） | 把 Rust 词法的字符串起始集合里的 `'` 移除后跑 | `hits 1188 -> 1384 (+196)`、`new=176`；`chat.rs/25`、`chat.rs/3` 重新可见，`core/src/tools/media.rs / 169.254.169.254` 变成新的失效项。 |

HEAD 版与工作区版的唯一差异是工作区版新增了 `Vec::with_capacity(... + 1|2)` 的 **capacity 预分配豁免**
（含自检 `capacity_headroom_exempt` / `literal_capacity_remains_red` / `capacity_addend_is_narrow`）。
因此「7 条 capacity 条目失效」是**判定规则变化**，不是字面量被修掉了。

## 2. 逐条判定

分类口径：
- `vanished` —— 字面量真的从代码里消失（被删或被命名常量替代）；
- `rule_change` —— 字面量仍在，但扫描器的判定规则变了，不再计入 magic；
- `test_only` —— 字面量只存在于测试夹具（`#[cfg(test)]` / `#[tokio::test]`），不属于出货代码的 magic。

| # | 基线条目（file / line_pattern） | 现状位置与形态 | 分类 | 处置 |
|---|---|---|---|---|
| 1 | `core/src/genui/render.rs / 1` | `Vec::with_capacity(... area.width as usize + 1 ...)`（HEAD L246） | `rule_change` | prune |
| 2 | `core/src/intent/rules.rs / 2` | `Vec::with_capacity(pattern.len() + 2)`（HEAD L195） | `rule_change` | prune |
| 3 | `core/src/model/router.rs / 1` | `Vec::with_capacity(backends.len() + 1)`（HEAD L424） | `rule_change` | prune |
| 4 | `core/src/orchestration/member_registry.rs / 1` | `Vec::with_capacity(members.len() + 1)`（HEAD L332） | `rule_change` | prune |
| 5 | `core/src/skills/loader.rs / 2` | `Vec::with_capacity(s.len() + 2)`（HEAD L365） | `rule_change` | prune |
| 6 | `core/src/terminal/pty.rs / 2` | `Vec::with_capacity(data.len() + 2)`（HEAD L328） | `rule_change` | prune |
| 7 | `core/src/tools/builtin/editor.rs / 1` | `Vec::with_capacity(lines.len() + 1)`（HEAD L264） | `rule_change` | prune |
| 8 | `core/src/gateway/chat.rs / 25` | `from_millis(25)` 在 `#[cfg(test)] mod tests`（L4536 起）内，L4748 | `test_only` | prune |
| 9 | `core/src/gateway/chat.rs / 3` | `for attempt in 1..=3` 在同一个测试模块内，L4743 | `test_only` | prune |
| 10 | `core/src/model/llm.rs / 5` | `timeout_secs: 5` 在 `#[tokio::test]`（L5948 起）函数体内，L5959 | `test_only` | prune |
| 11 | `webui/src/components/chat/ComposerMentionPopover.vue / 180` | HEAD L111 `setTimeout(..., 180)`；工作区已改为命名常量 `MENTION_DEBOUNCE_MS = 120`（L43），全文再无 `180` | `vanished` | prune |

第 8–10 条另有一个叠加成因：工作区扫描器的 Rust 词法把 `'`（生命周期/字符字面量）当成字符串起始，
于是一处撇号（偏移 111124）打开了一个 102207 字符的「字符串」，把 `chat.rs` 的字符区间
3073–5779（即 L4743/L4748 所在区域）整段当作字符串清空。见 §4。

## 3. 第 1–7 条的显式风险（rule_change ≠ 已治理）

这 7 条**没有被修复**，只是扫描器不再把它们当 magic。`change_log` 里统一记为
`action=prune` + `reason` 前缀 `rule_change`，**不得写成 vanished**。

> ⚠️ **回退风险**：若 `Vec::with_capacity(... + 1|2)` 的 capacity 豁免被回退或收窄，
> 这 7 条会立刻重新变成 new/基线失效，门禁重新变红。它们是「规则豁免」，不是「已偿还的债」；
> 下一轮维护者不要因为基线里没有了就以为这些字面量已经迁到常量或配置。

## 4. 第 8–10 条：测试夹具 + 词法盲区

- `core/src/gateway/chat.rs:4536` 是 `#[cfg(test)]`、`4537` 是 `mod tests {`，到 L4743/L4748 之间没有闭合，
  两个字面量（`1..=3`、`from_millis(25)`）**只在测试里**。
- `core/src/model/llm.rs:5948` 是 `#[tokio::test]`，`5959` 的 `timeout_secs: 5` 在测试函数体内，按设计被 mask。
- 因此即便把词法修好，这两条也只会落进 `test-fixture` 分类，不会再回到 magic 基线；prune 是正确记录。

## 5. 独立任务（不在本轮）：修 Rust 撇号词法

`scripts/check-hardcoded-values.py` 的 Rust 词法把 `'` 当作字符串起始，导致大段代码被当字符串清空。
修掉它（把 `'` 从字符串起始集合移除）的实测代价：

- `hits 1188 -> 1384`（**+196**），`new=176`；
- `chat.rs/25`、`chat.rs/3` 重新可见；
- **新增一条失效**：`core/src/tools/media.rs / 169.254.169.254`（云元数据地址，此前被词法吞掉）。

这是独立任务：需要同时扩基线 176 条并逐条定性，**不在 2026-11-09 这轮的范围**。
本轮不修词法，也不为它临时扩基线。

## 6. 回归验证（本轮单跑，未跑 `--clean --all`）

| 命令 | 退出码 |
|---|---|
| `python scripts/check-hardcoded-values.py --self-test` | 0 |
| `python scripts/check-hardcoded-values.py`（prune 11 条后） | 0 |
| `python scripts/check-gate-coverage.py` | 0 |
| `python scripts/check-change-ownership.py` | 0 |

## 7. `server/tests` 装不上门禁：依赖锁定结论与落点

### 7.1 实测（2026-11-09）

| 解释器环境 | 版本组合 | `python -m pytest server/tests -q` |
|---|---|---|
| `pyengine/.venv` | Python 3.12.13 / fastapi 0.159.1 / starlette 1.9.0 / pydantic 2.14.1 / httpx 0.28.1 | **76 passed**，exit 0 |
| 系统默认 | Python 3.14.0 / fastapi 0.115.0 / starlette 1.6.0 / pydantic 2.12.5 | 收集期 `TypeError: Router.__init__() got an unexpected keyword argument 'on_startup'`，exit 2；加 `--continue-on-collection-errors` 为 `1 failed, 27 passed, 48 errors`，exit 1 |

根因不是测试写错：**fastapi 0.115.0 仍向 `starlette.routing.Router` 传 `on_startup`/`on_shutdown`，
而 starlette 1.x 已把这两个参数从 `Router.__init__` 移除**。也就是说 fastapi 与 starlette 必须成对钉死
（fastapi 0.115 要求 starlette <0.42），只钉 fastapi 一个版本仍然会炸。

`server/` 目录当前**没有任何依赖声明文件**（无 `requirements*.txt` / `pyproject.toml` / lock），
所以「用哪个组合」在仓库里没有答案，只能靠运行环境的偶然状态——`pyengine/.venv` 全绿属于**不可复现的巧合**，
且该 venv 不在版本控制里。`workbench/backend/marguerite_workbench/requirements.txt` 用的是 `>=` 松绑定
（`fastapi>=0.110`），正是本次事故的成因：松绑定会解析到 0.115 + starlette 1.x 这个不兼容组合。

### 7.2 应该锁哪个组合、锁在哪个文件

- **组合**：`Python 3.12` + `fastapi==0.159.1` + `starlette==1.9.0` + `pydantic==2.14.1`
  （配套 `httpx==0.28.1`、`uvicorn==0.54.0`、`cryptography==50.0.2`、`pytest==9.1.1`、`python-multipart==0.0.32`）——即实测 76 passed 的那一套。
- **落点**：`server/requirements.txt`（**已落盘**，本轮新增，`server/` 下唯一依赖声明）。全部 `==` 精确钉版，
  fastapi 与 starlette 同时出现；两者必须成对升级的判据、失败样例与升级规矩写在该文件头部注释里
  （下一个改依赖的人第一眼就能看到，不依赖本文档）。
  不照抄 workbench 的 `>=` 写法，也不依赖 `pyengine/.venv`（不在版本控制里）。
- 落盘后已用 `pip install --dry-run --ignore-installed -r server/requirements.txt` 在 3.12 环境验证可解析，exit 0。

### 7.3 锁完之后能否直接成为门禁项

**不能「直接」成为**，锁版本是必要但不充分。还差三步：

1. ~~落盘 `server/requirements.txt` 并精确钉版~~（已完成）；
2. 在 `verify.sh` 新增独立层（如 `--server`）：沿用现有 `require_python "server 单测" fastapi httpx cryptography pydantic uvicorn pytest` 探针模式，
   缺模块走 `skip_check`（`[SKIP]` 永不算通过），然后 `cd server && python -m pytest tests -q`；
3. 在干净环境按锁文件装依赖后实跑取全绿证据，再把该层接入 `--all`——此时 `--all` 计数 49 → **50**，
   必须同步 `AGENTS.md`、`README.md`、`README.zh-Hans.md`（`check-readme-claims.py` 会对账，漏同步即红）。

> **第 2 步暂缓（2026-11-09）**：另一条线正在把「文档检查项计数」从 `check-test-baselines.py` 的 gate 轴里拆出来接进 `--fast`，
> 两边同时改 `verify.sh` 的计数并同步三份文档必然冲突。等它落地后再接 `--server`，届时按上面三步走。

可行性已具备的部分：`server/tests/multitenant/test_live_http_e2e.py` 绑的是 `127.0.0.1` + 端口 0（临时端口），
不会撞端口或触网，适合进门禁；聚合用例 76 个、耗时 ~23s，也在可接受范围。
