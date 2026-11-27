#!/usr/bin/env python3
"""Inspect AI 适配器骨架（需要 `pip install inspect-ai`）。

设计：复用 `terminal20.jsonl` 的题目与判定命令，不复制题面。
- 数据集：`instruction` 作为输入；`metadata` 带 `setup` / `check`；
- 求解器：交给 Inspect 的 bash 工具/agent 在题目目录里执行；
- 评分器：由 **评分器** 执行题目自带的 `check`，agent 不能改判定。

注意：Inspect 默认在 Docker sandbox 里跑；本题集的 `setup/check` 只依赖
bash/coreutils/python，镜像里需有这些。没有 `inspect-ai` 时本文件不应被当作
「已跑通」——`README.md` 会明确区分「本地 runner 已跑」与「Inspect 未安装」。
"""

from __future__ import annotations

import json
from pathlib import Path

from inspect_ai import Task, task
from inspect_ai.dataset import Sample
from inspect_ai.scorer import Score, Target, accuracy, scorer, stderr
from inspect_ai.solver import basic_agent
from inspect_ai.tool import bash

HERE = Path(__file__).resolve().parent


def load_samples() -> list[Sample]:
    samples = []
    for line in (HERE / "terminal20.jsonl").read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        case = json.loads(line)
        samples.append(
            Sample(
                id=case["id"],
                input=case["instruction"],
                target="task completed",
                metadata={
                    "setup": case["setup"],
                    "check": case["check"],
                    "category": case["category"],
                },
            )
        )
    return samples


@scorer(metrics=[accuracy(), stderr()])
def terminal_check():
    """执行题目自带 check；只有 exit 0 才算通过。"""

    async def score(state, target: Target) -> Score:
        from inspect_ai.util import sandbox

        check = str(state.metadata.get("check", ""))
        if not check:
            return Score(value=0.0, explanation="no check command")
        result = await sandbox().exec(["bash", "-lc", check], timeout=60)
        ok = result.returncode == 0
        return Score(
            value=1.0 if ok else 0.0,
            explanation=(result.stdout + "\n" + result.stderr)[-1200:],
        )

    return score


@task
def terminal20() -> Task:
    return Task(
        dataset=load_samples(),
        # `basic_agent` 是 Inspect 自带的「模型 + bash 工具」回路；
        # 题目目录由 sandbox 决定，运行前请把 fixture 文件放进 sandbox。
        solver=basic_agent(tools=[bash()]),
        scorer=terminal_check(),
        sandbox="docker",
    )
