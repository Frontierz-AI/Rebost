//! llama.cpp `llama-server` as a child process.
//!
//! Generation is its only job. Chat sees "Warming up..." and then tokens.
//! Settings shows the server's local address and API key so other apps on
//! this computer can use the same AI.

pub mod bench;
mod binary;
mod budget;
pub mod catalog;
pub mod download;
mod gguf;
mod gpu;
mod install;
mod messages;
pub mod models;
mod pin;
mod process;
mod ready;
mod reasoning;
mod relocate;
pub(crate) mod server;
mod stream;
mod think;
pub(crate) mod tune;
pub mod vision;
mod wire;

pub(crate) use budget::PromptTooLong;
pub(crate) use gpu::runs_x64_on_arm;
pub use pin::{
    current_engine_pin, find_bundled_engine_archive, preferred_engine_pin, ENGINE_BUILD,
    ENGINE_RELEASE,
};
pub use relocate::MOVE_ID;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::sync::Arc;
use std::time::Duration;
use tokio::process::Child;

use crate::core::Ctx;
use crate::settings::InstalledModel;
use process::{kill_stale_llama_servers, USER_AGENT};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EngineState {
    NoModel,
    Downloading,
    Stopped,
    Starting,
    Ready,
    Error,
}

/// Local OpenAI-compatible address and key, shown in Settings.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiAccess {
    /// `None` while the AI is not running; the port changes on each start.
    pub url: Option<String>,
    pub key: String,
}

/// Random per launch: 244 bits from two v4 UUIDs.
pub(crate) fn new_api_key() -> String {
    let (a, b) = (uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
    format!("rebost-{}{}", a.simple(), b.simple())
}

pub(crate) fn engine_client(api_key: &str) -> reqwest::Client {
    let mut headers = reqwest::header::HeaderMap::new();
    let mut auth = reqwest::header::HeaderValue::from_str(&format!("Bearer {api_key}"))
        .expect("API key is ASCII");
    auth.set_sensitive(true);
    headers.insert(reqwest::header::AUTHORIZATION, auth);
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .default_headers(headers)
        .connect_timeout(Duration::from_secs(30))
        .build()
        .expect("reqwest client")
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub vision: Option<vision::VisionLimits>,
    pub state: EngineState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_name: Option<String>,
}

struct Inner {
    child: Option<Child>,
    port: u16,
    model_file: String,
    benchmark_runtime: Option<crate::settings::BenchmarkRuntime>,
    reasoning: Option<reasoning::ReasoningCaps>,
    chat_stall: Duration,
    flatten_tools: bool,
    tools_rejected: bool,
}

pub struct Engine {
    vision: std::sync::Mutex<Option<vision::VisionLimits>>,
    disabled_vision: std::sync::Mutex<Option<String>>,
    /// Why image support last failed to start, for Diagnostics.
    vision_error: std::sync::Mutex<Option<String>>,
    fallback_reason: std::sync::Mutex<Option<String>>,
    install_lock: tokio::sync::Mutex<()>,
    ctx: Arc<Ctx>,
    /// Sent as a bearer token on every request to llama-server.
    api_key: String,
    pub client: reqwest::Client,
    download_client: reqwest::Client,
    inner: tokio::sync::Mutex<Inner>,
    /// Serializes first-time engine download + spawn so two chat/warmup
    /// callers cannot both fetch llama.cpp.
    start_lock: tokio::sync::Mutex<()>,
    benchmark_lock: tokio::sync::Mutex<()>,
    status: std::sync::Mutex<EngineStatus>,
    downloads: std::sync::Mutex<HashMap<String, download::DownloadControl>>,
    /// Chat completions in flight — the install benchmark waits until this is 0.
    generation_in_flight: AtomicUsize,
    /// Optional CUDA/OpenCL already failed this session; stay on the bundled pin.
    skip_optional: AtomicBool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(from = "wire::Message", into = "wire::Message")]
pub struct ChatMessage {
    pub images: Vec<String>,
    pub role: String,
    /// `None` serializes as JSON null — required for assistant tool-call turns.
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl ChatMessage {
    pub fn text(role: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            images: Vec::new(),
            role: role.into(),
            content: Some(content.into()),
            tool_calls: None,
            tool_call_id: None,
            name: None,
        }
    }

    pub fn as_text(&self) -> &str {
        self.content.as_deref().unwrap_or("")
    }
}

/// One OpenAI-style tool call (`type: function`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolCall {
    pub id: String,
    #[serde(rename = "type")]
    pub call_type: String,
    pub function: ToolCallFunction,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolCallFunction {
    pub name: String,
    pub arguments: String,
}

impl ToolCall {
    pub fn function(
        id: impl Into<String>,
        name: impl Into<String>,
        arguments: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            call_type: "function".into(),
            function: ToolCallFunction {
                name: name.into(),
                arguments: arguments.into(),
            },
        }
    }
}

/// Whether this completion should use native model thinking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChatThinking {
    /// Force thinking off. Extra search queries and Off / Light stay here.
    #[default]
    Off,
    /// Cheapest native think the loaded chat template supports.
    Deep,
}

/// The part of a turn a completion serves. Names the round in the timings log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Round {
    Answer,
    /// An answer round without the tools an earlier round of the turn offered.
    ForcedAnswer,
    ExtraQueries,
    CitationReview,
    Chapter,
}

impl std::fmt::Display for Round {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Answer => "answer",
            Self::ForcedAnswer => "forced-answer",
            Self::ExtraQueries => "extra-queries",
            Self::CitationReview => "citation-review",
            Self::Chapter => "chapter",
        })
    }
}

/// Options for one `/v1/chat/completions` round.
#[derive(Debug, Clone)]
pub struct ChatOptions {
    pub round: Round,
    pub temperature: f32,
    pub max_tokens: u32,
    pub cache_prompt: bool,
    pub thinking: ChatThinking,
    pub tools: Option<serde_json::Value>,
    pub tool_choice: Option<String>,
}

impl ChatOptions {
    pub fn stream(round: Round, temperature: f32, max_tokens: u32) -> Self {
        Self {
            round,
            temperature,
            max_tokens,
            cache_prompt: true,
            thinking: ChatThinking::Off,
            tools: None,
            tool_choice: None,
        }
    }

    pub fn once(round: Round, temperature: f32, max_tokens: u32) -> Self {
        Self {
            round,
            temperature,
            max_tokens,
            cache_prompt: false,
            thinking: ChatThinking::Off,
            tools: None,
            tool_choice: None,
        }
    }
}

/// llama-server's `timings` for one completion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timings {
    /// Prompt tokens evaluated for this request.
    pub prompt_n: u64,
    /// Prompt tokens reused from the KV cache.
    pub cache_n: u64,
    pub prompt_ms: f64,
    pub prompt_per_second: f64,
    pub predicted_n: u64,
    pub predicted_per_second: f64,
}

impl Timings {
    fn from_json(timings: &serde_json::Value) -> Self {
        let count = |key: &str| timings[key].as_u64().unwrap_or(0);
        let number = |key: &str| timings[key].as_f64().unwrap_or(0.0);
        Self {
            prompt_n: count("prompt_n"),
            cache_n: count("cache_n"),
            prompt_ms: number("prompt_ms"),
            prompt_per_second: number("prompt_per_second"),
            predicted_n: count("predicted_n"),
            predicted_per_second: number("predicted_per_second"),
        }
    }
}

impl Engine {
    pub fn ctx(&self) -> &Arc<Ctx> {
        &self.ctx
    }

    pub fn catalog_client(&self) -> &reqwest::Client {
        &self.download_client
    }

    pub fn new(ctx: Arc<Ctx>) -> Arc<Self> {
        // The person's own folder and AIs wait, untouched, while the
        // organization's folder is in use.
        if ctx.policy.models_folder.is_none() {
            // A move the last run left half done: finish or undo it, under the
            // same rule, before anything looks at the models folder.
            let models_dir = ctx.models_dir();
            match crate::models_folder::recover(ctx.paths.base(), &models_dir) {
                Some(crate::models_folder::Recovered::Finished { kept }) => {
                    log::warn!("finished an interrupted AI move; kept {kept} old file(s)");
                    ctx.models_move_kept
                        .store(kept, std::sync::atomic::Ordering::Relaxed);
                }
                Some(crate::models_folder::Recovered::RolledBack) => {
                    log::warn!("undid an interrupted AI move")
                }
                None => {}
            }
            // An unplugged models drive must not make installed AIs look deleted.
            let forgot = !ctx.models_folder_missing()
                && crate::core::write_lock(&ctx.settings).forget_missing_models(&models_dir);
            if forgot {
                ctx.save_settings();
            }
        }
        let model_name = ctx.active_model().map(|m| m.name);
        let state = if model_name.is_some() {
            EngineState::Stopped
        } else {
            EngineState::NoModel
        };
        kill_stale_llama_servers(ctx.paths.base());
        binary::remove_old_builds(&ctx.paths.engine_dir());
        let api_key = new_api_key();
        Arc::new(Self {
            vision: std::sync::Mutex::new(None),
            disabled_vision: std::sync::Mutex::new(None),
            vision_error: std::sync::Mutex::new(None),
            fallback_reason: std::sync::Mutex::new(None),
            install_lock: tokio::sync::Mutex::new(()),
            ctx,
            client: engine_client(&api_key),
            api_key,
            download_client: reqwest::Client::builder()
                .user_agent(USER_AGENT)
                .https_only(true)
                .redirect(reqwest::redirect::Policy::limited(5))
                .http1_only()
                .pool_max_idle_per_host(8)
                .connect_timeout(Duration::from_secs(30))
                .tcp_nodelay(true)
                .build()
                .expect("reqwest download client"),
            inner: tokio::sync::Mutex::new(Inner {
                child: None,
                port: 0,
                model_file: String::new(),
                benchmark_runtime: None,
                reasoning: None,
                chat_stall: Duration::from_secs(90),
                flatten_tools: false,
                tools_rejected: false,
            }),
            start_lock: tokio::sync::Mutex::new(()),
            benchmark_lock: tokio::sync::Mutex::new(()),
            status: std::sync::Mutex::new(EngineStatus {
                vision: None,
                state,
                detail: None,
                model_name,
            }),
            downloads: std::sync::Mutex::new(HashMap::new()),
            generation_in_flight: AtomicUsize::new(0),
            skip_optional: AtomicBool::new(false),
        })
    }

    pub fn active_accelerator(&self) -> Option<String> {
        let inner = self.inner.try_lock().ok()?;
        inner.child.as_ref()?;
        inner
            .benchmark_runtime
            .as_ref()
            .map(|runtime| runtime.accelerator.clone())
    }

    fn record_fallback(&self, reason: String) {
        *crate::core::mutex_lock(&self.fallback_reason) = Some(reason);
    }

    pub fn last_fallback(&self) -> Option<String> {
        crate::core::mutex_lock(&self.fallback_reason).clone()
    }

    pub fn status(&self) -> EngineStatus {
        crate::core::mutex_lock(&self.status).clone()
    }

    pub(crate) fn api_key(&self) -> &str {
        &self.api_key
    }

    pub async fn api_access(&self) -> ApiAccess {
        let ready = self.status().state == EngineState::Ready;
        let inner = self.inner.lock().await;
        ApiAccess {
            url: (ready && inner.child.is_some() && inner.port != 0)
                .then(|| format!("http://127.0.0.1:{}/v1", inner.port)),
            key: self.api_key.clone(),
        }
    }

    fn set_status(&self, state: EngineState, detail: Option<String>) {
        let model_name = self.active_model().map(|m| m.name);
        let status = EngineStatus {
            vision: if state == EngineState::Ready {
                self.vision_limits()
            } else {
                None
            },
            state,
            detail,
            model_name,
        };
        *crate::core::mutex_lock(&self.status) = status.clone();
        if let Ok(payload) = serde_json::to_value(&status) {
            self.ctx.events.emit("rebost://engine", payload);
        }
    }

    fn active_model(&self) -> Option<InstalledModel> {
        self.ctx.active_model()
    }
}

/// Resolves as soon as Chat Stop is set. Used with `select!` so warmup and a
/// stalled HTTP body do not ignore cancel until the next byte.
pub(crate) async fn wait_if_cancelled(cancel: &AtomicBool) {
    loop {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// A streamed piece of model output, already sorted into thinking vs answer.
pub enum StreamEvent<'a> {
    ResetAnswer,
    Thinking(&'a str),
    Answer(&'a str),
    /// The stream turned out to be reasoning-first without an opening tag
    /// (a lone `</think>` appeared): everything streamed as answer so far
    /// was actually thinking.
    PromoteAnswerToThinking,
}

#[derive(Debug, Default, Clone)]
pub struct ChatOutput {
    pub answer: String,
    pub thinking: String,
    pub tool_calls: Vec<ToolCall>,
    pub finish_reason: Option<String>,
    pub timings: Option<Timings>,
}
