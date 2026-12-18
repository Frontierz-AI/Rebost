//! Offline, real-model quality gate. See docs/experience-quality.md for inputs and thresholds.
mod common;

use common::*;
use rebost::chat::{
    conversations::{Conversations, StoredMessage},
    ChatService,
};
use rebost::core::{Ctx, Events};
use rebost::engine::Engine;
use rebost::ingest::extract::ExtractorSettings;
use rebost::settings::InstalledModel;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Timeline(Mutex<Vec<(Instant, Value)>>);
impl Events for Timeline {
    fn emit(&self, name: &str, value: Value) {
        if name == "rebost://chat" {
            self.0.lock().unwrap().push((Instant::now(), value));
        }
    }
}

/// The engine's per-round timings, tool calls and citation review outcomes, read from the app log.
struct EngineLog(Mutex<Vec<String>>);
static ENGINE_LOG: EngineLog = EngineLog(Mutex::new(Vec::new()));
impl log::Log for EngineLog {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Info
    }
    fn log(&self, record: &log::Record) {
        let line = record.args().to_string();
        if ["engine round ", "tool call: ", "citation review: "]
            .iter()
            .any(|prefix| line.starts_with(prefix))
        {
            self.0.lock().unwrap().push(line);
        }
    }
    fn flush(&self) {}
}

struct Asked {
    answer: StoredMessage,
    ttft_ms: u128,
    total_ms: u128,
    /// One entry per completion of the turn, in order.
    rounds: Vec<Value>,
    tools: Vec<String>,
    /// Whether the citation review ran and its revision replaced the answer.
    review_kept: Option<bool>,
}

impl Asked {
    /// Share of the prompt that llama-server took from its KV cache when the turn's
    /// first answer round started. Later rounds of the turn extend that prompt.
    fn reuse(&self) -> f64 {
        let first = self
            .rounds
            .iter()
            .find(|round| round["round"] == "answer")
            .expect("answer round");
        let count = |key: &str| first[key].as_f64().expect("token count");
        let share = count("cache_n") / (count("cache_n") + count("prompt_n"));
        (share * 1000.0).round() / 1000.0
    }

    fn report(&self, label: &str) -> Value {
        json!({"turn": label, "ttft_ms": self.ttft_ms, "total_ms": self.total_ms, "reuse": self.reuse(), "rounds": self.rounds, "tools": self.tools, "citation_review_kept": self.review_kept})
    }
}

async fn ask(
    chat: &Arc<ChatService>,
    events: &Timeline,
    thread_id: &str,
    shelf: &str,
    question: &str,
) -> Asked {
    let started = Instant::now();
    let answer = tokio::time::timeout(
        Duration::from_secs(180),
        chat.send_message(thread_id, question, Some(shelf.to_string())),
    )
    .await
    .expect("answer deadline")
    .unwrap();
    let total_ms = started.elapsed().as_millis();
    let lines = std::mem::take(&mut *ENGINE_LOG.0.lock().unwrap());
    eprintln!(
        "QUALITY_TURN {question} -> {}\n{}",
        answer.text,
        lines.join("\n")
    );
    assert_eq!(answer.status, "done", "{question}: {}", answer.text);
    let ttft_ms = events
        .0
        .lock()
        .unwrap()
        .iter()
        .find(|(time, event)| {
            *time >= started && event["threadId"] == thread_id && event["kind"] == "delta"
        })
        .map(|(time, _)| time.duration_since(started).as_millis())
        .expect("visible answer delta");
    assert!(
        ttft_ms < threshold("REBOST_MAX_TTFT_MS", 30_000) as u128,
        "{question}: TTFT={ttft_ms}ms"
    );
    let rounds = lines
        .iter()
        .filter_map(|line| line.strip_prefix("engine round ")?.split_once(": "))
        .map(|(name, fields)| {
            let mut round = json!({ "round": name });
            for (key, value) in fields.split_whitespace().filter_map(|f| f.split_once('=')) {
                round[key] = serde_json::from_str(value).expect("numeric timing");
            }
            round
        })
        .collect();
    let tools = lines
        .iter()
        .filter_map(|line| line.strip_prefix("tool call: "))
        .map(str::to_string)
        .collect();
    let review_kept = lines
        .iter()
        .find_map(|line| line.strip_prefix("citation review: revision "))
        .map(|outcome| outcome == "kept");
    Asked {
        answer,
        ttft_ms,
        total_ms,
        rounds,
        tools,
        review_kept,
    }
}

/// A long Markdown file: each fact under its own heading, with filler sections after it.
fn office_file(dir: &std::path::Path, name: &str, facts: &[(&str, &str)]) -> std::path::PathBuf {
    let mut text = format!("# {name}\n\n");
    for (index, (heading, fact)) in facts.iter().enumerate() {
        text.push_str(&format!("## {heading}\n\n{fact}\n\n"));
        for note in 0..20 {
            text.push_str(&format!("## Background {index}.{note}\n\nRoutine arrangement {index}.{note} stays the same from one year to the next and is listed so that the numbering of the arrangements stays complete.\n\n"));
        }
    }
    let path = dir.join(format!("{name}.md"));
    std::fs::write(&path, text).unwrap();
    path
}

fn threshold(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|v| *v > 0)
        .unwrap_or(default)
}

#[ignore = "requires a local pinned engine archive and GGUF; run scripts/quality-gate.mjs"]
#[tokio::test(flavor = "multi_thread")]
async fn real_model_experience_gate() {
    if let Ok(path) = std::env::var("REBOST_QUALITY_REPORT") {
        std::fs::write(path, "{\"status\":\"running\"}").unwrap();
    }
    log::set_logger(&ENGINE_LOG).unwrap();
    log::set_max_level(log::LevelFilter::Info);
    let model = std::path::PathBuf::from(std::env::var("REBOST_TEST_MODEL").expect("local GGUF"));
    let archive = std::env::var("REBOST_ENGINE_ARCHIVE").expect("local pinned archive");
    assert!(std::path::Path::new(&archive).is_file());
    let dir = tempfile::tempdir().unwrap();
    let events = Arc::new(Timeline::default());
    let ctx = Ctx::new(
        rebost::paths::Paths::new(dir.path().join("data")),
        events.clone(),
        ExtractorSettings::default(),
    )
    .unwrap();
    let app = TestApp {
        ctx: ctx.clone(),
        dir,
    };
    let shelf = make_shelf(&app, "Quality fixtures");
    let path = app.dir.path().join("Handbook.md");
    let text = format!("# Handbook\n\n{}\n## Delivery / Entrega / Lliurament\n\nThe delivery code is 7391. El código de entrega es 7391. El codi de lliurament és 7391.\n", "General background about the office kitchen and shared equipment.\n\n".repeat(600));
    std::fs::write(&path, &text).unwrap();
    let reading = Instant::now();
    let doc = ingest_file(&app, &shelf, &path).await;
    assert_eq!(doc.status, rebost::types::DocStatus::Ready);
    let ingest_ms = reading.elapsed().as_millis();
    assert!(ingest_ms < threshold("REBOST_MAX_INGEST_MS", 30_000) as u128);
    let dest = ctx.models_dir().join("quality.gguf");
    link_model(&model, &dest);
    ctx.settings.write().unwrap().active_model = Some(InstalledModel {
        projector: None,
        file: "quality.gguf".into(),
        name: "Quality model".into(),
        source: "local".into(),
        reference: "local/quality".into(),
        license: None,
        size_bytes: model.metadata().unwrap().len(),
    });
    let machine = rebost::engine::catalog::MachineProfile::detect(ctx.paths.base());
    let engine = Engine::new(ctx.clone());
    let warm = Instant::now();
    engine.ensure_ready().await.expect("engine ready");
    let warm_ms = warm.elapsed().as_millis();
    let chat = ChatService::new(ctx.clone(), engine.clone());
    let mut cases = Vec::new();
    for (language, question) in [
        (
            "en",
            "In Handbook.md, what is the delivery code? Answer with the code and a citation.",
        ),
        (
            "es",
            "Según Handbook.md, ¿cuál es el código de entrega? Responde con el código y una cita.",
        ),
        (
            "ca",
            "Segons Handbook.md, quin és el codi de lliurament? Respon amb el codi i una citació.",
        ),
    ] {
        let thread = Conversations::create(&ctx.paths, Some(shelf.clone())).unwrap();
        let asked = ask(&chat, &events, &thread.id, &shelf, question).await;
        let answer = &asked.answer;
        assert!(
            answer.text.contains("7391"),
            "grounded fact: {language}: {}",
            answer.text
        );
        assert!(
            !answer.sources.is_empty(),
            "citation required: {language}: {}",
            answer.text
        );
        let extracted = std::fs::read_to_string(ctx.paths.extracted_path(&shelf, &doc.id)).unwrap();
        for source in &answer.sources {
            let anchor = source.anchor.as_ref().expect("saved citation anchor");
            assert_eq!(anchor.hash, doc.hash, "file version");
            let start = anchor.start_char.expect("exact start") as usize;
            let end = anchor.end_char.expect("exact end") as usize;
            assert_eq!(
                extracted
                    .chars()
                    .skip(start)
                    .take(end - start)
                    .collect::<String>(),
                anchor.quote
            );
            assert!(
                anchor.quote.contains("7391"),
                "citation supports the answer"
            );
        }
        let mut case = asked.report("first");
        case["language"] = json!(language);
        case["grounded"] = json!(true);
        case["exact_citations"] = json!(answer.sources.len());
        cases.push(case);
    }
    // One conversation on a Shelf too long to send whole: follow-ups after cited
    // answers, a request to open a file, an answer saved through the save tool,
    // and enough turns to slide the history window.
    engine.remeasure().await.expect("context calibration");
    let office = make_shelf(&app, "Office files");
    for (name, facts) in [
        (
            "Travel policy",
            &[
                ("Per diem", "The per diem in Lisbon is 85 euros per day."),
                ("Exceptions", "Exceptions to the travel policy are approved by Marta Soler."),
                ("Booking", "Flights must be booked at least 21 days before departure."),
            ][..],
        ),
        (
            "Supplier contract",
            &[
                ("Renewal", "The contract with Fustes Roca renews on 1 March 2027."),
                ("Notice", "Either party may end the Fustes Roca contract with 60 days of written notice."),
                ("Penalty", "Late deliveries by Fustes Roca carry a penalty of 4 percent of the order value."),
            ][..],
        ),
        (
            "Onboarding guide",
            &[
                ("Laptops", "New staff collect their laptop at desk B4."),
                ("Badges", "Badges are printed at reception on the first morning."),
            ][..],
        ),
        (
            "Kitchen rota",
            &[
                ("Restock", "The kitchen is restocked every Tuesday by Pere Vidal."),
                ("Sign-off", "This rota was signed off under reference KR-5519."),
            ][..],
        ),
    ] {
        let path = office_file(app.dir.path(), name, facts);
        assert_eq!(
            ingest_file(&app, &office, &path).await.status,
            rebost::types::DocStatus::Ready
        );
    }
    let thread = Conversations::create(&ctx.paths, Some(office.clone())).unwrap();
    let mut conversation = Vec::new();
    for (label, question, expected) in [
        ("first", "What is the per diem in Lisbon?", "85"),
        (
            "follow-up after a cited answer",
            "Who approves exceptions to it?",
            "Marta",
        ),
        (
            "third turn on the same file",
            "How many days ahead must flights be booked?",
            "21",
        ),
        (
            "new topic",
            "When does the contract with Fustes Roca renew?",
            "2027",
        ),
        (
            "follow-up after citing another file",
            "How much written notice ends it?",
            "60",
        ),
        (
            "asked to open a file",
            "Open Kitchen rota.md. Who restocks the kitchen, and on which day?",
            "Pere",
        ),
        (
            "save",
            "Save that answer as a text file called Kitchen restock.",
            "Pere",
        ),
        (
            "after a save",
            "Where does the onboarding guide say new staff collect their laptop?",
            "B4",
        ),
        (
            "past the history window",
            "What penalty does the supplier contract set for late deliveries?",
            "4 percent",
        ),
        (
            "past the history window again",
            "What reference was the kitchen rota signed off under?",
            "KR-5519",
        ),
    ] {
        let asked = ask(&chat, &events, &thread.id, &office, question).await;
        assert!(
            asked.answer.text.contains(expected),
            "{label}: {}",
            asked.answer.text
        );
        if label == "save" {
            assert!(
                asked.tools.iter().any(|tool| tool == "save_document")
                    && asked.answer.saved.is_some(),
                "nothing was saved: {:?}",
                asked.tools
            );
        }
        conversation.push(asked.report(label));
    }
    // Cancellation is timed after the first visible token of a real streamed answer.
    let thread = Conversations::create(&ctx.paths, None).unwrap();
    let chat_task = chat.clone();
    let thread_id = thread.id.clone();
    let running = tokio::spawn(async move {
        chat_task
            .send_message(
                &thread_id,
                "Write a very long detailed guide to maintaining an office kitchen.",
                None,
            )
            .await
    });
    let id = tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let found = events
                .0
                .lock()
                .unwrap()
                .iter()
                .find(|(_, e)| e["threadId"] == thread.id && e["kind"] == "delta")
                .and_then(|(_, e)| e["messageId"].as_str().map(str::to_string));
            if let Some(id) = found {
                break id;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("streaming event");
    let stopped = Instant::now();
    chat.cancel(&id);
    let result = tokio::time::timeout(Duration::from_secs(2), running)
        .await
        .expect("Stop deadline")
        .unwrap()
        .unwrap();
    let cancel_ms = stopped.elapsed().as_millis();
    assert_eq!(result.status, "stopped");
    assert!(
        cancel_ms < threshold("REBOST_MAX_CANCEL_MS", 250) as u128,
        "cancel={cancel_ms}ms"
    );
    engine.stop().await;
    let report = json!({"schema":1,"status":"passed","platform":std::env::consts::OS,"architecture":std::env::consts::ARCH,"model_bytes":model.metadata().unwrap().len(),"model_file":model.file_name().unwrap().to_string_lossy(),"machine":machine,"engine_release":rebost::engine::ENGINE_RELEASE,"warmup_ms":warm_ms,"ingest_ms":ingest_ms,"ingest_bytes":text.len(),"cancel_ms":cancel_ms,"cases":cases,"conversation":conversation});
    println!("EXPERIENCE_QUALITY {report}");
    if let Ok(path) = std::env::var("REBOST_QUALITY_REPORT") {
        std::fs::write(path, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    }
}
