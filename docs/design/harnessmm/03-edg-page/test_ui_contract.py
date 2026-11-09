from __future__ import annotations

import json
import re
import subprocess
from html.parser import HTMLParser
from pathlib import Path
import unittest

HERE = Path(__file__).resolve().parent
HTML = HERE / "index.html"
VUE = HERE / "EdgDecisionWorkbench.vue"
CONTRACT = HERE / "README.md"


class OfflineParser(HTMLParser):
    def __init__(self) -> None:
        super().__init__()
        self.ids: list[str] = []
        self.external: list[str] = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        values = dict(attrs)
        if values.get("id"):
            self.ids.append(values["id"] or "")
        for key in ("src", "href"):
            value = values.get(key) or ""
            if value.startswith(("http://", "https://", "//")):
                self.external.append(value)


class UiContractTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.html = HTML.read_text(encoding="utf-8")

    def test_three_layers_downloads_threads_and_standard_chat_exist(self) -> None:
        for marker in (
            'data-layer="delivery"', 'data-layer="trace"', 'data-layer="dag"',
            'id="deliveryCards"', 'id="threadHitMarkers"', 'id="traceTableBody"',
            'id="cacheEnabled"', 'id="standardAgentChat"', 'id="chatComposer"',
        ):
            self.assertIn(marker, self.html, f"RED：缺少三层视图或缓存降级标记 {marker}")

    def test_quality_gate_and_independent_high_risk_confirmation_exist(self) -> None:
        for marker in (
            "EDG 只替代推理，不替代执行与校验",
            'id="qualityPairedSummary"', 'id="highRiskConfirmModal"',
            'id="confirmHighRiskCheck"', 'id="acceptHighRisk"',
            "function openHighRiskConfirm", "function renderDeliveryCards",
            "function renderThreadHitMarkers", "function setCacheEnabled",
        ):
            self.assertIn(marker, self.html, f"RED：缺少质量门或高危二次确认 {marker}")
        self.assertNotIn("87.93", self.html)
        self.assertNotIn("85.71", self.html)
        self.assertNotIn("90.82", self.html)

    def test_html_is_offline_and_javascript_parses(self) -> None:
        parser = OfflineParser()
        parser.feed(self.html)
        self.assertEqual(parser.external, [])
        self.assertEqual(len(parser.ids), len(set(parser.ids)))
        scripts = re.findall(r"<script\b[^>]*>([\s\S]*?)</script>", self.html)
        self.assertEqual(len(scripts), 1)
        result = subprocess.run(["node", "--check", "-"], input=scripts[0], text=True, encoding="utf-8", capture_output=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        script = scripts[0]
        simple_id_uses = set(re.findall(r'\$\("#([A-Za-z0-9_-]+)"\)', script))
        self.assertEqual(sorted(simple_id_uses - set(parser.ids)), [])
        icon_uses = set(re.findall(r'icon\("(i-[a-z-]+)"', script))
        self.assertEqual(sorted(icon_uses - set(parser.ids)), [])

    def test_vue_sfc_props_emits_state_and_no_route_contract(self) -> None:
        self.assertTrue(VUE.exists(), "RED：EdgDecisionWorkbench.vue 尚不存在")
        self.assertTrue(CONTRACT.exists(), "RED：组件集成 README.md 尚不存在")
        vue = VUE.read_text(encoding="utf-8")
        contract = CONTRACT.read_text(encoding="utf-8")
        for marker in (
            '<script setup lang="ts">', "defineProps", "defineEmits",
            "interface EdgAsset", "interface TraceStep", "interface DeliveryCard",
            "interface ThreadHitMarker", "interface WorkbenchState",
            "cache-update", "layer-change", "download", "high-risk-confirm", "retry-native",
            "openHighRiskConfirm", "confirmHighRisk", "standardAgentChat",
        ):
            self.assertIn(marker, vue, f"RED：Vue 组件契约缺少 {marker}")
        for forbidden in ("createRouter", "<router-view", "from 'react'", 'from "react"'):
            self.assertNotIn(forbidden, vue)
        for marker in ("Props", "Emits", "WorkbenchState", "不新增独立路由", "EDG 只替代推理"):
            self.assertIn(marker, contract)

    def test_vue_sfc_compiles_with_existing_compiler(self) -> None:
        root = HERE.parents[3]
        compiler = root / "webui" / "node_modules" / "@vue" / "compiler-sfc"
        self.assertTrue((compiler / "package.json").is_file(), "未找到现有 Vue SFC 编译器")
        javascript = f"""
const fs = require('fs');
const {{ parse, compileScript, compileTemplate, compileStyle }} = require({json.dumps(str(compiler))});
const filename = process.argv[1];
const source = fs.readFileSync(filename, 'utf8');
const parsed = parse(source, {{ filename }});
if (parsed.errors.length) throw new Error(JSON.stringify(parsed.errors));
const descriptor = parsed.descriptor;
const script = compileScript(descriptor, {{ id: 'edg-design-prototype' }});
const template = compileTemplate({{
  source: descriptor.template.content,
  filename,
  id: 'edg-design-prototype',
  compilerOptions: {{ bindingMetadata: script.bindings }},
}});
if (template.errors.length) throw new Error(JSON.stringify(template.errors));
const style = compileStyle({{ source: descriptor.styles[0].content, filename, id: 'edg-design-prototype', scoped: true }});
if (style.errors.length) throw new Error(JSON.stringify(style.errors));
console.log('VUE_SFC_COMPILE=PASS');
"""
        result = subprocess.run(["node", "-e", javascript, str(VUE)], text=True, encoding="utf-8", capture_output=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("VUE_SFC_COMPILE=PASS", result.stdout)


if __name__ == "__main__":
    unittest.main(verbosity=2)
