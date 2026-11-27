# 硬编码门禁：Rust 生命周期词法缺陷修复与扫描覆盖基线（2026-11-09）

> 本文件是 `scripts/check-hardcoded-values.py` 基线扩容与覆盖护栏的取证记录，
> 也是以后判断「这条门禁是否可信」的基准点。所有数字均由本机实测得到，命令见文末。

## 1. 缺陷机制

`lex()` 把 Rust 的 `'` 一律当作字符字面量起点，进入 `string` 状态直到遇见下一个 `'`。
Rust 的 `'` 是重载的：除了 `'x'` / `'\n'` / `'\''`，还用于生命周期与循环标签
（`'static`、`'_`、`'a`、`break 'outer`）。遇到生命周期时，词法器会一路吞到下一个 `'` ——
通常在同一文件数百行之后，于是**该区间被当作字符串内容**：

- `code`（数字/端口扫描视图）被整段抹空 → 魔数与端口静默漏扫；
- 该区间被登记进 `strings`，进而成为 `domain_spans` → 注释不再被屏蔽、结构体字段访问
  （`managed.local`、`scan.local`）被当成域名误报。

两者叠加的净效果是：**命中数看起来正常，覆盖面却少了一大块**。

## 2. 实测规模（HEAD 版词法器，逐文件重放）

| 指标 | 数值 |
|---|---|
| Rust 源文件数 / 扫描面文件数 | 665 / 1624（Rust 占 **40.9%**） |
| Rust 字符总量 | 13,914,222 |
| 被伪生命周期区间吞掉 | **2,700,637 字符 = 19.41%** |
| 受影响 Rust 文件 | **262 / 665** |
| 同上，按 `r#"..."#` 裸字符串串链另计 | 180,696 字符（已于同日第二轮修复，见 §8） |

最严重三处（首次吞并位置已逐一核对，均为 `'static` 签名）：

| 文件 | 吞掉 / 总字符 | 首次吞并行 |
|---|---|---|
| `core/src/gateway/methods.rs` | 98,280 / 195,493 | 第 2186 行 `c: &'static Arc<PyGatewayClient>,` |
| `core/src/gateway/server.rs` | 88,143 / 152,377 | 第 52 行 `pub fn py_client() -> Option<&'static Arc<PyGatewayClient>> {` |
| `core/src/plan/runner.rs` | 86,700 / 142,565 | 第 34 行 `fn analyzer() -> &'static Orchestrator {` |

统计口径：只计「被 `'` 开出、且含未转义换行」的 span 长度；行尾 `\` 续行的合法多行字符串、
`r#"..."#` 裸字符串串链均不计入本行。

## 3. 修复

`rust_char_literal_end()` 只做前瞻判定，不采用「干脆不认 `'`」：

1. `'\n'` / `'\''` / `'\\'` / `'\x41'` / `'\u{1F600}'` 等转义字面量按完整字面量收尾；
2. `'x'` 形态（第 3 个字符恰为收尾 `'`，中间不是反斜杠/引号/换行）按字面量收尾；
3. 其余（`'static`、`'_`、`'a`、`'outer`）一律按普通代码处理，`code` 不抹空。

自证用例（`--self-test`，共 6 条）：`lifetime_does_not_swallow_the_rest`、
`lifetime_in_signature_then_body_is_scanned`、`char_literal_digit_is_not_magic`、
`escaped_quote_literal_closes_cleanly`、`string_after_lifetime_is_still_string`、
`loop_label_does_not_swallow`。前两条已用 HEAD 版词法验证过会 **FAIL**（修复前），
确保用例有判别力，不是「新词法自己对自己」。

## 4. 覆盖基线（本文件的基准点）

词法器修好只解决这一次；下一次改词法、改后缀过滤、改跳过目录，同样能静默砍掉覆盖面。
因此把本次实测的可扫描字符数写成基线 `scripts/hardcoded-coverage-baseline.json`，
并断言覆盖率 **不低于基线的 99%**，跌破即红；红时逐条打印覆盖率下降的文件。

| 覆盖指标 | 本次实测（基线值） |
|---|---|
| 文件数 | 1624 |
| 可扫描字符总量（`code` 非空白字符） | 13,788,089 |
| Rust 文件数 | 665 |
| Rust 可扫描字符量 | 6,627,002 |
| floor | 99% |

覆盖单位说明：`code` 是 `lex()` 抹空注释与字面量之后的数字/端口视图。伪生命周期吞并会
直接抹掉它，而 `visible` 不会——所以覆盖量必须量 `code`，量 `visible` 看不出这个 bug。

护栏由两部分组成：

1. **聚合覆盖量**：四项指标（文件数 / 字符量 / Rust 文件数 / Rust 字符量）任一跌破 99% 即红；
2. **逐 span 判定**（仅 Rust）：任何由 `'` 开出且含未转义换行的字符串区间即红，并打印文件与行号。
   这类 span 不随源码增删漂移，因此能在聚合指标察觉之前就抓到「一个文件被整段吞掉」。

反向自证（`--self-test`）：同一个含 `'a` / `'static` 的样例，用旧规则（每个 `'` 都开字符串）
重放时，`buggy_lifetime_lexer_trips_span_guard` 与 `buggy_lifetime_lexer_loses_measured_coverage`
必须同时报警；新词法必须一路安静。这条用例证明护栏本身不是空网。

## 5. 基线处置（2026-11-09）

修复后 `hits` 从 1190 升到 1382（`new` 从 0 升到 175）。**这是修复暴露的存量，不是新增违规。**

**这次扩容是因为扫描面覆盖率修好了，不是因为违规变多。** 之后任何一次扩容都要单独论证，
不许照抄这次的理由。

| 变动 | 数量 | 处置 |
|---|---|---|
| 新增生产命中 | 134 keys / 175 hits | 逐条 `add`，`expires` = 2026-11-09 + 60 天（2027-01-08），到期即红 |
| 假命中撤销 | 12 keys | 逐条 `prune`，`reason` 为 `false-positive-from-lifetime-lexer-bug` |
| 仅测试夹具 | 18 keys / 24 hits | `kind=test-fixture`，不入基线、不计 `new` |
| 规则变更 | 0 | — |
| `baseline_cap` | 957 → **1090** | 条目 957 − 12 + 134 = 1079，留 11 条余量 |

12 条假命中的机制与现场：伪生命周期 span 被登记为「字符串区间」，于是注释里与字段访问里的
文本被当作域名/IP 命中，例如 `gateway/plugins_runtime.rs` 的 `managed.local` / `scan.local`
（结构体字段访问）、`browser/collect.rs` 注释里的 `threejs.org`、`security/exec.rs` 注释里的
`chcp.com`。修复后这些 key 不再产生，属**真消失**，不是规则收窄。

**条目与 `baseline_cap` 的关系（写进 `raised_reason` 的同一条规矩）**：本轮第二轮收缩后
`entries 1076 / cap 1090`，余量 14 条。**任何人加条目，余量降到 10 条以内就必须先做一次条目审计**，
不要等 cap 满了才发现；任何一次扩容仍须单独论证，不许照抄 §5 的理由。

## 6. 已知缺口与后续处置

1. **Rust 裸字符串 `r#"..."#` / `r"..."` / `br` / `cr`**：已于同日第二轮修复，实测细节与
   归因见 **§8**。此处保留本条只为记录它曾经是独立缺陷（180,696 字符）。
2. **TS/JS 正则字面量里的 `'`（本轮不做，但必须记账）**
   - **影响面**：`/(?:'[^']*')/` 这类正则字面量会被当成引号起点，产生跨行或错误的字符串区间。
     实测出现在 `webui/src/components/errorBoundaryDetails.ts` 等文件；它影响的是 TS/JS 的
     `domain_spans` 与「跨行 span」判红，**不影响** Rust 侧本轮的任何数字。
   - **为什么这轮不修**：修它会在同一轮里同时改动 Rust 与 webui 两侧的基线，使得
     「裸字符串修复造成的命中变化」与「正则字面量修复造成的命中变化」**无法归因**——
     用户明确要求避免这一点。Rust 侧本轮先把账做干净，TS 侧另起一轮。
   - **处置时点**：**下一轮（Rust 裸字符串修复合并后）单独处理**；届时同样先报「修复前后
     hits/new 差集」，再动基线，且 `baseline_cap` 不得借机收紧到贴边。
   - **口径**：TS/JS 侧当前只由聚合覆盖量兜底，**不得**在任何报告或注释里写成「已覆盖」。
3. **裸字符串回归不会触发聚合覆盖护栏**：裸字符串修复会让 `code` 覆盖率**上升**（见 §8），
   而护栏只判下界；未来若裸字符串识别退化，覆盖率净变化约 −0.37%（< 1% floor），不会被聚合项抓到。
   因此裸字符串的正确性由 `--self-test` 的语义用例（`raw_string_payload_is_not_code` 等）兜底，
   这是已知的护栏边界，不是「已全覆盖」。

这几条都记在这里，是为了避免下一位读者把「护栏只覆盖 Rust」误当成「已全覆盖」。

## 7. 复现命令

```bash
python scripts/check-hardcoded-values.py --self-test              # 含覆盖护栏反向自证
python scripts/check-hardcoded-values.py                          # 命中 + 覆盖量（COVERAGE 行）
python scripts/check-hardcoded-values.py --write-coverage-baseline # 仅在被单独论证后使用
```

HEAD 版词法的吞并规模重放：从 `git show HEAD:scripts/check-hardcoded-values.py` 取旧版
`lex()`，对每个 `.rs` 文件统计「由 `'` 开出且含未转义换行」的 span 长度之和。

## 8. 裸字符串词法器修复（2026-11-09 第二轮，单独一步）

### 8.1 机制

旧词法器不认识 Rust 裸字符串：`r#"..."#` / `r"..."` / `br#"..."#` / `cr##"..."##`。
它以 `r` 为普通代码，以紧随的 `"` 开普通字符串，并**按普通字符串处理转义**。两处叠加导致：

- `r"\\?\UNC\"`（`core/src/codeintel/index.rs:236`）末尾的 `\` 把收尾 `"` 当成转义引号，
  串链越过真实边界，把后续代码错分为字符串或代码；
- `r##"<Python 源码>"##`（`core/src/tools/detectorscope.rs:346`）、
  `r#"<PowerShell + C#>"#`（`core/src/tools/macros.rs:122`）内层的 `"` 提前闭合，
  引用区间按奇偶翻转，载荷里的数字/字符串时不时被当成代码扫。

净效果与生命周期缺陷方向相反：**一部分载荷被当代码（假命中），同时一部分真实代码被当字符串（漏扫）**。

### 8.2 修复

1. `RUST_RAW_STRING_START` + `rust_raw_string_end()`：识别 `(?:b|c)?r(#{0,255})"`，
   收尾为同数量的 `"###`；未闭合则吞到文件尾（宁可停扫一个坏文件，也不把载荷当代码）。
   前缀要求 `(?<![A-Za-z0-9_])`，避免把 `r#ident` 裸标识符当成裸字符串。
2. `lex()` 在普通 `"` 之前先试裸字符串：整段 token 从 `code` 抹空、`visible` 保留（URL/IP 仍可命中）、
   区间进 `strings`（域名仍可命中）。
3. `multiline_span_violations()` 对「精确等于某裸字符串 span」的多行区间放行；
   Rust 普通字符串本就允许多行，仍按原规则放行；由 `'` 开出的跨行 span 继续判红。
4. `rust_raw_string_spans()` + `scan_text(raw_spans=...)`：裸字符串区间内、且域名匹配后紧跟
   `.标识符` 的点号标识符链（如 C# `System.IO.File`）不再当网络域名；普通字符串里的真实域名照旧命中。
5. `rust_fixture_spans()` 的 `#[cfg(test)]` 扩到 `#[cfg(...test...)]`（如
   `#[cfg(all(test, not(windows)))]`），使平台门控的测试模块不再被算作生产命中。

自证用例（`--self-test`）：`raw_string_payload_is_not_code`、`raw_string_hash_count_is_respected`、
`byte_raw_string_is_recognised`、`multiline_raw_string_is_not_flagged`、
`lifetime_opened_span_crossing_lines_is_red`、`raw_string_namespace_is_not_domain`、
`raw_string_real_domain_is_kept`。

### 8.3 修复前后（同一台机器，同一命令）

| 指标 | 修复前 | 修复后 |
|---|---|---|
| `hits` | 1382 | 1379 |
| `new`（未入基线命中） | 0 | 0（差异经 §8.4 全部处置后） |
| `fixture` | 145 | 154 |
| 可扫描字符总量（`code`） | 13,788,089 | **13,838,778（+50,689）** |
| Rust 可扫描字符量 | 6,627,002 | **6,677,691（+50,689）** |

**覆盖率是上升的，不是下降**：旧词法把裸字符串后的真实代码也当成字符串吞掉，掩盖量大于
载荷泄漏量；修复后这些真实代码重新进入扫描面，所以 `code` 净增 50,689 字符。因此聚合覆盖护栏
不会（也不应）因这次修复变红。

### 8.4 逐条差集判定（落进裸字符串区间的条目）

离线比对「修复前全量命中」与「修复后全量命中」的 `(file, line_pattern)` 差集：

| 类别 | 条目 | 判定 | 处置 |
|---|---|---|---|
| 消失（2） | `core/src/codeintel/index.rs` / `1`、`2` | **假命中**：SQL 绑定占位符 `?1`/`?2` 被 `r"\\?\UNC\"` 串链错分后当数字 | `prune`；因这两条是上一轮 `add`、相对 HEAD 等于从未存在，故同步移除其 `add` 审计记录（`raised_reason` 与本节保留全部过程） |
| 消失（3） | `core/src/tools/detectorscope.rs` / `401`、`403`、`404` | **假命中**：嵌入 Python 的字符串 `"401"` 等被当代码数字 | `prune`，`reason=false-positive-from-raw-string-lexer-gap` |
| 新增（2） | `core/src/agent/worktree.rs` / `4`、`20` | **真硬编码**：`entry.len() < 4`、`Duration::from_millis(20)`，旧词法吞掉的真实代码恢复扫描 | `add`，`expires` 2027-01-08 |
| 新增（1） | `core/src/tools/macros.rs` / `System.IO` | **假命中**：嵌入 C# 命名空间被 `.io` TLD 规则命中 | 不达基线：§8.2 第 4 条在裸字符串内按点号标识符链放行 |
| 新增（1） | `core/src/platform/registry.rs` / `1` | **假命中**：位于 `#[cfg(all(test, not(windows)))]` 测试辅助函数 | 不达基线：§8.2 第 5 条把该模块归为 `test-fixture` |

`prune` 条数 = **5**，理由分布：`index.rs` 2 条（裸字符串串链错分）、`detectorscope.rs` 3 条
（嵌入 Python 字符串被当代码），全部属 `false-positive-from-raw-string-lexer-gap`。
`add` 条数 = **2**，均为真实代码魔数（存量，不是新增违规）。

### 8.5 最终基线状态

| 指标 | 值 |
|---|---|
| `entries` | **1076**（1079 − 5 prune + 2 add） |
| `baseline_cap` | **1090（本轮未动）** |
| 余量 | 14 条 |
| `change_log` | 176 条 |

本轮**不扩 `baseline_cap`**：方向是精简，prune 5 + add 2 净减 3，cap 只会更有富余。

### 8.6 复现

```bash
python scripts/check-hardcoded-values.py --self-test   # 7 条裸字符串用例 + 覆盖护栏反向自证
python scripts/check-hardcoded-values.py               # BASELINE_CAP / COVERAGE / SUMMARY 三行
```
