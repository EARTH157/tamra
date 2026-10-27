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
    """Dates like "4 Oct 2026", or "4 ต.ค. 2569" in Thai (the Buddhist era)."""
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
        paragraphs = _span("ย่อหน้า", location["paragraph_start"] + 1, location["paragraph_end"] + 1)
        path = " > ".join(location.get("heading_path") or [])
        return f"{path}, {paragraphs}" if path else paragraphs
    if kind == "text":
        return _span("บรรทัด", location["line_start"], location["line_end"])
    return ""


def _span(word: str, start: int, end: int) -> str:
    return f"{word} {start}" if start == end else f"{word} {start}–{end}"
