//! Voice: turning it on and off, the spoken language, and dictation.

use std::sync::Arc;
use tauri::State;

use super::settings::{settings_view, SettingsView};
use super::{friendly, CmdResult};
use crate::core::{mutex_lock, read_lock, Ctx};
use crate::engine::Engine;
use crate::ingest::Ingestor;

/// Only the same recording that supplied the transcript can be previewed.
#[tauri::command]
pub async fn recording_clip(
    ctx: State<'_, Arc<Ctx>>,
    shelf_id: String,
    doc_id: String,
    hash: String,
    at_ms: u64,
) -> CmdResult<tauri::ipc::Response> {
    super::require_id(&shelf_id)?;
    super::require_id(&doc_id)?;
    let ctx = ctx.inner().clone();
    tokio::task::spawn_blocking(move || {
        let doc = read_lock(&ctx.library).cited_document(&shelf_id, &doc_id)?;
        let path = std::path::Path::new(&doc.path);
        if doc.status != crate::types::DocStatus::Ready
            || !crate::voice::is_audio_file(path)
            || doc.hash != hash
            || !crate::ingest::unchanged_file(&doc)
        {
            return Err("errors.selectionChanged".to_string());
        }
        super::ensure_shelf_path(&ctx, &doc.path)?;
        crate::voice::audio::clip_wav(path, at_ms)
            .map(tauri::ipc::Response::new)
            .map_err(friendly)
    })
    .await
    .map_err(friendly)?
}

/// Turn voice on, downloading the model the first time. Audio already on
/// a Shelf is read afterwards.
#[tauri::command]
pub async fn voice_turn_on(
    ctx: State<'_, Arc<Ctx>>,
    engine: State<'_, Arc<Engine>>,
    ingestor: State<'_, Ingestor>,
) -> CmdResult<SettingsView> {
    if read_lock(&ctx.settings).voice_model.is_none() {
        if !crate::voice::cpu_supported() {
            return Err(friendly("voice-cpu"));
        }
        let model = &crate::voice::MODEL;
        engine.download_pinned(model).await.map_err(friendly)?;
        ctx.update_settings(|settings| settings.voice_model = Some(model.file.into()))
            .map_err(friendly)?;
    }
    ctx.update_settings(|settings| settings.voice_enabled = true)
        .map_err(friendly)?;
    let ingestor = ingestor.inner().clone();
    tauri::async_runtime::spawn(async move { ingestor.sync_all(false).await });
    Ok(settings_view(&ctx))
}

/// Turn voice off and keep the model for later.
#[tauri::command]
pub fn voice_turn_off(ctx: State<'_, Arc<Ctx>>) -> CmdResult<SettingsView> {
    ctx.update_settings(|settings| settings.voice_enabled = false)
        .map_err(friendly)?;
    cancel_recording(&ctx);
    ctx.voice.unload();
    Ok(settings_view(&ctx))
}

/// Turn voice off and delete its model.
#[tauri::command]
pub fn voice_remove(ctx: State<'_, Arc<Ctx>>) -> CmdResult<SettingsView> {
    let dir = ctx.ready_models_dir().map_err(friendly)?;
    let mut removed = None;
    ctx.update_settings(|settings| {
        removed = settings.voice_model.take();
        settings.voice_enabled = false;
    })
    .map_err(friendly)?;
    cancel_recording(&ctx);
    ctx.voice.unload();
    if let Some(file) = removed {
        if let Err(error) = std::fs::remove_file(dir.join(&file)) {
            if error.kind() != std::io::ErrorKind::NotFound {
                log::warn!("could not remove {file}: {error}");
            }
        }
    }
    Ok(settings_view(&ctx))
}

/// `None` works the language out from the speech each time.
#[tauri::command]
pub fn voice_set_language(ctx: State<'_, Arc<Ctx>>, language: Option<String>) -> CmdResult<()> {
    if language
        .as_deref()
        .is_some_and(|code| rebost_whisper::language_id(code).is_none())
    {
        return Err(friendly("unknown language"));
    }
    ctx.update_settings(|settings| settings.voice_language = language)
        .map_err(friendly)
}

/// Start listening. Level events (`rebost://voice-level`) drive the meter.
#[tauri::command]
pub fn voice_dictate_start(ctx: State<'_, Arc<Ctx>>) -> CmdResult<()> {
    if !ctx.voice_ready() {
        return Err(friendly("voice-off"));
    }
    let mut recording = mutex_lock(&ctx.voice.recording);
    if recording.is_none() {
        *recording = Some(crate::voice::mic::start(ctx.events.clone()).map_err(friendly)?);
    }
    Ok(())
}

/// Stop listening and return what was said. The recording is dropped here.
#[tauri::command]
pub async fn voice_dictate_stop(ctx: State<'_, Arc<Ctx>>) -> CmdResult<String> {
    let recording = mutex_lock(&ctx.voice.recording)
        .take()
        .ok_or_else(|| friendly("nothing-heard"))?;
    let (model, language) = {
        let settings = read_lock(&ctx.settings);
        let model = settings
            .voice_model
            .clone()
            .ok_or_else(|| friendly("voice-off"))?;
        (
            ctx.models_dir().join(model),
            settings.voice_language.clone(),
        )
    };
    let ctx = ctx.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let samples = recording.finish();
        ctx.voice.dictate(&model, &samples, language.as_deref())
    })
    .await
    .map_err(friendly)?
    .map_err(friendly)
}

/// Stop listening and throw the recording away.
#[tauri::command]
pub fn voice_dictate_cancel(ctx: State<'_, Arc<Ctx>>) {
    cancel_recording(&ctx);
}

fn cancel_recording(ctx: &Ctx) {
    if let Some(recording) = mutex_lock(&ctx.voice.recording).take() {
        drop(recording.finish());
    }
}
