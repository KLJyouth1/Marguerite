from __future__ import annotations

import hashlib
import importlib
import json
import sys
from pathlib import Path

import pytest
from docx import Document
from openpyxl import Workbook, load_workbook
from pptx import Presentation

from opensquilla.skills.loader import SkillLoader
from opensquilla.skills.meta.executors.skill_exec import run_skill_exec_step
from opensquilla.skills.meta.types import MetaStep

ROOT = Path(__file__).resolve().parents[2]
BUNDLED = ROOT / "src" / "opensquilla" / "skills" / "bundled"
SCRIPTS = BUNDLED / "office-automation" / "scripts"
sys.path.insert(0, str(SCRIPTS))


def _module(name: str):
    return importlib.import_module(name)


def _request(operation: str, **values):
    return _module("schemas").validate_request({"operation": operation, **values})


def _sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def test_schema_rejects_unknown_fields() -> None:
    errors = _module("errors")
    with pytest.raises(errors.OfficeError) as caught:
        _request("word_read", input_path="input.docx", unexpected=True)
    assert caught.value.code == "INVALID_PARAMS"


def test_word_fill_writes_copy_and_preserves_source(tmp_path: Path) -> None:
    source = tmp_path / "template.docx"
    output = tmp_path / "filled.docx"
    doc = Document()
    doc.add_paragraph("尊敬的{{NAME}}：")
    table = doc.add_table(rows=1, cols=1)
    table.cell(0, 0).text = "金额：{{AMOUNT}}"
    doc.save(source)
    source_hash = _sha256(source)

    result = _module("word_provider").fill(
        _request(
            "word_fill",
            input_path=str(source),
            output_path=str(output),
            values={"{{NAME}}": "张三", "{{AMOUNT}}": "42.50"},
        )
    )

    assert result["replacement_count"] == 2
    assert result["mode"] == "copy"
    assert result["output"]["sha256"] == _sha256(output)
    assert _sha256(source) == source_hash
    inspected = _module("word_provider").read(_request("word_read", input_path=str(output)))
    assert inspected["paragraphs"][0]["text"] == "尊敬的张三："
    assert inspected["tables"][0]["rows"][0][0] == "金额：42.50"


def test_word_fill_fails_without_output_when_placeholder_is_missing(tmp_path: Path) -> None:
    source = tmp_path / "template.docx"
    output = tmp_path / "filled.docx"
    Document().save(source)
    errors = _module("errors")

    with pytest.raises(errors.OfficeError) as caught:
        _module("word_provider").fill(
            _request(
                "word_fill",
                input_path=str(source),
                output_path=str(output),
                values={"{{REQUIRED}}": "value"},
            )
        )

    assert caught.value.code == "PLACEHOLDER_NOT_FOUND"
    assert not output.exists()


def test_word_fill_rejects_empty_placeholder_name(tmp_path: Path) -> None:
    errors = _module("errors")
    with pytest.raises(errors.OfficeError) as caught:
        _request(
            "word_fill",
            input_path=str(tmp_path / "source.docx"),
            output_path=str(tmp_path / "out.docx"),
            values={"": "value"},
        )
    assert caught.value.code == "INVALID_PARAMS"


def test_word_batch_replace_requires_explicit_switch(tmp_path: Path) -> None:
    source = tmp_path / "source.docx"
    output = tmp_path / "out.docx"
    Document().save(source)
    errors = _module("errors")

    with pytest.raises(errors.OfficeError) as caught:
        _request(
            "word_replace",
            input_path=str(source),
            output_path=str(output),
            replacements=[{"find": "old", "replace": "new"}],
        )

    assert caught.value.code == "APPROVAL_REQUIRED"


def test_word_in_place_returns_pre_write_source_hash(tmp_path: Path) -> None:
    source = tmp_path / "source.docx"
    doc = Document()
    doc.add_paragraph("Hello {{NAME}}")
    doc.save(source)
    original_hash = _sha256(source)

    result = _module("word_provider").fill(
        _request(
            "word_fill",
            input_path=str(source),
            output_path=str(source),
            allow_overwrite=True,
            values={"{{NAME}}": "World"},
        )
    )

    assert result["mode"] == "in_place"
    assert result["source_sha256"] == original_hash
    assert result["output"]["sha256"] != original_hash


def test_word_overwrite_requires_explicit_switch(tmp_path: Path) -> None:
    source = tmp_path / "source.docx"
    output = tmp_path / "out.docx"
    Document().save(source)
    Document().save(output)
    errors = _module("errors")

    with pytest.raises(errors.OfficeError) as caught:
        _module("word_provider").fill(
            _request(
                "word_fill",
                input_path=str(source),
                output_path=str(output),
                values={"{{NAME}}": "value"},
            )
        )

    assert caught.value.code == "OUTPUT_EXISTS"
    assert output.exists()


def test_excel_batch_write_formula_and_range_read(tmp_path: Path) -> None:
    source = tmp_path / "book.xlsx"
    output = tmp_path / "out.xlsx"
    workbook = Workbook()
    sheet = workbook.active
    sheet.title = "Data"
    sheet.append(["Item", "Value"])
    sheet.append(["A", 10])
    sheet.append(["B", 20])
    workbook.save(source)
    source_hash = _sha256(source)

    result = _module("excel_provider").write(
        _request(
            "excel_write",
            input_path=str(source),
            output_path=str(output),
            allow_formulas=True,
            changes=[
                {"sheet": "Data", "cell": "C2", "kind": "formula", "value": "=SUM(B2:B3)"},
                {"sheet": "Data", "cell": "A4", "kind": "text", "value": "=literal"},
            ],
        )
    )

    assert result["changed_cells"] == 2
    assert result["formula_cells"] == 1
    assert result["recalculation"] == "pending_application_open"
    assert _sha256(source) == source_hash
    inspected = _module("excel_provider").read(
        _request("excel_read", input_path=str(output), sheet="Data", cell_range="A1:C4")
    )
    assert inspected["rows"][1][2]["value"] == "=SUM(B2:B3)"
    assert inspected["rows"][1][2]["type"] == "f"
    assert inspected["rows"][3][0]["value"] == "=literal"
    assert inspected["formula_count"] == 1


def test_excel_in_place_returns_pre_write_source_hash(tmp_path: Path) -> None:
    source = tmp_path / "source.xlsx"
    workbook = Workbook()
    workbook.active["A1"] = 1
    workbook.save(source)
    original_hash = _sha256(source)

    result = _module("excel_provider").write(
        _request(
            "excel_write",
            input_path=str(source),
            output_path=str(source),
            allow_overwrite=True,
            changes=[{"sheet": "Sheet", "cell": "A2", "value": 2}],
        )
    )

    assert result["mode"] == "in_place"
    assert result["source_sha256"] == original_hash
    assert result["output"]["sha256"] != original_hash


def test_excel_formula_requires_explicit_switch(tmp_path: Path) -> None:
    errors = _module("errors")
    with pytest.raises(errors.OfficeError) as caught:
        _request(
            "excel_write",
            output_path=str(tmp_path / "new.xlsx"),
            changes=[{"sheet": "Sheet", "cell": "A1", "kind": "formula", "value": "=1+1"}],
        )
    assert caught.value.code == "APPROVAL_REQUIRED"


def test_excel_external_formula_is_rejected(tmp_path: Path) -> None:
    errors = _module("errors")
    with pytest.raises(errors.OfficeError) as caught:
        _request(
            "excel_write",
            output_path=str(tmp_path / "new.xlsx"),
            allow_formulas=True,
            changes=[
                {
                    "sheet": "Sheet",
                    "cell": "A1",
                    "kind": "formula",
                    "value": '=WEBSERVICE("https://example.invalid")',
                }
            ],
        )
    assert caught.value.code == "UNSAFE_FORMULA"


def test_excel_can_create_new_workbook(tmp_path: Path) -> None:
    output = tmp_path / "new.xlsx"
    result = _module("excel_provider").write(
        _request(
            "excel_write",
            output_path=str(output),
            changes=[
                {"sheet": "Sheet", "cell": "A1", "value": "name"},
                {"sheet": "Sheet", "cell": "B1", "value": 7},
            ],
        )
    )
    assert result["mode"] == "new"
    workbook = load_workbook(output)
    assert workbook["Sheet"]["A1"].value == "name"
    assert workbook["Sheet"]["B1"].value == 7


def test_macro_enabled_workbook_is_rejected(tmp_path: Path) -> None:
    errors = _module("errors")
    with pytest.raises(errors.OfficeError) as caught:
        _module("excel_provider").read(
            _request("excel_read", input_path=str(tmp_path / "blocked.xlsm"))
        )
    assert caught.value.code == "MACRO_CONTENT_BLOCKED"


def test_ppt_create_and_read_slide_structure(tmp_path: Path) -> None:
    output = tmp_path / "deck.pptx"
    created = _module("ppt_provider").create(
        _request(
            "ppt_create",
            output_path=str(output),
            slides=[
                {"title": "季度汇报", "body": ["收入增长", "客户稳定"]},
                {"title": "下一步", "body": []},
            ],
        )
    )
    assert created["slide_count"] == 2
    assert created["mode"] == "new"

    inspected = _module("ppt_provider").read(_request("ppt_read", input_path=str(output)))
    assert inspected["slide_count"] == 2
    assert inspected["slides"][0]["title"] == "季度汇报"
    shape_texts = [shape["text"] for shape in inspected["slides"][0]["shapes"]]
    assert "收入增长\n客户稳定" in shape_texts


def test_ppt_template_in_place_returns_pre_write_source_hash(tmp_path: Path) -> None:
    source = tmp_path / "template.pptx"
    Presentation().save(source)
    original_hash = _sha256(source)

    result = _module("ppt_provider").create(
        _request(
            "ppt_create",
            template_path=str(source),
            output_path=str(source),
            allow_overwrite=True,
            slides=[{"title": "New", "body": []}],
        )
    )

    assert result["mode"] == "in_place"
    assert result["source_sha256"] == original_hash
    assert result["output"]["sha256"] != original_hash


def test_ppt_replace_handles_placeholder_split_across_runs(tmp_path: Path) -> None:
    source = tmp_path / "source.pptx"
    output = tmp_path / "out.pptx"
    presentation = Presentation()
    slide = presentation.slides.add_slide(presentation.slide_layouts[0])
    paragraph = slide.shapes.title.text_frame.paragraphs[0]
    for text in ("{{", "TITLE", "}}"):
        paragraph.add_run().text = text
    presentation.save(source)

    result = _module("ppt_provider").replace(
        _request(
            "ppt_replace",
            input_path=str(source),
            output_path=str(output),
            allow_batch_replace=True,
            replacements=[{"find": "{{TITLE}}", "replace": "年度计划", "expected_count": 1}],
        )
    )
    assert result["replacement_count"] == 1
    inspected = _module("ppt_provider").read(_request("ppt_read", input_path=str(output)))
    assert inspected["slides"][0]["title"] == "年度计划"


def test_ppt_batch_replace_requires_explicit_switch(tmp_path: Path) -> None:
    errors = _module("errors")
    with pytest.raises(errors.OfficeError) as caught:
        _request(
            "ppt_replace",
            input_path=str(tmp_path / "source.pptx"),
            output_path=str(tmp_path / "out.pptx"),
            replacements=[{"find": "old", "replace": "new"}],
        )
    assert caught.value.code == "APPROVAL_REQUIRED"


def test_macro_enabled_presentation_is_rejected(tmp_path: Path) -> None:
    errors = _module("errors")
    with pytest.raises(errors.OfficeError) as caught:
        _module("ppt_provider").read(
            _request("ppt_read", input_path=str(tmp_path / "blocked.pptm"))
        )
    assert caught.value.code == "MACRO_CONTENT_BLOCKED"


def test_capabilities_reports_backends_without_starting_office() -> None:
    result = _module("com_provider").capabilities(_request("capabilities"))
    assert "platform" in result
    assert "ooxml" in result
    assert "wps" in result
    assert "ms_office" in result
    assert "libreoffice" in result
    assert result["macro_execution"] == "not_exposed"
    assert result["input_schemas"]["excel_write"]["properties"]["changes"]["minItems"] == 1
    assert "allow_batch_replace" in result["input_schemas"]["word_replace"]["properties"]


def test_word_com_export_disables_macros_and_restores_security(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    source = tmp_path / "source.docx"
    output = tmp_path / "out.pdf"
    Document().save(source)
    provider = _module("com_provider")

    class FakeDocument:
        def __init__(self) -> None:
            self.closed = False

        def ExportAsFixedFormat(self, path: str, kind: int) -> None:  # noqa: N802
            assert kind == 17
            Path(path).write_bytes(b"%PDF-1.4\n1 0 obj\n<<>>\nendobj\n%%EOF\n")

        def Close(self, save_changes: bool) -> None:  # noqa: N802
            assert save_changes is False
            self.closed = True

    class FakeDocuments:
        def __init__(self, document: FakeDocument) -> None:
            self.document = document
            self.open_args = None

        def Open(self, *args):  # noqa: N802
            self.open_args = args
            return self.document

    class FakeApplication:
        def __init__(self) -> None:
            self.AutomationSecurity = 1
            self.DisplayAlerts = -1
            self.document = FakeDocument()
            self.Documents = FakeDocuments(self.document)

    app = FakeApplication()
    monkeypatch.setattr(provider, "_registered_progid", lambda _progid: True)
    monkeypatch.setattr(provider, "_dispatch_ex", lambda _progid: app)
    monkeypatch.setattr(provider, "_com_initialize", lambda: None)
    monkeypatch.setattr(provider, "_com_uninitialize", lambda: None)

    result = provider.export_pdf(
        _request(
            "word_export_pdf",
            input_path=str(source),
            output_path=str(output),
            application="wps",
        ),
        "word",
    )

    assert app.document.closed
    assert app.Documents.open_args[1:] == (False, True, False)
    assert app.AutomationSecurity == 1
    assert result["macro_execution"] == "disabled"
    assert result["output"]["path"] == str(output.resolve())
    assert output.read_bytes().startswith(b"%PDF-")


def test_ppt_com_export_uses_save_as_pdf(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    source = tmp_path / "source.pptx"
    output = tmp_path / "out.pdf"
    Presentation().save(source)
    provider = _module("com_provider")

    class FakePresentation:
        def __init__(self) -> None:
            self.closed = False

        def SaveAs(self, path: str, kind: int) -> None:  # noqa: N802
            assert kind == 32
            Path(path).write_bytes(b"%PDF-1.4\n1 0 obj\n<<>>\nendobj\n%%EOF\n")

        def Close(self) -> None:  # noqa: N802
            self.closed = True

    class FakePresentations:
        def __init__(self, presentation: FakePresentation) -> None:
            self.presentation = presentation

        def Open(self, *_args):  # noqa: N802
            return self.presentation

    class FakeApplication:
        def __init__(self) -> None:
            self.AutomationSecurity = 1
            self.DisplayAlerts = -1
            self.presentation = FakePresentation()
            self.Presentations = FakePresentations(self.presentation)

    app = FakeApplication()
    monkeypatch.setattr(provider, "_registered_progid", lambda _progid: True)
    monkeypatch.setattr(provider, "_dispatch_ex", lambda _progid: app)
    monkeypatch.setattr(provider, "_com_initialize", lambda: None)
    monkeypatch.setattr(provider, "_com_uninitialize", lambda: None)

    result = provider.export_pdf(
        _request(
            "ppt_export_pdf",
            input_path=str(source),
            output_path=str(output),
            application="wps",
        ),
        "ppt",
    )
    assert app.presentation.closed
    assert result["export_verified"] is True


def test_com_export_requires_registered_backend(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    source = tmp_path / "source.docx"
    Document().save(source)
    provider = _module("com_provider")
    errors = _module("errors")
    monkeypatch.setattr(provider, "_registered_progid", lambda _progid: False)

    with pytest.raises(errors.OfficeError) as caught:
        provider.export_pdf(
            _request(
                "word_export_pdf",
                input_path=str(source),
                output_path=str(tmp_path / "out.pdf"),
                application="wps",
            ),
            "word",
        )
    assert caught.value.code == "BACKEND_UNAVAILABLE"


def test_com_export_fails_closed_without_automation_security(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    source = tmp_path / "source.docx"
    output = tmp_path / "out.pdf"
    Document().save(source)
    provider = _module("com_provider")
    errors = _module("errors")
    monkeypatch.setattr(provider, "_registered_progid", lambda _progid: True)
    monkeypatch.setattr(provider, "_dispatch_ex", lambda _progid: object())
    monkeypatch.setattr(provider, "_com_initialize", lambda: None)
    monkeypatch.setattr(provider, "_com_uninitialize", lambda: None)

    with pytest.raises(errors.OfficeError) as caught:
        provider.export_pdf(
            _request(
                "word_export_pdf",
                input_path=str(source),
                output_path=str(output),
                application="wps",
            ),
            "word",
        )
    assert caught.value.code == "COM_SECURITY_UNAVAILABLE"
    assert not output.exists()


def test_com_partial_security_failure_restores_original_value(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    source = tmp_path / "source.docx"
    Document().save(source)
    provider = _module("com_provider")
    errors = _module("errors")

    class PartialApplication:
        def __init__(self) -> None:
            self.AutomationSecurity = 1

    app = PartialApplication()
    monkeypatch.setattr(provider, "_registered_progid", lambda _progid: True)
    monkeypatch.setattr(provider, "_dispatch_ex", lambda _progid: app)
    monkeypatch.setattr(provider, "_com_initialize", lambda: None)
    monkeypatch.setattr(provider, "_com_uninitialize", lambda: None)

    with pytest.raises(errors.OfficeError) as caught:
        provider.export_pdf(
            _request(
                "word_export_pdf",
                input_path=str(source),
                output_path=str(tmp_path / "out.pdf"),
                application="wps",
            ),
            "word",
        )
    assert caught.value.code == "COM_SECURITY_UNAVAILABLE"
    assert app.AutomationSecurity == 1


def test_worker_returns_structured_validation_error() -> None:
    result = _module("office_worker").execute(
        {
            "operation": "word_replace",
            "input_path": "source.docx",
            "output_path": "out.docx",
            "replacements": [{"find": "old", "replace": "new"}],
        }
    )
    assert result["ok"] is False
    assert result["error"]["code"] == "APPROVAL_REQUIRED"
    assert result["result"] is None


def test_cli_timeout_has_machine_readable_error() -> None:
    import subprocess

    cli = _module("office_cli")

    def timeout_runner(*_args, **_kwargs):
        raise subprocess.TimeoutExpired(cmd=["python", "worker.py"], timeout=0.01)

    result = cli.run_worker(
        {"operation": "capabilities", "timeout_seconds": 0.01},
        runner=timeout_runner,
    )
    assert result["ok"] is False
    assert result["error"]["code"] == "TIMEOUT"
    assert result["error"]["retryable"] is True


def test_cli_rejects_invalid_json(capsys: pytest.CaptureFixture[str]) -> None:
    cli = _module("office_cli")
    assert cli.main(b"{") == 0
    payload = json.loads(capsys.readouterr().out)
    assert payload["ok"] is False
    assert payload["error"]["code"] == "INVALID_JSON"


def test_manifest_exposes_every_operation_schema() -> None:
    spec = SkillLoader(bundled_dir=BUNDLED).get_by_name("office-automation")
    assert spec is not None
    assert spec.entrypoint is not None
    assert spec.entrypoint["parse"] == "json"
    schemas = _module("schemas").request_json_schemas()
    assert set(schemas) == {
        "capabilities",
        "word_read",
        "word_fill",
        "word_replace",
        "word_export_pdf",
        "excel_read",
        "excel_write",
        "excel_export_pdf",
        "ppt_read",
        "ppt_create",
        "ppt_replace",
        "ppt_export_pdf",
        "ppt_quality_create",
        "ppt_build",
        "ppt_check",
    }
    assert all(schema["additionalProperties"] is False for schema in schemas.values())


@pytest.mark.asyncio
async def test_skill_exec_runs_office_cli_end_to_end(tmp_path: Path) -> None:
    loader = SkillLoader(
        bundled_dir=BUNDLED,
        snapshot_path=tmp_path / "skills_snapshot.json",
    )
    result = await run_skill_exec_step(
        MetaStep(
            id="office_capabilities",
            kind="skill_exec",
            skill="office-automation",
            with_args={"operation": "capabilities"},
        ),
        "office-automation",
        {},
        {},
        skill_loader=loader,
        workspace_dir=str(tmp_path),
    )
    payload = json.loads(result)
    assert payload["ok"] is True
    assert payload["operation"] == "capabilities"
    assert payload["result"]["ooxml"]["available"] is True
