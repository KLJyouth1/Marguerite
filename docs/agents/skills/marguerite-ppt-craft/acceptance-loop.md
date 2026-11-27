# 产物验收回路：接口与适配层

## 一、现状与缺口

仓库已有的交付回路是 [`scripts/assert-deliverables.sh`](../../../../scripts/assert-deliverables.sh)：
它只证明**文件存在且非空**（`AGENTS.md` §8 第 2 条）。这拦得住「声称产出 HTML/PPT 实则没落盘」，
但拦不住「文件在、内容是坏的」——文字溢出、空页、占位符残留都不在它的判据里。

本 worktree 不修改那条回路，而是给出**可串接的下一段**：两段都过才算交付。

```
assert-deliverables.sh  <路径>        # 第 1 段：存在且非空
        ↓
ppt_deck.py check --pptx <路径> ...   # 第 2 段：内容与版式（本 worktree 新增）
        ↓
交付（附 check.json 与 render/*.png）
```

## 二、三种调用面（同一套判定）

| 面 | 入口 | 用途 | 失败表现 |
|---|---|---|---|
| CLI | `scripts/ppt_deck.py check --pptx a.pptx [b.pptx ...]` | 人 / CI 批量验收 | 退出码 `2`，JSON 里 `failed > 0` |
| 侧车操作 | `office_worker.py:46` → `ppt_check` | 网关 / 智能体调用 | `OfficeError` 或结果里 `summary.passed=false` |
| Python | `ppt_quality.deck_check.check_pptx(path, render=True)` | 嵌进别的脚本 | 返回报告；`summary.passed` 为判据 |

生成侧对应 `ppt_build`（`office_worker.py:37`）与 `build_deck_from_outline(..., strict=True)`：
检查不过直接抛 `DECK_CHECK_FAILED`，**不会留下半成品文件**（临时文件先删后抛）。

## 三、依赖（缺了会怎样）

| 依赖 | 缺了会怎样 | 处置 |
|---|---|---|
| 本机 WPS 或 Office + `pywin32` | 无法导出 PDF/PNG，渲染级取证整段失效 | 用 `--no-render`，**并在交付说明里写「未做渲染级取证」**；静态四项仍然生效 |
| `python-pptx` / `PyMuPDF` / `Pillow` | 直接报错，不降级 | 装依赖，不要绕过 |
| `C:/Windows/Fonts` 的微软雅黑等 5 个字体 | 字体度量回退雅黑（静默） | 已知缺口，见定级文档第 6 项 |

## 四、合入方式（给回路的维护者）

1. 在 `assert-deliverables.sh` 通过后追加一行（仅当交付物含 `.pptx`）：
   ```bash
   python scripts/ppt_deck.py check --pptx "$@" || exit 2
   ```
2. 不需要改 `verify.sh`：本段是**交付时**的验收，不是仓库门禁；
3. 若要把「ppt 内容验收」升为仓库门禁，需要同步更新 `scripts/gate-guard-manifest.json` 与 `--all` 调度项计数——
   那属于另一条线的决定，本 worktree 不擅自改动。

## 五、负例（证明它真的会红）

```powershell
python scripts\ppt_deck.py check --pptx "outputs\04-故意做坏-文字溢出对照.pptx"
# → issue_count 4（placeholder_residue / text_overflow / low_resolution_image / text_overflow_rendered），退出码 2
```

同一命令对 `outputs\01..03` 三份产物返回 `issue_count 0`、退出码 `0`。
