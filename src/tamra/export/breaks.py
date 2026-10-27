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
