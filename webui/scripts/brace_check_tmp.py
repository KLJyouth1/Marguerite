# -*- coding: utf-8 -*-
"""轻量括号配平检查（忽略字符串 / 字符 / 注释）。一次性辅助工具。"""
import sys

sys.stdout.reconfigure(encoding="utf-8")


def balance(path: str) -> str:
    src = open(path, encoding="utf-8").read()
    depth = 0
    line = 1
    in_str = in_char = in_lc = in_bc = esc = False
    i = 0
    while i < len(src):
        c = src[i]
        if c == "\n":
            line += 1
        if in_lc:
            if c == "\n":
                in_lc = False
        elif in_bc:
            if c == "*" and i + 1 < len(src) and src[i + 1] == "/":
                in_bc = False
                i += 1
        elif in_str:
            if esc:
                esc = False
            elif c == "\\":
                esc = True
            elif c == '"':
                in_str = False
        elif in_char:
            if esc:
                esc = False
            elif c == "\\":
                esc = True
            elif c == "'":
                in_char = False
        else:
            if c == "/" and i + 1 < len(src) and src[i + 1] == "/":
                in_lc = True
                i += 1
            elif c == "/" and i + 1 < len(src) and src[i + 1] == "*":
                in_bc = True
                i += 1
            elif c == '"':
                in_str = True
            elif c == "'":
                in_char = True
            elif c == "{":
                depth += 1
            elif c == "}":
                depth -= 1
                if depth < 0:
                    return f"{path}: UNBALANCED at line {line}"
        i += 1
    return f"{path}: depth={depth}"


for p in sys.argv[1:]:
    print(balance(p))
