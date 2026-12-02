#!/usr/bin/env python3
"""Fara-7B 注册表对接自检（纯标准库，``python3 fara_7b_selfcheck.py`` 可跑）。

覆盖：staging 版 contract.py / registry.py 可导入、本地 Fara-7B 注册、
调用前校验通过、能力快照未过期、重复注册幂等、computer_use 与
tool_use 互不推断、凭证引用留空且掩码不回显密钥。

本脚本只读 staging 目录下的两个文件（以同目录的 guardian 包形态加载），
不发任何网络请求、不读真实密钥、不碰计费与账本代码、不下载模型权重。
任一检查失败即退出码非零并打印失败项。
"""

from __future__ import annotations

import os
import sys
import types
from datetime import datetime, timezone

# 把 staging 的 server/app/guardian/ 当作 guardian 包加载（不依赖桥上检出）。
_STAGING_GUARDIAN_DIR = os.path.dirname(os.path.abspath(__file__))
_guardian_pkg = types.ModuleType("guardian")
_guardian_pkg.__path__ = [_STAGING_GUARDIAN_DIR]
sys.modules["guardian"] = _guardian_pkg

from guardian import registry  # noqa: E402
from guardian.contract import CapabilityNeed  # noqa: E402

FAILURES: list[str] = []
PASSES: list[str] = []


def check(name: str, cond: bool, detail: str = "") -> None:
    if cond:
        PASSES.append(name)
        print(f"  PASS {name}")
    else:
        FAILURES.append(name)
        print(f"  FAIL {name} {detail}")


def main() -> int:
    print("== 1. 注册本地 Fara-7B ==")
    reg = registry.ModelRegistry()
    model = registry.register_fara_7b_local(reg)
    check("fara-provider-registered",
          registry.FARA_7B_PROVIDER_ID in reg.providers)
    check("fara-model-registered",
          registry.FARA_7B_MODEL_ID in reg.models)
    check("fara-register-returns-model", model is reg.models["fara-7b"])
    provider = reg.providers["local-fara"]
    check("fara-base-url", provider.base_url == "http://127.0.0.1:5000",
          provider.base_url)
    check("fara-protocol-openai-compatible",
          str(provider.protocol) == "Protocol.OPENAI_COMPATIBLE"
          or provider.protocol.value == "openai-compatible")
    check("fara-credential-ref-empty-means-local-no-key",
          provider.credential_ref == "")
    check("fara-mask-empty-is-unconfigured",
          registry.mask_credential_ref(provider.credential_ref) == "未配置")
    check("fara-group-computer-use",
          reg.model_for_role("computer-use") is model)

    print("== 2. 能力快照 ==")
    flags = model.capabilities.flags
    check("fara-snapshot-vision", flags.vision is True)
    check("fara-snapshot-thinking", flags.thinking is True)
    check("fara-snapshot-json-mode", flags.json_mode is True)
    check("fara-snapshot-tool-use-false-not-standard-function-calling",
          flags.tool_use is False)
    check("fara-snapshot-streaming-false", flags.streaming is False)
    check("fara-snapshot-computer-use-true", flags.computer_use is True)
    check("fara-snapshot-context-128k", flags.context_window == 128000,
          f"got {flags.context_window}")
    check("fara-snapshot-max-output-unknown-zero", flags.max_output_tokens == 0)
    check("fara-snapshot-at", model.capabilities.snapshot_at == "2026-11-30",
          model.capabilities.snapshot_at)
    check("fara-snapshot-source-has-blog-and-model-card",
          "microsoft.com/en-us/research/blog/fara-7b" in model.capabilities.source
          and "huggingface.co/microsoft/Fara-7B" in model.capabilities.source)
    check("fara-snapshot-source-marks-experimental",
          "实验性" in model.capabilities.source)
    check("fara-snapshot-not-stale",
          "fara-7b" not in reg.stale_models())
    check("fara-snapshot-not-stale-at-snapshot-date",
          not model.capabilities.is_stale(
              now=datetime(2026, 11, 30, tzinfo=timezone.utc)))
    check("fara-computer-use-actions-11",
          len(registry.FARA_7B_COMPUTER_USE_ACTIONS) == 11)
    check("fara-price-snapshot-empty-local-no-billing",
          model.price_snapshot == {})

    print("== 3. 调用前校验（check_call 通过） ==")
    check("fara-check-call-computer-use-task",
          reg.check_call("fara-7b", CapabilityNeed(
              computer_use=True, vision=True, json_mode=True,
              thinking=True, min_context_tokens=15000)) == [])
    check("fara-check-call-standard-tool-use-fails-honestly",
          reg.check_call("fara-7b", CapabilityNeed(tool_use=True))
          == ["tool_use"])
    check("fara-check-call-streaming-fails-honestly",
          reg.check_call("fara-7b", CapabilityNeed(streaming=True))
          == ["streaming"])
    check("fara-check-call-context-too-large-fails",
          reg.check_call("fara-7b", CapabilityNeed(min_context_tokens=200000))
          == ["context_window"])
    check("fara-check-call-unknown-model",
          reg.check_call("no-such-model", CapabilityNeed()) == ["unknown_model"])
    check("fara-missing-against-agrees",
          CapabilityNeed(computer_use=True).missing_against(flags) == [])

    print("== 4. 重复注册幂等（不抛错、不覆盖） ==")
    try:
        model2 = registry.register_fara_7b_local(reg)
        check("fara-reregister-no-error", True)
        check("fara-reregister-same-record", model2 is model)
        check("fara-reregister-no-duplicate-provider",
              len(reg.providers) == 1 and len(reg.models) == 1)
        check("fara-reregister-group-untouched",
              reg.model_for_role("computer-use") is model)
    except Exception as exc:  # noqa: BLE001
        check("fara-reregister-no-error", False, repr(exc))

    print("== 5. computer_use 与 tool_use 互不推断 ==")
    check("fara-flags-computer-use-true-while-tool-use-false",
          flags.computer_use is True and flags.tool_use is False)

    print(f"\n自检通过：{len(PASSES)} 项；失败：{len(FAILURES)} 项")
    return 1 if FAILURES else 0


if __name__ == "__main__":
    raise SystemExit(main())
