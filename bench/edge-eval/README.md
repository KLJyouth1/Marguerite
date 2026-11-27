# 结构边 vs 语义边：precision / recall 离线评测

## 目的

`codeintel/repo_map` 当前的边来自**标识符文本扫描（INFERRED）**，只用于排序。
如果要把它升级成「调用关系」，必须回答：结构边（ast-grep 的语法形状）与语义边
（rust-analyzer 的解析结果）差多少？本目录就是这把尺子。

## 方法

- fixture：`fixture/src/lib.rs`，包含直接调用、链式调用、同名闭包遮蔽、trait 动态派发；
- 结构边：`ast-grep run -p '$F($$$ARGS)'` 取 `call_expression`，按函数体范围归因 caller；
- 语义边：启动 `rust-analyzer` LSP，`textDocument/prepareCallHierarchy` +
  `callHierarchy/outgoingCalls`；
- 以语义边为 oracle 计算 TP / FP / FN / precision / recall / F1；
- `shadow_case` 验证同名闭包：结构边会把它算成 `target`，语义边不会；
- `polymorphic` 验证 trait 动态派发：结构边漏掉，语义边能看见 `speak`。

## 运行

```powershell
rustup component add rust-analyzer
python bench/edge-eval/run_eval.py
```

`ast-grep` 优先用 `$AST_GREP`；否则用 `npx --yes --package @ast-grep/cli ast-grep`。

## 本机实测（2026-11-22）

```json
{
  "structural": {"definitions": 7, "calls": 6},
  "semantic": {"definitions": 7},
  "truePositives": ["caller->target", "two_calls->caller", "two_calls->target", "wrapper->caller"],
  "falsePositives": ["shadow_case->target"],
  "falseNegatives": ["polymorphic->speak"],
  "counts": {"structural": 5, "semantic": 5, "tp": 4, "fp": 1, "fn": 1},
  "precision": 0.8,
  "recall": 0.8,
  "f1": 0.8
}
```

工具版本：`ast-grep 0.51.3`、`rust-analyzer 1.95.0`。

## 结论（不要越级消费）

1. **0.8/0.8 不够替代语义边**：结构边会把同名闭包算成调用，又漏掉 trait 动态派发；
   直接拿它当「调用图」会让 repo map 的排序解释变成假事实。
2. 现有 repo map 的 `provenance.edgeKinds = ["inferred_identifier"]`、
   `structuralEdges = false`、`semanticEdges = false` 必须保持诚实；
   只有接入 rust-analyzer 后才允许把 `semanticEdges` 置 true。
3. 下一步的门槛：语义边接入前，离线 fixture 的 precision/recall 均 ≥ 0.95；
   当前 0.8 只够做「候选边」，不够做「事实边」。
4. 结构边可以作为**降级路径**：rust-analyzer 不可用时仍用文本推断，但输出里要带
   `edgeSource=structural` 与置信度，不能静默升级语义。
