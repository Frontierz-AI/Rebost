//! `organize_files`: move and rename files inside the linked folders of the
//! conversation's Shelf, once the user approves the exact list. Nothing is
//! deleted or overwritten, and Undo puts the batch back.

use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{open::FileNames, parse::string_field, ToolCtx, ToolOutcome};
use crate::core::{read_lock, Ctx};
use crate::shelf::with_long_path;
use crate::types::{DocStatus, DocumentMeta, SourceType};

pub(crate) const ORGANIZE_FILES: &str = "organize_files";
pub(crate) const MAX_MOVES: usize = 200;

/// Files Chat moved in one approved request, kept with the answer for Undo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveBatch {
    pub shelf_id: String,
    pub moves: Vec<FileMove>,
    /// Folders the batch created. Undo removes those left empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub undone: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileMove {
    pub from: String,
    pub to: String,
    /// Another file already had the requested name, so this one got a number.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kept_both: bool,
    /// Undo left this file alone: it was gone, or its old place was taken.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub left: bool,
}

/// Word starts that ask for files to be moved, renamed or sorted, in the
/// interface languages. Without one, the tool and the folder list stay out
/// of the prompt.
const ORGANIZE_STEMS: &[&str] = &[
    "move",
    "mover",
    "mova",
    "muev",
    "mou",
    "déplac",
    "verschieb",
    "spost",
    "verplaats",
    "flyt",
    "siirr",
    "přesuň",
    "přesun",
    "μετακίν",
    "rename",
    "renom",
    "reanomen",
    "rinomin",
    "umbenenn",
    "benenn",
    "hernoem",
    "omdøb",
    "byt namn",
    "döp om",
    "gi nytt navn",
    "endre navn",
    "nimeä",
    "přejmenuj",
    "μετονόμα",
    "canvia el nom",
    "cambia el nombre",
    "organi",
    "οργάν",
    "tidy",
    "sort",
    "orden",
    "ordna",
    "ordne",
    "ordin",
    "riordin",
    "endreç",
    "trier",
    "aufräum",
    "arrum",
    "ruim",
    "opruim",
    "städa",
    "ryd",
    "siivo",
    "järjest",
    "lajittel",
    "uspořád",
    "roztřiď",
    "seřaď",
    "ukliď",
    "τακτοποί",
    "ταξινόμ",
    "folder",
    "subfolder",
    "dossier",
    "ordner",
    "cartell",
    "carpet",
    "pasta",
    "map",
    "kansio",
    "složk",
    "složc",
    "φάκελ",
];

/// Japanese has no spaces between words, so these match anywhere.
const ORGANIZE_ANYWHERE: &[&str] = &[
    "移動",
    "名前を変",
    "名前変更",
    "整理",
    "並べ替",
    "仕分け",
    "フォルダ",
];

pub(crate) fn organize_intent(text: &str) -> bool {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| {
        let join = |list: &[&str]| {
            list.iter()
                .map(|word| regex::escape(word))
                .collect::<Vec<_>>()
                .join("|")
        };
        regex::Regex::new(&format!(
            r"(?i)\b(?:{})|{}",
            join(ORGANIZE_STEMS),
            join(ORGANIZE_ANYWHERE)
        ))
        .expect("organize intent")
    })
    .is_match(text)
}

/// Read files in the Shelf's linked folders: the only files Chat may move.
pub(crate) fn organizable(ctx: &Ctx, shelf_id: &str) -> Vec<DocumentMeta> {
    read_lock(&ctx.library)
        .documents(shelf_id)
        .into_iter()
        .filter(|d| d.status == DocStatus::Ready && d.source_type == SourceType::Linked)
        .collect()
}

/// The folder list and the rule for `organize_files`, for the system prompt.
pub(crate) fn organize_prompt(ctx: &Ctx, shelf_id: &str) -> String {
    let docs = organizable(ctx, shelf_id);
    let names = file_names(&docs);
    let mut paths: Vec<String> = docs
        .iter()
        .map(|d| {
            shown(if names.unique(&d.rel_path).is_some() {
                &d.rel_path
            } else {
                &d.path
            })
        })
        .collect();
    paths.sort_by_cached_key(|p| p.to_lowercase());
    let unlisted = paths.len().saturating_sub(MAX_MOVES);
    paths.truncate(MAX_MOVES);
    let mut prompt = format!(
        "\nFiles in this Shelf's folder, by path:\n{}\n",
        paths.join("\n")
    );
    if unlisted > 0 {
        prompt.push_str(&format!("({unlisted} more files are not listed.)\n"));
    }
    prompt.push_str(&format!(
        "When the user asks to move, rename, or sort these files into folders, call \
{ORGANIZE_FILES} once with every move. The user reviews the list before anything moves.\n"
    ));
    prompt
}

pub(super) fn schema() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": ORGANIZE_FILES,
            "description": "Move or rename files in this Shelf's folder, creating folders as needed. The user approves the whole list first. Nothing is deleted.",
            "parameters": {
                "type": "object",
                "properties": {
                    "moves": {
                        "type": "array",
                        "maxItems": MAX_MOVES,
                        "items": {
                            "type": "object",
                            "properties": {
                                "file": {
                                    "type": "string",
                                    "description": "Current path from the folder list."
                                },
                                "to": {
                                    "type": "string",
                                    "description": "New path inside the folder, with / between folders, like Invoices/2025/March.pdf."
                                }
                            },
                            "required": ["file", "to"]
                        }
                    }
                },
                "required": ["moves"]
            }
        }
    })
}

pub(super) async fn organize_files(tool: &ToolCtx<'_>, arguments: &str) -> ToolOutcome {
    let Some(shelf_id) = tool.organize_shelf_id else {
        return ToolOutcome::reply(
            "Moving files needs a Shelf with a linked folder. Answer normally.",
        );
    };
    let requested = requested_moves(arguments);
    if requested.is_empty() {
        return ToolOutcome::reply(
            "List the moves, each with file (its current path) and to (its new path).",
        );
    }
    if requested.len() > MAX_MOVES {
        return ToolOutcome::reply(format!(
            "Nothing was moved. Send at most {MAX_MOVES} moves at a time."
        ));
    }
    let (planned, mut notes) = plan(tool.ctx, shelf_id, &requested);
    if planned.is_empty() {
        notes.insert(0, "Nothing was moved.".into());
        if notes.len() == 1 {
            notes.push("Every file is already where the user asked.".into());
        }
        return ToolOutcome::reply(notes.join("\n"));
    }
    let full = several_folders(tool.ctx, shelf_id);
    let review = json!({
        "kind": "move",
        "shelf": read_lock(&tool.ctx.library).shelf(shelf_id).map(|s| s.name.clone()),
        "moves": planned.iter().map(|p| json!({
            "from": shown_under(&p.root, &p.from, full),
            "to": shown_under(&p.root, &p.to, full),
        })).collect::<Vec<_>>(),
    });
    if !crate::chat::approval::request(tool.ctx, tool.thread_id, review, || true, tool.cancel).await
    {
        return ToolOutcome::reply(
            "The user chose not to move the files, so nothing moved. Say so in one short sentence.",
        );
    }
    let (batch, mut report) = execute(tool.ctx, shelf_id, planned);
    report.insert(0, format!("Moved {} files:", batch.moves.len()));
    report.extend(notes);
    report.push(
        "Tell the user briefly what moved. Undo under your answer puts the files back.".into(),
    );
    let mut outcome = ToolOutcome::reply(report.join("\n"));
    outcome.moved = (!batch.moves.is_empty()).then_some(batch);
    outcome
}

/// The `moves` list, also when a text-format tool call sent it as a JSON string.
fn requested_moves(arguments: &str) -> Vec<(String, String)> {
    let moves = serde_json::from_str::<Value>(arguments.trim())
        .ok()
        .and_then(|value| match value.get("moves")? {
            Value::String(text) => serde_json::from_str::<Value>(text).ok(),
            moves => Some(moves.clone()),
        });
    moves
        .as_ref()
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| {
            Some((
                string_field(item, &["file", "from", "path"])?,
                string_field(item, &["to", "new_path", "destination"])?,
            ))
        })
        .collect()
}

struct Planned {
    root: PathBuf,
    from: PathBuf,
    to: PathBuf,
}

/// Moves that may go to review, and notes for the model about the rest.
fn plan(ctx: &Ctx, shelf_id: &str, requested: &[(String, String)]) -> (Vec<Planned>, Vec<String>) {
    let docs = organizable(ctx, shelf_id);
    let roots = linked_roots(ctx, shelf_id);
    let names = file_names(&docs);
    let mut planned: Vec<Planned> = Vec::new();
    let mut notes = Vec::new();
    for (file, to) in requested {
        let found = names
            .unique(file.trim().trim_start_matches("./"))
            .and_then(|index| {
                let doc = &docs[index];
                let from = PathBuf::from(&doc.path);
                let root = roots.iter().find(|root| contained(root, &from))?;
                Some((from, root))
            });
        let Some((from, root)) = found else {
            notes.push(format!(
                "\"{file}\" is not a single file in this Shelf's folder. Use a path from the folder list."
            ));
            continue;
        };
        if planned.iter().any(|p| p.from == from) {
            notes.push(format!(
                "\"{file}\" was listed twice. Only its first move counts."
            ));
            continue;
        }
        let Some(to) = target(root, &from, to) else {
            notes.push(format!(
                "\"{to}\" is not a relative path inside this Shelf's folder, so \"{file}\" stays."
            ));
            continue;
        };
        if to != from {
            planned.push(Planned {
                root: root.clone(),
                from,
                to,
            });
        }
    }
    (planned, notes)
}

fn file_names(docs: &[DocumentMeta]) -> FileNames {
    let mut names = FileNames::default();
    for (index, doc) in docs.iter().enumerate() {
        names.insert(index, [&doc.file_name, &doc.rel_path, &doc.path]);
    }
    names
}

/// Where `to` (relative to `root`) puts the file at `from`. A path ending in
/// `/` keeps the file name, and the file keeps its extension. `None` when the
/// path is outside `root`, climbs out with `..`, has a character Windows
/// refuses, or passes through a symbolic link.
fn target(root: &Path, from: &Path, to: &str) -> Option<PathBuf> {
    let to = to.trim().replace('\\', "/");
    // A model that read full paths may answer with one.
    let inside = format!("{}/", shown(&root.to_string_lossy()));
    let to = to.strip_prefix(&inside).unwrap_or(&to);
    if to.starts_with('/') {
        return None;
    }
    let mut rel = PathBuf::new();
    for part in to.split('/').map(str::trim).filter(|part| !part.is_empty()) {
        let plain = matches!(
            Path::new(part).components().collect::<Vec<_>>().as_slice(),
            [Component::Normal(_)]
        ) && !part
            .chars()
            .any(|c| c.is_control() || r#":*?"<>|"#.contains(c));
        if !plain {
            return None;
        }
        rel.push(part);
    }
    if rel.as_os_str().is_empty() {
        return None;
    }
    if to.ends_with('/') {
        rel.push(from.file_name()?);
    }
    if let Some(ext) = from.extension() {
        if !rel.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)) {
            let mut name = rel.file_name()?.to_os_string();
            name.push(".");
            name.push(ext);
            rel.set_file_name(name);
        }
    }
    let to = root.join(rel);
    contained(root, &to).then_some(to)
}

fn linked_roots(ctx: &Ctx, shelf_id: &str) -> Vec<PathBuf> {
    read_lock(&ctx.library)
        .shelf(shelf_id)
        .map(|shelf| {
            shelf
                .linked_folders
                .iter()
                .map(|folder| folder.path.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// `path` lies under `root` by plain names, with no symbolic link on the way.
fn contained(root: &Path, path: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(root) else {
        return false;
    };
    let mut at = root.to_path_buf();
    rel.components().all(|part| {
        at.push(part);
        matches!(part, Component::Normal(_))
            && !std::fs::symlink_metadata(with_long_path(&at)).is_ok_and(|m| m.is_symlink())
    })
}

/// Nothing is at `path`, or only the file being moved (a change of case on a
/// disk that ignores case).
fn free(path: &Path, moving: &Path) -> bool {
    std::fs::symlink_metadata(with_long_path(path)).is_err()
        || same_file::is_same_file(path, moving).unwrap_or(false)
}

/// `want`, or `want` with " 2", " 3"… before the extension when taken.
fn free_name(want: &Path, moving: &Path) -> (PathBuf, bool) {
    if free(want, moving) {
        return (want.to_path_buf(), false);
    }
    let stem = want.file_stem().unwrap_or_default().to_string_lossy();
    let ext = want
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let numbered = (2..)
        .map(|n| want.with_file_name(format!("{stem} {n}{ext}")))
        .find(|candidate| free(candidate, moving))
        .expect("an unused number");
    (numbered, true)
}

/// Move the approved files, then point the index at their new paths.
fn execute(ctx: &Ctx, shelf_id: &str, planned: Vec<Planned>) -> (MoveBatch, Vec<String>) {
    let mut batch = MoveBatch {
        shelf_id: shelf_id.to_string(),
        moves: Vec::new(),
        folders: Vec::new(),
        undone: false,
    };
    let mut report = Vec::new();
    let mut follow = Vec::new();
    let full = several_folders(ctx, shelf_id);
    for p in planned {
        let old = shown_under(&p.root, &p.from, full);
        let Some(parent) = p.to.parent().filter(|_| p.from.is_file()) else {
            report.push(format!("{old} could not be moved."));
            continue;
        };
        let mut created: Vec<PathBuf> = parent
            .ancestors()
            .take_while(|folder| *folder != p.root.as_path() && !folder.exists())
            .map(Path::to_path_buf)
            .collect();
        created.reverse();
        let (to, kept_both) = free_name(&p.to, &p.from);
        // Checked again here: the folder may have changed during review.
        let moved = contained(&p.root, &to)
            && std::fs::create_dir_all(with_long_path(parent)).is_ok()
            && std::fs::rename(with_long_path(&p.from), with_long_path(&to)).is_ok();
        batch.folders.extend(
            created
                .iter()
                .filter(|f| f.is_dir())
                .map(|f| f.to_string_lossy().into_owned()),
        );
        if !moved {
            report.push(format!("{old} could not be moved."));
            continue;
        }
        let new = shown_under(&p.root, &to, full);
        report.push(if kept_both {
            format!(
                "{old} -> {new} (a file with the asked name was already there, so both were kept)"
            )
        } else {
            format!("{old} -> {new}")
        });
        batch.moves.push(FileMove {
            from: p.from.to_string_lossy().into_owned(),
            to: to.to_string_lossy().into_owned(),
            kept_both,
            left: false,
        });
        follow.push((p.from, to.clone(), rel_under(&p.root, &to)));
    }
    crate::ingest::follow_moves(ctx, shelf_id, &follow);
    (batch, report)
}

/// Put a batch back, newest move first. A file is left where it is when it
/// is no longer at its new place or something now sits at its old one, so
/// Undo never overwrites anything.
pub(crate) fn undo(ctx: &Ctx, batch: &mut MoveBatch) {
    let roots = linked_roots(ctx, &batch.shelf_id);
    let mut follow = Vec::new();
    for entry in batch.moves.iter_mut().rev() {
        let (from, to) = (PathBuf::from(&entry.from), PathBuf::from(&entry.to));
        let root = roots
            .iter()
            .find(|root| contained(root, &from) && contained(root, &to));
        let back = root.is_some()
            && to.is_file()
            && free(&from, &to)
            && from
                .parent()
                .is_some_and(|parent| std::fs::create_dir_all(with_long_path(parent)).is_ok())
            && std::fs::rename(with_long_path(&to), with_long_path(&from)).is_ok();
        entry.left = !back;
        if let (true, Some(root)) = (back, root) {
            follow.push((to, from.clone(), rel_under(root, &from)));
        }
    }
    for folder in batch.folders.iter().rev().map(Path::new) {
        if roots.iter().any(|root| contained(root, folder)) {
            let _ = std::fs::remove_dir(with_long_path(folder));
        }
    }
    crate::ingest::follow_moves(ctx, &batch.shelf_id, &follow);
    batch.undone = true;
}

fn rel_under(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

fn several_folders(ctx: &Ctx, shelf_id: &str) -> bool {
    linked_roots(ctx, shelf_id).len() > 1
}

/// A path as the user reads it: inside its linked folder, or in `full` when
/// the Shelf links several folders and two files could read the same.
fn shown_under(root: &Path, path: &Path, full: bool) -> String {
    if full {
        shown(&path.to_string_lossy())
    } else {
        shown(&rel_under(root, path))
    }
}

fn shown(rel: &str) -> String {
    rel.replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{write_lock, NoopEvents};
    use std::sync::Arc;

    struct Fixture {
        _dir: tempfile::TempDir,
        ctx: Arc<Ctx>,
        shelf_id: String,
        root: PathBuf,
    }

    /// A Shelf linked to a folder holding `files`, each read by ingest.
    async fn fixture(files: &[&str]) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Folder");
        let ctx = Ctx::new(
            crate::paths::Paths::new(dir.path().join("data")),
            Arc::new(NoopEvents),
            Default::default(),
        )
        .unwrap();
        let shelf = write_lock(&ctx.library)
            .create_shelf(&ctx.paths, "Work", &dir.path().join("Rebost"))
            .unwrap();
        let root = link(&ctx, &shelf.id, &root, files).await;
        Fixture {
            _dir: dir,
            ctx,
            shelf_id: shelf.id,
            root,
        }
    }

    /// Links `root` to the Shelf with `files` in it, each read by ingest.
    async fn link(ctx: &Arc<Ctx>, shelf_id: &str, root: &Path, files: &[&str]) -> PathBuf {
        std::fs::create_dir_all(root).unwrap();
        // The Shelf keeps the canonical path, and scans list files under it.
        let root = root.canonicalize().unwrap();
        write_lock(&ctx.library)
            .add_linked_folder(shelf_id, &root)
            .unwrap();
        for rel in files {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            write_and_index(ctx, shelf_id, &root, &path, &format!("text of {rel}")).await;
        }
        root
    }

    async fn write_and_index(ctx: &Arc<Ctx>, shelf_id: &str, root: &Path, path: &Path, text: &str) {
        std::fs::write(path, text).unwrap();
        crate::ingest::process_file(
            ctx,
            &crate::ingest::ProcessJob {
                shelf_id: shelf_id.into(),
                source_id: crate::ids::source_id(&root.to_string_lossy()),
                source_type: SourceType::Linked,
                source_label: "Folder".into(),
                abs_path: path.to_path_buf(),
                rel_path: rel_under(root, path),
                force: false,
                epoch: 0,
            },
        )
        .await
        .unwrap();
    }

    fn moves(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    fn run(f: &Fixture, pairs: &[(&str, &str)]) -> (MoveBatch, Vec<String>) {
        let (planned, notes) = plan(&f.ctx, &f.shelf_id, &moves(pairs));
        let (batch, _) = execute(&f.ctx, &f.shelf_id, planned);
        (batch, notes)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_path_shared_by_two_folders_is_listed_and_moved_by_full_path() {
        let f = fixture(&["readme.md", "only.md"]).await;
        let other = f.root.parent().unwrap().join("Other");
        let other = link(&f.ctx, &f.shelf_id, &other, &["readme.md"]).await;
        let prompt = organize_prompt(&f.ctx, &f.shelf_id);
        let theirs = shown(&other.join("readme.md").to_string_lossy());
        assert!(prompt.contains(&format!("\n{theirs}\n")), "{prompt}");
        assert!(prompt.contains("\nonly.md\n"), "{prompt}");

        let (planned, _) = plan(&f.ctx, &f.shelf_id, &moves(&[(&theirs, "Docs/")]));
        let full = several_folders(&f.ctx, &f.shelf_id);
        assert_eq!(
            shown_under(&planned[0].root, &planned[0].from, full),
            theirs
        );

        // A later call may name any file, and where it goes, as a report did.
        let only = shown(&f.root.join("only.md").to_string_lossy());
        let kept = shown(&f.root.join("Kept").join("only.md").to_string_lossy());
        let (planned, notes) = plan(&f.ctx, &f.shelf_id, &moves(&[(&only, &kept)]));
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(planned[0].to, f.root.join("Kept").join("only.md"));

        let (batch, notes) = run(&f, &[(&theirs, "Docs/")]);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(batch.moves.len(), 1);
        assert!(other.join("Docs").join("readme.md").exists());
        assert!(f.root.join("readme.md").exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn paths_that_leave_the_folder_are_refused() {
        let f = fixture(&["a.md"]).await;
        let from = f.root.join("a.md");
        for bad in [
            "../a.md",
            "x/../../a.md",
            "/etc/a.md",
            "C:/a.md",
            "./a.md",
            "",
            "/",
            "a<b.md",
        ] {
            assert_eq!(target(&f.root, &from, bad), None, "{bad}");
        }
        assert_eq!(
            target(&f.root, &from, "Notes\\2025/"),
            Some(f.root.join("Notes").join("2025").join("a.md"))
        );
        assert_eq!(
            target(&f.root, &from, "Notes/Renamed"),
            Some(f.root.join("Notes").join("Renamed.md"))
        );
        let (planned, notes) = plan(&f.ctx, &f.shelf_id, &moves(&[("a.md", "../out.md")]));
        assert!(planned.is_empty());
        assert_eq!(notes.len(), 1);
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_symbolic_link_inside_the_folder_is_not_followed() {
        let f = fixture(&["a.md"]).await;
        let outside = f._dir.path().join("Outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, f.root.join("Link")).unwrap();
        assert_eq!(target(&f.root, &f.root.join("a.md"), "Link/a.md"), None);
        assert_eq!(target(&f.root, &f.root.join("a.md"), "Link/"), None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_taken_name_keeps_both_files() {
        let f = fixture(&["a.md", "Notes/a.md"]).await;
        let (batch, _) = run(&f, &[("a.md", "Notes/a.md")]);
        assert_eq!(batch.moves.len(), 1);
        assert!(batch.moves[0].kept_both);
        assert_eq!(
            std::fs::read_to_string(f.root.join("Notes/a.md")).unwrap(),
            "text of Notes/a.md"
        );
        assert_eq!(
            std::fs::read_to_string(f.root.join("Notes/a 2.md")).unwrap(),
            "text of a.md"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn citation_follows_a_move_and_edit_across_restart_but_refuses_a_reused_path() {
        let f = fixture(&["a.md"]).await;
        let old = read_lock(&f.ctx.library)
            .documents(&f.shelf_id)
            .pop()
            .unwrap();
        let (batch, _) = run(&f, &[("a.md", "Topics/a.md")]);
        assert_eq!(batch.moves.len(), 1);
        let moved = f.root.join("Topics").join("a.md");
        write_and_index(&f.ctx, &f.shelf_id, &f.root, &moved, "an edited clause").await;
        let reloaded = crate::shelf::Library::load(&f.ctx.paths).unwrap();
        assert_eq!(reloaded.document_count(&f.shelf_id), 1);
        let current = reloaded.cited_document(&f.shelf_id, &old.id).unwrap();
        assert_eq!(Path::new(&current.path), moved);
        assert_ne!(current.hash, old.hash);
        assert_eq!(current.hash, crate::ids::content_hash_file(&moved).unwrap());
        assert_eq!(current.status, DocStatus::Ready);

        let reused = Path::new(&old.path);
        write_and_index(&f.ctx, &f.shelf_id, &f.root, reused, "another document").await;
        let reloaded = crate::shelf::Library::load(&f.ctx.paths).unwrap();
        assert_eq!(reloaded.document_count(&f.shelf_id), 2);
        assert_eq!(
            reloaded.cited_document(&f.shelf_id, &old.id).unwrap_err(),
            "source-ambiguous"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_index_follows_and_undo_puts_everything_back() {
        let f = fixture(&["a.md", "b.md"]).await;
        let old = read_lock(&f.ctx.library)
            .find_document_by_path(&f.shelf_id, &f.root.join("a.md"))
            .unwrap();
        let (mut batch, _) = run(&f, &[("a.md", "Topics/Work/a.md"), ("B.MD", "Topics/")]);
        assert_eq!(batch.moves.len(), 2);
        assert!(!f.root.join("a.md").exists());
        let moved = read_lock(&f.ctx.library)
            .find_document_by_path(&f.shelf_id, &f.root.join("Topics/Work/a.md"))
            .unwrap();
        assert_eq!(moved.former_ids, vec![old.id.clone()]);
        assert_eq!(
            Path::new(&moved.rel_path),
            Path::new("Topics").join("Work").join("a.md")
        );
        assert_eq!(moved.status, DocStatus::Ready);
        assert!(f.ctx.paths.extracted_path(&f.shelf_id, &moved.id).exists());
        assert!(f.ctx.paths.card_path(&f.shelf_id, &moved.id).exists());
        assert!(!f.ctx.paths.card_path(&f.shelf_id, &old.id).exists());
        assert!(f.ctx.search.has_document(&moved.id));
        assert!(!f.ctx.search.has_document(&old.id));
        assert_eq!(
            read_lock(&f.ctx.library)
                .cited_document(&f.shelf_id, &old.id)
                .unwrap()
                .id,
            moved.id
        );

        // A file now at a.md's old place stays, and so does the moved one.
        std::fs::write(f.root.join("a.md"), "new file").unwrap();
        undo(&f.ctx, &mut batch);
        assert!(batch.undone);
        let left: Vec<bool> = batch.moves.iter().map(|m| m.left).collect();
        assert_eq!(left, vec![true, false]);
        assert_eq!(
            std::fs::read_to_string(f.root.join("a.md")).unwrap(),
            "new file"
        );
        assert!(f.root.join("Topics/Work/a.md").exists());
        assert!(f.root.join("b.md").exists());
        assert!(
            f.root.join("Topics/Work").is_dir(),
            "a folder still in use stays"
        );

        let f = fixture(&["a.md"]).await;
        let (mut batch, _) = run(&f, &[("a.md", "Topics/Work/a.md")]);
        undo(&f.ctx, &mut batch);
        assert!(f.root.join("a.md").exists());
        assert!(
            !f.root.join("Topics").exists(),
            "empty folders Rebost made are gone"
        );
        let back = read_lock(&f.ctx.library)
            .find_document_by_path(&f.shelf_id, &f.root.join("a.md"))
            .unwrap();
        assert_eq!(back.rel_path, "a.md");
        assert_eq!(back.former_ids.len(), 1, "only the id it had in Topics");
    }

    #[test]
    fn organize_words_are_found_in_every_language() {
        for text in [
            "Tidy this folder",
            "Ordena els fitxers en carpetes",
            "Ordnen Sie die Dateien in Ordner",
            "Ranger les fichiers dans des dossiers",
            "ファイルをフォルダに整理して",
            "Τακτοποίησε τα αρχεία",
            "Uspořádej soubory do složek",
        ] {
            assert!(organize_intent(text), "{text}");
        }
        assert!(!organize_intent("What did the March invoice cost?"));
        for locale in rust_i18n::available_locales!() {
            for (id, _) in crate::recipes::SHIPPED {
                let key = format!("defaults.recipes.{id}.prompt");
                let prompt = rust_i18n::t!(&key, locale = locale);
                assert_eq!(
                    organize_intent(&prompt),
                    *id == "tidy-shelf",
                    "{locale} {id}: {prompt}"
                );
            }
        }
    }

    #[test]
    fn moves_are_read_from_the_tool_arguments() {
        assert_eq!(
            requested_moves(r#"{"moves":[{"file":"a.md","to":"X/a.md"},{"file":"b.md"}]}"#),
            moves(&[("a.md", "X/a.md")])
        );
        assert!(requested_moves("not json").is_empty());
    }
}
