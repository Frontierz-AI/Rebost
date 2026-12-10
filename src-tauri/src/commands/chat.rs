//! Thread and chat commands.

use std::sync::Arc;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use super::shelves::{shelf_view, ShelfView};
use super::{friendly, require_id, require_optional_id, CmdResult};
use crate::chat::conversations::{Conversations, ThreadMeta, ThreadPage};
use crate::chat::organize::MoveBatch;
use crate::chat::save_doc::{self, DocFormat, SaveStatus, SavedDocument};
use crate::chat::thread_search::{self, ThreadSearchHit};
use crate::chat::ChatService;
use crate::core::Ctx;
use crate::engine::Engine;
use crate::shelf::watcher::WatcherHub;

/// List saved conversation threads.
#[tauri::command]
pub fn threads_list(ctx: State<'_, Arc<Ctx>>) -> Vec<ThreadMeta> {
    Conversations::list(&ctx.paths)
}

/// Search saved messages for the conversation list: one hit per conversation.
/// Async so the Tantivy read and snippet work stay off the main thread.
#[tauri::command]
pub async fn threads_search(
    ctx: State<'_, Arc<Ctx>>,
    query: String,
    limit: Option<u32>,
) -> CmdResult<Vec<ThreadSearchHit>> {
    let limit = limit.map_or(thread_search::DEFAULT_LIMIT, |limit| limit as usize);
    let ctx = ctx.inner().clone();
    tokio::task::spawn_blocking(move || thread_search::search(&ctx, &query, limit))
        .await
        .map_err(friendly)?
        .map_err(friendly)
}

/// Start a new thread, optionally scoped to a Shelf.
#[tauri::command]
pub fn thread_create(ctx: State<'_, Arc<Ctx>>, shelf_id: Option<String>) -> CmdResult<ThreadMeta> {
    require_optional_id(shelf_id.as_deref())?;
    Conversations::create(&ctx.paths, shelf_id).map_err(friendly)
}

/// Load a window of messages (latest first, then older via `beforeId`).
#[tauri::command]
pub fn thread_messages(
    ctx: State<'_, Arc<Ctx>>,
    thread_id: String,
    before_id: Option<String>,
) -> CmdResult<ThreadPage> {
    require_id(&thread_id)?;
    require_optional_id(before_id.as_deref())?;
    Ok(Conversations::page(
        &ctx.paths,
        &thread_id,
        before_id.as_deref(),
        crate::chat::conversations::THREAD_PAGE_SIZE,
    ))
}

/// Attach or detach a thread from a Shelf.
#[tauri::command]
pub fn thread_set_shelf(
    ctx: State<'_, Arc<Ctx>>,
    thread_id: String,
    shelf_id: Option<String>,
) -> CmdResult<()> {
    require_id(&thread_id)?;
    require_optional_id(shelf_id.as_deref())?;
    Conversations::set_shelf(&ctx.paths, &thread_id, shelf_id).map_err(friendly)
}

/// Rename a conversation. The first user message no longer overwrites it.
#[tauri::command]
pub fn thread_rename(ctx: State<'_, Arc<Ctx>>, thread_id: String, title: String) -> CmdResult<()> {
    require_id(&thread_id)?;
    Conversations::rename(&ctx.paths, &thread_id, &title).map_err(friendly)
}

/// Save the conversation as a Markdown file. False if the save dialog was cancelled.
#[tauri::command]
pub async fn thread_export(
    app: AppHandle,
    ctx: State<'_, Arc<Ctx>>,
    thread_id: String,
) -> CmdResult<bool> {
    require_id(&thread_id)?;
    let meta = Conversations::get(&ctx.paths, &thread_id).ok_or("thread not found")?;
    let messages = Conversations::messages(&ctx.paths, &thread_id);
    let markdown = crate::chat::conversations::thread_markdown(&meta.title, &messages);
    let file_name = format!(
        "{}.md",
        crate::chat::conversations::export_file_stem(&meta.title)
    );
    let Some(path) = app
        .dialog()
        .file()
        .set_title(rust_i18n::t!("chat.exportConversation").as_ref())
        .set_file_name(&file_name)
        .add_filter("Markdown", &["md"])
        .blocking_save_file()
    else {
        return Ok(false);
    };
    let path = path.into_path().map_err(friendly)?;
    let images: Vec<_> = messages
        .iter()
        .flat_map(|message| message.images.iter().map(|image| image.id.clone()))
        .collect();
    crate::chat::images::export(
        &ctx.paths,
        &thread_id,
        &images,
        path.parent().ok_or("invalid export path")?,
    )
    .map_err(friendly)?;
    std::fs::write(&path, markdown).map_err(friendly)?;
    Ok(true)
}

/// Hidden Shelf for files attached in this conversation.
#[tauri::command]
pub async fn thread_ensure_upload_shelf(
    ctx: State<'_, Arc<Ctx>>,
    watcher: State<'_, Arc<WatcherHub>>,
    thread_id: String,
) -> CmdResult<ShelfView> {
    require_id(&thread_id)?;
    if Conversations::get(&ctx.paths, &thread_id).is_none() {
        return Err("That item is no longer available.".into());
    }
    let shelf = {
        let mut library = crate::core::write_lock(&ctx.library);
        library
            .ensure_conversation_shelf(&ctx.paths, &thread_id)
            .map_err(friendly)?
    };
    Conversations::set_upload_shelf(&ctx.paths, &thread_id, shelf.id.clone()).map_err(friendly)?;
    watcher.rebuild();
    Ok(shelf_view(&shelf, super::stats_for(&ctx, &shelf.id)))
}

/// Delete a thread, its search records, and any conversation-only uploads.
#[tauri::command]
pub fn thread_delete(
    ctx: State<'_, Arc<Ctx>>,
    watcher: State<'_, Arc<WatcherHub>>,
    thread_id: String,
) -> CmdResult<()> {
    require_id(&thread_id)?;
    crate::chat::delete_thread(&ctx, &thread_id).map_err(friendly)?;
    watcher.rebuild();
    Ok(())
}

/// Send a message — returns immediately; `rebost://chat` events stream the
/// answer (`queued` while waiting or warming up). A second send waits until
/// the current answer finishes.
#[tauri::command]
pub fn chat_send(
    chat: State<'_, Arc<ChatService>>,
    thread_id: String,
    text: String,
    shelf_id: Option<String>,
    image_ids: Option<Vec<String>>,
) -> CmdResult<()> {
    require_id(&thread_id)?;
    require_optional_id(shelf_id.as_deref())?;
    let image_ids = image_ids.unwrap_or_default();
    if image_ids.len() > 4 {
        return Err(friendly("image-count"));
    }
    if (text.trim().is_empty() && image_ids.is_empty())
        || text.chars().count() > crate::limits::PROMPT_MAX_CHARS
    {
        return Err(rust_i18n::t!("errors.promptTooLong").to_string());
    }
    let chat = chat.inner().clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = chat
            .send_with_images(&thread_id, &text, shelf_id, &image_ids)
            .await
        {
            log::error!("chat send failed: {error:#}");
            chat.notify_send_failed(&thread_id, &super::map_user_error(&error.to_string()));
        }
    });
    Ok(())
}

/// Save one assistant answer as a document on the conversation's Shelf.
#[tauri::command]
pub async fn chat_save_message(
    ctx: State<'_, Arc<Ctx>>,
    chat: State<'_, Arc<ChatService>>,
    thread_id: String,
    message_id: String,
    format: Option<String>,
    file_name: Option<String>,
) -> CmdResult<SavedDocument> {
    require_id(&thread_id)?;
    require_id(&message_id)?;
    let thread = Conversations::get(&ctx.paths, &thread_id).ok_or("thread not found")?;
    let shelf_id = thread
        .shelf_id
        .clone()
        .filter(|id| save_doc::writable_shelf(&ctx, id).is_some())
        .ok_or_else(|| rust_i18n::t!("errors.saveNeedsShelf").to_string())?;
    let message = Conversations::messages(&ctx.paths, &thread_id)
        .into_iter()
        .find(|m| m.id == message_id && m.role == "assistant")
        .ok_or("That item is no longer available.")?;
    if message.text.trim().is_empty() {
        return Err(rust_i18n::t!("errors.saveEmpty").to_string());
    }
    let format = format
        .as_deref()
        .and_then(DocFormat::parse)
        .unwrap_or_default();
    let stem = file_name
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| save_doc::default_stem(&message.text, &thread.title));
    let (saved, job) = {
        let ctx = ctx.inner().clone();
        let message = message.clone();
        tokio::task::spawn_blocking(move || {
            save_doc::save_answer(
                &ctx,
                &shelf_id,
                &stem,
                format,
                &message.text,
                &message.sources,
            )
        })
        .await
        .map_err(friendly)?
    };
    save_doc::queue(chat.ingestor(), job);
    let stored = saved.clone();
    Conversations::update_message(&ctx.paths, &thread_id, &message_id, move |m| {
        m.saved = Some(stored);
    })
    .map_err(friendly)?;
    Ok(saved)
}

/// Remove a document an answer saved, and its entry on the Shelf.
#[tauri::command]
pub async fn chat_undo_save(
    ctx: State<'_, Arc<Ctx>>,
    thread_id: String,
    message_id: String,
) -> CmdResult<SavedDocument> {
    require_id(&thread_id)?;
    require_id(&message_id)?;
    let message = Conversations::messages(&ctx.paths, &thread_id)
        .into_iter()
        .find(|m| m.id == message_id)
        .ok_or("That item is no longer available.")?;
    let mut saved = message
        .saved
        .filter(|saved| saved.status == SaveStatus::Saved)
        .ok_or_else(|| rust_i18n::t!("errors.saveUndoFailed").to_string())?;
    {
        let ctx = ctx.inner().clone();
        let saved = saved.clone();
        tokio::task::spawn_blocking(move || save_doc::undo(&ctx, &saved))
            .await
            .map_err(friendly)?
            .map_err(|error| error.to_string())?;
    }
    saved.status = SaveStatus::Undone;
    let stored = saved.clone();
    Conversations::update_message(&ctx.paths, &thread_id, &message_id, move |m| {
        m.saved = Some(stored);
    })
    .map_err(friendly)?;
    Ok(saved)
}

/// Stop streaming the current answer.
#[tauri::command]
pub fn chat_cancel(chat: State<'_, Arc<ChatService>>, message_id: String) -> CmdResult<()> {
    require_id(&message_id)?;
    chat.cancel(&message_id);
    Ok(())
}

#[tauri::command]
pub fn chat_approve(request_id: String, allowed: bool) -> CmdResult<()> {
    require_id(&request_id)?;
    crate::chat::approval::resolve(&request_id, allowed);
    Ok(())
}

/// Put back the files an answer moved, where nothing has taken their place.
#[tauri::command]
pub async fn chat_undo_moves(
    ctx: State<'_, Arc<Ctx>>,
    thread_id: String,
    message_id: String,
) -> CmdResult<MoveBatch> {
    require_id(&thread_id)?;
    require_id(&message_id)?;
    let mut batch = Conversations::messages(&ctx.paths, &thread_id)
        .into_iter()
        .find(|m| m.id == message_id)
        .and_then(|m| m.moved)
        .filter(|batch| !batch.undone)
        .ok_or("That item is no longer available.")?;
    let batch = {
        let ctx = ctx.inner().clone();
        tokio::task::spawn_blocking(move || {
            crate::chat::organize::undo(&ctx, &mut batch);
            batch
        })
        .await
        .map_err(friendly)?
    };
    let stored = batch.clone();
    Conversations::update_message(&ctx.paths, &thread_id, &message_id, move |m| {
        m.moved = Some(stored);
    })
    .map_err(friendly)?;
    Ok(batch)
}

/// The composer was focused — start the engine in the background so the
/// first answer needs no wait ("Warming up…" otherwise).
#[tauri::command]
pub fn warm_engine(engine: State<'_, Arc<Engine>>) {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = engine.ensure_ready().await {
            log::warn!("warm engine: {error:#}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn send_and_cancel_reject_unsafe_ids() {
        assert!(require_id("../thread").is_err());
        assert!(require_id("a/b").is_err());
        assert!(require_optional_id(Some("..")).is_err());
        assert_eq!(require_optional_id(None), Ok(()));
        assert!(require_id("t_ab12cd").is_ok());
    }
}
