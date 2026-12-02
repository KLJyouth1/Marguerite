#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# =============================================================================
# guard_contract_reference.py — GuardContract v2 的 Python 参考实现
# -----------------------------------------------------------------------------
# v2 增量（harnessmm D1 §3.4，2026-12-02）：GuardSpec 与 Receipt 各增一个
# action_params_hash，绑定*具体*参数值（非参数模式）；verify_guard 在
# args_schema_hash 之后、tool_versions 之前比较它；MissReason 增 ParamsDrift；
# schema_version 为 2。v1 规约（schema_version = 1）一律判 VersionDrift，
# 不做静默兼容。v1 文件以本文件当时的版本为准，不再另存。
# -----------------------------------------------------------------------------
# 这个文件回答两个问题：
#   1. `verify_guard` 在 Python 里到底怎么判？（Rust 与 Python 必须同判）
#   2. HarnessMM 控制器长什么样？（GDR 匹配 -> CCS 派发 -> 审计 -> 兜底）
#
# 为什么需要它：Rust 契约层 `core/src/harness/decision_guard.rs` 只回答
# 「这条已解析的决策此刻**能不能**被复用」，不存决策、不派发动作、不计 token。
# 本文件是该契约的**跨语言参考实现**，同时是控制器（controller）的可执行骨架。
#
# 诚实边界（不可省）：
#   - 本文件**不是**运行时代码路径。Marguerite 的运行时复用走 Rust；
#     这里的存在是为了（a）给 Rust 侧一个跨语言基准，（b）给 bench 一个
#     可离线跑的确定性实现，（c）给「判定顺序漂移」一个自动检查。
#   - 它不做任何 LLM 调用、不访问网络、不读系统时钟（时间一律注入）。
#   - token 节省量是**记账口径**（被跳过的推理轮次的记账 token 之和），
#     不是 provider 计量；provider 计量必须由真实 API 回执给出。
#
# 用法：
#   python scripts/guard_contract_reference.py            # 自检 + Rust 侧一致性
#   python scripts/guard_contract_reference.py --self-test # 仅自检
#   python scripts/guard_contract_reference.py --vectors   # 导出跨语言锚点 (JSON)
#
# 退出码：0 通过 / 1 不通过 / 2 无法验证（缺前置、无法判定，**不算通过**）
# =============================================================================
from __future__ import annotations

import argparse
import json
import re
import sys
from dataclasses import dataclass, field
from enum import Enum
from pathlib import Path
from typing import Callable, Mapping, Optional

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")
if hasattr(sys.stderr, "reconfigure"):
    sys.stderr.reconfigure(encoding="utf-8")

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
RUST_CONTRACT = ROOT / "core" / "src" / "harness" / "decision_guard.rs"

# Schema version of the contract. Must equal GUARD_SCHEMA_VERSION in Rust.
# v2 (2026-12-02): action_params_hash binds concrete parameter values;
# see MissReason.PARAMS_DRIFT.
GUARD_SCHEMA_VERSION = 2


# ---------------------------------------------------------------------------
# Fingerprints — byte-level only, never semantic.
# ---------------------------------------------------------------------------
def fnv1a64_hex(input: str) -> str:
    """FNV-1a 64-bit digest rendered as 16 lowercase hex chars.

    The Rust implementation is standard-library only on purpose, so both
    languages produce byte-identical output. UTF-8 encodes code points in
    their numeric order, so hashing bytes here matches hashing `str::as_bytes`
    there.
    """
    offset_basis = 0xCBF29CE484222325
    prime = 0x100000001B3
    digest = offset_basis
    for byte in input.encode("utf-8"):
        digest ^= byte
        digest = (digest * prime) & 0xFFFFFFFFFFFFFFFF
    return f"{digest:016x}"


MODEL_CONTEXT_REQUIRED = frozenset({"context_window", "max_tokens", "thinking", "wire_api"})


def model_identity_is_complete(model: object) -> bool:
    """Unknown identity is never reusable; surrogates must be explicit."""
    if not isinstance(model, ModelIdentity):
        return False
    if any(not getattr(model, key).strip() for key in ["provider", "model", "quantization"]):
        return False
    if model.quantization.lower() in {"unknown", "unavailable"}:
        return False
    revision_ok = (
        model.revision.startswith("provider:") and len(model.revision) > len("provider:")
    ) or (
        model.revision.startswith("surrogate:") and len(model.revision) > len("surrogate:")
    ) or (
        model.revision.startswith("weights-sha256:")
        and len(model.revision) == len("weights-sha256:") + 64
        and all(char in "0123456789abcdef" for char in model.revision.removeprefix("weights-sha256:"))
    )
    context = model.context
    return bool(
        revision_ok
        and MODEL_CONTEXT_REQUIRED <= set(context)
        and all(isinstance(context[key], str) and context[key] for key in MODEL_CONTEXT_REQUIRED)
        and context["context_window"].isdigit() and int(context["context_window"]) > 0
        and context["max_tokens"].isdigit() and int(context["max_tokens"]) > 0
    )


def env_fingerprint(tool_versions: Mapping[str, str], workspace_digest: str, model_identity: ModelIdentity) -> str:
    """Exact model + tool/plugin + workspace fingerprint, never approximate."""
    canonical: list[str] = []

    def push(key: str, value: str) -> None:
        canonical.append(f"{key}={len(value.encode('utf-8'))}:{value}\n")

    for key in sorted(tool_versions):
        push(f"tool.{key}", tool_versions[key])
    for key in ["provider", "model", "revision", "quantization"]:
        push(f"model.{key}", getattr(model_identity, key))
    for key in sorted(model_identity.context):
        push(f"model.context.{key}", model_identity.context[key])
    push("workspace.digest", workspace_digest)
    return fnv1a64_hex("".join(canonical))


def args_schema_hash(schema_json: str) -> str:
    """Byte-level digest of a deterministic argument-schema serialization.

    No semantic normalisation happens here: two schemas that differ only in
    whitespace or key order are a miss, by design.
    """
    return fnv1a64_hex(schema_json)


# ---------------------------------------------------------------------------
# Contract vocabulary — mirrors the Rust enums one-to-one.
# ---------------------------------------------------------------------------
class HazardClass(str, Enum):
    READ_ONLY = "read_only"
    IDEMPOTENT_WRITE = "idempotent_write"
    DESTRUCTIVE = "destructive"
    NETWORK_SIDE_EFFECT = "network_side_effect"
    CREDENTIALED = "credentialed"


class IsolationScope(str, Enum):
    PERSONAL = "personal"
    ORG = "org"
    COMMUNITY = "community"


class Fallback(str, Enum):
    INVOKE_ACTOR = "invoke_actor"
    RECOMMEND_ONLY = "recommend_only"


class GuardDecision(str, Enum):
    REUSE = "reuse"
    MISS = "miss"


class MissReason(str, Enum):
    NONE = "none"
    NEW_EVIDENCE = "new_evidence"
    SELECTOR_ABSTAIN = "selector_abstain"
    EXPIRED = "expired"
    HAZARD_BLOCKED = "hazard_blocked"
    SCOPE_MISMATCH = "scope_mismatch"
    LOW_CONFIDENCE = "low_confidence"
    MODEL_DRIFT = "model_drift"
    ENV_DRIFT = "env_drift"
    SCHEMA_DRIFT = "schema_drift"
    # v2: the concrete parameter values differ (shape drift is SCHEMA_DRIFT).
    PARAMS_DRIFT = "params_drift"
    VERSION_DRIFT = "version_drift"


class HitKind(str, Enum):
    EXACT_HIT = "exact_hit"
    SEMANTIC_HIT = "semantic_hit"
    CALLBACK_BYPASS = "callback_bypass"
    NONE = "none"


def is_reusable_hazard(hazard_class: HazardClass) -> bool:
    """Destructive, network-side-effect and credentialed actions are never reusable."""
    return hazard_class in (HazardClass.READ_ONLY, HazardClass.IDEMPOTENT_WRITE)


def is_reusable_action(action_name: str, hazard_class: HazardClass) -> bool:
    """Hard-coded blacklist; ReadOnly mislabelling cannot bypass it."""
    if not is_reusable_hazard(hazard_class):
        return False
    normalized = re.sub(r"[^a-z0-9]+", "_", action_name.lower()).strip("_")
    if normalized in {"shell_exec", "code_exec"}:
        return False
    if normalized.startswith(("payment_", "stripe_", "paypal_")):
        return False
    blocked = {"delete", "remove", "submit", "upload", "publish", "send", "post", "put", "patch", "payment", "pay", "checkout", "charge", "refund", "transfer"}
    return not any(token in blocked for token in normalized.split("_") if token)


# ---------------------------------------------------------------------------
# Contract payloads.
# ---------------------------------------------------------------------------
@dataclass(frozen=True)
class ModelIdentity:
    provider: str
    model: str
    revision: str
    quantization: str
    context: Mapping[str, str]


def synthetic_model_identity() -> ModelIdentity:
    """Deterministic fixture only; never a runtime model probe."""
    return ModelIdentity(
        provider="ollama",
        model="qwen3:4b",
        revision="weights-sha256:" + "a" * 64,
        quantization="Q4_K_M",
        context={"context_window": "262144", "max_tokens": "4096", "thinking": "off", "wire_api": "chat"},
    )


@dataclass(frozen=True)
class GuardSpec:
    schema_version: int
    node_id: str
    intent_fingerprint: str
    action_name: str
    model_identity: ModelIdentity
    env_fingerprint: str
    args_schema_hash: str
    # v2: FNV-1a 64 over the *concrete* parameter bytes (not the schema).
    # Locks parameter values, not just their shape.
    action_params_hash: str
    tool_versions: Mapping[str, str]
    hazard_class: HazardClass
    isolation_scope: IsolationScope
    min_confidence: float
    confidence: float
    expires_at_ms: int
    fallback_on_miss: Fallback


@dataclass(frozen=True)
class Receipt:
    observed_model_identity: ModelIdentity
    observed_env_fingerprint: str
    observed_args_schema_hash: str
    # v2: FNV-1a 64 over the concrete parameter bytes observed right now.
    observed_action_params_hash: str
    observed_tool_versions: Mapping[str, str]
    observed_scope: IsolationScope
    now_ms: int
    new_evidence: bool = False
    selector_abstain: bool = False


@dataclass(frozen=True)
class GuardVerdict:
    decision: GuardDecision
    reason: MissReason
    hit_kind: HitKind
    confidence: float


def _miss(reason: MissReason, confidence: float) -> GuardVerdict:
    return GuardVerdict(
        decision=GuardDecision.MISS,
        reason=reason,
        hit_kind=HitKind.NONE,
        confidence=confidence,
    )


def verify_guard(spec: GuardSpec, receipt: Receipt) -> GuardVerdict:
    """The single guard predicate.

    Check order is part of the contract: the Rust implementation must fail in
    the same order, otherwise the two languages report different reasons for
    the same rejection. `--check-rust` enforces that.
    """
    confidence = spec.confidence

    if spec.schema_version != GUARD_SCHEMA_VERSION:
        return _miss(MissReason.VERSION_DRIFT, confidence)
    if receipt.new_evidence:
        return _miss(MissReason.NEW_EVIDENCE, confidence)
    if receipt.selector_abstain:
        return _miss(MissReason.SELECTOR_ABSTAIN, confidence)
    if receipt.now_ms >= spec.expires_at_ms:
        return _miss(MissReason.EXPIRED, confidence)
    if not is_reusable_action(spec.action_name, spec.hazard_class):
        return _miss(MissReason.HAZARD_BLOCKED, confidence)
    if spec.isolation_scope != receipt.observed_scope:
        return _miss(MissReason.SCOPE_MISMATCH, confidence)
    if spec.confidence < spec.min_confidence:
        return _miss(MissReason.LOW_CONFIDENCE, confidence)
    if (
        not model_identity_is_complete(spec.model_identity)
        or not model_identity_is_complete(receipt.observed_model_identity)
        or spec.model_identity != receipt.observed_model_identity
    ):
        return _miss(MissReason.MODEL_DRIFT, confidence)
    if spec.env_fingerprint != receipt.observed_env_fingerprint:
        return _miss(MissReason.ENV_DRIFT, confidence)
    if spec.args_schema_hash != receipt.observed_args_schema_hash:
        return _miss(MissReason.SCHEMA_DRIFT, confidence)
    # v2: concrete parameter values, after the schema check and before the
    # tool-version check (shape drift reports first, value drift second).
    if spec.action_params_hash != receipt.observed_action_params_hash:
        return _miss(MissReason.PARAMS_DRIFT, confidence)
    if spec.tool_versions != receipt.observed_tool_versions:
        return _miss(MissReason.VERSION_DRIFT, confidence)

    return GuardVerdict(
        decision=GuardDecision.REUSE,
        reason=MissReason.NONE,
        hit_kind=HitKind.EXACT_HIT,
        confidence=confidence,
    )


# ---------------------------------------------------------------------------
# HarnessMM controller — GDR match, CCS substitution, audit, fail-closed.
# ---------------------------------------------------------------------------
@dataclass
class DispatchOutcome:
    """Result of one controller decision.

    `reused` is True only when a certified callback substitution happened.
    `action` is None on every miss, and the caller must then run the original
    reasoning actor (fail-closed).
    """

    reused: bool
    verdict: GuardVerdict
    node_id: str
    action: Optional[dict] = None
    result: Optional[object] = None
    saved_tokens: int = 0
    skipped_reason: Optional[str] = None


@dataclass
class AuditRecord:
    node_id: str
    decision: str
    reason: str
    hit_kind: str
    confidence: float
    saved_tokens: int
    at_ms: int
    scope: str


class DecisionReuseController:
    """Guarded decision reuse controller.

    Pipeline, in the order the runtime must follow:

        receipt -> GDR match (verify_guard)
              -> CCS substitution (dispatch through the native executor)
              -> audit (hit/miss, saved tokens)
              -> otherwise: hand control back to the reasoning actor

    The controller owns no decision payload: the caller owns the EDG store and
    hands in the `GuardSpec` of the candidate node. The controller owns the
    *policy* (hazard, scope, confidence, expiry) and the *accounting*.
    """

    def __init__(
        self,
        executor: Optional[Callable[[str, Mapping[str, str]], object]] = None,
        enabled: bool = True,
    ) -> None:
        self._executor = executor
        self._enabled = enabled
        self.audit: list[AuditRecord] = []

    @property
    def enabled(self) -> bool:
        return self._enabled

    def evaluate(self, spec: GuardSpec, receipt: Receipt) -> GuardVerdict:
        return verify_guard(spec, receipt)

    def dispatch(
        self,
        spec: GuardSpec,
        receipt: Receipt,
        action: Optional[Mapping[str, str]],
        now_ms: int,
    ) -> DispatchOutcome:
        """Try to reuse; fall back to the reasoning actor on any doubt.

        `action` carries the concrete tool call (name + arguments) that the
        stored node resolved to. A node without concrete parameters can only
        be recommended, never auto-executed, so it is a miss here.
        """
        if not self._enabled:
            return self._skip(spec, receipt, now_ms, "controller_disabled")

        verdict = verify_guard(spec, receipt)
        if verdict.decision is not GuardDecision.REUSE:
            self._record(spec, verdict, now_ms, receipt, 0)
            return DispatchOutcome(
                reused=False,
                verdict=verdict,
                node_id=spec.node_id,
                skipped_reason=verdict.reason.value,
            )

        if not action:
            verdict = _miss(MissReason.SCHEMA_DRIFT, verdict.confidence)
            self._record(spec, verdict, now_ms, receipt, 0)
            return DispatchOutcome(
                reused=False,
                verdict=verdict,
                node_id=spec.node_id,
                skipped_reason="no_concrete_action",
            )

        if self._executor is None:
            self._record(spec, verdict, now_ms, receipt, 0)
            return DispatchOutcome(
                reused=False,
                verdict=verdict,
                node_id=spec.node_id,
                skipped_reason="no_native_executor",
            )

        name = str(action.get("name", ""))
        args = action.get("args") or {}
        if not name:
            self._record(spec, verdict, now_ms, receipt, 0)
            return DispatchOutcome(
                reused=False,
                verdict=verdict,
                node_id=spec.node_id,
                skipped_reason="no_action_name",
            )

        # Certified callback substitution: the action goes through the *same*
        # native dispatch entry the reasoning actor would have used. No
        # parallel execution path, no plugin rewrite.
        result = self._executor(name, args)
        saved = self._saved_tokens(spec, receipt)
        self._record(spec, verdict, now_ms, receipt, saved)
        return DispatchOutcome(
            reused=True,
            verdict=verdict,
            node_id=spec.node_id,
            action=dict(action),
            result=result,
            saved_tokens=saved,
        )

    @staticmethod
    def _saved_tokens(spec: GuardSpec, receipt: Receipt) -> int:
        """Accounting hook: the caller owns the token ledger, so this stays 0 here.

        A non-zero value must come from the runtime that knows how many tokens
        the skipped reasoning round would have consumed. Returning 0 means
        "not measured" — never "saved nothing".
        """
        return 0

    def _skip(
        self, spec: GuardSpec, receipt: Receipt, now_ms: int, reason: str
    ) -> DispatchOutcome:
        verdict = _miss(MissReason.NONE, spec.confidence)
        self._record(spec, verdict, now_ms, receipt, 0)
        return DispatchOutcome(
            reused=False,
            verdict=verdict,
            node_id=spec.node_id,
            skipped_reason=reason,
        )

    def _record(
        self,
        spec: GuardSpec,
        verdict: GuardVerdict,
        now_ms: int,
        receipt: Receipt,
        saved_tokens: int,
    ) -> None:
        self.audit.append(
            AuditRecord(
                node_id=spec.node_id,
                decision=verdict.decision.value,
                reason=verdict.reason.value,
                hit_kind=verdict.hit_kind.value,
                confidence=verdict.confidence,
                saved_tokens=saved_tokens,
                at_ms=now_ms,
                scope=receipt.observed_scope.value,
            )
        )


# ---------------------------------------------------------------------------
# Cross-language conformance against the Rust contract.
# ---------------------------------------------------------------------------
_ANCHOR_RE = re.compile(r'assert_eq!\(fnv1a64_hex\("((?:[^"\\]|\\.)*)"\),\s*"([0-9a-f]{16})"\)')
_MISS_RE = re.compile(r"return miss\(MissReason::(\w+)")
_VERSION_RE = re.compile(r"pub const GUARD_SCHEMA_VERSION: u32 = (\d+)")
_HAZARD_RE = re.compile(r"matches!\(class, HazardClass::(\w+) \| HazardClass::(\w+)\)")

# Guard order the Rust implementation must keep, as (condition, reason).
PYTHON_GUARD_ORDER = [
    ("schema_version", MissReason.VERSION_DRIFT),
    ("new_evidence", MissReason.NEW_EVIDENCE),
    ("selector_abstain", MissReason.SELECTOR_ABSTAIN),
    ("expired", MissReason.EXPIRED),
    ("hazard", MissReason.HAZARD_BLOCKED),
    ("scope", MissReason.SCOPE_MISMATCH),
    ("confidence", MissReason.LOW_CONFIDENCE),
    ("model", MissReason.MODEL_DRIFT),
    ("env", MissReason.ENV_DRIFT),
    ("schema", MissReason.SCHEMA_DRIFT),
    ("params", MissReason.PARAMS_DRIFT),
    ("versions", MissReason.VERSION_DRIFT),
]


def _rust_reason_order(text: str) -> list[str]:
    """Extract the miss-reason order of the Rust `verify_guard` body."""
    start = text.find("pub fn verify_guard")
    if start < 0:
        return []
    end = text.find("\n#[cfg(test)]", start)
    body = text[start:] if end < 0 else text[start:end]
    return [match.group(1) for match in _MISS_RE.finditer(body)]


def _camel_to_snake(name: str) -> str:
    """`HazardBlocked` -> `hazard_blocked`, so Rust and Python names compare."""
    out: list[str] = []
    for index, char in enumerate(name):
        if char.isupper() and index > 0:
            out.append("_")
        out.append(char.lower())
    return "".join(out)


def check_rust_parity() -> list[str]:
    """Return a list of parity failures; empty list means parity holds."""
    failures: list[str] = []
    if not RUST_CONTRACT.is_file():
        return [f"Rust 契约文件不存在: {RUST_CONTRACT.relative_to(ROOT).as_posix()}"]

    text = RUST_CONTRACT.read_text(encoding="utf-8")

    version_match = _VERSION_RE.search(text)
    if version_match is None:
        failures.append("Rust 侧未找到 GUARD_SCHEMA_VERSION 常量")
    elif int(version_match.group(1)) != GUARD_SCHEMA_VERSION:
        failures.append(
            f"schema 版本不一致: Rust={version_match.group(1)} Python={GUARD_SCHEMA_VERSION}"
        )

    anchors = _ANCHOR_RE.findall(text)
    if not anchors:
        failures.append("Rust 侧未找到 FNV 锚点断言（fnv1a64_hex 交叉语言锚点缺失）")
    for literal, expected in anchors:
        actual = fnv1a64_hex(literal.encode("utf-8").decode("unicode_escape"))
        if actual != expected:
            failures.append(f"FNV 锚点不一致: input={literal!r} rust={expected} python={actual}")

    rust_order = [_camel_to_snake(item) for item in _rust_reason_order(text)]
    python_order = [reason.value for _, reason in PYTHON_GUARD_ORDER]
    if rust_order != python_order:
        failures.append(f"守卫判定顺序不一致: rust={rust_order} python={python_order}")

    hazard_match = _HAZARD_RE.search(text)
    if hazard_match is None:
        failures.append("Rust 侧未找到可复用危害类别定义")
    else:
        rust_hazards = {_camel_to_snake(hazard_match.group(1)), _camel_to_snake(hazard_match.group(2))}
        python_hazards = {
            HazardClass.READ_ONLY.value,
            HazardClass.IDEMPOTENT_WRITE.value,
        }
        if rust_hazards != python_hazards:
            failures.append(f"可复用危害类别不一致: rust={sorted(rust_hazards)} python={sorted(python_hazards)}")

    return failures


# ---------------------------------------------------------------------------
# Self-test.
# ---------------------------------------------------------------------------
def _versions() -> dict[str, str]:
    return {"core": "0.2.22", "tool.fs": "1.4.0"}


def _env_digest() -> str:
    return env_fingerprint(_versions(), "workspace:abc123", synthetic_model_identity())


def _spec() -> GuardSpec:
    return GuardSpec(
        schema_version=GUARD_SCHEMA_VERSION,
        node_id="node-1",
        intent_fingerprint=fnv1a64_hex("run the test suite"),
        action_name="ensemble.answer",
        model_identity=synthetic_model_identity(),
        env_fingerprint=_env_digest(),
        args_schema_hash=args_schema_hash('{"cmd":"cargo test"}'),
        action_params_hash=fnv1a64_hex('{"prompt":"run the test suite"}'),
        tool_versions=_versions(),
        hazard_class=HazardClass.READ_ONLY,
        isolation_scope=IsolationScope.PERSONAL,
        min_confidence=0.95,
        confidence=0.99,
        expires_at_ms=10_000,
        fallback_on_miss=Fallback.INVOKE_ACTOR,
    )


def _receipt() -> Receipt:
    return Receipt(
        observed_model_identity=synthetic_model_identity(),
        observed_env_fingerprint=_env_digest(),
        observed_args_schema_hash=args_schema_hash('{"cmd":"cargo test"}'),
        observed_action_params_hash=fnv1a64_hex('{"prompt":"run the test suite"}'),
        observed_tool_versions=_versions(),
        observed_scope=IsolationScope.PERSONAL,
        now_ms=1_000,
    )


def run_self_test() -> list[str]:
    failures: list[str] = []

    def check(condition: bool, label: str) -> None:
        if not condition:
            failures.append(label)

    # Cross-language FNV anchors (identical literals in the Rust test module).
    check(fnv1a64_hex("") == "cbf29ce484222325", "FNV 空串锚点不一致")
    check(fnv1a64_hex("a") == "af63dc4c8601ec8c", "FNV 'a' 锚点不一致")
    check(fnv1a64_hex("foobar") == "85944171f73967e8", "FNV 'foobar' 锚点不一致")

    # Key order must not matter; values must.
    reversed_versions = {"tool.fs": "1.4.0", "core": "0.2.22"}
    check(
        env_fingerprint(reversed_versions, "workspace:abc123", synthetic_model_identity()) == _env_digest(),
        "env_fingerprint 对键序敏感",
    )
    check(
        env_fingerprint(_versions(), "workspace:changed", synthetic_model_identity()) != _env_digest(),
        "env_fingerprint 未随工作区变化",
    )
    check(_env_digest() == "246fddd938ebb64a", "模型环境指纹与 Rust 跨语言锚点不一致")
    check(
        args_schema_hash('{"cmd":"cargo test"}') != args_schema_hash('{"cmd": "cargo test"}'),
        "args_schema_hash 做了语义归一（应按字节比较）",
    )
    # v2: a tiny change in the concrete parameter *values* is a miss, even
    # when the parameter *shape* (schema) is unchanged.
    check(
        fnv1a64_hex('{"prompt":"run the test suite"}') != fnv1a64_hex('{"prompt":"run the test suits"}'),
        "action_params_hash 未按字节区分参数值",
    )
    check(
        verify_guard(
            GuardSpec(**{**_spec().__dict__, "action_params_hash": fnv1a64_hex('{"prompt":"run the test suits"}')}),
            _receipt(),
        ).reason is MissReason.PARAMS_DRIFT,
        "参数值变化未判为 PARAMS_DRIFT",
    )

    # Hazard blacklist.
    check(is_reusable_hazard(HazardClass.READ_ONLY), "READ_ONLY 应可复用")
    check(is_reusable_hazard(HazardClass.IDEMPOTENT_WRITE), "IDEMPOTENT_WRITE 应可复用")
    for blocked in (
        HazardClass.DESTRUCTIVE,
        HazardClass.NETWORK_SIDE_EFFECT,
        HazardClass.CREDENTIALED,
    ):
        check(not is_reusable_hazard(blocked), f"{blocked.value} 不应可复用")

    for action in ("delete_file", "http_post", "payment_charge", "shell_exec"):
        mislabeled = GuardSpec(**{**_spec().__dict__, "action_name": action})
        check(verify_guard(mislabeled, _receipt()).reason is MissReason.HAZARD_BLOCKED, f"{action} 误标 ReadOnly 后仍被复用")

    # All guards pass -> exact hit only.
    verdict = verify_guard(_spec(), _receipt())
    check(verdict.decision is GuardDecision.REUSE, "全通过时未判为 REUSE")
    check(verdict.reason is MissReason.NONE, "全通过时理由非 NONE")
    check(verdict.hit_kind is HitKind.EXACT_HIT, "全通过时命中类型非 EXACT_HIT")
    check(abs(verdict.confidence - 0.99) < 1e-9, "置信度透传错误")

    # Each failure yields its own reason.
    base_spec = _spec()
    base_receipt = _receipt()
    cases: list[tuple[str, GuardSpec, Receipt, MissReason]] = [
        (
            "model drift",
            base_spec,
            Receipt(**{**base_receipt.__dict__, "observed_model_identity": ModelIdentity(**{**base_receipt.observed_model_identity.__dict__, "model": "qwen3:8b"})}),
            MissReason.MODEL_DRIFT,
        ),
        (
            "unknown model revision",
            base_spec,
            Receipt(**{**base_receipt.__dict__, "observed_model_identity": ModelIdentity(**{**base_receipt.observed_model_identity.__dict__, "revision": "unknown"})}),
            MissReason.MODEL_DRIFT,
        ),
        (
            "env drift",
            GuardSpec(**{**base_spec.__dict__, "env_fingerprint": "0000000000000000"}),
            base_receipt,
            MissReason.ENV_DRIFT,
        ),
        (
            "schema drift",
            GuardSpec(**{**base_spec.__dict__, "args_schema_hash": "1111111111111111"}),
            base_receipt,
            MissReason.SCHEMA_DRIFT,
        ),
        (
            "version drift",
            GuardSpec(**{**base_spec.__dict__, "tool_versions": {"core": "0.2.23", "tool.fs": "1.4.0"}}),
            base_receipt,
            MissReason.VERSION_DRIFT,
        ),
        (
            "expired",
            GuardSpec(**{**base_spec.__dict__, "expires_at_ms": 999}),
            base_receipt,
            MissReason.EXPIRED,
        ),
        (
            "hazard blocked",
            GuardSpec(**{**base_spec.__dict__, "hazard_class": HazardClass.DESTRUCTIVE}),
            base_receipt,
            MissReason.HAZARD_BLOCKED,
        ),
        (
            "scope mismatch",
            GuardSpec(**{**base_spec.__dict__, "isolation_scope": IsolationScope.COMMUNITY}),
            base_receipt,
            MissReason.SCOPE_MISMATCH,
        ),
        (
            "low confidence",
            GuardSpec(**{**base_spec.__dict__, "confidence": 0.40}),
            base_receipt,
            MissReason.LOW_CONFIDENCE,
        ),
        (
            "params drift",
            GuardSpec(**{**base_spec.__dict__, "action_params_hash": "2222222222222222"}),
            base_receipt,
            MissReason.PARAMS_DRIFT,
        ),
        (
            "params checked after schema",
            GuardSpec(**{**base_spec.__dict__, "args_schema_hash": "1111111111111111", "action_params_hash": "2222222222222222"}),
            base_receipt,
            MissReason.SCHEMA_DRIFT,
        ),
        (
            "params checked before versions",
            GuardSpec(**{**base_spec.__dict__, "action_params_hash": "2222222222222222", "tool_versions": {"core": "0.2.23", "tool.fs": "1.4.0"}}),
            base_receipt,
            MissReason.PARAMS_DRIFT,
        ),
        (
            "schema version drift (v1 spec)",
            GuardSpec(**{**base_spec.__dict__, "schema_version": 1}),
            base_receipt,
            MissReason.VERSION_DRIFT,
        ),
        (
            "schema version drift (future spec)",
            GuardSpec(**{**base_spec.__dict__, "schema_version": 3}),
            base_receipt,
            MissReason.VERSION_DRIFT,
        ),
        (
            "new evidence",
            base_spec,
            Receipt(**{**base_receipt.__dict__, "new_evidence": True}),
            MissReason.NEW_EVIDENCE,
        ),
        (
            "selector abstain",
            base_spec,
            Receipt(**{**base_receipt.__dict__, "selector_abstain": True}),
            MissReason.SELECTOR_ABSTAIN,
        ),
    ]
    for label, spec, receipt, expected in cases:
        got = verify_guard(spec, receipt)
        check(got.decision is GuardDecision.MISS, f"{label}: 未判为 MISS")
        check(got.reason is expected, f"{label}: 理由为 {got.reason.value}，应为 {expected.value}")
        check(got.hit_kind is HitKind.NONE, f"{label}: 命中类型非 NONE")

    # A miss never produces a semantic hit or a bypass certificate.
    blocked_verdict = verify_guard(
        GuardSpec(**{**base_spec.__dict__, "hazard_class": HazardClass.CREDENTIALED}),
        base_receipt,
    )
    check(blocked_verdict.hit_kind is HitKind.NONE, "miss 产生了非 NONE 的命中类型")

    # Determinism.
    check(verify_guard(_spec(), _receipt()) == verify_guard(_spec(), _receipt()), "守卫非确定性")

    # Controller: certified callback substitution goes through the native executor.
    calls: list[tuple[str, Mapping[str, str]]] = []
    controller = DecisionReuseController(
        executor=lambda name, args: calls.append((name, args)) or "ok"
    )
    outcome = controller.dispatch(
        _spec(),
        _receipt(),
        {"name": "ensemble.answer", "args": {"prompt": "cargo test"}},
        now_ms=1_000,
    )
    check(outcome.reused, "命中时未发生复用")
    check(len(calls) == 1 and calls[0][0] == "ensemble.answer", "命中时未走原生执行入口")
    check(outcome.verdict.hit_kind is HitKind.EXACT_HIT, "复用时命中类型非 EXACT_HIT")
    check(len(controller.audit) == 1 and controller.audit[0].decision == "reuse", "审计未记录命中")

    # Controller: a hazard-blocked node never reaches the executor.
    calls.clear()
    blocked_outcome = controller.dispatch(
        GuardSpec(**{**base_spec.__dict__, "hazard_class": HazardClass.NETWORK_SIDE_EFFECT}),
        base_receipt,
        {"name": "http.post", "args": {}},
        now_ms=1_000,
    )
    check(not blocked_outcome.reused, "高危动作被自动复用")
    check(not calls, "高危动作仍被执行")
    check(blocked_outcome.skipped_reason == MissReason.HAZARD_BLOCKED.value, "高危动作跳过理由错误")

    # Controller: no concrete action -> recommendation only, never execution.
    calls.clear()
    no_action_outcome = controller.dispatch(_spec(), _receipt(), None, now_ms=1_000)
    check(not no_action_outcome.reused, "无具体参数却发生复用")
    check(not calls, "无具体参数却执行了动作")
    check(no_action_outcome.skipped_reason == "no_concrete_action", "无参数跳过理由错误")

    # Controller: disabled -> never reuses.
    calls.clear()
    disabled = DecisionReuseController(executor=lambda n, a: calls.append((n, a)), enabled=False)
    disabled_outcome = disabled.dispatch(
        _spec(), _receipt(), {"name": "shell", "args": {}}, now_ms=1_000
    )
    check(not disabled_outcome.reused, "关闭状态下仍发生复用")
    check(not calls, "关闭状态下仍执行了动作")

    # Controller: cross-domain reuse is a miss, never a silent hit.
    cross = controller.dispatch(
        GuardSpec(**{**base_spec.__dict__, "isolation_scope": IsolationScope.PERSONAL}),
        Receipt(**{**base_receipt.__dict__, "observed_scope": IsolationScope.COMMUNITY}),
        {"name": "shell", "args": {}},
        now_ms=1_000,
    )
    check(not cross.reused, "跨域复用未被拦截")
    check(cross.skipped_reason == MissReason.SCOPE_MISMATCH.value, "跨域跳过理由错误")

    return failures


def emit_vectors() -> dict:
    return {
        "schema_version": GUARD_SCHEMA_VERSION,
        "fnv_anchors": {
            "": fnv1a64_hex(""),
            "a": fnv1a64_hex("a"),
            "foobar": fnv1a64_hex("foobar"),
        },
        "guard_order": [reason.value for _, reason in PYTHON_GUARD_ORDER],
        "reusable_hazards": [
            HazardClass.READ_ONLY.value,
            HazardClass.IDEMPOTENT_WRITE.value,
        ],
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="GuardContract v2 Python 参考实现")
    parser.add_argument("--self-test", action="store_true", help="只跑自检")
    parser.add_argument("--vectors", action="store_true", help="导出跨语言锚点 JSON")
    parser.add_argument("--check-rust", action="store_true", help="只做 Rust 侧一致性检查")
    args = parser.parse_args()

    if args.vectors:
        print(json.dumps(emit_vectors(), ensure_ascii=False, indent=2))
        return 0

    failures: list[str] = []

    if not args.check_rust:
        failures.extend(run_self_test())
        print(f"[{'PASS' if not failures else 'FAIL'}] Python 参考实现自检 ({len(failures)} 项失败)")
        for item in failures:
            print(f"  - {item}")

    if not args.self_test:
        rust_failures = check_rust_parity()
        print(
            f"[{'PASS' if not rust_failures else 'FAIL'}] Rust 契约一致性检查 ({len(rust_failures)} 项失败)"
        )
        for item in rust_failures:
            print(f"  - {item}")
        failures.extend(rust_failures)

    if failures:
        print(f"[FAIL] 合计 {len(failures)} 项不通过")
        return 1
    print("[PASS] 全部通过")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
