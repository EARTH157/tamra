//! Dynamic PDFium backend implementing `PdfBackend` and page PNG rendering for the Live Source Inspector.
//!
//! Resolves `libpdfium` dynamically at runtime (checking `TAMRA_PDFIUM_PATH`, an optional custom
//! directory, the executable directory, and system library paths) so builds and tests succeed even
//! when the native PDFium binary has not been fetched yet.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::ImageFormat;
use pdfium_render::prelude::*;

use crate::parsers::{ParseError, PdfBackend};
use crate::thai::{thai_echoes, ECHO_MIN};
use crate::types::{FileKind, ParsedDoc, Unit};

const INVISIBLE_MIN_CHARS: usize = 100;
const INVISIBLE_INK_PER_CHAR: f32 = 0.1;
const INK_DPI_SCALE: f32 = 0.25; // ~18 dpi check matching Python parsers.py

pub struct PdfiumBackend {
    pdfium: Pdfium,
}

impl PdfiumBackend {
    /// Attempt to dynamically bind `libpdfium`. Returns `ParseError::BackendUnavailable` when
    /// the shared library cannot be found or loaded.
    pub fn try_load(custom_lib_dir: Option<&Path>) -> Result<Self, ParseError> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Ok(env_path) = std::env::var("TAMRA_PDFIUM_PATH") {
            let trimmed = env_path.trim();
            if !trimmed.is_empty() {
                candidates.push(PathBuf::from(trimmed));
            }
        }
        if let Some(dir) = custom_lib_dir {
            candidates.push(dir.to_path_buf());
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                candidates.push(parent.to_path_buf());
                candidates.push(parent.join("vendor").join("pdfium"));
            }
        }

        for candidate in &candidates {
            if !candidate.exists() {
                continue;
            }
            let lib_path = if candidate.is_dir() {
                Pdfium::pdfium_platform_library_name_at_path(candidate)
            } else {
                candidate.clone()
            };
            if let Ok(bindings) = Pdfium::bind_to_library(&lib_path) {
                return Ok(Self {
                    pdfium: Pdfium::new(bindings),
                });
            }
        }

        // Only try system default lookup when caller did not explicitly pin an invalid directory.
        if custom_lib_dir.is_none() {
            if let Ok(bindings) = Pdfium::bind_to_system_library() {
                return Ok(Self {
                    pdfium: Pdfium::new(bindings),
                });
            }
        }

        Err(ParseError::BackendUnavailable(
            "libpdfium not found; set TAMRA_PDFIUM_PATH or place it next to the executable".into(),
        ))
    }

    /// Return the total number of pages in a PDF file.
    pub fn page_count(&self, path: &Path) -> Result<usize, ParseError> {
        let doc = self
            .pdfium
            .load_pdf_from_file(path, None)
            .map_err(|e| ParseError::Invalid(format!("cannot open PDF: {e}")))?;
        Ok(doc.pages().len() as usize)
    }

    /// Render a 1-based PDF page to PNG bytes at the given render scale (clamped to `0.5..=3.0`).
    pub fn render_page_png(
        &self,
        path: &Path,
        page_1based: usize,
        scale: f32,
    ) -> Result<Vec<u8>, ParseError> {
        if page_1based == 0 {
            return Err(ParseError::Invalid("page number must be >= 1".into()));
        }
        let doc = self
            .pdfium
            .load_pdf_from_file(path, None)
            .map_err(|e| ParseError::Invalid(format!("cannot open PDF: {e}")))?;
        let idx = (page_1based - 1) as i32;
        let page = doc
            .pages()
            .get(idx)
            .map_err(|e| ParseError::Invalid(format!("page {page_1based} missing: {e}")))?;
        let clamped = scale.clamp(0.5, 3.0);
        let width_px = (page.width().value * clamped).round().max(1.0) as i32;
        let config = PdfRenderConfig::new().set_target_width(width_px);
        let bitmap = page
            .render_with_config(&config)
            .map_err(|e| ParseError::Invalid(format!("page {page_1based} render failed: {e}")))?;
        let img = bitmap
            .as_image()
            .map_err(|e| ParseError::Invalid(format!("page {page_1based} image failed: {e}")))?;
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, ImageFormat::Png)
            .map_err(|e| ParseError::Invalid(format!("PNG encode failed: {e}")))?;
        Ok(out.into_inner())
    }
}

fn page_appears_invisible(page: &PdfPage<'_>, text: &str) -> bool {
    let char_count = text.trim().chars().count();
    if char_count < INVISIBLE_MIN_CHARS {
        return false;
    }
    let width_px = (page.width().value * INK_DPI_SCALE).round().max(16.0) as i32;
    let config = PdfRenderConfig::new()
        .set_target_width(width_px)
        .use_grayscale_rendering(true);
    let Ok(bitmap) = page.render_with_config(&config) else {
        return false;
    };
    let Ok(img) = bitmap.as_image() else {
        return false;
    };
    let gray = img.to_luma8();
    let dark_pixels = gray.pixels().filter(|p| p[0] < 230).count();
    (dark_pixels as f32 / char_count as f32) < INVISIBLE_INK_PER_CHAR
}

impl PdfBackend for PdfiumBackend {
    fn parse_pdf(&self, path: &Path) -> Result<ParsedDoc, ParseError> {
        let doc = self
            .pdfium
            .load_pdf_from_file(path, None)
            .map_err(|e| ParseError::Invalid(format!("cannot open PDF: {e}")))?;
        let total_pages = doc.pages().len() as usize;
        let mut units = Vec::new();
        let mut empty_pages = Vec::new();
        let mut broken_pages = Vec::new();

        for idx in 0..total_pages {
            let page_num = idx + 1;
            let page = doc
                .pages()
                .get(idx as i32)
                .map_err(|e| ParseError::Invalid(format!("page {page_num} read failed: {e}")))?;
            let text = page
                .text()
                .map(|t| t.all())
                .unwrap_or_default()
                .replace("\r\n", "\n");
            if text.trim().is_empty() {
                empty_pages.push(page_num);
            } else {
                let unreadable =
                    thai_echoes(&text) >= ECHO_MIN || page_appears_invisible(&page, &text);
                if unreadable {
                    broken_pages.push(page_num);
                }
                units.push(Unit {
                    text,
                    page: page_num,
                    ..Default::default()
                });
            }
        }

        let mut ocr_pages = empty_pages.clone();
        ocr_pages.extend(broken_pages);
        ocr_pages.sort_unstable();
        ocr_pages.dedup();

        let note = if !empty_pages.is_empty() {
            let nums = empty_pages
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            Some(format!("no text layer on page(s) {nums} (needs OCR)"))
        } else {
            None
        };

        Ok(ParsedDoc {
            kind: FileKind::Pdf,
            units,
            page_count: Some(total_pages as i64),
            note,
            ocr_pages,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_pdfium_library_returns_backend_unavailable() {
        let missing = Path::new("/nonexistent/tamra-pdfium-test-dir");
        let err = match PdfiumBackend::try_load(Some(missing)) {
            Ok(_) => panic!("expected BackendUnavailable error"),
            Err(e) => e,
        };
        assert!(matches!(err, ParseError::BackendUnavailable(_)));
    }
}
