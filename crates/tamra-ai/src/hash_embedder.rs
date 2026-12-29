//! Deterministic zero-download 1024-dim feature-hashing trigram embedder for TH/EN/ZH
//! integration tests and `--dev` mock mode.

use sha2::{Digest, Sha256};
use tamra_search::{trigrams, words};
use tamra_store::EMBEDDING_DIM;

use crate::error::AiError;
use crate::traits::Embedder;

pub const HASH_EMBEDDER_ID: &str = "hash-trigram-1024@tamra-dev";

#[derive(Debug, Default, Clone)]
pub struct HashEmbedder;

impl HashEmbedder {
    pub fn new() -> Self {
        Self
    }

    fn embed_one(text: &str) -> Vec<f32> {
        let mut vec = vec![0.0f32; EMBEDDING_DIM];
        let mut has_signal = false;

        for word in words(text) {
            add_feature(&mut vec, "w:", &word, 1.0);
            has_signal = true;
        }
        for gram in trigrams(text) {
            add_feature(&mut vec, "t:", &gram, 1.5);
            has_signal = true;
        }
        if !has_signal {
            // Ensure empty/punctuation inputs still return a valid unit-norm vector.
            vec[0] = 1.0;
            return vec;
        }
        let norm = vec.iter().map(|v| v * v).sum::<f32>().sqrt();
        if norm > 0.0 {
            for v in &mut vec {
                *v /= norm;
            }
        }
        vec
    }
}

fn add_feature(vec: &mut [f32], prefix: &str, token: &str, weight: f32) {
    let mut hasher = Sha256::new();
    hasher.update(prefix.as_bytes());
    hasher.update(token.as_bytes());
    let digest = hasher.finalize();
    let bucket = u32::from_le_bytes([digest[0], digest[1], digest[2], digest[3]]) as usize
        % vec.len();
    let sign = if digest[4] & 1 == 0 { 1.0 } else { -1.0 };
    vec[bucket] += sign * weight;
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

impl Embedder for HashEmbedder {
    fn model_id(&self) -> &str {
        HASH_EMBEDDER_ID
    }

    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, AiError> {
        Ok(texts.iter().map(|t| Self::embed_one(t)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_embedder_returns_unit_vectors_and_ranks_thai_english_similarity() {
        let embedder = HashEmbedder::new();
        let inputs = vec![
            "ผู้เช่าต้องชำระค่าเช่าภายใน 30 วัน lease payment".to_string(),
            "กำหนดการชำระค่าเช่าภายใน 30 วัน lease payment".to_string(),
            "สูตรอาหารต้มยำกุ้งน้ำข้นมะนาว recipe soup".to_string(),
        ];
        let vecs = embedder.embed(&inputs).unwrap();
        assert_eq!(vecs.len(), 3);
        for v in &vecs {
            assert_eq!(v.len(), EMBEDDING_DIM);
            let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
            assert!((norm - 1.0).abs() < 1e-5);
        }
        let sim_related = cosine_similarity(&vecs[0], &vecs[1]);
        let sim_unrelated = cosine_similarity(&vecs[0], &vecs[2]);
        assert!(
            sim_related > sim_unrelated + 0.3,
            "expected related ({sim_related}) >> unrelated ({sim_unrelated})"
        );
    }
}
