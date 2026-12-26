use crate::model::ExportDocument;

pub fn export_markdown(doc: &ExportDocument) -> String {
    let th = doc.is_thai();
    let mut out = String::new();

    if !doc.header.org.trim().is_empty() {
        out.push_str(&format!("**{}**\n", doc.header.org.trim()));
    }
    if !doc.header.note.trim().is_empty() {
        out.push_str(&format!("_{}_\n", doc.header.note.trim()));
    }
    if !out.is_empty() {
        out.push('\n');
    }

    out.push_str(&format!("# {}\n\n", doc.title.trim()));

    if !doc.question.trim().is_empty() {
        out.push_str(if th { "## คำถาม\n\n" } else { "## Question\n\n" });
        out.push_str(doc.question.trim());
        out.push_str("\n\n");
    }

    out.push_str(if th { "## คำตอบ\n\n" } else { "## Answer\n\n" });
    out.push_str(doc.answer.trim());
    out.push_str("\n\n");

    if !doc.draft_verdicts.is_empty() {
        out.push_str(if th {
            "## ผลการตรวจร่างเอกสาร\n\n| ข้อความ | สถานะ | คำอธิบาย | หมายเหตุตัวเลข |\n|---|---|---|---|\n"
        } else {
            "## Draft Verification\n\n| Claim | Verdict | Explanation | Number Alerts |\n|---|---|---|---|\n"
        });
        for item in &doc.draft_verdicts {
            let alerts = if item.number_warnings.is_empty() {
                "-".into()
            } else {
                item.number_warnings.join(", ")
            };
            out.push_str(&format!(
                "| {} | `{}` | {} | {} |\n",
                escape_cell(&item.sentence),
                item.verdict,
                escape_cell(&item.explanation),
                escape_cell(&alerts),
            ));
        }
        out.push('\n');
    }

    if !doc.sources.is_empty() {
        out.push_str(if th {
            "## แหล่งอ้างอิง\n\n"
        } else {
            "## Sources\n\n"
        });
        for src in &doc.sources {
            let meta = if src.label.trim().is_empty() {
                src.file.clone()
            } else {
                format!("{} · {}", src.file, src.label)
            };
            out.push_str(&format!("### [{}] {}\n\n", src.n, meta));
            for line in src.text.lines() {
                out.push_str(&format!("> {line}\n"));
            }
            out.push('\n');
        }
    }

    out.push_str("---\n\n");
    out.push_str(&doc.footer_text());
    out.push('\n');
    out
}

fn escape_cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}
