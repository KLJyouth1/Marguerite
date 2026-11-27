---
name: nano-pdf
description: Edit one page of a PDF from a natural-language instruction with host tools — `pdf` to read, `execute_code` (PyMuPDF, else create_pdf_report + pypdf) to rewrite. No external CLI. Not for regenerating a whole deck.
when_to_use: "edit text on one PDF page"
description_zh: "用宿主 pdf + execute_code 工具按自然语言指令修改 PDF 某一页（不依赖外部 CLI）。整份重排请用 create_pdf_report，不适用本技能。"
homepage: https://pypi.org/project/nano-pdf/
provenance:
  origin: openclaw-derived
  license: MIT
  upstream_url: https://github.com/openclaw/openclaw
  maintained_by: OpenSquilla
metadata:
  {
    "openclaw":
      {
        "emoji": "📄",
        "requires": { "bins": [] },
      },
  }
---

# nano-pdf

Apply a natural-language edit to one page of a PDF using host tools. There is no
`nano-pdf` executable in this runtime — do not try to install or run it.

## Host procedure

1. **Locate the page and read its text.** Use the `pdf` tool — its only parameters
   are `path`, `pages` (1-based, e.g. `"1"` or `"2-3"`), and an optional `prompt`:

   ```text
   pdf(path="deck.pdf", pages="1")
   ```

   If the text layer is empty (a scanned page), say so instead of guessing the
   content; a scan has to be regenerated, not text-edited.

2. **Decide the edit shape.**
   - Wording/typo change inside an existing text layer → step 3A.
   - Layout change, or text baked into an image → step 3B.

3. **Rewrite the page.**

   **3A — redact + insert (needs PyMuPDF).** Preflight first, then edit:

   ```python
   import importlib.util
   if importlib.util.find_spec("fitz") is None:
       raise SystemExit("PyMuPDF missing -> use 3B (regenerate the page)")

   import fitz  # PyMuPDF
   doc = fitz.open("deck.pdf")
   page = doc[0]                                  # 0-based; user page "1" is index 0
   for rect in page.search_for("Q2 Results"):
       page.add_redact_annot(rect, fill=(1, 1, 1))
   page.apply_redactions()
   page.insert_text((72, 96), "Q3 Results", fontsize=18, fontname="helv")
   doc.save("deck.edited.pdf")
   ```

   **3B — regenerate the page and splice it in (pypdf only).** Render the
   replacement page with `create_pdf_report`, then replace that one page:

   ```python
   from pypdf import PdfReader, PdfWriter
   old = PdfReader("deck.pdf")
   new_page = PdfReader("page1.replacement.pdf").pages[0]
   idx = 0                                        # 0-based
   writer = PdfWriter()
   for i, page in enumerate(old.pages):
       writer.add_page(new_page if i == idx else page)
   with open("deck.edited.pdf", "wb") as fh:
       writer.write(fh)
   ```

   Report which branch you took and why.

4. **Verify the output.** Re-run `pdf(path="deck.edited.pdf", pages="1")` and
   confirm the new string is present and the old one is gone. Report both the
   input page text and the changed sentence.

## Boundaries

- Never edit a PDF in place: always write a sibling `*.edited.pdf` and report both paths.
- Page numbers shown to the user are 1-based; the script index is 0-based. State
  which one you used.
- If the page is a scan or the edit spans layout, regenerate the page with
  `create_pdf_report` instead of pixel-editing.

