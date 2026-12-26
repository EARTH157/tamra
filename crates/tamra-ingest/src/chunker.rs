use crate::types::{build_location, Location, ParsedDoc, Unit};

pub const CHUNK_TOKENS: usize = 450;
pub const OVERLAP_TOKENS: usize = 68;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkOutput {
    pub text: String,
    pub location: Location,
}

#[derive(Clone, Copy)]
struct Piece<'a> {
    unit: &'a Unit,
    /// Character start/end indices (Unicode scalar offsets) inside `unit.text`.
    start_char: usize,
    end_char: usize,
    /// Byte start/end indices inside `unit.text`.
    start_byte: usize,
    end_byte: usize,
    tokens: usize,
}

/// Fallback tokenizer returning byte `(start, end)` spans per whitespace token or CJK/Thai char chunk.
/// In Phase 1b, `bge-m3` HuggingFace `tokenizers` replaces this with exact model offsets.
pub fn whitespace_token_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut iter = text.char_indices().peekable();
    while let Some((byte_idx, ch)) = iter.next() {
        if ch.is_whitespace() {
            continue;
        }
        let mut end = byte_idx + ch.len_utf8();
        if is_spaced_script(ch) {
            while let Some(&(next_idx, next_ch)) = iter.peek() {
                if !next_ch.is_whitespace() && is_spaced_script(next_ch) {
                    end = next_idx + next_ch.len_utf8();
                    iter.next();
                } else {
                    break;
                }
            }
        }
        spans.push((byte_idx, end));
    }
    spans
}

fn is_spaced_script(c: char) -> bool {
    c.is_alphanumeric() && (c as u32) < 0x0530
}

/// Single-pass token-span chunker.
///
/// Computes token offset spans once per `Unit` (fixing Python's recursive re-tokenization)
/// and slices oversized units using binary search over the cached span list.
pub fn chunk_document<F>(
    doc: &ParsedDoc,
    token_spans: F,
    max_tokens: usize,
    overlap: usize,
) -> Vec<ChunkOutput>
where
    F: Fn(&str) -> Vec<(usize, usize)>,
{
    let max_tokens = max_tokens.max(1);
    let overlap = overlap.min(max_tokens.saturating_sub(1));
    let mut pieces: Vec<Piece<'_>> = Vec::new();

    for unit in &doc.units {
        if unit.text.is_empty() {
            continue;
        }
        let spans = token_spans(&unit.text);
        if spans.is_empty() {
            continue;
        }
        // Build byte -> char offset lookup once for this unit.
        let char_map: Vec<(usize, usize)> = unit
            .text
            .char_indices()
            .enumerate()
            .map(|(ci, (bi, _))| (bi, ci))
            .collect();
        let total_chars = char_map.len();
        let byte_to_char = |byte_pos: usize| -> usize {
            if byte_pos >= unit.text.len() {
                return total_chars;
            }
            match char_map.binary_search_by_key(&byte_pos, |&(b, _)| b) {
                Ok(idx) => char_map[idx].1,
                Err(idx) => idx,
            }
        };

        let mut start_tok = 0usize;
        while start_tok < spans.len() {
            let mut end_tok = (start_tok + max_tokens).min(spans.len());
            if end_tok < spans.len() {
                end_tok = prefer_natural_break(&unit.text, &spans, start_tok, end_tok);
            }
            let sb = if start_tok == 0 { 0 } else { spans[start_tok].0 };
            let eb = if end_tok == spans.len() {
                unit.text.len()
            } else {
                spans[end_tok - 1].1
            };
            pieces.push(Piece {
                unit,
                start_char: byte_to_char(sb),
                end_char: byte_to_char(eb),
                start_byte: sb,
                end_byte: eb,
                tokens: end_tok - start_tok,
            });
            start_tok = end_tok;
        }
    }

    let mut chunks = Vec::new();
    let mut current: Vec<Piece<'_>> = Vec::new();
    let mut size = 0usize;
    for piece in pieces {
        if !current.is_empty() && size + piece.tokens > max_tokens {
            chunks.push(make_chunk(doc.kind, &current));
            let (tail, tail_size) = take_tail(&current, overlap);
            current = tail;
            size = tail_size;
            while !current.is_empty() && size + piece.tokens > max_tokens {
                size -= current.remove(0).tokens;
            }
        }
        current.push(piece);
        size += piece.tokens;
    }
    if !current.is_empty() {
        chunks.push(make_chunk(doc.kind, &current));
    }
    chunks
}

fn prefer_natural_break(
    text: &str,
    spans: &[(usize, usize)],
    start_tok: usize,
    hard_end: usize,
) -> usize {
    let min_tok = start_tok + ((hard_end - start_tok) / 2).max(1);
    for idx in (min_tok..hard_end).rev() {
        let gap = &text[spans[idx - 1].1..spans[idx].0];
        if gap.contains("\n\n") || gap.contains('\n') {
            return idx;
        }
        let prev_tok = &text[spans[idx - 1].0..spans[idx - 1].1];
        if prev_tok.ends_with(['.', '!', '?', '。', '！', '？']) {
            return idx;
        }
    }
    hard_end
}

fn take_tail<'a>(pieces: &[Piece<'a>], overlap: usize) -> (Vec<Piece<'a>>, usize) {
    if overlap == 0 {
        return (Vec::new(), 0);
    }
    let mut kept = Vec::new();
    let mut size = 0usize;
    for &p in pieces.iter().rev() {
        if size + p.tokens > overlap {
            break;
        }
        kept.push(p);
        size += p.tokens;
    }
    kept.reverse();
    (kept, size)
}

fn make_chunk(kind: crate::types::FileKind, pieces: &[Piece<'_>]) -> ChunkOutput {
    let mut text = String::new();
    let mut prev: Option<&Piece<'_>> = None;
    for piece in pieces {
        if let Some(p) = prev {
            let contiguous =
                std::ptr::eq(p.unit, piece.unit) && p.end_byte == piece.start_byte;
            if !contiguous {
                text.push_str("\n\n");
            }
        }
        text.push_str(&piece.unit.text[piece.start_byte..piece.end_byte]);
        prev = Some(piece);
    }
    let trimmed = text.replace("\r\n", "\n").trim().to_string();
    let first = &pieces[0];
    let last = &pieces[pieces.len() - 1];
    let first_slice = &first.unit.text[first.start_byte..first.end_byte];
    let last_slice = &last.unit.text[last.start_byte..last.end_byte];
    let lead_trim = first_slice.chars().take_while(|c| c.is_whitespace()).count();
    let trail_trim = last_slice
        .chars()
        .rev()
        .take_while(|c| c.is_whitespace())
        .count();
    let start_char = first.start_char + lead_trim;
    let end_char = last.end_char.saturating_sub(trail_trim).max(start_char);
    ChunkOutput {
        text: trimmed,
        location: build_location(kind, first.unit, start_char, last.unit, end_char),
    }
}
