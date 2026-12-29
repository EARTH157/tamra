//! Google Gemini streaming provider (`streamGenerateContent?alt=sse`).

use async_trait::async_trait;
use futures_util::StreamExt;
use serde_json::{json, Value};

use crate::provider::{
    extract_sse_data_lines, ChatMessage, GenerateOptions, LlmError, LlmProvider, MessageRole,
    StreamEvent, TokenStream,
};

pub struct GeminiProvider {
    client: reqwest::Client,
    base_url: String,
    api_key: String,
    model: String,
    context_window: u32,
    supports_thinking: bool,
}

impl GeminiProvider {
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
        let mut contents = Vec::new();
        for msg in messages {
            match msg.role {
                MessageRole::System => system_parts.push(msg.content.as_str()),
                MessageRole::User => {
                    contents.push(json!({"role": "user", "parts": [{"text": msg.content}]}))
                }
                MessageRole::Assistant => {
                    contents.push(json!({"role": "model", "parts": [{"text": msg.content}]}))
                }
            }
        }
        let mut gen_cfg = json!({
            "maxOutputTokens": if options.max_tokens == 0 { 1024 } else { options.max_tokens },
        });
        if let Some(temp) = options.temperature {
            gen_cfg["temperature"] = json!(temp);
        }
        if options.think && self.supports_thinking {
            gen_cfg["thinkingConfig"] = json!({"includeThoughts": true});
        }
        let mut body = json!({
            "contents": contents,
            "generationConfig": gen_cfg,
        });
        if !system_parts.is_empty() {
            body["systemInstruction"] = json!({
                "parts": [{"text": system_parts.join("\n\n")}]
            });
        }
        body
    }

    pub fn parse_sse_payload(data: &str) -> Result<Vec<StreamEvent>, LlmError> {
        if data.is_empty() || data == "[DONE]" {
            return Ok(Vec::new());
        }
        let v: Value =
            serde_json::from_str(data).map_err(|e| LlmError::Decode(format!("gemini: {e}")))?;
        let mut events = Vec::new();
        if let Some(parts) = v
            .pointer("/candidates/0/content/parts")
            .and_then(Value::as_array)
        {
            for part in parts {
                let text = part.get("text").and_then(Value::as_str).unwrap_or("");
                if text.is_empty() {
                    continue;
                }
                let is_thought = part.get("thought").and_then(Value::as_bool).unwrap_or(false);
                if is_thought {
                    events.push(StreamEvent::Thinking(text.to_string()));
                } else {
                    events.push(StreamEvent::Delta(text.to_string()));
                }
            }
        }
        if let Some(meta) = v.get("usageMetadata") {
            events.push(StreamEvent::Usage {
                prompt_tokens: meta
                    .get("promptTokenCount")
                    .and_then(Value::as_u64)
                    .map(|n| n as u32),
                completion_tokens: meta
                    .get("candidatesTokenCount")
                    .and_then(Value::as_u64)
                    .map(|n| n as u32),
                tokens_per_sec: None,
            });
        }
        Ok(events)
    }
}

#[async_trait]
impl LlmProvider for GeminiProvider {
    fn kind(&self) -> &'static str {
        "gemini"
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
            return Err(LlmError::Config("missing Gemini API key".into()));
        }
        let url = format!(
            "{}/v1beta/models/{}:streamGenerateContent?alt=sse",
            self.base_url, self.model
        );
        let resp = self
            .client
            .post(url)
            .header("x-goog-api-key", &self.api_key)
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
                                match GeminiProvider::parse_sse_payload(&line) {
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
    fn parses_gemini_thought_text_and_usage() {
        let ev = GeminiProvider::parse_sse_payload(
            r#"{
              "candidates": [{"content": {"parts": [
                {"thought": true, "text": "Compare clauses"},
                {"text": "Clause 12 applies [2]."}
              ]}}],
              "usageMetadata": {"promptTokenCount": 88, "candidatesTokenCount": 14}
            }"#,
        )
        .unwrap();
        assert_eq!(
            ev,
            vec![
                StreamEvent::Thinking("Compare clauses".into()),
                StreamEvent::Delta("Clause 12 applies [2].".into()),
                StreamEvent::Usage {
                    prompt_tokens: Some(88),
                    completion_tokens: Some(14),
                    tokens_per_sec: None,
                }
            ]
        );
    }
}
