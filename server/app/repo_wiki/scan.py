"""项目地图（Repo Wiki）— 确定性仓库扫描。

设计见 ``docs/design/repo-wiki-design-2026-11-30.md``。

项目地图把“这项目由什么组成、业务怎么运转、代码之间怎么关联”
提前整理好：**Wiki 给人看，知识卡给 Agent 用，两者同时生成**。

本模块只做确定性的第一轮（项目整体分析）中机器能做的部分：
- 目录与技术栈清点（读真实文件，不猜）；
- Python 模块的 import 图（代码分析卡的“如何衔接”部分）；
- 入口点清点（``if __name__ == "__main__"``、Tauri 命令标记等文本出现）。

第二轮业务逻辑分析与第三轮深度文档须由 Agent 再做、人工逐份核对
后才能入库——本模块绝不编造业务含义：业务知识卡只留“待人工填写”
位，见 ``cards.py``。

纯标准库，无网络、无模型调用，可直接 pytest。
"""

from __future__ import annotations

import ast
import json
from dataclasses import dataclass, field
from pathlib import Path

SKIP_DIRS = {
    ".git", "__pycache__", "node_modules", "target", "dist", "build",
    ".venv", "venv", ".idea", ".vscode",
}

CODE_EXTS = {".py", ".rs", ".ts", ".tsx", ".vue", ".js", ".html", ".css", ".md"}


@dataclass
class ModuleInfo:
    """一个代码文件的清点结果。只记可验证的事实。"""

    path: str
    language: str
    lines: int
    imports: list[str] = field(default_factory=list)
    entry_points: list[str] = field(default_factory=list)


@dataclass
class ProjectMap:
    """一次扫描的项目地图（第一轮：项目整体分析）。"""

    root: str
    files: list[ModuleInfo] = field(default_factory=list)
    tech_stack: list[str] = field(default_factory=list)

    def modules_by_language(self) -> dict[str, int]:
        counts: dict[str, int] = {}
        for f in self.files:
            counts[f.language] = counts.get(f.language, 0) + 1
        return counts

    def to_dict(self) -> dict:
        return {
            "root": self.root,
            "tech_stack": self.tech_stack,
            "files": [
                {
                    "path": f.path,
                    "language": f.language,
                    "lines": f.lines,
                    "imports": f.imports,
                    "entry_points": f.entry_points,
                }
                for f in self.files
            ],
        }


def _language(suffix: str) -> str:
    return {
        ".py": "python", ".rs": "rust", ".ts": "typescript",
        ".tsx": "typescript", ".vue": "vue", ".js": "javascript",
        ".html": "html", ".css": "css", ".md": "markdown",
    }.get(suffix, "other")


def _python_imports(source: str) -> list[str]:
    try:
        tree = ast.parse(source)
    except SyntaxError:
        return []
    names: list[str] = []
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            names.extend(a.name.split(".")[0] for a in node.names)
        elif isinstance(node, ast.ImportFrom) and node.module:
            names.append(node.module.split(".")[0])
    return sorted(set(names))


def _entry_points(path: Path, text: str) -> list[str]:
    found: list[str] = []
    if path.suffix == ".py" and '__name__ == "__main__"' in text:
        found.append("python-main")
    if "#[tauri::command]" in text:
        found.append("tauri-command")
    if "defineConfig" in text and path.suffix in {".ts", ".js"}:
        found.append("config")
    return found


def _detect_stack(root: Path, files: list[ModuleInfo]) -> list[str]:
    stack: list[str] = []
    if (root / "Cargo.toml").exists():
        stack.append("rust/cargo")
    if (root / "package.json").exists():
        stack.append("node/npm")
    if (root / "pyproject.toml").exists() or (root / "requirements.txt").exists():
        stack.append("python")
    if (root / "tauri.conf.json").exists():
        stack.append("tauri")
    langs = {f.language for f in files}
    if "vue" in langs:
        stack.append("vue")
    return stack


def scan_project(root: str | Path) -> ProjectMap:
    """扫描一个仓库根目录，返回项目地图。只读文件，不写任何东西。"""
    root_path = Path(root)
    if not root_path.is_dir():
        raise ValueError(f"not a directory: {root}")
    modules: list[ModuleInfo] = []
    for path in sorted(root_path.rglob("*")):
        if not path.is_file():
            continue
        if any(part in SKIP_DIRS for part in path.parts):
            continue
        if path.suffix not in CODE_EXTS:
            continue
        try:
            text = path.read_text(encoding="utf-8")
        except (UnicodeDecodeError, OSError):
            continue
        rel = str(path.relative_to(root_path))
        imports = _python_imports(text) if path.suffix == ".py" else []
        modules.append(ModuleInfo(
            path=rel,
            language=_language(path.suffix),
            lines=text.count("\n") + (1 if text else 0),
            imports=imports,
            entry_points=_entry_points(path, text),
        ))
    project = ProjectMap(root=str(root_path), files=modules)
    project.tech_stack = _detect_stack(root_path, modules)
    return project


def save_project_map(project: ProjectMap, path: str | Path) -> Path:
    target = Path(path)
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(
        json.dumps(project.to_dict(), ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    return target
