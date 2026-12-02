"""Office 文档与表单生产线测试（PRD 2026-11-17-office-docs-forms.md 的 AC 口径）。"""

from __future__ import annotations

import zipfile
from pathlib import Path

import pytest

from marguerite_workbench.office.deck_gate import (
    STRUCTURAL_LABEL,
    motion_channel,
    open_acceptance,
    outline_to_plan,
    structural_scan,
)
from marguerite_workbench.office.docx_fill import DocxFillError, fill_template, residual_scan
from marguerite_workbench.office.form_schema import (
    FieldDef,
    FormError,
    FormSchema,
    FormValidationError,
)

_W_XML_TEMPLATE = (
    '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
    '<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">'
    "<w:body>{paragraphs}</w:body></w:document>"
)


def _p(*texts: str) -> str:
    runs = "".join(f"<w:t xml:space=\"preserve\">{t}</w:t>" for t in texts)
    return f"<w:p><w:r>{runs}</w:r></w:p>"


def _make_docx(path: Path, paragraphs: list[str]) -> None:
    body = "".join(_p(*p) for p in paragraphs)
    with zipfile.ZipFile(path, "w") as zf:
        zf.writestr("[Content_Types].xml", "<Types/>")
        zf.writestr("word/document.xml", _W_XML_TEMPLATE.format(paragraphs=body))


class TestFormSchema:
    def _schema(self) -> FormSchema:
        return FormSchema([
            FieldDef(name="amount", type="number", required=True, min_value=0, max_value=10000),
            FieldDef(name="date", type="date", required=True),
            FieldDef(name="level", type="select", choices=("low", "high")),
            FieldDef(name="note", type="text"),
        ])

    def test_positive_record_passes(self) -> None:
        assert self._schema().validate_record({"amount": 100, "date": "2026-11-30", "level": "low"}) == []

    def test_negatives_locate_fields(self) -> None:
        errors = dict(self._schema().validate_record({"amount": "", "date": "not-a-date", "level": "mid", "note": 1}))
        assert "amount" in errors and "必填" in errors["amount"]
        assert "date" in errors
        assert "level" in errors and "选项" in errors["level"]

    def test_range_enforced(self) -> None:
        errors = dict(self._schema().validate_record({"amount": 99999, "date": "2026-11-30"}))
        assert "amount" in errors

    def test_web_schema_same_source(self) -> None:
        web = self._schema().to_web_schema()
        assert web["formId"] == "form" and len(web["fields"]) == 4

    def test_export_honest_degradation_or_xlsx(self, tmp_path: Path) -> None:
        records = [{"amount": 10, "date": "2026-11-30", "level": "low", "note": "a"},
                   {"amount": 20, "date": "2026-11-01", "level": "high", "note": "b"}]
        result = self._schema().export_xlsx(records, str(tmp_path / "form.xlsx"))
        if result["available"]:
            assert (tmp_path / "form.xlsx").is_file()
        else:
            assert "openpyxl" in result["reason"]
        assert result["recalcChecked"] is False  # 无重算器：如实标注「未重算」
        assert "recalcSteps" in result

    def test_export_rejects_invalid_record(self, tmp_path: Path) -> None:
        with pytest.raises(FormValidationError):
            self._schema().export_xlsx([{"amount": -1, "date": "2026-11-30"}], str(tmp_path / "x.xlsx"))

    def test_schema_validations(self) -> None:
        with pytest.raises(FormError):
            FormSchema([])
        with pytest.raises(FormError):
            FormSchema([FieldDef(name="a"), FieldDef(name="a")])
        with pytest.raises(FormError):
            FormSchema([FieldDef(name="a", type="select")])


class TestDocxFill:
    def test_fill_and_zero_residual(self, tmp_path: Path) -> None:
        src = tmp_path / "tpl.docx"
        _make_docx(src, [("报销金额：{{amount}} 元",), ("日期：{{date}}",)])
        out = tmp_path / "filled-v1.docx"
        result = fill_template(src, {"amount": "199", "date": "2026-11-30"}, out)
        assert Path(result["outPath"]).is_file()
        scan = residual_scan(out)
        assert scan["pass"] and scan["residual"] == 0

    def test_fill_across_split_runs(self, tmp_path: Path) -> None:
        """{{field}} 被 Word 拆进多个 run 时仍能合并替换（真实 docx 常见形态）。"""
        src = tmp_path / "tpl2.docx"
        _make_docx(src, [("金额：{{", "amount", "}} 元",)])
        out = tmp_path / "filled2.docx"
        fill_template(src, {"amount": "42"}, out)
        with zipfile.ZipFile(out) as zf:
            text = zf.read("word/document.xml").decode("utf-8")
        assert "{{" not in text and "42" in text
        assert residual_scan(out)["pass"]

    def test_residual_scan_detects_residue(self, tmp_path: Path) -> None:
        src = tmp_path / "tpl3.docx"
        _make_docx(src, [("TODO 待补充 {{x}}",)])
        scan = residual_scan(src)
        assert not scan["pass"] and scan["residual"] >= 3

    def test_no_overwrite_existing_output(self, tmp_path: Path) -> None:
        src = tmp_path / "t.docx"
        out = tmp_path / "o.docx"
        _make_docx(src, [("hi",)])
        out.write_bytes(b"exists")
        with pytest.raises(DocxFillError) as ei:
            fill_template(src, {}, out)
        assert ei.value.code == "OUT_EXISTS"


class TestDeckGate:
    def test_outline_to_plan(self) -> None:
        plan = outline_to_plan("宣发 deck", [{"title": "开场", "bullets": ["a", "b"]}, {"title": "收尾", "bullets": ["c"]}])
        assert [p["page"] for p in plan] == [1, 2]
        with pytest.raises(ValueError):
            outline_to_plan("x", [{"title": "", "bullets": []}])

    def _minimal_pptx(self, path: Path, slide_xml: str) -> None:
        with zipfile.ZipFile(path, "w") as zf:
            zf.writestr("[Content_Types].xml", "<Types/>")
            zf.writestr("ppt/slides/slide1.xml", slide_xml)

    def test_structural_scan_clean_and_dirty(self, tmp_path: Path) -> None:
        clean = tmp_path / "clean.pptx"
        self._minimal_pptx(clean, '<p:sp><a:t>正常内容</a:t></p:sp>')
        result = structural_scan(clean)
        assert result["pass"] and result["slideCount"] == 1
        dirty = tmp_path / "dirty.pptx"
        self._minimal_pptx(dirty, '<p:sp><a:rPr><a:solidFill/></a:rPr><a:t>{{todo}} 单击此处添加</a:t></p:sp>')
        result2 = structural_scan(dirty)
        assert not result2["pass"]
        assert result2["placeholderResidue"] >= 3
        assert result2["inlineHardcodedColorRuns"] >= 1

    def test_open_acceptance_structural_label(self, tmp_path: Path) -> None:
        """无 Office/WPS 的环境下必须如实标注「结构校验，未实机打开」（AC-11）。"""
        artifact = tmp_path / "deck.pptx"
        self._minimal_pptx(artifact, "<p:sp/>")
        acc = open_acceptance(artifact)
        assert acc.mode in ("real", "structural")
        if acc.mode == "structural":
            assert acc.label == STRUCTURAL_LABEL and acc.manual_checklist
        assert acc.to_dict()["verdict"] == "pending"  # 实机验证由人回填，不自动宣称通过

    def test_open_acceptance_missing_file_fails(self, tmp_path: Path) -> None:
        acc = open_acceptance(tmp_path / "ghost.pptx")
        assert acc.verdict == "fail"

    def test_motion_channel_disclosure(self) -> None:
        ch = motion_channel()
        assert ch["channel"] in ("wps", "ooxml")
        assert "通道" in ch["disclosure"]  # 交付说明必须写明实际通道
