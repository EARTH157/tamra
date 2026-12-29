//! Anthropic Messages API streaming provider with conditional extended thinking.
//!
//! Fixes the v1 bug where `thinking: adaptive` + `+2048` headroom were sent unconditionally.

use async_trait::async_trait;
use futures_util::StreamExt;
use serde_json::{json, Value};

use crate::provider::{
    extract_sse_data_lines, ChatMessage, GenerateOptions, LlmError, LlmProvider, MessageRole,
    StreamEvent, TokenStream,
};

pub const ANTHROPIC_VERSION: &str = "2023-06-01";
const THINKING_BUDGET_TOKENS: u32 = 2048;

pub struct AnthropicProvider {
    client: reqwest::Client,
    base_url: String,
    api_key: String,
    model: String,
    context_window: u32,
    supports_thinking: bool,
}

impl AnthropicProvider {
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
        let mut system_parts = Vec::new();
        let mut api_msgs = Vec::new();
        for msg in messages {
            match msg.role {
                MessageRole::System => system_parts.push(msg.content.as_str()),
                MessageRole::User => api_msgs.push(json!({"role": "user", "content": msg.content})),
                MessageRole::Assistant => {
                    api_msgs.push(json!({"role": "assistant", "content": msg.content}))
                }
            }
        }
        let max_base = if options.max_tokens == 0 {
            1024
        } else {
            options.max_tokens
        };
        let enable_thinking = options.think && self.supports_thinking;
        let max_tokens = if enable_thinking {
            max_base + THINKING_BUDGET_TOKENS
        } else {
            max_base
        };

        let mut body = json!({
            "model": self.model,
            "max_tokens": max_tokens,
            "stream": true,
            "messages": api_msgs,
        });
        if !system_parts.is_empty() {
            body["system"] = Value::String(system_parts.join("\n\n"));
        }
        if enable_thinking {
            body["thinking"] = json!({
                "type": "enabled",
                "budget_tokens": THINKING_BUDGET_TOKENS,
            });
        } else if let Some(temp) = options.temperature {
            body["temperature"] = json!(temp);
        }
        body
    }

    /// Parse one SSE `data:` JSON payload into zero or more `StreamEvent` items.
    pub fn parse_sse_payload(data: &str) -> Result<Vec<StreamEvent>, LlmError> {
        if data.is_empty() || data == "[DONE]" {
            return Ok(Vec::new());
        }
        let v: Value =
            serde_json::from_str(data).map_err(|e| LlmError::Decode(format!("anthropic: {e}")))?;
        let event_type = v.get("type").and_then(Value::as_str).unwrap_or("");
        match event_type {
            "content_block_delta" => {
                let delta = &v["delta"];
                match delta.get("type").and_then(Value::as_str) {
                    Some("text_delta") => {
                        let text = delta.get("text").and_then(Value::as_str).unwrap_or("");
                        Ok(if text.is_empty() {
                            Vec::new()
                        } else {
                            vec![StreamEvent::Delta(text.to_string())]
                        })
                    }
                    Some("thinking_delta") => {
                        let thinking = delta.get("thinking").and_then(Value::as_str).unwrap_or("");
                        Ok(if thinking.is_empty() {
                            Vec::new()
                        } else {
                            vec![StreamEvent::Thinking(thinking.to_string())]
                        })
                    }
                    _ => Ok(Vec::new()),
                }
            }
            "message_delta" => {
                let completion = v
                    .pointer("/usage/output_tokens")
                    .and_then(Value::as_u64)
                    .map(|n| n as u32);
                Ok(if completion.is_some() {
                    vec![StreamEvent::Usage {
                        prompt_tokens: None,
                        completion_tokens: completion,
                        tokens_per_sec: None,
                    }]
                } else {
                    Vec::new()
                })
            }
            "message_stop" => Ok(vec![StreamEvent::Done]),
            "error" => {
                let msg = v
                    .pointer("/error/message")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown error");
                Err(LlmError::Upstream {
                    status: 500,
                    body: msg.to_string(),
                })
            }
            _ => Ok(Vec::new()),
        }
    }
}

#[async_trait]
impl LlmProvider for AnthropicProvider {
    fn kind(&self) -> &'static str {
        "anthropic"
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
        if self.api_key.trim().is_empty() {
            return Err(LlmError::Config("missing Anthropic API key".into()));
        }
        let url = format!("{}/v1/messages", self.base_url);
        let resp = self
            .client
            .post(url)
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", ANTHROPIC_VERSION)
            .json(&self.build_body(messages, options))
            .send()
            .await?;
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
                                match AnthropicProvider::parse_sse_payload(&line) {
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
    fn conditional_thinking_only_sent_when_requested_and_supported() {
        let p = AnthropicProvider::new("https://api.anthropic.com", "k", "claude-sonnet-4-6", 200_000, true);
        let msgs = vec![ChatMessage {
            role: MessageRole::User,
            content: "Hi".into(),
        }];
        let off = p.build_body(&msgs, &GenerateOptions { max_tokens: 1024, think: false, temperature: None });
        assert!(off.get("thinking").is_none());
        assert_eq!(off["max_tokens"], 1024);

        let on = p.build_body(&msgs, &GenerateOptions { max_tokens: 1024, think: true, temperature: None });
        assert_eq!(on["thinking"]["type"], "enabled");
        assert_eq!(on["max_tokens"], 1024 + THINKING_BUDGET_TOKENS);

        let events = AnthropicProvider::parse_sse_payload(
            r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"สวัสดี"}}"#,
        )
        .unwrap();
        assert_eq!(events, vec![StreamEvent::Delta("สวัสดี".into())]);
    }
}
