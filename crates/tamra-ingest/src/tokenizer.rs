//! HuggingFace `tokenizer.json` wrapper producing exact UTF-8 byte offsets for `bge-m3` chunking.

use std::path::Path;

use tokenizers::Tokenizer;

use crate::parsers::ParseError;

pub struct BgeTokenizer {
    inner: Tokenizer,
}

impl BgeTokenizer {
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, ParseError> {
        let mut inner = Tokenizer::from_file(path.as_ref())
            .map_err(|e| ParseError::Invalid(format!("failed to load tokenizer: {e}")))?;
        let _ = inner.with_truncation(None);
        inner.with_padding(None);
        Ok(Self { inner })
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ParseError> {
        let mut inner = Tokenizer::from_bytes(bytes)
            .map_err(|e| ParseError::Invalid(format!("failed to parse tokenizer JSON: {e}")))?;
        let _ = inner.with_truncation(None);
        inner.with_padding(None);
        Ok(Self { inner })
    }

    /// Return UTF-8 byte `(start, end)` spans for every token without special tokens.
    pub fn token_spans(&self, text: &str) -> Vec<(usize, usize)> {
        let Ok(encoding) = self.inner.encode(text, false) else {
            return Vec::new();
        };
        encoding
            .get_offsets()
            .iter()
            .copied()
            .filter(|&(start, end)| end > start && end <= text.len())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunker::chunk_document;
    use crate::types::{FileKind, ParsedDoc, Unit};

    #[test]
    fn minimal_wordlevel_tokenizer_feeds_chunker_with_exact_offsets() {
        let json = r#"{
          "version": "1.0",
          "truncation": null,
          "padding": null,
          "added_tokens": [],
          "normalizer": null,
          "pre_tokenizer": {"type": "Whitespace"},
          "post_processor": null,
          "decoder": null,
          "model": {
            "type": "WordLevel",
            "vocab": {
              "[UNK]": 0,
              "hello": 1,
              "world": 2,
              "tamra": 3,
              "test": 4
            },
            "unk_token": "[UNK]"
          }
        }"#;
        let tok = BgeTokenizer::from_bytes(json.as_bytes()).unwrap();
        let spans = tok.token_spans("hello world tamra test");
        assert_eq!(spans.len(), 4);
        assert_eq!(&"hello world tamra test"[spans[0].0..spans[0].1], "hello");
        assert_eq!(&"hello world tamra test"[spans[3].0..spans[3].1], "test");

        let doc = ParsedDoc {
            kind: FileKind::Text,
            units: vec![Unit {
                text: "hello world tamra test".into(),
                line: 1,
                ..Default::default()
            }],
            page_count: Some(1),
            note: None,
            ocr_pages: Vec::new(),
        };
        let chunks = chunk_document(&doc, |s| tok.token_spans(s), 2, 1);
        assert!(chunks.len() >= 2);
        assert_eq!(chunks[0].text, "hello world");
    }
}
