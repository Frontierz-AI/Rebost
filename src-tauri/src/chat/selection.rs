//! A single question attached to local search results or a specific file.
//! Reopen the selection in Rust so no passage text supplied by a view can become evidence.

use super::{
    answer_token_budget, focus, format_retrieved_context, gate, sanitize_citations, ChatOutput,
    Engine, PreparedTurn, Round,
};
use crate::core::{read_lock, Ctx};
use crate::search::shelf::{MAX_QUERY, MAX_RESULTS};
use crate::types::{DocStatus, DocumentMeta, SourceAnchor, SourcePassage};
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::ops::Range;
use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSelection {
    shelf_id: String,
    files: Vec<FileRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    query: Option<String>,
    #[serde(default)]
    pub(super) minutes: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct FileRef {
    id: String,
    hash: String,
    #[serde(default)]
    name: String,
}

impl FileSelection {
    pub(super) fn validate(&self) -> Result<()> {
        crate::ids::require_safe_id(&self.shelf_id)?;
        if let Some(query) = &self.query {
            ensure!(
                !self.minutes
                    && !query.trim().is_empty()
                    && query.chars().count() <= MAX_QUERY
                    && (1..=MAX_RESULTS).contains(&self.files.len()),
                "errors.invalidId"
            );
        } else {
            ensure!(self.files.len() == 1, "errors.invalidId");
        }
        for file in &self.files {
            crate::ids::require_safe_id(&file.id)?;
            ensure!(
                file.hash.len() <= 128 && file.name.len() <= crate::limits::PROMPT_MAX_CHARS,
                "errors.invalidId"
            );
        }
        Ok(())
    }

    pub(super) fn sources(
        &self,
        ctx: &Ctx,
        library: Option<&str>,
        upload: Option<&str>,
        budget: usize,
    ) -> Result<Vec<SourcePassage>> {
        let shelf = self.shelf_id.as_str();
        ensure!(
            Some(shelf) == library || Some(shelf) == upload,
            "errors.selectionChanged"
        );
        let checked = |file: &FileRef| {
            read_lock(&ctx.library)
                .document(shelf, &file.id)
                .filter(|doc| doc.status == DocStatus::Ready && doc.hash == file.hash)
                .ok_or_else(|| anyhow::anyhow!("errors.selectionChanged"))
        };
        let passages = if let Some(query) = self.query.as_deref() {
            let ids = self
                .files
                .iter()
                .map(|file| checked(file).map(|doc| doc.id))
                .collect::<Result<Vec<_>>>()?;
            let hits = crate::search::shelf::lookup(ctx, shelf, query, Some(&ids))?.hits;
            let mut passages = Vec::with_capacity(hits.len());
            for hit in hits {
                let mut source = hit.source;
                let anchor = source.anchor.as_ref().expect("search hits carry a quote");
                ensure!(
                    self.files
                        .iter()
                        .any(|file| file.id == source.document_id && file.hash == anchor.hash),
                    "errors.selectionChanged"
                );
                source.body = anchor.quote.clone();
                passages.push(source);
            }
            passages
        } else {
            let file = self
                .files
                .first()
                .ok_or_else(|| anyhow::anyhow!("errors.invalidId"))?;
            let doc = checked(file)?;
            if self.minutes {
                ensure!(
                    crate::voice::is_audio_file(Path::new(&doc.path)),
                    "errors.selectionChanged"
                );
                let text = std::fs::read_to_string(ctx.paths.extracted_path(shelf, &doc.id))?;
                checked(file)?;
                return transcript_sources(&doc, &text, budget);
            }
            let passages = focus::coverage_passages(ctx, shelf, &doc.id, budget);
            checked(file)?;
            passages
        };
        let kept = gate::take_passages(passages, budget);
        ensure!(!kept.is_empty(), "errors.selectionChanged");
        Ok(kept)
    }
}

/// Leave room on either side of the cue in the 24-second audio preview.
fn next_cue(text: &str, end: usize) -> Option<usize> {
    fn seconds(heading: &str) -> Option<u64> {
        heading
            .strip_prefix("## ")?
            .lines()
            .next()?
            .trim()
            .split(':')
            .try_fold(0_u64, |sum, part| {
                sum.checked_mul(60)?.checked_add(part.parse().ok()?)
            })
    }
    let first = seconds(text);
    let mut last = None;
    for (offset, _) in text[..end].match_indices("\n\n## ") {
        let start = offset + 2;
        if let Some((from, to)) = first.zip(seconds(&text[start..])) {
            if to.saturating_sub(from) >= 15 {
                return Some(start);
            }
        }
        last = Some(start);
    }
    if end < text.len() {
        last
    } else {
        None
    }
}

/// Preserve consecutive, time-stamped extracts. Sampling only the beginning
/// and end of a meeting can silently lose a decision in the middle.
pub(super) fn transcript_sources(
    doc: &DocumentMeta,
    text: &str,
    budget: usize,
) -> Result<Vec<SourcePassage>> {
    let max = budget
        .saturating_sub(doc.file_name.chars().count() + 64)
        .min(600);
    ensure!(
        max >= 128 && !text.trim().is_empty(),
        "errors.selectionChanged"
    );
    let mut sources = Vec::new();
    let mut start = 0;
    let mut start_char = 0;
    let mut section = None;
    while start < text.len() {
        let rest = &text[start..];
        let end = rest.char_indices().nth(max).map_or(rest.len(), |(i, _)| i);
        let bytes = next_cue(rest, end).unwrap_or_else(|| {
            if end == rest.len() {
                return end;
            }
            rest[..end]
                .char_indices()
                .rev()
                .take_while(|(i, _)| *i > end / 2)
                .find(|(_, ch)| ch.is_whitespace())
                .map_or(end, |(i, ch)| i + ch.len_utf8())
        });
        let body = rest[..bytes].trim_end();
        if let Some(time) = crate::voice::cue_before(body.lines().next().unwrap_or_default()) {
            section = Some(time);
        }
        if !body.trim().is_empty() {
            sources.push(SourcePassage {
                sid: String::new(),
                document_id: doc.id.clone(),
                shelf_id: doc.shelf_id.clone(),
                title: doc.file_name.clone(),
                section: section.clone(),
                page_start: None,
                page_end: None,
                path: doc.path.clone(),
                score: 1.,
                written_by_rebost: false,
                body: body.to_string(),
                anchor: Some(SourceAnchor {
                    hash: doc.hash.clone(),
                    quote: body.to_string(),
                    start_char: Some(start_char),
                    end_char: Some(start_char + body.chars().count() as u32),
                }),
            });
        }
        start += bytes;
        start_char += rest[..bytes].chars().count() as u32;
    }
    ensure!(!sources.is_empty(), "errors.selectionChanged");
    Ok(sources)
}

pub(super) fn chapters(sources: &[SourcePassage], budget: usize) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut used = 0;
    for (i, source) in sources.iter().enumerate() {
        let cost = gate::passage_cost(source);
        if used + cost > budget && i > start {
            out.push(start..i);
            start = i;
            used = 0;
        }
        used += cost;
    }
    if start < sources.len() {
        out.push(start..sources.len())
    }
    out
}

/// Split only at a source boundary so a retry never loses or repeats a cue.
pub(super) fn split_chapter(chapters: &mut Vec<Range<usize>>, index: usize) -> bool {
    let Some(range) = chapters.get_mut(index).filter(|r| r.len() > 1) else {
        return false;
    };
    let second = range.start + range.len() / 2..range.end;
    range.end = second.start;
    chapters.insert(index + 1, second);
    true
}

/// Read long meetings chronologically. Combine the original cited passages, never
/// generated summaries, as evidence for one set of minutes.
pub(super) async fn minutes_by_chapter(
    engine: &Arc<Engine>,
    ctx: &Ctx,
    turn: &mut PreparedTurn,
    question: &str,
    cancel: &Arc<AtomicBool>,
    emit: impl Fn(&str, serde_json::Value),
) -> Result<ChatOutput> {
    let mut sections = Vec::new();
    let mut evidence = Vec::new();
    let mut covered = true;
    let limit = answer_token_budget(ctx);
    let read = |sources: &[SourcePassage]| {
        let mut messages = turn.messages.clone();
        let user = messages.last_mut().expect("recording has a question");
        user.content = Some(format!("{}\n{question}", format_retrieved_context(sources)));
        async move {
            engine
                .chat_once(Round::Chapter, &messages, 0., limit, cancel)
                .await
        }
    };

    while let Some(range) = turn.chapters.get(sections.len()) {
        if cancel.load(Ordering::Relaxed) {
            return Ok(ChatOutput::default());
        }
        let sources = &turn.sources[range.clone()];
        let first = &sources[0];
        let time = first.section.as_deref().unwrap_or("0:00");
        emit(
            "status",
            json!({ "stage": "reading", "file": format!("{} · {time}", first.title) }),
        );
        let result = read(sources).await;
        if result
            .as_ref()
            .is_err_and(|e| e.is::<crate::engine::PromptTooLong>())
            && split_chapter(&mut turn.chapters, sections.len())
        {
            continue;
        }
        let reply = result?;
        if cancel.load(Ordering::Relaxed) {
            return Ok(ChatOutput::default());
        }
        let ids = sources.iter().map(|s| s.sid.clone()).collect::<Vec<_>>();
        let answer = sanitize_citations(&reply.answer, &ids);
        ensure!(!answer.trim().is_empty(), "empty generation");
        let before = evidence.len();
        evidence.extend(
            sources
                .iter()
                .filter(|s| answer.contains(&format!("[{}]", s.sid)))
                .cloned(),
        );
        covered &= evidence.len() > before;
        sections.push(format!("## {time}\n\n{}", answer.trim()));
    }

    // Keep timed sections if a pass has no citations or consolidation would
    // require dropping part of the evidence.
    let mut answer = sections.join("\n\n");
    if covered && super::tools::sources_cost(&evidence) <= turn.budget {
        emit("status", json!({ "stage": "thinking" }));
        match read(&evidence).await {
            Ok(reply) if !super::is_length_finish(reply.finish_reason.as_deref()) => {
                let ids = evidence.into_iter().map(|s| s.sid).collect::<Vec<_>>();
                let combined = sanitize_citations(&reply.answer, &ids);
                if super::has_valid_citation(&combined, &ids) {
                    answer = combined;
                }
            }
            Err(error) => log::warn!("combining meeting notes: {error:#}"),
            _ => {}
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Ok(ChatOutput::default());
    }
    emit("started", json!({}));
    emit("delta", json!({ "text": answer }));
    Ok(ChatOutput {
        answer,
        ..Default::default()
    })
}
