//! End-to-end local Spanish meeting fixture described in docs/experience-quality.md.
mod common;

use common::{ingest_file, link_model, test_app};
use rebost::chat::{conversations::Conversations, ChatService, FileSelection};
use rebost::engine::Engine;
use rebost::settings::InstalledModel;
use serde_json::json;
use std::path::PathBuf;

#[ignore = "requires a synthetic Spanish MP3, Whisper small, a GGUF and the pinned engine"]
#[tokio::test(flavor = "multi_thread")]
async fn recording_to_minutes_with_citations() {
    let path = |key| PathBuf::from(std::env::var(key).unwrap());
    let app = test_app();
    let ctx = &app.ctx;
    let models = ctx.ready_models_dir().unwrap();
    let model = path("REBOST_TEST_MODEL");
    link_model(&model, &models.join("meeting.gguf"));
    link_model(
        &path("REBOST_TEST_WHISPER"),
        &models.join(rebost::voice::MODEL_FILE),
    );
    {
        let mut settings = ctx.settings.write().unwrap();
        settings.voice_enabled = true;
        settings.voice_model = Some(rebost::voice::MODEL_FILE.into());
        settings.active_model = Some(InstalledModel {
            file: "meeting.gguf".into(),
            name: "Local model".into(),
            source: "local".into(),
            reference: "local/meeting".into(),
            license: None,
            projector: None,
            size_bytes: model.metadata().unwrap().len(),
        });
    }
    let thread = Conversations::create(&ctx.paths, None).unwrap();
    let shelf = ctx
        .library
        .write()
        .unwrap()
        .ensure_conversation_shelf(&ctx.paths, &thread.id)
        .unwrap();
    Conversations::set_upload_shelf(&ctx.paths, &thread.id, shelf.id.clone()).unwrap();
    let recording = path("REBOST_TEST_RECORDING");
    let copied = rebost::shelf::import_into_shelf(&shelf, &[recording], 1, true).unwrap();
    let doc = ingest_file(&app, &shelf.id, &copied.files[0]).await;
    assert_eq!(
        doc.status,
        rebost::types::DocStatus::Ready,
        "{:?}",
        doc.error
    );
    let transcript = std::fs::read_to_string(ctx.paths.extracted_path(&shelf.id, &doc.id)).unwrap();
    eprintln!("Transcript: {} characters", transcript.chars().count());
    assert!(transcript.to_lowercase().contains("presupuesto"));
    let hits = rebost::search::shelf::lookup(ctx, &shelf.id, "presupuesto", None)
        .unwrap()
        .hits;
    assert_eq!(hits[0].source.document_id, doc.id);
    let time = hits[0].source.section.as_deref().unwrap();
    let seconds = time
        .split(':')
        .fold(0, |t, s| t * 60 + s.parse::<u64>().unwrap());
    eprintln!("Match at {time}");
    assert!(seconds > 0);
    let wav = rebost::voice::audio::clip_wav(&copied.files[0], seconds * 1000).unwrap();
    assert!(wav.starts_with(b"RIFF") && wav.len() > 32000);

    let selection: FileSelection = serde_json::from_value(json!({
        "shelfId": shelf.id,
        "minutes": true,
        "files": [{"id": doc.id, "hash": doc.hash}]
    }))
    .unwrap();
    let engine = Engine::new(ctx.clone());
    engine.ensure_ready().await.expect("engine ready");
    let chat = ChatService::new(ctx.clone(), engine.clone());
    let locale: serde_json::Value =
        serde_json::from_str(include_str!("../../locales/es.json")).unwrap();
    let prompt = locale["recording"]["prompt"]
        .as_str()
        .unwrap()
        .replace("%{name}", &doc.file_name);
    let answer = chat
        .send_turn(&thread.id, &prompt, None, &[], Some(&selection))
        .await
        .unwrap();
    engine.stop_blocking();
    eprintln!(
        "Minutes: {} ({} sources)",
        answer.text,
        answer.sources.len()
    );
    assert_eq!(answer.status, "done");
    let text = answer.text.to_lowercase();
    assert!(text.contains("presupuesto") && text.contains("martes") && text.contains("marta"));
    if transcript
        .to_lowercase()
        .contains("hasta la semana que viene")
    {
        assert!(
            ![
                "próxima reunión",
                "semana que viene",
                "semana siguiente",
                "próxima semana"
            ]
            .iter()
            .any(|phrase| text.contains(phrase)),
            "the closing greeting did not schedule another meeting"
        );
    }
    if transcript.contains("Pedro") {
        assert!(
            text.contains("pedro") && text.contains("jueves"),
            "missing second action item"
        );
    }
    if transcript.contains("Elena") {
        assert!(
            text.contains("elena") && text.contains("viernes"),
            "missing closing task"
        );
        assert!(answer.sources.iter().any(|source| source
            .anchor
            .as_ref()
            .is_some_and(|a| a.quote.contains("Elena"))));
    }
    let history = Conversations::messages(&ctx.paths, &thread.id);
    assert_eq!(
        serde_json::to_value(&history[0].selection).unwrap(),
        serde_json::to_value(&selection).unwrap()
    );
    assert!(!answer.sources.is_empty());
    assert!(answer
        .sources
        .iter()
        .all(|s| s.document_id == doc.id && s.anchor.as_ref().is_some_and(|a| a.hash == doc.hash)));
}
