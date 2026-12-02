# -*- coding: utf-8 -*-
"""向 6 个语言文件的 knowledgePages 块插入 knowledgePages.card 子块。

定位方式：找到 `"knowledgePages": {` 行，在其后 60 行内找 `"callFailed"` 行
（该块最后一个键），在其后插入 card 子块，并给 callFailed 行补逗号。
只插入、不重排；UTF-8 读写，保持原文件行尾（LF）。
"""
import sys
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")

BLOCKS = {
    "en": '''    "card": {
      "title": "Knowledge Card lint (compiled Wiki L1 gate)",
      "subtitle": "Structural checks on existing knowledge pages following the Knowledge Card convention: broken links / duplicate titles / claims without evidence / stale pages / orphan pages / evidence without a locator anchor.",
      "ok": "No issues found.",
      "kinds": {
        "brokenSupersedes": "Broken link (supersedes target does not exist)",
        "duplicateTitle": "Duplicate title",
        "claimWithoutEvidence": "Claim without evidence",
        "stalePage": "Stale page",
        "orphanPage": "Orphan page",
        "unanchoredEvidence": "Evidence without a locator anchor"
      }
    }''',
    "zh-Hans": '''    "card": {
      "title": "知识卡 Lint（编译式 Wiki L1 质量闸）",
      "subtitle": "按 Knowledge Card 约定对现有知识页做结构检查：断链 / 重复标题 / 无证据断言 / 过期页 / 孤立页 / 证据缺定位锚。",
      "ok": "未发现问题。",
      "kinds": {
        "brokenSupersedes": "断链（supersedes 指向不存在的页）",
        "duplicateTitle": "重复标题",
        "claimWithoutEvidence": "无证据断言",
        "stalePage": "过期页",
        "orphanPage": "孤立页",
        "unanchoredEvidence": "证据缺定位锚"
      }
    }''',
    "ja": '''    "card": {
      "title": "ナレッジカード Lint（コンパイル済み Wiki L1 ゲート）",
      "subtitle": "ナレッジカード規約に沿って既存のナレッジページを構造検査：リンク切れ / タイトル重複 / 証拠のない主張 / 古いページ / 孤立ページ / 位置指定のない証拠。",
      "ok": "問題は見つかりませんでした。",
      "kinds": {
        "brokenSupersedes": "リンク切れ（supersedes 先が存在しない）",
        "duplicateTitle": "タイトルの重複",
        "claimWithoutEvidence": "証拠のない主張",
        "stalePage": "古いページ",
        "orphanPage": "孤立ページ",
        "unanchoredEvidence": "位置指定のない証拠"
      }
    }''',
    "fr": '''    "card": {
      "title": "Lint des fiches de connaissance (portail Wiki compilé L1)",
      "subtitle": "Contrôles structurels des pages existantes selon la convention Knowledge Card : liens brisés / titres en double / affirmations sans preuve / pages périmées / pages orphelines / preuves sans ancre de localisation.",
      "ok": "Aucun problème détecté.",
      "kinds": {
        "brokenSupersedes": "Lien brisé (cible supersedes inexistante)",
        "duplicateTitle": "Titre en double",
        "claimWithoutEvidence": "Affirmation sans preuve",
        "stalePage": "Page périmée",
        "orphanPage": "Page orpheline",
        "unanchoredEvidence": "Preuve sans ancre de localisation"
      }
    }''',
    "de": '''    "card": {
      "title": "Knowledge-Card-Lint (kompilierte Wiki-L1-Schleuse)",
      "subtitle": "Strukturprüfungen bestehender Wissensseiten nach der Knowledge-Card-Konvention: defekte Verweise / doppelte Titel / Behauptungen ohne Belege / veraltete Seiten / verwaiste Seiten / Belege ohne Anker.",
      "ok": "Keine Probleme gefunden.",
      "kinds": {
        "brokenSupersedes": "Defekter Verweis (supersedes-Ziel fehlt)",
        "duplicateTitle": "Doppelter Titel",
        "claimWithoutEvidence": "Behauptung ohne Beleg",
        "stalePage": "Veraltete Seite",
        "orphanPage": "Verwaiste Seite",
        "unanchoredEvidence": "Beleg ohne Anker"
      }
    }''',
    "es": '''    "card": {
      "title": "Lint de fichas de conocimiento (compuerta Wiki compilada L1)",
      "subtitle": "Comprobaciones estructurales de las páginas existentes según la convención Knowledge Card: enlaces rotos / títulos duplicados / afirmaciones sin evidencia / páginas obsoletas / páginas huérfanas / evidencia sin ancla de localización.",
      "ok": "No se encontraron problemas.",
      "kinds": {
        "brokenSupersedes": "Enlace roto (el destino de supersedes no existe)",
        "duplicateTitle": "Título duplicado",
        "claimWithoutEvidence": "Afirmación sin evidencia",
        "stalePage": "Página obsoleta",
        "orphanPage": "Página huérfana",
        "unanchoredEvidence": "Evidencia sin ancla de localización"
      }
    }''',
}

ROOT = Path(__file__).resolve().parent.parent / "src" / "locales"
ok = True
for locale, block in BLOCKS.items():
    path = ROOT / f"{locale}.json"
    lines = path.read_text(encoding="utf-8").split("\n")
    start = next(i for i, ln in enumerate(lines) if '"knowledgePages": {' in ln)
    call_failed = next(
        i for i in range(start + 1, start + 60) if '"callFailed"' in lines[i]
    )
    if '"card": {' in "\n".join(lines[start : call_failed + 2]):
        print(f"[SKIP] {locale}: card block already present")
        continue
    lines[call_failed] = lines[call_failed].rstrip() + ","
    indent_block = block.split("\n")
    lines[call_failed + 1 : call_failed + 1] = indent_block
    path.write_text("\n".join(lines), encoding="utf-8", newline="\n")
    print(f"[OK] {locale}: inserted after line {call_failed + 1}")

# 校验：JSON 可解析且键已存在
import json
for locale in BLOCKS:
    data = json.loads((ROOT / f"{locale}.json").read_text(encoding="utf-8"))
    card = data["knowledgePages"]["card"]
    assert set(card["kinds"]) == {
        "brokenSupersedes", "duplicateTitle", "claimWithoutEvidence",
        "stalePage", "orphanPage", "unanchoredEvidence",
    }, locale
print("[DONE] all locales parse and carry knowledgePages.card")
