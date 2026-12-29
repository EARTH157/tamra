//! Cross-OS document export for Tamra 2.0 (DOCX, Markdown, Typst source, and PDF).
//!
//! Uses pure-Rust OOXML packaging for `.docx` (configured for Thai, English, and Chinese)
//! and Typst markup (compiled via `typst` CLI for full HarfBuzz Thai shaping when installed,
//! with a built-in pure-Rust PDF 1.4 fallback so PDF export succeeds on every OS).

pub mod docx;
pub mod markdown;
pub mod model;
pub mod typst_pdf;

pub use docx::export_docx;
pub use markdown::export_markdown;
pub use model::{
    ExportArtifact, ExportDocument, ExportDraftItem, ExportFormat, ExportHeader,
    ExportPageSettings, ExportSource,
};
pub use typst_pdf::{export_pdf, render_typst_source};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("export rendering error: {0}")]
    Render(String),
}

pub fn export_document(
    format: ExportFormat,
    doc: &ExportDocument,
) -> Result<ExportArtifact, ExportError> {
    let stem = sanitize_filename(&doc.title);
    match format {
        ExportFormat::Docx => Ok(ExportArtifact {
            filename: format!("{stem}.docx"),
            mime: "application/vnd.openxmlformats-officedocument.wordprocessingml.document".into(),
            bytes: export_docx(doc)?,
        }),
        ExportFormat::Pdf => Ok(ExportArtifact {
            filename: format!("{stem}.pdf"),
            mime: "application/pdf".into(),
            bytes: export_pdf(doc)?,
        }),
        ExportFormat::Typst => Ok(ExportArtifact {
            filename: format!("{stem}.typ"),
            mime: "text/plain; charset=utf-8".into(),
            bytes: render_typst_source(doc).into_bytes(),
        }),
        ExportFormat::Markdown => Ok(ExportArtifact {
            filename: format!("{stem}.md"),
            mime: "text/markdown; charset=utf-8".into(),
            bytes: export_markdown(doc).into_bytes(),
        }),
    }
}

fn sanitize_filename(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
                '_'
            } else if c.is_whitespace() {
                '-'
            } else {
                c
            }
        })
        .take(64)
        .collect();
    let trimmed = cleaned.trim_matches(|c| c == '-' || c == '_' || c == '.');
    if trimmed.is_empty() {
        "tamra-export".into()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn sample_doc() -> ExportDocument {
        ExportDocument {
            language: "th".into(),
            title: "วิเคราะห์สัญญาเช่า ข้อ 8 & 12".into(),
            question: "ค่าปรับล่าช้าและการบอกเลิกสัญญามีกำหนดอย่างไร?".into(),
            answer: "ผู้เช่าต้องชำระภายใน 30 วัน [1] หากเกินกำหนดมีค่าปรับร้อยละ 0.5 ต่อวัน [2]".into(),
            generated_at: "2026-12-26".into(),
            app_version: "2.0.0-alpha.1".into(),
            page: ExportPageSettings::default(),
            header: ExportHeader {
                org: "สำนักงานกฎหมาย Tamra".into(),
                note: "เอกสารสรุปเพื่อการตรวจสอบภายใน".into(),
            },
            sources: vec![
                ExportSource {
                    n: 1,
                    file: "lease_agreement_v4.md".into(),
                    label: "หน้า 4".into(),
                    text: "ผู้เช่าต้องชำระค่าเช่าภายใน 30 วัน นับแต่วันแจ้งหนี้".into(),
                },
                ExportSource {
                    n: 2,
                    file: "addendum_rules.md".into(),
                    label: "หน้า 1".into(),
                    text: "ค่าปรับล่าช้าร้อยละ 0.5 ต่อวันของยอดค้างชำระ".into(),
                },
            ],
            draft_verdicts: vec![ExportDraftItem {
                sentence: "ผู้เช่าต้องชำระภายใน 15 วัน".into(),
                verdict: "contradicted".into(),
                explanation: "ต้นฉบับกำหนด 30 วัน".into(),
                cited_sources: vec![1],
                number_warnings: vec!["15".into()],
            }],
        }
    }

    #[test]
    fn docx_round_trips_through_tamra_ingest_preserving_thai_and_citations() {
        let doc = sample_doc();
        let artifact = export_document(ExportFormat::Docx, &doc).unwrap();
        assert!(artifact.filename.ends_with(".docx"));
        assert!(!artifact.bytes.is_empty());

        let dir = tempdir().unwrap();
        let path = dir.path().join("exported.docx");
        std::fs::write(&path, &artifact.bytes).unwrap();

        let parsed = tamra_ingest::parse_file(&path).unwrap();
        let joined: String = parsed
            .units
            .iter()
            .map(|u| u.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(joined.contains("สำนักงานกฎหมาย Tamra"));
        assert!(joined.contains("ผู้เช่าต้องชำระภายใน 30 วัน [1]"));
        assert!(joined.contains("lease_agreement_v4.md"));
        assert!(joined.contains("สร้างด้วย Tamra 2.0.0-alpha.1"));
    }

    #[test]
    fn markdown_and_typst_escape_and_localize_properly() {
        let doc = sample_doc();
        let md = export_markdown(&doc);
        assert!(md.contains("# วิเคราะห์สัญญาเช่า ข้อ 8 & 12"));
        assert!(md.contains("สร้างด้วย Tamra 2.0.0-alpha.1 · 2026-12-26"));
        assert!(md.contains("contradicted"));

        let typ = render_typst_source(&doc);
        assert!(typ.contains("#set page("));
        assert!(typ.contains("lang: \"th\""));
        assert!(typ.contains("IBM Plex Sans Thai"));
        assert!(typ.contains("\\[1\\]"));
    }

    #[test]
    fn pdf_export_emits_valid_pdf_header_and_trailer() {
        let doc = sample_doc();
        let artifact = export_document(ExportFormat::Pdf, &doc).unwrap();
        assert!(artifact.filename.ends_with(".pdf"));
        let head = &artifact.bytes[..5];
        assert!(head == b"%PDF-", "expected %PDF- header");
        let tail = String::from_utf8_lossy(&artifact.bytes[artifact.bytes.len().saturating_sub(32)..]);
        assert!(tail.contains("%%EOF"), "expected %%EOF trailer");
    }
}
