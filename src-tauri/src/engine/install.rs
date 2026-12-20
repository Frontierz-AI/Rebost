//! Model download + switch-over.
//!
//! The previous AI stays usable while the new file downloads, and stays
//! installed afterwards so the person can switch back. Reinstalling the same
//! AI replaces its file only after the new process is Ready. A failed start
//! rolls back.

use anyhow::{anyhow, Result};
use serde_json::json;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use super::download::{self, PinnedFile};
use super::models;
use super::{Engine, EngineState};
use crate::settings::{BenchmarkResult, InstalledModel};

/// `NoModel` detail once an AI downloaded but did not start, kept until the
/// next install or start sets another status.
pub const START_FAILED: &str = "ai-didnt-start";

struct PreviousAi {
    model: InstalledModel,
    benchmark: Option<BenchmarkResult>,
    context_budget_chars: Option<usize>,
}

/// A model is installed only after all components have downloaded and the engine is ready.
struct InstallEvents {
    events: Arc<dyn crate::core::Events>,
    offset: u64,
    total: Option<u64>,
}
impl crate::core::Events for InstallEvents {
    fn emit(&self, event: &str, mut payload: serde_json::Value) {
        if event == "rebost://download" {
            payload["done"] = json!(false);
            if let Some(received) = payload["received"].as_u64() {
                payload["received"] = json!(self.offset.saturating_add(received));
            }
            if let Some(total) = self.total {
                payload["total"] = json!(total);
            }
        }
        self.events.emit(event, payload);
    }
}

impl Engine {
    pub fn cancel_download(&self, id: &str) {
        if let Some(control) = crate::core::mutex_lock(&self.downloads).get(id) {
            control.request_cancel();
        }
    }

    pub fn skip_download_verify(&self, id: &str) {
        if let Some(control) = crate::core::mutex_lock(&self.downloads).get(id) {
            control.request_skip_verify();
        }
    }

    pub fn cancel_all_downloads(&self) {
        for control in crate::core::mutex_lock(&self.downloads).values() {
            control.request_cancel();
        }
    }

    /// Download and switch to a model. Chat keeps the previous AI until the
    /// new process is Ready. An AI that is already installed is switched to
    /// without downloading it again.
    pub async fn install_model(
        self: &Arc<Self>,
        source: &str,
        reference: &str,
        display_name: &str,
        license: Option<String>,
    ) -> Result<()> {
        self.ctx.policy.may_change_ai()?;
        let _install = self.install_lock.lock().await;
        let source = models::normalize_source(source)?;
        models::validate_reference(source, reference)?;
        if self.ctx.models_folder_missing() {
            return Err(anyhow!(crate::models_folder::MISSING));
        }

        let ticket = download::DownloadTicket {
            kind: "model",
            id: format!("model:{reference}"),
            name: display_name.to_string(),
        };
        let control = download::DownloadControl::new();
        crate::core::mutex_lock(&self.downloads).insert(ticket.id.clone(), control.clone());
        let had_model = self.active_model().is_some();
        if !had_model {
            self.set_status(EngineState::Downloading, Some(display_name.to_string()));
        }
        self.ctx.events.emit(
            "rebost://download",
            json!({
                "kind": "model",
                "id": ticket.id,
                "name": display_name,
                "received": 0,
                "total": null,
                "done": false,
            }),
        );

        let models_dir = self.ctx.models_dir();
        let installed = crate::core::read_lock(&self.ctx.settings)
            .other_models
            .iter()
            .find(|model| same_ai(model, source, reference))
            .map(|model| model.file.clone())
            .filter(|file| models_dir.join(file).is_file());
        let result = match installed {
            Some(file) => self.switch_to(&file).await,
            None => {
                self.download_and_switch(
                    &ticket,
                    &control,
                    source,
                    reference,
                    display_name,
                    license,
                )
                .await
            }
        };
        crate::core::mutex_lock(&self.downloads).remove(&ticket.id);
        if result.is_err() && self.status().state == EngineState::Downloading {
            self.set_status(EngineState::NoModel, None);
        }
        if result.is_ok() {
            self.ctx.events.emit(
                "rebost://download",
                json!({ "kind": ticket.kind, "id": ticket.id, "name": ticket.name, "done": true }),
            );
        }
        result
    }

    async fn download_and_switch(
        self: &Arc<Self>,
        ticket: &download::DownloadTicket,
        control: &download::DownloadControl,
        source: &str,
        reference: &str,
        display_name: &str,
        license: Option<String>,
    ) -> Result<()> {
        let resolved = models::resolve_download(&self.download_client, source, reference).await?;
        let sha256 = resolved
            .sha256
            .as_deref()
            .ok_or_else(|| anyhow!("model file has no SHA-256 checksum; refusing to install"))?;
        let requested = models::safe_model_file_name(&resolved.file_name)?;
        let previous = snapshot_previous(self);
        let file_name = {
            let settings = crate::core::read_lock(&self.ctx.settings);
            install_file_name(&requested, |name| settings.uses_model_file(name))
        };
        let dest = self.ctx.models_dir().join(&file_name);

        let companion = self
            .eligible_projector(
                source,
                reference,
                &resolved.file_name,
                resolved.size.unwrap_or(0),
            )
            .await?;
        let total = resolved.size.map(|bytes| {
            bytes.saturating_add(companion.as_ref().and_then(|p| p.size).unwrap_or(0))
        });
        let companion_bytes = companion.as_ref().and_then(|p| p.size).unwrap_or(0);
        self.require_room(&dest, resolved.size, companion_bytes)?;
        let events: Arc<dyn crate::core::Events> = Arc::new(InstallEvents {
            events: self.ctx.events.clone(),
            offset: 0,
            total,
        });
        download::download(
            &self.download_client,
            &resolved.url,
            &dest,
            ticket,
            Some(sha256),
            resolved.size,
            &events,
            control,
        )
        .await?;

        if let Err(error) = super::gguf::require_engine_compatible(&dest) {
            let _ = std::fs::remove_file(&dest);
            return Err(error);
        }

        let projector = if let Some(companion) = companion {
            let events: Arc<dyn crate::core::Events> = Arc::new(InstallEvents {
                events: self.ctx.events.clone(),
                offset: resolved.size.unwrap_or(0),
                total,
            });
            Some(
                self.download_projector(&companion, ticket, control, &events)
                    .await?,
            )
        } else {
            None
        };
        control.check_cancelled()?;

        self.ctx.events.emit("rebost://download", json!({ "kind": ticket.kind, "id": ticket.id, "name": ticket.name, "phase": "preparing", "done": false }));

        if previous.is_some() {
            self.wait_until_chat_idle().await;
        }
        control.check_cancelled()?;

        // Reinstalling the same AI replaces it; any other AI stays installed.
        let replaced = previous
            .as_ref()
            .map(|p| &p.model)
            .filter(|model| same_ai(model, source, reference))
            .cloned();
        {
            let mut settings = crate::core::write_lock(&self.ctx.settings);
            if let Some(kept) = previous
                .as_ref()
                .filter(|_| replaced.is_none())
                .map(|p| p.model.clone())
            {
                settings
                    .other_models
                    .retain(|model| model.file != kept.file);
                settings.other_models.insert(0, kept);
            }
            settings.active_model = Some(InstalledModel {
                projector,
                file: file_name.clone(),
                name: display_name.to_string(),
                source: source.to_string(),
                reference: reference.to_string(),
                license,
                size_bytes: resolved.size.unwrap_or(0),
            });
            settings.benchmark = None;
            settings.context_budget_chars = None;
        }
        self.ctx.save_settings();
        *crate::core::mutex_lock(&self.vision_error) = None;

        match self.ensure_ready().await {
            Ok(_) => {
                if let Some(active) = self.active_model() {
                    if let Some(projector) = active
                        .projector
                        .as_ref()
                        .filter(|_| self.vision_start_failed(&active))
                    {
                        log::warn!(
                            "image support did not start with {}; removing it",
                            active.file
                        );
                        self.drop_failed_projector(&active.file, &projector.file);
                    }
                }
                if let Some(old) = replaced {
                    self.delete_unused_files(&old);
                }
                Ok(())
            }
            Err(error) => {
                log::error!("engine warmup after install failed: {error:#}");
                if let Some(previous) = previous {
                    restore_previous(self, previous);
                    if let Err(restart) = self.ensure_ready().await {
                        log::error!("could not restore previous AI: {restart:#}");
                    }
                    Err(anyhow!("switch-failed"))
                } else {
                    keep_failed_start(self, 0);
                    Err(anyhow!("warmup-failed"))
                }
            }
        }
    }

    async fn eligible_projector(
        &self,
        source: &str,
        reference: &str,
        model_file: &str,
        weights: u64,
    ) -> Result<Option<models::ResolvedDownload>> {
        let resolved =
            match models::resolve_projector(&self.download_client, source, reference, model_file)
                .await
            {
                Ok(Some(resolved)) => resolved,
                Ok(None) => return Ok(None),
                Err(error) => {
                    log::warn!("vision component lookup failed: {error}");
                    return Ok(None);
                }
            };
        let profile = super::catalog::MachineProfile::detect(&self.ctx.models_dir());
        if super::vision::limits_for(&profile, weights, resolved.size.unwrap_or(0)).is_none()
            || !resolved.sha256.as_deref().is_some_and(valid_sha256)
        {
            return Ok(None);
        }
        models::safe_model_file_name(&resolved.file_name)?;
        Ok(Some(resolved))
    }

    async fn download_projector(
        &self,
        resolved: &models::ResolvedDownload,
        ticket: &download::DownloadTicket,
        control: &download::DownloadControl,
        events: &Arc<dyn crate::core::Events>,
    ) -> Result<crate::settings::VisionProjector> {
        let sha = resolved
            .sha256
            .as_deref()
            .filter(|sha| valid_sha256(sha))
            .ok_or_else(|| anyhow!("invalid projector checksum"))?;
        // Digest naming prevents collisions between repositories with mmproj-F16.gguf.
        let file = format!("vision-{sha}.gguf");
        let dest = self.ctx.ready_models_dir()?.join(&file);
        self.require_room(&dest, resolved.size, 0)?;
        download::download(
            &self.download_client,
            &resolved.url,
            &dest,
            ticket,
            Some(sha),
            resolved.size,
            events,
            control,
        )
        .await?;
        super::gguf::require_engine_compatible(&dest)?;
        Ok(crate::settings::VisionProjector {
            file,
            size_bytes: resolved.size.unwrap_or(0),
        })
    }

    /// Check, right before a download, that the models folder is there and
    /// that `dest` (plus `extra` bytes still to come) fits on its drive. Only
    /// what a leftover `.part` really holds counts as already downloaded.
    fn require_room(&self, dest: &std::path::Path, size: Option<u64>, extra: u64) -> Result<()> {
        let dir = self.ctx.ready_models_dir()?;
        let Some(size) = size else {
            return Ok(());
        };
        let needed = size
            .saturating_sub(download::part_bytes_on_disk(dest))
            .saturating_add(extra);
        if !crate::models_folder::has_room(crate::models_folder::free_space(&dir), needed) {
            return Err(anyhow!(
                crate::models_folder::FolderProblem::NotEnoughSpace.code()
            ));
        }
        Ok(())
    }

    /// Image support was attempted with this AI and did not come up.
    fn vision_start_failed(&self, model: &InstalledModel) -> bool {
        model.projector.is_some()
            && self.vision_limits().is_none()
            && (crate::core::mutex_lock(&self.disabled_vision).as_deref() == Some(&model.file)
                || crate::core::mutex_lock(&self.vision_error).is_some())
    }

    /// Forget and delete an image file that would not start, and stop
    /// offering it for this AI on this engine release.
    fn drop_failed_projector(&self, model_file: &str, projector_file: &str) {
        {
            let mut settings = crate::core::write_lock(&self.ctx.settings);
            if let Some(active) = settings
                .active_model
                .as_mut()
                .filter(|active| active.file == model_file)
            {
                active.projector = None;
            }
            settings.vision_failed_for = Some(super::vision::failed_vision_key(model_file));
        }
        self.ctx.save_settings();
        let _ = std::fs::remove_file(self.ctx.models_dir().join(projector_file));
    }

    /// Check whether the installed AI can gain vision without replacing its language weights.
    pub async fn vision_offer(&self) -> Result<Option<u64>> {
        if self.ctx.policy.may_change_ai().is_err() {
            return Ok(None);
        }
        let Some(model) = self
            .active_model()
            .filter(|model| model.projector.is_none())
        else {
            return Ok(None);
        };
        if crate::core::read_lock(&self.ctx.settings)
            .vision_failed_for
            .as_deref()
            == Some(super::vision::failed_vision_key(&model.file).as_str())
        {
            return Ok(None);
        }
        if !matches!(model.source.as_str(), "huggingface" | "ollama") {
            return Ok(None);
        }
        let Some(projector) = models::resolve_projector(
            &self.download_client,
            &model.source,
            &model.reference,
            &model.file,
        )
        .await?
        else {
            return Ok(None);
        };
        let profile = super::catalog::MachineProfile::detect(&self.ctx.models_dir());
        Ok(projector.size.filter(|size| {
            projector.sha256.as_deref().is_some_and(valid_sha256)
                && super::vision::limits_for(&profile, model.size_bytes, *size).is_some()
        }))
    }

    /// Add just the vision weights to an already installed AI.
    pub async fn enable_vision(self: &Arc<Self>) -> Result<()> {
        self.ctx.policy.may_change_ai()?;
        let _install = self.install_lock.lock().await;
        let model = self.active_model().ok_or_else(|| anyhow!("no AI model"))?;
        if model.projector.is_some() {
            return Ok(());
        }
        if self.ctx.models_folder_missing() {
            return Err(anyhow!(crate::models_folder::MISSING));
        }
        let ticket = download::DownloadTicket {
            kind: "model",
            id: format!("vision:{}", model.reference),
            name: model.name.clone(),
        };
        let control = download::DownloadControl::new();
        crate::core::mutex_lock(&self.downloads).insert(ticket.id.clone(), control.clone());
        let previous = snapshot_previous(self).expect("active model");
        *crate::core::mutex_lock(&self.vision_error) = None;
        let mut downloaded: Option<String> = None;
        let mut started = false;
        let result = async {
            let resolved = self
                .eligible_projector(
                    &model.source,
                    &model.reference,
                    &model.file,
                    model.size_bytes,
                )
                .await?
                .ok_or_else(|| anyhow!("image-unavailable"))?;
            let events: Arc<dyn crate::core::Events> = Arc::new(InstallEvents {
                events: self.ctx.events.clone(),
                offset: 0,
                total: resolved.size,
            });
            let projector = self
                .download_projector(&resolved, &ticket, &control, &events)
                .await?;
            downloaded = Some(projector.file.clone());
            self.ctx.events.emit("rebost://download", json!({ "kind": ticket.kind, "id": ticket.id, "name": ticket.name, "phase": "preparing", "done": false }));
            self.wait_until_chat_idle().await;
            control.check_cancelled()?;
            started = true;
            self.stop().await;
            if let Some(active) = crate::core::write_lock(&self.ctx.settings)
                .active_model
                .as_mut()
            {
                active.projector = Some(projector);
            }
            self.ctx.save_settings();
            *crate::core::mutex_lock(&self.disabled_vision) = None;
            if let Err(error) = self.ensure_ready().await {
                log::error!("engine start with image support failed: {error:#}");
                return Err(anyhow!("image-start-failed"));
            }
            if self.vision_limits().is_none() {
                return Err(anyhow!("image-start-failed"));
            }
            Ok(())
        }
        .await;
        if result.is_err()
            && self
                .active_model()
                .is_some_and(|active| active.projector.is_some())
        {
            self.stop().await;
            restore_previous(self, previous);
            if let Err(error) = self.ensure_ready().await {
                log::error!("could not restore text AI after vision upgrade: {error:#}");
            }
        }
        if let (Err(error), Some(file)) = (&result, downloaded.as_deref()) {
            // The previous AI had no image file, so nothing else uses this one.
            let _ = std::fs::remove_file(self.ctx.models_dir().join(file));
            if started {
                log::error!(
                    "image support for {} did not start ({error}); {}",
                    model.file,
                    self.vision_error()
                        .unwrap_or_else(|| "no reason in the engine log".into())
                );
                crate::core::write_lock(&self.ctx.settings).vision_failed_for =
                    Some(super::vision::failed_vision_key(&model.file));
                self.ctx.save_settings();
            }
        }
        crate::core::mutex_lock(&self.downloads).remove(&ticket.id);
        self.ctx.events.emit("rebost://download", json!({ "kind": ticket.kind, "id": ticket.id, "name": ticket.name, "done": true, "error": result.as_ref().err().map(|error| crate::errors::download(&error.to_string()).to_owned()) }));
        result
    }

    /// Make another installed AI the one Chat uses. Waits for an answer in
    /// progress, then starts the chosen AI; a failed start keeps the previous one.
    pub async fn use_model(self: &Arc<Self>, file: &str) -> Result<()> {
        self.ctx.policy.may_change_ai()?;
        let _install = self
            .install_lock
            .try_lock()
            .map_err(|_| anyhow!("ai-busy"))?;
        self.switch_to(file).await
    }

    async fn switch_to(self: &Arc<Self>, file: &str) -> Result<()> {
        if self.active_model().is_some_and(|model| model.file == file) {
            return Ok(());
        }
        let index = crate::core::read_lock(&self.ctx.settings)
            .other_models
            .iter()
            .position(|model| model.file == file)
            .ok_or_else(|| anyhow!("ai-missing"))?;
        if self.ctx.models_folder_missing() {
            return Err(anyhow!(crate::models_folder::MISSING));
        }
        if !self.ctx.models_dir().join(file).is_file() {
            crate::core::write_lock(&self.ctx.settings)
                .other_models
                .retain(|model| model.file != file);
            self.ctx.save_settings();
            return Err(anyhow!("ai-missing"));
        }
        let previous = snapshot_previous(self);
        self.wait_until_chat_idle().await;

        let chosen = {
            let mut settings = crate::core::write_lock(&self.ctx.settings);
            let chosen = settings.other_models.remove(index);
            if let Some(kept) = settings.active_model.take() {
                settings.other_models.insert(0, kept);
            }
            settings.active_model = Some(chosen.clone());
            settings.benchmark = None;
            settings.context_budget_chars = None;
            chosen
        };
        self.ctx.save_settings();
        *crate::core::mutex_lock(&self.vision_error) = None;

        match self.ensure_ready().await {
            Ok(_) => Ok(()),
            Err(error) => {
                log::error!("engine start after switching AI failed: {error:#}");
                match previous {
                    Some(previous) => {
                        restore_previous(self, previous);
                        {
                            let mut settings = crate::core::write_lock(&self.ctx.settings);
                            let at = index.min(settings.other_models.len());
                            settings.other_models.insert(at, chosen);
                        }
                        self.ctx.save_settings();
                        if let Err(restart) = self.ensure_ready().await {
                            log::error!("could not restore previous AI: {restart:#}");
                        }
                    }
                    None => keep_failed_start(self, index),
                }
                Err(anyhow!("switch-failed"))
            }
        }
    }

    /// Download one pinned model file into the models folder and check its
    /// SHA-256. A file already there that matches is kept.
    pub async fn download_pinned(&self, pinned: &PinnedFile) -> Result<()> {
        let dest = self.ctx.ready_models_dir()?.join(pinned.file);
        self.require_room(&dest, Some(pinned.size), 0)?;
        let ticket = download::DownloadTicket {
            kind: "model",
            id: pinned.id.to_string(),
            name: pinned.name.to_string(),
        };
        self.download_checked(pinned.url, &dest, ticket, pinned.sha256, pinned.size)
            .await
    }

    /// Download a file checked by size and SHA-256, which the UI can cancel
    /// by the ticket's id while it runs.
    pub async fn download_checked(
        &self,
        url: &str,
        dest: &std::path::Path,
        ticket: download::DownloadTicket,
        sha256: &str,
        size: u64,
    ) -> Result<()> {
        let control = download::DownloadControl::new();
        crate::core::mutex_lock(&self.downloads).insert(ticket.id.clone(), control.clone());
        let result = download::download(
            &self.download_client,
            url,
            dest,
            &ticket,
            Some(sha256),
            Some(size),
            &self.ctx.events,
            &control,
        )
        .await;
        crate::core::mutex_lock(&self.downloads).remove(&ticket.id);
        result
    }

    /// Delete an installed AI that is not in use, with its image file when
    /// no other AI shares it.
    pub async fn remove_model(&self, file: &str) -> Result<()> {
        self.ctx.policy.may_change_ai()?;
        let _install = self
            .install_lock
            .try_lock()
            .map_err(|_| anyhow!("ai-busy"))?;
        if self.ctx.models_folder_missing() {
            return Err(anyhow!(crate::models_folder::MISSING));
        }
        let removed = {
            let mut settings = crate::core::write_lock(&self.ctx.settings);
            if settings
                .active_model
                .as_ref()
                .is_some_and(|model| model.file == file)
            {
                return Err(anyhow!("ai-in-use"));
            }
            let index = settings
                .other_models
                .iter()
                .position(|model| model.file == file)
                .ok_or_else(|| anyhow!("ai-missing"))?;
            settings.other_models.remove(index)
        };
        self.ctx.save_settings();
        self.delete_unused_files(&removed);
        Ok(())
    }

    /// Remove a forgotten AI's weights and image file unless something
    /// installed still points at them.
    fn delete_unused_files(&self, model: &InstalledModel) {
        let settings = crate::core::read_lock(&self.ctx.settings);
        let files = std::iter::once(model.file.as_str())
            .chain(model.projector.as_ref().map(|p| p.file.as_str()))
            .filter(|file| !settings.uses_model_file(file))
            .map(str::to_string)
            .collect::<Vec<_>>();
        drop(settings);
        for file in files {
            let path = self.ctx.models_dir().join(&file);
            if let Err(error) = std::fs::remove_file(&path) {
                if error.kind() != std::io::ErrorKind::NotFound {
                    log::warn!("could not remove {file}: {error}");
                }
            }
        }
    }

    pub(super) async fn wait_until_chat_idle(&self) {
        // A long answer can run well past a few seconds. Switching AI here
        // would kill llama-server under the stream.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30 * 60);
        loop {
            if self.generation_in_flight.load(Ordering::Relaxed) == 0 {
                tokio::time::sleep(Duration::from_millis(200)).await;
                if self.generation_in_flight.load(Ordering::Relaxed) == 0 {
                    return;
                }
            }
            if tokio::time::Instant::now() >= deadline {
                log::warn!("timed out waiting for Chat to finish before switching AI");
                return;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn snapshot_previous(engine: &Engine) -> Option<PreviousAi> {
    let settings = crate::core::read_lock(&engine.ctx.settings);
    Some(PreviousAi {
        model: settings.active_model.clone()?,
        benchmark: settings.benchmark.clone(),
        context_budget_chars: settings.context_budget_chars,
    })
}

fn restore_previous(engine: &Engine, previous: PreviousAi) {
    {
        let mut settings = crate::core::write_lock(&engine.ctx.settings);
        settings
            .other_models
            .retain(|model| model.file != previous.model.file);
        settings.active_model = Some(previous.model);
        settings.benchmark = previous.benchmark;
        settings.context_budget_chars = previous.context_budget_chars;
    }
    engine.ctx.save_settings();
}

/// The AI did not start and none ran before it: list it under Also
/// installed (at `at`), where Use tries again without a download, so the next
/// launch does not retry a start that already died.
fn keep_failed_start(engine: &Engine, at: usize) {
    {
        let mut settings = crate::core::write_lock(&engine.ctx.settings);
        if let Some(model) = settings.active_model.take() {
            let at = at.min(settings.other_models.len());
            settings.other_models.insert(at, model);
        }
        settings.benchmark = None;
        settings.context_budget_chars = None;
    }
    engine.ctx.save_settings();
    engine.set_status(EngineState::NoModel, Some(START_FAILED.into()));
}

/// Same catalog entry: the same repository or library tag from the same source.
fn same_ai(model: &InstalledModel, source: &str, reference: &str) -> bool {
    model.source == source && model.reference.eq_ignore_ascii_case(reference)
}

/// If an installed AI already uses this file name, write beside it so its
/// bytes stay intact (and a running process keeps them) until the new one is Ready.
fn install_file_name(requested: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(requested) {
        return requested.to_string();
    }
    let stem = requested
        .strip_suffix(".gguf")
        .or_else(|| requested.strip_suffix(".GGUF"))
        .unwrap_or(requested);
    (1..)
        .map(|n| match n {
            1 => format!("{stem}.next.gguf"),
            n => format!("{stem}.next{n}.gguf"),
        })
        .find(|name| !taken(name))
        .expect("an unused file name")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::test_model;

    #[test]
    fn taken_file_names_write_beside_the_installed_file() {
        let taken = |names: &'static [&'static str]| move |name: &str| names.contains(&name);
        assert_eq!(
            install_file_name("gemma.gguf", taken(&["gemma.gguf"])),
            "gemma.next.gguf"
        );
        assert_eq!(
            install_file_name("gemma.gguf", taken(&["gemma.gguf", "gemma.next.gguf"])),
            "gemma.next2.gguf"
        );
        assert_eq!(
            install_file_name("gemma.gguf", taken(&["other.gguf"])),
            "gemma.gguf"
        );
        assert_eq!(install_file_name("gemma.gguf", taken(&[])), "gemma.gguf");
    }

    #[test]
    fn an_ai_that_did_not_start_stays_installed_but_not_in_use() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = crate::core::Ctx::new(
            crate::paths::Paths::new(dir.path().join("appdata")),
            Arc::new(crate::core::NoopEvents),
            Default::default(),
        )
        .unwrap();
        let engine = Engine::new(ctx.clone());
        {
            let mut settings = crate::core::write_lock(&ctx.settings);
            settings.active_model = Some(test_model("new.gguf"));
            settings.other_models = vec![test_model("a.gguf"), test_model("b.gguf")];
        }
        keep_failed_start(&engine, 1);
        let settings = crate::core::read_lock(&ctx.settings);
        assert!(settings.active_model.is_none());
        let files: Vec<&str> = settings
            .other_models
            .iter()
            .map(|m| m.file.as_str())
            .collect();
        assert_eq!(files, ["a.gguf", "new.gguf", "b.gguf"]);
        let status = engine.status();
        assert_eq!(status.state, EngineState::NoModel);
        assert_eq!(status.detail.as_deref(), Some(START_FAILED));
    }

    #[test]
    fn same_ai_matches_source_and_reference() {
        let model = InstalledModel {
            reference: "google/gemma-4-12b-GGUF".into(),
            ..test_model("gemma.gguf")
        };
        assert!(same_ai(&model, "huggingface", "Google/Gemma-4-12B-GGUF"));
        assert!(!same_ai(&model, "ollama", "google/gemma-4-12b-GGUF"));
        assert!(!same_ai(&model, "huggingface", "google/gemma-4-26b-GGUF"));
    }
}
