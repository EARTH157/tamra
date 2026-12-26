//! Reciprocal Rank Fusion (RRF) for combining dense cosine KNN and FTS5 trigram hits.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

pub const RRF_K: f64 = 60.0;
pub const CANDIDATES: usize = 30;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hit {
    pub chunk_id: i64,
    pub score: f64,
    pub similarity: Option<f64>,
}

/// Put the latest question first so FTS term truncation preserves its trigrams.
pub fn query_text(question: &str, previous_question: Option<&str>) -> String {
    match previous_question {
        Some(prev) if !prev.trim().is_empty() => format!("{question}\n{prev}"),
        _ => question.to_string(),
    }
}

/// Fuse dense `(chunk_id, cosine_similarity)` and keyword `chunk_id` lists via RRF, best first.
pub fn hybrid_search(dense: &[(i64, f64)], keyword: &[i64], limit: usize) -> Vec<Hit> {
    let mut similarities: HashMap<i64, f64> = HashMap::new();
    let mut scores: HashMap<i64, f64> = HashMap::new();

    for (idx, &(chunk_id, sim)) in dense.iter().enumerate() {
        let rank = (idx + 1) as f64;
        similarities.insert(chunk_id, sim);
        *scores.entry(chunk_id).or_insert(0.0) += 1.0 / (RRF_K + rank);
    }
    for (idx, &chunk_id) in keyword.iter().enumerate() {
        let rank = (idx + 1) as f64;
        *scores.entry(chunk_id).or_insert(0.0) += 1.0 / (RRF_K + rank);
    }

    let mut hits: Vec<Hit> = scores
        .into_iter()
        .map(|(chunk_id, score)| Hit {
            chunk_id,
            score,
            similarity: similarities.get(&chunk_id).copied(),
        })
        .collect();

    hits.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.chunk_id.cmp(&b.chunk_id))
    });
    if limit > 0 {
        hits.truncate(limit);
    }
    hits
}

pub fn best_similarity(hits: &[Hit]) -> f64 {
    hits.iter()
        .filter_map(|h| h.similarity)
        .fold(0.0f64, f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rrf_promotes_overlap_and_breaks_ties_deterministically() {
        let dense = vec![(10, 0.91), (20, 0.85), (30, 0.70)];
        let keyword = vec![20, 40, 10];
        let hits = hybrid_search(&dense, &keyword, 10);
        // 10 is rank 1+3; 20 is rank 2+1 -> 20 wins (1/62 + 1/61 > 1/61 + 1/63)
        assert_eq!(hits[0].chunk_id, 20);
        assert_eq!(hits[1].chunk_id, 10);
        assert_eq!(hits[2].chunk_id, 40);
        assert_eq!(hits[2].similarity, None);
        assert!((best_similarity(&hits) - 0.91).abs() < 1e-9);
    }
}
