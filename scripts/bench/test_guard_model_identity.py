from __future__ import annotations

import copy
import importlib.util
from pathlib import Path
import random
import unittest

HERE = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("guard_contract_bench", HERE / "guard_contract_bench.py")
assert SPEC and SPEC.loader
BENCH = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(BENCH)


def identity() -> dict:
    return {
        "provider": "ollama",
        "model": "qwen3:4b",
        "revision": "weights-sha256:" + "a" * 64,
        "quantization": "Q4_K_M",
        "context": {
            "context_window": "262144",
            "max_tokens": "4096",
            "thinking": "off",
            "wire_api": "chat",
        },
    }


class ModelIdentityGuardTests(unittest.TestCase):
    def setUp(self) -> None:
        self.spec = BENCH.build_spec(random.Random(7), 0)
        self.receipt = BENCH.build_receipt(random.Random(8), self.spec, 0.0)
        self.spec["model_identity"] = identity()
        self.receipt["observed_model_identity"] = copy.deepcopy(self.spec["model_identity"])

    def verdict(self):
        return BENCH.verify_guard(self.spec, self.receipt)

    def test_same_node_same_model_identity_reuses(self) -> None:
        self.assertEqual(self.spec["node_id"], "node-00000")
        self.assertEqual(self.verdict()["decision"], "Reuse")

    def test_same_node_any_model_identity_change_forces_miss(self) -> None:
        mutations = {
            "provider": lambda model: model.update(provider="vllm"),
            "model": lambda model: model.update(model="qwen3:8b"),
            "revision": lambda model: model.update(revision="weights-sha256:" + "b" * 64),
            "quantization": lambda model: model.update(quantization="Q8_0"),
            "context_window": lambda model: model["context"].update(context_window="131072"),
            "thinking": lambda model: model["context"].update(thinking="high"),
        }
        for field, mutate in mutations.items():
            with self.subTest(field=field):
                changed = identity()
                mutate(changed)
                self.receipt["observed_model_identity"] = changed
                verdict = self.verdict()
                self.assertEqual(verdict["decision"], "Miss", f"改前缺陷：{field} 变化仍错误复用")
                self.assertEqual(verdict["reason"], "ModelDrift")

    def test_unknown_revision_or_quantization_fails_closed(self) -> None:
        for field in ["revision", "quantization"]:
            with self.subTest(field=field):
                changed = identity()
                changed[field] = "unknown"
                self.receipt["observed_model_identity"] = changed
                verdict = self.verdict()
                self.assertEqual(verdict["decision"], "Miss")
                self.assertEqual(verdict["reason"], "ModelDrift")


if __name__ == "__main__":
    unittest.main(verbosity=2)
