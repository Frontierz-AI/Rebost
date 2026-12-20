//! `settings.json` — the small amount of durable configuration.

use serde::{Deserialize, Deserializer, Serialize};
use std::path::{Path, PathBuf};

use crate::i18n::UiLocalePref;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TextSize {
    #[default]
    Default,
    Large,
    Larger,
}

impl<'de> Deserialize<'de> for TextSize {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Ok(match raw.as_str() {
            "large" => Self::Large,
            "larger" => Self::Larger,
            _ => Self::Default,
        })
    }
}

/// The search service Chat's web lookups ask besides Wikipedia.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "provider", rename_all = "lowercase")]
pub enum WebSearch {
    /// You.com's free search, without an account.
    #[default]
    You,
    /// The Brave Search API with the person's subscription key.
    Brave { key: String },
    /// The person's own SearXNG server, which may be on their network.
    Searxng { url: String },
}

impl WebSearch {
    /// The choice as it is saved: a key that fits in a request header, or
    /// an http(s) address with a host and no query.
    pub fn checked(self) -> Result<Self, &'static str> {
        match self {
            Self::You => Ok(Self::You),
            Self::Brave { key } => {
                let key = key.trim();
                if key.is_empty() || !key.bytes().all(|byte| byte.is_ascii_graphic()) {
                    return Err("errors.searchKey");
                }
                Ok(Self::Brave { key: key.into() })
            }
            Self::Searxng { url } => {
                let mut url = url::Url::parse(url.trim()).map_err(|_| "errors.searchAddress")?;
                if !matches!(url.scheme(), "http" | "https")
                    || !url.has_host()
                    || !url.username().is_empty()
                    || url.password().is_some()
                {
                    return Err("errors.searchAddress");
                }
                url.set_query(None);
                url.set_fragment(None);
                Ok(Self::Searxng { url: url.into() })
            }
        }
    }
}

/// The Brave key stays out of logs.
impl std::fmt::Debug for WebSearch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::You => f.write_str("You"),
            Self::Brave { .. } => f.write_str("Brave"),
            Self::Searxng { url } => f.debug_struct("Searxng").field("url", url).finish(),
        }
    }
}

/// A value this build can't read, such as a provider from a newer version,
/// becomes the default instead of resetting every setting.
fn or_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + serde::de::DeserializeOwned,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(T::deserialize(value).unwrap_or_default())
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// Standing instructions, sent with every Chat message and Recipe run.
    /// Never mixed with retrieved documents.
    pub house_rules: String,
    /// The AI Chat uses. The previous file stays until a new process is Ready.
    pub active_model: Option<InstalledModel>,
    /// Installed AIs that are not in use, most recently used first. Each
    /// keeps its file in the models folder until the person removes it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub other_models: Vec<InstalledModel>,
    /// Measured prompt-processing budget: how many characters of local
    /// context this machine can comfortably feed to the model.
    pub context_budget_chars: Option<usize>,
    /// Result of the installation benchmark (kept for diagnostics).
    pub benchmark: Option<BenchmarkResult>,
    /// First-run onboarding finished.
    pub onboarding_done: bool,
    /// When true, Chat may look up public web pages from this computer.
    pub allow_online_research: bool,
    /// Includes a Brave key when one is chosen: this file is a secret too.
    #[serde(deserialize_with = "or_default")]
    pub web_search: WebSearch,
    /// Window type size: the current default, then two larger steps.
    pub text_size: TextSize,
    /// UI language: follow the computer, or pin a shipped catalog.
    pub ui_locale: UiLocalePref,
    /// "<engine release>/<model file>" that only started on the CPU build
    /// after the bundled GPU build failed. A new release tries the GPU again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu_engine_for: Option<String>,
    /// "<engine release>/<model file>" whose image file failed to start.
    /// Settings stops offering that download until either changes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vision_failed_for: Option<String>,
    /// Folder the person chose for AI models. `None` is `<app-data>/models`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub models_folder: Option<PathBuf>,
    /// The Rebost version whose What's new was last shown (or skipped on a
    /// fresh install). Missing on copies from before 1.4.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_seen_version: Option<String>,
    /// The voice model's file in the models folder, once downloaded and checked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_model: Option<String>,
    /// Dictation and audio files. Off until the person turns it on.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub voice_enabled: bool,
    /// Whisper language code for speech. `None` works it out each time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_language: Option<String>,
    /// Both search models (`crate::semantic`) are in the models folder,
    /// downloaded and checked.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub search_models: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledModel {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projector: Option<VisionProjector>,
    /// GGUF file name inside the models folder.
    pub file: String,
    /// User-facing model name, e.g. "Gemma 4 12B".
    pub name: String,
    /// Where it came from ("huggingface" | "ollama").
    pub source: String,
    /// Repo or library reference, for Settings display.
    pub reference: String,
    /// License identifier shown before download.
    pub license: Option<String>,
    /// Approximate download size in bytes.
    pub size_bytes: u64,
}

/// Vision weights installed alongside the language model.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisionProjector {
    pub file: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchmarkResult {
    /// Prompt tokens processed per second, as measured on this machine.
    pub prompt_tokens_per_second: f64,
    /// Generation tokens per second.
    pub generation_tokens_per_second: f64,
    /// When the benchmark ran (RFC 3339).
    pub measured_at: String,
    /// Model file that was measured.
    pub model_file: String,
    /// Missing on older measurements, which must be recalibrated.
    #[serde(default)]
    pub runtime: Option<BenchmarkRuntime>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchmarkRuntime {
    pub engine_build: String,
    pub accelerator: String,
    pub context_tokens: u32,
    pub batch: u32,
    pub ubatch: u32,
    pub gpu_layers: u32,
}

impl Settings {
    /// Load `settings.json`, or defaults when the file is missing or unreadable.
    pub fn load(path: &Path) -> Self {
        let mut settings: Self = crate::paths::read_json(path).unwrap_or_default();
        settings.house_rules =
            crate::limits::clip_chars(&settings.house_rules, crate::limits::HOUSE_RULES_MAX_CHARS);
        settings
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        crate::paths::write_json(path, self)
    }

    /// Whether an installed AI, the voice model or a search model points at this file.
    pub fn uses_model_file(&self, file: &str) -> bool {
        self.model_files().iter().any(|used| used == file)
    }

    /// Every file in the models folder Rebost installed (AI weights, image
    /// files, the voice model, the search models), once each.
    pub fn model_files(&self) -> Vec<String> {
        let mut files = Vec::new();
        for model in self.active_model.iter().chain(&self.other_models) {
            let projector = model.projector.as_ref().map(|p| &p.file);
            for file in std::iter::once(&model.file).chain(projector) {
                if !files.contains(file) {
                    files.push(file.clone());
                }
            }
        }
        files.extend(self.voice_model.clone());
        if self.search_models {
            files.extend(crate::semantic::MODELS.map(|model| model.file.to_string()));
        }
        files
    }

    /// Whether What's new for `running` is still to be shown: only after
    /// first run, and once per release line, so a patch release stays quiet.
    pub fn whats_new_unseen(&self, running: &str) -> bool {
        self.onboarding_done
            && self.last_seen_version.as_deref().map(release_line) != Some(release_line(running))
    }

    /// Forget other AIs, the voice model and the search models whose files
    /// are no longer in `models_dir`, and AIs that duplicate the active one.
    /// Returns true when anything changed.
    pub fn forget_missing_models(&mut self, models_dir: &Path) -> bool {
        let voice_gone = self
            .voice_model
            .as_ref()
            .is_some_and(|file| !models_dir.join(file).is_file());
        if voice_gone {
            self.voice_model = None;
            self.voice_enabled = false;
        }
        let search_gone = self.search_models
            && crate::semantic::MODELS
                .iter()
                .any(|model| !models_dir.join(model.file).is_file());
        if search_gone {
            self.search_models = false;
        }
        let before = self.other_models.len();
        let active = self.active_model.as_ref().map(|model| model.file.clone());
        let mut seen = std::collections::HashSet::new();
        self.other_models.retain(|model| {
            active.as_deref() != Some(model.file.as_str())
                && seen.insert(model.file.clone())
                && models_dir.join(&model.file).is_file()
        });
        voice_gone || search_gone || self.other_models.len() != before
    }
}

/// "1.4" for "1.4.2": the release line What's new is written for.
pub fn release_line(version: &str) -> &str {
    let mut dots = version.match_indices('.').map(|(at, _)| at);
    match (dots.next(), dots.next()) {
        (Some(_), Some(second)) => &version[..second],
        _ => version,
    }
}

/// A one-byte AI from Hugging Face.
#[cfg(test)]
pub(crate) fn test_model(file: &str) -> InstalledModel {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whats_new_waits_for_first_run_and_shows_once_per_line() {
        let fresh = Settings::default();
        assert!(!fresh.whats_new_unseen("1.4.0"));

        let upgraded = Settings {
            onboarding_done: true,
            ..Default::default()
        };
        assert!(upgraded.whats_new_unseen("1.4.0"));

        let seen = Settings {
            last_seen_version: Some("1.4.0".into()),
            ..upgraded.clone()
        };
        assert!(!seen.whats_new_unseen("1.4.0"));
        assert!(!seen.whats_new_unseen("1.4.3"));
        assert!(seen.whats_new_unseen("1.5.0"));
    }

    #[test]
    fn release_line_drops_the_patch() {
        assert_eq!(release_line("1.4.2"), "1.4");
        assert_eq!(release_line("10.12.0-beta.1"), "10.12");
        assert_eq!(release_line("1.4"), "1.4");
    }

    #[test]
    fn corrupt_json_yields_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, "{not json").unwrap();
        let settings = Settings::load(&path);
        assert!(!settings.onboarding_done);
        assert!(settings.house_rules.is_empty());
        assert!(!settings.allow_online_research);
    }

    #[test]
    fn online_research_roundtrips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let settings = Settings {
            allow_online_research: true,
            ..Default::default()
        };
        settings.save(&path).unwrap();
        let loaded = Settings::load(&path);
        assert!(loaded.allow_online_research);
    }

    #[test]
    fn web_search_roundtrips_and_unknown_providers_fall_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let settings = Settings {
            web_search: WebSearch::Brave {
                key: "BSA-key".into(),
            },
            ..Default::default()
        };
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path).web_search, settings.web_search);

        std::fs::write(
            &path,
            r#"{"houseRules":"Keep it short.","webSearch":{"provider":"kagi"}}"#,
        )
        .unwrap();
        let loaded = Settings::load(&path);
        assert_eq!(loaded.house_rules, "Keep it short.");
        assert_eq!(loaded.web_search, WebSearch::You);
    }

    #[test]
    fn web_search_is_checked_before_saving() {
        let brave = |key: &str| WebSearch::Brave { key: key.into() }.checked();
        assert_eq!(
            brave("  BSA-key \n"),
            Ok(WebSearch::Brave {
                key: "BSA-key".into()
            })
        );
        assert_eq!(brave(" "), Err("errors.searchKey"));
        assert_eq!(brave("two words"), Err("errors.searchKey"));

        let searxng = |url: &str| WebSearch::Searxng { url: url.into() }.checked();
        assert_eq!(
            searxng(" http://192.168.1.20:8888/searx/?q=old#top "),
            Ok(WebSearch::Searxng {
                url: "http://192.168.1.20:8888/searx/".into()
            })
        );
        for bad in [
            "192.168.1.20:8888",
            "ftp://searx.lan/",
            "https://me:secret@searx.lan/",
            "file:///etc/passwd",
        ] {
            assert_eq!(searxng(bad), Err("errors.searchAddress"), "{bad}");
        }
    }

    #[test]
    fn debug_output_leaves_the_brave_key_out() {
        let settings = Settings {
            web_search: WebSearch::Brave {
                key: "BSA-secret".into(),
            },
            ..Default::default()
        };
        assert!(!format!("{settings:?}").contains("BSA-secret"));
    }

    #[test]
    fn text_size_roundtrips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let settings = Settings {
            text_size: TextSize::Larger,
            ..Default::default()
        };
        settings.save(&path).unwrap();
        let loaded = Settings::load(&path);
        assert_eq!(loaded.text_size, TextSize::Larger);
    }

    #[test]
    fn unknown_text_size_becomes_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(
            &path,
            r#"{"houseRules":"Keep it short.","textSize":"huge"}"#,
        )
        .unwrap();
        let loaded = Settings::load(&path);
        assert_eq!(loaded.house_rules, "Keep it short.");
        assert_eq!(loaded.text_size, TextSize::Default);
    }

    #[test]
    fn ui_locale_roundtrips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let settings = Settings {
            ui_locale: UiLocalePref::Ca,
            ..Default::default()
        };
        settings.save(&path).unwrap();
        let loaded = Settings::load(&path);
        assert_eq!(loaded.ui_locale, UiLocalePref::Ca);
    }

    #[test]
    fn unknown_ui_locale_becomes_system() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, r#"{"uiLocale":"klingon"}"#).unwrap();
        let loaded = Settings::load(&path);
        assert_eq!(loaded.ui_locale, UiLocalePref::System);
    }

    #[test]
    fn other_models_roundtrip_and_are_omitted_when_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        Settings::default().save(&path).unwrap();
        assert!(!std::fs::read_to_string(&path)
            .unwrap()
            .contains("otherModels"));
        let settings = Settings {
            active_model: Some(test_model("a.gguf")),
            other_models: vec![test_model("b.gguf")],
            ..Default::default()
        };
        settings.save(&path).unwrap();
        let loaded = Settings::load(&path);
        assert_eq!(loaded.other_models.len(), 1);
        assert_eq!(loaded.other_models[0].file, "b.gguf");
    }

    #[test]
    fn missing_and_duplicate_other_models_are_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        for file in ["a.gguf", "b.gguf"] {
            std::fs::write(dir.path().join(file), b"x").unwrap();
        }
        let mut settings = Settings {
            active_model: Some(test_model("a.gguf")),
            other_models: vec![
                test_model("a.gguf"),
                test_model("b.gguf"),
                test_model("b.gguf"),
                test_model("gone.gguf"),
            ],
            ..Default::default()
        };
        assert!(settings.forget_missing_models(dir.path()));
        let files: Vec<_> = settings
            .other_models
            .iter()
            .map(|m| m.file.as_str())
            .collect();
        assert_eq!(files, ["b.gguf"]);
        assert!(!settings.forget_missing_models(dir.path()));
    }

    #[test]
    fn model_files_in_use_include_projectors() {
        let mut other = test_model("b.gguf");
        other.projector = Some(VisionProjector {
            file: "vision-1.gguf".into(),
            size_bytes: 1,
        });
        let settings = Settings {
            active_model: Some(test_model("a.gguf")),
            other_models: vec![other],
            ..Default::default()
        };
        assert!(settings.uses_model_file("a.gguf"));
        assert!(settings.uses_model_file("vision-1.gguf"));
        assert!(!settings.uses_model_file("c.gguf"));
    }

    #[test]
    fn model_files_list_each_file_once() {
        let mut active = test_model("a.gguf");
        active.projector = Some(VisionProjector {
            file: "vision-1.gguf".into(),
            size_bytes: 1,
        });
        let mut other = test_model("b.gguf");
        other.projector = active.projector.clone();
        let settings = Settings {
            active_model: Some(active),
            other_models: vec![other, test_model("a.gguf")],
            ..Default::default()
        };
        assert_eq!(
            settings.model_files(),
            ["a.gguf", "vision-1.gguf", "b.gguf"]
        );
    }

    #[test]
    fn voice_model_moves_with_the_ai_and_is_forgotten_when_gone() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = Settings {
            voice_model: Some("ggml-small.bin".into()),
            voice_enabled: true,
            ..Default::default()
        };
        assert_eq!(settings.model_files(), ["ggml-small.bin"]);
        assert!(settings.uses_model_file("ggml-small.bin"));
        assert!(settings.forget_missing_models(dir.path()));
        assert_eq!(settings.voice_model, None);
        assert!(!settings.voice_enabled);
    }

    #[test]
    fn search_models_move_with_the_ai_and_are_forgotten_when_one_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = Settings {
            search_models: true,
            ..Default::default()
        };
        let files = crate::semantic::MODELS.map(|model| model.file);
        assert_eq!(settings.model_files(), files);
        std::fs::write(dir.path().join(files[0]), b"").unwrap();
        assert!(settings.forget_missing_models(dir.path()));
        assert!(!settings.search_models);
        assert!(settings.model_files().is_empty());
    }

    #[test]
    fn models_folder_roundtrips_and_defaults_to_none() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        Settings::default().save(&path).unwrap();
        assert!(!std::fs::read_to_string(&path)
            .unwrap()
            .contains("modelsFolder"));
        let chosen = dir.path().join("AI");
        Settings {
            models_folder: Some(chosen.clone()),
            ..Default::default()
        }
        .save(&path)
        .unwrap();
        assert_eq!(Settings::load(&path).models_folder, Some(chosen));
    }

    #[test]
    fn house_rules_are_clipped_on_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let long = "x".repeat(crate::limits::HOUSE_RULES_MAX_CHARS + 50);
        std::fs::write(&path, serde_json::json!({ "houseRules": long }).to_string()).unwrap();
        let loaded = Settings::load(&path);
        assert_eq!(
            loaded.house_rules.chars().count(),
            crate::limits::HOUSE_RULES_MAX_CHARS
        );
    }
}
