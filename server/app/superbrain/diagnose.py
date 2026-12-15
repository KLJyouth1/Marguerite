"""A2 诊断器（超脑 Phase 1，设计稿 §4 A2）。

把探针异常 + 日志 + 最近变更拼成“最可能的原因 + 验证方法”。

红线（设计稿 §4 A2 / §10）：
- 只读不写：不修东西，修东西走 A3/A4 与审批流。
- 不直接调用任何模型：规则库先行；模型只用来给规则结果写人话摘要，
  本模块不调模型、不拼提示词。
- 诊断结论必须附证据（日志行、trace ID、时间戳）；无证据的诊断标
  “未确诊”，不猜原因。
- 不读密钥明文：验证步骤只读“配没配”（如读 .env 的存在性），不读值。
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from datetime import datetime, timezone
from typing import Optional

from .watchdog import DOWN, DEGRADED, OK, ProbeResult

UNCONFIRMED = "未确诊"


@dataclass(frozen=True)
class DiagnosisRule:
    """一条规则：错误指纹 → 最可能原因 → 验证步骤。"""

    fingerprint: str  # 错误码或日志子串（大小写不敏感子串匹配）
    cause: str
    verify_steps: tuple[str, ...]
    severity: str = "high"  # high / medium / low
    related_probe: str = ""


# 规则库：指纹取自真实故障（2026-12-08 保存 500 诊断、官网审计），
# 不编造不存在的错误码。新增规则只加条目，不改匹配语义。
RULES: tuple[DiagnosisRule, ...] = (
    DiagnosisRule(
        fingerprint="GW_SECRET_KEY_MISSING",
        cause="服务器未配置 GW_SECRET_KEY（或短于 16 字符），"
              "vault 渠道密钥与 GitHub App 凭据无法加密保存，"
              "seal() 抛 500。",
        verify_steps=(
            "只读检查 server/.env 是否存在 GW_SECRET_KEY 一行（只看有无，不读值）",
            "看启动日志有无“网关密钥库未启用”一行",
            "在 server/.env 补 GW_SECRET_KEY（openssl rand -base64 48）后重启后端，"
            "再点一次保存验证",
        ),
        severity="high", related_probe="vault",
    ),
    DiagnosisRule(
        fingerprint="CREDENTIAL_SECRET_REQUIRED",
        cause="选了 vault 加密保存，但没有填 API Key：渠道落库时无密钥可用。",
        verify_steps=(
            "确认新建/更新渠道时 credential_kind 是否为 vault",
            "vault 形态必须在页面填入 API Key 后再保存",
        ),
        severity="medium", related_probe="vault",
    ),
    DiagnosisRule(
        fingerprint="MODEL_NOT_ROUTABLE",
        cause="已上架模型没有任何已启用渠道声明它（routes_for_model() 为空），"
              "不是代码 bug，是渠道数据缺口。",
        verify_steps=(
            "查管理台模型页：该模型是否有渠道声明了相同的 public_id",
            "新建或启用一个上游渠道，并在其 models 里声明该模型",
            "保存前探测（/api/admin/model-flow/probe）应返回 ok",
        ),
        severity="high", related_probe="gateway",
    ),
    DiagnosisRule(
        fingerprint="ORG_QUOTA_NOT_CONFIGURED",
        cause="组织未配置配额，默认拦截（409）。",
        verify_steps=(
            "查组织配额配置是否存在",
            "按 2026-11-30 决议为组织配置配额后再重试",
        ),
        severity="medium", related_probe="api_health",
    ),
    DiagnosisRule(
        fingerprint="no such table",
        cause="数据库表缺失：启动迁移未跑完，或库文件不是当前版本的库。",
        verify_steps=(
            "查启动日志的迁移段是否报错",
            "确认 MARGUERITE_AUTO_MIGRATE 是否被关掉",
            "用备份恢复到测试环境验证，不直接在生产库上建表",
        ),
        severity="high", related_probe="api_health",
    ),
    DiagnosisRule(
        fingerprint="database is locked",
        cause="SQLite 写锁竞争：并发写或长事务占住了库。",
        verify_steps=(
            "查同一时段的慢请求与长事务日志",
            "确认网关 busy_timeout 配置（默认 30 秒）是否被改小",
        ),
        severity="medium", related_probe="api_health",
    ),
    DiagnosisRule(
        fingerprint="SMTP",
        cause="邮件通道异常：配置未验证或上游 SMTP 不可达，验证邮件发不出去。",
        verify_steps=(
            "看启动日志的邮件配置检查行（mode/ready）",
            "看探针 smtp 的 banner 与连通性证据",
            "用管理台邮件测试（只发测试邮件，不改配置）验证",
        ),
        severity="medium", related_probe="smtp",
    ),
    DiagnosisRule(
        fingerprint="certificate has expired",
        cause="TLS 证书已过期：浏览器与上游都会拒绝连接。",
        verify_steps=(
            "看探针 cert / upstream_tls 的剩余天数证据",
            "检查 Let's Encrypt 续期定时任务是否在跑",
        ),
        severity="high", related_probe="cert",
    ),
    DiagnosisRule(
        fingerprint="429",
        cause="上游或自身限流：请求被限速（GitHub API 429 即属此类，"
              "限流解除前停止重试）。",
        verify_steps=(
            "确认 429 来自哪一方（响应头 / 日志里的调用方）",
            "停止重试，等限流窗口过去；不要换接口绕过",
        ),
        severity="medium", related_probe="gateway",
    ),
    DiagnosisRule(
        fingerprint="disk",
        cause="磁盘水位告警：空间不足会导致写库、写日志、备份全部失败。",
        verify_steps=(
            "看探针 disk 的 used_pct 与 free_bytes 证据",
            "走 A3 维护器的清理预案（只清明确临时目录，须审批）",
        ),
        severity="high", related_probe="disk",
    ),
)


@dataclass(frozen=True)
class Diagnosis:
    """一次诊断结论：有证据才给原因，无证据即“未确诊”。"""

    verdict: str  # 原因文本，或 "未确诊"
    rule: Optional[DiagnosisRule] = None
    evidence: dict = field(default_factory=dict)
    verify_steps: tuple[str, ...] = ()
    confidence: str = "low"  # low / medium / high：只反映证据完整度

    def to_dict(self) -> dict:
        return {
            "verdict": self.verdict,
            "fingerprint": self.rule.fingerprint if self.rule else None,
            "severity": self.rule.severity if self.rule else None,
            "related_probe": self.rule.related_probe if self.rule else None,
            "verify_steps": list(self.verify_steps),
            "confidence": self.confidence,
            "evidence": dict(self.evidence),
        }


def find_rule(error_text: str, code: str = "") -> Optional[DiagnosisRule]:
    """按指纹匹配规则：错误码优先，其次错误文本子串。大小写不敏感。
    无匹配 → None（调用方标“未确诊”）。"""
    haystack = f"{code or ''}\n{error_text or ''}".lower()
    for rule in RULES:
        if rule.fingerprint.lower() in haystack:
            return rule
    return None


def collect_evidence(*, log_lines: Optional[list[str]] = None,
                     trace_id: str = "", timestamp: str = "",
                     fingerprint: str = "") -> dict:
    """拼证据：只收调用方传进来的日志行（命中指纹的才留，最多 5 行）、
    trace ID 与时间戳。调用方没给 → 证据为空，诊断即“未确诊”。"""
    evidence: dict = {"trace_id": trace_id or None,
                      "timestamp": timestamp or _now(),
                      "log_lines": []}
    if fingerprint:
        needle = fingerprint.lower()
        for line in (log_lines or []):
            if needle in line.lower():
                evidence["log_lines"].append(line[:500])
            if len(evidence["log_lines"]) >= 5:
                break
    return evidence


def _now() -> str:
    return datetime.now(timezone.utc).isoformat()


def diagnose(*, error_text: str = "", code: str = "",
             log_lines: Optional[list[str]] = None,
             trace_id: str = "", timestamp: str = "") -> Diagnosis:
    """主入口（纯函数，只读）：规则匹配 + 证据拼装。

    有规则且有日志行证据 → 高置信；有规则但无日志行 → 中置信（仍给
    原因与验证步骤，但证据里如实写“无匹配日志行”）；无规则 → 未确诊。
    """
    rule = find_rule(error_text, code)
    if rule is None:
        return Diagnosis(
            verdict=UNCONFIRMED,
            evidence={"trace_id": trace_id or None,
                      "timestamp": timestamp or _now(),
                      "log_lines": [],
                      "note": "没有命中的规则指纹，也没有足够证据下结论；"
                              "请补日志行 / trace ID 后再诊断，不猜原因。"},
            verify_steps=("补齐证据：命中错误的日志行、trace ID、发生时间",
                          "人工复核后再决定修哪一步"),
            confidence="low",
        )
    evidence = collect_evidence(log_lines=log_lines, trace_id=trace_id,
                                timestamp=timestamp, fingerprint=rule.fingerprint)
    has_log = bool(evidence["log_lines"])
    if not has_log:
        evidence["note"] = "规则命中，但未提供匹配的日志行：原因只是最可能，须按验证步骤核实。"
    return Diagnosis(verdict=rule.cause, rule=rule, evidence=evidence,
                     verify_steps=rule.verify_steps,
                     confidence="high" if has_log else "medium")


def diagnose_from_probe(result: ProbeResult, *,
                        log_lines: Optional[list[str]] = None,
                        trace_id: str = "") -> Diagnosis:
    """从探针结果起诊：探针 OK → 不诊断（返回“无异常，无须诊断”）；
    DEGRADED/DOWN → 用探针 detail 当错误文本走规则库。"""
    if result.status == OK:
        return Diagnosis(verdict="无异常，无须诊断",
                         evidence={"probe": result.name, "status": result.status,
                                   "checked_at": result.checked_at,
                                   "trace_id": trace_id or None},
                         verify_steps=(), confidence="high")
    text = f"{result.name}: {result.detail} " \
           f"{(result.evidence or {}).get('error', '')}"
    return diagnose(error_text=text, code=result.name,
                    log_lines=log_lines, trace_id=trace_id,
                    timestamp=result.checked_at)


def summarize_for_human(diagnosis: Diagnosis) -> str:
    """给规则结果写人话摘要（纯字符串拼接，不调模型；模型摘要是
    Phase 2 扩展点的事，本模块不做）。"""
    if diagnosis.verdict == UNCONFIRMED:
        return "未确诊：现有证据不足以下结论，请补日志行与 trace ID 后再诊断。"
    steps = "\n".join(f"{i + 1}. {s}" for i, s in enumerate(diagnosis.verify_steps))
    return (f"最可能原因：{diagnosis.verdict}\n"
            f"置信度：{diagnosis.confidence}（只反映证据完整度）\n"
            f"验证步骤：\n{steps}")
