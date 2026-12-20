//! Shelf retrieval: search by words, and by meaning when the search models
//! are installed, then keep what is relevant enough for the prompt.
//!
//! By meaning, each query also finds its nearest passage vectors. Word and
//! vector lists are fused with RRF, and the reranker scores the best
//! `RERANK_TOP` against the question. A candidate stays when the reranker
//! finds it relevant or when it clears the word checks of the gate, best
//! reranker score first; word matches past those candidates follow with
//! score 0, so nothing search by words keeps is lost. Any failure there
//! falls back to words only.

use anyhow::Result;
use std::collections::HashSet;

use super::gate::{self, GateCaps};
use super::query::{fuse_passage_lists, hit_key};
use crate::core::Ctx;
use crate::types::SourcePassage;

/// Candidates the reranker reads per search.
const RERANK_TOP: usize = 20;
/// Reranker relevance (0–1) that keeps a passage without shared words.
/// Questions unrelated to a Shelf score below 0.001 on every passage; an
/// answer written in another language than the question can score 0.03.
const RERANK_FLOOR: f32 = 0.01;

pub struct Retrieval<'a> {
    /// The question first, then related searches.
    pub queries: &'a [&'a str],
    pub shelf_id: &'a str,
    /// Ready files on the Shelf as `(id, file name)`, to spot named files.
    pub files: &'a [(String, String)],
    pub limit: usize,
    /// Files the turn is about besides those the queries name.
    pub focus: &'a [String],
    /// A passage must contain one of these words to clear the word checks;
    /// empty skips that check.
    pub overlap_tokens: &'a [String],
    pub caps: GateCaps,
}

/// Search one Shelf and gate the hits.
pub async fn retrieve(ctx: &Ctx, request: Retrieval<'_>) -> Result<Vec<SourcePassage>> {
    let (lists, mut named) = ctx.search.search_lists(
        request.queries,
        request.shelf_id,
        request.files,
        request.limit,
    )?;
    for id in request.focus {
        if !named.contains(id) {
            named.push(id.clone());
        }
    }
    let lexical = gate::relevant_passages(
        fuse_passage_lists(&lists),
        request.overlap_tokens,
        request.caps.relative_floor,
        request.queries.len() > 1,
    );
    if crate::semantic::installed(ctx) {
        match by_meaning(ctx, &request, lists, &lexical).await {
            Ok(ranked) => return Ok(gate::cap_per_file(ranked, &named, request.caps)),
            Err(error) => log::warn!("search by meaning failed; words only: {error:#}"),
        }
    }
    Ok(gate::cap_per_file(lexical, &named, request.caps))
}

async fn by_meaning(
    ctx: &Ctx,
    request: &Retrieval<'_>,
    mut lists: Vec<Vec<SourcePassage>>,
    lexical: &[SourcePassage],
) -> Result<Vec<SourcePassage>> {
    for vector in ctx.semantic.embed_queries(ctx, request.queries).await? {
        lists.push(
            ctx.search
                .vector_hits(request.shelf_id, &vector, request.limit)?,
        );
    }
    let mut candidates = fuse_passage_lists(&lists);
    candidates.truncate(RERANK_TOP);
    let window: HashSet<_> = candidates.iter().map(hit_key).collect();
    let rest: Vec<SourcePassage> = lexical
        .iter()
        .filter(|hit| !window.contains(&hit_key(hit)))
        .map(|hit| SourcePassage {
            score: 0.0,
            ..hit.clone()
        })
        .collect();
    let relevance = ctx
        .semantic
        .rerank(ctx, request.queries[0], &candidates)
        .await?;
    let cleared: HashSet<_> = lexical.iter().map(hit_key).collect();
    let mut ranked: Vec<SourcePassage> = candidates
        .into_iter()
        .zip(relevance)
        .filter(|(hit, score)| *score >= RERANK_FLOOR || cleared.contains(&hit_key(hit)))
        .map(|(hit, score)| SourcePassage { score, ..hit })
        .collect();
    ranked.sort_by(|a, b| b.score.total_cmp(&a.score));
    ranked.extend(rest);
    Ok(ranked)
}
