use serde::{Deserialize, Serialize};

use crate::error::AiError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OcrPageOutput {
    pub text: String,
    /// 4 little-endian f32 coordinates `(x0, y0, x1, y1)` per Unicode char of `text`.
    pub boxes: Vec<u8>,
}

pub trait Embedder: Send + Sync {
    fn model_id(&self) -> &str;
    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, AiError>;
}

pub trait Reranker: Send + Sync {
    fn score(&self, query: &str, passages: &[String]) -> Result<Vec<f32>, AiError>;
}

pub trait OcrEngine: Send + Sync {
    fn read_rgb(&self, width: u32, height: u32, rgb: &[u8]) -> Result<OcrPageOutput, AiError>;
}
