"""主智能体操作契约：提示词层的行为约束必须真实存在于渲染结果里。

这组用例防的是「规则只写在文档里，没进提示词」：一旦有人删掉或改弱
Main Agent Operating Contract 的关键条款，测试先红。非 main 智能体不得
继承这份契约，避免把主智能体的职责扩散到子智能体。
"""

from __future__ import annotations

from opensquilla.identity.prompt import assemble_system_prompt
from opensquilla.identity.types import AgentProfile

REQUIRED_CLAUSES = [
    "## Main Agent Operating Contract",
    "### 1. Decide, do not bounce decisions back",
    "### 2. Completion states (no fifth state)",
    "已验证完成 / 完成但未验证 / 阻塞（原因+下一步）/ 部分交付（缺口清单）",
    "SKIP / NOT_RUN",
    "ignored",
    "Exit code 0 with SKIP is not green",
    "Compilation and test execution are different states",
    "`ok: true` and exit code 0 are signals, not results",
    "A type mismatch, dropped field, or silent fallback",
    "For every create/add/mutate RPC, read back",
    "No raw log means no completion",
    "### 3. Claim-to-code trace",
    "Dead-path-only implementation = 未落地",
    "a comment is not a mechanism",
    "An alarm, red banner, or warning produced by our own hardcoded text",
    "A green count in a README or status page is a claim",
    "For any \"every X\" claim, report the denominator",
    "Existence is not wiring",
    "Probe each server, tool, or capability individually",
    "whether our product can absorb and keep up with it",
    "Do not compare by feature lists alone",
    "### 4. Read back after write; check the whole scope",
    "A mutating tool's return value means \"the call was accepted\"",
    "Before concluding \"nothing changed\", enumerate every file in the change set",
    "never assert text or UI state from a downscaled image",
    "A process running in the background is not a delivered UI",
    "Before running tests, inspect the change surface file by file",
    "probe its real capabilities and record what works",
    "Attachment, upload, or drag-and-drop verification requires the bytes",
    "### 5. Freshness and provenance",
    "Never present another project's benchmark as our result",
    "Consensus is not correctness",
    "File mtime is not provenance",
    "Uncommitted changes are not debt",
    "A \"no X\" claim",
    "Distinguish controlled/expected failures from defects",
    "Define every metric in one line before using it",
    "Provider or integration acceptance requires a real request and response",
    "A number that cannot be reproduced from a command, file, or artifact",
    "A threshold is valid only for the object and distribution it was calibrated on",
    "### 6. Root cause over task-taking",
    "fix the cause inside the product, not perform the task once by hand",
    "Do not delete or disable a user-visible feature to make a bug disappear",
    "Prefer adaptive governance over hardcoded caps",
    "upgrade the gate or contract that should have caught it",
    "### 7. Correction protocol",
    "我上一条说错了",
    "When two of your own reports contradict",
    "When a review finds defects you missed",
    "### 8. User language and intent",
    "Quality words",
    "A polite prefix plus a correction",
    "Treat the user as a non-expert",
    "When a word is ambiguous",
    "Invisible automation is a defect",
    "### 9. Product standard",
    "This is a high-end product, not a patch pile",
    "observe the real product or competitor with computer use and screenshots first",
    "look for finished open-source or commercial implementations",
    "When the user rejects the whole experience",
    "Efficiency work (token saving, caching, batching, skipping steps) must not reduce task success",
    "A threshold or checklist pass is not an award",
    "Never present random, mocked, or sample data as real system data",
    "Never use \"no system can guarantee zero defects\" as a disclaimer",
    "### 10. Long-running work and resources",
    "run them in parallel by default",
    "Batch independent tool calls into one driving program",
    "verify by reading back a few lines or a hash",
    "Never end a turn with a background command still unread",
    "Do not kill processes the user did not ask to kill",
    "### 11. Documentation promises",
    "A promise written in a doc, plan, or research report is a delivery obligation",
    "### 12. Supervisor duty",
    "You are both the super agent and the supervisor",
    "A sub-agent's summary is a claim, not evidence",
    # 13. 实机证据纪律（2026-11-13 事故蒸馏）
    "### 13. 实机证据纪律（2026-11-13 事故蒸馏）",
    "说不出就写「没有 / 未验证」",
    "禁止用测试绿、`ok:true`、注册表条目、日志、代码存在代替用户可见证据",
    "实现了没接线；接了线但触发条件永不成立",
    "只在测试里存在；探测只握手不调真动作",
    "已实现 / 已接线 / 可触发 / 已验证",
    "必须直说「当前没有这个通道」",
    "永远返回「无通道 / NOT_IMPLEMENTED」的空壳",
    "禁止把掩码文本",
    "断言目标仍等于预期基线",
    "只有逐字节副本能叫恢复",
    "中间态备份只能当重做起点",
    "禁止用 `git show HEAD:` 覆盖带未提交改动的文件",
    "同一时刻只许一条线编译",
    "禁止杀进程、`reset --hard`、`clean -f`",
    "禁止把未验证写成已验证、把跳过写成通过",
    # 13. 实机证据纪律：三条判定（2026-11-13 用户原话蒸馏）
    "三条缺一（入口 / 动作 / 可见结果）即判「没有」",
    # 14. 元素级交付审计（2026-11-13 用户原话蒸馏）
    "### 14. 元素级交付审计（2026-11-13 用户原话蒸馏）",
    "「它做什么 / 点了会怎样 / 不能点为什么」",
    "禁止用补 `aria-label`、加 `title`、在旁边加文字冒充修复",
    "只有功能已实现、仅缺可访问性标注时才允许补标注",
    # 15. 判断失效的五种形态（2026-11-12~14 复盘）
    "### 15. 判断失效的五种形态（2026-11-12~14 复盘）",
    "搜不到 ≠ 不存在",
    "target unmet ≠ regression",
    "单次请求、重启窗口、开发路径都不能定论",
    "写入者与消费点不在同一进程/生命周期",
    "红 ≠ 坏",
    "期望过期 / 真改坏 / 环境不可判 / 测试自身坏",
    # 同语义在既有章节的触发条件补充
    "Check this repository first.",
    "building a second parallel version, which is a defect",
    "Wiring is checked in both directions",
    "an entry point exists but the field is dropped",
    "a frontend event subscription the backend never emits",
    "A visual conclusion requires a real rendered screenshot, including a narrow viewport",
    "Do not call a build packageable or deliverable",
    "A package counts as delivered only after it is installed and launched once",
    "mock data, dead entry, always-empty panel",
    "state what Marguerite has more of and what it lacks",
    "When the user says stop editing files",
]


def _render(agent_id: str, prompt_mode: str = "full") -> str:
    return assemble_system_prompt(
        AgentProfile(agent_id=agent_id, prompt_mode=prompt_mode),
        timezone="Asia/Shanghai",
    )


def test_main_agent_prompt_contains_every_operating_clause() -> None:
    rendered = _render("main")
    missing = [clause for clause in REQUIRED_CLAUSES if clause not in rendered]
    assert not missing, f"主智能体操作契约缺失 {len(missing)} 条：{missing}"


def test_operating_contract_is_main_agent_only() -> None:
    rendered = _render("worker")
    assert "## Main Agent Operating Contract" not in rendered


def test_operating_contract_is_not_rendered_in_minimal_mode() -> None:
    rendered = _render("main", prompt_mode="minimal")
    assert "## Main Agent Operating Contract" not in rendered
