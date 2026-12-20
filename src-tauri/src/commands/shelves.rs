//! Shelf, document, and file-manager commands.

use serde::Serialize;
use serde_json::json;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use super::{friendly, require_id, CmdResult};
use crate::chat::save_doc::{self, DocFormat, SavedDocument};
use crate::core::Ctx;
use crate::ingest::{Ingestor, Job, ProcessJob};
use crate::pii::Anonymized;
use crate::shelf::watcher::WatcherHub;
use crate::shelf::ThinkLevel;
use crate::types::{Card, DocumentMeta, ShelfStats, SourceType};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedView {
    pub source_id: String,
    pub path: String,
    pub label: String,
    /// False when the folder is not on this computer (unmounted volume).
    pub available: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShelfView {
    pub id: String,
    pub name: String,
    pub managed_path: String,
    pub linked_folders: Vec<LinkedView>,
    pub stats: ShelfStats,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    pub think_level: ThinkLevel,
    pub file_limit: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub queued: u32,
    pub names: Vec<String>,
    #[serde(default)]
    pub at_limit: bool,
    #[serde(default)]
    pub skipped_long: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddLinkedResult {
    pub shelf: ShelfView,
    pub queued: u32,
    pub at_limit: bool,
}

/// Paths the OS just offered via a native drop or file picker.
/// The webview cannot import a path that is not in this set.
pub struct PendingImports {
    paths: Mutex<HashSet<PathBuf>>,
}

impl PendingImports {
    pub fn new() -> Self {
        Self {
            paths: Mutex::new(HashSet::new()),
        }
    }

    pub fn admit(&self, paths: impl IntoIterator<Item = PathBuf>) {
        let mut set = crate::core::mutex_lock(&self.paths);
        for path in paths {
            set.insert(normalize_import_path(&path));
        }
    }

    /// Keep only requested paths that were admitted. A miss does not clear
    /// the rest of the set (a probe must not eat a real drop).
    pub fn take_allowed(&self, requested: Vec<PathBuf>) -> Vec<PathBuf> {
        let mut set = crate::core::mutex_lock(&self.paths);
        let mut out = Vec::new();
        for path in requested {
            let key = normalize_import_path(&path);
            if set.remove(&key) {
                out.push(path);
            }
        }
        out
    }

    fn admitted(&self, paths: Vec<PathBuf>) -> Vec<PathBuf> {
        let set = crate::core::mutex_lock(&self.paths);
        paths
            .into_iter()
            .filter(|path| set.contains(&normalize_import_path(path)))
            .collect()
    }
}

impl Default for PendingImports {
    fn default() -> Self {
        Self::new()
    }
}

fn normalize_import_path(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Inspect only OS-selected paths, before creating a conversation or copying files.
#[tauri::command]
pub async fn import_has_audio(
    pending: State<'_, PendingImports>,
    paths: Vec<PathBuf>,
) -> CmdResult<bool> {
    let paths = pending.admitted(paths);
    tokio::task::spawn_blocking(move || {
        paths.iter().any(|path| {
            if path.is_dir() {
                crate::shelf::scan_new_files(
                    path,
                    crate::shelf::DEFAULT_FILE_LIMIT,
                    &HashSet::new(),
                    true,
                )
                .files
                .iter()
                .any(|f| crate::voice::is_audio_file(f))
            } else {
                crate::voice::is_audio_file(path)
            }
        })
    })
    .await
    .map_err(friendly)
}

#[tauri::command]
pub fn discard_import(pending: State<'_, PendingImports>, paths: Vec<PathBuf>) {
    pending.take_allowed(paths);
}

pub(crate) fn shelf_view(shelf: &crate::shelf::Shelf, stats: ShelfStats) -> ShelfView {
    ShelfView {
        id: shelf.id.clone(),
        name: shelf.name.clone(),
        managed_path: shelf.managed_path.to_string_lossy().to_string(),
        linked_folders: shelf
            .linked_folders
            .iter()
            .map(|l| LinkedView {
                source_id: crate::ids::source_id(&l.path.to_string_lossy()),
                path: l.path.to_string_lossy().to_string(),
                label: l
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| l.path.to_string_lossy().to_string()),
                available: l.path.is_dir(),
            })
            .collect(),
        stats,
        thread_id: shelf.thread_id.clone(),
        think_level: shelf.think_level,
        file_limit: shelf.file_limit,
    }
}

pub(crate) fn stats_for(ctx: &Ctx, shelf_id: &str) -> ShelfStats {
    ctx.ingest_queue.with_waiting(
        shelf_id,
        crate::core::read_lock(&ctx.library).stats(shelf_id),
    )
}

/// On Shelves visits: Reading files older than five minutes that no worker
/// has (queued or reading) become Error. Waits for the startup sync, which
/// queues files the last session left Reading.
fn expire_stale_reading(ctx: &Ctx, shelf_id: &str) {
    if !ctx.ingest_queue.synced() {
        return;
    }
    let now = jiff::Timestamp::now();
    let changed = {
        let mut library = crate::core::write_lock(&ctx.library);
        let reading_ids: std::collections::HashSet<_> = library
            .documents(shelf_id)
            .into_iter()
            .filter(|d| d.status == crate::types::DocStatus::Reading)
            .map(|d| d.id)
            .collect();
        let changed = library.expire_stale_reading(shelf_id, now, |doc| {
            ctx.ingest_queue
                .in_flight(shelf_id, std::path::Path::new(&doc.path))
        });
        if changed > 0 {
            for doc in library.documents(shelf_id).into_iter().filter(|d| {
                reading_ids.contains(&d.id) && d.status == crate::types::DocStatus::Error
            }) {
                crate::ingest::emit_file_event(ctx, &doc);
            }
            if let Err(error) = library.save_documents(&ctx.paths, shelf_id) {
                log::error!("saving documents after stale reading expire: {error:#}");
            }
        }
        changed
    };
    if changed == 0 {
        return;
    }
    let stats = stats_for(ctx, shelf_id);
    ctx.events.emit(
        "rebost://shelf-stats",
        json!({ "shelfId": shelf_id, "stats": stats }),
    );
}

pub(crate) fn remove_shelf_inner(ctx: &Arc<Ctx>, shelf_id: &str) -> CmdResult<Vec<String>> {
    let doc_ids = {
        let mut library = crate::core::write_lock(&ctx.library);
        library
            .remove_shelf(&ctx.paths, shelf_id)
            .map_err(friendly)?
    };
    ctx.search.remove_shelf(shelf_id).map_err(friendly)?;
    crate::ingest::remove_documents(ctx, shelf_id, &doc_ids);
    Ok(doc_ids)
}

/// List shelves with stats.
#[tauri::command]
pub fn shelves_list(
    ctx: State<'_, Arc<Ctx>>,
    watcher: State<'_, Arc<WatcherHub>>,
) -> Vec<ShelfView> {
    watcher.rebuild();
    let ids: Vec<String> = crate::core::read_lock(&ctx.library)
        .visible_shelves()
        .map(|s| s.id.clone())
        .collect();
    for id in &ids {
        expire_stale_reading(&ctx, id);
    }
    let library = crate::core::read_lock(&ctx.library);
    library
        .visible_shelves()
        .map(|s| {
            shelf_view(
                s,
                ctx.ingest_queue.with_waiting(&s.id, library.stats(&s.id)),
            )
        })
        .collect()
}

/// One Shelf, including conversation-only upload shelves.
#[tauri::command]
pub fn shelf_get(ctx: State<'_, Arc<Ctx>>, shelf_id: String) -> CmdResult<ShelfView> {
    require_id(&shelf_id)?;
    let library = crate::core::read_lock(&ctx.library);
    let shelf = library.shelf(&shelf_id).ok_or("errors.notAvailable")?;
    Ok(shelf_view(
        shelf,
        ctx.ingest_queue
            .with_waiting(&shelf_id, library.stats(&shelf_id)),
    ))
}

/// Create a shelf under the configured root.
#[tauri::command]
pub async fn shelf_create(
    ctx: State<'_, Arc<Ctx>>,
    watcher: State<'_, Arc<WatcherHub>>,
    name: String,
) -> CmdResult<ShelfView> {
    let root = ctx.paths.library_dir();
    let shelf = {
        let mut library = crate::core::write_lock(&ctx.library);
        library
            .create_shelf(&ctx.paths, &name, &root)
            .map_err(friendly)?
    };
    watcher.rebuild();
    ctx.events.emit("rebost://shelves", json!({}));
    Ok(shelf_view(&shelf, stats_for(&ctx, &shelf.id)))
}

/// Remove a shelf and its indexed documents.
#[tauri::command]
pub async fn shelf_remove(
    ctx: State<'_, Arc<Ctx>>,
    watcher: State<'_, Arc<WatcherHub>>,
    shelf_id: String,
) -> CmdResult<()> {
    require_id(&shelf_id)?;
    ctx.ingest_queue.cancel_shelf(&shelf_id);
    remove_shelf_inner(&ctx, &shelf_id)?;
    watcher.rebuild();
    ctx.events.emit("rebost://shelves", json!({}));
    Ok(())
}

/// Rename a library Shelf. The folder on disk stays put.
#[tauri::command]
pub fn shelf_rename(
    ctx: State<'_, Arc<Ctx>>,
    shelf_id: String,
    name: String,
) -> CmdResult<ShelfView> {
    require_id(&shelf_id)?;
    let shelf = {
        let mut library = crate::core::write_lock(&ctx.library);
        library
            .rename_shelf(&ctx.paths, &shelf_id, &name)
            .map_err(friendly)?
    };
    ctx.events.emit("rebost://shelves", json!({}));
    Ok(shelf_view(&shelf, stats_for(&ctx, &shelf.id)))
}

/// How Chat looks through this Shelf.
#[tauri::command]
pub fn shelf_set_think_level(
    ctx: State<'_, Arc<Ctx>>,
    shelf_id: String,
    think_level: ThinkLevel,
) -> CmdResult<ShelfView> {
    require_id(&shelf_id)?;
    let shelf = {
        let mut library = crate::core::write_lock(&ctx.library);
        library
            .set_think_level(&shelf_id, think_level)
            .map_err(friendly)?
    };
    ctx.events.emit("rebost://shelves", json!({}));
    Ok(shelf_view(&shelf, stats_for(&ctx, &shelf.id)))
}

/// How many files this Shelf reads. Raising it reads files left unread
/// before; lowering it keeps every file and only stops new ones.
#[tauri::command]
pub fn shelf_set_file_limit(
    ctx: State<'_, Arc<Ctx>>,
    ingestor: State<'_, Ingestor>,
    shelf_id: String,
    file_limit: usize,
) -> CmdResult<ShelfView> {
    require_id(&shelf_id)?;
    let (shelf, raised) = {
        let mut library = crate::core::write_lock(&ctx.library);
        let previous = library.file_limit(&shelf_id);
        let shelf = library
            .set_file_limit(&shelf_id, file_limit)
            .map_err(friendly)?;
        (shelf, file_limit > previous)
    };
    if raised {
        let ingestor = ingestor.inner().clone();
        let id = shelf.id.clone();
        tauri::async_runtime::spawn(async move {
            ingestor.queue_unread(&id).await;
        });
    }
    ctx.events.emit("rebost://shelves", json!({}));
    Ok(shelf_view(&shelf, stats_for(&ctx, &shelf.id)))
}

/// "Add folder from this computer" — folder picker + link + scan.
#[tauri::command]
pub async fn shelf_add_linked(
    app: AppHandle,
    ctx: State<'_, Arc<Ctx>>,
    ingestor: State<'_, Ingestor>,
    watcher: State<'_, Arc<WatcherHub>>,
    shelf_id: String,
) -> CmdResult<Option<AddLinkedResult>> {
    require_id(&shelf_id)?;
    let Some(folder) = app.dialog().file().blocking_pick_folder() else {
        return Ok(None);
    };
    let folder: PathBuf = folder.into_path().map_err(friendly)?;
    let folder = folder.canonicalize().unwrap_or(folder);
    let shelf = {
        let mut library = crate::core::write_lock(&ctx.library);
        library
            .add_linked_folder(&shelf_id, &folder)
            .map_err(friendly)?
    };
    watcher.rebuild();
    let source_id = crate::ids::source_id(&folder.to_string_lossy());
    let label = folder
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let outcome = ingestor
        .sync_source(
            &shelf_id,
            &source_id,
            SourceType::Linked,
            &label,
            &folder,
            false,
        )
        .await;
    ctx.events.emit("rebost://shelves", json!({}));
    Ok(Some(AddLinkedResult {
        shelf: shelf_view(&shelf, stats_for(&ctx, &shelf.id)),
        queued: outcome.new_files as u32,
        at_limit: outcome.at_limit,
    }))
}

/// Unlink a folder from a shelf.
#[tauri::command]
pub async fn shelf_remove_source(
    ctx: State<'_, Arc<Ctx>>,
    watcher: State<'_, Arc<WatcherHub>>,
    shelf_id: String,
    source_id: String,
) -> CmdResult<()> {
    require_id(&shelf_id)?;
    require_id(&source_id)?;
    ctx.ingest_queue.cancel_source(&shelf_id, &source_id);
    let doc_ids = {
        let mut library = crate::core::write_lock(&ctx.library);
        let ids = library
            .remove_linked_folder(&shelf_id, &source_id)
            .map_err(friendly)?;
        if let Err(error) = library.save_documents(&ctx.paths, &shelf_id) {
            log::error!("saving document registry for {shelf_id}: {error:#}");
        }
        ids
    };
    crate::ingest::remove_documents(&ctx, &shelf_id, &doc_ids);
    watcher.rebuild();
    ctx.events.emit("rebost://shelves", json!({}));
    Ok(())
}

/// Copy dropped or picked files into a Shelf. `dropped` must already be
/// trusted (native drop, picker, or an allowlisted `shelf_import_paths`).
async fn import_copied_paths(
    ctx: &Ctx,
    ingestor: &Ingestor,
    shelf_id: String,
    dropped: Vec<PathBuf>,
) -> CmdResult<ImportResult> {
    if dropped.is_empty() {
        return Ok(ImportResult {
            queued: 0,
            names: Vec::new(),
            at_limit: false,
            skipped_long: 0,
        });
    }
    let shelf = crate::core::read_lock(&ctx.library)
        .shelf(&shelf_id)
        .cloned()
        .ok_or("errors.notAvailable")?;
    let remaining = crate::ingest::remaining_file_slots(ctx, &shelf_id);
    let copied = {
        let shelf = shelf.clone();
        let voice = ctx.voice_ready();
        tokio::task::spawn_blocking(move || {
            crate::shelf::import_into_shelf(&shelf, &dropped, remaining, voice)
        })
        .await
        .map_err(friendly)?
        .map_err(friendly)?
    };
    let mut queued = 0u32;
    let mut names = Vec::new();
    for file in &copied.files {
        let rel = file
            .strip_prefix(&shelf.managed_path)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| file.to_string_lossy().to_string());
        ingestor
            .enqueue(Job::Process(ProcessJob::imported(
                &shelf_id,
                file.clone(),
                rel,
            )))
            .await;
        if let Some(name) = file.file_name() {
            names.push(name.to_string_lossy().to_string());
        }
        queued += 1;
    }
    Ok(ImportResult {
        queued,
        names,
        at_limit: copied.at_limit,
        skipped_long: copied.skipped_long,
    })
}

/// Import files the OS just dropped or the picker just returned.
#[tauri::command]
pub async fn shelf_import_paths(
    ctx: State<'_, Arc<Ctx>>,
    ingestor: State<'_, Ingestor>,
    pending: State<'_, PendingImports>,
    shelf_id: String,
    paths: Vec<String>,
) -> CmdResult<ImportResult> {
    require_id(&shelf_id)?;
    if crate::core::read_lock(&ctx.library)
        .shelf(&shelf_id)
        .is_none()
    {
        return Err("errors.notAvailable".into());
    }
    let dropped = pending.take_allowed(paths.into_iter().map(PathBuf::from).collect());
    import_copied_paths(&ctx, &ingestor, shelf_id, dropped).await
}

/// File picker with no Shelf yet — used so Chat can cancel before creating
/// a conversation upload Shelf.
#[tauri::command]
pub async fn pick_files(
    app: AppHandle,
    pending: State<'_, PendingImports>,
    engine: State<'_, Arc<crate::engine::Engine>>,
    images_only: bool,
    documents_only: bool,
) -> CmdResult<Option<Vec<String>>> {
    let vision = !documents_only && engine.vision_limits().is_some();
    if images_only && !vision {
        return Err(friendly("image-unavailable"));
    }
    let mut extensions: Vec<&str> = if images_only {
        Vec::new()
    } else {
        crate::ingest::extract::supported_extensions()
            .iter()
            .map(String::as_str)
            .collect()
    };
    if !images_only {
        extensions.extend(crate::voice::AUDIO_EXTENSIONS);
    }
    extensions.sort_unstable();
    if vision {
        extensions.extend(["png", "jpg", "jpeg"]);
    }
    let Some(files) = app
        .dialog()
        .file()
        .add_filter(rust_i18n::t!("chat.addFiles"), &extensions)
        .blocking_pick_files()
    else {
        return Ok(None);
    };
    let paths: Vec<PathBuf> = files
        .into_iter()
        .filter_map(|f| f.into_path().ok())
        .collect();
    pending.admit(paths.iter().cloned());
    Ok(Some(
        paths
            .into_iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect(),
    ))
}

/// List documents in a shelf, newest first.
#[tauri::command]
pub fn shelf_documents(ctx: State<'_, Arc<Ctx>>, shelf_id: String) -> CmdResult<Vec<DocumentMeta>> {
    require_id(&shelf_id)?;
    expire_stale_reading(&ctx, &shelf_id);
    let mut docs = crate::core::read_lock(&ctx.library).documents(&shelf_id);
    docs.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(docs)
}

/// Find passages without starting or downloading a chat model.
#[tauri::command]
pub async fn shelf_search(
    ctx: State<'_, Arc<Ctx>>,
    shelf_id: String,
    query: String,
    documents: Option<Vec<String>>,
) -> CmdResult<crate::search::shelf::ShelfResults> {
    require_id(&shelf_id)?;
    let ctx = ctx.inner().clone();
    tokio::task::spawn_blocking(move || {
        crate::search::shelf::lookup(&ctx, &shelf_id, &query, documents.as_deref())
    })
    .await
    .map_err(friendly)?
    .map_err(friendly)
}

/// Read the cached card for a document.
#[tauri::command]
pub fn document_card(
    ctx: State<'_, Arc<Ctx>>,
    shelf_id: String,
    doc_id: String,
) -> CmdResult<Card> {
    require_id(&shelf_id)?;
    require_id(&doc_id)?;
    crate::ingest::card::read_card(&ctx.paths.card_path(&shelf_id, &doc_id)).map_err(friendly)
}

/// Read a window of extracted text for the source panel or drawer.
#[tauri::command]
pub async fn document_text(
    ctx: State<'_, Arc<Ctx>>,
    shelf_id: String,
    doc_id: String,
    start_char: Option<u32>,
    page: Option<u32>,
    section: Option<String>,
    around: Option<String>,
    source_hash: Option<String>,
) -> CmdResult<crate::ingest::excerpt::DocumentExcerpt> {
    require_id(&shelf_id)?;
    require_id(&doc_id)?;
    let doc = {
        let library = crate::core::read_lock(&ctx.library);
        if source_hash.is_some() {
            library.cited_document(&shelf_id, &doc_id)?
        } else {
            library
                .document(&shelf_id, &doc_id)
                .ok_or("source-missing")?
        }
    };
    if doc.status != crate::types::DocStatus::Ready {
        return Err("source-missing".into());
    }
    let text = tokio::fs::read_to_string(ctx.paths.extracted_path(&shelf_id, &doc.id))
        .await
        .map_err(|_| "source-missing".to_string())?;
    let version_changed = source_hash.is_some_and(|hash| doc.hash != hash);
    let start_char = if version_changed && around.is_some() {
        None
    } else {
        start_char
    };
    let mut around = around.filter(|s| !s.trim().is_empty());
    if around.is_none() && start_char.is_none() {
        around = ctx.search.passage_needle(&doc.id, page, section.as_deref());
    }
    let mut excerpt = crate::ingest::excerpt::from_text(
        &text,
        start_char,
        &crate::ingest::excerpt::LocateHint {
            page,
            pages: doc.pages,
            section,
            around,
        },
    );
    excerpt.version_changed = version_changed;
    excerpt.path = Some(doc.path);
    Ok(excerpt)
}

/// What an anonymized copy of a document says, and the hash of the text it
/// was made from: a file read again keeps its hash but not always its text.
#[derive(Serialize)]
pub struct AnonymizePreview {
    hash: String,
    #[serde(flatten)]
    copy: Anonymized,
}

/// A ready document's full text, cut at its personal information, with
/// placeholders in the UI language.
fn anonymized(
    ctx: &Ctx,
    shelf_id: &str,
    doc_id: &str,
) -> CmdResult<(DocumentMeta, AnonymizePreview)> {
    let doc = crate::core::read_lock(&ctx.library)
        .document(shelf_id, doc_id)
        .filter(|doc| doc.status == crate::types::DocStatus::Ready)
        .ok_or("errors.notAvailable")?;
    let text =
        std::fs::read_to_string(ctx.paths.extracted_path(shelf_id, &doc.id)).map_err(friendly)?;
    let copy = ctx.pii.anonymize(&text, |category| {
        let key = format!("anonymize.labels.{category}");
        rust_i18n::t!(&key).into_owned()
    });
    let hash = crate::ids::content_hash(text.as_bytes());
    Ok((doc, AnonymizePreview { hash, copy }))
}

#[tauri::command]
pub async fn document_anonymize_preview(
    ctx: State<'_, Arc<Ctx>>,
    shelf_id: String,
    doc_id: String,
) -> CmdResult<AnonymizePreview> {
    require_id(&shelf_id)?;
    require_id(&doc_id)?;
    let ctx = ctx.inner().clone();
    tokio::task::spawn_blocking(move || Ok(anonymized(&ctx, &shelf_id, &doc_id)?.1))
        .await
        .map_err(friendly)?
}

/// Write the copy of the previewed text to the Shelf's own folder, with
/// every item replaced except those in `off`, and register it like any file
/// Rebost writes.
fn save_anonymized(
    ctx: &Ctx,
    shelf_id: &str,
    doc_id: &str,
    hash: &str,
    off: &[usize],
    format: DocFormat,
) -> CmdResult<(SavedDocument, Option<ProcessJob>)> {
    if !matches!(format, DocFormat::Docx | DocFormat::Md) {
        return Err("errors.invalidId".into());
    }
    let (doc, preview) = anonymized(ctx, shelf_id, doc_id)?;
    if preview.hash != hash {
        return Err("errors.fileChanged".into());
    }
    let name = Path::new(&doc.file_name).file_stem().unwrap_or_default();
    let stem = save_doc::sanitize_stem(&rust_i18n::t!(
        "anonymize.fileName",
        name = name.to_string_lossy()
    ));
    let bytes = save_doc::render(&preview.copy.text(off), format, &stem).map_err(friendly)?;
    save_doc::write_to_shelf(ctx, shelf_id, &stem, format, &bytes).map_err(friendly)
}

/// The saved file's name.
#[tauri::command]
pub async fn document_anonymize_save(
    ctx: State<'_, Arc<Ctx>>,
    ingestor: State<'_, Ingestor>,
    shelf_id: String,
    doc_id: String,
    hash: String,
    off: Vec<usize>,
    format: DocFormat,
) -> CmdResult<String> {
    require_id(&shelf_id)?;
    require_id(&doc_id)?;
    let ctx = ctx.inner().clone();
    let (saved, job) = tokio::task::spawn_blocking(move || {
        save_anonymized(&ctx, &shelf_id, &doc_id, &hash, &off, format)
    })
    .await
    .map_err(friendly)??;
    save_doc::queue(Some(ingestor.inner()), job);
    Ok(saved.file_name)
}

/// Force a document through ingest again.
#[tauri::command]
pub async fn document_reprocess(
    ctx: State<'_, Arc<Ctx>>,
    ingestor: State<'_, Ingestor>,
    shelf_id: String,
    doc_id: String,
) -> CmdResult<()> {
    require_id(&shelf_id)?;
    require_id(&doc_id)?;
    let doc = crate::core::read_lock(&ctx.library)
        .document(&shelf_id, &doc_id)
        .ok_or("errors.notAvailable")?;
    ingestor
        .enqueue(Job::Process(ProcessJob::reread(doc, true)))
        .await;
    Ok(())
}

/// Queue every failed file on a Shelf for another read (Resume on Sync error).
#[tauri::command]
pub async fn shelf_retry_failed(
    ctx: State<'_, Arc<Ctx>>,
    ingestor: State<'_, Ingestor>,
    shelf_id: String,
) -> CmdResult<u32> {
    require_id(&shelf_id)?;
    let docs: Vec<_> = crate::core::read_lock(&ctx.library)
        .documents(&shelf_id)
        .into_iter()
        .filter(|doc| doc.status == crate::types::DocStatus::Error)
        .collect();
    let queued = docs.len() as u32;
    for doc in docs {
        ingestor
            .enqueue(Job::Process(ProcessJob::reread(doc, true)))
            .await;
    }
    Ok(queued)
}

pub(crate) fn ensure_shelf_path(ctx: &Ctx, path: &str) -> CmdResult<()> {
    if !crate::core::read_lock(&ctx.library).allows_open_path(std::path::Path::new(path)) {
        return Err("errors.notInShelf".into());
    }
    Ok(())
}

/// Open a shelf file in the system default app.
#[tauri::command]
pub async fn open_original(
    app: AppHandle,
    ctx: State<'_, Arc<Ctx>>,
    path: String,
) -> CmdResult<()> {
    ensure_shelf_path(&ctx, &path)?;
    crate::host::open(&app, path).await
}

/// Reveal a shelf file in Finder or Explorer.
#[tauri::command]
pub fn reveal_item(app: AppHandle, ctx: State<'_, Arc<Ctx>>, path: String) -> CmdResult<()> {
    ensure_shelf_path(&ctx, &path)?;
    app.opener().reveal_item_in_dir(path).map_err(friendly)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::NoopEvents;
    use crate::ingest::extract::ExtractorSettings;
    use crate::paths::Paths;
    use std::sync::Arc;

    fn test_ctx() -> (tempfile::TempDir, Arc<Ctx>) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path().join("appdata"));
        let ctx = Ctx::new(paths, Arc::new(NoopEvents), ExtractorSettings::default()).unwrap();
        (dir, ctx)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_anonymized_copy_is_saved_beside_the_original_and_read_like_any_file() {
        let (dir, ctx) = test_ctx();
        let shelf = {
            let mut library = crate::core::write_lock(&ctx.library);
            library
                .create_shelf(&ctx.paths, "Legal", &dir.path().join("Rebost"))
                .unwrap()
        };
        let original = shelf.managed_path.join("Contract.md");
        std::fs::write(
            &original,
            "Name: Ana García\nEmail: ana@example.com\n\nAna García signs.\n",
        )
        .unwrap();
        let job = ProcessJob::imported(&shelf.id, original.clone(), "Contract.md".into());
        crate::ingest::process_file(&ctx, &job).await.unwrap();
        let doc = crate::core::read_lock(&ctx.library)
            .find_document_by_path(&shelf.id, &original)
            .unwrap();

        assert_eq!(
            save_anonymized(&ctx, &shelf.id, &doc.id, "old", &[], DocFormat::Md).map(|_| ()),
            Err("errors.fileChanged".into())
        );
        let hash = anonymized(&ctx, &shelf.id, &doc.id).unwrap().1.hash;
        let (saved, job) =
            save_anonymized(&ctx, &shelf.id, &doc.id, &hash, &[1], DocFormat::Md).unwrap();
        assert_eq!(saved.file_name, "Contract (anonymized).md");
        let path = shelf.managed_path.join(&saved.file_name);
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.starts_with("Name: [Person 1]"), "{written}");
        assert!(written.contains("Email: ana@example.com"), "{written}");
        assert!(written.contains("[Person 1] signs."), "{written}");
        assert!(!written.contains("García"), "{written}");
        crate::ingest::process_file(&ctx, &job.unwrap())
            .await
            .unwrap();
        let copy = crate::core::read_lock(&ctx.library)
            .document(&shelf.id, saved.document_id.as_deref().unwrap())
            .unwrap();
        assert!(copy.written_by_rebost);
        assert_eq!(copy.status, crate::types::DocStatus::Ready, "{copy:?}");
        assert_eq!(copy.pii_categories.get("email"), Some(&1));
        assert_eq!(copy.pii_categories.get("name"), None);
    }

    #[test]
    fn open_and_reveal_reject_paths_outside_a_shelf() {
        let (dir, ctx) = test_ctx();
        let root = dir.path().join("Rebost");
        let shelf = {
            let mut library = crate::core::write_lock(&ctx.library);
            library.create_shelf(&ctx.paths, "Legal", &root).unwrap()
        };
        let inside = shelf.managed_path.join("contract.md");
        std::fs::write(&inside, "x").unwrap();
        assert_eq!(ensure_shelf_path(&ctx, &inside.to_string_lossy()), Ok(()));
        assert_eq!(
            ensure_shelf_path(&ctx, "/tmp/not-in-a-shelf.md"),
            Err("errors.notInShelf".into())
        );
    }

    #[test]
    fn stale_reading_waits_for_the_startup_sync() {
        let (dir, ctx) = test_ctx();
        let shelf = {
            let mut library = crate::core::write_lock(&ctx.library);
            library
                .create_shelf(&ctx.paths, "Scans", &dir.path().join("Rebost"))
                .unwrap()
        };
        let path = shelf.managed_path.join("scan.pdf");
        let hour_ago =
            crate::timestamps::format(jiff::Timestamp::now() - jiff::SignedDuration::from_hours(1));
        crate::core::write_lock(&ctx.library).upsert_document(DocumentMeta {
            updated_at: hour_ago,
            ..ProcessJob::imported(&shelf.id, path.clone(), "scan.pdf".into())
                .metadata("d_scan".into())
        });
        let status = || {
            crate::core::read_lock(&ctx.library)
                .document(&shelf.id, "d_scan")
                .unwrap()
                .status
        };
        // Launch: left Reading by the last session, not queued yet.
        expire_stale_reading(&ctx, &shelf.id);
        assert_eq!(status(), crate::types::DocStatus::Reading);
        // The startup sync queued it again.
        let epoch = ctx.ingest_queue.stamp();
        assert!(ctx
            .ingest_queue
            .try_queue(&shelf.id, "imported", path.clone(), false, epoch));
        ctx.ingest_queue.mark_synced();
        expire_stale_reading(&ctx, &shelf.id);
        assert_eq!(status(), crate::types::DocStatus::Reading);
        // Nothing has it any more: it really is stuck.
        ctx.ingest_queue.start(&shelf.id, &path, epoch);
        expire_stale_reading(&ctx, &shelf.id);
        assert_eq!(status(), crate::types::DocStatus::Error);
    }

    #[test]
    fn document_commands_reject_traversal_ids() {
        assert!(require_id("../etc").is_err());
        assert!(require_id("s_ok").is_ok());
    }

    #[test]
    fn pending_imports_only_release_admitted_paths() {
        let pending = PendingImports::new();
        let dir = tempfile::tempdir().unwrap();
        let allowed = dir.path().join("ok.txt");
        let other = dir.path().join("other.txt");
        std::fs::write(&allowed, "a").unwrap();
        std::fs::write(&other, "b").unwrap();
        pending.admit(std::iter::once(allowed.clone()));
        let got = pending.take_allowed(vec![other.clone(), allowed.clone()]);
        assert_eq!(got, vec![allowed.clone()]);
        assert!(pending.take_allowed(vec![allowed]).is_empty());
    }

    #[test]
    fn pending_imports_miss_does_not_clear_admitted() {
        let pending = PendingImports::new();
        let dir = tempfile::tempdir().unwrap();
        let allowed = dir.path().join("ok.txt");
        let other = dir.path().join("other.txt");
        std::fs::write(&allowed, "a").unwrap();
        std::fs::write(&other, "b").unwrap();
        pending.admit(std::iter::once(allowed.clone()));
        assert!(pending.take_allowed(vec![other]).is_empty());
        let remaining = pending.take_allowed(vec![allowed.clone()]);
        assert_eq!(remaining, vec![allowed]);
    }
}
