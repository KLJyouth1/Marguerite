#!/usr/bin/env python3
"""生成 `terminal20.jsonl`：20 条 CLI 任务 + 参考解 + 判定命令。

这些题目**不是 Terminal-Bench 官方题集**，而是按同一形态（自然语言指令 →
在临时目录里执行 shell → 机器判定）抽取的本地子集，用来先把评测管线跑通。
官方 Terminal-Bench 的题目/镜像接入见 `README.md` 的适配器说明。
"""

from __future__ import annotations

import json
from pathlib import Path

HERE = Path(__file__).resolve().parent

CASES = [
    {
        "id": "t01-create-file",
        "category": "files",
        "instruction": "在当前目录创建 hello.txt，内容恰好一行 hello。",
        "setup": "",
        "solution": "printf 'hello\\n' > hello.txt",
        "check": "grep -qx 'hello' hello.txt",
    },
    {
        "id": "t02-append-line",
        "category": "files",
        "instruction": "向 log.txt 追加一行 b，保留原有内容。",
        "setup": "printf 'a\\n' > log.txt",
        "solution": "printf 'b\\n' >> log.txt",
        "check": "[ \"$(wc -l < log.txt | tr -d ' ')\" = 2 ] && grep -qx a log.txt && grep -qx b log.txt",
    },
    {
        "id": "t03-count-lines",
        "category": "text",
        "instruction": "统计 input.txt 的行数，把数字写入 count.txt（不要额外文字）。",
        "setup": "printf 'a\\nb\\nc\\n' > input.txt",
        "solution": "wc -l < input.txt | tr -d ' ' > count.txt",
        "check": "[ \"$(cat count.txt)\" = 3 ]",
    },
    {
        "id": "t04-grep-errors",
        "category": "text",
        "instruction": "把 app.log 中所有包含 ERROR 的行写入 errors.txt。",
        "setup": "printf 'INFO ok\\nERROR disk\\nWARN slow\\nERROR net\\n' > app.log",
        "solution": "grep ERROR app.log > errors.txt",
        "check": "[ \"$(wc -l < errors.txt | tr -d ' ')\" = 2 ] && grep -q 'ERROR disk' errors.txt",
    },
    {
        "id": "t05-sort-unique",
        "category": "text",
        "instruction": "对 names.txt 去重并排序，结果写入 unique.txt。",
        "setup": "printf 'b\\na\\nb\\nc\\na\\n' > names.txt",
        "solution": "sort -u names.txt > unique.txt",
        "check": "[ \"$(wc -l < unique.txt | tr -d ' ')\" = 3 ] && [ \"$(head -1 unique.txt)\" = a ]",
    },
    {
        "id": "t06-json-field",
        "category": "json",
        "instruction": "从 data.json 读取 name 字段，把值写入 name.txt。",
        "setup": "printf '{\"name\":\"marguerite\",\"version\":1}\\n' > data.json",
        "solution": "python -c \"import json;print(json.load(open('data.json'))['name'])\" > name.txt",
        "check": "[ \"$(cat name.txt)\" = marguerite ]",
    },
    {
        "id": "t07-rename",
        "category": "files",
        "instruction": "把 old.txt 重命名为 new.txt，内容保持不变。",
        "setup": "printf 'keep-me\\n' > old.txt",
        "solution": "mv old.txt new.txt",
        "check": "[ ! -e old.txt ] && grep -qx keep-me new.txt",
    },
    {
        "id": "t08-cut-column",
        "category": "text",
        "instruction": "取 data.csv 第二列（逗号分隔），每行一个值写入 values.txt。",
        "setup": "printf 'a,1\\nb,2\\nc,3\\n' > data.csv",
        "solution": "cut -d, -f2 data.csv > values.txt",
        "check": "[ \"$(cat values.txt | tr '\\n' ',')\" = '1,2,3,' ]",
    },
    {
        "id": "t09-awk-sum",
        "category": "text",
        "instruction": "计算 nums.txt 中每行整数之和，把结果写入 sum.txt。",
        "setup": "printf '1\\n2\\n3\\n' > nums.txt",
        "solution": "awk '{s+=$1} END{print s}' nums.txt > sum.txt",
        "check": "[ \"$(cat sum.txt)\" = 6 ]",
    },
    {
        "id": "t10-uppercase",
        "category": "text",
        "instruction": "把 in.txt 转成大写，结果写入 out.txt。",
        "setup": "printf 'scnet\\nagent\\n' > in.txt",
        "solution": "tr '[:lower:]' '[:upper:]' < in.txt > out.txt",
        "check": "grep -qx SCNET out.txt && grep -qx AGENT out.txt",
    },
    {
        "id": "t11-recursive-grep",
        "category": "files",
        "instruction": "在 tree/ 下查找包含 needle 的文件，把文件路径写入 hits.txt（每行一个）。",
        "setup": "mkdir -p tree/a tree/b; printf 'needle\\n' > tree/a/x.txt; printf 'none\\n' > tree/b/y.txt",
        "solution": "grep -rl needle tree > hits.txt",
        "check": "[ \"$(wc -l < hits.txt | tr -d ' ')\" = 1 ] && grep -q 'tree/a/x.txt' hits.txt",
    },
    {
        "id": "t12-largest-file",
        "category": "files",
        "instruction": "找出 current/ 下最大的文件，把文件名（不含路径）写入 largest.txt。",
        "setup": "mkdir -p current; printf '1234567890' > current/big.bin; printf 'x' > current/small.bin",
        "solution": "find current -type f -printf '%s %p\\n' | sort -nr | head -1 | sed 's#.*/##' > largest.txt",
        "check": "[ \"$(cat largest.txt)\" = big.bin ]",
    },
    {
        "id": "t13-base64",
        "category": "text",
        "instruction": "解码 encoded.txt 中的 base64 内容，把原文写入 decoded.txt。",
        "setup": "printf 'scnet' | base64 > encoded.txt",
        "solution": "base64 -d < encoded.txt > decoded.txt",
        "check": "[ \"$(cat decoded.txt)\" = scnet ]",
    },
    {
        "id": "t14-sed-replace",
        "category": "text",
        "instruction": "把 config.txt 中的 localhost 全部替换为 127.0.0.1，结果写入 fixed.txt。",
        "setup": "printf 'host=localhost\\nurl=http://localhost:8080\\n' > config.txt",
        "solution": "sed 's/localhost/127.0.0.1/g' config.txt > fixed.txt",
        "check": "grep -q 'host=127.0.0.1' fixed.txt && ! grep -q localhost fixed.txt",
    },
    {
        "id": "t15-awk-prefix",
        "category": "text",
        "instruction": "给 input.txt 的每一行加上前缀 line:，结果写入 prefixed.txt。",
        "setup": "printf 'a\\nb\\n' > input.txt",
        "solution": "awk '{print \"line:\" $0}' input.txt > prefixed.txt",
        "check": "grep -qx 'line:a' prefixed.txt && grep -qx 'line:b' prefixed.txt",
    },
    {
        "id": "t16-numeric-sort",
        "category": "text",
        "instruction": "按数值升序排序 numbers.txt，结果写入 sorted.txt。",
        "setup": "printf '10\\n2\\n1\\n' > numbers.txt",
        "solution": "sort -n numbers.txt > sorted.txt",
        "check": "[ \"$(cat sorted.txt | tr '\\n' ',')\" = '1,2,10,' ]",
    },
    {
        "id": "t17-drop-blank",
        "category": "text",
        "instruction": "删除 input.txt 中的空行，结果写入 compact.txt。",
        "setup": "printf 'a\\n\\nb\\n\\n\\nc\\n' > input.txt",
        "solution": "grep -v '^$' input.txt > compact.txt",
        "check": "[ \"$(wc -l < compact.txt | tr -d ' ')\" = 3 ]",
    },
    {
        "id": "t18-count-words",
        "category": "text",
        "instruction": "统计 input.txt 的单词数，把数字写入 words.txt。",
        "setup": "printf 'one two three\\nfour five\\n' > input.txt",
        "solution": "wc -w < input.txt | tr -d ' ' > words.txt",
        "check": "[ \"$(cat words.txt)\" = 5 ]",
    },
    {
        "id": "t19-compare-files",
        "category": "files",
        "instruction": "比较 a.txt 与 b.txt；若内容相同，把 same 写入 result.txt。",
        "setup": "printf 'x\\n' > a.txt; printf 'x\\n' > b.txt",
        "solution": "cmp -s a.txt b.txt && printf 'same\\n' > result.txt",
        "check": "[ \"$(cat result.txt)\" = same ]",
    },
    {
        "id": "t20-exit-code",
        "category": "shell",
        "instruction": "运行命令 false，把它的退出码写入 code.txt。",
        "setup": "",
        "solution": "false || printf '%s\\n' \"$?\" > code.txt",
        "check": "[ \"$(cat code.txt)\" = 1 ]",
    },
]


def main() -> int:
    out = HERE / "terminal20.jsonl"
    with out.open("w", encoding="utf-8", newline="\n") as handle:
        for case in CASES:
            handle.write(json.dumps(case, ensure_ascii=False) + "\n")
    print(f"wrote {len(CASES)} cases -> {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
