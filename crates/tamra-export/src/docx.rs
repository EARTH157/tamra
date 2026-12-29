//! Standards-compliant pure-Rust OOXML `.docx` exporter with Thai/EN/ZH style defaults.

use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use crate::model::ExportDocument;
use crate::ExportError;

const CONTENT_TYPES_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
</Types>"#;

const RELS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

const DOC_RELS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
</Relationships>"#;

fn styles_xml(font_pt: u16) -> String {
    let half_pts = font_pt.clamp(9, 16) * 2;
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults>
    <w:rPrDefault>
      <w:rPr>
        <w:rFonts w:ascii="IBM Plex Sans" w:hAnsi="IBM Plex Sans" w:cs="IBM Plex Sans Thai" w:eastAsia="Microsoft YaHei"/>
        <w:sz w:val="{half_pts}"/>
        <w:szCs w:val="{half_pts}"/>
        <w:lang w:val="en-US" w:eastAsia="zh-CN" w:bidi="th-TH"/>
      </w:rPr>
    </w:rPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal">
    <w:name w:val="Normal"/>
    <w:pPr><w:spacing w:after="120" w:line="276" w:lineRule="auto"/></w:pPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading1">
    <w:name w:val="heading 1"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:spacing w:before="120" w:after="120"/></w:pPr>
    <w:rPr><w:b/><w:color w:val="1E3A5F"/><w:sz w:val="36"/><w:szCs w:val="36"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading2">
    <w:name w:val="heading 2"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:spacing w:before="200" w:after="80"/></w:pPr>
    <w:rPr><w:b/><w:color w:val="1E3A5F"/><w:sz w:val="26"/><w:szCs w:val="26"/></w:rPr>
  </w:style>
</w:styles>"#
    )
}

fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ if c.is_control() && c != '\n' && c != '\t' => {}
            _ => out.push(c),
        }
    }
    out
}

fn push_paragraph(xml: &mut String, style: Option<&str>, text: &str, bold: bool, color: Option<&str>) {
    xml.push_str("<w:p>");
    if let Some(st) = style {
        xml.push_str(&format!("<w:pPr><w:pStyle w:val=\"{st}\"/></w:pPr>"));
    }
    xml.push_str("<w:r>");
    if bold || color.is_some() {
        xml.push_str("<w:rPr>");
        if bold {
            xml.push_str("<w:b/>");
        }
        if let Some(hex) = color {
            xml.push_str(&format!("<w:color w:val=\"{hex}\"/>"));
        }
        xml.push_str("</w:rPr>");
    }
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            xml.push_str("<w:br/>");
        }
        xml.push_str(&format!(
            "<w:t xml:space=\"preserve\">{}</w:t>",
            xml_escape(line)
        ));
    }
    xml.push_str("</w:r></w:p>");
}

fn document_xml(doc: &ExportDocument) -> String {
    let th = doc.is_thai();
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
    );

    if !doc.header.org.trim().is_empty() {
        push_paragraph(&mut xml, None, doc.header.org.trim(), true, Some("1E3A5F"));
    }
    if !doc.header.note.trim().is_empty() {
        push_paragraph(&mut xml, None, doc.header.note.trim(), false, Some("4B5563"));
    }

    push_paragraph(&mut xml, Some("Heading1"), doc.title.trim(), true, None);

    if !doc.question.trim().is_empty() {
        push_paragraph(
            &mut xml,
            Some("Heading2"),
            if th { "คำถาม" } else { "Question" },
            true,
            None,
        );
        push_paragraph(&mut xml, None, doc.question.trim(), false, None);
    }

    push_paragraph(
        &mut xml,
        Some("Heading2"),
        if th { "คำตอบ" } else { "Answer" },
        true,
        None,
    );
    for para in doc.answer.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
        push_paragraph(&mut xml, None, para, false, None);
    }

    if !doc.draft_verdicts.is_empty() {
        push_paragraph(
            &mut xml,
            Some("Heading2"),
            if th {
                "ผลการตรวจร่างเอกสาร"
            } else {
                "Draft Verification"
            },
            true,
            None,
        );
        for item in &doc.draft_verdicts {
            let line = if item.number_warnings.is_empty() {
                format!("[{}] {} — {}", item.verdict, item.sentence, item.explanation)
            } else {
                format!(
                    "[{}] {} — {} (Alert: {})",
                    item.verdict,
                    item.sentence,
                    item.explanation,
                    item.number_warnings.join(", ")
                )
            };
            let color = match item.verdict.as_str() {
                "supported" => Some("047857"),
                "contradicted" => Some("B91C1C"),
                "partial" => Some("B45309"),
                _ => Some("4B5563"),
            };
            push_paragraph(&mut xml, None, &line, false, color);
        }
    }

    if !doc.sources.is_empty() {
        push_paragraph(
            &mut xml,
            Some("Heading2"),
            if th { "แหล่งอ้างอิง" } else { "Sources" },
            true,
            None,
        );
        for src in &doc.sources {
            let meta = if src.label.trim().is_empty() {
                format!("[{}] {}", src.n, src.file)
            } else {
                format!("[{}] {} · {}", src.n, src.file, src.label)
            };
            push_paragraph(&mut xml, None, &meta, true, Some("1E3A5F"));
            push_paragraph(&mut xml, None, src.text.trim(), false, Some("374151"));
        }
    }

    push_paragraph(&mut xml, None, &doc.footer_text(), false, Some("6B7280"));

    // Page geometry in twips (1 mm ≈ 56.6929 twips).
    let (mut w_mm, mut h_mm) = if doc.page.paper.eq_ignore_ascii_case("letter") {
        (216u32, 279u32)
    } else {
        (210u32, 297u32)
    };
    if doc.page.orientation.eq_ignore_ascii_case("landscape") {
        std::mem::swap(&mut w_mm, &mut h_mm);
    }
    let margin = (u32::from(doc.page.margin_mm.clamp(10, 40)) * 567) / 10;
    let w_tw = (w_mm * 567) / 10;
    let h_tw = (h_mm * 567) / 10;
    xml.push_str(&format!(
        "<w:sectPr><w:pgSz w:w=\"{w_tw}\" w:h=\"{h_tw}\"/><w:pgMar w:top=\"{margin}\" w:right=\"{margin}\" w:bottom=\"{margin}\" w:left=\"{margin}\"/></w:sectPr>"
    ));
    xml.push_str("</w:body></w:document>");
    xml
}

pub fn export_docx(doc: &ExportDocument) -> Result<Vec<u8>, ExportError> {
    let cursor = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(cursor);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    zip.start_file("[Content_Types].xml", opts)?;
    zip.write_all(CONTENT_TYPES_XML.as_bytes())?;

    zip.start_file("_rels/.rels", opts)?;
    zip.write_all(RELS_XML.as_bytes())?;

    zip.start_file("word/_rels/document.xml.rels", opts)?;
    zip.write_all(DOC_RELS_XML.as_bytes())?;

    zip.start_file("word/styles.xml", opts)?;
    zip.write_all(styles_xml(doc.page.font_pt).as_bytes())?;

    zip.start_file("word/document.xml", opts)?;
    zip.write_all(document_xml(doc).as_bytes())?;

    let finished = zip.finish()?;
    Ok(finished.into_inner())
}
