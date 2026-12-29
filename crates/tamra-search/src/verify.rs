//! Stage-2 LLM-backed factual verification prompts and resilient JSON parsers.
//!
//! Powers `Check My Draft` and `Compare / Contradiction Detection` using whichever local
//! or cloud LLM the user already selected (no extra NLI model download required).

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum VerifyError {
    #[error("could not extract JSON payload from model output")]
    MissingJson,
    #[error("failed to parse verification JSON: {0}")]
    InvalidJson(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaimVerdict {
    Supported,
    Partial,
    Contradicted,
    NotInSources,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceSnippet {
    pub n: i64,
    pub file: String,
    pub label: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftClaimVerdict {
    pub sentence: String,
    pub verdict: ClaimVerdict,
    #[serde(default)]
    pub cited_sources: Vec<i64>,
    #[serde(default)]
    pub explanation: String,
    #[serde(default)]
    pub quote: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContradictionReport {
    pub topic: String,
    pub source_a: i64,
    pub source_b: i64,
    pub summary: String,
    /// `"high" | "medium" | "low"`
    #[serde(default = "default_severity")]
    pub severity: String,
}

fn default_severity() -> String {
    "medium".to_string()
}

/// Build the strict JSON verification prompt for `Check My Draft`.
pub fn build_draft_check_prompt(
    draft_sentences: &[String],
    sources: &[SourceSnippet],
    language_name: &str,
) -> String {
    let formatted_sources = sources
        .iter()
        .map(|s| format!("[{}] ({} · {})\n{}", s.n, s.file, s.label, s.text))
        .collect::<Vec<_>>()
        .join("\n\n");
    let formatted_claims = draft_sentences
        .iter()
        .enumerate()
        .map(|(i, c)| format!("{}. {c}", i + 1))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "You are a strict fact-checking verifier for legal, medical, financial, and research documents.
Compare EACH numbered draft sentence strictly against the numbered sources below.
Pay special attention to numbers, dates, deadlines, exceptions, and negations.

Output ONLY a JSON array (no prose before or after) where every item has this exact schema:
{{\"sentence\": string, \"verdict\": \"supported\" | \"partial\" | \"contradicted\" | \"not_in_sources\", \"cited_sources\": [number], \"explanation\": string, \"quote\": string | null}}

Write each \"explanation\" concisely in {language_name}.

Sources:
{formatted_sources}

Draft sentences:
{formatted_claims}"
    )
}

/// Build the strict JSON prompt for `Compare / Contradiction Detection`.
pub fn build_contradiction_prompt(sources: &[SourceSnippet], language_name: &str) -> String {
    let formatted_sources = sources
        .iter()
        .map(|s| format!("[{}] ({} · {})\n{}", s.n, s.file, s.label, s.text))
        .collect::<Vec<_>>()
        .join("\n\n");
    format!(
        "Compare the numbered source passages below and identify any direct factual contradictions \
(conflicting numbers, deadlines, obligations, thresholds, dosages, or opposing clauses).
Do NOT invent conflicts where sources discuss different topics.

Output ONLY a JSON array (empty [] if none) with this exact schema:
{{\"topic\": string, \"source_a\": number, \"source_b\": number, \"summary\": string, \"severity\": \"high\" | \"medium\" | \"low\"}}

Write \"topic\" and \"summary\" concisely in {language_name}.

Sources:
{formatted_sources}"
    )
}

/// Extract a JSON array from raw or markdown-fenced model output.
fn extract_json_array(raw: &str) -> Result<&str, VerifyError> {
    let trimmed = raw.trim();
    let candidate = if let Some(start) = trimmed.find("```") {
        let after_fence = &trimmed[start + 3..];
        let body = after_fence
            .strip_prefix("json")
            .or_else(|| after_fence.strip_prefix("JSON"))
            .unwrap_or(after_fence);
        match body.find("```") {
            Some(end) => body[..end].trim(),
            None => body.trim(),
        }
    } else {
        trimmed
    };
    let open = candidate.find('[').ok_or(VerifyError::MissingJson)?;
    let close = candidate.rfind(']').ok_or(VerifyError::MissingJson)?;
    if close < open {
        return Err(VerifyError::MissingJson);
    }
    Ok(&candidate[open..=close])
}

pub fn parse_draft_verdicts(raw: &str) -> Result<Vec<DraftClaimVerdict>, VerifyError> {
    let slice = extract_json_array(raw)?;
    Ok(serde_json::from_str(slice)?)
}

pub fn parse_contradictions(raw: &str) -> Result<Vec<ContradictionReport>, VerifyError> {
    let slice = extract_json_array(raw)?;
    Ok(serde_json::from_str(slice)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fenced_draft_verdicts_and_contradictions() {
        let fenced = r#"Here is the result:
```json
[
  {
    "sentence": "ผู้เช่าชำระภายใน 15 วัน",
    "verdict": "contradicted",
    "cited_sources": [1],
    "explanation": "สัญญาข้อ 8 กำหนดให้ชำระภายใน 30 วัน",
    "quote": "ชำระภายใน 30 วัน"
  }
]
```"#;
        let verdicts = parse_draft_verdicts(fenced).unwrap();
        assert_eq!(verdicts.len(), 1);
        assert_eq!(verdicts[0].verdict, ClaimVerdict::Contradicted);
        assert_eq!(verdicts[0].cited_sources, vec![1]);

        let conflicts_raw = r#"[
          {"topic": "Notice period", "source_a": 1, "source_b": 2, "summary": "30 vs 60 days", "severity": "high"}
        ]"#;
        let conflicts = parse_contradictions(conflicts_raw).unwrap();
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].severity, "high");
    }
}
