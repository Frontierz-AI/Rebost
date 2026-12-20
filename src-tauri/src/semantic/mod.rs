//! Search by meaning on this computer: two small pinned models, one optional
//! download, each served by its own llama-server on loopback.
//!
//! EmbeddingGemma turns passages and questions into vectors
//! (`search::vectors`), and the Qwen3 reranker scores candidate passages
//! against the question (`search::hybrid`). A server starts on first use with
//! the engine build Chat runs on and stops after `IDLE` unused. Without the
//! models, search works by words alone.

mod backfill;

pub use backfill::{embed_pending, run as backfill};

use anyhow::{anyhow, bail, ensure, Result};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::process::Child;

use crate::core::{mutex_lock, read_lock, Ctx};
use crate::engine::download::PinnedFile;
use crate::engine::server::{self, Launch};
use crate::limits::clip_chars;
use crate::types::SourcePassage;

/// Google's quantization-aware Q8_0 build, converted by ggml-org, pinned to one commit.
pub const EMBEDDER: PinnedFile = PinnedFile {
    id: "search-embedder",
    name: "EmbeddingGemma 300M",
    file: "embeddinggemma-300m-qat-Q8_0.gguf",
    url: "https://huggingface.co/ggml-org/embeddinggemma-300m-qat-q8_0-GGUF/resolve/66f974f8cd48cc3b9c41c516b95508e75b4bee64/embeddinggemma-300m-qat-Q8_0.gguf",
    size: 328_577_056,
    sha256: "6fa0c02a9c302be6f977521d399b4de3a46310a4f2621ee0063747881b673f67",
};

/// ggml-org's Q8_0 conversion, pinned to one commit. Its GGUF carries the
/// rerank prompt llama-server fills in.
pub const RERANKER: PinnedFile = PinnedFile {
    id: "search-reranker",
    name: "Qwen3 Reranker 0.6B",
    file: "qwen3-reranker-0.6b-q8_0.gguf",
    url: "https://huggingface.co/ggml-org/Qwen3-Reranker-0.6B-Q8_0-GGUF/resolve/a02f48bb4f057028298c21fa033da2b30d7742d5/qwen3-reranker-0.6b-q8_0.gguf",
    size: 639_153_184,
    sha256: "22c9979ce4fbcdc5acdc310c6641c32797eff1aa980b8f7a2db8a8ea23429a48",
};

pub const MODELS: [PinnedFile; 2] = [EMBEDDER, RERANKER];

const IDLE: Duration = Duration::from_secs(5 * 60);
/// The first start on a Mac also compiles GPU shaders.
const START_TIMEOUT: Duration = Duration::from_secs(120);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
/// Longest question sent, in characters.
const QUERY_CHARS: usize = 1_000;
/// The reranker reads the start of each passage. Shorter is faster.
const RERANK_CHARS: usize = 1_000;
/// Inputs the servers refuse are halved down to this many characters.
const MIN_CHARS: usize = 100;

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Embed,
    Rerank,
}

impl Role {
    fn name(self) -> &'static str {
        match self {
            Role::Embed => "embed",
            Role::Rerank => "rerank",
        }
    }

    fn model(self) -> PinnedFile {
        match self {
            Role::Embed => EMBEDDER,
            Role::Rerank => RERANKER,
        }
    }

    fn flags(self) -> &'static [&'static str] {
        match self {
            // EmbeddingGemma was trained with mean pooling.
            Role::Embed => &["--embedding", "--pooling", "mean"],
            Role::Rerank => &["--rerank"],
        }
    }
}

struct Running {
    child: Child,
    port: u16,
    used: Instant,
}

pub struct Semantic {
    api_key: String,
    client: reqwest::Client,
    /// Chat's llama-server, once it has started.
    binary: Mutex<Option<PathBuf>>,
    embedder: tokio::sync::Mutex<Option<Running>>,
    reranker: tokio::sync::Mutex<Option<Running>>,
    work: tokio::sync::Notify,
}

impl Default for Semantic {
    fn default() -> Self {
        let api_key = crate::engine::new_api_key();
        Self {
            client: crate::engine::engine_client(&api_key),
            api_key,
            binary: Mutex::new(None),
            embedder: Default::default(),
            reranker: Default::default(),
            work: Default::default(),
        }
    }
}

/// Both models are installed and in the models folder. Rebost downloads them
/// into the person's own folder, so an organization's folder has none.
pub fn installed(ctx: &Ctx) -> bool {
    if ctx.policy.models_folder.is_some() || !read_lock(&ctx.settings).search_models {
        return false;
    }
    let dir = ctx.models_dir();
    MODELS.iter().all(|model| dir.join(model.file).is_file())
}

#[derive(Deserialize)]
struct Embeddings {
    data: Vec<Embedding>,
}

#[derive(Deserialize)]
struct Embedding {
    index: usize,
    embedding: Vec<f32>,
}

#[derive(Deserialize)]
struct Ranking {
    results: Vec<Ranked>,
}

#[derive(Deserialize)]
struct Ranked {
    index: usize,
    relevance_score: f32,
}

/// A passage under its document title and section, as both models read it.
fn passage_text(passage: &SourcePassage) -> (&str, String) {
    let title = passage.title.trim();
    let text = match passage.section.as_deref() {
        Some(section) => format!("{section}\n\n{}", passage.body),
        None => passage.body.clone(),
    };
    (if title.is_empty() { "none" } else { title }, text)
}

impl Semantic {
    /// Chat's engine started from `binary`, so the search servers can too.
    pub fn use_engine(&self, binary: &Path) {
        *mutex_lock(&self.binary) = Some(binary.to_path_buf());
        self.wake();
    }

    /// Look for passages to embed: new files, or the models just installed.
    pub fn wake(&self) {
        self.work.notify_one();
    }

    fn slot(&self, role: Role) -> &tokio::sync::Mutex<Option<Running>> {
        match role {
            Role::Embed => &self.embedder,
            Role::Rerank => &self.reranker,
        }
    }

    async fn port(&self, ctx: &Ctx, role: Role) -> Result<u16> {
        let mut slot = self.slot(role).lock().await;
        if let Some(running) = slot.as_mut() {
            if matches!(running.child.try_wait(), Ok(None)) {
                running.used = Instant::now();
                return Ok(running.port);
            }
            log::warn!("search {} server exited; starting it again", role.name());
        }
        let running = self.start(ctx, role).await?;
        let port = running.port;
        *slot = Some(running);
        Ok(port)
    }

    async fn start(&self, ctx: &Ctx, role: Role) -> Result<Running> {
        let binary = mutex_lock(&self.binary)
            .clone()
            .ok_or_else(|| anyhow!("the AI engine has not started yet"))?;
        let port = server::free_port()?;
        let model = ctx.models_dir().join(role.model().file);
        let model = model.to_string_lossy();
        let port_arg = port.to_string();
        let mut args: Vec<String> = [
            "-m",
            &model,
            "--host",
            "127.0.0.1",
            "--port",
            &port_arg,
            // Two requests at a time, each up to 2,048 tokens: EmbeddingGemma's
            // whole context, and a long passage with its question for the reranker.
            "-c",
            "4096",
            "-np",
            "2",
            // An embedding or a rerank pair must fit one batch.
            "-b",
            "2048",
            "-ub",
            "2048",
            "--no-webui",
        ]
        .into_iter()
        .chain(role.flags().iter().copied())
        .map(String::from)
        .collect();
        if read_lock(&ctx.runtime_plan)
            .as_ref()
            .is_some_and(|plan| plan.cpu_only)
        {
            args.extend(["--device", "none", "--no-op-offload"].map(String::from));
        }
        let mut child = server::spawn(
            ctx.paths.base(),
            Launch {
                binary: &binary,
                api_key: &self.api_key,
                args,
                role: &format!("llama-server-{}", role.name()),
                log: ctx
                    .paths
                    .logs_dir()
                    .join(format!("search-{}.log", role.name())),
            },
        )?;
        let started = Instant::now();
        while !server::health_ok(&self.client, port).await {
            if let Some(status) = child.try_wait()? {
                bail!("search {} server exited ({status})", role.name());
            }
            if started.elapsed() > START_TIMEOUT {
                let _ = child.kill().await;
                bail!("search {} server did not start", role.name());
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        log::info!(
            "search {} server ready on 127.0.0.1:{port} after {} ms",
            role.name(),
            started.elapsed().as_millis()
        );
        Ok(Running {
            child,
            port,
            used: Instant::now(),
        })
    }

    /// `Ok(None)` when the server turns a text down as too long: llama-server
    /// does not truncate, it refuses a text longer than a batch or a slot.
    async fn post<T: DeserializeOwned>(
        &self,
        ctx: &Ctx,
        role: Role,
        path: &str,
        body: &serde_json::Value,
    ) -> Result<Option<T>> {
        let port = self.port(ctx, role).await?;
        let response = self
            .client
            .post(format!("http://127.0.0.1:{port}{path}"))
            .json(body)
            .timeout(REQUEST_TIMEOUT)
            .send()
            .await?;
        let status = response.status();
        if status.is_success() {
            return Ok(Some(response.json().await?));
        }
        let detail = response.text().await.unwrap_or_default();
        if detail.contains("too large") || detail.contains("exceed_context_size") {
            log::info!("search {} server turned a text down: {detail}", role.name());
            return Ok(None);
        }
        bail!("search {} server answered {status}: {detail}", role.name())
    }

    /// One vector per question, with EmbeddingGemma's retrieval prompt.
    pub async fn embed_queries(&self, ctx: &Ctx, queries: &[&str]) -> Result<Vec<Vec<f32>>> {
        let inputs = queries
            .iter()
            .map(|query| {
                format!(
                    "task: search result | query: {}",
                    clip_chars(query, QUERY_CHARS)
                )
            })
            .collect();
        self.embed(ctx, inputs).await
    }

    /// One vector per passage, with EmbeddingGemma's document prompt.
    pub(crate) async fn embed_passages(
        &self,
        ctx: &Ctx,
        passages: &[SourcePassage],
    ) -> Result<Vec<Vec<f32>>> {
        let inputs = passages
            .iter()
            .map(|passage| {
                let (title, text) = passage_text(passage);
                format!("title: {title} | text: {text}")
            })
            .collect();
        self.embed(ctx, inputs).await
    }

    async fn embed(&self, ctx: &Ctx, inputs: Vec<String>) -> Result<Vec<Vec<f32>>> {
        if let Some(vectors) = self.post_embeddings(ctx, &inputs).await? {
            return Ok(vectors);
        }
        // A text was too long. Send them one by one and halve any refused.
        // One still refused gets the zero vector, which matches nothing, so
        // a single odd passage cannot hold up the rest.
        let mut vectors = Vec::with_capacity(inputs.len());
        for mut input in inputs {
            loop {
                if let Some(mut vector) = self
                    .post_embeddings(ctx, std::slice::from_ref(&input))
                    .await?
                {
                    vectors.append(&mut vector);
                    break;
                }
                let half = input.chars().count() / 2;
                if half < MIN_CHARS {
                    vectors.push(vec![0.0; crate::search::vectors::DIMS]);
                    break;
                }
                input = clip_chars(&input, half);
            }
        }
        Ok(vectors)
    }

    async fn post_embeddings(&self, ctx: &Ctx, inputs: &[String]) -> Result<Option<Vec<Vec<f32>>>> {
        let body = json!({ "input": inputs });
        let Some(mut reply) = self
            .post::<Embeddings>(ctx, Role::Embed, "/v1/embeddings", &body)
            .await?
        else {
            return Ok(None);
        };
        ensure!(
            reply.data.len() == inputs.len(),
            "{} vectors for {} texts",
            reply.data.len(),
            inputs.len()
        );
        reply.data.sort_by_key(|item| item.index);
        Ok(Some(
            reply.data.into_iter().map(|item| item.embedding).collect(),
        ))
    }

    /// How relevant each passage is to the question, from 0 to 1.
    pub async fn rerank(
        &self,
        ctx: &Ctx,
        query: &str,
        passages: &[SourcePassage],
    ) -> Result<Vec<f32>> {
        if passages.is_empty() {
            return Ok(Vec::new());
        }
        let query = clip_chars(query, QUERY_CHARS);
        let mut chars = RERANK_CHARS;
        loop {
            let documents: Vec<String> = passages
                .iter()
                .map(|passage| {
                    let (title, text) = passage_text(passage);
                    clip_chars(&format!("{title}\n{text}"), chars)
                })
                .collect();
            let body = json!({ "query": query, "documents": documents });
            if let Some(reply) = self
                .post::<Ranking>(ctx, Role::Rerank, "/v1/rerank", &body)
                .await?
            {
                let mut scores = vec![0.0; passages.len()];
                for item in reply.results {
                    if let Some(score) = scores.get_mut(item.index) {
                        *score = item.relevance_score;
                    }
                }
                return Ok(scores);
            }
            chars /= 2;
            ensure!(chars >= MIN_CHARS, "the search server refused the passages");
        }
    }

    /// Stop the servers unused for `IDLE`.
    pub async fn stop_if_idle(&self, ctx: &Ctx) {
        for role in [Role::Embed, Role::Rerank] {
            // A server that is starting holds its slot.
            let Ok(mut slot) = self.slot(role).try_lock() else {
                continue;
            };
            if let Some(running) = slot.take_if(|running| running.used.elapsed() >= IDLE) {
                shut_down(ctx, role, running).await;
            }
        }
    }

    pub async fn stop(&self, ctx: &Ctx) {
        for role in [Role::Embed, Role::Rerank] {
            if let Some(running) = self.slot(role).lock().await.take() {
                shut_down(ctx, role, running).await;
            }
        }
    }

    /// On exit, without waiting for a request in flight.
    pub fn stop_blocking(&self) {
        for role in [Role::Embed, Role::Rerank] {
            if let Ok(mut slot) = self.slot(role).try_lock() {
                if let Some(pid) = slot.take().and_then(|running| running.child.id()) {
                    server::force_kill_pid(pid);
                }
            }
        }
    }
}

/// The vectors held in memory go with the embedder.
async fn shut_down(ctx: &Ctx, role: Role, mut running: Running) {
    let _ = running.child.kill().await;
    log::info!("search {} server stopped", role.name());
    if role == Role::Embed {
        ctx.search.vectors.unload();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passages_read_with_their_title_and_section() {
        let mut passage = SourcePassage {
            anchor: None,
            written_by_rebost: false,
            sid: String::new(),
            document_id: "d1".into(),
            shelf_id: "s1".into(),
            title: " ".into(),
            section: Some("Termination".into()),
            page_start: None,
            page_end: None,
            body: "Either party may end this agreement.".into(),
            path: "/pact.md".into(),
            score: 1.0,
        };
        assert_eq!(
            passage_text(&passage),
            (
                "none",
                "Termination\n\nEither party may end this agreement.".into()
            )
        );
        passage.title = "Pact".into();
        passage.section = None;
        assert_eq!(
            passage_text(&passage),
            ("Pact", "Either party may end this agreement.".into())
        );
    }
}
