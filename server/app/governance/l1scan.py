"""管控 L1 自动扫描器 —— 服务端模块（纯标准库，无 I/O、无网络）。

D-08 落地（2026-11-30，闭环审计断点）：此前只有人工上报入口
``POST /review/{kind}/{item_id}/l1``（附证据的手工核对），没有扫描
执行体；本模块是真正的执行体，由
``POST /review/{kind}/{item_id}/l1/scan`` 调用，结果经
``engine.run_l1_scan`` 走同一 ``l1_screen`` 入口记录——失败直接拒，
不进人工队列（``rules.L1_CHECKS`` 四项，任一失败即 ``auto_rejected``）。

校验模式复用花圃 ``gardenL1Scan.ts``（同一套高置信密钥模式串与
manifest 校验形状），但这是独立的服务端实现：花圃那套是前端纯函数，
只扫花圃发布表单；本模块扫的是提交进管控审核队列的 Skill / Demo，
跑在服务端，不依赖任何前端代码。

四项关卡与证据来源（诚实边界，写死在这里）：
- ``manifest_ok``：manifest 是 JSON 对象；必填 id / name / version /
  kind 齐全且格式合法（id ``^[a-z0-9][a-z0-9-]{2,63}$``、version
  ``x.y.z``）；manifest 里出现的外网 URL 主机必须在
  ``external_calls`` 里声明（文档类字段 doc / documentation /
  homepage 里的链接除外）。Skill 必须提供 manifest；Demo 不跑代码，
  不提供 manifest 时本项记“不适用”而不是否决。
- ``permission_list_ok``：manifest.permissions 非空，每项有 scope 与
  长度 ≥ 8 的理由（理由过短视为含糊，直接拒）。Demo 不跑代码，
  本项记“不适用”。
- ``secret_scan_ok``：递归扫描 manifest 全部字符串字段 + 提交附带
  的正文（SKILL.md / README 摘要等），命中高置信密钥模式即拒。
  输出只写模式 id 与字段路径，绝不回显命中原文（命中串本身可能
  就是凭证）。
- ``tests_passed``：只认提交者附带的测试报告文本——报告须含通过标记
  （如 ``12 passed``），且不得含失败标记（``N failed`` / ``FAILED`` /
  ``Traceback``）；未附报告即失败。扫描器不跑测试、不编造测试结果：
  “报告未见通过标记”就是失败，不是“推测通过”。

本模块不读库、不写库、不调引擎：纯函数，输入即输出；持久化与状态
机流转在 ``engine.run_l1_scan`` 里做。
"""

from __future__ import annotations

import json
import re

from . import rules

# 权限理由最短长度（与 gardenL1Scan.ts 同值）：低于此值视为含糊。
PERMISSION_REASON_MIN_LENGTH = 8

_ID_RE = re.compile(r"^[a-z0-9][a-z0-9-]{2,63}$")
_VERSION_RE = re.compile(r"^\d+\.\d+\.\d+$")
_URL_RE = re.compile(r"https?://[^\s\"'<>]+")
_HOST_RE = re.compile(r"^[a-z0-9][a-z0-9.-]*[a-z0-9]$", re.IGNORECASE)
_PASSED_RE = re.compile(r"\b\d+\s+passed\b", re.IGNORECASE)
_FAILED_COUNT_RE = re.compile(r"\b([1-9]\d*)\s+failed\b", re.IGNORECASE)

# 文档类字段：里面的 URL 是文档链接，不算“未声明的外网调用”。
_DOC_FIELDS = {"doc", "documentation", "homepage", "url", "source_url"}

# 密钥检测模式（与 gardenL1Scan.ts 同一套高置信模式；只列模式串，
# 模式串本身不是凭证。命中时只输出模式 id 与字段路径，不回显原文）。
SECRET_PATTERNS: tuple[tuple[str, re.Pattern[str]], ...] = (
    ("github-pat", re.compile(r"ghp_[A-Za-z0-9]{20,}")),
    ("github-fine-grained-pat",
     re.compile(r"github_pat_[A-Za-z0-9_]{20,}")),
    ("openai-key", re.compile(r"sk-(?:proj-|ant-)?[A-Za-z0-9_-]{20,}")),
    ("anthropic-key", re.compile(r"sk-ant-[A-Za-z0-9_-]{10,}")),
    ("aws-access-key", re.compile(r"AKIA[0-9A-Z]{16}")),
    ("slack-token", re.compile(r"xox[baprs]-[A-Za-z0-9-]{10,}")),
    ("pem-private-key",
     re.compile(r"-----BEGIN (?:RSA |EC |OPENSSH |PGP )?PRIVATE KEY-----")),
    ("api-key-assignment",
     re.compile(r"api[_-]?key\s*[:=]\s*['\"][^'\"]{8,}['\"]",
                re.IGNORECASE)),
    ("password-assignment",
     re.compile(r"password\s*[:=]\s*['\"][^'\"]+['\"]", re.IGNORECASE)),
    ("token-assignment",
     re.compile(r"(?:access[_-]?)?token\s*[:=]\s*['\"][^'\"]{16,}['\"]",
                re.IGNORECASE)),
    ("bearer-token", re.compile(r"Bearer\s+[A-Za-z0-9._-]{20,}")),
)

_MANIFEST_KINDS = ("skill", "template", "mcp-service")


def _is_record(value: object) -> bool:
    return isinstance(value, dict)


def collect_string_fields(value: object, path: str = "$") -> list[tuple[str, str]]:
    """递归收集全部字符串字段，返回 [(字段路径, 值)]。"""
    out: list[tuple[str, str]] = []
    if isinstance(value, str):
        out.append((path, value))
    elif isinstance(value, list):
        for i, item in enumerate(value):
            out.extend(collect_string_fields(item, f"{path}[{i}]"))
    elif isinstance(value, dict):
        for key, item in value.items():
            out.extend(collect_string_fields(item, f"{path}.{key}"))
    return out


def _host_of(url: str) -> str | None:
    host = url.split("://", 1)[-1].split("/", 1)[0].split(":", 1)[0]
    host = host.strip().lower()
    return host if _HOST_RE.match(host) else None


def _check_manifest(kind: str, manifest: object) -> tuple[bool, str]:
    """manifest_ok：形状 + 必填 + 格式 + 未声明外网调用。"""
    if kind == "demo" and manifest is None:
        return True, "不适用：作品不跑代码，未提供 manifest，不否决。"
    if not _is_record(manifest):
        return False, "manifest 必须是 JSON 对象。"
    assert isinstance(manifest, dict)
    missing = [k for k in ("id", "name", "version", "kind")
               if not isinstance(manifest.get(k), str)
               or not str(manifest[k]).strip()]
    if missing:
        return False, f"manifest 缺必填字段：{'、'.join(missing)}。"
    if not _ID_RE.match(str(manifest["id"])):
        return False, "manifest id 格式非法（须为 3–64 位小写字母 / 数字 / 连字符）。"
    if not _VERSION_RE.match(str(manifest["version"])):
        return False, "manifest version 格式非法（须为 x.y.z）。"
    if str(manifest["kind"]) not in _MANIFEST_KINDS and kind == "skill":
        return False, f"manifest kind 非法：{manifest['kind']}。"
    if not isinstance(manifest.get("description"), str) \
            or not str(manifest["description"]).strip():
        return False, "manifest 缺 description（须一句话说明用途）。"
    declared: set[str] = set()
    raw_calls = manifest.get("external_calls")
    if isinstance(raw_calls, list):
        declared = {str(h).strip().lower() for h in raw_calls if str(h).strip()}
    undeclared: list[str] = []
    for path, value in collect_string_fields(manifest):
        leaf = path.rsplit(".", 1)[-1].lower()
        if leaf in _DOC_FIELDS:
            continue
        for url in _URL_RE.findall(value):
            host = _host_of(url)
            if host and host not in declared and host not in undeclared:
                undeclared.append(host)
    if undeclared:
        return False, ("出现未声明的外网调用主机："
                       + "、".join(undeclared)
                       + "（须在 external_calls 里声明）。")
    return True, "manifest 校验通过。"


def _check_permissions(kind: str, manifest: object) -> tuple[bool, str]:
    """permission_list_ok：权限清单逐项有理由。"""
    if kind == "demo":
        return True, "不适用：作品不跑代码，无权限清单。"
    if not _is_record(manifest):
        return False, "无 manifest，无法校验权限清单。"
    assert isinstance(manifest, dict)
    perms = manifest.get("permissions")
    if not isinstance(perms, list) or not perms:
        return False, "权限清单为空：须逐项列出所需权限并写清理由。"
    for i, perm in enumerate(perms):
        if not _is_record(perm):
            return False, f"权限第 {i + 1} 项不是对象。"
        assert isinstance(perm, dict)
        if not isinstance(perm.get("scope"), str) or not perm["scope"].strip():
            return False, f"权限第 {i + 1} 项缺 scope。"
        reason = perm.get("reason")
        if not isinstance(reason, str) \
                or len(reason.strip()) < PERMISSION_REASON_MIN_LENGTH:
            return False, (f"权限第 {i + 1} 项理由过短（须 ≥ "
                           f"{PERMISSION_REASON_MIN_LENGTH} 字）视为含糊。")
    return True, f"权限清单 {len(perms)} 项均有理由。"


def _check_secrets(manifest: object, content: str) -> tuple[bool, str]:
    """secret_scan_ok：高置信密钥模式扫描（只报模式 id 与字段路径）。"""
    fields = collect_string_fields(manifest) if manifest is not None else []
    if content:
        fields.append(("$content", content))
    hits: list[str] = []
    for pattern_id, pattern in SECRET_PATTERNS:
        for path, value in fields:
            # 同一模式同一字段只记一次；命中原文绝不进输出。
            if pattern.search(value):
                hits.append(f"{pattern_id}@{path}")
    # 去重并按模式 id 排序，保证输出稳定。
    hits = sorted(set(hits))
    if hits:
        return False, "密钥扫描命中：" + "、".join(hits) + "。"
    return True, "密钥扫描 0 命中。"


def _check_tests(kind: str, test_report: str | None) -> tuple[bool, str]:
    """tests_passed：只认附带的测试报告文本，不跑测试、不编造结果。"""
    if kind == "demo":
        return True, "不适用：作品不跑代码，无测试报告要求。"
    if not test_report or not test_report.strip():
        return False, "未附测试报告：测试必须通过，须附测试输出作证据。"
    report = test_report.strip()
    if _FAILED_COUNT_RE.search(report) or "FAILED" in report \
            or "Traceback" in report:
        return False, "测试报告含失败标记（failed / FAILED / Traceback）。"
    if _PASSED_RE.search(report) or "PASS" in report \
            or re.search(r"\bOK\b", report):
        return True, "测试报告含通过标记。"
    return False, "测试报告未见通过标记（如“12 passed”）。"


def scan_submission(*, kind: str, manifest: object = None,
                    content: str = "", test_report: str | None = None) -> dict:
    """扫描一次提交：返回 {passed, checks, details, failures, evidence}。

    ``checks`` 的键就是 ``rules.L1_CHECKS`` 四项，可直接喂给
    ``engine.l1_screen``；``evidence`` 是写进审计的扫描摘要（不含任何
    命中原文）。``kind`` 只能是 ``"skill"`` 或 ``"demo"``。
    """
    if kind not in ("skill", "demo"):
        raise ValueError(f"kind 只能是 skill 或 demo：{kind}")
    checks: dict[str, bool] = {}
    details: dict[str, str] = {}
    checks["manifest_ok"], details["manifest_ok"] = _check_manifest(
        kind, manifest)
    checks["permission_list_ok"], details["permission_list_ok"] = (
        _check_permissions(kind, manifest))
    checks["secret_scan_ok"], details["secret_scan_ok"] = _check_secrets(
        manifest, content or "")
    checks["tests_passed"], details["tests_passed"] = _check_tests(
        kind, test_report)
    failed = [name for name in rules.L1_CHECKS if not checks[name]]
    passed = not failed
    summary = "；".join(
        f"{rules.L1_CHECK_NAMES[name]}{'通过' if checks[name] else '失败'}"
        for name in rules.L1_CHECKS)
    evidence = (f"L1 自动扫描（服务端 l1scan.py）：{summary}。"
                + ("" if passed else "失败项：" + "、".join(
                    details[name] for name in failed)))
    return {
        "passed": passed,
        "checks": checks,
        "details": details,
        "failures": [rules.L1_CHECK_NAMES[name] for name in failed],
        "evidence": evidence,
    }


def scan_manifest_json(raw: str) -> dict:
    """把请求里带来的 manifest 文本解析成对象：解析失败即返回
    ``{"ok": False, "error": ...}``，调用方按 422 回绝，不猜测。"""
    try:
        parsed = json.loads(raw)
    except (ValueError, TypeError) as exc:
        return {"ok": False, "error": f"manifest 不是合法 JSON：{exc}"}
    return {"ok": True, "manifest": parsed}
