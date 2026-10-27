# Export an answer: a PDF or Word file the user lays out and edits

Status: approved. Spike done (`docs/spikes/2026-10-export-pdf-spike.md`, summary in §5). Plan:
`docs/superpowers/plans/2026-10-27-export-answer.md`.
Date: 2026-10-27.

## Goal

An answer with citations lives only inside Tamra today. A user who wants to send it to a
colleague has to copy the text and lose the sources. **Export** turns one answer into a PDF or
Word file: the question, the answer, and each cited source with its file, location, text, and a
picture of the PDF page with the passage highlighted. The user lays the file out and edits it
before saving: page size and font size, the order and size of the blocks, an organisation
header, and free text. A preview of the real file updates as they edit.

This is the first of three document features. The others get their own specs:
1. **Export an answer** (this spec).
2. **Check my draft** (`docs/design/Idea 3 · Check my draft.png`): check each statement of a
   pasted text against a project. It brings the per-sentence support check, which export can
   then offer as an option.
3. **Draft a document from sources**: the model writes a cited document section by section,
   checks it with (2), and the user exports it with (1).

### The file is not proof

Every block can be edited, including the answer and the source text. So the file does not
claim to be evidence or checked: the feature is called "Export answer", and the footer says only
"Made with Tamra <version> · <export date>". The mockup's title "Answer with evidence"
(`docs/design/Idea 5 · Export with proof.png`) is not used. Marking edited blocks can be added
later without changing the model (§2).

### Decisions

| Decision | Choice | Reason |
|---|---|---|
| Scope of one export | One answer | Each answer has its own numbered sources. A whole chat can come later. |
| Formats | PDF and Word | Readers read or forward a PDF; others paste a Word file into their own work. |
| PDF writer | fpdf2 (LGPL-3.0, allowed by the owner) with HarfBuzz shaping (`uharfbuzz`) | The only library in the spike that drew Thai correctly (§5). Chromium's print-to-PDF (WebView2, Qt WebEngine) draws Thai correctly but writes a garbled Thai text layer: the M5 spike measured 5-44 echoes a page (`thai_echoes`, `docs/spikes/2026-10-m5-results.md`). |
| PDF text layer | Each drawn line is wrapped in a marked-content span whose `/ActualText` is the line's source text | Shaped Thai glyphs extract in the wrong order (10 echoes in the spike). PDFium reads `/ActualText` instead, so copying and Tamra's own indexing get the exact text. One span per line, so no span crosses a page break. |
| Thai line breaks | ICU's line breaker (Windows' `icu.dll`, through ctypes), with a U+200B at each break opportunity | fpdf2 breaks only at spaces, so a Thai run without spaces broke inside words and even inside clusters. ICU has the Thai dictionary and needs no new dependency. |
| Fonts | System fonts: Leelawadee UI (regular, bold) for Thai and Latin, Microsoft YaHei for Chinese, added only when the doc has Chinese | All allow editable embedding (`fsType 0x0008`). Nothing to bundle. YaHei takes 0.33 s to load, so a doc without Chinese skips it. |
| Word writer | `python-docx`, with the fonts and `w:lang` set on the Normal style | Already a dependency (the DOCX parser). Word shapes the text itself. Fonts set on each run are not enough: the template's theme fonts win and Word draws Thai in Angsana New (§5). |
| Platforms | Windows. On Ubuntu export answers 503 until a follow-up adds ICU's versioned symbols (`ubrk_open_74`) and the Noto fonts | Ubuntu support is on its own branch. The spike could not test fpdf2 with Noto Sans CJK (CFF outlines). |
| Editor | A side panel of blocks; the preview is the real PDF, re-rendered after edits | One layout engine, so the saved file matches the preview. Editing on the page itself would need a second layout in React, and Chromium and the PDF library break Thai lines differently, so page breaks would not match. |
| What can be edited | Everything: page, header, block order and size, all text; blocks can be added and deleted | The user's choice. See "The file is not proof". |
| Persistence | None: the export dialog is one-shot. The organisation header and page settings are remembered in settings. | Closing a dialog with edits asks first, so no work is lost by accident. |

Out of scope (YAGNI): exporting a whole chat or several answers, saving an export to reopen
later, the per-sentence support check (comes with "Check my draft"), the model's thinking
(`messages` does not store it), context lines around a passage (the mockup's unhighlighted lines
11 and 14), rendered math (math stays as its LaTeX text), editing directly on the page, rich text
(bold, lists) in text blocks, and marking which blocks were edited.

## 1. What the user sees

- An answer that cites at least one source (an `[n]` in its text that matches a stored source)
  shows an **Export** button next to its model label. A Chat-mode reply and a not-found reply
  have no sources and no button.
- The button opens the export dialog:
  - **Left: the block panel.**
    - Format: PDF | Word.
    - Page: A4 | Letter, portrait | landscape, margins, font size.
    - Header: organisation name, a logo, and a short note.
    - The blocks in order. Each can be dragged to a new place, edited, or deleted. "Add text"
      inserts a free-text block. An evidence block also has: show page picture (on/off),
      picture width (%), and "crop to the highlight".
  - **Right: the preview**, the pages of the real PDF as images. It updates 300 ms after the
    user stops editing. When Word is the format, the preview shows the same content as a PDF
    and says "Word layout may differ slightly".
  - **Save** opens the OS save dialog. Its starting folder is the user's Documents folder,
    and the file name defaults to the question's first words and the date. Cancel does nothing.
- Closing the dialog after an edit asks "Discard your changes?" (`ConfirmDialog`).
- In `--dev` (a normal browser) Save returns 501, as the folder and file pickers do.

**Known limit:** a file saved into a project's folder is indexed like any other file there.

## 2. The export document

The core builds an **ExportDoc** from a message. The UI edits it and sends it back for the preview
and for saving. It is plain JSON:

```
{
  "language": "en" | "th",   // the settings language: the writers' fixed texts follow it
  "page":   {"size": "a4" | "letter", "orientation": "portrait" | "landscape",
             "margin_mm": 10..40, "font_pt": 9..16},
  "header": {"org": str, "note": str, "logo": bool},
  "blocks": [Block, ...]
}
Block = {"kind": "title" | "meta" | "question" | "answer" | "text", "text": str}
      | {"kind": "evidence", "n": int, "label": str, "text": str,
         "picture": null | {"page": int, "width_pct": 30..100, "crop": bool},
         "changed": bool}
```

The first ExportDoc has, in order: `title` ("Answer from Tamra"), `meta` (project, answer date,
and model), `question` (the user message before the answer), `answer` (its text with `[n]` as is),
then one `evidence` block for each cited source in order of `n`:
- `label`: the file name and `location_label`, for example "คู่มือพนักงาน-2026.pdf · p. 14".
- `text`: the stored `text_snapshot`, which is what the model was given.
- `picture`: the page that the viewer's `locate` finds for the passage, when the source is a PDF,
  the file is unchanged (`core.source_changed` is false) and the passage is found. Otherwise
  `null`, and the block says "The document changed after this answer" when `changed` is true.
  Pictures are never taken from a file whose content differs from what the answer saw.
- A project-notes source (`is_notes`) has the label "Your project notes", its saved text, and no
  picture.

The labels, dates and fixed texts are in the settings language (`settings.language`, en or th).
Thai dates use the Buddhist era. `page` and `header` start from the remembered settings.

## 3. Architecture

### API

- `GET /api/messages/{id}/export`: the first ExportDoc. 404 if there is no such message. 400 if it
  is not an answer, or it cites no source.
- `POST /api/messages/{id}/export/preview` with `{"doc": ExportDoc}`: `{"pages": [PNG as base64,
  ...]}` at a preview scale. The UI aborts a pending preview request when it sends a newer one.
- `POST /api/messages/{id}/export` with `{"doc": ExportDoc, "format": "pdf" | "docx"}`: the core
  opens the save dialog. It writes the file to a temporary file next to the target, then
  replaces the target, so a failed write leaves no broken file. It replies `{"path": str}`, or
  `{"path": null}` when the user cancels.
- `POST /api/export/logo`: the core opens a file dialog for a PNG or JPEG (at most 2 MB) and
  copies it into the data folder (`export-logo`; the writers read its type from its bytes), so
  the header can keep it.
- `PUT /api/settings` remembers `page` and `header` (existing route). The new settings are
  `export_paper` (`a4` | `letter`), `export_orientation` (`portrait` | `landscape`),
  `export_margin_mm` (10-40), `export_font_pt` (9-16), `export_org` (at most 200 characters),
  `export_note` (at most 500) and `export_logo` (bool). The UI saves them after a successful save.
- In `--dev` (no window) the save and logo routes answer 501. When ICU or a font is missing, every
  export route answers 503 "Export is not available on this computer: <what is missing>."

### Validation (the ExportDoc comes from the client)

- The doc must match the schema: known kinds and fields, the ranges above, at most 200 blocks, at
  most 20,000 characters a block and 200,000 in all.
- An evidence block's `n` must be a source of that same message, and `picture.page` must be the
  page the core finds for that source now. The core resolves the file from the store; a path or
  file id is never taken from the request.
- The logo is read only from the data folder, never from a path in a request.

### Modules

A new package, `tamra.export`, owning this stage:
- `doc.py`: the ExportDoc types (pydantic, unknown fields refused), `build(core, message_id)`
  (§2), and `check_against(doc, message, pictures)`.
- `breaks.py`: `with_breaks(text)`, the text with U+200B at ICU's line-break opportunities.
- `fonts.py`: the system font files; `ExportUnavailable` when one is missing.
- `pdf.py`: `to_pdf(doc, pictures, logo, fonts) -> bytes` with fpdf2. Each paragraph is split
  into lines with fpdf2's dry run, and each line is drawn with its own `/ActualText` span.
- `docx.py`: `to_docx(doc, pictures, logo) -> bytes` with `python-docx`. Only the Normal style
  is used (bold and size on runs), with the fonts and `w:lang` the spike found.
- `labels.py`: the en and th fixed texts, the location labels, and the date format.
- `api.py`: the routes, added to the app by `create_app`.

The packaged exe ships fpdf2 as plain `.py` files (PyInstaller's `module_collection_mode`) with
its license, and NOTICE names it, so a user can replace it as LGPL-3.0 requires. `selfcheck`
gains an `export` check that writes a small Thai and Chinese PDF and reads it back, which proves
fpdf2, fontTools, uharfbuzz, ICU and the fonts work in the frozen exe.

Reused, not copied:
- `viewer`: `locate`, `pdf_rects` / `ocr_rects`, and page rendering. The viewer gains one
  function that renders a page with its highlight boxes drawn into the image (blended in numpy
  before the PNG encoding), with an optional crop to the boxes plus a margin. Both writers use
  it, so a highlight looks the same in PDF and Word. PDFium calls hold `PDFIUM_LOCK`, including
  rendering the exported PDF for the preview.
- `answer`: `location_label`, `is_notes`. `attribution`: the `[n]` markers a text cites.
- `core.source_changed`, `core.document`.
- `app.py`: a save dialog (`webview.FileDialog.SAVE`) beside `FolderPicker` and `FilePicker`.

## 4. Errors

- Saving fails (disk full, no permission, file in use): the dialog shows the reason. The
  ExportDoc stays in the dialog, so the user can try another place.
- A source file goes away or changes while the dialog is open: the next preview or save drops
  that picture and marks the block `changed`. The text stays.
- A preview fails: the last good preview stays, with an error line under it.
- ICU or a system font is missing: export is refused (503) with what is missing, rather than
  writing a file with missing glyphs or Thai broken inside words.

## 5. Spike results

Full results: `docs/spikes/2026-10-export-pdf-spike.md`.

1. **PDF library.** fpdf2 with shaping, U+200B breaks from ICU, and `/ActualText` passed: Thai is
   drawn correctly, lines break between words, and pypdfium2 extracts every test string exactly
   with `thai_echoes == 0`. ReportLab lost marks and characters, and drew U+200B as a space.
2. **Fonts.** The Windows system fonts all allow editable embedding. Subsetting works: 3 pages
   with 2 pictures are 111 KB (137 KB with Chinese). Bundled fonts were not needed.
3. **Speed** (Ryzen 7 250; no low-spec laptop measured). A 3-page doc in Thai and English builds
   and renders for the preview in about 0.27 s. With Chinese it is about 0.77 s, 0.33 s of which
   is loading YaHei. Keeping the loaded font between previews is a follow-up if this is too slow.
4. **Word.** Word draws Thai in Leelawadee UI only when the Normal style has explicit fonts, no
   theme fonts, and `w:lang w:bidi="th-TH"`. LibreOffice was not tested.

## 6. Testing

- `doc.py`: only cited sources become evidence blocks; a changed or missing file gives no
  picture and `changed: true`; notes have no picture; a message with no cited source is refused;
  the ExportDoc model refuses unknown fields and oversized text, and `check_against` refuses
  another message's `n` and a wrong page.
- `breaks.py`: Thai words are split ("การ|จัด|ทำ"), a space is not doubled, and characters
  outside the BMP keep their offsets.
- `pdf.py`: the text extracted from the output has the question and answer, `thai_echoes == 0`,
  and the Chinese test string, the same check as the spike, kept as a regression test. A
  paragraph that runs onto a second page still extracts exactly.
- `selfcheck`: the `export` check passes from source and in the built exe.
- `docx.py`: read the output back with `python-docx` and compare the text and the picture count.
- The viewer's new render: the highlight's pixels are blended inside the boxes and unchanged
  outside; the crop contains every box.
- Routes, with the in-memory store: 404, 400, the preview's page count, save cancelled, and a
  failed write leaving no file behind.
- UI (Vitest): the button only on answers with a cited source; drag to reorder; edit and delete
  blocks; one preview request per pause, with the older one aborted; "Discard your changes?" after
  an edit; Save with the chosen format.
