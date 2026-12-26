//! Document ingestion for Tamra 2.0.
//!
//! Pure-Rust parsers for DOCX, XLSX/XLS, CSV, PPTX, TXT, and MD; trait hooks for
//! PDF (`pdfium-render`) and OCR (`ort` PP-OCRv5); pure-Rust Thai Chromium-echo detection;
//! single-pass token-span chunking; and `rayon` parallel folder scanning.

pub mod chunker;
pub mod parsers;
pub mod scanner;
pub mod thai;
pub mod types;

pub use chunker::{chunk_document, whitespace_token_spans, ChunkOutput, CHUNK_TOKENS, OVERLAP_TOKENS};
pub use parsers::{parse_file, parse_file_with_backends, OcrBackend, ParseError, PdfBackend};
pub use scanner::{parse_files_parallel, scan_folder, ScannedFile, ScanResult, MAX_FILE_BYTES};
pub use thai::{thai_echoes, ECHO_MIN};
pub use types::{FileKind, Location, ParsedDoc, Unit, SUPPORTED_EXTENSIONS};
