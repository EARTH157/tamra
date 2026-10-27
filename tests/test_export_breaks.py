"""ICU line-break opportunities for exported text (export spec §3)."""

import sys

import pytest

from tamra.export import ExportUnavailable
from tamra.export import breaks as breaks_module
from tamra.export.breaks import ZWSP, breaks, with_breaks

pytestmark = pytest.mark.skipif(sys.platform != "win32", reason="ICU is Windows' icu.dll for now")


def test_zwsp_is_u200b():
    assert ZWSP == "\u200b"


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
