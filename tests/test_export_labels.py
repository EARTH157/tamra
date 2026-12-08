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
