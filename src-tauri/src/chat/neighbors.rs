//! Surround a search hit with the text before and after it, then drop
//! windows that now cover the same stretch of a file.

use std::collections::HashMap;

use crate::core::Ctx;
use crate::types::SourcePassage;

pub(crate) const OFF_RADIUS_CHARS: usize = 400;
pub(crate) const LIGHT_RADIUS_CHARS: usize = 700;
pub(crate) const DEEP_RADIUS_CHARS: usize = 1_000;
pub(crate) const LOOK_AROUND_RADIUS_CHARS: usize = 1_600;
const SNAP_CHARS: usize = 80;

pub(crate) fn widen_hit_body(extracted: &str, body: &str, radius: usize) -> String {
    let body = body.trim();
    if body.is_empty() || extracted.is_empty() {
        return body.to_string();
    }
    let Some(pos) = extracted.find(body) else {
        return body.to_string();
    };
    let body_end = pos + body.len();
    let start = snap_start(extracted, pos.saturating_sub(radius), pos);
    let end = snap_end(
        extracted,
        body_end.saturating_add(radius).min(extracted.len()),
    );
    extracted[start..end].trim().to_string()
}

fn snap_start(s: &str, approx: usize, hit: usize) -> usize {
    let i = s.floor_char_boundary(approx.min(hit));
    if i == 0 {
        return 0;
    }
    let limit = (i + SNAP_CHARS).min(hit);
    let slice = &s[i..s.floor_char_boundary(limit)];
    if let Some(nl) = slice.find('\n') {
        i + nl + 1
    } else {
        i
    }
}

fn snap_end(s: &str, approx: usize) -> usize {
    let i = s.floor_char_boundary(approx);
    if i >= s.len() {
        return s.len();
    }
    let limit = (i + SNAP_CHARS).min(s.len());
    let slice = &s[i..s.floor_char_boundary(limit)];
    if let Some(nl) = slice.find('\n') {
        i + nl
    } else {
        i
    }
}

pub(crate) fn widen_neighbor_passages(
    ctx: &Ctx,
    shelf_id: &str,
    mut passages: Vec<SourcePassage>,
    radius: usize,
) -> Vec<SourcePassage> {
    let mut extracted: HashMap<String, String> = HashMap::new();
    for passage in &mut passages {
        if passage.body.is_empty() {
            continue;
        }
        let text = extracted
            .entry(passage.document_id.clone())
            .or_insert_with(|| {
                std::fs::read_to_string(ctx.paths.extracted_path(shelf_id, &passage.document_id))
                    .unwrap_or_default()
            });
        if text.is_empty() {
            continue;
        }
        let wider = widen_hit_body(text, &passage.body, radius);
        if wider.len() > passage.body.len() {
            passage.body = wider;
        }
    }
    collapse_overlapping_passages(passages)
}

/// Keep both ends of a partial overlap. A repeated paragraph in the
/// middle of two windows says nothing about the evidence at their edges.
pub(crate) fn collapse_overlapping_passages(passages: Vec<SourcePassage>) -> Vec<SourcePassage> {
    let mut kept: Vec<SourcePassage> = Vec::new();
    for passage in passages {
        let same_file = |other: &SourcePassage| other.document_id == passage.document_id;
        if kept
            .iter()
            .any(|other| same_file(other) && other.body.contains(&passage.body))
        {
            continue;
        }
        if let Some(shorter) = kept
            .iter_mut()
            .find(|other| same_file(other) && passage.body.contains(&other.body))
        {
            *shorter = passage;
        } else {
            kept.push(passage);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widen_includes_text_before_and_after_the_hit() {
        let extracted =
            "alpha paragraph.\n\nThe kitchen is restocked on Tuesday.\n\nomega paragraph.";
        let body = "The kitchen is restocked on Tuesday.";
        let out = widen_hit_body(extracted, body, 80);
        assert!(out.contains("alpha"));
        assert!(out.contains("Tuesday"));
        assert!(out.contains("omega"));
    }

    #[test]
    fn neighboring_text_keeps_unicode_boundaries() {
        for phrase in [
            "próximo miércoles",
            "l’última versió",
            "見積書には輸送費",
            "👋🏼",
        ] {
            let paragraph = phrase.repeat(300);
            for offset in 0..32 {
                let text = format!("{paragraph}referencia{}{paragraph}", " ".repeat(offset));
                for radius in [
                    OFF_RADIUS_CHARS,
                    LIGHT_RADIUS_CHARS,
                    DEEP_RADIUS_CHARS,
                    LOOK_AROUND_RADIUS_CHARS,
                ] {
                    let result = widen_hit_body(&text, "referencia", radius);
                    assert!(result.contains("referencia"));
                    assert!(text.contains(&result));
                }
            }
        }
    }

    #[test]
    fn widen_returns_the_body_when_it_is_not_in_the_file() {
        let out = widen_hit_body("unrelated file", "missing passage", 80);
        assert_eq!(out, "missing passage");
    }

    fn passage(doc: &str, body: &str, score: f32) -> SourcePassage {
        SourcePassage {
            anchor: None,
            written_by_rebost: false,
            sid: String::new(),
            document_id: doc.into(),
            shelf_id: "s".into(),
            title: "Doc".into(),
            section: None,
            page_start: Some(87),
            page_end: Some(87),
            body: body.into(),
            path: "/tmp/doc.pdf".into(),
            score,
        }
    }

    #[test]
    fn a_repeated_middle_must_not_hide_the_decision_at_either_end() {
        let shared = "General conditions. ".repeat(30);
        let left = format!("Renewal is optional. {shared}");
        let right = format!("{shared}Notice is due in June.");
        let out = collapse_overlapping_passages(vec![
            passage("contract", &left, 6.),
            passage("contract", &right, 4.),
        ]);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn collapse_keeps_the_longer_overlapping_window() {
        let short = "The speaking test uses two candidates. ".repeat(8);
        let long = format!("Before that, {short} After that, a discussion.");
        let out = collapse_overlapping_passages(vec![
            passage("handbook", &short, 9.0),
            passage("handbook", &long, 4.0),
        ]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].body, long);
        assert_eq!(out[0].score, 4.0);
    }

    #[test]
    fn collapse_keeps_distinct_excerpts_from_the_same_page() {
        let fees = "Paper 1 fees are published each year in the centre calendar. ".repeat(6);
        let dates = "Closing dates for the written papers are printed on page two. ".repeat(6);
        let out = collapse_overlapping_passages(vec![
            passage("handbook", &fees, 5.0),
            passage("handbook", &dates, 4.0),
        ]);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn collapse_does_not_merge_different_files() {
        let body = "The speaking test uses two candidates. ".repeat(8);
        let out = collapse_overlapping_passages(vec![
            passage("one", &body, 5.0),
            passage("two", &body, 4.0),
        ]);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn widen_then_collapse_merges_nearby_hits() {
        let extracted = format!(
            "Lead-in. {} {} Tail.",
            "Fees for each paper are listed here. ".repeat(10),
            "Speaking uses two candidates in one room. ".repeat(10)
        );
        let first = "Fees for each paper are listed here. ".repeat(4);
        let second = "Speaking uses two candidates in one room. ".repeat(4);
        let widened = vec![
            passage("handbook", &widen_hit_body(&extracted, &first, 400), 6.0),
            passage("handbook", &widen_hit_body(&extracted, &second, 400), 5.0),
        ];
        let out = collapse_overlapping_passages(widened);
        assert_eq!(out.len(), 1);
    }
}
