import json
from pathlib import Path

from spa_source import spa

SOURCES_ROW = spa("src/components/chat/SourcesRow.vue")
CHAT_TYPES = spa("src/types/chat.ts")
PART_TYPES = spa("src/types/parts.ts")
RENDERED_MESSAGES = spa("src/composables/chat/useChatRenderedMessages.ts")
TEXT_PART = spa("src/components/chat/parts/TextPart.vue")
CITATIONS = spa("src/utils/chat/citations.ts")
LOCALES = spa("src/locales")


def _read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def test_sources_row_prefers_tool_call_sources_before_result_json() -> None:
    source = _read(SOURCES_ROW)

    call_sources_index = source.index("const directSources")
    record_sources_index = source.index("const recordSources")
    results_index = source.index("const results =")

    assert "extractSources(call.sources, out, seen)" in source
    assert "extractSources(record.sources, out, seen)" in source
    assert call_sources_index < record_sources_index < results_index


def test_chat_tool_call_type_and_history_normalizer_preserve_sources() -> None:
    types_source = _read(CHAT_TYPES)
    rendered_source = _read(RENDERED_MESSAGES)

    assert "sources?: unknown" in types_source
    raw_tool_call_payload_source = types_source[
        types_source.index("export interface RawToolCallPayload") :
    ]
    assert "sources?: unknown" in raw_tool_call_payload_source
    assert "sources: item.sources" in rendered_source
    assert "if (tc.sources !== undefined) item.sources = tc.sources" in rendered_source


def test_source_part_type_preserves_search_trust_metadata() -> None:
    source = _read(PART_TYPES)
    source_part = source[source.index("export interface SourcePart") :]

    assert "canonicalUrl?: string" in source_part
    assert "provider?: string" in source_part
    assert "fetched?: boolean" in source_part
    assert "fetchStatus?: string" in source_part


def test_sources_row_renders_search_trust_states() -> None:
    # 2026-11 重构：标签不再硬编码英文，而是走 i18n 键 `chat.sourceFetch.<state>`；
    # 旧文案 “Verified” 会把“抓到了页面”说成“论断已核实”，现改为如实描述抓取状态。
    source = _read(SOURCES_ROW)

    assert "fetchState(source)" in source
    assert "function fetchState(source: SourcePart): 'fetched' | 'indexed' | 'failed'" in source
    assert "t(`chat.sourceFetch.${fetchState(source)}`)" in source
    assert "'sources-row__status--failed': fetchState(source) === 'failed'" in source
    assert "sourceTrustLabel" not in source

    # 每一份语言包都必须把三个状态和说明句都翻出来，缺一条就会在界面上露出键名。
    locales = sorted(LOCALES.glob("*.json"))
    assert locales, f"no locale files under {LOCALES}"
    for locale in locales:
        chat = json.loads(locale.read_text(encoding="utf-8"))["chat"]
        labels = chat["sourceFetch"]
        for key in ("fetched", "indexed", "failed", "hint"):
            assert isinstance(labels.get(key), str) and labels[key].strip(), (
                f"{locale.name}: chat.sourceFetch.{key} missing"
            )


def test_text_part_reports_missing_citations_from_decorator() -> None:
    text_part = _read(TEXT_PART)
    citations = _read(CITATIONS)

    assert "Some citations do not map to available sources" in text_part
    assert "onMissingCitations" in text_part
    assert "missingCitationIds" in text_part
    assert "onMissingCitations?: (sourceIds: number[]) => void" in citations
    assert "missing.add(n)" in citations
