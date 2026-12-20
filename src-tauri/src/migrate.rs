//! One-time rewrites of stored data into the current format, so readers only
//! know one format.
//!
//! `<app-data>/data-version` holds how many [`STEPS`] have run. A step that
//! fails is logged and runs again at the next start, so every step must be
//! safe to repeat. Data last opened by a newer Rebost (a higher number) is
//! left alone.

use anyhow::Result;
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;

use crate::chat::avatars::{name_for, pick_id};

use crate::paths::{atomic_write, backup_path, Paths};

const VERSION_FILE: &str = "data-version";

/// In order. New steps go at the end.
const STEPS: &[fn(&Paths) -> Result<()>] = &[camel_case_fields, conversation_faces];

pub(crate) fn run(paths: &Paths) {
    let version = paths.base().join(VERSION_FILE);
    let done = std::fs::read_to_string(&version)
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0);
    if done >= STEPS.len() {
        return;
    }
    for step in &STEPS[done..] {
        if let Err(error) = step(paths) {
            log::error!("updating stored data: {error:#}");
            return;
        }
    }
    if let Err(error) = atomic_write(&version, STEPS.len().to_string()) {
        log::error!("recording the data version: {error:#}");
    }
}

/// Data from before camelCase JSON: snake_case keys in settings, document
/// registries and stored citations, and `think` / `think-harder` (now Light
/// and Deep) in shelf.yml. One file that can't be rewritten doesn't hold back
/// the others.
fn camel_case_fields(paths: &Paths) -> Result<()> {
    let mut outcome = rewrite_json(&paths.settings_path(), |settings| {
        let mut changed = camel_case_keys(settings);
        for key in ["activeModel", "benchmark"] {
            changed |= settings.get_mut(key).is_some_and(camel_case_keys);
        }
        changed | camel_case_each(settings.get_mut("otherModels"))
    });
    let registry: Value = crate::paths::read_json(&paths.shelf_registry()).unwrap_or_default();
    for shelf in registry["shelves"].as_array().into_iter().flatten() {
        if let Some(id) = shelf["id"].as_str() {
            outcome = outcome.and(rewrite_json(&paths.documents_registry(id), |file| {
                camel_case_each(file.get_mut("documents"))
            }));
        }
        if let Some(folder) = shelf["managed_path"].as_str() {
            outcome = outcome.and(current_think_level(&Path::new(folder).join("shelf.yml")));
        }
    }
    for entry in std::fs::read_dir(paths.conversations_dir())?.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "jsonl") {
            outcome = outcome.and(camel_case_citations(&path));
        }
    }
    outcome
}

/// Conversations from before faces: no face, and "New conversation" as the
/// title of an empty one.
fn conversation_faces(paths: &Paths) -> Result<()> {
    rewrite_json(&paths.threads_index(), |file| {
        let Some(Value::Array(threads)) = file.get_mut("threads") else {
            return false;
        };
        let has_face = |thread: &Value| thread["avatarId"].as_str().and_then(name_for).is_some();
        let mut used: HashSet<String> = threads
            .iter()
            .filter(|thread| has_face(thread))
            .filter_map(|thread| thread["avatarId"].as_str().map(str::to_owned))
            .collect();
        let mut changed = false;
        for thread in threads.iter_mut() {
            if thread["messageCount"].as_u64().unwrap_or(0) == 0
                && thread["title"] == "New conversation"
            {
                thread["title"] = "".into();
                changed = true;
            }
            if !has_face(thread) {
                let face = pick_id(thread["id"].as_str().unwrap_or_default(), &used);
                used.insert(face.to_owned());
                thread["avatarId"] = face.into();
                changed = true;
            }
        }
        changed
    })
}

fn camel_case_citations(path: &Path) -> Result<()> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Ok(());
    };
    if !text.contains("\"document_id\"") {
        return Ok(());
    }
    let mut rewritten = String::with_capacity(text.len());
    for line in text.lines() {
        let mut message: Value = serde_json::from_str(line).unwrap_or_default();
        if camel_case_each(message.get_mut("sources")) {
            rewritten.push_str(&serde_json::to_string(&message)?);
        } else {
            rewritten.push_str(line);
        }
        rewritten.push('\n');
    }
    if rewritten != text {
        atomic_write(path, rewritten)?;
    }
    Ok(())
}

fn current_think_level(path: &Path) -> Result<()> {
    let Some(mut config) = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_yaml_ng::from_str::<serde_yaml_ng::Value>(&text).ok())
    else {
        return Ok(());
    };
    let Some(level) = config.get_mut("think_level") else {
        return Ok(());
    };
    *level = match level.as_str() {
        Some("think") => "light".into(),
        Some("think-harder") => "deep".into(),
        _ => return Ok(()),
    };
    atomic_write(path, serde_yaml_ng::to_string(&config)?)?;
    Ok(())
}

/// Rewrite a JSON file and its backup where `update` changes them. Missing
/// and unreadable files are left to the readers' own recovery.
fn rewrite_json(path: &Path, update: impl Fn(&mut Value) -> bool) -> Result<()> {
    for file in [path.to_path_buf(), backup_path(path)] {
        let Some(mut value) = std::fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        else {
            continue;
        };
        if update(&mut value) {
            atomic_write(&file, serde_json::to_vec_pretty(&value)?)?;
        }
    }
    Ok(())
}

fn camel_case_each(list: Option<&mut Value>) -> bool {
    let Some(Value::Array(items)) = list else {
        return false;
    };
    let mut changed = false;
    for item in items {
        changed |= camel_case_keys(item);
    }
    changed
}

/// Rename one object's snake_case keys. Values keep their own keys. When both
/// spellings are present, the camelCase one wins.
fn camel_case_keys(value: &mut Value) -> bool {
    let Some(object) = value.as_object_mut() else {
        return false;
    };
    let snake: Vec<String> = object
        .keys()
        .filter(|key| key.contains('_'))
        .cloned()
        .collect();
    for key in &snake {
        if let Some(field) = object.remove(key) {
            object.entry(camel_case(key)).or_insert(field);
        }
    }
    !snake.is_empty()
}

fn camel_case(key: &str) -> String {
    let mut words = key.split('_');
    let mut camel = words.next().unwrap_or_default().to_owned();
    for word in words {
        let mut chars = word.chars();
        camel.extend(chars.next().map(|c| c.to_ascii_uppercase()));
        camel.push_str(chars.as_str());
    }
    camel
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::shelf::{Library, ThinkLevel};
    use serde_json::json;

    fn paths() -> (tempfile::TempDir, Paths) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path().join("appdata"));
        paths.ensure().unwrap();
        (dir, paths)
    }

    fn write(path: &Path, value: Value) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, value.to_string()).unwrap();
    }

    #[test]
    fn snake_case_data_loads_after_the_migration() {
        let (dir, paths) = paths();
        let model = |file: &str, size: u64| {
            json!({"file": file, "name": file, "source": "huggingface",
                "reference": "org/model", "license": null, "size_bytes": size})
        };
        write(
            &paths.settings_path(),
            json!({
                "house_rules": "Answer in Catalan.",
                "onboarding_done": true,
                "active_model": model("a.gguf", 7),
                "other_models": [model("b.gguf", 3)],
                "benchmark": {"prompt_tokens_per_second": 90.0,
                    "generation_tokens_per_second": 20.0,
                    "measured_at": "2026-01-01T00:00:00Z", "model_file": "a.gguf"},
            }),
        );
        std::fs::copy(paths.settings_path(), backup_path(&paths.settings_path())).unwrap();
        let folder = dir.path().join("Contracts");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("shelf.yml"),
            "schema: rebost-shelf/v1\nid: s_1\nname: Contracts\nthink_level: think-harder\n",
        )
        .unwrap();
        write(
            &paths.shelf_registry(),
            json!({"shelves": [{"id": "s_1", "name": "Contracts", "managed_path": folder}]}),
        );
        write(
            &paths.documents_registry("s_1"),
            json!({"documents": [{"id": "d_1", "shelf_id": "s_1", "source_id": "imported",
                "source_type": "imported", "path": "/x/a.md", "rel_path": "a.md",
                "file_name": "a.md", "format": "md", "size_bytes": 1, "mtime_ms": 5,
                "hash": "", "status": "ready", "passage_count": 1, "pii_total": 1,
                "pii_categories": {"email_address": 1},
                "updated_at": "2026-01-01T00:00:00Z", "source_label": "Imported"}]}),
        );
        let message = json!({"id": "m_1", "role": "assistant", "text": "Hi",
            "ts": "2026-01-01T00:00:00Z",
            "sources": [{"sid": "S1", "document_id": "d_1", "shelf_id": "s_1",
                "title": "a.md", "page_start": 2, "page_end": 3, "path": "/x/a.md",
                "score": 1.0}]});
        std::fs::write(paths.thread_path("t_1"), format!("{message}\nnot json\n")).unwrap();

        run(&paths);

        let settings = Settings::load(&paths.settings_path());
        assert_eq!(settings.house_rules, "Answer in Catalan.");
        assert!(settings.onboarding_done);
        assert_eq!(settings.active_model.unwrap().size_bytes, 7);
        assert_eq!(settings.other_models[0].size_bytes, 3);
        assert_eq!(settings.benchmark.unwrap().model_file, "a.gguf");
        std::fs::write(paths.settings_path(), "{interrupted").unwrap();
        let backup = Settings::load(&paths.settings_path());
        assert_eq!(backup.house_rules, "Answer in Catalan.");

        let library = Library::load(&paths).unwrap();
        assert_eq!(library.shelf("s_1").unwrap().think_level, ThinkLevel::Deep);
        let doc = library.document("s_1", "d_1").unwrap();
        assert_eq!((doc.rel_path.as_str(), doc.mtime_ms), ("a.md", 5));
        assert_eq!(doc.pii_categories["email_address"], 1);

        let log = std::fs::read_to_string(paths.thread_path("t_1")).unwrap();
        let mut lines = log.lines();
        let message: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
        let source: crate::types::SourcePassage =
            serde_json::from_value(message["sources"][0].clone()).unwrap();
        assert_eq!(source.document_id, "d_1");
        assert_eq!((source.page_start, source.page_end), (Some(2), Some(3)));
        assert_eq!(lines.next(), Some("not json"));
    }

    #[test]
    fn older_conversations_get_a_face_and_lose_the_placeholder_title() {
        let (_dir, paths) = paths();
        write(
            &paths.threads_index(),
            json!({"threads": [
                {"id": "t_empty", "title": "New conversation", "messageCount": 0,
                    "createdAt": "2026-01-01T00:00:00Z", "updatedAt": "2026-01-01T00:00:00Z"},
                {"id": "t_named", "title": "New conversation", "messageCount": 2,
                    "createdAt": "2026-01-01T00:00:00Z", "updatedAt": "2026-01-01T00:00:00Z"},
            ]}),
        );
        run(&paths);
        let threads = crate::chat::conversations::Conversations::list(&paths);
        let title = |id: &str| threads.iter().find(|t| t.id == id).unwrap().title.clone();
        assert_eq!(title("t_empty"), "");
        assert_eq!(title("t_named"), "New conversation");
        assert!(threads.iter().all(|t| name_for(&t.avatar_id).is_some()));
        assert_ne!(threads[0].avatar_id, threads[1].avatar_id);
    }

    #[test]
    fn old_think_levels_get_their_current_names() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shelf.yml");
        for (old, current) in [
            ("think", "light"),
            ("think-harder", "deep"),
            ("light", "light"),
        ] {
            std::fs::write(&path, format!("id: s_1\nthink_level: {old}\n")).unwrap();
            current_think_level(&path).unwrap();
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                format!("id: s_1\nthink_level: {current}\n")
            );
        }
    }

    #[test]
    fn steps_run_once_and_never_on_newer_data() {
        let (_dir, paths) = paths();
        let version = paths.base().join(VERSION_FILE);
        let old = r#"{"house_rules":"Old"}"#;
        run(&paths);
        assert_eq!(
            std::fs::read_to_string(&version).unwrap(),
            STEPS.len().to_string()
        );
        std::fs::write(paths.settings_path(), old).unwrap();
        run(&paths);
        assert_eq!(std::fs::read_to_string(paths.settings_path()).unwrap(), old);

        std::fs::write(&version, "99").unwrap();
        run(&paths);
        assert_eq!(std::fs::read_to_string(&version).unwrap(), "99");
    }
}
