//! What an organization's IT department sets for everyone on a computer.
//!
//! Read once at launch from places only administrators can write, and never
//! saved into a person's settings: what it sets wins while it is there, and
//! removing it gives each person their own choices back. See
//! `docs/deployment.md`.

use anyhow::{bail, Result};
use serde::Deserialize;
use std::path::{Path, PathBuf};

use crate::settings::InstalledModel;

/// Error code for a change the organization's policy doesn't allow.
pub const SET_BY_ORGANIZATION: &str = "set-by-organization";

const KEYS: [&str; 4] = ["online", "modelsFolder", "model", "updates"];

/// Every key is optional; one that is absent leaves the choice to the person.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Policy {
    /// Online research allowed, or off.
    pub online: Option<bool>,
    /// Folder the AI is read from. Rebost never writes there.
    pub models_folder: Option<PathBuf>,
    /// File name of the AI Chat uses, in the models folder.
    pub model: Option<String>,
    /// `false`: no update checks, and nothing about updates in the app.
    pub updates: Option<bool>,
    /// A policy file that exists but couldn't be read or understood.
    #[serde(skip)]
    pub unreadable: Option<PathBuf>,
}

impl Policy {
    /// The policy of this computer.
    pub fn load() -> Self {
        Self::read(&locations())
    }

    /// Merge the files at `paths`, later ones winning key by key. A file
    /// that isn't there sets nothing. One that can't be read or understood
    /// opens nothing up: Online and updates turn off.
    fn read(paths: &[PathBuf]) -> Self {
        let mut policy = Self::default();
        for path in paths {
            match parse(path) {
                Ok(None) => {}
                Ok(Some(found)) => {
                    log::info!("organization policy {}: {found:?}", path.display());
                    policy = Self {
                        online: found.online.or(policy.online),
                        models_folder: found.models_folder.or(policy.models_folder),
                        model: found.model.or(policy.model),
                        updates: found.updates.or(policy.updates),
                        unreadable: policy.unreadable,
                    };
                }
                Err(error) => {
                    log::error!(
                        "organization policy {} can't be used ({error:#}); Online and updates are off",
                        path.display()
                    );
                    policy.unreadable = Some(path.clone());
                }
            }
        }
        if policy.unreadable.is_some() {
            policy.online = Some(false);
            policy.updates = Some(false);
        }
        policy
    }

    /// Installing, switching and removing AIs, and moving their folder,
    /// are the organization's once it chose the AI or the folder.
    pub fn may_change_ai(&self) -> Result<()> {
        if self.model.is_some() || self.models_folder.is_some() {
            bail!(SET_BY_ORGANIZATION);
        }
        Ok(())
    }

    /// The AI the policy names, described from the catalog when its file is
    /// one Rebost offers, so it runs with that AI's settings.
    pub fn installed_model(&self, models_dir: &Path) -> Option<InstalledModel> {
        let file = self.model.clone()?;
        let entry = crate::engine::catalog::entry_for_file(&file);
        Some(InstalledModel {
            projector: None,
            name: entry.map_or_else(
                || file.trim_end_matches(".gguf").to_string(),
                |entry| entry.name.to_string(),
            ),
            source: entry.map_or("organization", |_| "huggingface").into(),
            reference: entry.map_or_else(|| file.clone(), |entry| entry.reference()),
            license: entry.map(|entry| entry.license.to_string()),
            size_bytes: std::fs::metadata(models_dir.join(&file)).map_or(0, |meta| meta.len()),
            file,
        })
    }
}

/// Where this OS keeps the policy, in the order [`Policy::read`] merges it.
fn locations() -> Vec<PathBuf> {
    if cfg!(target_os = "macos") {
        vec![
            "/Library/Application Support/Rebost/policy.json".into(),
            // Written by a configuration profile (MDM) for the app's identifier.
            "/Library/Managed Preferences/io.rebost.desktop.plist".into(),
        ]
    } else if cfg!(windows) {
        let program_data =
            std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into());
        vec![PathBuf::from(program_data).join(r"Rebost\policy.json")]
    } else {
        vec!["/etc/rebost/policy.json".into()]
    }
}

/// The policy in one file; `None` when there is no file.
fn parse(path: &Path) -> Result<Option<Policy>> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let keys: serde_json::Map<String, serde_json::Value> =
        if path.extension().is_some_and(|ext| ext == "plist") {
            plist::from_bytes(&bytes)?
        } else {
            serde_json::from_slice(&bytes)?
        };
    for key in keys.keys().filter(|key| !KEYS.contains(&key.as_str())) {
        log::warn!(
            "organization policy {}: unknown key \"{key}\" ignored",
            path.display()
        );
    }
    let policy: Policy = serde_json::from_value(keys.into())?;
    if policy
        .models_folder
        .as_ref()
        .is_some_and(|dir| !dir.is_absolute())
    {
        bail!("modelsFolder must be a full path");
    }
    if policy
        .model
        .as_deref()
        .is_some_and(|file| Path::new(file).file_name() != Some(file.as_ref()))
    {
        bail!("model must be a file name, without a folder");
    }
    Ok(Some(policy))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Ctx, NoopEvents};
    use crate::engine::Engine;
    use crate::ingest::extract::ExtractorSettings;
    use crate::paths::Paths;
    use crate::settings::Settings;
    use std::sync::{Arc, Mutex, MutexGuard};

    /// Collects this module's log lines.
    struct Captured;
    static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());
    impl log::Log for Captured {
        fn enabled(&self, _: &log::Metadata) -> bool {
            true
        }
        fn log(&self, record: &log::Record) {
            if record.target().ends_with("::policy") {
                LINES.lock().unwrap().push(record.args().to_string());
            }
        }
        fn flush(&self) {}
    }
    fn logged() -> MutexGuard<'static, Vec<String>> {
        static INSTALL: std::sync::Once = std::sync::Once::new();
        INSTALL.call_once(|| {
            log::set_logger(&Captured).unwrap();
            log::set_max_level(log::LevelFilter::Info);
        });
        LINES.lock().unwrap()
    }

    fn write(path: &Path, text: &str) -> PathBuf {
        std::fs::write(path, text).unwrap();
        path.to_path_buf()
    }

    #[test]
    fn every_key_is_read_and_unknown_ones_are_logged() {
        drop(logged());
        let dir = tempfile::tempdir().unwrap();
        let shared = dir.path().join("Shared");
        let file = write(
            &dir.path().join("policy.json"),
            &serde_json::json!({"online": false, "modelsFolder": shared, "model": "qwen.gguf",
                "updates": false, "telemetry": true})
            .to_string(),
        );
        let policy = Policy::read(&[file.clone(), dir.path().join("absent.json")]);
        assert_eq!(
            policy,
            Policy {
                online: Some(false),
                models_folder: Some(shared),
                model: Some("qwen.gguf".into()),
                updates: Some(false),
                unreadable: None,
            }
        );
        let line = format!(
            "organization policy {}: unknown key \"telemetry\" ignored",
            file.display()
        );
        assert!(logged().contains(&line));
    }

    #[test]
    fn no_policy_restricts_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let policy = Policy::read(&[dir.path().join("policy.json")]);
        assert_eq!(policy, Policy::default());
        assert!(policy.may_change_ai().is_ok());
        let empty = write(&dir.path().join("empty.json"), "{}");
        assert_eq!(Policy::read(&[empty]), Policy::default());
    }

    #[test]
    fn a_policy_that_cant_be_understood_turns_online_and_updates_off() {
        let dir = tempfile::tempdir().unwrap();
        let allows = write(
            &dir.path().join("allows.json"),
            r#"{"online": true, "updates": true}"#,
        );
        for (name, text) in [
            ("broken.json", r#"{"online": tru"#),
            ("list.json", "[]"),
            ("wrong-type.json", r#"{"online": "no"}"#),
            ("relative.json", r#"{"modelsFolder": "AI"}"#),
            ("path.json", r#"{"model": "../other/ai.gguf"}"#),
        ] {
            let bad = write(&dir.path().join(name), text);
            // A readable file elsewhere does not open up what the broken one may close.
            let policy = Policy::read(&[allows.clone(), bad.clone()]);
            assert_eq!(policy.unreadable.as_ref(), Some(&bad), "{name}");
            assert_eq!(policy.online, Some(false), "{name}");
            assert_eq!(policy.updates, Some(false), "{name}");
            assert_eq!((policy.models_folder, policy.model), (None, None), "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_file_counts_as_a_broken_policy() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = write(&dir.path().join("policy.json"), r#"{"online": true}"#);
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Root reads any file; there is nothing to check then.
        let readable = std::fs::read(&file).is_ok();
        let policy = Policy::read(std::slice::from_ref(&file));
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        if readable {
            return;
        }
        assert_eq!(policy.unreadable, Some(file));
        assert_eq!(policy.online, Some(false));
    }

    #[test]
    fn managed_preferences_win_over_the_policy_file() {
        let dir = tempfile::tempdir().unwrap();
        let json = write(
            &dir.path().join("policy.json"),
            r#"{"online": true, "model": "from-file.gguf"}"#,
        );
        let plist = write(
            &dir.path().join("io.rebost.desktop.plist"),
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>online</key><false/>
  <key>updates</key><false/>
</dict></plist>"#,
        );
        let policy = Policy::read(&[json, plist]);
        assert_eq!(policy.online, Some(false));
        assert_eq!(policy.updates, Some(false));
        assert_eq!(policy.model.as_deref(), Some("from-file.gguf"));
        assert!(policy.unreadable.is_none());
    }

    #[test]
    fn the_named_ai_takes_its_catalog_settings() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Qwen3.8-27B-Q4_K_M.gguf"), b"weights").unwrap();
        let policy = |file: &str| Policy {
            model: Some(file.into()),
            ..Default::default()
        };
        let known = policy("Qwen3.8-27B-Q4_K_M.gguf")
            .installed_model(dir.path())
            .unwrap();
        assert_eq!(known.name, "Qwen3.8 27B");
        assert_eq!(known.source, "huggingface");
        assert_eq!(known.reference, "unsloth/Qwen3.8-27B-GGUF");
        assert_eq!(known.license.as_deref(), Some("Apache-2.0"));
        assert_eq!(known.size_bytes, 7);
        let own = policy("our-finetune.gguf")
            .installed_model(dir.path())
            .unwrap();
        assert_eq!(
            (own.name.as_str(), own.source.as_str(), own.size_bytes),
            ("our-finetune", "organization", 0)
        );
        assert!(Policy::default().installed_model(dir.path()).is_none());
    }

    fn ctx_with(dir: &Path, settings: &Settings, policy: Policy) -> Arc<Ctx> {
        let paths = Paths::new(dir.join("appdata"));
        paths.ensure().unwrap();
        if !paths.settings_path().is_file() {
            settings.save(&paths.settings_path()).unwrap();
        }
        Ctx::with_policy(
            paths,
            Arc::new(NoopEvents),
            ExtractorSettings::default(),
            policy,
        )
        .unwrap()
    }

    fn own_ai(file: &str) -> InstalledModel {
        InstalledModel {
            projector: None,
            file: file.into(),
            name: file.into(),
            source: "huggingface".into(),
            reference: format!("org/{file}"),
            license: None,
            size_bytes: 1,
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_policy_wins_without_rewriting_the_persons_settings() {
        let dir = tempfile::tempdir().unwrap();
        let shared = dir.path().join("Shared");
        std::fs::create_dir(&shared).unwrap();
        std::fs::write(shared.join("Qwen3.8-27B-Q4_K_M.gguf"), b"weights").unwrap();
        let settings = Settings {
            allow_online_research: true,
            active_model: Some(own_ai("mine.gguf")),
            other_models: vec![own_ai("other.gguf")],
            voice_enabled: true,
            voice_model: Some("ggml-small.bin".into()),
            search_models: true,
            ..Default::default()
        };
        let policy = Policy {
            online: Some(false),
            models_folder: Some(shared.clone()),
            model: Some("Qwen3.8-27B-Q4_K_M.gguf".into()),
            ..Default::default()
        };
        let ctx = ctx_with(dir.path(), &settings, policy);
        let saved = std::fs::read(ctx.paths.settings_path()).unwrap();
        let engine = Engine::new(ctx.clone());
        assert!(!ctx.online_allowed());
        assert_eq!(ctx.models_dir(), shared);
        let active = ctx.active_model().unwrap();
        assert_eq!(
            (active.file.as_str(), active.name.as_str()),
            ("Qwen3.8-27B-Q4_K_M.gguf", "Qwen3.8 27B")
        );
        assert_eq!(engine.status().model_name.as_deref(), Some("Qwen3.8 27B"));
        // The person's own AIs, voice and search models aren't in the
        // organization's folder; they stay listed for when the policy goes.
        assert!(!ctx.voice_ready());
        assert!(!crate::semantic::installed(&ctx));
        assert_eq!(std::fs::read(ctx.paths.settings_path()).unwrap(), saved);
        drop((engine, ctx));

        let ctx = ctx_with(dir.path(), &settings, Policy::default());
        assert!(ctx.online_allowed());
        assert_eq!(ctx.models_dir(), ctx.paths.default_models_dir());
        assert_eq!(ctx.active_model().unwrap().file, "mine.gguf");
        assert!(ctx.voice_ready());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_organizations_folder_is_never_written_to() {
        let dir = tempfile::tempdir().unwrap();
        let shared = dir.path().join("Shared");
        std::fs::create_dir(&shared).unwrap();
        std::fs::write(shared.join("org.gguf"), b"weights").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(0o555)).unwrap();
        }
        let settings = Settings {
            other_models: vec![own_ai("b.gguf")],
            ..Default::default()
        };
        let policy = Policy {
            models_folder: Some(shared.clone()),
            model: Some("org.gguf".into()),
            ..Default::default()
        };
        let ctx = ctx_with(dir.path(), &settings, policy);
        let engine = Engine::new(ctx.clone());
        let refused = |result: Result<()>| {
            assert!(result
                .unwrap_err()
                .to_string()
                .contains(SET_BY_ORGANIZATION));
        };
        refused(
            engine
                .install_model("huggingface", "org/other-GGUF", "Other", None)
                .await,
        );
        refused(engine.use_model("b.gguf").await);
        refused(engine.remove_model("b.gguf").await);
        refused(engine.enable_vision().await);
        refused(engine.set_models_folder(None).await.map(drop));
        refused(
            engine
                .set_models_folder(Some(dir.path().join("Elsewhere")))
                .await
                .map(drop),
        );
        // Downloads into the folder (an AI's image file, the voice model)
        // and removals from it all start here.
        refused(ctx.ready_models_dir().map(drop));
        assert_eq!(engine.vision_offer().await.unwrap(), None);
        let files: Vec<_> = std::fs::read_dir(&shared)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(files, ["org.gguf"]);
        assert_eq!(read_settings(&ctx).other_models.len(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_missing_organization_ai_is_reported_without_a_download() {
        let dir = tempfile::tempdir().unwrap();
        let shared = dir.path().join("Shared");
        std::fs::create_dir(&shared).unwrap();
        let policy = Policy {
            models_folder: Some(shared),
            model: Some("org.gguf".into()),
            ..Default::default()
        };
        let ctx = ctx_with(dir.path(), &Settings::default(), policy);
        let engine = Engine::new(ctx.clone());
        assert!(engine.ensure_ready().await.is_err());
        let status = engine.status();
        assert_eq!(status.state, crate::engine::EngineState::NoModel);
        let view = crate::commands::settings_view(&ctx);
        assert!(view.active_model_missing);
        assert!(view.policy.ai);
    }

    fn read_settings(ctx: &Ctx) -> Settings {
        Settings::load(&ctx.paths.settings_path())
    }
}
