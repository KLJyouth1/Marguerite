#!/usr/bin/env python3
"""掩码残留门禁：检出「源码被分析用的掩码文本覆盖」这类损坏。

## 为什么存在这个门禁

2026-11-13 的事故：为了把裸 px 间距换成 `var(--sp-*)` token，误用了
`scripts/check-design-authority.py` 的样式源迭代器（现已更名为
`iter_masked_style_sources()`，见该函数 docstring）。它返回的不是文件原文，
而是**掩码投影**：

- `.css` → `mask_comments(raw)`：注释被替换成等量换行
- `.vue` → `mask_comments(vue_style_only(raw))`：`<style>` 之外**全部变成空格**

把掩码串写回文件后，32 个 `.vue` 的 `<template>` / `<script>` 与 112 个文件的注释被清空。
恢复时又用 `git show HEAD:` 覆盖，连带销毁了 36 个文件里原有的未提交改动。

损坏在视觉上「看起来像合法源码」：全是空格，构建工具才报 `Invalid end tag`。
也就是说，**代码审查与类型检查都不是第一道防线，字节形态才是**。

## 判据（三条，全部只读字节，不执行代码）

1. `blank_run`：**整行只有横空白且长度 >= 40**。
   掩码的签名就是把内容换成等长空格，所以被抹掉的那一行必然变成「整行纯空格」。
   只看行内任意长空白会产生大量误报（ASCII 图、对齐注释、minified 数据），
   限定「整行纯空白」才既准又稳。
2. `vue_unbalanced`：`.vue` 文件里 `<template>` / `<script>` 的开闭标签不配对。
   掩码会保留换行但清空标签，于是出现「有 `</template>` 没有 `<template>`」。
3. `vue_no_script`：`.vue` 文件既没有 `<script>` 也没有 `<template>`，
   但体积仍不小（> 2 KiB）——典型的「只剩 style 区」形态。

## 退出码

- 0：无命中
- 1：检出疑似掩码残留（逐条列出 文件:行 与判据）
- 2：用法错误

`--self-test` 用构造样本对三条判据做正反两侧读数，不依赖仓库当前状态。
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

# 只扫这些后缀：全都是「可能被掩码写回」的源文件类型。
SUFFIXES = {".css", ".vue", ".ts", ".tsx", ".js", ".mjs", ".cjs", ".rs", ".py"}
# 跳过构建产物与第三方。`target*` 用前缀匹配（覆盖 target-verify-ocr 这类目录）。
SKIP_DIR_NAMES = {
    ".git", "node_modules", "dist", "__pycache__", ".venv", "venv",
    "third_party", ".audit-scratch", ".tmp", "artifacts", "skills",
    "site-packages", "cyenv", "node_modules", "vendor",
}
SKIP_DIR_PREFIXES = ("target",)

# 掩码签名：整行纯横空白且足够长。锚在行首行尾，避免命中「行内对齐空白」。
BLANK_RUN_RE = re.compile(r"(?m)^[ \t]{40,}$")
TEMPLATE_OPEN_RE = re.compile(r"<template(?=[\s>])")
TEMPLATE_CLOSE_RE = re.compile(r"</template\s*>")
SCRIPT_OPEN_RE = re.compile(r"<script(?=[\s>])")
SCRIPT_CLOSE_RE = re.compile(r"</script\s*>")
# 小于这个体积的 .vue 可能是合法极简组件，不套用存在性判据。
MIN_VUE_BYTES = 2048


def _reconfigure() -> None:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")


def iter_targets(root: Path):
    """按稳定顺序产出待检查文件，跳过构建产物与第三方目录。"""
    for path in sorted(root.rglob("*")):
        if not path.is_file():
            continue
        if path.suffix.lower() not in SUFFIXES:
            continue
        parts = path.relative_to(root).parts
        if any(p in SKIP_DIR_NAMES for p in parts):
            continue
        if any(p.startswith(SKIP_DIR_PREFIXES) for p in parts):
            continue
        yield path


def scan_text(rel: str, text: str) -> list[str]:
    """对单个文件文本套三条判据，返回人类可读的命中描述。"""
    problems: list[str] = []

    for match in BLANK_RUN_RE.finditer(text):
        line = text.count("\n", 0, match.start()) + 1
        width = len(match.group(0))
        problems.append(f"{rel}:{line} blank_run 连续 {width} 个横空白")
        # 一个文件只报第一处，避免噪声淹没真正的信号。
        break

    if rel.endswith(".vue") and len(text.encode("utf-8")) > MIN_VUE_BYTES:
        # 存在性判据，不数配对：掩码会把标签整体抹掉，所以「少了某个块」就是信号；
        # 而注释里提到 <template> 只会让存在性更成立，不会造成误报。
        # （早期版本试图先屏蔽注释再数配对，结果 accept="image/*" 里的 `/*` 被当成
        #   块注释开头，一次吞掉 2746 字符把真标签也吃掉 —— 判据本身必须先免疫。）
        t_open = bool(TEMPLATE_OPEN_RE.search(text))
        t_close = bool(TEMPLATE_CLOSE_RE.search(text))
        if t_open != t_close:
            problems.append(
                f"{rel} vue_template_half "
                f"<template>存在={t_open} </template>存在={t_close}"
            )
        if not t_open and not t_close:
            problems.append(f"{rel} vue_missing_template 体积不小的 .vue 却没有 template 块")
        if SCRIPT_OPEN_RE.search(text) and not SCRIPT_CLOSE_RE.search(text):
            problems.append(f"{rel} vue_script_unclosed 有 <script> 没有 </script>")

    return problems


def run_check(root: Path) -> int:
    scanned = 0
    hits: list[str] = []
    for path in iter_targets(root):
        try:
            text = path.read_text(encoding="utf-8", errors="replace")
        except OSError as exc:
            hits.append(f"{path}: 读取失败 {exc}")
            continue
        scanned += 1
        hits.extend(scan_text(path.relative_to(root).as_posix(), text))

    print(f"SCANNED={scanned}")
    if not hits:
        print("[PASS] 掩码残留：未见被掩码文本覆盖的源码")
        return 0
    for line in hits:
        print(f"[FAIL] {line}")
    print(f"RESULT: FAIL — {len(hits)} 处疑似掩码残留")
    print(
        "说明：这类损坏通常来自「把分析用的掩码文本写回了文件」。"
        "恢复只能用 git show HEAD:<path>，并注意这会覆盖未提交改动。"
    )
    return 1


def self_test() -> int:
    """三条判据各做正反两侧读数，全部符合预期才算通过。"""
    failures: list[str] = []

    def expect(name: str, problems: list[str], should_hit: bool) -> None:
        hit = bool(problems)
        ok = hit == should_hit
        print(f"SELFTEST {name}: {'PASS' if ok else 'FAIL'} (hit={hit}, want={should_hit})")
        if not ok:
            failures.append(name)

    # 判据 1：整行纯横空白且够长
    expect("blank_run_hits", scan_text("a.vue", "const x = 1\n" + " " * 60 + "\nconst y = 2"), True)
    expect("blank_run_clean", scan_text("a.vue", "const x = 1\nconst y = 2"), False)
    # 行内对齐空白不应误报（这是收窄判据的关键负控）
    expect(
        "inline_spaces_not_flagged",
        scan_text("g.rs", "let a = 1;" + " " * 60 + "// 行内对齐\n"),
        False,
    )

    # 判据 2/3：存在性（掩码会把块整体抹掉）
    big = "x" * 3000
    expect("vue_missing_template_hits", scan_text("b.vue", "<style>a{}</style>\n" + big), True)
    expect(
        "vue_blocks_clean",
        scan_text("b.vue", "<template><div /></template>\n<script>1</script>\n" + big),
        False,
    )
    expect(
        "vue_template_half_hits",
        scan_text("b.vue", "<template><div />\n<script>1</script>\n" + big),
        True,
    )
    expect(
        "vue_script_unclosed_hits",
        scan_text("b.vue", "<template><div /></template>\n<script>1\n" + big),
        True,
    )
    # 小文件不套用存在性判据（合法极简组件）
    expect("vue_small_not_judged", scan_text("d.vue", "<style>a{}</style>"), False)

    # 负控：正常 Rust/CSS 不应误报
    expect("rust_clean", scan_text("e.rs", "fn main() {\n    let x = 1;\n}\n"), False)
    expect("css_clean", scan_text("f.css", ".a {\n  color: red;\n}\n"), False)

    if failures:
        print(f"[SELFTEST FAILED] {failures}")
        return 1
    print("[SELFTEST OK] 三条判据正反两侧读数均符合预期")
    return 0


def main(argv: list[str]) -> int:
    _reconfigure()
    parser = argparse.ArgumentParser(description="检出被掩码文本覆盖的源码")
    parser.add_argument("--root", default=".", help="扫描根目录，默认当前目录")
    parser.add_argument("--self-test", action="store_true", help="跑构造样本自测")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()
    return run_check(Path(args.root).resolve())


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
