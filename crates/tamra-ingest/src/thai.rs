//! Pure-Rust detection of garbled Thai PDF text layers (Chromium/Skia echo artifacts).
//!
//! Avoids regex backreferences and lookbehind by scanning Thai character clusters directly.

/// Chromium/Skia Thai prints typically produce 5-44 echoes per page; clean Thai produces 0.
pub const ECHO_MIN: usize = 3;

#[inline]
fn is_thai_consonant(c: char) -> bool {
    matches!(c, '\u{0E01}'..='\u{0E2E}')
}

#[inline]
fn is_thai_mark(c: char) -> bool {
    matches!(c, '\u{0E31}' | '\u{0E34}'..='\u{0E3A}' | '\u{0E47}'..='\u{0E4E}')
}

#[inline]
fn is_thai_base(c: char) -> bool {
    matches!(c, '\u{0E01}'..='\u{0E5B}')
}

/// Count signs of a broken Thai text layer:
/// 1. Repeated cluster pattern `[consonant][marks+][consonant][same_marks]` (e.g., `"บอร์ดร์"`).
/// 2. Orphan Thai combining mark not preceded by a Thai letter/base character.
/// 3. Short line repeating the exact tail cluster of the previous line (e.g., `"สรุป\nรุ"`).
pub fn thai_echoes(text: &str) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let mut count = 0usize;

    // 1. Orphan marks
    for i in 0..chars.len() {
        if is_thai_mark(chars[i]) {
            let valid_prev = i > 0 && is_thai_base(chars[i - 1]);
            if !valid_prev {
                count += 1;
            }
        }
    }

    // 2. Repeated cluster echo: (c1 + marks+) + c2 + (c1 + marks+) (e.g. "บอร์ดร์" -> "ร์ดร์").
    let mut i = 0;
    while i < chars.len() {
        if is_thai_consonant(chars[i]) {
            let mark_start = i + 1;
            let mut m = mark_start;
            while m < chars.len() && is_thai_mark(chars[m]) {
                m += 1;
            }
            if m > mark_start && m < chars.len() && is_thai_consonant(chars[m]) {
                let cluster = &chars[i..m];
                let after = m + 1;
                if after + cluster.len() <= chars.len()
                    && &chars[after..after + cluster.len()] == cluster
                {
                    count += 1;
                    i = after + cluster.len();
                    continue;
                }
            }
        }
        i += 1;
    }

    // 3. Short tail-line repetition: len 1..=3 starting with a Thai consonant, contained in
    // the last 4 characters of the previous non-empty line, and not equal to the whole line
    // (a whole repeated line is usually a table cell).
    let mut previous: Vec<char> = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        let line_chars: Vec<char> = line.chars().collect();
        let short = !line_chars.is_empty()
            && line_chars.len() <= 3
            && is_thai_consonant(line_chars[0]);
        if short && line_chars != previous && !previous.is_empty() {
            let tail_start = previous.len().saturating_sub(4);
            let tail = &previous[tail_start..];
            if tail.windows(line_chars.len()).any(|w| w == line_chars.as_slice()) {
                count += 1;
            }
        }
        if !line_chars.is_empty() {
            previous = line_chars;
        }
    }

    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_thai_text_scores_zero() {
        let clean = "สัญญาเช่าอพาร์ตเมนต์ ข้อ 8 ค่าปรับกรณีชำระล่าช้าร้อยละ 0.5 ต่อวัน";
        assert_eq!(thai_echoes(clean), 0);
    }

    #[test]
    fn detects_cluster_echo_orphan_mark_and_tail_line() {
        let garbled = "บอร์ดร์ คีย์บอร์ดร์\nสรุป\nรุ\n\u{0E34}ทดสอบ";
        assert!(thai_echoes(garbled) >= ECHO_MIN);
    }
}
