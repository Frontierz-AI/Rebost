//! Embed passages in the background: files read since the last pass, every
//! Shelf after the models are installed, and everything again when the
//! vector format changes or the index is rebuilt.

use anyhow::Result;
use std::sync::Arc;

use crate::core::{read_lock, Ctx};
use crate::types::{DocStatus, DocumentMeta};

/// Passages per embedding request.
const BATCH: usize = 16;

/// Runs for the life of the app, one pass per wake.
pub async fn run(ctx: Arc<Ctx>) {
    loop {
        ctx.semantic.work.notified().await;
        if !super::installed(&ctx) || crate::core::mutex_lock(&ctx.semantic.binary).is_none() {
            continue;
        }
        if let Err(error) = embed_pending(&ctx).await {
            log::warn!("embedding passages for search: {error:#}");
        }
    }
}

fn ready_documents(ctx: &Ctx) -> Vec<DocumentMeta> {
    let library = read_lock(&ctx.library);
    library
        .shelves()
        .iter()
        .flat_map(|shelf| library.documents(&shelf.id))
        .filter(|doc| doc.status == DocStatus::Ready && doc.passage_count > 0)
        .collect()
}

/// Embed every ready file whose vectors are missing or out of date.
pub async fn embed_pending(ctx: &Ctx) -> Result<()> {
    let stale: Vec<DocumentMeta> = ready_documents(ctx)
        .into_iter()
        .filter(|doc| {
            !ctx.search
                .vectors
                .is_current(&doc.shelf_id, &doc.id, &doc.hash)
        })
        .collect();
    if stale.is_empty() {
        return Ok(());
    }
    log::info!("embedding passages of {} files for search", stale.len());
    let started = std::time::Instant::now();
    let mut embedded = 0;
    for doc in stale {
        let passages = ctx.search.document_passages(&doc.id)?;
        let mut vectors = Vec::with_capacity(passages.len());
        for batch in passages.chunks(BATCH) {
            if !super::installed(ctx) {
                return Ok(());
            }
            vectors.extend(ctx.semantic.embed_passages(ctx, batch).await?);
        }
        let keyed: Vec<(u64, Vec<f32>)> = passages
            .iter()
            .map(|passage| {
                crate::search::vectors::passage_key(
                    passage.section.as_deref(),
                    passage.page_start,
                    &passage.body,
                )
            })
            .zip(vectors)
            .collect();
        // The file may have changed or gone while it was embedded.
        let current = read_lock(&ctx.library)
            .document(&doc.shelf_id, &doc.id)
            .is_some_and(|now| now.hash == doc.hash && now.status == DocStatus::Ready);
        if current {
            ctx.search
                .vectors
                .write(&doc.shelf_id, &doc.id, &doc.hash, &keyed)?;
            embedded += passages.len();
        }
    }
    log::info!(
        "embedded {embedded} passages in {} ms",
        started.elapsed().as_millis()
    );
    Ok(())
}
