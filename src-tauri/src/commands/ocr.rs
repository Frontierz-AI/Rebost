//! OCR languages: the bundled ones, and those added from Settings.

use serde::Serialize;
use std::sync::Arc;
use tauri::State;

use super::settings::{settings_view, SettingsView};
use super::{friendly, CmdResult};
use crate::core::{read_lock, Ctx};
use crate::engine::download::DownloadTicket;
use crate::engine::Engine;
use crate::ingest::tessdata::{Pack, PACKS};
use crate::ingest::{Ingestor, Job, ProcessJob};
use crate::shelf::Library;
use crate::types::DocumentMeta;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrView {
    pub languages: Vec<OcrLanguageView>,
    /// Documents whose text came from OCR, which a new language may read
    /// better.
    pub scans: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrLanguageView {
    pub code: &'static str,
    pub tag: &'static str,
    pub size_bytes: u64,
    pub bundled: bool,
    pub installed: bool,
}

pub(super) fn ocr_view(ctx: &Ctx) -> OcrView {
    let installed = crate::ingest::extract::ocr_languages(ctx.extractor.tessdata_dir.as_deref());
    OcrView {
        languages: PACKS
            .iter()
            .map(|pack| OcrLanguageView {
                code: pack.code,
                tag: pack.tag,
                size_bytes: pack.size,
                bundled: pack.bundled,
                installed: pack.bundled || installed.iter().any(|code| code == pack.code),
            })
            .collect(),
        scans: scans(&read_lock(&ctx.library)).count(),
    }
}

/// Documents read with OCR, on every Shelf and in every conversation.
fn scans(library: &Library) -> impl Iterator<Item = &DocumentMeta> {
    library
        .shelves()
        .iter()
        .flat_map(|shelf| library.document_refs(&shelf.id))
        .filter(|doc| doc.ocr)
}

/// Download an OCR language and check it against its pinned SHA-256.
#[tauri::command]
pub async fn ocr_add_language(
    ctx: State<'_, Arc<Ctx>>,
    engine: State<'_, Arc<Engine>>,
    code: String,
) -> CmdResult<SettingsView> {
    let pack = Pack::addable(&code).ok_or("errors.invalidId")?;
    let dir = ctx
        .extractor
        .tessdata_dir
        .as_ref()
        .ok_or("errors.notAvailable")?;
    let ticket = DownloadTicket {
        kind: "ocr",
        id: format!("ocr:{}", pack.code),
        name: pack.tag.into(),
    };
    engine
        .download_checked(
            &pack.url(),
            &dir.join(pack.file_name()),
            ticket,
            pack.sha256,
            pack.size,
        )
        .await
        .map_err(friendly)?;
    Ok(settings_view(&ctx))
}

/// Delete an added OCR language. The bundled ones cannot be removed.
#[tauri::command]
pub fn ocr_remove_language(ctx: State<'_, Arc<Ctx>>, code: String) -> CmdResult<SettingsView> {
    let pack = Pack::addable(&code).ok_or("errors.invalidId")?;
    if let Some(dir) = &ctx.extractor.tessdata_dir {
        match std::fs::remove_file(dir.join(pack.file_name())) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err(friendly(error))
            }
            _ => {}
        }
    }
    Ok(settings_view(&ctx))
}

/// Read every document whose text came from OCR again, with the languages
/// installed now. Returns how many were queued.
#[tauri::command]
pub async fn ocr_read_scans_again(
    ctx: State<'_, Arc<Ctx>>,
    ingestor: State<'_, Ingestor>,
) -> CmdResult<usize> {
    let docs: Vec<DocumentMeta> = scans(&read_lock(&ctx.library)).cloned().collect();
    let queued = docs.len();
    for doc in docs {
        ingestor
            .enqueue(Job::Process(ProcessJob::reread(doc, true)))
            .await;
    }
    Ok(queued)
}
