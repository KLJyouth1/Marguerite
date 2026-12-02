# -*- coding: utf-8 -*-
"""为 knowledge_card.rs 生成可独立编译的验证副本（剥离 serde/anyhow）。

一次性辅助工具：副本与宏/桩都写进 webui/node_modules（gitignore 内），
仓库本体不动。
"""
import re
import sys
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")

REPO = Path(__file__).resolve().parent.parent.parent
SRC = REPO / "core" / "src" / "kb" / "knowledge_card.rs"
OUT_DIR = REPO / "webui" / "node_modules" / "rustcheck"
OUT_DIR.mkdir(exist_ok=True)
OUT = OUT_DIR / "knowledge_card_check.rs"

src = SRC.read_text(encoding="utf-8")
src = src.replace("use anyhow::{bail, Result};\n", "")
src = src.replace("use serde::{Deserialize, Serialize};\n", "")
src = re.sub(r",? Serialize, Deserialize\)", ")", src)
src = re.sub(r'^#\[serde\([^)]*\)\]$', '', src, flags=re.MULTILINE)
src = src.replace("anyhow::anyhow!(", "format!(")
header = """pub type Result<T> = std::result::Result<T, String>;
macro_rules! bail {
    ($($arg:tt)*) => { return Err(format!($($arg)*)) };
}

"""
# 插在模块文档注释之后、第一个 use 之前（inner doc 必须保持在文件最前）。
lines = src.split("\n")
first_item = next(i for i, ln in enumerate(lines) if ln.startswith("use "))
lines[first_item:first_item] = header.split("\n")
src = "\n".join(lines)
OUT.write_text(src, encoding="utf-8", newline="\n")
print(f"[OK] wrote {OUT}")
