//! Local lookups in the current Shelf, independent of the chat engine.

use super::snippet::{clip, SnippetSegment};
use crate::core::{read_lock, Ctx};
use crate::types::{DocStatus, SourceAnchor, SourcePassage};
use anyhow::Result;
use serde::Serialize;

pub(crate) const MAX_RESULTS: usize = 8;
pub(crate) const MAX_QUERY: usize = 256;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShelfHit {
    pub source: SourcePassage,
    pub snippet: Vec<SnippetSegment>,
}

#[derive(Default, Debug, Serialize)]
pub struct ShelfResults {
    pub hits: Vec<ShelfHit>,
    pub more: bool,
}

/// Keep publication of a new file version outside the reader snapshot so
/// a quote from the old text cannot be paired with the new file's hash.
pub fn lookup(
    ctx: &Ctx,
    shelf: &str,
    query: &str,
    documents: Option<&[String]>,
) -> Result<ShelfResults> {
    let query = query.trim();
    if query.is_empty() || query.chars().count() > MAX_QUERY {
        return Ok(ShelfResults::default());
    }
    let words = ctx.search.exact_tokens(query);
    let quoted = query.starts_with('"') && query.ends_with('"');
    let library = read_lock(&ctx.library);
    let passages = ctx
        .search
        .find_passages(shelf, &words, quoted, documents, MAX_RESULTS * 3)?;
    let mut results = ShelfResults::default();
    for mut source in passages {
        let Some(doc) = library.document(shelf, &source.document_id) else {
            continue;
        };
        if doc.status != DocStatus::Ready || doc.path != source.path {
            continue;
        }
        let phrase = (quoted || words.len() > 1)
            .then(|| ctx.search.phrase_ranges(&source.body, &words))
            .flatten();
        let ranges = phrase.unwrap_or_else(|| {
            ctx.search
                .highlight_ranges(&source.body, query, None, !quoted)
        });
        let Some(first) = ranges.first() else {
            continue;
        };
        if results.hits.len() == MAX_RESULTS {
            results.more = true;
            break;
        }
        if crate::voice::is_audio_file(std::path::Path::new(&doc.path)) {
            if let Some(time) = crate::voice::cue_before(&source.body[..first.start]) {
                source.section = Some(time);
            }
        }
        let snippet = clip(&source.body, &ranges, 210);
        source.title = doc.file_name;
        source.written_by_rebost = doc.written_by_rebost;
        source.anchor = Some(SourceAnchor {
            hash: doc.hash,
            quote: std::mem::take(&mut source.body),
            start_char: None,
            end_char: None,
        });
        results.hits.push(ShelfHit { source, snippet });
    }
    Ok(results)
}
