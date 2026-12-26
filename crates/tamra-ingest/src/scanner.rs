use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use rayon::prelude::*;
use walkdir::WalkDir;

use crate::parsers::{parse_file, ParseError};
use crate::types::{FileKind, ParsedDoc};

pub const MAX_FILE_BYTES: u64 = 200 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct ScannedFile {
    pub abs_path: PathBuf,
    pub rel_path: String,
    pub size: u64,
    pub mtime: f64,
    pub kind: FileKind,
}

#[derive(Debug, Default)]
pub struct ScanResult {
    pub files: Vec<ScannedFile>,
    pub skipped_oversized: Vec<String>,
    pub failed_paths: Vec<String>,
}

fn is_ignored_name(name: &str) -> bool {
    name.starts_with('.') || name.starts_with("~$")
}

/// Walk `folder` without following symlinks, skipping hidden/dot-files, Office lock files (`~$*`),
/// unsupported extensions, and files exceeding `MAX_FILE_BYTES`.
pub fn scan_folder(folder: &Path) -> ScanResult {
    let mut result = ScanResult::default();
    let walker = WalkDir::new(folder).follow_links(false).into_iter();
    for entry in walker.filter_entry(|e| {
        if e.depth() == 0 {
            return true;
        }
        let name = e.file_name().to_string_lossy();
        !is_ignored_name(&name) && !e.path_is_symlink()
    }) {
        let entry = match entry {
            Ok(e) => e,
            Err(err) => {
                if let Some(p) = err.path() {
                    let rel = p
                        .strip_prefix(folder)
                        .unwrap_or(p)
                        .to_string_lossy()
                        .replace('\\', "/");
                    result.failed_paths.push(rel);
                }
                continue;
            }
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let Some(kind) = FileKind::from_path(path) else {
            continue;
        };
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => {
                let rel = path
                    .strip_prefix(folder)
                    .unwrap_or(path)
                    .to_string_lossy()
                    .replace('\\', "/");
                result.failed_paths.push(rel);
                continue;
            }
        };
        let rel_path = path
            .strip_prefix(folder)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        if meta.len() > MAX_FILE_BYTES {
            result.skipped_oversized.push(rel_path);
            continue;
        }
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        result.files.push(ScannedFile {
            abs_path: path.to_path_buf(),
            rel_path,
            size: meta.len(),
            mtime,
            kind,
        });
    }
    result.files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    result
}

/// Parse multiple files concurrently using `rayon` (replacing Python's single-threaded indexer).
pub fn parse_files_parallel(paths: &[PathBuf]) -> Vec<(PathBuf, Result<ParsedDoc, ParseError>)> {
    paths
        .par_iter()
        .map(|p| (p.clone(), parse_file(p)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn write_minimal_docx(path: &Path) {
        let file = std::fs::File::create(path).unwrap();
        let mut zip = ZipWriter::new(file);
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Payment Terms</w:t></w:r></w:p>
    <w:p><w:r><w:t>Tenant must pay rent within 15 days.</w:t></w:r></w:p>
    <w:tbl>
      <w:tr>
        <w:tc><w:p><w:r><w:t>Deposit</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>30,000 THB</w:t></w:r></w:p></w:tc>
      </w:tr>
    </w:tbl>
  </w:body>
</w:document>"#;
        zip.start_file("word/document.xml", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
        zip.finish().unwrap();
    }

    fn write_minimal_pptx(path: &Path) {
        let file = std::fs::File::create(path).unwrap();
        let mut zip = ZipWriter::new(file);
        let slide1 = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
       xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree><p:sp><p:txBody>
    <a:p><a:r><a:t>Q4 Revenue Forecast</a:t></a:r></a:p>
    <a:p><a:r><a:t>Growth target: 18%</a:t></a:r></a:p>
  </p:txBody></p:sp></p:spTree></p:cSld>
</p:sld>"#;
        zip.start_file("ppt/slides/slide1.xml", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(slide1.as_bytes()).unwrap();
        zip.finish().unwrap();
    }

    #[test]
    fn parses_docx_csv_pptx_and_text_with_locations() {
        let dir = tempdir().unwrap();

        let docx_path = dir.path().join("contract.docx");
        write_minimal_docx(&docx_path);
        let docx = parse_file(&docx_path).unwrap();
        assert_eq!(docx.kind, FileKind::Docx);
        assert_eq!(docx.units.len(), 3);
        assert_eq!(docx.units[0].heading_path, vec!["Payment Terms"]);
        assert_eq!(docx.units[1].text, "Tenant must pay rent within 15 days.");
        assert_eq!(docx.units[2].text, "Deposit | 30,000 THB");

        let csv_path = dir.path().join("metrics.csv");
        std::fs::write(&csv_path, "Quarter,Revenue\nQ1,1200\nQ2,1500\n").unwrap();
        let csv_doc = parse_file(&csv_path).unwrap();
        assert_eq!(csv_doc.kind, FileKind::Xlsx);
        assert_eq!(csv_doc.units.len(), 3);
        assert_eq!(csv_doc.units[1].row, 2);
        assert_eq!(csv_doc.units[1].text, "Q1 | 1200");

        let pptx_path = dir.path().join("deck.pptx");
        write_minimal_pptx(&pptx_path);
        let pptx = parse_file(&pptx_path).unwrap();
        assert_eq!(pptx.kind, FileKind::Pptx);
        assert_eq!(pptx.units.len(), 1);
        assert_eq!(pptx.units[0].slide, 1);
        assert!(pptx.units[0].text.contains("Q4 Revenue Forecast"));

        let txt_path = dir.path().join("notes.md");
        std::fs::write(&txt_path, "line one\nline two\n\nline four").unwrap();
        let txt = parse_file(&txt_path).unwrap();
        let chunks = crate::chunker::chunk_document(&txt, crate::chunker::whitespace_token_spans, 2, 1);
        assert!(chunks.len() >= 2);
        assert!(matches!(chunks[0].location, crate::types::Location::Text { line_start: 1, .. }));
    }

    #[test]
    fn scanner_skips_hidden_lock_and_symlinks() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("real.txt"), "hello world").unwrap();
        std::fs::write(dir.path().join(".hidden.txt"), "skip").unwrap();
        std::fs::write(dir.path().join("~$lock.docx"), "skip").unwrap();
        std::fs::write(dir.path().join("ignored.exe"), "skip").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.path().join("real.txt"), dir.path().join("link.txt")).unwrap();

        let res = scan_folder(dir.path());
        assert_eq!(res.files.len(), 1);
        assert_eq!(res.files[0].rel_path, "real.txt");
    }
}
