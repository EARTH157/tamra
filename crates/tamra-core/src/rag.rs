//! Full RAG answering, Stage-1 attribution + number mismatch guard, Stage-2 `Check My Draft`
//! & `Compare / Contradictions`, and cloud provider resolution from presets + `SecretStore`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tamra_ai::{Embedder, Reranker};
use tamra_llm::{
    find_preset, AnthropicProvider, ChatMessage, GeminiProvider, GenerateOptions, LlmProvider,
    MessageRole, OpenAiCompatProvider, ProviderKind, StreamEvent,
};
use tamra_search::{
    best_similarity, build_contradiction_prompt, build_draft_check_prompt,
    detect_number_mismatches, fts_query, hybrid_search, parse_contradictions,
    parse_draft_verdicts, query_text, score_window, trigrams, AttributionMatch, AttributionStatus,
    ContradictionReport, DraftClaimVerdict, SourceSnippet, CANDIDATES, MAX_FTS_TERMS,
    PARTIAL_THRESHOLD, STRONG_THRESHOLD,
};
use tamra_store::{ChunkRecord, SourceRecord, Store};
use tokio::sync::mpsc;

use crate::error::{ErrorCode, TamraError};
use crate::secrets::SecretStore;
use crate::settings::Settings;

pub const DEFAULT_MIN_SIMILARITY: f64 = 0.43;
pub const AUTO_CITE_MIN_OVERLAP: f64 = 0.50;
const RERANK_CANDIDATES: usize = 10;

pub fn detect_language(text: &str) -> &'static str {
    let thai = text
        .chars()
        .filter(|&c| matches!(c, '\u{0E00}'..='\u{0E7F}'))
        .count();
    let cjk = text
        .chars()
        .filter(|&c| matches!(c, '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}'))
        .count();
    let latin = text
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|w| !w.is_empty())
        .count();
    if thai >= cjk && thai >= latin && thai > 0 {
        "th"
    } else if cjk >= latin && cjk > 0 {
        "zh"
    } else {
        "en"
    }
}

fn language_name(code: &str) -> &'static str {
    match code {
        "th" => "Thai",
        "zh" => "Chinese",
        _ => "English",
    }
}

fn not_found_text(code: &str) -> &'static str {
    match code {
        "th" => "ไม่พบข้อมูลนี้ในเอกสาร",
        "zh" => "文档中未找到相关信息。",
        _ => "Not found in the documents.",
    }
}

pub fn format_location_label(loc: &Value) -> String {
    let kind = loc.get("kind").and_then(Value::as_str).unwrap_or("");
    match kind {
        "pdf" => {
            let s = loc.get("page_start").and_then(Value::as_u64).unwrap_or(1);
            let e = loc.get("page_end").and_then(Value::as_u64).unwrap_or(s);
            let pages = if s == e {
                format!("p. {s}")
            } else {
                format!("pp. {s}-{e}")
            };
            if loc.get("ocr").and_then(Value::as_bool).unwrap_or(false) {
                format!("{pages} · OCR")
            } else {
                pages
            }
        }
        "docx" => {
            let s = loc.get("paragraph_start").and_then(Value::as_u64).unwrap_or(0) + 1;
            let e = loc.get("paragraph_end").and_then(Value::as_u64).unwrap_or(s - 1) + 1;
            let paras = if s == e {
                format!("para. {s}")
            } else {
                format!("paras. {s}-{e}")
            };
            let heading = loc
                .get("heading_path")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(" > ")
                })
                .unwrap_or_default();
            if heading.is_empty() {
                paras
            } else {
                format!("{heading}, {paras}")
            }
        }
        "xlsx" => {
            let sheet = loc.get("sheet").and_then(Value::as_str).unwrap_or("Sheet");
            let s = loc.get("row_start").and_then(Value::as_u64).unwrap_or(1);
            let e = loc.get("row_end").and_then(Value::as_u64).unwrap_or(s);
            if s == e {
                format!("{sheet}, row {s}")
            } else {
                format!("{sheet}, rows {s}-{e}")
            }
        }
        "pptx" => {
            let s = loc.get("slide_start").and_then(Value::as_u64).unwrap_or(1);
            let e = loc.get("slide_end").and_then(Value::as_u64).unwrap_or(s);
            if s == e {
                format!("slide {s}")
            } else {
                format!("slides {s}-{e}")
            }
        }
        "text" => {
            let s = loc.get("line_start").and_then(Value::as_u64).unwrap_or(1);
            let e = loc.get("line_end").and_then(Value::as_u64).unwrap_or(s);
            if s == e {
                format!("line {s}")
            } else {
                format!("lines {s}-{e}")
            }
        }
        _ => String::new(),
    }
}

fn auto_citation(answer: &str, sources: &[SourceRecord]) -> Option<i64> {
    if sources.is_empty() || answer.contains('[') && answer.contains(']') {
        return None;
    }
    let ans_grams: HashSet<String> = trigrams(answer).into_iter().collect();
    if ans_grams.is_empty() {
        return None;
    }
    let mut best: Option<(i64, f64)> = None;
    for src in sources {
        let src_grams: HashSet<String> = trigrams(&src.text).into_iter().collect();
        let score = ans_grams.intersection(&src_grams).count() as f64 / ans_grams.len() as f64;
        if best.is_none_or(|(_, s)| score > s) {
            best = Some((src.n, score));
        }
    }
    best.filter(|&(_, s)| s >= AUTO_CITE_MIN_OVERLAP)
        .map(|(n, _)| n)
}

pub fn split_sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        cur.push(ch);
        if matches!(ch, '.' | '!' | '?' | '。' | '！' | '？' | '\n') {
            let trimmed = cur.trim();
            if !trimmed.is_empty() {
                out.push(trimmed.to_string());
            }
            cur.clear();
        }
    }
    let tail = cur.trim();
    if !tail.is_empty() {
        out.push(tail.to_string());
    }
    out
}

fn chunk_to_source(n: i64, chunk: &ChunkRecord) -> SourceRecord {
    SourceRecord {
        n,
        chunk_id: Some(chunk.id),
        file_id: Some(chunk.file_id),
        rel_path: chunk.rel_path.clone(),
        text: chunk.text.clone(),
        location: chunk.location.clone(),
        file_hash: chunk.file_hash.clone(),
    }
}

fn source_to_snippet(src: &SourceRecord) -> SourceSnippet {
    SourceSnippet {
        n: src.n,
        file: src.rel_path.clone(),
        label: format_location_label(&src.location),
        text: src.text.clone(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AnswerStreamEvent {
    Sources {
        sources: Vec<SourceRecord>,
    },
    Thinking {
        text: String,
    },
    Delta {
        text: String,
    },
    Usage {
        prompt_tokens: Option<u32>,
        completion_tokens: Option<u32>,
        tokens_per_sec: Option<f32>,
    },
    Done {
        message_id: i64,
        content: String,
        sources: Vec<SourceRecord>,
    },
    Error {
        code: ErrorCode,
        detail: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DraftVerdictWithWarnings {
    #[serde(flatten)]
    pub verdict: DraftClaimVerdict,
    pub number_warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DraftCheckResult {
    pub verdicts: Vec<DraftVerdictWithWarnings>,
    pub sources: Vec<SourceRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompareResult {
    pub contradictions: Vec<ContradictionReport>,
    pub sources: Vec<SourceRecord>,
}

/// Resolve an async `LlmProvider` for the user's selected cloud/local-server preset.
/// Secrets are fetched strictly from `SecretStore` and never logged or returned.
pub fn resolve_cloud_provider(
    settings: &Settings,
    secrets: &dyn SecretStore,
) -> Result<Arc<dyn LlmProvider>, TamraError> {
    let preset = find_preset(&settings.api_preset)
        .or_else(|| find_preset(&settings.api_provider))
        .ok_or_else(|| {
            TamraError::with_detail(ErrorCode::InvalidSettings, "unknown API preset")
        })?;
    let key = secrets.get(&preset.id)?.unwrap_or_default();
    if preset.requires_api_key && key.trim().is_empty() {
        return Err(TamraError::with_detail(
            ErrorCode::ApiKeyMissing,
            format!("missing API key for {}", preset.id),
        ));
    }
    let base_url = if settings.api_base_url.trim().is_empty() {
        preset.base_url.clone()
    } else {
        settings.api_base_url.clone()
    };
    let model = if settings.api_model.trim().is_empty() {
        preset
            .models
            .iter()
            .find(|m| m.recommended)
            .or_else(|| preset.models.first())
            .map(|m| m.id.clone())
            .unwrap_or_default()
    } else {
        settings.api_model.clone()
    };
    let model_meta = preset.models.iter().find(|m| m.id == model);
    let context_window = model_meta.map(|m| m.context_window).unwrap_or(128_000);
    let supports_thinking = model_meta.map(|m| m.supports_thinking).unwrap_or(false);

    match preset.kind {
        ProviderKind::Anthropic => Ok(Arc::new(AnthropicProvider::new(
            base_url,
            key,
            model,
            context_window,
            supports_thinking,
        ))),
        ProviderKind::Gemini => Ok(Arc::new(GeminiProvider::new(
            base_url,
            key,
            model,
            context_window,
            supports_thinking,
        ))),
        ProviderKind::OpenaiCompat => Ok(Arc::new(OpenAiCompatProvider::new(
            base_url,
            key,
            model,
            context_window,
            supports_thinking,
        ))),
    }
}

pub struct AnswerService {
    store: Arc<Store>,
    embedder: Arc<dyn Embedder>,
    reranker: Option<Arc<dyn Reranker>>,
    pub min_similarity: f64,
}

impl AnswerService {
    pub fn new(
        store: Arc<Store>,
        embedder: Arc<dyn Embedder>,
        reranker: Option<Arc<dyn Reranker>>,
    ) -> Self {
        Self {
            store,
            embedder,
            reranker,
            min_similarity: DEFAULT_MIN_SIMILARITY,
        }
    }

    pub fn retrieve_sources(
        &self,
        collection_ids: &[i64],
        file_ids_opt: Option<&[i64]>,
        query: &str,
        previous_question: Option<&str>,
        top_k: usize,
    ) -> Result<(Vec<SourceRecord>, f64), TamraError> {
        if collection_ids.is_empty() {
            return Ok((Vec::new(), 0.0));
        }
        let search_text = query_text(query, previous_question);
        let vecs = self
            .embedder
            .embed(std::slice::from_ref(&search_text))
            .map_err(|e| TamraError::with_detail(ErrorCode::ModelMissing, e.to_string()))?;
        let qvec = &vecs[0];
        let dense = self
            .store
            .search_dense(collection_ids, file_ids_opt, qvec, CANDIDATES)?;
        let keyword = match fts_query(&search_text, MAX_FTS_TERMS) {
            Some(expr) => self
                .store
                .search_keyword(collection_ids, file_ids_opt, &expr, CANDIDATES)?,
            None => Vec::new(),
        };
        let fused = hybrid_search(&dense, &keyword, RERANK_CANDIDATES.max(top_k));
        let top_sim = best_similarity(&fused);
        if fused.is_empty() {
            return Ok((Vec::new(), 0.0));
        }
        let mut chunk_ids: Vec<i64> = fused.iter().map(|h| h.chunk_id).collect();
        if let Some(reranker) = &self.reranker {
            let candidate_chunks = self.store.get_chunks(&chunk_ids)?;
            let passages: Vec<String> = candidate_chunks.iter().map(|c| c.text.clone()).collect();
            if let Ok(scores) = reranker.score(query, &passages) {
                let mut paired: Vec<(i64, f32)> = candidate_chunks
                    .into_iter()
                    .zip(scores)
                    .map(|(c, s)| (c.id, s))
                    .collect();
                paired.sort_by(|a, b| b.1.total_cmp(&a.1));
                chunk_ids = paired.into_iter().map(|(id, _)| id).collect();
            }
        }
        chunk_ids.truncate(top_k);
        let chunks = self.store.get_chunks(&chunk_ids)?;
        let sources = chunks
            .iter()
            .enumerate()
            .map(|(i, c)| chunk_to_source((i + 1) as i64, c))
            .collect();
        Ok((sources, top_sim))
    }

    /// Stream an answer (`"answer" | "search" | "chat"`), persisting user + assistant messages,
    /// reasoning traces, usage metrics, and source snapshots with `file_hash_at_answer`.
    pub async fn ask_stream(
        self: Arc<Self>,
        chat_id: i64,
        question: String,
        mode: String,
        think: bool,
        provider: Arc<dyn LlmProvider>,
    ) -> Result<mpsc::Receiver<AnswerStreamEvent>, TamraError> {
        let chats = self.store.list_chats()?;
        let chat = chats
            .into_iter()
            .find(|c| c.id == chat_id)
            .ok_or_else(|| TamraError::with_detail(ErrorCode::WorkspaceNotFound, "chat not found"))?;
        let history = self.store.get_chat_messages(chat_id)?;
        let prev_question = history
            .iter()
            .rev()
            .find(|m| m.role == "user")
            .map(|m| m.content.clone());
        let lang = detect_language(&question);

        let file_scope_opt: Option<&[i64]> = if chat.file_scope.is_empty() {
            None
        } else {
            Some(&chat.file_scope)
        };

        let (sources, best_sim) = if mode == "chat" {
            (Vec::new(), 1.0)
        } else {
            let top_k = if provider.kind() == "local" { 4 } else { 8 };
            self.retrieve_sources(
                &chat.scope,
                file_scope_opt,
                &question,
                prev_question.as_deref(),
                top_k,
            )?
        };

        // Persist the user message immediately before streaming the reply.
        self.store
            .add_message(chat_id, "user", &question, None, None, None, None, &[])?;

        let (tx, rx) = mpsc::channel(64);
        let store = Arc::clone(&self.store);
        let min_sim = self.min_similarity;

        tokio::spawn(async move {
            let _ = tx
                .send(AnswerStreamEvent::Sources {
                    sources: sources.clone(),
                })
                .await;

            // Search-only mode returns passages without invoking an LLM.
            if mode == "search" {
                let text = if sources.is_empty() {
                    not_found_text(lang).to_string()
                } else {
                    sources
                        .iter()
                        .map(|s| format!("[{}] {} — {}", s.n, s.rel_path, s.text))
                        .collect::<Vec<_>>()
                        .join("\n\n")
                };
                if let Ok(saved) = store.add_message(
                    chat_id,
                    "assistant",
                    &text,
                    Some("search"),
                    None,
                    None,
                    None,
                    &sources,
                ) {
                    let _ = tx
                        .send(AnswerStreamEvent::Delta { text: text.clone() })
                        .await;
                    let _ = tx
                        .send(AnswerStreamEvent::Done {
                            message_id: saved.id,
                            content: text,
                            sources,
                        })
                        .await;
                }
                return;
            }

            if mode == "answer" && (sources.is_empty() || best_sim < min_sim) {
                let nf = not_found_text(lang).to_string();
                if let Ok(saved) = store.add_message(
                    chat_id,
                    "assistant",
                    &nf,
                    Some(provider.kind()),
                    Some(provider.model()),
                    None,
                    None,
                    &[],
                ) {
                    let _ = tx
                        .send(AnswerStreamEvent::Delta { text: nf.clone() })
                        .await;
                    let _ = tx
                        .send(AnswerStreamEvent::Done {
                            message_id: saved.id,
                            content: nf,
                            sources: Vec::new(),
                        })
                        .await;
                }
                return;
            }

            let notes = chat
                .collection_id
                .and_then(|cid| store.get_collection(cid).ok().flatten())
                .map(|c| c.notes)
                .unwrap_or_default();

            let system_prompt = if mode == "chat" {
                let notes_block = if notes.is_empty() {
                    String::new()
                } else {
                    format!("\n\nUser notes:\n<notes>\n{notes}\n</notes>")
                };
                format!(
                    "You are a helpful assistant answering from general knowledge. Do not invent citations like [1]. Write in {}.{notes_block}",
                    language_name(lang)
                )
            } else {
                let formatted = sources
                    .iter()
                    .map(|s| {
                        format!(
                            "[{}] ({} · {})\n{}",
                            s.n,
                            s.rel_path,
                            format_location_label(&s.location),
                            s.text
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n\n");
                let notes_block = if notes.is_empty() {
                    String::new()
                } else {
                    format!("\n\nUser notes (context only, never cite):\n<notes>\n{notes}\n</notes>")
                };
                format!(
                    "Answer strictly using only the numbered sources below. Cite every factual sentence with [n]. Write the entire answer in {}.{notes_block}\n\nSources:\n\n{formatted}",
                    language_name(lang)
                )
            };

            let mut messages = vec![ChatMessage {
                role: MessageRole::System,
                content: system_prompt,
            }];
            for h in history.iter().rev().take(6).rev() {
                messages.push(ChatMessage {
                    role: if h.role == "assistant" {
                        MessageRole::Assistant
                    } else {
                        MessageRole::User
                    },
                    content: h.content.clone(),
                });
            }
            messages.push(ChatMessage {
                role: MessageRole::User,
                content: question,
            });

            let opts = GenerateOptions {
                max_tokens: 1024,
                think,
                temperature: Some(0.1),
            };
            let mut stream = match provider.generate(&messages, &opts).await {
                Ok(s) => s,
                Err(e) => {
                    let _ = tx
                        .send(AnswerStreamEvent::Error {
                            code: ErrorCode::Internal,
                            detail: e.to_string(),
                        })
                        .await;
                    return;
                }
            };

            let mut full_text = String::new();
            let mut full_thinking = String::new();
            let mut last_usage: Option<Value> = None;
            while let Some(item) = stream.next().await {
                match item {
                    Ok(StreamEvent::Thinking(t)) => {
                        full_thinking.push_str(&t);
                        let _ = tx.send(AnswerStreamEvent::Thinking { text: t }).await;
                    }
                    Ok(StreamEvent::Delta(d)) => {
                        full_text.push_str(&d);
                        let _ = tx.send(AnswerStreamEvent::Delta { text: d }).await;
                    }
                    Ok(StreamEvent::Usage {
                        prompt_tokens,
                        completion_tokens,
                        tokens_per_sec,
                    }) => {
                        last_usage = Some(json!({
                            "prompt_tokens": prompt_tokens,
                            "completion_tokens": completion_tokens,
                            "tokens_per_sec": tokens_per_sec,
                        }));
                        let _ = tx
                            .send(AnswerStreamEvent::Usage {
                                prompt_tokens,
                                completion_tokens,
                                tokens_per_sec,
                            })
                            .await;
                    }
                    Ok(StreamEvent::Done) => break,
                    Err(e) => {
                        let _ = tx
                            .send(AnswerStreamEvent::Error {
                                code: ErrorCode::Internal,
                                detail: e.to_string(),
                            })
                            .await;
                        return;
                    }
                }
            }

            if mode == "answer" {
                if let Some(n) = auto_citation(&full_text, &sources) {
                    let suffix = format!(" [{n}]");
                    full_text.push_str(&suffix);
                    let _ = tx.send(AnswerStreamEvent::Delta { text: suffix }).await;
                }
            }

            let thinking_opt = (!full_thinking.is_empty()).then_some(full_thinking.as_str());
            if let Ok(saved) = store.add_message(
                chat_id,
                "assistant",
                &full_text,
                Some(provider.kind()),
                Some(provider.model()),
                thinking_opt,
                last_usage.as_ref(),
                &sources,
            ) {
                let _ = tx
                    .send(AnswerStreamEvent::Done {
                        message_id: saved.id,
                        content: full_text,
                        sources,
                    })
                    .await;
            }
        });

        Ok(rx)
    }

    /// Stage-1 fast attribution + Thai/Arabic number mismatch guard across a saved message's sources.
    pub fn attribute_span(
        &self,
        chat_id: i64,
        message_id: i64,
        selection: &str,
        n_filter: Option<i64>,
    ) -> Result<Vec<AttributionMatch>, TamraError> {
        let messages = self.store.get_chat_messages(chat_id)?;
        let msg = messages
            .into_iter()
            .find(|m| m.id == message_id)
            .ok_or_else(|| TamraError::with_detail(ErrorCode::WorkspaceNotFound, "message not found"))?;
        let candidates: Vec<&SourceRecord> = msg
            .sources
            .iter()
            .filter(|s| n_filter.is_none_or(|n| s.n == n))
            .collect();
        if candidates.is_empty() {
            return Ok(Vec::new());
        }

        let mut texts = Vec::with_capacity(candidates.len() + 1);
        texts.push(selection.to_string());
        for src in &candidates {
            texts.push(src.text.clone());
        }
        let vecs = self
            .embedder
            .embed(&texts)
            .map_err(|e| TamraError::with_detail(ErrorCode::ModelMissing, e.to_string()))?;
        let sel_vec = &vecs[0];

        // Count how many candidate sources contain each missing number for cross-source penalty.
        let per_source_warnings: Vec<Vec<String>> = candidates
            .iter()
            .map(|src| detect_number_mismatches(selection, &src.text))
            .collect();
        let mut number_hits: HashMap<String, usize> = HashMap::new();
        for src in &candidates {
            for num in tamra_search::numbers(&src.text) {
                *number_hits.entry(num).or_insert(0) += 1;
            }
        }

        let mut matches = Vec::new();
        for ((src, vec), warnings) in candidates
            .iter()
            .zip(vecs[1..].iter())
            .zip(per_source_warnings)
        {
            let cosine = sel_vec
                .iter()
                .zip(vec.iter())
                .map(|(a, b)| (*a as f64) * (*b as f64))
                .sum::<f64>();
            let other_has = warnings
                .iter()
                .filter(|num| number_hits.get(*num).copied().unwrap_or(0) > 0)
                .count();
            let (score, _) = score_window(selection, &src.text, cosine, other_has);
            if score >= PARTIAL_THRESHOLD || !warnings.is_empty() {
                let status = if score >= STRONG_THRESHOLD && warnings.is_empty() {
                    AttributionStatus::LocatedStrong
                } else {
                    AttributionStatus::LocatedPartial
                };
                matches.push(AttributionMatch {
                    n: src.n,
                    start: 0,
                    end: src.text.chars().count(),
                    status,
                    score,
                    number_warnings: warnings,
                });
            }
        }
        matches.sort_by(|a, b| b.score.total_cmp(&a.score));
        matches.truncate(3);
        Ok(matches)
    }

    /// Stage-2 `Check My Draft`: retrieves relevant sources, runs structured LLM verification,
    /// and attaches deterministic Stage-1 `number_warnings` to every verdict.
    pub async fn check_draft(
        &self,
        collection_ids: &[i64],
        file_ids_opt: Option<&[i64]>,
        draft_text: &str,
        provider: Arc<dyn LlmProvider>,
    ) -> Result<DraftCheckResult, TamraError> {
        let sentences = split_sentences(draft_text);
        if sentences.is_empty() {
            return Ok(DraftCheckResult {
                verdicts: Vec::new(),
                sources: Vec::new(),
            });
        }
        let (sources, _) = self.retrieve_sources(collection_ids, file_ids_opt, draft_text, None, 8)?;
        let snippets: Vec<SourceSnippet> = sources.iter().map(source_to_snippet).collect();
        let lang = language_name(detect_language(draft_text));
        let prompt = build_draft_check_prompt(&sentences, &snippets, lang);
        let raw = collect_llm_text(provider, prompt).await?;
        let parsed = parse_draft_verdicts(&raw)
            .map_err(|e| TamraError::with_detail(ErrorCode::Internal, e.to_string()))?;

        let verdicts = parsed
            .into_iter()
            .map(|verdict| {
                let mut warnings = Vec::new();
                for n in &verdict.cited_sources {
                    if let Some(src) = sources.iter().find(|s| s.n == *n) {
                        for m in detect_number_mismatches(&verdict.sentence, &src.text) {
                            if !warnings.contains(&m) {
                                warnings.push(m);
                            }
                        }
                    }
                }
                DraftVerdictWithWarnings {
                    verdict,
                    number_warnings: warnings,
                }
            })
            .collect();
        Ok(DraftCheckResult { verdicts, sources })
    }

    /// Stage-2 `Compare / Contradiction Detection` across selected workspaces/files.
    pub async fn compare_documents(
        &self,
        collection_ids: &[i64],
        file_ids_opt: Option<&[i64]>,
        topic: Option<&str>,
        provider: Arc<dyn LlmProvider>,
    ) -> Result<CompareResult, TamraError> {
        let query = topic
            .filter(|t| !t.trim().is_empty())
            .unwrap_or("terms fees deadlines limits dosage requirements obligations");
        let (sources, _) = self.retrieve_sources(collection_ids, file_ids_opt, query, None, 10)?;
        if sources.len() < 2 {
            return Ok(CompareResult {
                contradictions: Vec::new(),
                sources,
            });
        }
        let snippets: Vec<SourceSnippet> = sources.iter().map(source_to_snippet).collect();
        let lang = language_name(detect_language(query));
        let prompt = build_contradiction_prompt(&snippets, lang);
        let raw = collect_llm_text(provider, prompt).await?;
        let contradictions = parse_contradictions(&raw)
            .map_err(|e| TamraError::with_detail(ErrorCode::Internal, e.to_string()))?;
        Ok(CompareResult {
            contradictions,
            sources,
        })
    }
}

async fn collect_llm_text(provider: Arc<dyn LlmProvider>, prompt: String) -> Result<String, TamraError> {
    let msgs = vec![ChatMessage {
        role: MessageRole::User,
        content: prompt,
    }];
    let mut stream = provider
        .generate(
            &msgs,
            &GenerateOptions {
                max_tokens: 2048,
                think: false,
                temperature: Some(0.0),
            },
        )
        .await
        .map_err(|e| TamraError::with_detail(ErrorCode::Internal, e.to_string()))?;
    let mut out = String::new();
    while let Some(item) = stream.next().await {
        match item {
            Ok(StreamEvent::Delta(d)) => out.push_str(&d),
            Ok(StreamEvent::Done) => break,
            Ok(_) => {}
            Err(e) => {
                return Err(TamraError::with_detail(ErrorCode::Internal, e.to_string()));
            }
        }
    }
    Ok(out)
}
