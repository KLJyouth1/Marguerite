# 技能选择决策记录：为什么本次是 8 条，而不是 11 条

- 日期：2026-11-03
- 任务：`修复 Rust 编译错误并补回归测试`
- 数据：`docs/audit/skill-candidates-rust-fix-2026-11-03.json`（258 个候选的完整 relevance/score/选中与排除原因）
- 计算：`compute_skill_relevance.py` 按 `sparse_activation.rs` 同公式复算；与此前真实 `route_mixed` 选中的 8 个技能逐项一致。
- 约束：不放宽阈值凑数；不把“数量更少”当成“效果更差”。

## 1. 结论

- 候选 258 个，`TOP_K_SKILLS = 10`，`MIN_RELEVANCE = 0.12`。
- 常驻核心技能 3 个：`jiaozhen-factcheck`、`skill-scanner`、`skills-security-check`。
- 非核心可选技能里，只有 **5 个**通过阈值并进入 top-k；其余候选相关性不足。
- 所以实际是 **3 核心 + 5 可选 = 8 条**。目标 11 条不是被 top-k 截断，而是**没有第 6 个可选技能达到 0.12**。

当前相关性还有一条必须记录的边界：`task_class=code` 的类别加成是 `+0.15`，高于 `MIN_RELEVANCE=0.12`。因此 `superpowers-receiving-code-review`、`web-design-guidelines`、`web-search-exa` 没有词面命中，也会因 code 类标签入选。也就是说，本次 8 条里只有 2 个非核心技能有词面命中（`trae-figma-to-code` 命中“回归”、`fix` 命中“修复/错误”）。

## 2. 非核心候选前 11 名（按 score 降序）

| 排名 | 技能 | relevance | score | 结果 | 命中/说明 |
|---:|---|---:|---:|---|---|
| 1 | `trae-figma-to-code` | 0.2409 | 1.6223 | **入选** | 命中“回归”（“视觉回归”） |
| 2 | `fix` | 0.1818 | 1.4450 | **入选** | 命中“修复”“错误” |
| 3 | `superpowers-receiving-code-review` | 0.1500 | 1.3495 | **入选** | 无词面命中；code 类标签 +0.15 |
| 4 | `web-design-guidelines` | 0.1500 | 1.3495 | **入选** | 无词面命中；code 类标签 +0.15 |
| 5 | `web-search-exa` | 0.1500 | 1.3495 | **入选** | 无词面命中；code 类标签 +0.15 |
| 6 | `agent-browser-core` | 0.0909 | 1.1723 | 排除：`low_relevance` | 只命中 `rust`，但领域是浏览器自动化 |
| 7 | `qa-weekly-report` | 0.0909 | 1.1723 | 排除：`low_relevance` | 只命中“测试”，是 QA 周报技能 |
| 8 | `superpowers-finishing-a-development-branch` | 0.0909 | 1.1723 | 排除：`low_relevance` | 只命中“测试”，是测试通过后的收尾技能 |
| 9 | `superpowers-test-driven-development` | 0.0909 | 1.1723 | 排除：`low_relevance` | 只命中“测试”，与回归测试有关但覆盖不足 |
| 10 | `superpowers-writing-skills` | 0.0909 | 1.1723 | 排除：`low_relevance` | 只命中“测试”，是编写 Agent 技能的技能 |
| 11 | `test` | 0.0909 | 1.1723 | 排除：`low_relevance` | 只命中“测试”，与回归测试有关但覆盖不足 |

### 第 9/10/11 名为什么不入选

- **第 9 `superpowers-test-driven-development`**：与“补回归测试”确实相关，但只命中一个泛词“测试”，没有命中“修复/编译/错误/Rust”中的任何一个。按当前规则 **0.0909 < 0.12**，属于**边界附近、可能偏低**的候选。
- **第 10 `superpowers-writing-skills`**：命中“测试”是因为“创建、编辑和测试新的 Agent 技能”，不是修 Rust 错误；不直接相关，排除合理。
- **第 11 `test`**：与回归测试相关，但同样只有泛词“测试”，没有修复/编译/错误/Rust 的证据。属于**边界附近、可能偏低**的候选。

## 3. 若把阈值放宽一档到 0.08，会多选哪 3 个

按 score 顺序，首先多出的 3 个是第 6/7/8 名，不是第 9/10/11 名：

| 技能 | relevance | 放宽后是否相关 | 判定 |
|---|---:|---|---|
| `agent-browser-core` | 0.0909 | **弱相关** | `rust` 命中来自 Rust-based CLI，实际是浏览器自动化；不是修 Rust 编译错误的直接能力 |
| `qa-weekly-report` | 0.0909 | **弱相关** | 只命中“测试”，是 QA 周报技能；与回归测试的修复动作不直接相关 |
| `superpowers-finishing-a-development-branch` | 0.0909 | **弱相关** | 命中“测试通过”后的合并/PR/清理；是收尾能力，不是定位与修复错误 |

因此即使放宽到 0.08，也不会立刻得到 3 个明显更合适的 Rust 修复技能；反而会把浏览器自动化、QA 周报、分支收尾这类弱相关能力带进提示。**本次不放宽阈值是刻意决策**。

## 4. 需要注意的剩余问题

1. `trae-figma-to-code` 因“视觉回归”命中“回归”而入选，这更像文本巧合，不一定是 Rust 修复的最佳技能。
2. 类别标签 `+0.15` 大于阈值 `0.12`，使无词面命中的 code 类技能也能入选。它会增加召回，但可能带来弱相关候选；这是当前评分器的真实行为，不在本记录里粉饰。
3. `superpowers-test-driven-development` 与 `test` 都被泛词“测试”压制到 0.0909。若以后改评分，应优先处理“回归测试/单元测试”与“修复/编译/错误”的组合命中，而不是单纯降阈值。

## 5. 复核方式

- 完整表：`docs/audit/skill-candidates-rust-fix-2026-11-03.json`
- 复算：`python docs/audit/compute_skill_relevance.py`
- 实测对照：此前真实 `route_mixed` 选中集合与本复算一致，共 8 条（3 核心 + 5 可选）。
