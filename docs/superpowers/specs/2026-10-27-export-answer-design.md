# Export an answer: a PDF or Word file the user lays out and edits

Status: approved in brainstorming, pending written-spec review. A spike (§5) comes before the
implementation plan.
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
| PDF writer | A Python PDF library that shapes text with HarfBuzz, chosen by the spike (§5) | Chromium's print-to-PDF (WebView2, Qt WebEngine) draws Thai correctly but writes a garbled Thai text layer: the M5 spike measured 5-44 echoes a page (`thai_echoes`, `docs/spikes/2026-10-m5-results.md`). Copying or searching Thai in such a file fails. |
| Word writer | `python-docx` | Already a dependency (the DOCX parser). Word shapes the text itself. |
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
  copies it into the data folder (`export-logo.png`), so the header can keep it.
- `PUT /api/settings` remembers `page` and `header` (existing route; new typed fields).

### Validation (the ExportDoc comes from the client)

- The doc must match the schema: known kinds and fields, the ranges above, at most 200 blocks, at
  most 20,000 characters a block and 200,000 in all.
- An evidence block's `n` must be a source of that same message, and `picture.page` must be the
  page the core finds for that source now. The core resolves the file from the store; a path or
  file id is never taken from the request.
- The logo is read only from the data folder, never from a path in a request.

### Modules

A new package, `tamra.export`, owning this stage:
- `doc.py`: the ExportDoc types, `build(message, ...)` (§2), and `validate(doc, message)`.
- `pdf.py`: `to_pdf(doc, pictures) -> bytes`, using the library the spike picks.
- `docx.py`: `to_docx(doc, pictures) -> bytes`, using `python-docx`. Thai runs get a
  complex-script font (`w:cs`) so Word does not fall back to a font without Thai.
- `labels.py`: the en and th fixed texts and the date format.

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
- The embedded fonts are missing (§5 decides where they come from): export is refused with a
  clear message, rather than writing a file with missing glyphs.

## 5. Spike before the plan

Results go to `docs/spikes/2026-10-export-pdf-spike.md`.

1. **PDF library.** Try fpdf2 with uharfbuzz, and ReportLab, on a page of mixed Thai, English
   and Chinese with a page picture. Pass: text extracted with pypdfium2 gives `thai_echoes == 0`,
   Chinese comes back exactly, and the page looks right. Check each license: fpdf2 is LGPL-3.0,
   and CLAUDE.md allows LGPL only for PySide6, so that choice goes back to the owner first.
2. **Fonts.** System fonts (Windows: Leelawadee UI, Microsoft YaHei; Ubuntu once its support is
   merged: Noto Sans Thai, Noto Sans CJK) against bundled Noto fonts. Record the size the
   bundle grows by, whether subsetting works, and whether the fonts may be embedded.
3. **Speed.** A 3-page doc with 2 page pictures must build and render for the preview in about
   0.5 s on a low-spec laptop. If not, preview only the pages that changed, or a lower scale.
4. **Word.** A file from `python-docx` with Thai, Chinese and pictures opens correctly in Word
   and LibreOffice.

## 6. Testing

- `doc.py`: only cited sources become evidence blocks; a changed or missing file gives no
  picture and `changed: true`; notes have no picture; a message with no cited source is refused;
  `validate` refuses another message's `n`, a wrong page, unknown fields, and oversized text.
- `pdf.py`: the text extracted from the output has the question and answer, `thai_echoes == 0`,
  and the Chinese test string, the same check as the spike, kept as a regression test.
- `docx.py`: read the output back with `python-docx` and compare the text and the picture count.
- The viewer's new render: the highlight's pixels are blended inside the boxes and unchanged
  outside; the crop contains every box.
- Routes, with the in-memory store: 404, 400, the preview's page count, save cancelled, and a
  failed write leaving no file behind.
- UI (Vitest): the button only on answers with a cited source; drag to reorder; edit and delete
  blocks; one preview request per pause, with the older one aborted; "Discard your changes?" after
  an edit; Save with the chosen format.
