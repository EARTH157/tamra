use std::fs::File;
use std::io::Read;
use std::path::Path;

use calamine::{open_workbook_auto, Reader};
use quick_xml::events::Event;
use quick_xml::Reader as XmlReader;
use thiserror::Error;
use zip::ZipArchive;

use crate::types::{FileKind, ParsedDoc, Unit};

#[derive(Debug, Error)]
pub enum ParseError {
    #[error("unsupported file type: {0}")]
    Unsupported(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("xml error: {0}")]
    Xml(#[from] quick_xml::Error),
    #[error("spreadsheet error: {0}")]
    Spreadsheet(String),
    #[error("csv error: {0}")]
    Csv(#[from] csv::Error),
    #[error("backend unavailable: {0}")]
    BackendUnavailable(String),
    #[error("document parse error: {0}")]
    Invalid(String),
}

/// Hook for Phase 1b `pdfium-render` PDF parsing without global locks.
pub trait PdfBackend: Send + Sync {
    fn parse_pdf(&self, path: &Path) -> Result<ParsedDoc, ParseError>;
}

/// Hook for Phase 1b `ort` PP-OCRv5 image OCR.
pub trait OcrBackend: Send + Sync {
    fn parse_image(&self, path: &Path) -> Result<ParsedDoc, ParseError>;
}

/// Parse a document using pure-Rust built-in parsers only.
pub fn parse_file(path: &Path) -> Result<ParsedDoc, ParseError> {
    parse_file_with_backends(path, None, None)
}

/// Parse a document, delegating PDF and image files to optional native backends when provided.
pub fn parse_file_with_backends(
    path: &Path,
    pdf_backend: Option<&dyn PdfBackend>,
    ocr_backend: Option<&dyn OcrBackend>,
) -> Result<ParsedDoc, ParseError> {
    let kind = FileKind::from_path(path).ok_or_else(|| {
        ParseError::Unsupported(
            path.extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string(),
        )
    })?;
    match kind {
        FileKind::Text => parse_text(path),
        FileKind::Docx => parse_docx(path),
        FileKind::Xlsx => {
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ext == "csv" {
                parse_csv(path)
            } else {
                parse_xlsx(path)
            }
        }
        FileKind::Pptx => parse_pptx(path),
        FileKind::Pdf => match pdf_backend {
            Some(backend) => backend.parse_pdf(path),
            None => Err(ParseError::BackendUnavailable(
                "PDF backend (pdfium-render) not wired in this build".into(),
            )),
        },
        FileKind::Image => match ocr_backend {
            Some(backend) => backend.parse_image(path),
            None => Err(ParseError::BackendUnavailable(
                "OCR backend (PP-OCRv5) not wired in this build".into(),
            )),
        },
    }
}

/// Parse UTF-8 TXT or Markdown files into a single line-numbered `Unit` preserving exact lines.
pub fn parse_text(path: &Path) -> Result<ParsedDoc, ParseError> {
    let raw = std::fs::read(path)?;
    let decoded = String::from_utf8_lossy(&raw);
    let cleaned = decoded
        .strip_prefix('\u{FEFF}')
        .unwrap_or(&decoded)
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    if cleaned.trim().is_empty() {
        return Ok(ParsedDoc {
            kind: FileKind::Text,
            units: Vec::new(),
            page_count: Some(1),
            note: Some("no text found".into()),
            ocr_pages: Vec::new(),
        });
    }
    let line_count = cleaned.lines().count() as i64;
    Ok(ParsedDoc {
        kind: FileKind::Text,
        units: vec![Unit {
            text: cleaned,
            line: 1,
            ..Default::default()
        }],
        page_count: Some(line_count.max(1)),
        note: None,
        ocr_pages: Vec::new(),
    })
}

/// Pure-Rust DOCX parser reading `word/document.xml` in document order (headings, paragraphs, tables).
pub fn parse_docx(path: &Path) -> Result<ParsedDoc, ParseError> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;
    let mut xml = String::new();
    archive
        .by_name("word/document.xml")
        .map_err(|e| ParseError::Invalid(format!("missing word/document.xml: {e}")))?
        .read_to_string(&mut xml)?;

    let mut reader = XmlReader::from_str(&xml);
    let mut buf = Vec::new();
    let mut units = Vec::new();
    let mut headings: Vec<String> = Vec::new();
    let mut paragraph_idx = 0usize;

    let mut in_p = false;
    let mut in_tbl = false;
    let mut in_tc = false;
    let mut in_t = false;
    let mut p_text = String::new();
    let mut heading_level: u8 = 0;
    let mut row_cells: Vec<String> = Vec::new();
    let mut cell_text = String::new();

    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let qname = e.name();
                let name = local_name(qname.as_ref());
                match name {
                    b"tbl" => in_tbl = true,
                    b"tr" if in_tbl => row_cells.clear(),
                    b"tc" if in_tbl => {
                        in_tc = true;
                        cell_text.clear();
                    }
                    b"p" => {
                        in_p = true;
                        p_text.clear();
                        heading_level = 0;
                    }
                    b"pStyle" if in_p && !in_tbl => {
                        for attr in e.attributes().flatten() {
                            if local_name(attr.key.as_ref()) == b"val" {
                                let val = String::from_utf8_lossy(&attr.value);
                                heading_level = parse_heading_level(&val);
                            }
                        }
                    }
                    b"t" => in_t = true,
                    b"tab" if in_p => {
                        if in_tc {
                            cell_text.push('\t');
                        } else {
                            p_text.push('\t');
                        }
                    }
                    b"br" if in_p => {
                        if in_tc {
                            cell_text.push('\n');
                        } else {
                            p_text.push('\n');
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(e) if in_t && in_p => {
                let text = e.unescape().map_err(|err| ParseError::Invalid(err.to_string()))?;
                if in_tc {
                    cell_text.push_str(&text);
                } else {
                    p_text.push_str(&text);
                }
            }
            Event::End(ref e) => {
                let qname = e.name();
                let name = local_name(qname.as_ref());
                match name {
                    b"t" => in_t = false,
                    b"p" => {
                        in_p = false;
                        if in_tc {
                            let trimmed = p_text.trim();
                            if !trimmed.is_empty() {
                                if !cell_text.is_empty() {
                                    cell_text.push(' ');
                                }
                                cell_text.push_str(trimmed);
                            }
                            p_text.clear();
                        } else if !in_tbl {
                            let trimmed = p_text.trim();
                            if !trimmed.is_empty() {
                                if heading_level > 0 {
                                    let target = (heading_level - 1) as usize;
                                    headings.truncate(target);
                                    headings.push(trimmed.to_string());
                                }
                                units.push(Unit {
                                    text: trimmed.to_string(),
                                    paragraph: paragraph_idx,
                                    heading_path: headings.clone(),
                                    heading_level,
                                    ..Default::default()
                                });
                                paragraph_idx += 1;
                            }
                        }
                    }
                    b"tc" if in_tbl => {
                        in_tc = false;
                        row_cells.push(cell_text.trim().to_string());
                        cell_text.clear();
                    }
                    b"tr" if in_tbl => {
                        if row_cells.iter().any(|c| !c.is_empty()) {
                            units.push(Unit {
                                text: row_cells.join(" | "),
                                paragraph: paragraph_idx,
                                heading_path: headings.clone(),
                                ..Default::default()
                            });
                            paragraph_idx += 1;
                        }
                        row_cells.clear();
                    }
                    b"tbl" => in_tbl = false,
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }

    let note = if units.is_empty() {
        Some("no text found".into())
    } else {
        None
    };
    Ok(ParsedDoc {
        kind: FileKind::Docx,
        units,
        page_count: None,
        note,
        ocr_pages: Vec::new(),
    })
}

/// Pure-Rust XLSX/XLS parser via `calamine`, emitting one unit per non-empty row with sheet + row index.
pub fn parse_xlsx(path: &Path) -> Result<ParsedDoc, ParseError> {
    let mut workbook =
        open_workbook_auto(path).map_err(|e| ParseError::Spreadsheet(e.to_string()))?;
    let sheets = workbook.sheet_names();
    let sheet_count = sheets.len() as i64;
    let mut units = Vec::new();
    for sheet in sheets {
        if let Ok(range) = workbook.worksheet_range(&sheet) {
            for (row_idx, row) in range.rows().enumerate() {
                let cells: Vec<String> = row.iter().map(|c| c.to_string().trim().to_string()).collect();
                if cells.iter().any(|c| !c.is_empty()) {
                    units.push(Unit {
                        text: cells.join(" | "),
                        sheet: sheet.clone(),
                        row: row_idx + 1,
                        ..Default::default()
                    });
                }
            }
        }
    }
    let note = if units.is_empty() {
        Some("no text found".into())
    } else {
        None
    };
    Ok(ParsedDoc {
        kind: FileKind::Xlsx,
        units,
        page_count: Some(sheet_count.max(1)),
        note,
        ocr_pages: Vec::new(),
    })
}

/// Parse CSV files as spreadsheet rows with sheet `"CSV"` and 1-based row numbers.
pub fn parse_csv(path: &Path) -> Result<ParsedDoc, ParseError> {
    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_path(path)?;
    let mut units = Vec::new();
    for (idx, record) in rdr.records().enumerate() {
        let rec = record?;
        let cells: Vec<String> = rec.iter().map(|s| s.trim().to_string()).collect();
        if cells.iter().any(|c| !c.is_empty()) {
            units.push(Unit {
                text: cells.join(" | "),
                sheet: "CSV".to_string(),
                row: idx + 1,
                ..Default::default()
            });
        }
    }
    let note = if units.is_empty() {
        Some("no text found".into())
    } else {
        None
    };
    Ok(ParsedDoc {
        kind: FileKind::Xlsx,
        units,
        page_count: Some(1),
        note,
        ocr_pages: Vec::new(),
    })
}

/// Pure-Rust PPTX parser extracting slide text (and speaker notes when present) in slide order.
pub fn parse_pptx(path: &Path) -> Result<ParsedDoc, ParseError> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;
    let mut slide_entries: Vec<(usize, String)> = Vec::new();
    for i in 0..archive.len() {
        let entry_name = archive.by_index(i)?.name().to_string();
        if let Some(num) = parse_slide_number(&entry_name, "ppt/slides/slide") {
            slide_entries.push((num, entry_name));
        }
    }
    slide_entries.sort_by_key(|(num, _)| *num);
    let slide_count = slide_entries.len() as i64;
    let mut units = Vec::new();
    for (slide_num, entry_name) in slide_entries {
        let mut xml = String::new();
        archive.by_name(&entry_name)?.read_to_string(&mut xml)?;
        let mut text = extract_drawing_text(&xml)?;

        let notes_name = format!("ppt/notesSlides/notesSlide{slide_num}.xml");
        if let Ok(mut notes_file) = archive.by_name(&notes_name) {
            let mut notes_xml = String::new();
            if notes_file.read_to_string(&mut notes_xml).is_ok() {
                let notes_text = extract_drawing_text(&notes_xml)?;
                if !notes_text.is_empty() {
                    if !text.is_empty() {
                        text.push_str("\n\n");
                    }
                    text.push_str("Notes: ");
                    text.push_str(&notes_text);
                }
            }
        }
        if !text.trim().is_empty() {
            units.push(Unit {
                text: text.trim().to_string(),
                slide: slide_num,
                ..Default::default()
            });
        }
    }
    let note = if units.is_empty() {
        Some("no text found".into())
    } else {
        None
    };
    Ok(ParsedDoc {
        kind: FileKind::Pptx,
        units,
        page_count: Some(slide_count.max(1)),
        note,
        ocr_pages: Vec::new(),
    })
}

fn local_name(full: &[u8]) -> &[u8] {
    match full.iter().position(|&b| b == b':') {
        Some(idx) => &full[idx + 1..],
        None => full,
    }
}

fn parse_heading_level(style: &str) -> u8 {
    let lower = style.to_ascii_lowercase();
    if lower == "title" {
        return 1;
    }
    if let Some(rest) = lower.strip_prefix("heading") {
        let trimmed = rest.trim();
        if let Ok(n) = trimmed.parse::<u8>() {
            if (1..=9).contains(&n) {
                return n;
            }
        }
    }
    0
}

fn parse_slide_number(path: &str, prefix: &str) -> Option<usize> {
    let rest = path.strip_prefix(prefix)?.strip_suffix(".xml")?;
    rest.parse::<usize>().ok()
}

fn extract_drawing_text(xml: &str) -> Result<String, ParseError> {
    let mut reader = XmlReader::from_str(xml);
    let mut buf = Vec::new();
    let mut in_t = false;
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(ref e) => {
                if local_name(e.name().as_ref()) == b"t" {
                    in_t = true;
                }
            }
            Event::Text(e) if in_t => {
                let s = e.unescape().map_err(|err| ParseError::Invalid(err.to_string()))?;
                current.push_str(&s);
            }
            Event::End(ref e) => match local_name(e.name().as_ref()) {
                b"t" => in_t = false,
                b"p" => {
                    let t = current.trim();
                    if !t.is_empty() {
                        lines.push(t.to_string());
                    }
                    current.clear();
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    let tail = current.trim();
    if !tail.is_empty() {
        lines.push(tail.to_string());
    }
    Ok(lines.join("\n"))
}
