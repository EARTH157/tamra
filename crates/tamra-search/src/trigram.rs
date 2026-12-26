//! Character trigram extraction and FTS5 query builder supporting Thai, English, and Chinese.

use std::collections::HashSet;

pub const MAX_FTS_TERMS: usize = 64;

/// Runs of letters, digits, and Thai characters (including Thai vowel and tone marks).
pub fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for ch in text.to_lowercase().chars() {
        if ch.is_alphanumeric() || matches!(ch, '\u{0E00}'..='\u{0E7F}') {
            current.push(ch);
        } else if !current.is_empty() {
            out.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// Unique character trigrams across `words(text)`, in first-seen order.
pub fn trigrams(text: &str) -> Vec<String> {
    let mut grams = Vec::new();
    let mut seen = HashSet::new();
    for word in words(text) {
        let chars: Vec<char> = word.chars().collect();
        if chars.len() < 3 {
            continue;
        }
        for win in chars.windows(3) {
            let gram: String = win.iter().collect();
            if seen.insert(gram.clone()) {
                grams.push(gram);
            }
        }
    }
    grams
}

/// OR the text's unique character trigrams for SQLite FTS5 `trigram`; `None` if no word has 3+ chars.
pub fn fts_query(text: &str, max_terms: usize) -> Option<String> {
    let grams: Vec<String> = trigrams(text).into_iter().take(max_terms).collect();
    if grams.is_empty() {
        return None;
    }
    let expr = grams
        .into_iter()
        .map(|g| format!("\"{}\"", g.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" OR ");
    Some(expr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_trigrams_for_thai_english_and_chinese() {
        let q = fts_query("สัญญาเช่า rent 租赁合同", MAX_FTS_TERMS).unwrap();
        assert!(q.contains("\"สัญ\""));
        assert!(q.contains("\"ren\""));
        assert!(q.contains("\"ent\""));
        assert!(q.contains("\"租赁合\""));
        assert!(fts_query("hi ok", MAX_FTS_TERMS).is_none());
    }
}
