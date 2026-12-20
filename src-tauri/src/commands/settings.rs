//! Settings, privacy helpers, and diagnostics.

use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, State};

use super::{friendly, CmdResult};
use crate::core::Ctx;
use crate::engine::models::MachineProfile;
use crate::engine::{Engine, EngineStatus};
use crate::i18n::{AppLocale, UiLocalePref};
use crate::paths::Paths;
use crate::settings::{InstalledModel, TextSize, WebSearch};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub house_rules: String,
    pub onboarding_done: bool,
    pub active_model: Option<InstalledModel>,
    pub active_model_missing: bool,
    /// Installed AIs that are not in use, most recently used first.
    pub other_models: Vec<InstalledModel>,
    pub allow_online_research: bool,
    pub web_search: WebSearchView,
    pub text_size: TextSize,
    pub ui_locale: UiLocalePref,
    pub resolved_locale: AppLocale,
    pub models_folder: ModelsFolderView,
    /// Release line of this build ("1.4"), which What's new describes.
    pub release_line: String,
    /// Show What's new on launch: first launch of a new line after an update.
    pub whats_new_unseen: bool,
    pub voice: VoiceView,
    pub ocr: super::ocr::OcrView,
    pub policy: PolicyView,
    pub search: SearchView,
}

/// What the organization set, so Settings can show it can't be changed here.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PolicyView {
    pub online: bool,
    /// The AI, or the folder it is read from.
    pub ai: bool,
    pub models_folder: bool,
    pub updates_off: bool,
    /// A policy file that couldn't be read: Online and updates are off.
    pub unreadable: Option<String>,
}

/// Search by meaning in Settings.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchView {
    /// Both search models are downloaded and checked.
    pub installed: bool,
    pub size_bytes: u64,
}

/// The Voice row in Settings.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceView {
    pub enabled: bool,
    /// The model is downloaded and checked.
    pub installed: bool,
    /// Whisper language code; `None` works it out from the speech.
    pub language: Option<String>,
    pub model_name: &'static str,
    pub size_bytes: u64,
    /// This processor can run the voice model.
    pub supported: bool,
}

/// The web search choice without the Brave key, which never leaves the
/// backend.
#[derive(Serialize)]
#[serde(tag = "provider", rename_all = "lowercase")]
pub enum WebSearchView {
    You,
    Brave,
    Searxng { url: String },
}

impl From<&WebSearch> for WebSearchView {
    fn from(search: &WebSearch) -> Self {
        match search {
            WebSearch::You => Self::You,
            WebSearch::Brave { .. } => Self::Brave,
            WebSearch::Searxng { url } => Self::Searxng { url: url.clone() },
        }
    }
}

/// Where AIs are kept, for Settings and onboarding.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelsFolderView {
    pub path: String,
    /// A folder the person or the organization chose, not Rebost's own.
    pub custom: bool,
    /// The chosen folder can't be found (an unplugged drive).
    pub missing: bool,
    /// The latest folder change kept some old copies.
    pub kept_old_copies: bool,
}

pub(crate) fn settings_view(ctx: &Ctx) -> SettingsView {
    let models_dir = ctx.models_dir();
    let models_folder = ModelsFolderView {
        path: models_dir.to_string_lossy().into_owned(),
        custom: ctx.chosen_models_folder().is_some(),
        missing: ctx.models_folder_missing(),
        kept_old_copies: ctx
            .models_move_kept
            .load(std::sync::atomic::Ordering::Relaxed)
            > 0,
    };
    let ocr = super::ocr::ocr_view(ctx);
    let voice_ready = ctx.voice_ready();
    let settings = crate::core::read_lock(&ctx.settings);
    let resolved_locale = crate::i18n::resolve(
        settings.ui_locale,
        crate::i18n::system_locale_tag().as_deref(),
    );
    let active_model = ctx.active_model_in(&settings);
    let policy = &ctx.policy;
    SettingsView {
        house_rules: settings.house_rules.clone(),
        onboarding_done: settings.onboarding_done,
        active_model_missing: !models_folder.missing
            && active_model.is_some_and(|model| {
                models_dir
                    .join(&model.file)
                    .try_exists()
                    .is_ok_and(|exists| !exists)
            }),
        active_model: active_model.cloned(),
        // The person's own AIs wait for when the organization's choice goes.
        other_models: if policy.may_change_ai().is_ok() {
            settings.other_models.clone()
        } else {
            Vec::new()
        },
        allow_online_research: policy.online.unwrap_or(settings.allow_online_research),
        web_search: (&settings.web_search).into(),
        text_size: settings.text_size,
        ui_locale: settings.ui_locale,
        resolved_locale,
        models_folder,
        release_line: crate::settings::release_line(VERSION).to_string(),
        whats_new_unseen: settings.whats_new_unseen(VERSION),
        voice: VoiceView {
            enabled: voice_ready,
            installed: settings.voice_model.is_some(),
            language: settings.voice_language.clone(),
            model_name: crate::voice::MODEL.name,
            size_bytes: crate::voice::MODEL.size,
            supported: crate::voice::cpu_supported(),
        },
        ocr,
        policy: PolicyView {
            online: policy.online.is_some(),
            ai: policy.may_change_ai().is_err(),
            models_folder: policy.models_folder.is_some(),
            updates_off: policy.updates == Some(false),
            unreadable: policy
                .unreadable
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
        },
        search: SearchView {
            installed: settings.search_models,
            size_bytes: crate::semantic::MODELS.iter().map(|model| model.size).sum(),
        },
    }
}

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Return the settings the UI needs.
#[tauri::command]
pub fn settings_get(ctx: State<'_, Arc<Ctx>>) -> SettingsView {
    settings_view(&ctx)
}

/// Save House rules.
#[tauri::command]
pub fn settings_set_house_rules(ctx: State<'_, Arc<Ctx>>, text: String) -> CmdResult<()> {
    ctx.update_settings(|settings| {
        settings.house_rules =
            crate::limits::clip_chars(&text, crate::limits::HOUSE_RULES_MAX_CHARS)
    })
    .map_err(friendly)
}

/// Download the search models; every Shelf is then embedded in the background.
#[tauri::command]
pub async fn search_models_install(
    ctx: State<'_, Arc<Ctx>>,
    engine: State<'_, Arc<Engine>>,
) -> CmdResult<SettingsView> {
    for model in &crate::semantic::MODELS {
        if let Err(error) = engine.download_pinned(model).await {
            // Settings track the pair, so one file alone would be left behind.
            delete_search_models(&ctx);
            return Err(friendly(error));
        }
    }
    ctx.update_settings(|settings| settings.search_models = true)
        .map_err(friendly)?;
    ctx.semantic.wake();
    Ok(settings_view(&ctx))
}

/// Delete the search models. Search goes back to words alone; the passage
/// vectors stay for a later install.
#[tauri::command]
pub async fn search_models_remove(ctx: State<'_, Arc<Ctx>>) -> CmdResult<SettingsView> {
    if ctx.models_folder_missing() {
        return Err(friendly(crate::models_folder::MISSING));
    }
    ctx.update_settings(|settings| settings.search_models = false)
        .map_err(friendly)?;
    ctx.semantic.stop(&ctx).await;
    delete_search_models(&ctx);
    Ok(settings_view(&ctx))
}

fn delete_search_models(ctx: &Ctx) {
    let Ok(dir) = ctx.ready_models_dir() else {
        return;
    };
    for model in &crate::semantic::MODELS {
        if let Err(error) = std::fs::remove_file(dir.join(model.file)) {
            if error.kind() != std::io::ErrorKind::NotFound {
                log::warn!("could not remove {}: {error}", model.file);
            }
        }
    }
}

/// Allow Chat to look things up on the public web from this computer.
#[tauri::command]
pub fn settings_set_allow_online_research(
    ctx: State<'_, Arc<Ctx>>,
    enabled: bool,
) -> CmdResult<()> {
    if ctx.policy.online.is_some() {
        return Err(friendly(crate::policy::SET_BY_ORGANIZATION));
    }
    ctx.update_settings(|settings| settings.allow_online_research = enabled)
        .map_err(friendly)
}

/// Choose the search service Chat's web lookups ask besides Wikipedia.
#[tauri::command]
pub fn settings_set_web_search(
    ctx: State<'_, Arc<Ctx>>,
    search: WebSearch,
) -> CmdResult<SettingsView> {
    let search = search.checked()?;
    ctx.update_settings(|settings| settings.web_search = search)
        .map_err(friendly)?;
    Ok(settings_view(&ctx))
}

/// Window type size: default, or one of the two larger steps.
#[tauri::command]
pub fn settings_set_text_size(ctx: State<'_, Arc<Ctx>>, size: TextSize) -> CmdResult<()> {
    ctx.update_settings(|settings| settings.text_size = size)
        .map_err(friendly)
}

/// Follow the computer, or pin a shipped UI catalog. Rebuilds menus.
#[tauri::command]
pub fn settings_set_ui_locale(
    app: AppHandle,
    ctx: State<'_, Arc<Ctx>>,
    locale: UiLocalePref,
) -> CmdResult<SettingsView> {
    ctx.update_settings(|settings| settings.ui_locale = locale)
        .map_err(friendly)?;
    crate::i18n::apply(locale);
    crate::i18n::rebuild_menu(&app).map_err(friendly)?;
    Ok(settings_view(&ctx))
}

/// Mark first-run as done. A fresh install has nothing new to show.
#[tauri::command]
pub fn settings_finish_onboarding(ctx: State<'_, Arc<Ctx>>) -> CmdResult<()> {
    ctx.update_settings(|settings| {
        settings.onboarding_done = true;
        settings.last_seen_version = Some(VERSION.into());
    })
    .map_err(friendly)
}

/// What's new for this version was shown.
#[tauri::command]
pub fn settings_whats_new_seen(ctx: State<'_, Arc<Ctx>>) -> CmdResult<()> {
    ctx.update_settings(|settings| settings.last_seen_version = Some(VERSION.into()))
        .map_err(friendly)
}

pub(crate) fn require_reset_confirmation(confirmation: &str) -> CmdResult<()> {
    if confirmation.trim() != crate::reset::CONFIRMATION {
        return Err("errors.typeDelete".into());
    }
    Ok(())
}

/// Wipe app data on the next launch (same idea as `scripts/reset.sh`).
/// Requires typing DELETE. User Shelf files in `library/` stay.
#[tauri::command]
pub async fn settings_reset_workspace(
    app: AppHandle,
    ctx: State<'_, Arc<Ctx>>,
    engine: State<'_, Arc<Engine>>,
    confirmation: String,
) -> CmdResult<()> {
    require_reset_confirmation(&confirmation)?;
    crate::reset::mark_pending(ctx.paths.base()).map_err(friendly)?;
    crate::instance::mark_relaunch(ctx.paths.base()).map_err(friendly)?;
    engine.cancel_all_downloads();
    engine.stop().await;
    // `tauri dev` must exec this binary; request_restart() detaches from the CLI.
    #[cfg(debug_assertions)]
    {
        let _ = app;
        crate::reset::relaunch_current_exe();
    }
    #[cfg(not(debug_assertions))]
    {
        crate::host::restart(&app);
        Ok(())
    }
}

/// "Copy without personal information" — local replacement, no history.
#[tauri::command]
pub fn redact_text(ctx: State<'_, Arc<Ctx>>, text: String) -> String {
    ctx.pii.redact(&text)
}

/// True when the text contains recognized personal information.
#[tauri::command]
pub fn text_has_pii(ctx: State<'_, Arc<Ctx>>, text: String) -> bool {
    ctx.pii.contains_pii(&text)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostics {
    pub version: String,
    pub data_dir: String,
    pub engine_build: String,
    pub active_accelerator: Option<String>,
    pub last_engine_fallback: Option<String>,
    pub engine_state: EngineStatus,
    pub model: Option<InstalledModel>,
    pub index_records: u64,
    pub context_budget_chars: usize,
    pub benchmark: Option<crate::settings::BenchmarkResult>,
    pub machine: MachineProfile,
    /// Path only. The log itself can name local files; it is not sent to the UI.
    pub engine_log_path: String,
    pub engine_log_present: bool,
    pub supported_formats: Vec<String>,
    /// Why image support last failed to start this session.
    pub vision_error: Option<String>,
}

/// Local diagnostics for Settings (paths and counts, not log bodies).
#[tauri::command]
pub fn diagnostics(
    app: AppHandle,
    ctx: State<'_, Arc<Ctx>>,
    engine: State<'_, Arc<Engine>>,
) -> Diagnostics {
    let settings = crate::core::read_lock(&ctx.settings).clone();
    let log_path = ctx.paths.engine_log_path();
    let mut formats: Vec<String> = crate::ingest::extract::supported_extensions()
        .iter()
        .cloned()
        .collect();
    formats.sort();
    Diagnostics {
        version: app.package_info().version.to_string(),
        data_dir: ctx.paths.base().to_string_lossy().to_string(),
        engine_build: format!(
            "{} ({})",
            crate::engine::ENGINE_RELEASE,
            crate::engine::ENGINE_BUILD
        ),
        active_accelerator: engine.active_accelerator(),
        last_engine_fallback: engine.last_fallback(),
        engine_state: engine.status(),
        model: ctx.active_model_in(&settings).cloned(),
        index_records: ctx.search.num_docs(),
        context_budget_chars: ctx.context_budget(),
        benchmark: settings.benchmark.clone(),
        machine: MachineProfile::detect(&ctx.models_dir()),
        engine_log_path: log_path.to_string_lossy().to_string(),
        engine_log_present: log_path.is_file(),
        supported_formats: formats,
        vision_error: engine.vision_error(),
    }
}

pub(crate) fn require_engine_log(paths: &Paths) -> CmdResult<std::path::PathBuf> {
    let log_path = paths.engine_log_path();
    if !log_path.is_file() {
        return Err("errors.engineLogMissing".into());
    }
    Ok(log_path)
}

/// Open the engine log in the default app. Path is fixed; the UI never sends one.
#[tauri::command]
pub async fn open_engine_log(app: AppHandle, ctx: State<'_, Arc<Ctx>>) -> CmdResult<()> {
    let log_path = require_engine_log(&ctx.paths)?;
    crate::host::open(&app, log_path.to_string_lossy().to_string()).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_confirmation_must_be_delete() {
        assert_eq!(require_reset_confirmation("DELETE"), Ok(()));
        assert_eq!(require_reset_confirmation("  DELETE  "), Ok(()));
        assert_eq!(
            require_reset_confirmation("delete"),
            Err("errors.typeDelete".into())
        );
        assert_eq!(
            require_reset_confirmation(""),
            Err("errors.typeDelete".into())
        );
    }

    #[test]
    fn engine_log_open_requires_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        paths.ensure().unwrap();
        assert_eq!(
            require_engine_log(&paths),
            Err("errors.engineLogMissing".into())
        );
        std::fs::write(paths.engine_log_path(), "ok").unwrap();
        assert_eq!(require_engine_log(&paths).unwrap(), paths.engine_log_path());
    }
}
