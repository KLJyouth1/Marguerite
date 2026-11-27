# 2026-11-15 官网合并收尾：hardcoded 基线失效条目清理

## 背景

单一官网合并后，`website/index.html` 的 OG/canonical 从写死的 `https://kljyouth1.github.io/Marguerite/...` 改为相对路径，`website/index.en.html` 退化为 meta-refresh 跳转页；`webui/src/views/ToolsView.vue` 的 `100` 随视图改动消失。三条旧登记在当前工作树里已无真实命中，`check-hardcoded-values.py` 报 `[FAIL] 基线失效`。

## 本次清理（只收缩，不新增）

| 文件 | 字面量 | 依据 |
|---|---|---|
| `website/index.html` | `https://kljyouth1.github.io/Marguerite/assets/og-card.jpg` | 已改为相对 `assets/og-card.jpg`（域名未定，不写死第三方域名） |
| `website/index.html` | `https://kljyouth1.github.io/Marguerite/index.en.html` | 英文首页已并入单一首页，入口不再存在 |
| `webui/src/views/ToolsView.vue` | `100` | 该行已随视图改动消失 |

条目数：957 → 954；`baseline_cap`：957 → 954（只下调，不上调）。

## 未处理与原因

- 动手前工作树里的基线含未提交扩充（运行读数 1056 条，HEAD 957 条）；`--prune-stale` 会一次性释放 46 条并把 `baseline_cap` 重写成条目数（变相上调），因此改为回滚到 HEAD 后只做上表 3 条手工清理，`baseline_cap` 下调到 954。那 99 条未提交登记未能保留，需由所属线按其登记流程补回（源码未受影响）。
- 门禁剩余红灯来自并行改动新增的字面量（`new` 计数）与其它文件的 `基线失效`，不属于本次官网合并的清理范围；处理方式是把对应字面量迁移到常量/配置，或由所属线补登记，不能靠上调 `baseline_cap` 变绿。

## 复现

```bash
python scripts/check-hardcoded-values.py
# 期望：不再出现上面三条 基线失效；条目数 954 / cap 954
```
