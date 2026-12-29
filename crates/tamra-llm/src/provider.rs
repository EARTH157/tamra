use std::pin::Pin;

use async_trait::async_trait;
use futures_util::Stream;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum LlmError {
    #[error("provider configuration error: {0}")]
    Config(String),
    #[error("network error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("upstream API error ({status}): {body}")]
    Upstream { status: u16, body: String },
    #[error("stream decode error: {0}")]
    Decode(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageRole {
    System,
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: MessageRole,
    pub content: String,
}

#[derive(Debug, Clone, Default)]
pub struct GenerateOptions {
    pub max_tokens: u32,
    pub think: bool,
    pub temperature: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StreamEvent {
    Thinking(String),
    Delta(String),
    Usage {
        prompt_tokens: Option<u32>,
        completion_tokens: Option<u32>,
        tokens_per_sec: Option<f32>,
    },
    Done,
}

pub type TokenStream = Pin<Box<dyn Stream<Item = Result<StreamEvent, LlmError>> + Send>>;

#[async_trait]
pub trait LlmProvider: Send + Sync {
    fn kind(&self) -> &'static str;
    fn model(&self) -> &str;
    fn context_window(&self) -> u32;
    fn supports_thinking(&self) -> bool;
    async fn generate(
        &self,
        messages: &[ChatMessage],
        options: &GenerateOptions,
    ) -> Result<TokenStream, LlmError>;
}

/// Convert an arbitrary HTTP byte stream into SSE `data:` payloads line by line.
pub fn extract_sse_data_lines(buffer: &mut String, chunk: &str) -> Vec<String> {
    buffer.push_str(chunk);
    let mut payloads = Vec::new();
    while let Some(pos) = buffer.find('\n') {
        let line = buffer[..pos].trim_end_matches('\r').to_string();
        buffer.drain(..=pos);
        if let Some(rest) = line.strip_prefix("data:") {
            payloads.push(rest.trim().to_string());
        }
    }
    payloads
}
