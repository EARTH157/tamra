//! Hybrid search and two-stage factual verification for Tamra 2.0.
//!
//! Stage 1 provides instant passage location (`LocatedStrong` / `LocatedPartial`) plus
//! Thai/Arabic number-normalization mismatch warnings. Stage 2 builds strict JSON prompts
//! and resilient parsers for LLM-backed `Check My Draft` and `Compare / Contradictions`.

pub mod attribution;
pub mod retriever;
pub mod trigram;
pub mod verify;

pub use attribution::{
    detect_number_mismatches, numbers, score_window, AttributionMatch, AttributionStatus,
    NUMBER_PENALTY, PARTIAL_THRESHOLD, STRONG_THRESHOLD, TRIGRAM_WEIGHT,
};
pub use retriever::{best_similarity, hybrid_search, query_text, Hit, CANDIDATES, RRF_K};
pub use trigram::{fts_query, trigrams, words, MAX_FTS_TERMS};
pub use verify::{
    build_contradiction_prompt, build_draft_check_prompt, parse_contradictions,
    parse_draft_verdicts, ClaimVerdict, ContradictionReport, DraftClaimVerdict, SourceSnippet,
    VerifyError,
};
