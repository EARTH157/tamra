# Export an Answer Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An answer that cites sources can be exported as a PDF or Word file that the user lays
out and edits in a dialog with a live preview of the real PDF.

**Architecture:** A new package `tamra.export` owns the stage. `doc.py` builds an ExportDoc (JSON)
from a saved answer and checks the one the UI sends back. `pdf.py` writes it with fpdf2:
HarfBuzz shapes the Thai, ICU's break opportunities (`breaks.py`) let lines break between words,
and each line carries `/ActualText` so its text layer is exact. `docx.py` writes it with
python-docx. `api.py` adds the routes. The UI's `ExportDialog` edits the doc in a block panel and
shows the PNG pages the core renders from the real PDF.

**Tech Stack:** Python 3.12 (uv), FastAPI, pydantic, fpdf2 2.8.9 + uharfbuzz, python-docx,
pypdfium2, Windows ICU (`icu.dll`) through ctypes, React 19 + TypeScript, Vitest.

**Spec:** `docs/superpowers/specs/2026-10-27-export-answer-design.md`. Spike:
`docs/spikes/2026-10-export-pdf-spike.md`.

## Global Constraints

- License: fpdf2 (LGPL-3.0) is the only LGPL dependency allowed. It ships as plain `.py` files
  beside the exe, with its license, the GPL text and a NOTICE entry (CLAUDE.md).
- Pin `fpdf2==2.8.9`: `pdf.py` writes `/ActualText` with fpdf2's private `_out`.
- Windows only for now. On other platforms, ICU and the fonts raise `ExportUnavailable`, the
  routes answer 503, and the export tests skip.
- No path from a request. The save path comes from the OS save dialog in the core, the logo path
  from the OS open dialog in the core, and source files from the store.
- Limits (spec §2-§3): at most 200 blocks, 20,000 characters a block and 200,000 in all; margins
  10-40 mm; font 9-16 pt; organisation at most 200 characters, note at most 500; picture width
  30-100 %; logo a PNG or JPEG of at most 2 MB.
- The preview is asked for 300 ms after the last edit, rendered at scale 1.0, at most 20 pages.
  Pictures in the file are rendered at scale 2.0.
- UI strings: every key in `ui/src/strings/en.ts` and `th.ts` (same keys). Code, comments, docs
  and commit messages in English. Commits end with
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Python style: ruff, line length 100. Run `uv run ruff check` and `uv run ruff format` before
  each commit.

---

### Task 1: ICU line-break opportunities

**Files:**
- Create: `src/tamra/export/__init__.py`
- Create: `src/tamra/export/breaks.py`
- Test: `tests/test_export_breaks.py`

**Interfaces:**
- Produces: `tamra.export.ExportUnavailable(Exception)`, `tamra.export.LOGO_FILE = "export-logo"`,
  `tamra.export.breaks.ZWSP = "\u200b"`, `breaks(text: str) -> list[int]` (code-point offsets
  where a line may break, ending with `len(text)`), `with_breaks(text: str) -> str`.

- [ ] **Step 1: Write the failing tests**

`tests/test_export_breaks.py`:

```python
"""ICU line-break opportunities for exported text (export spec §3)."""

import sys

import pytest

from tamra.export import ExportUnavailable
from tamra.export import breaks as breaks_module
from tamra.export.breaks import ZWSP, breaks, with_breaks

pytestmark = pytest.mark.skipif(sys.platform != "win32", reason="ICU is Windows' icu.dll for now")


def test_thai_words_get_break_opportunities():
    assert with_breaks("การจัดทำเอกสาร").split(ZWSP) == ["การ", "จัด", "ทำ", "เอกสาร"]


def test_a_break_after_a_space_adds_nothing():
    assert with_breaks("ผู้ใหญ่ น้ำ") == "ผู้ใหญ่ น้ำ"
    assert with_breaks("New employees get 6 days.") == "New employees get 6 days."


def test_chinese_breaks_between_characters():
    assert with_breaks("新员工") == f"新{ZWSP}员{ZWSP}工"


def test_offsets_survive_characters_outside_the_bmp():
    text = "😀การจัด"
    assert with_breaks(text).replace(ZWSP, "") == text
    assert f"การ{ZWSP}จัด" in with_breaks(text)
    assert all(0 < cut <= len(text) for cut in breaks(text))


def test_empty_text_has_no_breaks():
    assert breaks("") == []
    assert with_breaks("") == ""


def test_off_windows_export_is_unavailable(monkeypatch):
    breaks_module._icu.cache_clear()
    monkeypatch.setattr(breaks_module.sys, "platform", "linux")
    try:
        with pytest.raises(ExportUnavailable, match="ICU"):
            breaks("ก")
    finally:
        breaks_module._icu.cache_clear()
```

- [ ] **Step 2: Run the tests to see them fail**

Run: `uv run pytest tests/test_export_breaks.py -v`
Expected: FAIL with `ModuleNotFoundError: No module named 'tamra.export'`.

- [ ] **Step 3: Write the package and the breaker**

`src/tamra/export/__init__.py`:

```python
"""Export an answer as a PDF or Word file (docs/superpowers/specs/2026-10-27-export-answer-design.md)."""

LOGO_FILE = "export-logo"  # the header's logo in the data folder; its type is read from its bytes


class ExportUnavailable(Exception):
    """Something export needs is missing on this computer; the message names it."""
```

`src/tamra/export/breaks.py`:

```python
"""Where a line of exported text may break: ICU's line breaker, which knows Thai words.

fpdf2 breaks lines only at spaces, and Thai writes words without them, so a long Thai run broke
inside words and even inside clusters. ICU (icu.dll, part of Windows 10 1903 and later) has the
Thai dictionary; a U+200B at each of its break opportunities lets fpdf2 break between words.
"""

import ctypes
import sys
from functools import cache

from tamra.export import ExportUnavailable

ZWSP = "\u200b"
_UBRK_LINE = 2


@cache
def _icu() -> ctypes.CDLL:
    if sys.platform != "win32":
        raise ExportUnavailable("ICU (export needs Windows for now)")
    try:
        icu = ctypes.CDLL("icu.dll")
    except OSError as e:
        raise ExportUnavailable("ICU (icu.dll)") from e
    icu.ubrk_open.restype = ctypes.c_void_p
    icu.ubrk_open.argtypes = [
        ctypes.c_int,
        ctypes.c_char_p,
        ctypes.c_wchar_p,  # UTF-16 on Windows, as ICU's UChar
        ctypes.c_int32,
        ctypes.POINTER(ctypes.c_int),
    ]
    for name in ("ubrk_first", "ubrk_next", "ubrk_close"):
        getattr(icu, name).argtypes = [ctypes.c_void_p]
    icu.ubrk_first.restype = icu.ubrk_next.restype = ctypes.c_int32
    return icu


def breaks(text: str) -> list[int]:
    """The offsets in text (code points) where a line may break, the last one len(text)."""
    if not text:
        return []
    icu = _icu()
    buffer = ctypes.create_unicode_buffer(text)  # ICU reads it while iterating: keep it alive
    status = ctypes.c_int(0)
    it = icu.ubrk_open(_UBRK_LINE, b"th", buffer, len(buffer) - 1, ctypes.byref(status))
    if not it or status.value > 0:  # ICU errors are positive; warnings are negative
        raise ExportUnavailable(f"ICU line breaking (error {status.value})")
    index_of, unit = {}, 0  # ICU counts UTF-16 units: an emoji is two
    for i, char in enumerate(text):
        index_of[unit] = i
        unit += 2 if ord(char) > 0xFFFF else 1
    index_of[unit] = len(text)
    try:
        icu.ubrk_first(it)
        cuts = []
        while (n := icu.ubrk_next(it)) != -1:
            cuts.append(index_of[n])
        return cuts
    finally:
        icu.ubrk_close(it)


def with_breaks(text: str) -> str:
    """text with a U+200B at each break opportunity that is not already next to a space."""
    out, start = [], 0
    for cut in breaks(text):
        if cut >= len(text):
            break
        out.append(text[start:cut])
        if not text[cut - 1].isspace() and not text[cut].isspace():
            out.append(ZWSP)
        start = cut
    out.append(text[start:])
    return "".join(out)
```

- [ ] **Step 4: Run the tests to see them pass**

Run: `uv run pytest tests/test_export_breaks.py -v`
Expected: 6 passed.

- [ ] **Step 5: Commit**

```bash
uv run ruff check src/tamra/export tests/test_export_breaks.py
uv run ruff format src/tamra/export tests/test_export_breaks.py
git add src/tamra/export tests/test_export_breaks.py
git commit -m "feat(export): ICU line-break opportunities for Thai and Chinese"
```

---

### Task 2: Export labels

**Files:**
- Create: `src/tamra/export/labels.py`
- Test: `tests/test_export_labels.py`

**Interfaces:**
- Consumes: `tamra.answer.location_label(location: dict) -> str`.
- Produces: `TEXTS: dict[str, dict[str, str]]`, `text(language: str, key: str, **params) -> str`,
  `date_text(moment: datetime, language: str) -> str`,
  `location_text(location: dict, language: str) -> str`. Keys: `title`, `question`, `answer`,
  `source` (`{n}`), `changed`, `notes`, `made_with` (`{version}`, `{date}`).

- [ ] **Step 1: Write the failing tests**

`tests/test_export_labels.py`:

```python
"""The export's fixed texts, location labels and dates (export spec §2)."""

from datetime import datetime

from tamra.export.labels import TEXTS, date_text, location_text, text


def test_texts_are_in_the_settings_language():
    assert text("en", "title") == "Answer from Tamra"
    assert text("th", "title") == "คำตอบจาก Tamra"
    assert text("th", "source", n=2) == "แหล่งที่ 2"
    assert text("en", "made_with", version="0.2.0", date="4 Oct 2026") == (
        "Made with Tamra 0.2.0 · 4 Oct 2026"
    )


def test_every_text_has_both_languages():
    assert TEXTS["en"].keys() == TEXTS["th"].keys()


def test_dates_in_english_and_in_the_buddhist_era():
    moment = datetime(2026, 10, 4, 9, 30)
    assert date_text(moment, "en") == "4 Oct 2026"
    assert date_text(moment, "th") == "4 ต.ค. 2569"


def test_locations_in_thai():
    assert location_text({"kind": "pdf", "page_start": 14, "page_end": 14}, "th") == "หน้า 14"
    assert location_text({"kind": "pdf", "page_start": 3, "page_end": 4}, "th") == "หน้า 3–4"
    assert (
        location_text({"kind": "pdf", "page_start": 2, "page_end": 2, "ocr": True}, "th")
        == "หน้า 2 · OCR"
    )
    docx = {"kind": "docx", "paragraph_start": 3, "paragraph_end": 4, "heading_path": ["3", "3.2"]}
    assert location_text(docx, "th") == "3 > 3.2, ย่อหน้า 4–5"
    assert location_text({"kind": "text", "line_start": 7, "line_end": 9}, "th") == "บรรทัด 7–9"
    assert location_text({"kind": "notes"}, "th") == ""


def test_locations_in_english_are_the_ui_labels():
    assert location_text({"kind": "pdf", "page_start": 14, "page_end": 14}, "en") == "p. 14"
```

- [ ] **Step 2: Run the tests to see them fail**

Run: `uv run pytest tests/test_export_labels.py -v`
Expected: FAIL with `ModuleNotFoundError: No module named 'tamra.export.labels'`.

- [ ] **Step 3: Write the labels**

`src/tamra/export/labels.py`:

```python
"""The export's fixed texts, location labels and dates, in the settings language (en or th)."""

from datetime import datetime

from tamra.answer import location_label

TEXTS = {
    "en": {
        "title": "Answer from Tamra",
        "question": "Question",
        "answer": "Answer",
        "source": "Source {n}",
        "changed": "The document changed after this answer, so its page is not shown.",
        "notes": "Your project notes",
        "made_with": "Made with Tamra {version} · {date}",
    },
    "th": {
        "title": "คำตอบจาก Tamra",
        "question": "คำถาม",
        "answer": "คำตอบ",
        "source": "แหล่งที่ {n}",
        "changed": "เอกสารเปลี่ยนไปหลังคำตอบนี้ จึงไม่แสดงภาพหน้า",
        "notes": "โน้ตของโปรเจกต์",
        "made_with": "สร้างด้วย Tamra {version} · {date}",
    },
}
_EN_MONTHS = ("Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec")
_TH_MONTHS = (
    "ม.ค.", "ก.พ.", "มี.ค.", "เม.ย.", "พ.ค.", "มิ.ย.", "ก.ค.", "ส.ค.", "ก.ย.", "ต.ค.", "พ.ย.", "ธ.ค.",
)  # fmt: skip


def text(language: str, key: str, **params: object) -> str:
    return TEXTS[language][key].format(**params)


def date_text(moment: datetime, language: str) -> str:
    """"4 Oct 2026", or "4 ต.ค. 2569" in Thai (the Buddhist era)."""
    if language == "th":
        return f"{moment.day} {_TH_MONTHS[moment.month - 1]} {moment.year + 543}"
    return f"{moment.day} {_EN_MONTHS[moment.month - 1]} {moment.year}"


def location_text(location: dict, language: str) -> str:
    """Where a passage is in its file: the UI's label in English, its Thai form in Thai."""
    if language != "th":
        return location_label(location)
    kind = location.get("kind")
    if kind == "pdf":
        pages = _span("หน้า", location["page_start"], location["page_end"])
        return f"{pages} · OCR" if location.get("ocr") else pages
    if kind == "docx":
        paragraphs = _span(
            "ย่อหน้า", location["paragraph_start"] + 1, location["paragraph_end"] + 1
        )
        path = " > ".join(location.get("heading_path") or [])
        return f"{path}, {paragraphs}" if path else paragraphs
    if kind == "text":
        return _span("บรรทัด", location["line_start"], location["line_end"])
    return ""


def _span(word: str, start: int, end: int) -> str:
    return f"{word} {start}" if start == end else f"{word} {start}–{end}"
```

- [ ] **Step 4: Run the tests to see them pass**

Run: `uv run pytest tests/test_export_labels.py -v`
Expected: 5 passed.

- [ ] **Step 5: Commit**

```bash
uv run ruff check src/tamra/export tests/test_export_labels.py
uv run ruff format src/tamra/export tests/test_export_labels.py
git add src/tamra/export/labels.py tests/test_export_labels.py
git commit -m "feat(export): fixed texts, Thai location labels and Buddhist-era dates"
```

---

### Task 3: The answer's question, and the remembered page and header

**Files:**
- Modify: `src/tamra/store/repo.py` (after `get_message`, around line 715)
- Modify: `src/tamra/settings.py`
- Modify: `ui/src/types.ts` (the `Settings` type, around line 251)
- Modify: `ui/src/settings.ts` (`DEFAULT_SETTINGS`, around line 18)
- Test: `tests/test_store_chats.py`, `tests/test_settings.py`, `tests/test_server_settings.py`

**Interfaces:**
- Produces: `Store.question_for(message_id: int) -> str | None`; settings fields `export_paper`
  (`"a4"|"letter"`, default `"a4"`), `export_orientation` (`"portrait"|"landscape"`,
  `"portrait"`), `export_margin_mm` (int 10-40, 20), `export_font_pt` (int 9-16, 11),
  `export_org` (str ≤200, `""`), `export_note` (str ≤500, `""`), `export_logo` (bool, False);
  constants `tamra.settings.EXPORT_MARGIN_MM = (10, 40)`, `EXPORT_FONT_PT = (9, 16)`,
  `EXPORT_ORG_CHARS = 200`, `EXPORT_NOTE_CHARS = 500`.

- [ ] **Step 1: Write the failing tests**

Append to `tests/test_store_chats.py` (it has a `store` fixture: a `Store` on a temp file):

```python
def test_question_for_is_the_last_question_before_the_answer(store):
    chat = store.create_chat()
    store.add_user_message(chat.id, "first")
    first = store.add_assistant_message(chat.id, "one", provider=None, model=None, sources=[])
    store.add_user_message(chat.id, "second")
    second = store.add_assistant_message(chat.id, "two", provider=None, model=None, sources=[])
    assert store.question_for(first) == "first"
    assert store.question_for(second) == "second"
    assert store.question_for(999) is None
```

In `tests/test_settings.py`, add these entries to the `changes` dict of
`test_every_field_round_trips`:

```python
        "export_paper": "letter",
        "export_orientation": "landscape",
        "export_margin_mm": 15,
        "export_font_pt": 12,
        "export_org": "ACME",
        "export_note": "Internal",
        "export_logo": True,
```

and append:

```python
@pytest.mark.parametrize(
    ("field", "value"),
    [
        ("export_paper", "a3"),
        ("export_orientation", "sideways"),
        ("export_margin_mm", 5),
        ("export_margin_mm", 41),
        ("export_margin_mm", True),
        ("export_margin_mm", "20"),
        ("export_font_pt", 17),
        ("export_org", "x" * 201),
        ("export_note", "x" * 501),
        ("export_logo", "yes"),
    ],
)
def test_export_settings_are_checked(store, field, value):
    with pytest.raises(ValueError, match=field):
        save_settings(store, {field: value})
```

(Import `pytest` at the top if the file does not already.)

In `tests/test_server_settings.py`, `test_get_settings_has_every_setting_and_the_key_state`, add
after `"mcp_enabled": False,`:

```python
        "export_paper": "a4",
        "export_orientation": "portrait",
        "export_margin_mm": 20,
        "export_font_pt": 11,
        "export_org": "",
        "export_note": "",
        "export_logo": False,
```

- [ ] **Step 2: Run the tests to see them fail**

Run: `uv run pytest tests/test_store_chats.py tests/test_settings.py tests/test_server_settings.py -v`
Expected: FAIL: `AttributeError: 'Store' object has no attribute 'question_for'`, and the
settings tests fail on the unknown `export_*` fields.

- [ ] **Step 3: Add `question_for` to the store**

In `src/tamra/store/repo.py`, after `get_message`:

```python
    def question_for(self, message_id: int) -> str | None:
        """The question an answer replies to: the chat's last user message before it."""
        with self._lock:
            row = self._conn.execute(
                "SELECT q.content FROM messages a JOIN messages q ON q.chat_id = a.chat_id"
                " WHERE a.id = ? AND q.role = 'user' AND q.id < a.id"
                " ORDER BY q.id DESC LIMIT 1",
                (message_id,),
            ).fetchone()
        return row[0] if row else None
```

- [ ] **Step 4: Add the export settings**

In `src/tamra/settings.py`, after the `Spacing` alias:

```python
Paper = Literal["a4", "letter"]
Orientation = Literal["portrait", "landscape"]

# The exported answer's page and header (export spec §3), remembered between exports.
EXPORT_MARGIN_MM = (10, 40)  # inclusive
EXPORT_FONT_PT = (9, 16)
EXPORT_ORG_CHARS = 200
EXPORT_NOTE_CHARS = 500
```

At the end of the `Settings` dataclass:

```python
    export_paper: Paper = "a4"
    export_orientation: Orientation = "portrait"
    export_margin_mm: int = 20
    export_font_pt: int = 11
    export_org: str = ""
    export_note: str = ""
    export_logo: bool = False
```

In `_CHOICES` add:

```python
    "export_paper": ("a4", "letter"),
    "export_orientation": ("portrait", "landscape"),
```

After `_CHOICES`:

```python
_RANGES = {"export_margin_mm": EXPORT_MARGIN_MM, "export_font_pt": EXPORT_FONT_PT}
_MAX_CHARS = {"export_org": EXPORT_ORG_CHARS, "export_note": EXPORT_NOTE_CHARS}
```

In `_is_valid`, replace the bool line and add the two new cases before the final `return`:

```python
    if field in ("ask_before_delete", "mcp_enabled", "export_logo"):
        return isinstance(value, bool)
    if field in _RANGES:
        low, high = _RANGES[field]
        return isinstance(value, int) and not isinstance(value, bool) and low <= value <= high
    if field in _MAX_CHARS:
        return isinstance(value, str) and len(value) <= _MAX_CHARS[field]
```

- [ ] **Step 5: Add the fields to the UI's settings**

In `ui/src/types.ts`, in `type Settings`, after `mcp_enabled: boolean;`:

```ts
  /** The exported answer's page and header, remembered between exports. */
  export_paper: "a4" | "letter";
  export_orientation: "portrait" | "landscape";
  export_margin_mm: number;
  export_font_pt: number;
  export_org: string;
  export_note: string;
  export_logo: boolean;
```

In `ui/src/settings.ts`, in `DEFAULT_SETTINGS`, after `mcp_enabled: false,`:

```ts
  export_paper: "a4",
  export_orientation: "portrait",
  export_margin_mm: 20,
  export_font_pt: 11,
  export_org: "",
  export_note: "",
  export_logo: false,
```

- [ ] **Step 6: Run the tests to see them pass**

Run: `uv run pytest tests/test_store_chats.py tests/test_settings.py tests/test_server_settings.py -v`
Expected: all pass.
Run: `npm --prefix ui run build` (type-checks the UI, tests included).
Expected: builds with no type errors. If a test file builds a full `Settings` literal, add the
seven fields there with the defaults above.

- [ ] **Step 7: Commit**

```bash
uv run ruff check src tests && uv run ruff format src tests
git add src/tamra/store/repo.py src/tamra/settings.py ui/src/types.ts ui/src/settings.ts tests
git commit -m "feat(export): the answer's question, and the export page and header settings"
```

---

### Task 4: Highlighted page pictures

**Files:**
- Modify: `src/tamra/viewer.py` (`render_pdf_page`, around line 309)
- Modify: `src/tamra/core.py` (import from `tamra.viewer` at line 50; new method after
  `source_changed`, around line 678)
- Create: `tests/answers.py` (helpers moved from `tests/test_server_attribution.py`)
- Modify: `tests/test_server_attribution.py`
- Test: `tests/test_viewer.py`, `tests/test_passage_page.py`

**Interfaces:**
- Produces: `viewer.HIGHLIGHT_RGB = (251, 231, 161)`, `viewer.CROP_MARGIN = 0.03`,
  `render_marked_page(path: Path, page: int, scale: float, rects: list[tuple[float, float, float, float]], crop: bool = False) -> bytes`,
  `render_pdf_bytes(data: bytes, scale: float, limit: int = 20) -> list[bytes]`,
  `png_size(png: bytes) -> tuple[int, int]`;
  `Core.passage_page(source: SourceRecord) -> tuple[Path, int, list[tuple[float, float, float, float]]] | None`;
  test helpers `answers.Env`, `answers.source`, `answers.make_core`, `answers.client_for`,
  `answers.TOKEN`, `answers.AUTH`.

- [ ] **Step 1: Move the answer test helpers into `tests/answers.py`**

Cut `TOKEN`, `AUTH`, `class Env`, `def source`, `def make_core` and `def client_for` out of
`tests/test_server_attribution.py` into a new `tests/answers.py`, unchanged, under this header:

```python
"""Shared helpers for tests that save answers with sources: a core with a temp project folder."""

from pathlib import Path

import numpy as np
from fakes import FakeEmbedder, FakeLocalLLM, fake_spans
from fastapi.testclient import TestClient

from tamra.answer import AnswerSettings
from tamra.core import Core
from tamra.embedder import MODEL_ID
from tamra.server import create_app
from tamra.store import ChunkInput, SourceRecord
```

In `tests/test_server_attribution.py`, add `from answers import AUTH, TOKEN, Env, client_for,
make_core, source` and remove the imports ruff now reports unused.

Run: `uv run ruff check tests && uv run pytest tests/test_server_attribution.py -q`
Expected: no lint errors, all pass (nothing changed in behaviour).

- [ ] **Step 2: Write the failing tests**

Append to `tests/test_viewer.py` (add the imports it does not have yet):

```python
import struct
import zlib

import numpy as np
from docgen import make_pdf

from tamra.viewer import (
    CROP_MARGIN,
    HIGHLIGHT_RGB,
    png_size,
    render_marked_page,
    render_pdf_bytes,
    render_pdf_page,
)


def _pixels(png: bytes) -> np.ndarray:
    """Decode the viewer's own PNGs (8-bit RGB, filter 0 on every row)."""
    width, height = png_size(png)
    data, pos = b"", 8
    while pos < len(png):
        (length,) = struct.unpack(">I", png[pos : pos + 4])
        if png[pos + 4 : pos + 8] == b"IDAT":
            data += png[pos + 8 : pos + 8 + length]
        pos += 12 + length
    rows = np.frombuffer(zlib.decompress(data), np.uint8).reshape(height, 1 + width * 3)
    return rows[:, 1:].reshape(height, width, 3)


def test_a_marked_page_is_tinted_inside_the_boxes_only(tmp_path):
    path = make_pdf(tmp_path / "a.pdf", [["Hello"]])
    plain = _pixels(render_pdf_page(path, 1, 1.0))
    marked = _pixels(render_marked_page(path, 1, 1.0, [(0.5, 0.5, 0.75, 0.75)]))
    height, width = plain.shape[:2]
    assert tuple(marked[int(0.6 * height), int(0.6 * width)]) == HIGHLIGHT_RGB  # white x tint
    assert (marked[: height // 4] == plain[: height // 4]).all()


def test_a_cropped_picture_holds_every_box_and_its_margin(tmp_path):
    path = make_pdf(tmp_path / "a.pdf", [["Hello"]])
    height, width = _pixels(render_pdf_page(path, 1, 1.0)).shape[:2]
    boxes = [(0.1, 0.1, 0.2, 0.15), (0.3, 0.4, 0.5, 0.45)]
    crop = _pixels(render_marked_page(path, 1, 1.0, boxes, crop=True))
    assert abs(crop.shape[1] - (0.4 + 2 * CROP_MARGIN) * width) <= 3
    assert abs(crop.shape[0] - (0.35 + 2 * CROP_MARGIN) * height) <= 3


def test_pdf_bytes_render_page_by_page_up_to_a_limit(tmp_path):
    path = make_pdf(tmp_path / "a.pdf", [["one"], ["two"], ["three"]])
    pages = render_pdf_bytes(path.read_bytes(), 1.0, limit=2)
    assert len(pages) == 2
    assert all(page.startswith(b"\x89PNG") for page in pages)
```

`tests/test_passage_page.py`:

```python
"""Core.passage_page: where an answer's PDF passage is in its file now (export pictures)."""

import pytest
from answers import Env, make_core, source
from docgen import make_pdf

from tamra.store import SourceRecord

WARRANTY = "The warranty lasts ten years from purchase."
PDF_LOCATION = {"kind": "pdf", "page_start": 2, "page_end": 2, "char_start": 0, "char_end": 41}


@pytest.fixture
def env(tmp_path):
    folder = tmp_path / "docs"
    folder.mkdir()
    core = make_core(tmp_path)
    yield Env(core, folder)
    core.shutdown()


def test_a_pdf_passage_has_its_page_and_boxes(env):
    make_pdf(env.folder / "w.pdf", [["Page one is about cats."], [WARRANTY, "A second line."]])
    file_id = env.add_file("w.pdf")
    path, page, rects = env.core.passage_page(source(1, file_id, "w.pdf", WARRANTY, PDF_LOCATION))
    assert (path.name, page) == ("w.pdf", 2)
    assert rects and all(0.0 <= v <= 1.0 for rect in rects for v in rect)


def test_a_passage_that_left_the_file_has_no_page(env):
    make_pdf(env.folder / "w.pdf", [["Nothing here."], ["Still nothing."]])
    file_id = env.add_file("w.pdf")
    assert env.core.passage_page(source(1, file_id, "w.pdf", WARRANTY, PDF_LOCATION)) is None


def test_text_sources_and_notes_have_no_page(env):
    notes = SourceRecord(1, None, None, "Your project notes", "x", {"kind": "notes"}, None)
    assert env.core.passage_page(notes) is None
    (env.folder / "a.txt").write_text(WARRANTY, encoding="utf-8")
    file_id = env.add_file("a.txt")
    text = {"kind": "text", "line_start": 1, "line_end": 1}
    assert env.core.passage_page(source(1, file_id, "a.txt", WARRANTY, text)) is None
```

- [ ] **Step 3: Run the tests to see them fail**

Run: `uv run pytest tests/test_viewer.py tests/test_passage_page.py -v`
Expected: FAIL with `ImportError: cannot import name 'CROP_MARGIN'` and
`AttributeError: 'Core' object has no attribute 'passage_page'`.

- [ ] **Step 4: Add the rendering to the viewer**

In `src/tamra/viewer.py`, after `MAX_PIXELS = 25_000_000`:

```python
HIGHLIGHT_RGB = (251, 231, 161)  # --highlight in ui/src/styles.css: the passage on screen
CROP_MARGIN = 0.03  # page share kept around the boxes when a picture is cropped to them
```

Replace `render_pdf_page` with these four functions (`_page_rgb` is the old body without the
PNG encoding):

```python
def render_pdf_page(path: Path, page: int, scale: float) -> bytes:
    """A PNG of the 1-based `page`, at `scale` x 72 dpi (clamped to 0.5..3.0, at most 25 MP)."""
    return _encode_png(_page_rgb(path, page, scale))  # compressing is slow: outside the lock


def render_marked_page(
    path: Path,
    page: int,
    scale: float,
    rects: list[tuple[float, float, float, float]],
    crop: bool = False,
) -> bytes:
    """A PNG of the page with each box (page fractions, as pdf_rects and ocr_rects give them)
    tinted like the UI's highlight; with crop, only the boxes and a margin around them."""
    rgb = _page_rgb(path, page, scale)
    height, width = rgb.shape[:2]
    boxes = [
        (int(x0 * width), int(y0 * height), math.ceil(x1 * width), math.ceil(y1 * height))
        for x0, y0, x1, y1 in rects
    ]
    tint = np.array(HIGHLIGHT_RGB, dtype=np.uint16)
    for left, top, right, bottom in boxes:
        area = rgb[top:bottom, left:right]
        area[...] = (area.astype(np.uint16) * tint // 255).astype(np.uint8)  # text stays dark
    if crop and boxes:
        pad_x, pad_y = round(CROP_MARGIN * width), round(CROP_MARGIN * height)
        left = max(min(b[0] for b in boxes) - pad_x, 0)
        top = max(min(b[1] for b in boxes) - pad_y, 0)
        right = min(max(b[2] for b in boxes) + pad_x, width)
        bottom = min(max(b[3] for b in boxes) + pad_y, height)
        rgb = np.ascontiguousarray(rgb[top:bottom, left:right])
    return _encode_png(rgb)


def render_pdf_bytes(data: bytes, scale: float, limit: int = 20) -> list[bytes]:
    """PNGs of the first `limit` pages of a PDF held in memory (the export preview)."""
    pixels = []
    with PDFIUM_LOCK:
        pdf = pdfium.PdfDocument(data)
        try:
            for index in range(min(len(pdf), limit)):
                pdf_page = pdf[index]
                try:
                    bitmap = pdf_page.render(scale=scale)
                    try:
                        pixels.append(_to_rgb(bitmap.to_numpy()))
                    finally:
                        bitmap.close()
                finally:
                    pdf_page.close()
        finally:
            pdf.close()
    return [_encode_png(rgb) for rgb in pixels]


def _page_rgb(path: Path, page: int, scale: float) -> np.ndarray:
    scale = min(max(scale, MIN_SCALE), MAX_SCALE) if math.isfinite(scale) else 1.0
    with PDFIUM_LOCK:
        pdf = _open_pdf(path)
        try:
            pdf_page = _get_page(pdf, page)
            try:
                width, height = pdf_page.get_size()
                if width * height * scale * scale > MAX_PIXELS:
                    scale = 0.999 * math.sqrt(MAX_PIXELS / (width * height))  # sizes round up
                bitmap = pdf_page.render(scale=scale)
                try:
                    return _to_rgb(bitmap.to_numpy())  # a copy: the bitmap is freed below
                finally:
                    bitmap.close()
            finally:
                pdf_page.close()
        finally:
            pdf.close()
```

After `_encode_png`:

```python
def png_size(png: bytes) -> tuple[int, int]:
    """(width, height) of a PNG, from its IHDR chunk."""
    width, height = struct.unpack(">II", png[16:24])
    return width, height
```

- [ ] **Step 5: Add `Core.passage_page`**

In `src/tamra/core.py`, extend the viewer import:

```python
from tamra.viewer import (
    FileMissing,
    Unreadable,
    ViewerError,
    locate,
    ocr_rects,
    pdf_rects,
    resolve_file,
)
```

After `source_changed`:

```python
    def passage_page(
        self, source: SourceRecord
    ) -> tuple[Path, int, list[tuple[float, float, float, float]]] | None:
        """Where a PDF source's passage is in its file now: the path, the 1-based page, and the
        passage's boxes (the stored OCR boxes on a scanned page). None for a source that is not
        a PDF passage, or whose passage is no longer found; ViewerError if the file cannot be
        read. Callers check source_changed first: a changed file is not the answer's evidence."""
        if source.file_id is None or source.location.get("kind") != "pdf":
            return None
        record, path, doc = self.document(source.file_id)
        found = locate(doc, source.text, source.location)
        if found is None or found.kind != "pdf" or found.page is None:
            return None
        scanned = self.store.ocr_page(record.id, found.page)
        if scanned is not None:
            rects = ocr_rects(scanned.text, scanned.boxes, found.start, found.end)
        else:
            rects = pdf_rects(path, found.page, found.start, found.end)
        return path, found.page, rects
```

- [ ] **Step 6: Run the tests to see them pass**

Run: `uv run pytest tests/test_viewer.py tests/test_passage_page.py tests/test_server_attribution.py -v`
Expected: all pass (the existing page-image tests still pass with the refactored
`render_pdf_page`).

- [ ] **Step 7: Commit**

```bash
uv run ruff check src tests && uv run ruff format src tests
git add src/tamra/viewer.py src/tamra/core.py tests/answers.py tests/test_server_attribution.py tests/test_viewer.py tests/test_passage_page.py
git commit -m "feat(export): highlighted and cropped page pictures, and where a passage is now"
```

---

### Task 5: The export document

**Files:**
- Create: `src/tamra/export/doc.py`
- Test: `tests/test_export_doc.py`

**Interfaces:**
- Consumes: `labels.text`, `labels.date_text`, `labels.location_text` (Task 2);
  `Store.question_for`, the `export_*` settings and `EXPORT_*` constants (Task 3);
  `Core.passage_page`, `render_marked_page` (Task 4); `tamra.answer.cited_numbers`, `is_notes`,
  `source_payloads`.
- Produces: pydantic models `Page`, `Header`, `TextBlock`, `Picture`, `EvidenceBlock`,
  `ExportDoc` (fields as in spec §2 plus `language: "en"|"th"`); constants `MAX_BLOCKS`,
  `MAX_BLOCK_CHARS`, `MAX_TOTAL_CHARS`, `PICTURE_SCALE = 2.0`; exceptions `MessageMissing`,
  `NotExportable`, `BadDoc`; `cited_sources(message) -> list[SourceRecord]`,
  `build(core, message_id) -> ExportDoc`,
  `pictures_for(core, message, doc) -> dict[int, bytes]` (PNG by block index; it replaces a block
  whose picture can no longer be rendered with one that has `picture=None, changed=True`).

- [ ] **Step 1: Write the failing tests**

`tests/test_export_doc.py`:

```python
"""The export document: what an answer becomes, and the checks on what the UI sends back."""

import pytest
from answers import Env, make_core, source
from docgen import make_pdf
from pydantic import ValidationError

from tamra.export import LOGO_FILE
from tamra.export.doc import (
    MAX_BLOCK_CHARS,
    MAX_BLOCKS,
    BadDoc,
    EvidenceBlock,
    ExportDoc,
    MessageMissing,
    NotExportable,
    build,
    pictures_for,
)
from tamra.store import SourceRecord

WARRANTY = "The warranty lasts ten years from purchase."
PDF_LOCATION = {"kind": "pdf", "page_start": 2, "page_end": 2, "char_start": 0, "char_end": 41}


@pytest.fixture
def env(tmp_path):
    folder = tmp_path / "docs"
    folder.mkdir()
    core = make_core(tmp_path)
    yield Env(core, folder)
    core.shutdown()


@pytest.fixture
def answer(env):
    """An answer citing source 1 (a PDF passage on page 2) but not source 2."""
    make_pdf(env.folder / "w.pdf", [["Page one is about cats."], [WARRANTY, "A second line."]])
    file_id = env.add_file("w.pdf")
    message_id = env.answer(
        "Ten years [1].",
        [
            source(1, file_id, "w.pdf", WARRANTY, PDF_LOCATION),
            source(2, file_id, "w.pdf", "Unused.", PDF_LOCATION),
        ],
    )
    return message_id, file_id


def test_an_answer_becomes_its_blocks_and_cited_sources(env, answer):
    doc = build(env.core, answer[0])
    assert [b.kind for b in doc.blocks] == ["title", "meta", "question", "answer", "evidence"]
    title, meta, question, text, evidence = doc.blocks
    assert title.text == "Answer from Tamra"
    assert meta.text.startswith("Docs · ") and meta.text.endswith(" · m")
    assert (question.text, text.text) == ("question", "Ten years [1].")
    assert (evidence.n, evidence.label, evidence.text) == (1, "w.pdf · p. 2", WARRANTY)
    assert evidence.picture is not None and evidence.picture.page == 2
    assert evidence.changed is False
    assert doc.language == "en"


def test_thai_settings_give_thai_labels_and_a_buddhist_era_date(env, answer):
    env.core.apply_settings({"language": "th"})
    doc = build(env.core, answer[0])
    assert doc.language == "th"
    assert doc.blocks[0].text == "คำตอบจาก Tamra"
    assert doc.blocks[4].label == "w.pdf · หน้า 2"
    assert int(doc.blocks[1].text.split(" · ")[1].split()[-1]) >= 2569


def test_the_page_and_header_come_from_the_settings(env, answer):
    env.core.apply_settings(
        {
            "export_paper": "letter",
            "export_orientation": "landscape",
            "export_margin_mm": 15,
            "export_font_pt": 12,
            "export_org": "ACME",
            "export_note": "Internal",
            "export_logo": True,
        }
    )
    doc = build(env.core, answer[0])
    assert doc.page.model_dump() == {
        "size": "letter",
        "orientation": "landscape",
        "margin_mm": 15,
        "font_pt": 12,
    }
    assert doc.header.model_dump() == {"org": "ACME", "note": "Internal", "logo": False}
    (env.core.data_dir / LOGO_FILE).write_bytes(b"\x89PNG\r\n\x1a\n")
    assert build(env.core, answer[0]).header.logo is True


def test_a_changed_file_has_no_picture(env, answer):
    message_id, file_id = answer
    env.set_hash(file_id, "h2")
    evidence = build(env.core, message_id).blocks[4]
    assert (evidence.picture, evidence.changed) == (None, True)


def test_project_notes_have_their_name_and_no_picture(env):
    notes = SourceRecord(1, None, None, "Your project notes", "Moved in 3 March.", {"kind": "notes"}, None)
    evidence = build(env.core, env.answer("On 3 March [1].", [notes])).blocks[4]
    assert (evidence.label, evidence.text) == ("Your project notes", "Moved in 3 March.")
    assert (evidence.picture, evidence.changed) == (None, False)


def test_only_an_answer_that_cites_a_source_can_be_exported(env, answer):
    with pytest.raises(MessageMissing):
        build(env.core, 999)
    chat = env.store.create_chat()
    with pytest.raises(NotExportable):
        build(env.core, env.store.add_user_message(chat.id, "hello"))
    uncited = env.answer("No markers.", [source(1, answer[1], "w.pdf", WARRANTY, PDF_LOCATION)])
    with pytest.raises(NotExportable):
        build(env.core, uncited)


def doc_with(*blocks: dict, **fields) -> dict:
    return {"blocks": list(blocks), **fields}


def test_unknown_fields_kinds_and_choices_are_refused():
    for bad in (
        doc_with({"kind": "text", "text": "a", "color": "red"}),
        doc_with({"kind": "script", "text": "a"}),
        doc_with(page={"size": "a3"}),
        doc_with(page={"margin_mm": 5}),
        doc_with({"kind": "evidence", "n": 1, "label": "", "text": "", "picture": {"page": 0}}),
    ):
        with pytest.raises(ValidationError):
            ExportDoc.model_validate(bad)


def test_sizes_are_limited():
    text = {"kind": "text", "text": "a"}
    with pytest.raises(ValidationError):
        ExportDoc.model_validate(doc_with(*[text] * (MAX_BLOCKS + 1)))
    with pytest.raises(ValidationError):
        ExportDoc.model_validate(doc_with({"kind": "text", "text": "a" * (MAX_BLOCK_CHARS + 1)}))
    full = {"kind": "text", "text": "a" * MAX_BLOCK_CHARS}
    with pytest.raises(ValidationError):
        ExportDoc.model_validate(doc_with(*[full] * 11))  # 220,000 characters in all


def test_pictures_are_rendered_for_the_blocks_that_ask(env, answer):
    message_id, _ = answer
    doc = build(env.core, message_id)
    pictures = pictures_for(env.core, env.store.get_message(message_id), doc)
    assert list(pictures) == [4]
    assert pictures[4].startswith(b"\x89PNG")


def test_another_answers_source_or_a_wrong_page_is_refused(env, answer):
    message_id, _ = answer
    message = env.store.get_message(message_id)
    doc = build(env.core, message_id)
    foreign = doc.model_copy(
        update={"blocks": [EvidenceBlock(kind="evidence", n=9, label="x", text="x")]}
    )
    with pytest.raises(BadDoc):
        pictures_for(env.core, message, foreign)
    wrong = doc.model_copy(deep=True)
    wrong.blocks[4].picture.page = 1
    with pytest.raises(BadDoc):
        pictures_for(env.core, message, wrong)


def test_a_file_that_changed_since_the_dialog_opened_loses_its_picture(env, answer):
    message_id, file_id = answer
    doc = build(env.core, message_id)
    env.set_hash(file_id, "h2")
    assert pictures_for(env.core, env.store.get_message(message_id), doc) == {}
    assert (doc.blocks[4].picture, doc.blocks[4].changed) == (None, True)
```

- [ ] **Step 2: Run the tests to see them fail**

Run: `uv run pytest tests/test_export_doc.py -v`
Expected: FAIL with `ModuleNotFoundError: No module named 'tamra.export.doc'`.

- [ ] **Step 3: Write the document module**

`src/tamra/export/doc.py`:

```python
"""The export document (export spec §2): built from an answer, edited in the UI, sent back.

The UI may change every text, so nothing here checks the text against the sources. What is
checked is what the core acts on: the sizes, and that each picture is of the answer's own source
on the page where its passage is now.
"""

from datetime import datetime
from typing import Annotated, Literal

from pydantic import BaseModel, ConfigDict, Field, model_validator

from tamra.answer import cited_numbers, is_notes, source_payloads
from tamra.core import Core
from tamra.export import LOGO_FILE, labels
from tamra.settings import EXPORT_FONT_PT, EXPORT_MARGIN_MM, EXPORT_NOTE_CHARS, EXPORT_ORG_CHARS
from tamra.store import MessageRecord, SourceRecord
from tamra.viewer import ViewerError, render_marked_page

MAX_BLOCKS = 200
MAX_BLOCK_CHARS = 20_000
MAX_TOTAL_CHARS = 200_000
PICTURE_SCALE = 2.0  # 144 dpi: sharp on paper

Text = Annotated[str, Field(max_length=MAX_BLOCK_CHARS)]


class _Strict(BaseModel):
    model_config = ConfigDict(extra="forbid")


class Page(_Strict):
    size: Literal["a4", "letter"] = "a4"
    orientation: Literal["portrait", "landscape"] = "portrait"
    margin_mm: int = Field(default=20, ge=EXPORT_MARGIN_MM[0], le=EXPORT_MARGIN_MM[1])
    font_pt: int = Field(default=11, ge=EXPORT_FONT_PT[0], le=EXPORT_FONT_PT[1])


class Header(_Strict):
    org: str = Field(default="", max_length=EXPORT_ORG_CHARS)
    note: str = Field(default="", max_length=EXPORT_NOTE_CHARS)
    logo: bool = False


class TextBlock(_Strict):
    kind: Literal["title", "meta", "question", "answer", "text"]
    text: Text


class Picture(_Strict):
    page: int = Field(ge=1)
    width_pct: int = Field(default=100, ge=30, le=100)
    crop: bool = False


class EvidenceBlock(_Strict):
    kind: Literal["evidence"]
    n: int = Field(ge=1)
    label: Text
    text: Text
    picture: Picture | None = None
    changed: bool = False


Block = Annotated[TextBlock | EvidenceBlock, Field(discriminator="kind")]


class ExportDoc(_Strict):
    language: Literal["en", "th"] = "en"
    page: Page = Field(default_factory=Page)
    header: Header = Field(default_factory=Header)
    blocks: list[Block] = Field(max_length=MAX_BLOCKS)

    @model_validator(mode="after")
    def _not_too_long(self) -> "ExportDoc":
        total = len(self.header.org) + len(self.header.note)
        for block in self.blocks:
            total += len(block.text) + len(getattr(block, "label", ""))
        if total > MAX_TOTAL_CHARS:
            raise ValueError(f"the document is longer than {MAX_TOTAL_CHARS} characters")
        return self


class MessageMissing(LookupError):
    """No such message."""


class NotExportable(ValueError):
    """The message is not an answer that cites a source; the message says which."""


class BadDoc(ValueError):
    """The doc names a source the answer does not have, or a page its passage is not on."""


def cited_sources(message: MessageRecord) -> list[SourceRecord]:
    """The sources the answer's text cites with [n] markers, in order of n."""
    cited = set(cited_numbers(message.content, len(message.sources)))
    return [s for s in message.sources if s.n in cited]


def build(core: Core, message_id: int) -> ExportDoc:
    """The first doc of an answer: title, details, question, answer, and each cited source."""
    message = core.store.get_message(message_id)
    if message is None:
        raise MessageMissing(message_id)
    if message.role != "assistant":
        raise NotExportable("Only an answer can be exported.")
    sources = cited_sources(message)
    if not sources:
        raise NotExportable("This answer cites no source, so there is nothing to export.")
    settings = core.settings
    language = settings.language
    projects = sorted({p["project"] for p in source_payloads(core.store, sources) if p["project"]})
    answered = datetime.fromisoformat(message.created_at).astimezone()
    model = [message.model] if message.model else []
    blocks: list[TextBlock | EvidenceBlock] = [
        TextBlock(kind="title", text=labels.text(language, "title")),
        TextBlock(kind="meta", text=" · ".join([*projects, labels.date_text(answered, language), *model])),
        TextBlock(kind="question", text=core.store.question_for(message_id) or ""),
        TextBlock(kind="answer", text=message.content),
    ]
    blocks += [_evidence(core, s, language) for s in sources]
    return ExportDoc(
        language=language,
        page=Page(
            size=settings.export_paper,
            orientation=settings.export_orientation,
            margin_mm=settings.export_margin_mm,
            font_pt=settings.export_font_pt,
        ),
        header=Header(
            org=settings.export_org,
            note=settings.export_note,
            logo=settings.export_logo and (core.data_dir / LOGO_FILE).is_file(),
        ),
        blocks=blocks,
    )


def pictures_for(core: Core, message: MessageRecord, doc: ExportDoc) -> dict[int, bytes]:
    """The page pictures the doc asks for, as PNGs by block index, rendered from the files now.

    Raises BadDoc for a source the answer does not have, or a page its passage is not on. A
    picture whose file changed or went away since the doc was built is dropped, and its block is
    marked changed (spec §4)."""
    sources = {s.n: s for s in message.sources}
    pictures: dict[int, bytes] = {}
    for index, block in enumerate(doc.blocks):
        if not isinstance(block, EvidenceBlock):
            continue
        source = sources.get(block.n)
        if source is None:
            raise BadDoc(f"This answer has no source {block.n}.")
        if block.picture is None:
            continue
        place = None if core.source_changed(source) else _place(core, source)
        if place is None:
            doc.blocks[index] = block.model_copy(update={"picture": None, "changed": True})
            continue
        path, page, rects = place
        if block.picture.page != page:
            raise BadDoc(f"Source {block.n} is on page {page}, not page {block.picture.page}.")
        pictures[index] = render_marked_page(
            path, page, PICTURE_SCALE, rects, crop=block.picture.crop
        )
    return pictures


def _evidence(core: Core, source: SourceRecord, language: str) -> EvidenceBlock:
    if is_notes(source):
        notes = labels.text(language, "notes")
        return EvidenceBlock(kind="evidence", n=source.n, label=notes, text=source.text)
    location = labels.location_text(source.location, language)
    label = " · ".join(part for part in (source.rel_path, location) if part)
    changed = core.source_changed(source)
    place = None if changed else _place(core, source)
    return EvidenceBlock(
        kind="evidence",
        n=source.n,
        label=label,
        text=source.text,
        picture=Picture(page=place[1]) if place else None,
        changed=changed,
    )


def _place(core: Core, source: SourceRecord):
    """Core.passage_page, with a file that cannot be read treated as having no page."""
    try:
        return core.passage_page(source)
    except ViewerError:
        return None
```

- [ ] **Step 4: Run the tests to see them pass**

Run: `uv run pytest tests/test_export_doc.py -v`
Expected: 11 passed.

- [ ] **Step 5: Commit**

```bash
uv run ruff check src tests && uv run ruff format src tests
git add src/tamra/export/doc.py tests/test_export_doc.py
git commit -m "feat(export): the export document, built from an answer and checked on return"
```

---

### Task 6: The PDF writer

**Files:**
- Modify: `pyproject.toml`, `uv.lock`
- Create: `src/tamra/export/fonts.py`
- Create: `src/tamra/export/pdf.py`
- Test: `tests/test_export_pdf.py`

**Interfaces:**
- Consumes: `with_breaks`, `ZWSP` (Task 1); `labels` (Task 2); `ExportDoc`, `TextBlock`,
  `EvidenceBlock` (Task 5); `png_size` (Task 4).
- Produces: `fonts.Fonts(regular: Path, bold: Path, cjk: Path)`, `fonts.system_fonts() -> Fonts`,
  `fonts.LATIN_THAI = "Leelawadee UI"`, `fonts.CJK = "Microsoft YaHei"`;
  `pdf.to_pdf(doc: ExportDoc, pictures: dict[int, bytes], logo: bytes | None) -> bytes`.

- [ ] **Step 1: Add the dependencies**

In `pyproject.toml` `dependencies`, after `"python-docx>=1.1",`:

```toml
  # LGPL-3.0, allowed for export only (CLAUDE.md). Pinned: export/pdf.py uses its private _out.
  "fpdf2==2.8.9",
  "uharfbuzz>=0.57",
```

Run: `uv sync`
Expected: installs fpdf2, uharfbuzz, fonttools, pillow and defusedxml.

- [ ] **Step 2: Write the failing tests**

`tests/test_export_pdf.py`:

```python
"""The PDF writer: Thai and Chinese drawn shaped, read back exactly (export spec §5)."""

import re
import sys
from datetime import datetime

import pypdfium2 as pdfium
import pypdfium2.raw as pdfium_c
import pytest
from docgen import make_pdf

import tamra
from tamra.export import labels
from tamra.export.breaks import breaks
from tamra.export.doc import EvidenceBlock, ExportDoc, Header, Page, Picture, TextBlock
from tamra.export.pdf import to_pdf
from tamra.ingest.parsers import thai_echoes
from tamra.viewer import render_pdf_page

pytestmark = pytest.mark.skipif(sys.platform != "win32", reason="Windows' ICU and fonts for now")

TH = "พนักงานใหม่มีสิทธิ์ลาพักร้อนได้ 6 วันต่อปี โดยเริ่มใช้สิทธิ์ได้หลังผ่านช่วงทดลองงาน 119 วัน [1]"
TH_LONG = (
    "การจัดทำเอกสารประกอบการพิจารณาของคณะกรรมการบริหารความเสี่ยงระดับองค์กรจำเป็นต้อง"
    "อ้างอิงข้อมูลจากรายงานประจำปีและประกาศของบริษัทที่เกี่ยวข้องทุกฉบับ"
)
TRICKY = "ผู้ใหญ่ น้ำ กำหนด ปฏิบัติ ญี่ปุ่น ฐูป ก๋วยเตี๋ยว ปั้นจั่น"
ZH = "新员工每年可享受六天带薪年假，试用期满一百一十九天后方可使用。"


def doc_of(*blocks, **fields) -> ExportDoc:
    return ExportDoc(blocks=list(blocks), **fields)


def pages_text(data: bytes) -> list[str]:
    pdf = pdfium.PdfDocument(data)
    try:
        return [page.get_textpage().get_text_range() for page in pdf]
    finally:
        pdf.close()


def body_text(data: bytes) -> str:
    """Every page's text without the footer each page carries."""
    footer = labels.text(
        "en",
        "made_with",
        version=tamra.__version__,
        date=labels.date_text(datetime.now().astimezone(), "en"),
    )
    return "".join(text.replace(footer, "") for text in pages_text(data))


def squash(text: str) -> str:
    return re.sub(r"\s+", "", text)


def images_on(data: bytes, index: int = 0) -> int:
    pdf = pdfium.PdfDocument(data)
    try:
        return sum(obj.type == pdfium_c.FPDF_PAGEOBJ_IMAGE for obj in pdf[index].get_objects())
    finally:
        pdf.close()


@pytest.fixture
def png(tmp_path) -> bytes:
    return render_pdf_page(make_pdf(tmp_path / "p.pdf", [["A page"]]), 1, 1.0)


def test_thai_and_chinese_read_back_exactly():
    data = to_pdf(doc_of(*(TextBlock(kind="text", text=t) for t in (TH, TRICKY, ZH))), {}, None)
    text = body_text(data)
    for expected in (TH, TRICKY, ZH):
        assert squash(expected) in squash(text)
    assert thai_echoes(text) == 0
    assert "\u200b" not in text


def test_a_paragraph_that_runs_onto_the_next_page_reads_back_exactly():
    long_text = " ".join([TH_LONG] * 40)
    data = to_pdf(doc_of(TextBlock(kind="text", text=long_text)), {}, None)
    assert len(pages_text(data)) >= 2
    assert squash(long_text) in squash(body_text(data))


def test_lines_break_between_thai_words():
    text = TH_LONG * 3  # one run with no space
    allowed = set(breaks(text))
    lines = [line for line in pages_text(to_pdf(doc_of(TextBlock(kind="text", text=text)), {}, None))[0].splitlines() if line and line in text]
    ends, at = [], 0
    for line in lines:
        at = text.index(line, at) + len(line)
        ends.append(at)
    assert len(ends) >= 2 and all(end in allowed for end in ends)


def test_the_chinese_font_is_embedded_only_when_needed():
    assert b"MicrosoftYaHei" in to_pdf(doc_of(TextBlock(kind="text", text=ZH)), {}, None)
    assert b"MicrosoftYaHei" not in to_pdf(doc_of(TextBlock(kind="text", text=TH)), {}, None)


def test_question_and_answer_have_their_labels_and_empty_blocks_are_skipped():
    data = to_pdf(
        doc_of(
            TextBlock(kind="question", text="How long?"),
            TextBlock(kind="answer", text="Three years [1]."),
            TextBlock(kind="meta", text=""),
        ),
        {},
        None,
    )
    lines = [line for line in body_text(data).splitlines() if line.strip()]
    assert lines == ["Question", "How long?", "Answer", "Three years [1]."]


def test_an_evidence_block_has_its_heading_text_and_picture(png):
    evidence = EvidenceBlock(kind="evidence", n=1, label="w.pdf · p. 2", text="Ten years.", picture=Picture(page=2, width_pct=50))
    data = to_pdf(doc_of(evidence), {0: png}, None)
    text = body_text(data)
    assert "Source 1 · w.pdf · p. 2" in text and "Ten years." in text
    assert images_on(data) == 1


def test_a_changed_source_says_so_and_has_no_picture():
    evidence = EvidenceBlock(kind="evidence", n=1, label="w.pdf", text="Ten years.", changed=True)
    data = to_pdf(doc_of(evidence), {}, None)
    assert labels.text("en", "changed") in body_text(data).replace("\r\n", " ").replace("\n", " ")
    assert images_on(data) == 0


def test_the_page_size_orientation_and_header(png):
    doc = doc_of(
        TextBlock(kind="text", text="Body"),
        page=Page(size="letter", orientation="landscape", margin_mm=15, font_pt=12),
        header=Header(org="ACME ตำรา", note="Internal", logo=True),
    )
    data = to_pdf(doc, {}, png)
    pdf = pdfium.PdfDocument(data)
    try:
        assert tuple(round(v) for v in pdf[0].get_size()) == (792, 612)
    finally:
        pdf.close()
    text = body_text(data)
    assert "ACME ตำรา" in text and "Internal" in text
    assert images_on(data) == 1  # the logo


def test_the_footer_says_made_with_tamra():
    data = to_pdf(doc_of(TextBlock(kind="text", text="x"), language="th"), {}, None)
    assert f"สร้างด้วย Tamra {tamra.__version__}" in pages_text(data)[0]
```

- [ ] **Step 3: Run the tests to see them fail**

Run: `uv run pytest tests/test_export_pdf.py -v`
Expected: FAIL with `ModuleNotFoundError: No module named 'tamra.export.pdf'`.

- [ ] **Step 4: Write the fonts module**

`src/tamra/export/fonts.py`:

```python
"""The system fonts the export draws with (export spec §3). Windows only for now."""

import os
import sys
from dataclasses import dataclass
from pathlib import Path

from tamra.export import ExportUnavailable

LATIN_THAI = "Leelawadee UI"  # the names Word looks the fonts up by
CJK = "Microsoft YaHei"


@dataclass(frozen=True)
class Fonts:
    regular: Path
    bold: Path
    cjk: Path  # a TrueType collection: its first face is the regular one


def system_fonts() -> Fonts:
    """Leelawadee UI (Thai and Latin) and Microsoft YaHei (Chinese) from Windows' font folder."""
    if sys.platform != "win32":
        raise ExportUnavailable("fonts (export needs Windows for now)")
    folder = Path(os.environ.get("WINDIR", r"C:\Windows")) / "Fonts"
    fonts = Fonts(folder / "LeelawUI.ttf", folder / "LeelaUIb.ttf", folder / "msyh.ttc")
    missing = [p.name for p in (fonts.regular, fonts.bold, fonts.cjk) if not p.is_file()]
    if missing:
        raise ExportUnavailable("fonts " + ", ".join(missing))
    return fonts
```

- [ ] **Step 5: Write the PDF writer**

`src/tamra/export/pdf.py`:

```python
"""The exported answer as a PDF (export spec §2-§3), written with fpdf2.

HarfBuzz shapes the Thai, and ICU's break opportunities (breaks.py) let lines break between
words. Shaped Thai glyphs read back in the wrong order, so each drawn line is a marked-content
span whose /ActualText is its text: PDFium, and so copying and Tamra's own indexing, read that
instead (docs/spikes/2026-10-export-pdf-spike.md). One span per line keeps each span on one page.
"""

import io
import logging
import re
from datetime import datetime

from fpdf import FPDF
from fpdf.enums import MethodReturnValue, XPos, YPos

import tamra
from tamra.export import labels
from tamra.export.breaks import ZWSP, with_breaks
from tamra.export.doc import EvidenceBlock, ExportDoc, TextBlock
from tamra.export.fonts import system_fonts
from tamra.viewer import png_size

# fontTools warns for every font table it cannot subset (YaHei's MERG): noise, not a problem.
logging.getLogger("fontTools.subset").setLevel(logging.ERROR)

MM_PER_PT = 25.4 / 72
LEADING = 1.45  # line height as a multiple of the font size
FOOTER_MM = 12  # the footer's distance from the bottom edge
LOGO_MM = 14
BLACK = (0, 0, 0)
GRAY = (110, 110, 110)
_FORMATS = {"a4": "A4", "letter": "Letter"}
_CJK = re.compile(r"[\u3000-\u303f\u3400-\u4dbf\u4e00-\u9fff\uff00-\uffef]")


def to_pdf(doc: ExportDoc, pictures: dict[int, bytes], logo: bytes | None) -> bytes:
    """The doc as PDF bytes. pictures: PNGs by block index (doc.pictures_for); logo: the
    header's image (PNG or JPEG), drawn when doc.header.logo is set."""
    fonts = system_fonts()
    page = doc.page
    pdf = _Pdf(orientation=page.orientation, format=_FORMATS[page.size])
    exported = labels.date_text(datetime.now().astimezone(), doc.language)
    pdf.footer_text = labels.text(
        doc.language, "made_with", version=tamra.__version__, date=exported
    )
    pdf.set_margins(page.margin_mm, page.margin_mm, page.margin_mm)
    pdf.set_auto_page_break(True, margin=max(page.margin_mm, FOOTER_MM + 4))  # room for the footer
    pdf.add_font("body", fname=fonts.regular)
    pdf.add_font("body", style="B", fname=fonts.bold)
    if _has_cjk(doc):  # YaHei takes a third of a second to load (spike), so only when needed
        pdf.add_font("cjk", fname=fonts.cjk, collection_font_number=0)
        pdf.set_fallback_fonts(["cjk"], exact_match=False)  # bold Chinese uses the regular face
    pdf.set_text_shaping(True)
    pdf.add_page()
    size = page.font_pt
    _header(pdf, doc, logo, size)
    for index, block in enumerate(doc.blocks):
        if isinstance(block, EvidenceBlock):
            _evidence(pdf, doc, block, pictures.get(index), size)
        else:
            _text(pdf, doc, block, size)
    return bytes(pdf.output())


class _Pdf(FPDF):
    footer_text = ""

    def footer(self) -> None:
        self.set_y(-FOOTER_MM)
        self.set_font("body", "", 8)
        self.set_text_color(*GRAY)
        self.line_of_text(self.footer_text, 5, align="C")

    def line_of_text(self, line: str, height: float, align: str = "L") -> None:
        """One line, drawn shaped and read back as its own text (without the U+200Bs)."""
        actual = line.replace(ZWSP, "").encode("utf-16-be").hex().upper()
        self._out(f"/Span <</ActualText <FEFF{actual}>>> BDC")  # no public marked-content API
        self.cell(0, height, line, align=align, new_x=XPos.LMARGIN, new_y=YPos.NEXT)
        self._out("EMC")

    def paragraph(
        self, text: str, size: float, bold: bool = False, color: tuple = BLACK
    ) -> None:
        """Text in lines that break between words; a line that does not fit starts a new page."""
        self.set_font("body", "B" if bold else "", size)
        self.set_text_color(*color)
        height = size * MM_PER_PT * LEADING
        for part in text.split("\n"):
            shown = with_breaks(part) or " "  # an empty line keeps its height
            lines = self.multi_cell(
                0, height, shown, dry_run=True, output=MethodReturnValue.LINES
            )
            for line in lines:
                if self.will_page_break(height):
                    self.add_page()
                self.line_of_text(line, height)

    def picture(self, png: bytes, width_pct: int) -> None:
        """A PNG at a share of the text width, made smaller if it is taller than a page."""
        pixels_w, pixels_h = png_size(png)
        width = self.epw * width_pct / 100
        height = width * pixels_h / pixels_w
        if height > self.eph:
            width, height = width * self.eph / height, self.eph
        if self.will_page_break(height):
            self.add_page()
        self.image(io.BytesIO(png), w=width, h=height)
        self.ln(2)


def _has_cjk(doc: ExportDoc) -> bool:
    texts = [doc.header.org, doc.header.note]
    for block in doc.blocks:
        texts.append(block.text)
        if isinstance(block, EvidenceBlock):
            texts.append(block.label)
    return any(_CJK.search(text) for text in texts)


def _header(pdf: _Pdf, doc: ExportDoc, logo: bytes | None, size: int) -> None:
    header = doc.header
    shown = False
    if header.logo and logo:
        pdf.image(io.BytesIO(logo), h=LOGO_MM)
        pdf.ln(2)
        shown = True
    if header.org:
        pdf.paragraph(header.org, size + 2, bold=True)
        shown = True
    if header.note:
        pdf.paragraph(header.note, size - 1, color=GRAY)
        shown = True
    if shown:
        pdf.ln(size * MM_PER_PT)


def _text(pdf: _Pdf, doc: ExportDoc, block: TextBlock, size: int) -> None:
    if not block.text.strip():
        return
    if block.kind == "title":
        pdf.paragraph(block.text, size + 5, bold=True)
    elif block.kind == "meta":
        pdf.paragraph(block.text, size - 2, color=GRAY)
    else:
        if block.kind in ("question", "answer"):
            pdf.paragraph(labels.text(doc.language, block.kind), size - 2, bold=True, color=GRAY)
        pdf.paragraph(block.text, size)
    pdf.ln(size * MM_PER_PT * 0.6)


def _evidence(pdf: _Pdf, doc: ExportDoc, block: EvidenceBlock, png: bytes | None, size: int) -> None:
    heading = labels.text(doc.language, "source", n=block.n)
    pdf.paragraph(f"{heading} · {block.label}" if block.label else heading, size - 1, bold=True)
    if block.text.strip():
        pdf.paragraph(block.text, size - 1)
    if png is not None and block.picture is not None:
        pdf.picture(png, block.picture.width_pct)
    elif block.changed:
        pdf.paragraph(labels.text(doc.language, "changed"), size - 2, color=GRAY)
    pdf.ln(size * MM_PER_PT * 0.6)
```

- [ ] **Step 6: Run the tests to see them pass**

Run: `uv run pytest tests/test_export_pdf.py -v`
Expected: 9 passed. If `test_question_and_answer_have_their_labels_and_empty_blocks_are_skipped`
fails only because PDFium joins two lines, print `body_text(data)` and compare: the four lines
must be there, each once.

- [ ] **Step 7: Look at one page**

Run:

```bash
uv run python -c "from tamra.export.doc import ExportDoc, TextBlock; from tamra.export.pdf import to_pdf; import pypdfium2 as p; d=p.PdfDocument(to_pdf(ExportDoc(blocks=[TextBlock(kind='title', text='คำตอบจาก Tamra'), TextBlock(kind='answer', text='ผู้ใหญ่ น้ำ ก๋วยเตี๋ยว ปั้นจั่น 教材 [1]')]), {}, None)); d[0].render(scale=2).to_pil().save('export-check.png')"
```

Open `export-check.png`: the Thai marks sit on their letters and the Chinese is drawn. Delete the
file afterwards (do not commit it).

- [ ] **Step 8: Commit**

```bash
uv run ruff check src tests && uv run ruff format src tests
git add pyproject.toml uv.lock src/tamra/export/fonts.py src/tamra/export/pdf.py tests/test_export_pdf.py
git commit -m "feat(export): the PDF writer with shaped Thai, ICU breaks and an exact text layer"
```

---

### Task 7: The Word writer

**Files:**
- Create: `src/tamra/export/docx.py`
- Test: `tests/test_export_docx.py`

**Interfaces:**
- Consumes: `labels` (Task 2); `ExportDoc`, `TextBlock`, `EvidenceBlock` (Task 5); `png_size`
  (Task 4); `fonts.LATIN_THAI`, `fonts.CJK` (Task 6).
- Produces: `to_docx(doc: ExportDoc, pictures: dict[int, bytes], logo: bytes | None) -> bytes`.

- [ ] **Step 1: Write the failing tests**

`tests/test_export_docx.py`:

```python
"""The Word writer: the text, the pictures, and the fonts Word needs for Thai (spike, Word)."""

import io

import docx
import pytest
from docgen import make_pdf
from docx.oxml.ns import qn
from docx.shared import Mm

import tamra
from tamra.export.doc import EvidenceBlock, ExportDoc, Page, Picture, TextBlock
from tamra.export.docx import to_docx
from tamra.viewer import render_pdf_page


def doc_of(*blocks, **fields) -> ExportDoc:
    return ExportDoc(blocks=list(blocks), **fields)


def read(data: bytes) -> docx.document.Document:
    return docx.Document(io.BytesIO(data))


@pytest.fixture
def png(tmp_path) -> bytes:
    return render_pdf_page(make_pdf(tmp_path / "p.pdf", [["A page"]]), 1, 1.0)


def test_the_text_and_the_picture_are_in_the_file(png):
    data = to_docx(
        doc_of(
            TextBlock(kind="question", text="นานแค่ไหน?"),
            TextBlock(kind="answer", text="สามปี [1]\nต่อได้"),
            EvidenceBlock(kind="evidence", n=1, label="w.pdf · p. 2", text="ten years", picture=Picture(page=2)),
        ),
        {2: png},
        None,
    )
    document = read(data)
    paragraphs = [p.text for p in document.paragraphs]
    for expected in ("Question", "นานแค่ไหน?", "Answer", "สามปี [1]", "ต่อได้", "Source 1 · w.pdf · p. 2", "ten years"):
        assert expected in paragraphs
    assert len(document.inline_shapes) == 1


def test_the_normal_style_names_the_fonts_and_thai():
    rpr = read(to_docx(doc_of(TextBlock(kind="text", text="ก")), {}, None)).styles["Normal"].element.rPr
    fonts = rpr.rFonts
    assert fonts.get(qn("w:cs")) == "Leelawadee UI"
    assert fonts.get(qn("w:ascii")) == "Leelawadee UI"
    assert fonts.get(qn("w:eastAsia")) == "Microsoft YaHei"
    assert fonts.get(qn("w:cstheme")) is None and fonts.get(qn("w:asciiTheme")) is None
    assert rpr.find(qn("w:lang")).get(qn("w:bidi")) == "th-TH"


def test_bold_and_size_reach_thai_text():
    document = read(to_docx(doc_of(TextBlock(kind="title", text="คำตอบ")), {}, None))
    run = next(r for p in document.paragraphs for r in p.runs if r.text == "คำตอบ")
    rpr = run._element.rPr
    assert rpr.find(qn("w:bCs")) is not None
    assert rpr.find(qn("w:szCs")).get(qn("w:val")) == str((11 + 5) * 2)


def test_the_page_setup():
    section = read(to_docx(doc_of(TextBlock(kind="text", text="x"), page=Page(size="letter", orientation="landscape", margin_mm=15)), {}, None)).sections[0]
    assert section.page_width > section.page_height
    assert abs(section.page_width - Mm(279.4)) < Mm(1)
    assert abs(section.left_margin - Mm(15)) < Mm(0.1)


def test_the_footer_says_made_with_tamra():
    section = read(to_docx(doc_of(TextBlock(kind="text", text="x")), {}, None)).sections[0]
    assert section.footer.paragraphs[0].text.startswith(f"Made with Tamra {tamra.__version__}")


def test_a_changed_source_says_so():
    data = to_docx(doc_of(EvidenceBlock(kind="evidence", n=1, label="w.pdf", text="x", changed=True)), {}, None)
    assert any(p.text.startswith("The document changed") for p in read(data).paragraphs)
```

- [ ] **Step 2: Run the tests to see them fail**

Run: `uv run pytest tests/test_export_docx.py -v`
Expected: FAIL with `ModuleNotFoundError: No module named 'tamra.export.docx'`.

- [ ] **Step 3: Write the Word writer**

`src/tamra/export/docx.py`:

```python
"""The exported answer as a Word file (export spec §2-§3), written with python-docx.

Word shapes and breaks Thai itself, but it draws Thai in the font named here only when the
Normal style has explicit fonts, none of the template's theme fonts, and a Thai complex-script
language; otherwise it uses Angsana New (docs/spikes/2026-10-export-pdf-spike.md, Word). So only
Normal is used, with bold and size on the runs, set for complex script too (w:bCs, w:szCs).
"""

import io
from datetime import datetime

from docx import Document
from docx.enum.section import WD_ORIENT
from docx.enum.text import WD_ALIGN_PARAGRAPH
from docx.oxml import OxmlElement
from docx.oxml.ns import qn
from docx.shared import Mm, Pt, RGBColor

import tamra
from tamra.export import labels
from tamra.export.doc import EvidenceBlock, ExportDoc, TextBlock
from tamra.export.fonts import CJK, LATIN_THAI
from tamra.viewer import png_size

_PAGES_MM = {"a4": (210.0, 297.0), "letter": (215.9, 279.4)}
GRAY = RGBColor(110, 110, 110)
LOGO_MM = 14


def to_docx(doc: ExportDoc, pictures: dict[int, bytes], logo: bytes | None) -> bytes:
    """The doc as .docx bytes; pictures and logo as for pdf.to_pdf."""
    document = Document()
    page = doc.page
    width, height = _PAGES_MM[page.size]
    section = document.sections[0]
    if page.orientation == "landscape":
        section.orientation = WD_ORIENT.LANDSCAPE
        width, height = height, width
    section.page_width, section.page_height = Mm(width), Mm(height)
    for side in ("left_margin", "right_margin", "top_margin", "bottom_margin"):
        setattr(section, side, Mm(page.margin_mm))
    text_mm = (width - 2 * page.margin_mm, height - 2 * page.margin_mm)
    size = page.font_pt
    _normal_style(document, size)
    _header(document, doc, logo, size)
    for index, block in enumerate(doc.blocks):
        if isinstance(block, EvidenceBlock):
            _evidence(document, doc, block, pictures.get(index), size, text_mm)
        else:
            _text(document, doc, block, size)
    exported = labels.date_text(datetime.now().astimezone(), doc.language)
    footer = section.footer.paragraphs[0]
    footer.alignment = WD_ALIGN_PARAGRAPH.CENTER
    made_with = labels.text(doc.language, "made_with", version=tamra.__version__, date=exported)
    _run(footer, made_with, 8, color=GRAY)
    out = io.BytesIO()
    document.save(out)
    return out.getvalue()


def _normal_style(document, size: int) -> None:
    style = document.styles["Normal"]
    style.font.size = Pt(size)
    rpr = style.element.get_or_add_rPr()
    fonts = rpr.get_or_add_rFonts()
    for theme in ("asciiTheme", "hAnsiTheme", "eastAsiaTheme", "cstheme"):
        fonts.attrib.pop(qn(f"w:{theme}"), None)
    for slot, name in (("ascii", LATIN_THAI), ("hAnsi", LATIN_THAI), ("eastAsia", CJK), ("cs", LATIN_THAI)):
        fonts.set(qn(f"w:{slot}"), name)
    _after(rpr.sz, "w:szCs", str(size * 2))  # half-points
    lang = OxmlElement("w:lang")
    lang.set(qn("w:val"), "en-US")
    lang.set(qn("w:eastAsia"), "zh-CN")
    lang.set(qn("w:bidi"), "th-TH")  # Thai is complex script: Word then uses the cs font
    rpr.append(lang)  # after sz and szCs, where the schema puts it


def _after(anchor, tag: str, val: str | None = None) -> None:
    """A new rPr child right after anchor, which is where the schema's order puts it."""
    element = OxmlElement(tag)
    if val is not None:
        element.set(qn("w:val"), val)
    anchor.addnext(element)


def _run(paragraph, text: str, size: float, bold: bool = False, color: RGBColor | None = None):
    run = paragraph.add_run(text)
    run.font.size = Pt(size)
    rpr = run._element.get_or_add_rPr()
    _after(rpr.sz, "w:szCs", str(round(size * 2)))
    if bold:
        run.bold = True
        _after(rpr.b, "w:bCs")
    if color is not None:
        run.font.color.rgb = color
    return run


def _paragraphs(
    document, text: str, size: float, bold: bool = False, color: RGBColor | None = None
) -> None:
    for part in text.split("\n"):
        paragraph = document.add_paragraph()
        if part:
            _run(paragraph, part, size, bold, color)


def _header(document, doc: ExportDoc, logo: bytes | None, size: int) -> None:
    if doc.header.logo and logo:
        document.add_picture(io.BytesIO(logo), height=Mm(LOGO_MM))
    if doc.header.org:
        _paragraphs(document, doc.header.org, size + 2, bold=True)
    if doc.header.note:
        _paragraphs(document, doc.header.note, size - 1, color=GRAY)


def _text(document, doc: ExportDoc, block: TextBlock, size: int) -> None:
    if not block.text.strip():
        return
    if block.kind == "title":
        _paragraphs(document, block.text, size + 5, bold=True)
    elif block.kind == "meta":
        _paragraphs(document, block.text, size - 2, color=GRAY)
    else:
        if block.kind in ("question", "answer"):
            _paragraphs(document, labels.text(doc.language, block.kind), size - 2, bold=True, color=GRAY)
        _paragraphs(document, block.text, size)


def _evidence(
    document,
    doc: ExportDoc,
    block: EvidenceBlock,
    png: bytes | None,
    size: int,
    text_mm: tuple[float, float],
) -> None:
    heading = labels.text(doc.language, "source", n=block.n)
    _paragraphs(document, f"{heading} · {block.label}" if block.label else heading, size - 1, bold=True)
    if block.text.strip():
        _paragraphs(document, block.text, size - 1)
    if png is not None and block.picture is not None:
        pixels_w, pixels_h = png_size(png)
        width = text_mm[0] * block.picture.width_pct / 100
        if width * pixels_h / pixels_w > text_mm[1]:  # taller than a page: fit the height
            document.add_picture(io.BytesIO(png), height=Mm(text_mm[1]))
        else:
            document.add_picture(io.BytesIO(png), width=Mm(width))
    elif block.changed:
        _paragraphs(document, labels.text(doc.language, "changed"), size - 2, color=GRAY)
```

- [ ] **Step 4: Run the tests to see them pass**

Run: `uv run pytest tests/test_export_docx.py -v`
Expected: 6 passed.

- [ ] **Step 5: Open one file in Word**

Run:

```bash
uv run python -c "from pathlib import Path; from tamra.export.doc import ExportDoc, TextBlock; from tamra.export.docx import to_docx; Path('export-check.docx').write_bytes(to_docx(ExportDoc(blocks=[TextBlock(kind='title', text='คำตอบจาก Tamra'), TextBlock(kind='answer', text='ผู้ใหญ่ น้ำ ก๋วยเตี๋ยว 教材 [1]')]), {}, None))"
```

Open `export-check.docx` in Word: the title is bold, and Thai is in Leelawadee UI (select it:
the font box says Leelawadee UI), not Angsana New. Delete the file afterwards.

- [ ] **Step 6: Commit**

```bash
uv run ruff check src tests && uv run ruff format src tests
git add src/tamra/export/docx.py tests/test_export_docx.py
git commit -m "feat(export): the Word writer, with the fonts Word needs for Thai"
```

---

### Task 8: The export routes and the dialogs they open

**Files:**
- Create: `src/tamra/export/api.py`
- Modify: `src/tamra/server.py` (`create_app` signature, around line 213; the route set-up at
  line 261)
- Modify: `src/tamra/app.py` (`FilePicker`, a new `SavePicker`, `_serve`, `_show_window`)
- Test: `tests/test_server_export.py`, `tests/test_app.py`

**Interfaces:**
- Consumes: `build`, `pictures_for`, `ExportDoc`, `MessageMissing`, `NotExportable`, `BadDoc`
  (Task 5); `to_pdf` (Task 6); `to_docx` (Task 7); `render_pdf_bytes` (Task 4);
  `ExportUnavailable`, `LOGO_FILE` (Task 1).
- Produces: `add_export_routes(app, core, save_file, pick_image)`; routes
  `GET /api/messages/{id}/export` → ExportDoc JSON;
  `POST /api/messages/{id}/export/preview` `{doc}` → `{"pages": [base64 PNG]}`;
  `POST /api/messages/{id}/export` `{doc, format: "pdf"|"docx"}` → `{"path": str | null}`;
  `POST /api/export/logo` → `{"chosen": bool}`. `create_app(..., save_file=None,
  pick_image=None)`; `app.SavePicker` (`__call__(name: str, format: str) -> str | None`);
  `app.FilePicker(file_types=...)`; `app.IMAGE_TYPES`.

- [ ] **Step 1: Write the failing route tests**

`tests/test_server_export.py`:

```python
"""The export routes (export spec §3)."""

import base64
import sys

import pytest
from answers import AUTH, Env, client_for, make_core, source
from docgen import make_pdf

from tamra.export import LOGO_FILE, ExportUnavailable

pytestmark = pytest.mark.skipif(sys.platform != "win32", reason="Windows' ICU and fonts for now")

WARRANTY = "The warranty lasts ten years from purchase."
PDF_LOCATION = {"kind": "pdf", "page_start": 2, "page_end": 2, "char_start": 0, "char_end": 41}
PNG = b"\x89PNG\r\n\x1a\n" + b"\x00" * 32


class Picker:
    """Stands in for an OS dialog: records each call and returns a fixed answer."""

    def __init__(self, answer):
        self.answer = answer
        self.calls = []

    def __call__(self, *args):
        self.calls.append(args)
        return None if self.answer is None else str(self.answer)


@pytest.fixture
def env(tmp_path):
    folder = tmp_path / "docs"
    folder.mkdir()
    core = make_core(tmp_path)
    yield Env(core, folder)
    core.shutdown()


@pytest.fixture
def answer(env):
    make_pdf(env.folder / "w.pdf", [["Page one is about cats."], [WARRANTY, "A second line."]])
    file_id = env.add_file("w.pdf")
    return env.answer("Ten years [1].", [source(1, file_id, "w.pdf", WARRANTY, PDF_LOCATION)])


def first_doc(client, message_id) -> dict:
    response = client.get(f"/api/messages/{message_id}/export", headers=AUTH)
    assert response.status_code == 200
    return response.json()


def test_every_export_route_needs_the_token(env, answer):
    client = client_for(env)
    assert client.get(f"/api/messages/{answer}/export").status_code == 401
    assert client.post(f"/api/messages/{answer}/export/preview", json={}).status_code == 401
    assert client.post(f"/api/messages/{answer}/export", json={}).status_code == 401
    assert client.post("/api/export/logo").status_code == 401


def test_the_first_doc_and_what_cannot_be_exported(env, answer):
    client = client_for(env)
    doc = first_doc(client, answer)
    assert [b["kind"] for b in doc["blocks"]] == ["title", "meta", "question", "answer", "evidence"]
    assert client.get("/api/messages/999/export", headers=AUTH).status_code == 404
    chat = env.store.create_chat()
    question = env.store.add_user_message(chat.id, "hi")
    response = client.get(f"/api/messages/{question}/export", headers=AUTH)
    assert (response.status_code, response.json()["detail"]) == (400, "Only an answer can be exported.")


def test_the_preview_is_png_pages(env, answer):
    client = client_for(env)
    response = client.post(
        f"/api/messages/{answer}/export/preview", headers=AUTH, json={"doc": first_doc(client, answer)}
    )
    assert response.status_code == 200
    pages = response.json()["pages"]
    assert pages and base64.b64decode(pages[0]).startswith(b"\x89PNG")


def test_a_bad_doc_is_refused(env, answer):
    client = client_for(env)
    doc = first_doc(client, answer)
    unknown = {**doc, "colour": "red"}
    assert client.post(f"/api/messages/{answer}/export/preview", headers=AUTH, json={"doc": unknown}).status_code == 422
    doc["blocks"][4]["n"] = 9
    response = client.post(f"/api/messages/{answer}/export/preview", headers=AUTH, json={"doc": doc})
    assert (response.status_code, response.json()["detail"]) == (400, "This answer has no source 9.")


def test_save_writes_the_file_the_user_chose(env, answer, tmp_path):
    target = tmp_path / "out" / "answer.pdf"
    target.parent.mkdir()
    picker = Picker(target)
    client = client_for(env, save_file=picker)
    body = {"doc": first_doc(client, answer), "format": "pdf"}
    response = client.post(f"/api/messages/{answer}/export", headers=AUTH, json=body)
    assert response.json() == {"path": str(target)}
    assert target.read_bytes().startswith(b"%PDF")
    name, fmt = picker.calls[0]
    assert fmt == "pdf" and name.startswith("question ")
    assert list(target.parent.iterdir()) == [target]  # no temporary file left


def test_save_adds_the_extension_the_format_needs(env, answer, tmp_path):
    client = client_for(env, save_file=Picker(tmp_path / "answer"))
    body = {"doc": first_doc(client, answer), "format": "docx"}
    response = client.post(f"/api/messages/{answer}/export", headers=AUTH, json=body)
    assert response.json() == {"path": str(tmp_path / "answer.docx")}
    assert (tmp_path / "answer.docx").read_bytes().startswith(b"PK")


def test_a_cancelled_save_writes_nothing(env, answer, tmp_path):
    client = client_for(env, save_file=Picker(None))
    body = {"doc": first_doc(client, answer), "format": "pdf"}
    assert client.post(f"/api/messages/{answer}/export", headers=AUTH, json=body).json() == {"path": None}


def test_a_failed_write_says_why_and_leaves_no_file(env, answer, tmp_path, monkeypatch):
    import tamra.export.api as export_api

    def full(*_):
        raise OSError(28, "No space left on device")

    monkeypatch.setattr(export_api.os, "replace", full)
    client = client_for(env, save_file=Picker(tmp_path / "answer.pdf"))
    body = {"doc": first_doc(client, answer), "format": "pdf"}
    response = client.post(f"/api/messages/{answer}/export", headers=AUTH, json=body)
    assert response.status_code == 500
    assert response.json()["detail"] == "Could not save the file: No space left on device."
    assert [p.name for p in tmp_path.iterdir() if p.is_file()] == []


def test_without_a_window_saving_and_the_logo_are_501(env, answer):
    client = client_for(env)
    body = {"doc": first_doc(client, answer), "format": "pdf"}
    assert client.post(f"/api/messages/{answer}/export", headers=AUTH, json=body).status_code == 501
    assert client.post("/api/export/logo", headers=AUTH).status_code == 501


def test_the_logo_is_copied_into_the_data_folder(env, tmp_path):
    picture = tmp_path / "logo.png"
    picture.write_bytes(PNG)
    client = client_for(env, pick_image=Picker(picture))
    assert client.post("/api/export/logo", headers=AUTH).json() == {"chosen": True}
    assert (env.core.data_dir / LOGO_FILE).read_bytes() == PNG
    assert client_for(env, pick_image=Picker(None)).post("/api/export/logo", headers=AUTH).json() == {"chosen": False}


@pytest.mark.parametrize(
    ("content", "detail"),
    [
        (b"not a picture", "The logo must be a PNG or JPEG file."),
        (b"\x89PNG\r\n\x1a\n" + b"\x00" * 2_000_001, "The logo is larger than 2 MB."),
    ],
)
def test_a_logo_that_is_not_a_small_picture_is_refused(env, tmp_path, content, detail):
    picture = tmp_path / "logo.png"
    picture.write_bytes(content)
    response = client_for(env, pick_image=Picker(picture)).post("/api/export/logo", headers=AUTH)
    assert (response.status_code, response.json()["detail"]) == (400, detail)
    assert not (env.core.data_dir / LOGO_FILE).exists()


def test_missing_fonts_make_export_unavailable(env, answer, monkeypatch):
    import tamra.export.pdf as pdf

    def missing():
        raise ExportUnavailable("fonts LeelawUI.ttf")

    monkeypatch.setattr(pdf, "system_fonts", missing)
    client = client_for(env)
    response = client.post(
        f"/api/messages/{answer}/export/preview", headers=AUTH, json={"doc": first_doc(client, answer)}
    )
    assert response.status_code == 503
    assert response.json()["detail"] == "Export is not available on this computer: fonts LeelawUI.ttf."
```

- [ ] **Step 2: Write the failing picker tests**

Append to `tests/test_app.py`:

```python
def test_the_save_picker_starts_in_documents_with_a_name():
    picker = app.SavePicker()
    assert picker("answer", "pdf") is None  # no window yet
    picker.window = RecordingWindow(("C:/Users/me/Documents/answer.pdf",))
    assert picker("answer", "pdf") == "C:/Users/me/Documents/answer.pdf"
    assert picker.window.kinds == [
        (
            webview.FileDialog.SAVE,
            {
                "directory": str(Path.home() / "Documents"),
                "save_filename": "answer",
                "file_types": ("PDF (*.pdf)",),
            },
        )
    ]
    picker.window = RecordingWindow(None)
    assert picker("answer", "docx") is None


def test_the_image_picker_asks_for_a_png_or_jpeg():
    picker = app.FilePicker(app.IMAGE_TYPES)
    picker.window = RecordingWindow(("C:/logo.png",))
    assert picker() == "C:/logo.png"
    assert picker.window.kinds[0][1]["file_types"] == ("Picture (*.png;*.jpg;*.jpeg)",)
```

- [ ] **Step 3: Run the tests to see them fail**

Run: `uv run pytest tests/test_server_export.py tests/test_app.py -v`
Expected: FAIL: `create_app()` gets an unexpected keyword `save_file`, and `app` has no
`SavePicker` or `IMAGE_TYPES`.

- [ ] **Step 4: Write the routes**

`src/tamra/export/api.py`:

```python
"""The export routes (export spec §3). The save path and the logo's path come from OS dialogs
that the core opens; no path is taken from a request."""

import base64
import logging
import os
import re
import secrets
from collections.abc import Callable
from datetime import date
from pathlib import Path
from typing import Literal

from fastapi import FastAPI, HTTPException
from pydantic import BaseModel

from tamra.core import Core
from tamra.export import LOGO_FILE, ExportUnavailable
from tamra.export.doc import BadDoc, ExportDoc, MessageMissing, NotExportable, build, pictures_for
from tamra.export.docx import to_docx
from tamra.export.pdf import to_pdf
from tamra.viewer import render_pdf_bytes

log = logging.getLogger(__name__)

PREVIEW_SCALE = 1.0
PREVIEW_PAGES = 20
MAX_LOGO_BYTES = 2_000_000
_PICTURE_MAGIC = (b"\x89PNG\r\n\x1a\n", b"\xff\xd8\xff")  # PNG, JPEG
_NOT_IN_NAMES = re.compile(r'[<>:"/\\|?*\x00-\x1f]')


class PreviewBody(BaseModel):
    doc: ExportDoc


class SaveBody(BaseModel):
    doc: ExportDoc
    format: Literal["pdf", "docx"]


def add_export_routes(
    app: FastAPI,
    core: Core,
    save_file: Callable[[str, str], str | None] | None,
    pick_image: Callable[[], str | None] | None,
) -> None:
    def render(message_id: int, doc: ExportDoc, fmt: str) -> bytes:
        message = core.store.get_message(message_id)
        if message is None:
            raise HTTPException(status_code=404, detail="Message not found.")
        try:
            pictures = pictures_for(core, message, doc)
            logo = _read_logo(core) if doc.header.logo else None
            return (to_pdf if fmt == "pdf" else to_docx)(doc, pictures, logo)
        except BadDoc as e:
            raise HTTPException(status_code=400, detail=str(e)) from e
        except ExportUnavailable as e:
            raise HTTPException(
                status_code=503, detail=f"Export is not available on this computer: {e}."
            ) from e

    @app.get("/api/messages/{message_id}/export")
    def first_doc(message_id: int) -> dict:
        try:
            return build(core, message_id).model_dump()
        except MessageMissing as e:
            raise HTTPException(status_code=404, detail="Message not found.") from e
        except NotExportable as e:
            raise HTTPException(status_code=400, detail=str(e)) from e

    @app.post("/api/messages/{message_id}/export/preview")
    def preview(message_id: int, body: PreviewBody) -> dict:
        pages = render_pdf_bytes(render(message_id, body.doc, "pdf"), PREVIEW_SCALE, PREVIEW_PAGES)
        return {"pages": [base64.b64encode(page).decode("ascii") for page in pages]}

    @app.post("/api/messages/{message_id}/export")
    def save(message_id: int, body: SaveBody) -> dict:
        if save_file is None:
            raise HTTPException(
                status_code=501, detail="Saving is only available in the Tamra window."
            )
        data = render(message_id, body.doc, body.format)  # first: a refused doc opens no dialog
        chosen = save_file(_file_name(body.doc), body.format)
        if chosen is None:
            return {"path": None}
        target = Path(chosen)
        if target.suffix.lower() != f".{body.format}":
            target = target.with_name(f"{target.name}.{body.format}")
        try:
            _write_atomically(target, data)
        except OSError as e:
            log.warning("cannot save an export: %s", type(e).__name__)
            reason = e.strerror or type(e).__name__
            raise HTTPException(status_code=500, detail=f"Could not save the file: {reason}.") from e
        return {"path": str(target)}

    @app.post("/api/export/logo")
    def choose_logo() -> dict:
        if pick_image is None:
            raise HTTPException(
                status_code=501, detail="Choosing a logo is only available in the Tamra window."
            )
        chosen = pick_image()
        if chosen is None:
            return {"chosen": False}
        path = Path(chosen)
        try:
            if path.stat().st_size > MAX_LOGO_BYTES:
                raise HTTPException(status_code=400, detail="The logo is larger than 2 MB.")
            data = path.read_bytes()
        except OSError as e:
            raise HTTPException(status_code=400, detail="Could not read the logo.") from e
        if not data.startswith(_PICTURE_MAGIC):
            raise HTTPException(status_code=400, detail="The logo must be a PNG or JPEG file.")
        _write_atomically(core.data_dir / LOGO_FILE, data)
        return {"chosen": True}


def _read_logo(core: Core) -> bytes | None:
    try:
        return (core.data_dir / LOGO_FILE).read_bytes()
    except OSError:
        return None  # no logo saved: the header goes without it


def _file_name(doc: ExportDoc) -> str:
    """The question's first words and today's date, safe as a Windows file name."""
    question = next((b.text for b in doc.blocks if b.kind == "question"), "")
    words = _NOT_IN_NAMES.sub("", " ".join(question.split())[:40]).strip().rstrip(".")
    return f"{words or 'Tamra answer'} {date.today().isoformat()}"


def _write_atomically(target: Path, data: bytes) -> None:
    """Write next to target, then replace it: a failed write leaves no broken file."""
    temp = target.with_name(f".{target.name}.{secrets.token_hex(4)}.tmp")
    try:
        temp.write_bytes(data)
        os.replace(temp, target)
    finally:
        temp.unlink(missing_ok=True)
```

- [ ] **Step 5: Wire the routes into `create_app`**

In `src/tamra/server.py`, add the import `from tamra.export.api import add_export_routes`, add two
parameters to `create_app` after `open_external`:

```python
    save_file: Callable[[str, str], str | None] | None = None,
    pick_image: Callable[[], str | None] | None = None,
```

and in the `if core is not None:` block, after `_add_viewer_routes(app, core, open_external)`:

```python
        add_export_routes(app, core, save_file, pick_image)
```

- [ ] **Step 6: Add the dialogs to the app**

In `src/tamra/app.py`, replace `FilePicker` with:

```python
IMAGE_TYPES = ("Picture (*.png;*.jpg;*.jpeg)",)


class FilePicker:
    """A Windows picker on the app window for one file of the given types (called from a worker
    thread): a GGUF model, or the export header's logo."""

    GGUF_TYPES = ("GGUF model (*.gguf)",)

    def __init__(self, file_types: tuple[str, ...] = GGUF_TYPES) -> None:
        self.window = None  # set once the window exists
        self.file_types = file_types

    def __call__(self) -> str | None:
        if self.window is None:
            return None
        import webview

        chosen = self.window.create_file_dialog(
            webview.FileDialog.OPEN, allow_multiple=False, file_types=self.file_types
        )
        return str(chosen[0]) if chosen else None


class SavePicker:
    """The Windows save dialog for an exported answer, starting in the user's Documents folder
    (not a project folder, which would index the export). Called from a worker thread."""

    FILE_TYPES = {"pdf": ("PDF (*.pdf)",), "docx": ("Word document (*.docx)",)}

    def __init__(self) -> None:
        self.window = None  # set once the window exists

    def __call__(self, name: str, format: str) -> str | None:
        if self.window is None:
            return None
        import webview

        chosen = self.window.create_file_dialog(
            webview.FileDialog.SAVE,
            directory=str(Path.home() / "Documents"),
            save_filename=name,
            file_types=self.FILE_TYPES[format],
        )
        return str(chosen[0]) if chosen else None
```

In `_serve`, after `file_picker = None if dev else FilePicker()`:

```python
    save_picker = None if dev else SavePicker()
    image_picker = None if dev else FilePicker(IMAGE_TYPES)
```

pass them to `create_app(...)` after `open_external=...`:

```python
                save_file=save_picker,
                pick_image=image_picker,
```

and change the window call to `_show_window(port, token, picker, file_picker, save_picker,
image_picker)`. Replace `_show_window`'s signature and the picker lines:

```python
def _show_window(port: int, token: str, picker: FolderPicker, *others) -> None:
```

```python
    for other in others:  # the other dialogs open on the same window
        if other is not None:
            other.window = picker.window
```

(remove the old `if file_picker is not None: file_picker.window = picker.window`).

- [ ] **Step 7: Run the tests to see them pass**

Run: `uv run pytest tests/test_server_export.py tests/test_app.py tests/test_server.py -v`
Expected: all pass.

- [ ] **Step 8: Commit**

```bash
uv run ruff check src tests && uv run ruff format src tests
git add src/tamra/export/api.py src/tamra/server.py src/tamra/app.py tests/test_server_export.py tests/test_app.py
git commit -m "feat(export): routes for the doc, the preview, saving and the logo"
```

---

### Task 9: Selfcheck and packaging

**Files:**
- Modify: `src/tamra/selfcheck.py`
- Modify: `tests/test_selfcheck.py` (line 15)
- Modify: `packaging/tamra.spec`
- Create: `packaging/licenses/GPL-3.0.txt`
- Modify: `NOTICE`, `CLAUDE.md` (the module list)

**Interfaces:**
- Consumes: `to_pdf`, `ExportDoc`, `TextBlock` (Tasks 5-6).
- Produces: selfcheck `checks["export"]` = `{"ok": bool}` (`{"ok": True, "skipped": ...}` off
  Windows).

- [ ] **Step 1: Write the failing test**

In `tests/test_selfcheck.py`, `test_selfcheck_without_models`, change the expected set to
`{"sqlite", "documents", "providers", "export"}`, and append:

```python
def test_the_export_check_writes_and_reads_back_thai_and_chinese(tmp_path):
    report = run_selfcheck(None, None, tmp_path / "missing.exe", tmp_path)
    assert report["checks"]["export"]["ok"] is True
```

- [ ] **Step 2: Run it to see it fail**

Run: `uv run pytest tests/test_selfcheck.py -v`
Expected: FAIL with `KeyError: 'export'` and the set mismatch.

- [ ] **Step 3: Add the check**

In `src/tamra/selfcheck.py`, before `run_selfcheck` (add `import sys` at the top if missing):

```python
def _check_export() -> dict:
    """Write a small Thai and Chinese PDF as export does and read its text back. In the built
    exe this proves fpdf2, fontTools, uharfbuzz, ICU and the system fonts are all there."""
    if sys.platform != "win32":
        return {"ok": True, "skipped": "export needs Windows for now"}
    import pypdfium2 as pdfium

    from tamra.export.doc import ExportDoc, TextBlock
    from tamra.export.pdf import to_pdf
    from tamra.ingest.parsers import thai_echoes

    sample = "ตำรา ผู้ใหญ่ ก๋วยเตี๋ยว 教材"
    pdf = pdfium.PdfDocument(to_pdf(ExportDoc(blocks=[TextBlock(kind="text", text=sample)]), {}, None))
    try:
        text = pdf[0].get_textpage().get_text_range()
    finally:
        pdf.close()
    return {"ok": sample in text and thai_echoes(text) == 0}
```

and in `run_selfcheck`, after the `providers` line:

```python
    checks["export"] = _guard(_check_export)
```

- [ ] **Step 4: Run it to see it pass**

Run: `uv run pytest tests/test_selfcheck.py -v`
Expected: all pass.

- [ ] **Step 5: Ship fpdf2 as LGPL-3.0 asks**

Download the GPL text that the LGPL refers to:

```bash
mkdir -p packaging/licenses
curl -fsSL https://www.gnu.org/licenses/gpl-3.0.txt -o packaging/licenses/GPL-3.0.txt
head -3 packaging/licenses/GPL-3.0.txt
```

Expected: the first lines read `GNU GENERAL PUBLIC LICENSE` and `Version 3, 29 June 2007`.

In `packaging/tamra.spec`:
- import `copy_metadata`: `from PyInstaller.utils.hooks import collect_dynamic_libs, collect_submodules, copy_metadata`
- add to `datas`, after the NOTICE entry: `(str(ROOT / "packaging" / "licenses"), "licenses"),`
  and after the closing `]` of `datas`: `+ copy_metadata("fpdf2"),` (it carries fpdf2's LGPL
  text, `fpdf2-2.8.9.dist-info/licenses/LICENSE`)
- add to `hiddenimports`: `+ collect_submodules("fontTools.ttLib.tables")` (fontTools imports its
  table modules by name at run time) `+ ["uharfbuzz", "tamra.export.api"]`
- add an `Analysis` argument: `module_collection_mode={"fpdf": "py"},  # LGPL-3.0: plain .py
  files a user can replace`

Append to `NOTICE`:

```
This product includes fpdf2 2.8.9 (https://github.com/py-pdf/fpdf2), licensed under the GNU
Lesser General Public License version 3: _internal/fpdf2-2.8.9.dist-info/licenses/LICENSE, which
refers to the GNU General Public License version 3 in licenses/GPL-3.0.txt. fpdf2 is shipped
unmodified as Python source files in _internal/fpdf, so you can replace it with another version.
```

In `CLAUDE.md`, in the module list after the `viewer` entry:

```markdown
- `export`: an answer as a PDF or Word file the user lays out: ICU line breaks, fpdf2 with
  `/ActualText`, python-docx.
```

- [ ] **Step 6: Build the exe and check it**

Run (PowerShell):

```powershell
./scripts/build.ps1
Test-Path dist\Tamra\_internal\fpdf\fpdf.py
Test-Path dist\Tamra\_internal\fpdf2-2.8.9.dist-info\licenses\LICENSE
Test-Path dist\Tamra\_internal\licenses\GPL-3.0.txt
Start-Process dist\Tamra\Tamra.exe -ArgumentList "selfcheck","--report","r.json" -Wait
Get-Content r.json
```

Expected: the three `Test-Path` lines print `True`; `r.json` has `"export": {"ok": true}` and
`"ok": true`. If `export` reports a `ModuleNotFoundError`, add that module to `hiddenimports` and
build again. Delete `r.json` afterwards.

- [ ] **Step 7: Commit**

```bash
uv run ruff check src tests && uv run ruff format src tests
git add src/tamra/selfcheck.py tests/test_selfcheck.py packaging/tamra.spec packaging/licenses/GPL-3.0.txt NOTICE CLAUDE.md
git commit -m "build(export): ship fpdf2 as replaceable source with its licenses; selfcheck export"
```

---

### Task 10: UI types, API calls and strings

**Files:**
- Modify: `ui/src/types.ts`
- Modify: `ui/src/api.ts`
- Modify: `ui/src/strings/en.ts`, `ui/src/strings/th.ts`
- Test: `ui/src/api.test.ts`

**Interfaces:**
- Produces (types): `ExportPage`, `ExportHeader`, `ExportTextBlock`, `ExportPicture`,
  `ExportEvidenceBlock`, `ExportBlock`, `ExportDoc`, `ExportFormat` (mirror Task 5).
- Produces (api): `exportDoc(messageId) -> Promise<ExportDoc>`,
  `exportPreview(messageId, doc, signal?) -> Promise<string[]>`,
  `saveExport(messageId, doc, format) -> Promise<string | null>`, `chooseLogo() -> Promise<boolean>`.
- Produces (strings): every `export.*` key below, in both tables.

- [ ] **Step 1: Write the failing test**

Append to `ui/src/api.test.ts` (it already imports `vi`, `expect`; add `exportPreview` and
`saveExport` to its import from `./api`, and `json`, `mockFetch` from `./test-utils` if missing):

```ts
describe("export calls", () => {
  const doc = {
    language: "en" as const,
    page: { size: "a4" as const, orientation: "portrait" as const, margin_mm: 20, font_pt: 11 },
    header: { org: "", note: "", logo: false },
    blocks: [{ kind: "text" as const, text: "x" }],
  };

  it("posts the doc for a preview and returns its pages", async () => {
    const calls = mockFetch({ "POST /api/messages/7/export/preview": () => json({ pages: ["AAAA"] }) });
    expect(await exportPreview(7, doc)).toEqual(["AAAA"]);
    expect(calls[0].body).toEqual({ doc });
    vi.unstubAllGlobals();
  });

  it("saves with a format and returns the path or null", async () => {
    const calls = mockFetch({ "POST /api/messages/7/export": () => json({ path: null }) });
    expect(await saveExport(7, doc, "docx")).toBeNull();
    expect(calls[0].body).toEqual({ doc, format: "docx" });
    vi.unstubAllGlobals();
  });
});
```

- [ ] **Step 2: Run it to see it fail**

Run: `npm --prefix ui test -- api`
Expected: FAIL: `exportPreview` is not exported.

- [ ] **Step 3: Add the types**

Append to `ui/src/types.ts`:

```ts
/** An answer as the export dialog edits it (GET /api/messages/{id}/export; export spec §2). */
export type ExportPage = {
  size: "a4" | "letter";
  orientation: "portrait" | "landscape";
  margin_mm: number;
  font_pt: number;
};
export type ExportHeader = { org: string; note: string; logo: boolean };
export type ExportTextBlock = {
  kind: "title" | "meta" | "question" | "answer" | "text";
  text: string;
};
export type ExportPicture = { page: number; width_pct: number; crop: boolean };
export type ExportEvidenceBlock = {
  kind: "evidence";
  n: number;
  label: string;
  text: string;
  picture: ExportPicture | null;
  changed: boolean;
};
export type ExportBlock = ExportTextBlock | ExportEvidenceBlock;
export type ExportDoc = {
  language: "en" | "th";
  page: ExportPage;
  header: ExportHeader;
  blocks: ExportBlock[];
};
export type ExportFormat = "pdf" | "docx";
```

- [ ] **Step 4: Add the API calls**

In `ui/src/api.ts`, add `ExportDoc, ExportFormat` to the type import and append:

```ts
/** The first export document of an answer. */
export function exportDoc(messageId: number): Promise<ExportDoc> {
  return api<ExportDoc>("GET", `/api/messages/${messageId}/export`);
}

/** The preview's pages (PNG, base64) of an export document. The call can be abandoned with `signal`. */
export async function exportPreview(
  messageId: number,
  doc: ExportDoc,
  signal?: AbortSignal,
  fetchImpl: typeof fetch = fetch,
): Promise<string[]> {
  const response = await fetchImpl(`/api/messages/${messageId}/export/preview`, {
    method: "POST",
    headers: { "X-Tamra-Token": token, "Content-Type": "application/json" },
    body: JSON.stringify({ doc }),
    signal,
  });
  if (!response.ok) throw await errorOf(response);
  return ((await response.json()) as { pages: string[] }).pages;
}

/** Ask where to save (the core opens the dialog) and write the file; null when cancelled. */
export async function saveExport(
  messageId: number,
  doc: ExportDoc,
  format: ExportFormat,
): Promise<string | null> {
  const saved = await api<{ path: string | null }>("POST", `/api/messages/${messageId}/export`, {
    doc,
    format,
  });
  return saved.path;
}

/** Choose the header's logo (the core opens the dialog); false when cancelled. */
export async function chooseLogo(): Promise<boolean> {
  return (await api<{ chosen: boolean }>("POST", "/api/export/logo")).chosen;
}
```

- [ ] **Step 5: Add the strings**

In `ui/src/strings/en.ts`, a new group before the closing `}`:

```ts
  "export.button": "Export",
  "export.title": "Export answer",
  "export.subtitle": "Lay out the file, then save it as a PDF or Word file.",
  "export.loading": "Loading…",
  "export.format": "Format",
  "export.pdf": "PDF",
  "export.word": "Word",
  "export.paper": "Paper",
  "export.a4": "A4",
  "export.letter": "Letter",
  "export.orientation": "Orientation",
  "export.portrait": "Portrait",
  "export.landscape": "Landscape",
  "export.margin": "Margins",
  "export.mm": "{value} mm",
  "export.font": "Font size",
  "export.pt": "{value} pt",
  "export.header": "Header",
  "export.org": "Organisation",
  "export.note": "Note",
  "export.logo": "Show logo",
  "export.chooseLogo": "Choose logo…",
  "export.blocks": "Blocks",
  "export.block.title": "Title",
  "export.block.meta": "Details",
  "export.block.question": "Question",
  "export.block.answer": "Answer",
  "export.block.text": "Text",
  "export.block.evidence": "Source {n}",
  "export.label": "Source label",
  "export.text": "Text",
  "export.moveUp": "Move up",
  "export.moveDown": "Move down",
  "export.delete": "Delete block",
  "export.addText": "Add text",
  "export.picture": "Show page picture",
  "export.pictureWidth": "Picture width",
  "export.percent": "{value}%",
  "export.crop": "Crop to the highlight",
  "export.changed": "The document changed after this answer, so its page is not shown.",
  "export.preview": "Preview",
  "export.pageAlt": "Page {n}",
  "export.wordNote": "Word's layout may differ slightly.",
  "export.savePdf": "Save PDF",
  "export.saveWord": "Save Word file",
  "export.discardTitle": "Discard your changes?",
  "export.discardText": "The changes to this export will be lost.",
  "export.discard": "Discard",
```

In `ui/src/strings/th.ts`, the same keys:

```ts
  "export.button": "ส่งออก",
  "export.title": "ส่งออกคำตอบ",
  "export.subtitle": "จัดหน้าไฟล์ แล้วบันทึกเป็น PDF หรือ Word",
  "export.loading": "กำลังโหลด…",
  "export.format": "รูปแบบ",
  "export.pdf": "PDF",
  "export.word": "Word",
  "export.paper": "กระดาษ",
  "export.a4": "A4",
  "export.letter": "Letter",
  "export.orientation": "แนวกระดาษ",
  "export.portrait": "แนวตั้ง",
  "export.landscape": "แนวนอน",
  "export.margin": "ขอบกระดาษ",
  "export.mm": "{value} มม.",
  "export.font": "ขนาดตัวอักษร",
  "export.pt": "{value} pt",
  "export.header": "หัวกระดาษ",
  "export.org": "หน่วยงาน",
  "export.note": "หมายเหตุ",
  "export.logo": "แสดงโลโก้",
  "export.chooseLogo": "เลือกโลโก้…",
  "export.blocks": "บล็อก",
  "export.block.title": "ชื่อเรื่อง",
  "export.block.meta": "รายละเอียด",
  "export.block.question": "คำถาม",
  "export.block.answer": "คำตอบ",
  "export.block.text": "ข้อความ",
  "export.block.evidence": "แหล่งที่ {n}",
  "export.label": "ชื่อแหล่ง",
  "export.text": "ข้อความ",
  "export.moveUp": "เลื่อนขึ้น",
  "export.moveDown": "เลื่อนลง",
  "export.delete": "ลบบล็อก",
  "export.addText": "เพิ่มข้อความ",
  "export.picture": "แสดงภาพหน้า",
  "export.pictureWidth": "ความกว้างภาพ",
  "export.percent": "{value}%",
  "export.crop": "ตัดภาพให้เหลือส่วนที่ไฮไลต์",
  "export.changed": "เอกสารเปลี่ยนไปหลังคำตอบนี้ จึงไม่แสดงภาพหน้า",
  "export.preview": "ตัวอย่าง",
  "export.pageAlt": "หน้า {n}",
  "export.wordNote": "หน้าตาใน Word อาจต่างจากนี้เล็กน้อย",
  "export.savePdf": "บันทึก PDF",
  "export.saveWord": "บันทึกไฟล์ Word",
  "export.discardTitle": "ทิ้งสิ่งที่แก้ไว้ไหม?",
  "export.discardText": "สิ่งที่แก้ในไฟล์ส่งออกนี้จะหายไป",
  "export.discard": "ทิ้ง",
```

- [ ] **Step 6: Run the tests to see them pass**

Run: `npm --prefix ui test -- api i18n`
Expected: pass (the i18n test checks both tables have the same keys).

- [ ] **Step 7: Commit**

```bash
git add ui/src/types.ts ui/src/api.ts ui/src/strings/en.ts ui/src/strings/th.ts ui/src/api.test.ts
git commit -m "feat(export): UI types, API calls and strings for exporting an answer"
```

---

### Task 11: The export dialog

**Files:**
- Create: `ui/src/ExportDialog.tsx`
- Modify: `ui/src/styles.css` (append)
- Test: `ui/src/ExportDialog.test.tsx`

**Interfaces:**
- Consumes: `exportDoc`, `exportPreview`, `saveExport`, `chooseLogo`, the export types and
  strings (Task 10); `Modal`, `ConfirmDialog`; `Segmented`, `Select`, `Toggle` from
  `./SettingsControls`; `useSettings().update` with the `export_*` settings (Task 3).
- Produces: `default function ExportDialog({ messageId, onClose, previewDelay = 300 })`,
  `moved<T>(items: T[], from: number, to: number): T[]`.

- [ ] **Step 1: Write the failing tests**

`ui/src/ExportDialog.test.tsx`:

```tsx
import { afterEach, describe, expect, it, vi } from "vitest";
import ExportDialog, { moved } from "./ExportDialog";
import { buttonByText, click, json, type Mounted, mockFetch, mount, typeInto } from "./test-utils";
import type { ExportDoc } from "./types";

let view: Mounted | undefined;

afterEach(async () => {
  await view?.unmount();
  view = undefined;
  vi.unstubAllGlobals();
});

const doc: ExportDoc = {
  language: "en",
  page: { size: "a4", orientation: "portrait", margin_mm: 20, font_pt: 11 },
  header: { org: "", note: "", logo: false },
  blocks: [
    { kind: "question", text: "How long?" },
    { kind: "answer", text: "Three years [1]." },
    {
      kind: "evidence",
      n: 1,
      label: "lease.pdf · p. 2",
      text: "The lease term is three years.",
      picture: { page: 2, width_pct: 100, crop: false },
      changed: false,
    },
  ],
};

function routes(extra: Record<string, () => Response> = {}) {
  return mockFetch({
    "GET /api/messages/7/export": () => json(doc),
    "POST /api/messages/7/export/preview": () => json({ pages: ["AAAA"] }),
    ...extra,
  });
}

/** The doc sent with the last preview request. */
function lastPreview(calls: { key: string; body: unknown }[]): ExportDoc {
  const previews = calls.filter((c) => c.key === "POST /api/messages/7/export/preview");
  return (previews[previews.length - 1].body as { doc: ExportDoc }).doc;
}

function block(container: HTMLElement, index: number): HTMLElement {
  return container.querySelectorAll<HTMLElement>(".export-block")[index];
}

describe("moved", () => {
  it("moves an item to a new place", () => {
    expect(moved(["a", "b", "c"], 0, 2)).toEqual(["b", "c", "a"]);
    expect(moved(["a", "b", "c"], 2, 0)).toEqual(["c", "a", "b"]);
  });
});

describe("ExportDialog", () => {
  it("loads the doc and shows the preview of exactly that doc", async () => {
    const calls = routes();
    view = await mount(<ExportDialog messageId={7} onClose={vi.fn()} previewDelay={0} />);
    const image = view.container.querySelector<HTMLImageElement>(".export-preview img");
    expect(image?.src).toBe("data:image/png;base64,AAAA");
    expect(lastPreview(calls)).toEqual(doc); // the blocks' client keys are not sent
  });

  it("moves, edits, deletes and adds blocks", async () => {
    const calls = routes();
    view = await mount(<ExportDialog messageId={7} onClose={vi.fn()} previewDelay={0} />);
    await click(block(view.container, 0).querySelector('[aria-label="Move down"]'));
    expect(lastPreview(calls).blocks.map((b) => b.kind)).toEqual(["answer", "question", "evidence"]);

    await typeInto(block(view.container, 0).querySelector("textarea"), "Three years.");
    await click(view.container.querySelector(".export-panel")); // let the preview run
    expect(lastPreview(calls).blocks[0]).toEqual({ kind: "answer", text: "Three years." });

    await click(block(view.container, 2).querySelector('[aria-label="Delete block"]'));
    await click(buttonByText(view.container, "Add text"));
    expect(lastPreview(calls).blocks.map((b) => b.kind)).toEqual(["answer", "question", "text"]);
  });

  it("drops and restores a page picture", async () => {
    const calls = routes();
    view = await mount(<ExportDialog messageId={7} onClose={vi.fn()} previewDelay={0} />);
    const toggle = block(view.container, 2).querySelector('[aria-label="Show page picture"]');
    await click(toggle);
    expect((lastPreview(calls).blocks[2] as { picture: unknown }).picture).toBeNull();
    await click(toggle);
    expect((lastPreview(calls).blocks[2] as { picture: unknown }).picture).toEqual(
      doc.blocks[2].kind === "evidence" ? doc.blocks[2].picture : null,
    );
  });

  it("shows that a source changed, without picture controls", async () => {
    const changed = { ...doc, blocks: [{ ...doc.blocks[2], picture: null, changed: true }] };
    mockFetch({
      "GET /api/messages/7/export": () => json(changed),
      "POST /api/messages/7/export/preview": () => json({ pages: [] }),
    });
    view = await mount(<ExportDialog messageId={7} onClose={vi.fn()} previewDelay={0} />);
    expect(block(view.container, 0).textContent).toContain("The document changed after this answer");
    expect(block(view.container, 0).querySelector('[aria-label="Show page picture"]')).toBeNull();
  });

  it("closes at once without edits, and asks first after one", async () => {
    routes();
    const onClose = vi.fn();
    view = await mount(<ExportDialog messageId={7} onClose={onClose} previewDelay={0} />);
    await click(buttonByText(view.container, "Cancel"));
    expect(onClose).toHaveBeenCalledTimes(1);

    await view.unmount();
    onClose.mockClear();
    view = await mount(<ExportDialog messageId={7} onClose={onClose} previewDelay={0} />);
    await typeInto(block(view.container, 0).querySelector("textarea"), "Changed");
    await click(buttonByText(view.container, "Cancel"));
    expect(view.container.textContent).toContain("Discard your changes?");
    await click(buttonByText(view.container, "Cancel")); // the confirm's Cancel: back to editing
    expect(block(view.container, 0).querySelector("textarea")?.value).toBe("Changed");
    await click(buttonByText(view.container, "Cancel"));
    await click(buttonByText(view.container, "Discard"));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("saves in the chosen format and closes; a cancelled save stays open", async () => {
    let path: string | null = null;
    const calls = routes({ "POST /api/messages/7/export": () => json({ path }) });
    const onClose = vi.fn();
    view = await mount(<ExportDialog messageId={7} onClose={onClose} previewDelay={0} />);
    await click(buttonByText(view.container, "Word"));
    await click(buttonByText(view.container, "Save Word file"));
    expect(calls.find((c) => c.key === "POST /api/messages/7/export")?.body).toEqual({ doc, format: "docx" });
    expect(onClose).not.toHaveBeenCalled();

    path = "C:/Users/me/Documents/How long.docx";
    await click(buttonByText(view.container, "Save Word file"));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("shows why a save failed", async () => {
    routes({
      "POST /api/messages/7/export": () =>
        json({ detail: "Could not save the file: No space left on device." }, 500),
    });
    view = await mount(<ExportDialog messageId={7} onClose={vi.fn()} previewDelay={0} />);
    await click(buttonByText(view.container, "Save PDF"));
    expect(view.container.querySelector('[role="alert"]')?.textContent).toBe(
      "Could not save the file: No space left on device.",
    );
  });
});
```

- [ ] **Step 2: Run them to see them fail**

Run: `npm --prefix ui test -- ExportDialog`
Expected: FAIL: `./ExportDialog` cannot be resolved.

- [ ] **Step 3: Write the dialog**

`ui/src/ExportDialog.tsx`:

```tsx
import { ArrowDown, ArrowUp, GripVertical, Plus, Trash } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { chooseLogo, exportDoc, exportPreview, saveExport } from "./api";
import ConfirmDialog from "./ConfirmDialog";
import { type TranslationKey, useT } from "./i18n";
import Modal from "./Modal";
import { Segmented, Select, Toggle } from "./SettingsControls";
import { useSettings } from "./settings";
import type { ExportBlock, ExportDoc, ExportFormat, ExportPicture } from "./types";

type Props = {
  messageId: number;
  onClose: () => void;
  /** How long after the last edit the preview is asked for (tests pass 0). */
  previewDelay?: number;
};

/** A block with a key of the dialog's own, so a moved block keeps its fields and focus. */
type Keyed = ExportBlock & { key: number };
type Editing = Omit<ExportDoc, "blocks"> & { blocks: Keyed[] };

const NAMES: Record<Exclude<ExportBlock["kind"], "evidence">, TranslationKey> = {
  title: "export.block.title",
  meta: "export.block.meta",
  question: "export.block.question",
  answer: "export.block.answer",
  text: "export.block.text",
};
const MARGINS = [10, 15, 20, 25, 30, 40];
const FONT_SIZES = [9, 10, 11, 12, 13, 14, 16];
const WIDTHS = [30, 50, 75, 100];

/** The list with the item at `from` moved to `to`. */
export function moved<T>(items: T[], from: number, to: number): T[] {
  const next = [...items];
  const [item] = next.splice(from, 1);
  next.splice(to, 0, item);
  return next;
}

/** The doc as the core takes it: without the dialog's keys. */
function sent(doc: Editing): ExportDoc {
  return { ...doc, blocks: doc.blocks.map(({ key: _key, ...block }) => block as ExportBlock) };
}

/**
 * Lay out an answer's export and save it as a PDF or Word file (export spec §1). The preview is
 * the real PDF, rendered by the core after each pause in editing.
 */
export default function ExportDialog({ messageId, onClose, previewDelay = 300 }: Props) {
  const t = useT();
  const { update } = useSettings();
  const [doc, setDoc] = useState<Editing | null>(null);
  const [edited, setEdited] = useState(false);
  const [format, setFormat] = useState<ExportFormat>("pdf");
  const [pages, setPages] = useState<string[]>([]);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const nextKey = useRef(0);
  const dragged = useRef<number | null>(null);
  const hiddenPictures = useRef(new Map<number, ExportPicture>()); // by key: restored when shown

  useEffect(() => {
    let live = true;
    exportDoc(messageId).then(
      (first) => {
        if (!live) return;
        setDoc({ ...first, blocks: first.blocks.map((b) => ({ ...b, key: nextKey.current++ })) });
      },
      (e: Error) => live && setError(e.message),
    );
    return () => {
      live = false;
    };
  }, [messageId]);

  useEffect(() => {
    if (!doc) return;
    const controller = new AbortController();
    const timer = window.setTimeout(() => {
      exportPreview(messageId, sent(doc), controller.signal).then(
        (next) => {
          setPages(next);
          setPreviewError(null);
        },
        (e: Error) => {
          if (!controller.signal.aborted) setPreviewError(e.message);
        },
      );
    }, previewDelay);
    return () => {
      window.clearTimeout(timer);
      controller.abort(); // a newer doc's preview replaces this one
    };
  }, [doc, messageId, previewDelay]);

  if (confirming) {
    return (
      <ConfirmDialog
        title={t("export.discardTitle")}
        text={t("export.discardText")}
        confirmLabel={t("export.discard")}
        danger
        onConfirm={async () => onClose()}
        onCancel={() => setConfirming(false)}
      />
    );
  }

  function change(next: Editing) {
    setDoc(next);
    setEdited(true);
  }

  function changeBlock(index: number, block: Keyed) {
    if (!doc) return;
    change({ ...doc, blocks: doc.blocks.map((b, i) => (i === index ? block : b)) });
  }

  function move(from: number, to: number) {
    if (!doc || to < 0 || to >= doc.blocks.length || from === to) return;
    change({ ...doc, blocks: moved(doc.blocks, from, to) });
  }

  function showPicture(index: number, block: Keyed & { kind: "evidence" }, on: boolean) {
    if (on) {
      changeBlock(index, { ...block, picture: hiddenPictures.current.get(block.key) ?? null });
    } else if (block.picture) {
      hiddenPictures.current.set(block.key, block.picture);
      changeBlock(index, { ...block, picture: null });
    }
  }

  function close() {
    if (edited) setConfirming(true);
    else onClose();
  }

  async function save() {
    if (!doc) return;
    setSaving(true);
    setError(null);
    try {
      const path = await saveExport(messageId, sent(doc), format);
      if (path === null) return; // the user cancelled the save dialog
      // Remembered for the next export; if this fails the file is saved all the same.
      await update({
        export_paper: doc.page.size,
        export_orientation: doc.page.orientation,
        export_margin_mm: doc.page.margin_mm,
        export_font_pt: doc.page.font_pt,
        export_org: doc.header.org,
        export_note: doc.header.note,
        export_logo: doc.header.logo,
      }).catch(() => undefined);
      onClose();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setSaving(false);
    }
  }

  async function pickLogo() {
    if (!doc) return;
    try {
      if (await chooseLogo()) change({ ...doc, header: { ...doc.header, logo: true } });
    } catch (e) {
      setError((e as Error).message);
    }
  }

  return (
    <Modal labelledBy="export-title" onClose={close} large>
      <div className="export-head">
        <h2 id="export-title">{t("export.title")}</h2>
        <p className="dialog-text">{t("export.subtitle")}</p>
      </div>
      {!doc ? (
        <p className={error ? "field-error export-loading" : "dialog-text export-loading"} role={error ? "alert" : undefined}>
          {error ?? t("export.loading")}
        </p>
      ) : (
        <div className="export-body">
          <div className="export-panel">
            <section className="export-group">
              <h3>{t("export.format")}</h3>
              <Segmented
                value={format}
                label={t("export.format")}
                options={[
                  { value: "pdf", label: t("export.pdf") },
                  { value: "docx", label: t("export.word") },
                ]}
                onChange={setFormat}
              />
            </section>
            <section className="export-group export-page">
              <Select
                value={doc.page.size}
                label={t("export.paper")}
                options={[
                  { value: "a4", label: t("export.a4") },
                  { value: "letter", label: t("export.letter") },
                ]}
                onChange={(size) => change({ ...doc, page: { ...doc.page, size } })}
              />
              <Select
                value={doc.page.orientation}
                label={t("export.orientation")}
                options={[
                  { value: "portrait", label: t("export.portrait") },
                  { value: "landscape", label: t("export.landscape") },
                ]}
                onChange={(orientation) => change({ ...doc, page: { ...doc.page, orientation } })}
              />
              <Select
                value={String(doc.page.margin_mm)}
                label={t("export.margin")}
                options={MARGINS.map((mm) => ({ value: String(mm), label: t("export.mm", { value: mm }) }))}
                onChange={(mm) => change({ ...doc, page: { ...doc.page, margin_mm: Number(mm) } })}
              />
              <Select
                value={String(doc.page.font_pt)}
                label={t("export.font")}
                options={FONT_SIZES.map((pt) => ({ value: String(pt), label: t("export.pt", { value: pt }) }))}
                onChange={(pt) => change({ ...doc, page: { ...doc.page, font_pt: Number(pt) } })}
              />
            </section>
            <section className="export-group">
              <h3>{t("export.header")}</h3>
              <input
                className="field-input"
                aria-label={t("export.org")}
                placeholder={t("export.org")}
                maxLength={200}
                value={doc.header.org}
                onChange={(e) => change({ ...doc, header: { ...doc.header, org: e.target.value } })}
              />
              <textarea
                className="field-input"
                aria-label={t("export.note")}
                placeholder={t("export.note")}
                maxLength={500}
                rows={2}
                value={doc.header.note}
                onChange={(e) => change({ ...doc, header: { ...doc.header, note: e.target.value } })}
              />
              <div className="export-row">
                <span>{t("export.logo")}</span>
                <Toggle
                  checked={doc.header.logo}
                  label={t("export.logo")}
                  onChange={(logo) => change({ ...doc, header: { ...doc.header, logo } })}
                />
                <button type="button" className="link-button" onClick={() => void pickLogo()}>
                  {t("export.chooseLogo")}
                </button>
              </div>
            </section>
            <section className="export-group">
              <h3>{t("export.blocks")}</h3>
              <ol className="export-blocks">
                {doc.blocks.map((block, index) => (
                  <li
                    key={block.key}
                    className="export-block"
                    draggable
                    onDragStart={() => {
                      dragged.current = index;
                    }}
                    onDragOver={(e) => e.preventDefault()}
                    onDrop={(e) => {
                      e.preventDefault();
                      if (dragged.current !== null) move(dragged.current, index);
                      dragged.current = null;
                    }}
                  >
                    <div className="export-block-head">
                      <GripVertical size={14} className="drag-handle" aria-hidden="true" />
                      <span className="export-block-name">
                        {block.kind === "evidence"
                          ? t("export.block.evidence", { n: block.n })
                          : t(NAMES[block.kind])}
                      </span>
                      <button
                        type="button"
                        className="icon-button"
                        aria-label={t("export.moveUp")}
                        disabled={index === 0}
                        onClick={() => move(index, index - 1)}
                      >
                        <ArrowUp size={14} />
                      </button>
                      <button
                        type="button"
                        className="icon-button"
                        aria-label={t("export.moveDown")}
                        disabled={index === doc.blocks.length - 1}
                        onClick={() => move(index, index + 1)}
                      >
                        <ArrowDown size={14} />
                      </button>
                      <button
                        type="button"
                        className="icon-button"
                        aria-label={t("export.delete")}
                        onClick={() => change({ ...doc, blocks: doc.blocks.filter((_, i) => i !== index) })}
                      >
                        <Trash size={14} />
                      </button>
                    </div>
                    {block.kind === "evidence" && (
                      <input
                        className="field-input"
                        aria-label={t("export.label")}
                        value={block.label}
                        onChange={(e) => changeBlock(index, { ...block, label: e.target.value })}
                      />
                    )}
                    <textarea
                      className="field-input"
                      aria-label={t("export.text")}
                      rows={block.kind === "answer" || block.kind === "evidence" ? 4 : 2}
                      value={block.text}
                      onChange={(e) => changeBlock(index, { ...block, text: e.target.value })}
                    />
                    {block.kind === "evidence" && block.changed && (
                      <p className="export-note">{t("export.changed")}</p>
                    )}
                    {block.kind === "evidence" &&
                      (block.picture || hiddenPictures.current.has(block.key)) && (
                        <div className="export-row">
                          <span>{t("export.picture")}</span>
                          <Toggle
                            checked={block.picture !== null}
                            label={t("export.picture")}
                            onChange={(on) => showPicture(index, block, on)}
                          />
                          {block.picture && (
                            <>
                              <Select
                                value={String(block.picture.width_pct)}
                                label={t("export.pictureWidth")}
                                options={WIDTHS.map((pct) => ({ value: String(pct), label: t("export.percent", { value: pct }) }))}
                                onChange={(pct) =>
                                  block.picture &&
                                  changeBlock(index, { ...block, picture: { ...block.picture, width_pct: Number(pct) } })
                                }
                              />
                              <label className="export-check">
                                <input
                                  type="checkbox"
                                  checked={block.picture.crop}
                                  onChange={(e) =>
                                    block.picture &&
                                    changeBlock(index, { ...block, picture: { ...block.picture, crop: e.target.checked } })
                                  }
                                />
                                {t("export.crop")}
                              </label>
                            </>
                          )}
                        </div>
                      )}
                  </li>
                ))}
              </ol>
              <button
                type="button"
                className="btn"
                onClick={() =>
                  change({ ...doc, blocks: [...doc.blocks, { kind: "text", text: "", key: nextKey.current++ }] })
                }
              >
                <Plus size={14} />
                {t("export.addText")}
              </button>
            </section>
          </div>
          <div className="export-preview" aria-label={t("export.preview")}>
            {format === "docx" && <p className="export-note">{t("export.wordNote")}</p>}
            {previewError && (
              <p className="field-error" role="alert">
                {previewError}
              </p>
            )}
            {pages.map((png, i) => (
              <img key={i} src={`data:image/png;base64,${png}`} alt={t("export.pageAlt", { n: i + 1 })} />
            ))}
          </div>
        </div>
      )}
      <div className="dialog-actions export-actions">
        {error && doc && (
          <p className="field-error" role="alert">
            {error}
          </p>
        )}
        <button type="button" className="btn" onClick={close}>
          {t("common.cancel")}
        </button>
        <button type="button" className="btn primary" disabled={!doc || saving} onClick={() => void save()}>
          {t(format === "pdf" ? "export.savePdf" : "export.saveWord")}
        </button>
      </div>
    </Modal>
  );
}
```

The confirm replaces the export dialog while it is open (both would close on Esc otherwise); the
dialog's state lives in this component, so nothing is lost. The checkbox for "Crop to the
highlight" is a native checkbox inside its label, so it is keyboard and screen-reader friendly.

- [ ] **Step 4: Style it**

Append to `ui/src/styles.css`:

```css
/* Export dialog (export spec §1): the block panel on the left, the real pages on the right. */
.export-head {
  padding: 20px 24px 0;
}
.export-loading {
  padding: 0 24px;
}
.export-body {
  display: grid;
  grid-template-columns: minmax(300px, 380px) 1fr;
  flex: 1;
  min-height: 0;
  border-top: 1px solid var(--border);
  margin-top: 12px;
}
.export-panel {
  overflow-y: auto;
  padding: 16px 24px;
  border-right: 1px solid var(--border);
}
.export-group {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin-bottom: 20px;
}
.export-group h3 {
  margin: 0;
  font-size: 12px;
  font-weight: 600;
  color: var(--muted);
  text-transform: uppercase;
}
.export-page {
  display: grid;
  grid-template-columns: 1fr 1fr;
}
.export-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
}
.export-blocks {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin: 0;
  padding: 0;
  list-style: none;
}
.export-block {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius);
  background: var(--surface);
}
.export-block-head {
  display: flex;
  align-items: center;
  gap: 4px;
}
.export-block-name {
  flex: 1;
  font-size: 13px;
  font-weight: 600;
}
.drag-handle {
  color: var(--faint);
  cursor: grab;
}
.export-note {
  margin: 0;
  font-size: 12px;
  color: var(--muted);
}
.export-check {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 13px;
}
.export-preview {
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 16px;
  padding: 24px;
  background: var(--sidebar);
}
.export-preview img {
  max-width: 100%;
  box-shadow: var(--shadow-menu);
  background: #fff;
}
.export-actions {
  padding: 12px 24px;
  border-top: 1px solid var(--border);
  margin: 0;
}
.export-actions .field-error {
  margin-right: auto;
}
```

The inputs use the app's `.field-input` style (`styles.css`, the project dialog's inputs).

- [ ] **Step 5: Run the tests to see them pass**

Run: `npm --prefix ui test -- ExportDialog`
Expected: 8 passed. In "moves, edits, deletes and adds blocks", the click on `.export-panel`
only lets the zero-delay preview run after typing; if `settle()` inside `typeInto` already ran it,
the click is harmless.

- [ ] **Step 6: Commit**

```bash
git add ui/src/ExportDialog.tsx ui/src/ExportDialog.test.tsx ui/src/styles.css
git commit -m "feat(export): the export dialog with a block panel and a live preview"
```

---

### Task 12: The export button on answers

**Files:**
- Modify: `ui/src/ChatView.tsx` (`copyableAnswer` around line 715; `Answer` around line 787; the
  answers' render around line 487; the dialogs near `<DocumentViewer` around line 649)
- Test: `ui/src/ChatView.test.tsx`

**Interfaces:**
- Consumes: `ExportDialog` (Task 11), `export.button` (Task 10).
- Produces: `Answer`'s new prop `onExport?: () => void`.

- [ ] **Step 1: Write the failing tests**

Append inside `describe("ChatView", ...)` in `ui/src/ChatView.test.tsx`:

```tsx
  it("exports a cited answer, and offers no export for an uncited one", async () => {
    mockFetch({
      "GET /api/chats/5": () =>
        json({
          ...chat,
          messages: [
            { id: 2, role: "assistant", content: "Three years [1].", provider: "local", model: "qwen", created_at: "t", sources: [source] },
            { id: 3, role: "assistant", content: "No markers here.", provider: "local", model: "qwen", created_at: "t", sources: [source] },
          ],
        }),
      "GET /api/messages/2/export": () =>
        json({
          language: "en",
          page: { size: "a4", orientation: "portrait", margin_mm: 20, font_pt: 11 },
          header: { org: "", note: "", logo: false },
          blocks: [{ kind: "answer", text: "Three years [1]." }],
        }),
      "POST /api/messages/2/export/preview": () => json({ pages: [] }),
    });
    view = await mount(<ChatView {...base} chatId={5} />);
    const buttons = [...view.container.querySelectorAll("button")].filter((b) => b.textContent?.trim() === "Export");
    expect(buttons).toHaveLength(1);
    await click(buttons[0]);
    expect(view.container.querySelector("#export-title")?.textContent).toBe("Export answer");
  });
```

- [ ] **Step 2: Run it to see it fail**

Run: `npm --prefix ui test -- ChatView.test`
Expected: FAIL: no "Export" button.

- [ ] **Step 3: Add the button and the dialog**

In `ui/src/ChatView.tsx`:

1. Imports: add `FileDown` to the `lucide-react` import and `import ExportDialog from "./ExportDialog";`.
2. Above `copyableAnswer`, add the helper, and use it in `copyableAnswer` instead of its inline
   `cited` set:

```tsx
/** The source numbers an answer's [n] markers name. */
function citedIn(text: string, sources: Source[]): Set<number> {
  return new Set(
    splitCitations(text, sources.length).flatMap((segment) => (segment.kind === "cite" ? [segment.n] : [])),
  );
}
```

```tsx
  const cited = citedIn(text, sources);
```

3. In `AnswerProps`, after `onAskAnyway`:

```tsx
  /** Open the export dialog; given only for a saved answer that cites a source. */
  onExport?: () => void;
```

   add `onExport` to `Answer`'s destructured props, and in the `answer-foot` div, after the
   `CopyButton`:

```tsx
          {onExport && (
            <button type="button" className="link-button export-answer" onClick={onExport}>
              <FileDown size={13} />
              {t("export.button")}
            </button>
          )}
```

4. In `ChatView`, next to the other dialog state (around line 146):

```tsx
  const [exporting, setExporting] = useState<number | null>(null);
```

   pass to the saved answers' `<Answer` (the one with `messageId={message.id}`):

```tsx
                onExport={
                  !isGeneral(message.content, message.sources) && citedIn(message.content, message.sources).size > 0
                    ? () => setExporting(message.id)
                    : undefined
                }
```

   and next to `<DocumentViewer`:

```tsx
      {exporting !== null && <ExportDialog messageId={exporting} onClose={() => setExporting(null)} />}
```

- [ ] **Step 4: Run the UI tests**

Run: `npm --prefix ui test`
Expected: all pass, the copy test included (it uses `citedIn` now).
Run: `npm --prefix ui run build`
Expected: no type errors.

- [ ] **Step 5: Commit**

```bash
git add ui/src/ChatView.tsx ui/src/ChatView.test.tsx
git commit -m "feat(export): an Export button on every answer that cites a source"
```

---

### Task 13: Check the whole feature

**Files:** none new.

- [ ] **Step 1: Run every check**

```bash
uv run ruff check
uv run ruff format --check
uv run pytest
npm --prefix ui test
npm --prefix ui run build
```

Expected: all pass. Fix any failure in the task that caused it, and commit the fix there.

- [ ] **Step 2: Try it in the built exe**

Run `./scripts/build.ps1`, start `dist\Tamra\Tamra.exe`, open a project with a Thai PDF, ask a
question, and on the answer:
1. Click **Export**: the dialog shows the blocks and, after a moment, the pages of the PDF.
2. Move the answer above the question, type a note in the header, change the paper to Letter:
   the preview follows each change.
3. Save as PDF into Documents. Open the file in Edge: the Thai reads right; select a Thai line,
   copy it, and paste it into Notepad: the text is exactly the line.
4. Export again as Word and open it in Word: the Thai is in Leelawadee UI and the page picture
   has its highlight.
5. Close the dialog after an edit: it asks "Discard your changes?".

- [ ] **Step 3: Report**

Tell the owner what was checked by hand and what was not (Ubuntu, a low-spec laptop,
LibreOffice), with the spike's numbers for the preview time.
