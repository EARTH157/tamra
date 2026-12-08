# Export PDF spike: which library writes Thai and Chinese correctly

Spike for `docs/superpowers/specs/2026-10-27-export-answer-design.md` §5. Date: 2026-10-27.
The spike scripts are throwaway and were not committed. The two techniques the plan needs are
shown below.

## Setup

- Machine: AMD Ryzen 7 250 (8 cores), 15 GB RAM, Windows 11. No low-spec laptop was measured.
- Libraries, run in a throwaway environment (`uv run --with ...`), not added to `pyproject.toml`:
  fpdf2 2.8.9 (LGPL-3.0-only), ReportLab 5.1.0 (BSD), uharfbuzz 0.57.0 (Apache-2.0),
  fontTools 4.67.0 (MIT).
- Fonts: the Windows system fonts Leelawadee UI (`LeelawUI.ttf`, `LeelaUIb.ttf`) for Thai and
  Latin, and Microsoft YaHei (`msyh.ttc`, face 0) for Chinese.
- Test text: a Thai paragraph with citations, a 140-character Thai run without spaces, a line of
  hard Thai clusters (ผู้ใหญ่ น้ำ ญี่ปุ่น ฐูป ก๋วยเตี๋ยว ปั้นจั่น ...), a Chinese paragraph, an English
  sentence, and a mixed line ("Tamra (ตำรา, 教材) ... หน้า 14 · บรรทัด 12–13"). A page picture
  rendered from `tests/fixtures/ocr/th_0.pdf` by `viewer.render_pdf_page`.
- Pass, as in the spec: the text that pypdfium2 extracts gives `thai_echoes == 0`, and every test
  string comes back exactly (whitespace ignored). The page, rendered at 4x, looks right.

## Results

| Variant | Thai drawn | Text layer | Thai line breaks |
|---|---|---|---|
| fpdf2, HarfBuzz shaping | correct | fails: 10 echoes, marks moved ("มสีทิ ธลิ์") | inside words, and inside clusters |
| ReportLab, shaping | marks lost after a split ("ทีเกียว"), ")" after a `<font>` run lost | fails: 6 echoes, PUA characters | inside words |
| ReportLab, `wordWrap="CJK"` | wrong: not shaped, marks overlap ("เริม", "ญีปุน") | passes | inside words |
| ReportLab, ZWSP + `/ActualText` | wrong: ZWSP drawn as spaces, Chinese spaced out, marks still lost | passes | at words, but with visible gaps |
| **fpdf2, shaping + ZWSP + `/ActualText`** | **correct** | **passes: 0 echoes, every string exact** | **at word boundaries** |

The garbled text layers are the same failure Chromium/Skia prints have (M5 spike): a shaped Thai
cluster is written as glyphs in visual order with offsets, and a text extractor reads them back in
the wrong order or as the font's private-use glyphs.

### The fix for the text layer: `/ActualText`

Each paragraph is wrapped in a marked-content span whose `/ActualText` is the source text.
PDFium (pypdfium2, which Tamra's indexer uses) extracts the span's actual text instead of the
glyphs. The glyphs still draw the shaped text. Chrome and Edge show PDFs with PDFium too, but
copying from them, and from Acrobat, is not tested.

```python
pdf._out(f"/Span <</ActualText <FEFF{text.encode('utf-16-be').hex()}>>> BDC")
pdf.multi_cell(0, line_height, with_zwsp(text), ...)
pdf._out("EMC")
```

`_out` is fpdf2's private method. The plan must look for a public way to write marked content, or
pin fpdf2's version and test this.

### The fix for line breaks: ICU through ctypes, then U+200B

Neither library knows where Thai words end. Windows ships ICU (`System32\icu.dll`, ICU 72 here)
with the Thai dictionary. `ubrk_open(UBRK_LINE, "th", ...)` gave
"การ|จัด|ทำ|เอกสาร|ประกอบ|การ|พิจารณา|..." and a break between Chinese characters. A U+200B (zero
width space) at each break opportunity makes fpdf2 break there, and fpdf2 draws no glyph for it.
The `/ActualText` keeps U+200B out of the text layer. Finding the breaks for all the test text
took 0.3 ms.

No new dependency is needed for the breaks. On Ubuntu, ICU is `libicuuc.so.74` on 24.04, whose
symbols carry the version (`ubrk_open_74`). Not tested.

## Speed (fpdf2, 3 pages, 2 pictures, the fixes above)

Medians of 5 runs:

| Step | Thai and English | With Chinese |
|---|---|---|
| Load the fonts (`add_font`) | 0.012 s | 0.33 s (YaHei is 19.7 MB) |
| Lay out the pages | 0.18 s | 0.29 s |
| Write the PDF (subset fonts) | 0.03 s | 0.10 s |
| Render the 3 pages for the preview (72 dpi) | 0.05 s | 0.05 s |
| **Total** | **~0.27 s** | **~0.77 s** |

The target was about 0.5 s on a low-spec laptop. A doc in Thai and English meets it on this
machine, with room for a slower one. Chinese misses it because of the YaHei parse. Two things for
the plan: add the Chinese font only when the doc has Chinese characters, and keep the parsed font
between previews. `copy.deepcopy` of a loaded `FPDF` does not work (fontTools loads tables
lazily and fails later), so keeping the font needs another way, still to be measured.

Output size: 111 KB (Thai and English) and 137 KB (with Chinese) for 3 pages with pictures.
The fonts are subset.

## Fonts

- All four system fonts tried (Leelawadee UI regular and bold, Tahoma, Microsoft YaHei) have
  `fsType 0x0008`: editable embedding is allowed.
- Bundling fonts was not tried. System fonts work on Windows and add nothing to the bundle.
  On Ubuntu the fonts would be Noto Sans Thai and Noto Sans CJK (`fonts-noto-cjk`, OpenType with
  CFF outlines), and fpdf2 with those fonts is not tested.

## Word (`python-docx`, opened and exported to PDF by this machine's Word, Office16)

- Setting `w:cs` and `w:eastAsia` on each run is not enough. Word still drew Thai in Angsana New
  (its default Thai font), and `Range.Font.NameBi` still reported Leelawadee UI.
- What works: on the Normal style, remove the template's theme fonts (`asciiTheme`, `hAnsiTheme`,
  `eastAsiaTheme`, `cstheme`), set `ascii`, `hAnsi`, `cs` (Leelawadee UI) and `eastAsia`
  (Microsoft YaHei), set `w:sz` and `w:szCs`, and add
  `<w:lang w:val="en-US" w:eastAsia="zh-CN" w:bidi="th-TH"/>`. Then Thai is drawn in Leelawadee UI
  and Chinese in YaHei, and Word breaks Thai lines with its own dictionary. Every style the export
  uses (headings too) needs the same settings: the template's Heading 2 still drew Thai in Angsana
  New.
- Word's own Save as PDF writes a Thai text layer that does not round-trip either
  (`thai_echoes == 0`, but the strings differ). That is Word's file, not Tamra's.
- LibreOffice is not installed here and is not tested.

## Size of the new dependencies

fpdf2 needs fontTools, Pillow and defusedxml, and shaping needs uharfbuzz. None of them is in the
lock file today: 32 MB installed (Pillow 14.9, fontTools 12.1, uharfbuzz 3.5, fpdf2 1.5,
defusedxml 0.1). PyInstaller bundles only the imported modules, so the app grows by less than
that. Not measured.

## Recommendation

**fpdf2 with HarfBuzz shaping, ICU break opportunities as U+200B, and `/ActualText` per
paragraph.** It is the only variant that passed. ReportLab's shaping loses marks and characters,
and making it work would mean writing our own text layout.

**fpdf2 is LGPL-3.0-only.** CLAUDE.md allows LGPL only for PySide6, so the owner must decide
before the plan. The other licenses are Apache-2.0, MIT, MIT-CMU and PSFL. If fpdf2 is not
allowed, the BSD/MIT route is our own layout: shape with uharfbuzz, subset with fontTools, and
write the glyphs and `/ActualText` with ReportLab's canvas. That is much more code to own.

## Open items for the plan

1. The owner's decision on fpdf2 (LGPL-3.0-only).
2. A public fpdf2 API for marked content instead of `_out`, or a pinned version and a test.
3. Keeping the parsed Chinese font between previews, and timing on a low-spec laptop.
4. On Ubuntu: ICU's versioned symbols, and fpdf2 with Noto Sans CJK (CFF) and Noto Sans Thai.
5. Word: fonts and `w:lang` on every style used, and a check in LibreOffice.
