//! Dynamic ONNX Runtime inference (`ort` with `load-dynamic`) and zero-download
//! deterministic `HashEmbedder` fallback for Tamra 2.0.

pub mod error;
pub mod hash_embedder;
pub mod onnx;
pub mod traits;

pub use error::AiError;
pub use hash_embedder::{cosine_similarity, HashEmbedder, HASH_EMBEDDER_ID};
pub use onnx::{
    bounded_intra_op_threads, OnnxEmbedder, OnnxOcrEngine, OnnxReranker, BGE_M3_MODEL_ID,
};
pub use traits::{Embedder, OcrEngine, OcrPageOutput, Reranker};
