use std::path::Path;

use serde::{Deserialize, Serialize};

pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "pdf", "docx", "xlsx", "xls", "csv", "pptx", "png", "jpg", "jpeg", "tiff", "tif", "txt", "md",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    Pdf,
    Docx,
    Xlsx,
    Pptx,
    Image,
    Text,
}

impl FileKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Docx => "docx",
            Self::Xlsx => "xlsx",
            Self::Pptx => "pptx",
            Self::Image => "image",
            Self::Text => "text",
        }
    }

    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "pdf" => Some(Self::Pdf),
            "docx" => Some(Self::Docx),
            "xlsx" | "xls" | "csv" => Some(Self::Xlsx),
            "pptx" => Some(Self::Pptx),
            "png" | "jpg" | "jpeg" | "tiff" | "tif" => Some(Self::Image),
            "txt" | "md" => Some(Self::Text),
            _ => None,
        }
    }
}

/// Source coordinate metadata serialized in `chunks.location_json` and `message_sources.location_json`.
/// Keeps full compatibility with Python v0.1.x (`pdf`, `docx`, `text`) and adds `xlsx`, `pptx`, `image`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Location {
    Pdf {
        page_start: usize,
        char_start: usize,
        page_end: usize,
        char_end: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        ocr: bool,
    },
    Docx {
        heading_path: Vec<String>,
        paragraph_start: usize,
        paragraph_end: usize,
    },
    Xlsx {
        sheet: String,
        row_start: usize,
        row_end: usize,
    },
    Pptx {
        slide_start: usize,
        slide_end: usize,
    },
    Image {
        page: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        ocr: bool,
    },
    Text {
        line_start: usize,
        line_end: usize,
    },
}

/// A parsed run of document text carrying the origin coordinates of its first character.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Unit {
    pub text: String,
    pub page: usize,
    pub char_offset: usize,
    pub paragraph: usize,
    pub heading_path: Vec<String>,
    pub heading_level: u8,
    pub sheet: String,
    pub row: usize,
    pub slide: usize,
    pub line: usize,
    pub ocr: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedDoc {
    pub kind: FileKind,
    pub units: Vec<Unit>,
    pub page_count: Option<i64>,
    pub note: Option<String>,
    pub ocr_pages: Vec<usize>,
}

pub fn build_location(
    kind: FileKind,
    first: &Unit,
    first_char_offset: usize,
    last: &Unit,
    last_char_offset: usize,
) -> Location {
    match kind {
        FileKind::Pdf => Location::Pdf {
            page_start: first.page,
            char_start: first.char_offset + first_char_offset,
            page_end: last.page,
            char_end: last.char_offset + last_char_offset,
            ocr: first.ocr || last.ocr,
        },
        FileKind::Docx => Location::Docx {
            heading_path: first.heading_path.clone(),
            paragraph_start: first.paragraph,
            paragraph_end: last.paragraph,
        },
        FileKind::Xlsx => Location::Xlsx {
            sheet: first.sheet.clone(),
            row_start: first.row,
            row_end: if first.sheet == last.sheet {
                last.row.max(first.row)
            } else {
                first.row
            },
        },
        FileKind::Pptx => Location::Pptx {
            slide_start: first.slide,
            slide_end: last.slide.max(first.slide),
        },
        FileKind::Image => Location::Image {
            page: first.page.max(1),
            ocr: first.ocr,
        },
        FileKind::Text => {
            let start_nl = byte_prefix_newlines(&first.text, first_char_offset);
            let end_nl = byte_prefix_newlines(&last.text, last_char_offset.saturating_sub(1));
            Location::Text {
                line_start: first.line + start_nl,
                line_end: (last.line + end_nl).max(first.line + start_nl),
            }
        }
    }
}

fn byte_prefix_newlines(text: &str, char_count: usize) -> usize {
    text.chars().take(char_count).filter(|&c| c == '\n').count()
}
