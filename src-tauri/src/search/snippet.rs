//! Plain text snippets shared by Shelf and conversation search.
use serde::Serialize;
use std::ops::Range;

/// Context kept before the first match.
pub(crate) const LEAD_CHARS: usize = 40;

/// Snippet text, split where highlighting starts and stops. Render as text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnippetSegment {
    pub text: String,
    pub mark: bool,
}

/// Cut `text` to about `max_chars` characters around the first range,
/// on character boundaries, preferring word edges.
pub(crate) fn clip(text: &str, ranges: &[Range<usize>], max_chars: usize) -> Vec<SnippetSegment> {
    let boundaries: Vec<usize> = text
        .char_indices()
        .map(|(at, _)| at)
        .chain(std::iter::once(text.len()))
        .collect();
    let total = boundaries.len() - 1;
    let (mut start, mut end) = (0, text.len());
    if total > max_chars {
        let first = ranges.first().map_or(0, |range| range.start);
        let first_char = boundaries.partition_point(|&at| at < first);
        let start_char = first_char.saturating_sub(LEAD_CHARS).min(total - max_chars);
        start = boundaries[start_char];
        end = boundaries[start_char + max_chars];
        if start > 0 {
            // Begin at the next word rather than mid-word, unless that skips the match.
            if let Some(space) = text[start..first.max(start)].find(char::is_whitespace) {
                start += space;
            }
        }
        if end < text.len() {
            let keep = ranges.first().map_or(start, |range| range.end.min(end));
            if let Some(space) = text[keep..end].rfind(char::is_whitespace) {
                end = keep + space;
            }
        }
    }
    let mut out: Vec<SnippetSegment> = Vec::new();
    if start > 0 {
        push(&mut out, "…", false);
    }
    let mut cursor = start;
    for range in ranges {
        if range.end <= start || range.start >= end {
            continue;
        }
        let (from, to) = (range.start.max(cursor), range.end.min(end));
        if from >= to {
            continue;
        }
        push(&mut out, &text[cursor..from], false);
        push(&mut out, &text[from..to], true);
        cursor = to;
    }
    push(&mut out, &text[cursor..end], false);
    if end < text.len() {
        push(&mut out, "…", false);
    }
    if let Some(first) = out.first_mut().filter(|segment| !segment.mark) {
        first.text = first.text.trim_start().to_string();
        if first.text == "…" {
            first.text = "… ".to_string();
        }
    }
    out.retain(|segment| !segment.text.is_empty());
    out
}

fn push(out: &mut Vec<SnippetSegment>, text: &str, mark: bool) {
    if text.is_empty() {
        return;
    }
    match out.last_mut() {
        Some(last) if !last.mark && !mark => last.text.push_str(text),
        _ => out.push(SnippetSegment {
            text: text.to_string(),
            mark,
        }),
    }
}
