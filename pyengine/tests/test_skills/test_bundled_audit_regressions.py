from __future__ import annotations

import importlib.util
import io
import json
import os
import subprocess
import sys
import types
from pathlib import Path

import pytest
from docx import Document

REPO = Path(__file__).resolve().parents[2]
BUNDLED = REPO / "src" / "opensquilla" / "skills" / "bundled"


def _load(relative: str, alias: str):
    path = BUNDLED / relative
    spec = importlib.util.spec_from_file_location(alias, path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_docx_replace_run_does_not_count_an_out_of_range_run() -> None:
    module = _load("docx/scripts/edit_docx.py", "audit_edit_docx")
    document = Document()
    document.add_paragraph("only one run")

    applied = module.apply_ops(
        document,
        [{"op": "replace_run", "para": 0, "run": 99, "text": "replacement"}],
    )

    assert applied == 0
    assert document.paragraphs[0].text == "only one run"


@pytest.mark.parametrize(
    "frontmatter",
    [
        'name: ""\ndescription: "valid description"',
        'name: "valid-name"\ndescription: ""',
    ],
)
def test_quick_validate_rejects_empty_required_frontmatter_values(
    tmp_path: Path,
    frontmatter: str,
) -> None:
    module = _load("skill-creator/scripts/quick_validate.py", "audit_quick_validate")
    (tmp_path / "SKILL.md").write_text(f"---\n{frontmatter}\n---\n", encoding="utf-8")

    valid, _message = module.validate_skill(tmp_path)

    assert valid is False


def test_image_downloader_does_not_trust_image_content_type_alone() -> None:
    module = _load(
        "awesome-webpage-image-download/scripts/image_download.py",
        "audit_image_download",
    )

    assert module._looks_like_image(
        b"<html><body>not an image</body></html>",
        "image/jpeg",
        "https://cdn.example/fake.jpg",
    ) is None


def test_image_downloader_rejects_oversize_instead_of_saving_truncation(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    module = _load(
        "awesome-webpage-image-download/scripts/image_download.py",
        "audit_image_download_size",
    )
    limit = 12 * 1024 * 1024
    payload = b"\x89PNG\r\n\x1a\n" + b"\0" * (limit + 1 - 8)
    read_sizes: list[int] = []

    class Response:
        headers = {"Content-Type": "image/png"}

        def __enter__(self):
            return self

        def __exit__(self, *_args: object) -> None:
            return None

        def read(self, size: int) -> bytes:
            read_sizes.append(size)
            return payload

        def geturl(self) -> str:
            return "https://cdn.example/hero.png"

    monkeypatch.setattr(module.urllib.request, "urlopen", lambda *_args, **_kwargs: Response())

    with pytest.raises(ValueError, match="size limit"):
        module._fetch("https://cdn.example/hero.png")
    assert read_sizes == [limit + 1]


def test_http_fetch_bounds_network_read_and_truncation_marker(
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    module = _load("http-fetch/scripts/http_fetch.py", "audit_http_fetch")
    read_sizes: list[int] = []

    class Response:
        status = 200
        reason = "OK"

        def __enter__(self):
            return self

        def __exit__(self, *_args: object) -> None:
            return None

        def read(self, size: int = -1) -> bytes:
            read_sizes.append(size)
            return b"123456"

    monkeypatch.setattr(module.urllib.request, "urlopen", lambda *_args, **_kwargs: Response())
    monkeypatch.setattr(
        sys,
        "stdin",
        types.SimpleNamespace(buffer=io.BytesIO(b""), isatty=lambda: False),
    )
    monkeypatch.setattr(
        sys,
        "argv",
        ["http_fetch.py", "--url", "https://example.test", "--max-bytes", "5"],
    )

    assert module.main() == 0
    assert read_sizes == [6]
    assert capsys.readouterr().out == "12…"


def test_http_fetch_enforces_a_tiny_truncation_cap(
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    module = _load("http-fetch/scripts/http_fetch.py", "audit_http_fetch_tiny_cap")
    monkeypatch.setattr(module, "_fetch", lambda *_args: (200, b"123456", "OK"))
    monkeypatch.setattr(
        sys,
        "stdin",
        types.SimpleNamespace(buffer=io.BytesIO(b""), isatty=lambda: False),
    )
    monkeypatch.setattr(
        sys,
        "argv",
        ["http_fetch.py", "--url", "https://example.test", "--max-bytes", "2"],
    )

    assert module.main() == 0
    assert capsys.readouterr().out == "12"


def test_http_fetch_rejects_a_nonpositive_read_cap(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    module = _load("http-fetch/scripts/http_fetch.py", "audit_http_fetch_bad_cap")
    monkeypatch.setattr(
        module,
        "_fetch",
        lambda *_args: pytest.fail("network must not run with an invalid cap"),
    )
    monkeypatch.setattr(
        sys,
        "argv",
        ["http_fetch.py", "--url", "https://example.test", "--max-bytes", "0"],
    )

    assert module.main() == 2


def test_latex_compile_stops_on_first_failed_command(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    module = _load("latex-compile/scripts/compile.py", "audit_latex_compile")
    tex = tmp_path / "paper.tex"
    tex.write_text(
        "\\documentclass{article}\n\\begin{document}\nHello.\n\\end{document}\n",
        encoding="utf-8",
    )
    monkeypatch.setattr(sys, "argv", ["compile.py", str(tex)])
    monkeypatch.setattr(module.shutil, "which", lambda _name: "xelatex")
    calls: list[list[str]] = []

    def fake_run(cmd: list[str], cwd: Path) -> tuple[int, str]:
        calls.append(cmd)
        if len(calls) == 1:
            return 1, "first pass failed"
        if len(calls) == 4:
            (cwd / "paper.pdf").write_bytes(b"%PDF-stale")
            return 0, "Output written on paper.pdf (1 pages, 12 bytes)."
        return 0, ""

    monkeypatch.setattr(module, "_run", fake_run)

    with pytest.raises(SystemExit) as caught:
        module.main()
    assert caught.value.code == 1
    assert len(calls) == 1


def test_latex_compile_stops_on_failed_bibtex_when_references_are_required(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    module = _load("latex-compile/scripts/compile.py", "audit_latex_bibtex")
    citations = " ".join(f"\\cite{{ref{index}}}" for index in range(1, 21))
    tex = tmp_path / "paper.tex"
    tex.write_text(
        "\\documentclass{article}\n\\begin{document}\n"
        + citations
        + "\n\\bibliography{references}\n\\end{document}\n",
        encoding="utf-8",
    )
    (tmp_path / "references.bib").write_text(
        "\n".join(
            f"@misc{{ref{index}, title={{Reference {index}}}}}"
            for index in range(1, 21)
        ),
        encoding="utf-8",
    )
    monkeypatch.setattr(sys, "argv", ["compile.py", str(tex)])
    monkeypatch.setattr(module.shutil, "which", lambda _name: "xelatex")
    calls: list[list[str]] = []

    def fake_run(cmd: list[str], cwd: Path) -> tuple[int, str]:
        calls.append(cmd)
        if len(calls) == 2:
            return 2, "bibtex failed"
        if len(calls) == 4:
            (cwd / "paper.pdf").write_bytes(b"%PDF-stale")
            return 0, "Output written on paper.pdf (10 pages, 12 bytes)."
        return 0, ""

    monkeypatch.setattr(module, "_run", fake_run)

    with pytest.raises(SystemExit) as caught:
        module.main()
    assert caught.value.code == 2
    assert len(calls) == 2


def test_latex_prepare_preserves_original_before_rewrite(tmp_path: Path) -> None:
    module = _load("latex-compile/scripts/compile.py", "audit_latex_backup")
    tex = tmp_path / "paper.tex"
    original = (
        "\\documentclass{article}\n"
        "\\begin{document}\n"
        "\\begin{abstract}中文摘要。\\end{abstract}\n"
        "\\section{Introduction} Intro.\n"
        "\\section{Method} Method.\n"
        "\\section{Results} Results.\n"
        "\\section{Discussion} Discussion.\n"
        "\\end{document}\n"
    )
    tex.write_text(original, encoding="utf-8")

    assert module._prepare_tex_for_compile(tex) is True
    assert tex.read_text(encoding="utf-8") != original
    assert (tmp_path / "paper.tex.bak").read_text(encoding="utf-8") == original


def test_pdf_merge_refuses_to_publish_when_an_input_is_missing(tmp_path: Path) -> None:
    module = _load("pdf-toolkit/scripts/merge.py", "audit_pdf_merge")
    output = tmp_path / "combined.pdf"

    with pytest.raises(FileNotFoundError):
        module.merge([{"file": str(tmp_path / "missing.pdf")}], output)
    assert not output.exists()


def test_pdf_form_fill_does_not_publish_after_page_update_failure(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    module = _load("pdf-toolkit/scripts/form_fill.py", "audit_pdf_form_fill")
    output = tmp_path / "filled.pdf"

    class FailingWriter:
        pages = [object()]

        def update_page_form_field_values(self, _page: object, _data: dict[str, str]) -> None:
            raise ValueError("unsupported field")

        def write(self, handle) -> None:
            handle.write(b"%PDF-incomplete")

    monkeypatch.setattr(module, "PdfReader", lambda *_args: object())
    monkeypatch.setattr(module, "PdfWriter", lambda clone_from: FailingWriter())

    with pytest.raises(RuntimeError, match="page 1"):
        module.fill(tmp_path / "input.pdf", {"name": "value"}, output)
    assert not output.exists()


def test_web_search_cli_returns_failure_when_provider_request_fails(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    dependency = types.ModuleType("duckduckgo_search")
    dependency.DDGS = object
    monkeypatch.setitem(sys.modules, "duckduckgo_search", dependency)
    module = _load("web-search/scripts/search.py", "audit_web_search")

    class FailingDDGS:
        def __enter__(self):
            raise RuntimeError("provider offline")

        def __exit__(self, *_args: object) -> None:
            return None

    monkeypatch.setattr(module, "DDGS", FailingDDGS)
    monkeypatch.setattr(sys, "argv", ["search.py", "offline query"])

    assert module.main() == 1


def test_video_animator_rejects_missing_output_after_zero_exit(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    module = _load("video-still-animator/scripts/animate.py", "audit_video_animator")
    source = tmp_path / "source.png"
    source.write_bytes(b"image")
    output = tmp_path / "output.mp4"
    monkeypatch.setattr(module, "resolve_ffmpeg", lambda _explicit: "ffmpeg")
    monkeypatch.setattr(
        module.subprocess,
        "run",
        lambda *_args, **_kwargs: types.SimpleNamespace(returncode=0, stderr=b""),
    )
    monkeypatch.setattr(
        sys,
        "argv",
        [
            "animate.py",
            "--input",
            str(source),
            "--output",
            str(output),
        ],
    )

    assert module.main() == 1
    assert not output.exists()


@pytest.mark.parametrize(
    "record",
    [
        'IMAGE_READY: {"mime":"image/png"}',
        'IMAGE_READY: {"slot_id":"@@","mime":"image/png"}',
        "IMAGE_READY: []",
    ],
)
def test_openrouter_ready_slots_reject_missing_or_malformed_slot_identity(record: str) -> None:
    module = _load(
        "nano-banana-pro-openrouter/scripts/openrouter_image.py",
        "audit_openrouter_ready_slots",
    )

    assert module._ready_slots(record) == set()


def _blank_pdf(path: Path) -> None:
    from pypdf import PdfWriter

    writer = PdfWriter()
    writer.add_blank_page(width=72, height=72)
    with path.open("wb") as handle:
        writer.write(handle)


def test_pdf_merge_rejects_a_range_with_no_selected_pages(tmp_path: Path) -> None:
    module = _load("pdf-toolkit/scripts/merge.py", "audit_pdf_merge_empty_range")
    source = tmp_path / "source.pdf"
    _blank_pdf(source)
    output = tmp_path / "combined.pdf"

    with pytest.raises(ValueError, match="no pages"):
        module.merge([{"file": str(source), "pages": "99"}], output)
    assert not output.exists()


def test_pdf_split_rejects_a_range_with_no_output(tmp_path: Path) -> None:
    module = _load("pdf-toolkit/scripts/split.py", "audit_pdf_split_empty_range")
    source = tmp_path / "source.pdf"
    _blank_pdf(source)

    with pytest.raises(ValueError, match="no output"):
        module.split(source, "99", tmp_path / "parts")


def test_video_chunk_merge_rejects_missing_output_after_zero_exit(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    module = _load("video-merger/src/video_merger.py", "audit_video_chunk_merge")
    merger = module.VideoMerger.__new__(module.VideoMerger)
    merger.ffmpeg_path = "ffmpeg"
    merger.ffprobe_path = "ffprobe"
    monkeypatch.setattr(merger, "get_video_info", lambda _path: (720, 1280, 5.0))
    monkeypatch.setattr(
        module.subprocess,
        "run",
        lambda *_args, **_kwargs: types.SimpleNamespace(returncode=0),
    )
    source = tmp_path / "1_source.mp4"
    source.write_bytes(b"video")

    with pytest.raises(RuntimeError, match="输出文件生成失败"):
        merger._merge_single_chunk(
            [str(source)],
            str(tmp_path / "chunk.mp4"),
            "720x1280",
        )


def test_weather_fetch_rejects_oversize_response(monkeypatch: pytest.MonkeyPatch) -> None:
    module = _load("weather/scripts/weather_fetch.py", "audit_weather_fetch")
    limit = 2 * 1024 * 1024
    read_sizes: list[int] = []

    class Response:
        def __enter__(self):
            return self

        def __exit__(self, *_args: object) -> None:
            return None

        def read(self, size: int = -1) -> bytes:
            read_sizes.append(size)
            return b" " * (limit + 1)

    monkeypatch.setattr(module.urllib.request, "urlopen", lambda *_args, **_kwargs: Response())

    with pytest.raises(ValueError, match="size limit"):
        module._fetch_wttr_json("London", 1.0)
    assert read_sizes == [limit + 1]


def test_media_bind_repair_preserves_authored_sources(tmp_path: Path) -> None:
    project_root = tmp_path / "demo"
    project_dir = project_root / "project"
    (project_dir / "assets" / "audio").mkdir(parents=True)
    (project_dir / "assets" / "audio" / "narration.wav").write_bytes(b"audio")
    original_index = "<main><p>Authored page</p></main>"
    original_style = "body{margin:0}"
    (project_dir / "index.html").write_text(original_index, encoding="utf-8")
    (project_dir / "style.css").write_text(original_style, encoding="utf-8")
    (project_dir / "script.js").write_text("", encoding="utf-8")
    env = os.environ.copy()
    env.update(
        {
            "PROJECT_ROOT": str(project_root),
            "IMAGE_DOWNLOAD": "",
            "IMAGE_AIGC": "",
            "AUDIO_AIGC": (
                'AUDIO_READY: {"local_path":"project/assets/audio/narration.wav"}'
            ),
            "VIDEO_AIGC": "",
            "INCLUDE_IMAGE": "NO",
            "INCLUDE_AUDIO": "YES",
            "INCLUDE_VIDEO": "NO",
        }
    )

    result = subprocess.run(
        [
            sys.executable,
            str(BUNDLED / "AwesomeWebpageMetaSkill/scripts/media_bind_validate.py"),
        ],
        env=env,
        capture_output=True,
        check=False,
    )

    assert result.returncode == 0, result.stderr.decode("utf-8", "replace")
    assert (project_dir / "index.html.bak").read_text(encoding="utf-8") == original_index
    assert (project_dir / "style.css.bak").read_text(encoding="utf-8") == original_style


def test_webpage_write_preserves_replaced_sources(tmp_path: Path) -> None:
    project_root = tmp_path / "demo"
    project_dir = project_root / "project"
    project_dir.mkdir(parents=True)
    originals = {
        "index.html": "old html",
        "style.css": "old css",
        "script.js": "old js",
    }
    for name, text in originals.items():
        (project_dir / name).write_text(text, encoding="utf-8")
    env = os.environ.copy()
    env.update(
        {
            "WORKSPACE_DIR": str(tmp_path),
            "PROJECT_ROOT": str(project_root),
            "PYTHONPATH": str(REPO / "src") + os.pathsep + env.get("PYTHONPATH", ""),
        }
    )
    source = {
        "index_html": "<main>new html</main>",
        "style_css": "body{color:red}",
        "script_js": "console.log('new')",
    }

    result = subprocess.run(
        [
            sys.executable,
            "-m",
            "opensquilla.skills.bundled.AwesomeWebpageMetaSkill.scripts.webpage_write",
        ],
        env=env,
        input=json.dumps(source).encode("utf-8"),
        capture_output=True,
        check=False,
    )

    assert result.returncode == 0, result.stderr.decode("utf-8", "replace")
    for name, text in originals.items():
        assert (project_dir / f"{name}.bak").read_text(encoding="utf-8") == text


def test_latex_sanitizer_atomic_write_preserves_existing_manuscript(tmp_path: Path) -> None:
    module = _load("paper-latex-sanitizer/scripts/sanitize.py", "audit_sanitizer_backup")
    manuscript = tmp_path / "paper.tex"
    manuscript.write_text("original", encoding="utf-8")

    module._atomic_write(manuscript, "sanitized")

    assert manuscript.read_text(encoding="utf-8") == "sanitized"
    assert (tmp_path / "paper.tex.bak").read_text(encoding="utf-8") == "original"
