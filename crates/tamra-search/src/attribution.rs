//! Stage-1 fast source attribution and Thai/Arabic number-normalization mismatch guard.
//!
//! Similarity alone cannot detect contradictions (v1 spike hard negatives: 0/4).
//! Stage 1 therefore labels outputs strictly as `LocatedStrong` / `LocatedPartial` and
//! immediately surfaces `number_warnings` when numbers in a claim differ from the source.

use std::collections::{BTreeSet, HashSet};

use serde::{Deserialize, Serialize};

use crate::trigram::trigrams;

pub const TRIGRAM_WEIGHT: f64 = 0.2;
pub const NUMBER_PENALTY: f64 = 0.15;
pub const MAX_NUMBER_PENALTIES: usize = 2;
pub const STRONG_THRESHOLD: f64 = 0.83;
pub const PARTIAL_THRESHOLD: f64 = 0.57;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttributionStatus {
    LocatedStrong,
    LocatedPartial,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttributionMatch {
    pub n: i64,
    pub start: usize,
    pub end: usize,
    pub status: AttributionStatus,
    pub score: f64,
    pub number_warnings: Vec<String>,
}

/// Normalize a single Thai digit (`๐`..`๙`) or ASCII digit to its ASCII digit char.
fn to_ascii_digit(c: char) -> Option<char> {
    if c.is_ascii_digit() {
        Some(c)
    } else if ('\u{0E50}'..='\u{0E59}').contains(&c) {
        let val = (c as u32) - 0x0E50;
        char::from_digit(val, 10)
    } else {
        None
    }
}

fn is_thousands_formatted(s: &str) -> bool {
    let main = match s.split_once('.') {
        Some((w, f)) => {
            if f.is_empty() || !f.chars().all(|c| c.is_ascii_digit()) {
                return false;
            }
            w
        }
        None => s,
    };
    let groups: Vec<&str> = main.split(',').collect();
    if groups.len() < 2 {
        return false;
    }
    if !(1..=3).contains(&groups[0].len()) || !groups[0].chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    groups[1..]
        .iter()
        .all(|g| g.len() == 3 && g.chars().all(|c| c.is_ascii_digit()))
}

fn normalize_number_token(raw: &str) -> String {
    let colon_fixed = raw.replace(':', ".");
    let parts: Vec<&str> = colon_fixed.split('.').collect();
    let whole_trimmed = parts[0].trim_start_matches('0');
    let whole = if whole_trimmed.is_empty() {
        "0"
    } else {
        whole_trimmed
    };
    if parts.len() == 2 {
        let frac = parts[1].trim_end_matches('0');
        if frac.is_empty() {
            whole.to_string()
        } else {
            format!("{whole}.{frac}")
        }
    } else {
        let mut out = vec![whole];
        out.extend_from_slice(&parts[1..]);
        out.join(".")
    }
}

/// Extract normalized numeric tokens from text (Thai digits -> ASCII, thousands commas stripped,
/// `07:00` / `7.00` -> `7`, `1.50` -> `1.5`).
pub fn numbers(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if to_ascii_digit(chars[i]).is_some() {
            let mut token = String::new();
            while i < chars.len() {
                if let Some(d) = to_ascii_digit(chars[i]) {
                    token.push(d);
                    i += 1;
                } else if matches!(chars[i], '.' | ',' | ':')
                    && i + 1 < chars.len()
                    && to_ascii_digit(chars[i + 1]).is_some()
                {
                    token.push(chars[i]);
                    i += 1;
                } else {
                    break;
                }
            }
            if is_thousands_formatted(&token) {
                found.insert(normalize_number_token(&token.replace(',', "")));
            } else {
                for part in token.split(',') {
                    if !part.is_empty() {
                        found.insert(normalize_number_token(part));
                    }
                }
            }
        } else {
            i += 1;
        }
    }
    found
}

/// Return normalized numbers asserted in `claim` that do not appear in `source`.
pub fn detect_number_mismatches(claim: &str, source: &str) -> Vec<String> {
    let claim_nums = numbers(claim);
    let source_nums = numbers(source);
    claim_nums.difference(&source_nums).cloned().collect()
}

/// Score a candidate source window against a selected claim using Stage-1 location heuristics.
pub fn score_window(
    claim: &str,
    window_text: &str,
    cosine: f64,
    other_windows_have_number: usize,
) -> (f64, Vec<String>) {
    let claim_grams: HashSet<String> = trigrams(claim).into_iter().collect();
    let overlap = if claim_grams.is_empty() {
        0.0
    } else {
        let win_grams: HashSet<String> = trigrams(window_text).into_iter().collect();
        let hit = claim_grams.intersection(&win_grams).count();
        hit as f64 / claim_grams.len() as f64
    };
    let warnings = detect_number_mismatches(claim, window_text);
    let penalty_count = other_windows_have_number.min(MAX_NUMBER_PENALTIES);
    let score = cosine + TRIGRAM_WEIGHT * overlap - (penalty_count as f64) * NUMBER_PENALTY;
    (score, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_thai_digits_commas_times_and_decimals() {
        let set = numbers("ค่าเช่า ๑๘,๕๐๐ บาท เวลา 07:00 น. ส่วนลด 1.50%");
        assert!(set.contains("18500"));
        assert!(set.contains("7"));
        assert!(set.contains("1.5"));

        let list = numbers("ข้อ 1,2,3");
        assert!(list.contains("1") && list.contains("2") && list.contains("3"));
    }

    #[test]
    fn detects_hard_negative_number_mismatch() {
        let claim = "ผู้เช่าต้องชำระภายใน 15 วัน ค่าเช่า 18,500 บาท";
        let source = "ผู้เช่าต้องชำระภายใน 30 วัน ค่าเช่า ๑๘,๕๐๐ บาท";
        let mismatches = detect_number_mismatches(claim, source);
        assert_eq!(mismatches, vec!["15"]);
    }

    #[test]
    fn score_window_applies_number_penalty_and_returns_warnings() {
        let (score, warnings) = score_window(
            "ต้องจ่ายภายใน 15 วัน",
            "ต้องจ่ายภายใน 30 วัน",
            0.90,
            1,
        );
        assert_eq!(warnings, vec!["15"]);
        assert!(score < 0.90 + 0.2);
    }
}
