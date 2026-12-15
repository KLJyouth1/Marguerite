# 2026-12-08 硬编码基线 · models.local.* RPC 方法名误判

范围：`scripts/check-hardcoded-values.py` 在本轮扫描中报出 `new=2`，
两条命中都落在 `core/src/node/scope_map.rs`，`line_pattern` 为 `models.local`。
本文件记录逐条核验结论与登记动作。

**边界声明**：本文件只处理这两条命中。`scripts/hardcoded-baseline.json` 的其余
1118 条条目不在本次核验范围内；`core/src/node/scope_map.rs` 是未跟踪的新文件，
本次只读其内容做判定，不修改该文件。

---

## 一、命中详情

| 文件 | 行 | 分类 | 字面量 | 上下文 |
|---|---|---|---|---|
| `core/src/node/scope_map.rs` | 173 | domain | `models.local` | `\| "models.local.start"` |
| `core/src/node/scope_map.rs` | 174 | domain | `models.local` | `\| "models.local.stop"` |

## 二、逐条核验

判定：`models.local` 在这两行里是 **JSON-RPC 方法名的一部分**，不是网络域名。

证据：

- `core/src/gateway/protocol.rs:483-497` 声明了 `models.local.catalog`、
  `models.local.recommend`、`models.local.download`、`models.local.deploy`、
  `models.local.start`、`models.local.stop`、`models.local.remove`、
  `models.local.status`、`models.local.system`、`models.local.finetune`、
  `models.local.finetune.list`、`models.local.finetune.cancel`、
  `models.local.ollama`、`models.local.ollama.deploy` 共 14 个方法。
  方法名是 RPC 契约的一部分，改名会同时破坏 `webui/scripts/check-rpc-contract.mjs`
  的正向与反向闭合检查。
- `core/src/node/mod.rs:40` 有 `pub mod scope_map;`，`:483` 调用
  `crate::node::scope_map::scope_satisfies(...)`，说明该文件已接线，
  字符串是 `match` 分支的模式字面量，不是可解析的网络位置。
- `scripts/check-hardcoded-values.py` 的 `DOMAIN_RE` 把 `local` 列为顶级域后缀，
  且尾部前瞻是 `(?![\w-])`。`models.local.start` 中 `local` 后面是 `.`，
  不属于 `[\w-]`，因此前瞻通过，产生误判。

结论：这两条是扫描器对「点分方法名 + `local` 后缀」的误判，
不是可迁移到常量或配置的硬编码网络位置。迁移到常量也消不掉命中——
常量名里只要含 `models.local` 就仍会被 `DOMAIN_RE` 匹配。

## 三、登记动作

| 动作 | 文件 | line_pattern | 理由 |
|---|---|---|---|
| add | `core/src/node/scope_map.rs` | `models.local` | JSON-RPC 方法名 `models.local.start` 与 `models.local.stop` 的点分前缀被 `DOMAIN_RE` 的 `local` 顶级域后缀误判；方法名受 RPC 契约约束不可改名 |

基线的键是 `(file, line_pattern)` 集合（`scripts/check-hardcoded-values.py:797`），
两行命中的键相同，因此**一条条目同时覆盖两行**；
`scripts/check-hardcoded-values.py:798` 对重复键直接判错，所以不能登记两条。

`baseline_cap` 由 1120 上调到 1121，与条目数等量。
上调依据：这两条不是新增硬编码，是既有 RPC 方法名首次进入扫描面
（`core/src/node/scope_map.rs` 是未跟踪新文件，此前不在扫描结果里）。
仓库既有先例见 `raised_reason`：新字面量首次进入扫描面时，
逐条核验后按 add 登记，cap 随条目数等量上调。

**未做的事**：未 prune 任何既有条目来腾位。理由是被 prune 的条目会失去覆盖，
而这两条是误判，用真实条目的覆盖去换误判的登记会净损失覆盖。

## 四、实测结果

| 项 | 修复前 | 修复后 |
|---|---|---|
| 退出码 | 1 | 0 |
| `SUMMARY` | `hits=1480 baseline=1478 new=2` | `hits=1480 baseline=1480 new=0` |
| `BASELINE_CAP` | `entries=1120 cap=1120` | `entries=1121 cap=1121` |
| `COVERAGE` | `files=2160 chars=20259542 floor=99%` | 同左（未变） |

## 五、复核方式

```bash
python scripts/check-hardcoded-values.py
```

期望：退出码 0；`SUMMARY` 中 `new=0`；`BASELINE_CAP entries=1121 cap=1121`。
