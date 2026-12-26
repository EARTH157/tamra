//! Typst `.typ` source generator (HarfBuzz Thai shaping via `typst` CLI when available)
//! plus a built-in pure-Rust PDF 1.4 fallback so PDF export always succeeds on every OS.

use std::process::Command;

use crate::model::ExportDocument;
use crate::ExportError;

fn typst_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '\\' | '#' | '[' | ']' | '$' | '*' | '_' | '@' | '<' | '>' | '`' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

/// Generate a Typst `.typ` document ready for full HarfBuzz + ICU Thai line-breaking compilation.
pub fn render_typst_source(doc: &ExportDocument) -> String {
    let th = doc.is_thai();
    let paper = if doc.page.paper.eq_ignore_ascii_case("letter") {
        "us-letter"
    } else {
        "a4"
    };
    let flipped = doc.page.orientation.eq_ignore_ascii_case("landscape");
    let margin_mm = doc.page.margin_mm.clamp(10, 40);
    let font_pt = doc.page.font_pt.clamp(9, 16);
    let lang = if th { "th" } else { "en" };

    let mut s = format!(
        r##"#set page(
  paper: "{paper}",
  flipped: {flipped},
  margin: {margin_mm}mm,
  footer: align(right, text(size: 8.5pt, fill: rgb("#6B7280"))[{}])
)
#set text(
  lang: "{lang}",
  size: {font_pt}pt,
  fill: rgb("#111827"),
  font: ("IBM Plex Sans Thai", "Leelawadee UI", "Sarabun", "Noto Sans Thai", "IBM Plex Sans"),
)
#set par(leading: 0.72em, spacing: 0.9em)

"##,
        typst_escape(&doc.footer_text())
    );

    if !doc.header.org.trim().is_empty() {
        s.push_str(&format!(
            "#text(weight: \"semibold\", fill: rgb(\"#1E3A5F\"))[{}]\n",
            typst_escape(doc.header.org.trim())
        ));
    }
    if !doc.header.note.trim().is_empty() {
        s.push_str(&format!(
            "#text(size: 9pt, fill: rgb(\"#4B5563\"))[{}]\n",
            typst_escape(doc.header.note.trim())
        ));
    }
    if !doc.header.org.trim().is_empty() || !doc.header.note.trim().is_empty() {
        s.push_str("#line(length: 100%, stroke: 0.5pt + rgb(\"#E4E7EC\"))\n#v(0.5em)\n\n");
    }

    s.push_str(&format!("= {}\n\n", typst_escape(doc.title.trim())));

    if !doc.question.trim().is_empty() {
        s.push_str(&format!(
            "== {}\n{}\n\n",
            if th { "คำถาม" } else { "Question" },
            typst_escape(doc.question.trim())
        ));
    }

    s.push_str(&format!(
        "== {}\n{}\n\n",
        if th { "คำตอบ" } else { "Answer" },
        typst_escape(doc.answer.trim())
    ));

    if !doc.draft_verdicts.is_empty() {
        s.push_str(&format!(
            "== {}\n",
            if th {
                "ผลการตรวจร่างเอกสาร"
            } else {
                "Draft Verification"
            }
        ));
        for item in &doc.draft_verdicts {
            let stroke = match item.verdict.as_str() {
                "supported" => "#047857",
                "contradicted" => "#B91C1C",
                "partial" => "#B45309",
                _ => "#4B5563",
            };
            s.push_str(&format!(
                "#block(width: 100%, inset: 8pt, radius: 4pt, stroke: (left: 2.5pt + rgb(\"{stroke}\"), rest: 0.5pt + rgb(\"#E4E7EC\")), fill: rgb(\"#F8F9FB\"))[\n  *{}:* {}\n  \\\n  {}\n]\n\n",
                typst_escape(&item.verdict),
                typst_escape(&item.sentence),
                typst_escape(&item.explanation)
            ));
        }
    }

    if !doc.sources.is_empty() {
        s.push_str(&format!(
            "== {}\n",
            if th { "แหล่งอ้างอิง" } else { "Sources" }
        ));
        for src in &doc.sources {
            let meta = if src.label.trim().is_empty() {
                format!("[{}] {}", src.n, src.file)
            } else {
                format!("[{}] {} · {}", src.n, src.file, src.label)
            };
            s.push_str(&format!(
                "#block(width: 100%, inset: 9pt, radius: 4pt, stroke: (left: 2.5pt + rgb(\"#D97706\"), rest: 0.5pt + rgb(\"#E4E7EC\")), fill: rgb(\"#FEFCE8\"))[\n  #text(weight: \"semibold\", fill: rgb(\"#1E3A5F\"))[{}]\n  \\\n  {}\n]\n\n",
                typst_escape(&meta),
                typst_escape(src.text.trim())
            ));
        }
    }

    s
}

/// Compile to PDF using `typst` CLI if installed (best Thai HarfBuzz shaping);
/// otherwise produce a valid pure-Rust PDF 1.4 document with wrapped text lines.
pub fn export_pdf(doc: &ExportDocument) -> Result<Vec<u8>, ExportError> {
    if let Some(bytes) = try_typst_cli(doc) {
        return Ok(bytes);
    }
    Ok(build_fallback_pdf(doc))
}

fn try_typst_cli(doc: &ExportDocument) -> Option<Vec<u8>> {
    let typ_src = render_typst_source(doc);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("tamra-typst-{stamp}"));
    std::fs::create_dir_all(&dir).ok()?;
    let in_path = dir.join("doc.typ");
    let out_path = dir.join("doc.pdf");
    std::fs::write(&in_path, typ_src).ok()?;

    let status = Command::new("typst")
        .arg("compile")
        .arg(&in_path)
        .arg(&out_path)
        .status()
        .ok();
    let bytes = if status.is_some_and(|s| s.success()) {
        std::fs::read(&out_path).ok()
    } else {
        None
    };
    let _ = std::fs::remove_dir_all(&dir);
    bytes
}

fn pdf_literal_ascii(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    for ch in line.chars() {
        let mapped = match ch {
            '\\' => "\\\\".into(),
            '(' => "\\(".into(),
            ')' => "\\)".into(),
            c if c.is_ascii() && !c.is_ascii_control() => c.to_string(),
            _ => "?".into(),
        };
        out.push_str(&mapped);
    }
    out
}

fn build_fallback_pdf(doc: &ExportDocument) -> Vec<u8> {
    let mut lines: Vec<String> = Vec::new();
    if !doc.header.org.trim().is_empty() {
        lines.push(doc.header.org.trim().to_string());
    }
    lines.push(doc.title.trim().to_string());
    lines.push(String::new());
    if !doc.question.trim().is_empty() {
        lines.push(format!("Q: {}", doc.question.trim()));
        lines.push(String::new());
    }
    lines.push("Answer:".into());
    for l in doc.answer.lines() {
        lines.push(l.to_string());
    }
    lines.push(String::new());
    if !doc.sources.is_empty() {
        lines.push("Sources:".into());
        for src in &doc.sources {
            lines.push(format!("[{}] {} ({})", src.n, src.file, src.label));
            for l in src.text.lines() {
                lines.push(format!("  {l}"));
            }
        }
        lines.push(String::new());
    }
    lines.push(doc.footer_text());
    lines.push("Note: Install `typst` CLI for full Thai HarfBuzz shaping, or export DOCX/Typst.".into());

    let (page_w, page_h) = if doc.page.paper.eq_ignore_ascii_case("letter") {
        (612, 792)
    } else {
        (595, 842)
    };
    let mut stream = String::from("BT\n/F1 10 Tf\n48 790 Td\n14 TL\n");
    for line in lines.iter().take(50) {
        let clipped: String = line.chars().take(90).collect();
        stream.push_str(&format!("({}) Tj T*\n", pdf_literal_ascii(&clipped)));
    }
    stream.push_str("ET\n");

    let objs = [
        "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_string(),
        "2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n".to_string(),
        format!(
            "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_w} {page_h}] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>\nendobj\n"
        ),
        "4 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n".to_string(),
        format!(
            "5 0 obj\n<< /Length {} >>\nstream\n{stream}endstream\nendobj\n",
            stream.len()
        ),
    ];

    let mut pdf = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets = vec![0usize];
    for obj in &objs {
        offsets.push(pdf.len());
        pdf.extend_from_slice(obj.as_bytes());
    }
    let xref_pos = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n", objs.len() + 1).as_bytes());
    pdf.extend_from_slice(b"0000000000 65535 f \n");
    for off in &offsets[1..] {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
            objs.len() + 1
        )
        .as_bytes(),
    );
    pdf
}
