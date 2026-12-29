//! OpenAI-compatible streaming provider (OpenAI, OpenRouter, Ollama, LM Studio, llama-server).

use async_trait::async_trait;
use futures_util::StreamExt;
use serde_json::{json, Value};

use crate::provider::{
    extract_sse_data_lines, ChatMessage, GenerateOptions, LlmError, LlmProvider, MessageRole,
    StreamEvent, TokenStream,
};

pub struct OpenAiCompatProvider {
    client: reqwest::Client,
    base_url: String,
    api_key: String,
    model: String,
    context_window: u32,
    supports_thinking: bool,
}

impl OpenAiCompatProvider {
    pub fn new(
        base_url: impl Into<String>,
        api_key: impl Into<String>,
        model: impl Into<String>,
        context_window: u32,
        supports_thinking: bool,
    ) -> Self {
        Self {
            client: reqwest::Client::new(),
            base_url: base_url.into().trim_end_matches('/').to_string(),
            api_key: api_key.into(),
            model: model.into(),
            context_window,
            supports_thinking,
        }
    }

    pub fn build_body(&self, messages: &[ChatMessage], options: &GenerateOptions) -> Value {
        let msgs: Vec<Value> = messages
            .iter()
            .map(|m| {
                let role = match m.role {
                    MessageRole::System => "system",
                    MessageRole::User => "user",
                    MessageRole::Assistant => "assistant",
                };
                json!({"role": role, "content": m.content})
            })
            .collect();
        let mut body = json!({
            "model": self.model,
            "messages": msgs,
            "stream": true,
            "stream_options": {"include_usage": true},
            "max_tokens": if options.max_tokens == 0 { 1024 } else { options.max_tokens },
        });
        if let Some(temp) = options.temperature {
            body["temperature"] = json!(temp);
        }
        body
    }

    pub fn parse_sse_payload(data: &str) -> Result<Vec<StreamEvent>, LlmError> {
        if data.is_empty() {
            return Ok(Vec::new());
        }
        if data == "[DONE]" {
            return Ok(vec![StreamEvent::Done]);
        }
        let v: Value =
            serde_json::from_str(data).map_err(|e| LlmError::Decode(format!("openai: {e}")))?;
        let mut events = Vec::new();
        if let Some(delta) = v.pointer("/choices/0/delta") {
            if let Some(reasoning) = delta
                .get("reasoning_content")
                .or_else(|| delta.get("reasoning"))
                .and_then(Value::as_str)
            {
                if !reasoning.is_empty() {
                    events.push(StreamEvent::Thinking(reasoning.to_string()));
                }
            }
            if let Some(content) = delta.get("content").and_then(Value::as_str) {
                if !content.is_empty() {
                    events.push(StreamEvent::Delta(content.to_string()));
                }
            }
        }
        if let Some(usage) = v.get("usage") {
            if usage.is_object() {
                events.push(StreamEvent::Usage {
                    prompt_tokens: usage
                        .get("prompt_tokens")
                        .and_then(Value::as_u64)
                        .map(|n| n as u32),
                    completion_tokens: usage
                        .get("completion_tokens")
                        .and_then(Value::as_u64)
                        .map(|n| n as u32),
                    tokens_per_sec: v
                        .pointer("/timings/predicted_per_second")
                        .and_then(Value::as_f64)
                        .map(|n| n as f32),
                });
            }
        }
        Ok(events)
    }
}

#[async_trait]
impl LlmProvider for OpenAiCompatProvider {
    fn kind(&self) -> &'static str {
        "openai"
    }

    fn model(&self) -> &str {
        &self.model
    }

    fn context_window(&self) -> u32 {
        self.context_window
    }

    fn supports_thinking(&self) -> bool {
        self.supports_thinking
    }

    async fn generate(
        &self,
        messages: &[ChatMessage],
        options: &GenerateOptions,
    ) -> Result<TokenStream, LlmError> {
        let endpoint = if self.base_url.ends_with("/v1") {
            format!("{}/chat/completions", self.base_url)
        } else {
            format!("{}/v1/chat/completions", self.base_url)
        };
        let mut req = self.client.post(endpoint).json(&self.build_body(messages, options));
        if !self.api_key.trim().is_empty() {
            req = req.bearer_auth(&self.api_key);
        }
        let resp = req.send().await?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(LlmError::Upstream {
                status: status.as_u16(),
                body,
            });
        }
        let byte_stream = resp.bytes_stream();
        let stream = futures_util::stream::unfold(
            (byte_stream, String::new(), std::collections::VecDeque::new()),
            |(mut bs, mut buf, mut pending)| async move {
                loop {
                    if let Some(evt) = pending.pop_front() {
                        return Some((evt, (bs, buf, pending)));
                    }
                    match bs.next().await {
                        Some(Ok(bytes)) => {
                            let text = String::from_utf8_lossy(&bytes);
                            for line in extract_sse_data_lines(&mut buf, &text) {
                                match OpenAiCompatProvider::parse_sse_payload(&line) {
                                    Ok(events) => pending.extend(events.into_iter().map(Ok)),
                                    Err(err) => pending.push_back(Err(err)),
                                }
                            }
                        }
                        Some(Err(err)) => return Some((Err(LlmError::Http(err)), (bs, buf, pending))),
                        None => return None,
                    }
                }
            },
        );
        Ok(Box::pin(stream))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_openai_delta_reasoning_and_usage() {
        let ev1 = OpenAiCompatProvider::parse_sse_payload(
            r#"{"choices":[{"delta":{"reasoning_content":"Checking clause 8","content":"Fee is 0.5%"}}]}"#,
        )
        .unwrap();
        assert_eq!(
            ev1,
            vec![
                StreamEvent::Thinking("Checking clause 8".into()),
                StreamEvent::Delta("Fee is 0.5%".into())
            ]
        );
        let ev2 = OpenAiCompatProvider::parse_sse_payload(
            r#"{"choices":[],"usage":{"prompt_tokens":120,"completion_tokens":40},"timings":{"predicted_per_second":65.5}}"#,
        )
        .unwrap();
        assert_eq!(
            ev2,
            vec![StreamEvent::Usage {
                prompt_tokens: Some(120),
                completion_tokens: Some(40),
                tokens_per_sec: Some(65.5),
            }]
        );
        assert_eq!(
            OpenAiCompatProvider::parse_sse_payload("[DONE]").unwrap(),
            vec![StreamEvent::Done]
        );
    }
}
