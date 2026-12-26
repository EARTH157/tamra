use thiserror::Error;

#[derive(Debug, Error)]
pub enum AiError {
    #[error("ONNX runtime unavailable: {0}")]
    RuntimeUnavailable(String),
    #[error("model file missing: {0}")]
    ModelMissing(String),
    #[error("inference failed: {0}")]
    Inference(String),
    #[error("tokenizer error: {0}")]
    Tokenizer(String),
}
