//! Keep completed answers in the Shelf's own folder or the conversation.
//! The model can suggest a name and a format. Rebost chooses the directory,
//! creates a new file, and only indexes files saved to library Shelves.

use std::collections::HashSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};

use super::conversations::Conversations;
use crate::core::Ctx;
use crate::ingest::{Job, ProcessJob};
use crate::shelf::Shelf;
use crate::types::{SourcePassage, SourceType};

/// Longest file stem, in UTF-8 bytes. Leaves room for `-NN.docx` under the
/// 255-unit file-name limit on every platform.
const STEM_MAX_BYTES: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DocFormat {
    #[default]
    Docx,
    Md,
    Txt,
    Html,
    Csv,
    Tsv,
}

impl DocFormat {
    pub(crate) fn ext(self) -> &'static str {
        match self {
            Self::Docx => "docx",
            Self::Md => "md",
            Self::Txt => "txt",
            Self::Html => "html",
            Self::Csv => "csv",
            Self::Tsv => "tsv",
        }
    }

    pub(crate) fn literal(self) -> bool {
        matches!(self, Self::Html | Self::Csv | Self::Tsv)
    }

    pub(crate) fn parse(raw: &str) -> Option<Self> {
        match raw
            .trim()
            .trim_start_matches('.')
            .to_ascii_lowercase()
            .as_str()
        {
            "docx" | "word" | "doc" | "microsoft word" => Some(Self::Docx),
            "md" | "markdown" => Some(Self::Md),
            "html" | "htm" | "text/html" => Some(Self::Html),
            "csv" | "text/csv" => Some(Self::Csv),
            "tsv" | "text/tab-separated-values" => Some(Self::Tsv),
            "txt" | "text" | "plain" | "plain text" | "plaintext" => Some(Self::Txt),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SaveStatus {
    Saved,
    Failed,
    Undone,
}

/// What happened to the document a turn (or the button) asked to save.
/// Stored on the assistant message so the notice survives a reload.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedDocument {
    pub status: SaveStatus,
    pub file_name: String,
    pub format: DocFormat,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shelf_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Hash of the bytes written. Undo only removes a file that still matches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl SavedDocument {
    pub(crate) fn failed(file_name: String, format: DocFormat, error: impl Into<String>) -> Self {
        Self {
            status: SaveStatus::Failed,
            file_name,
            format,
            shelf_id: None,
            document_id: None,
            path: None,
            hash: None,
            error: Some(error.into()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SaveTarget {
    Shelf(String),
    Conversation(String),
}

impl SaveTarget {
    pub(crate) fn new(thread_id: &str, shelf_id: Option<&str>) -> Self {
        match shelf_id {
            Some(id) => Self::Shelf(id.into()),
            None => Self::Conversation(thread_id.into()),
        }
    }
}

/// A save the model asked for this turn. Written only if the turn ends well.
#[derive(Debug, Clone)]
pub(crate) struct SaveRequest {
    pub target: SaveTarget,
    pub stem: String,
    pub format: DocFormat,
}

impl SaveRequest {
    pub(crate) fn file_label(&self) -> String {
        file_label(&self.stem, self.format)
    }
}

pub(crate) fn file_label(stem: &str, format: DocFormat) -> String {
    format!("{stem}.{}", format.ext())
}

/// Words that suggest the user wants a file. `save_document` is offered
/// only then, so a plain question never tempts a small model into it. The
/// save button covers everything else.
///
/// Short words must match whole (`doc` is not `doctor`, `word` is not
/// `password`, `file` is not `profile`).
#[rustfmt::skip]
const SAVE_WORDS: &[&str] = &[
    "doc", "file", "files", "filen", "cv", "memo", "brief", "notes",
    "nota", "notas", "acta", "desa", "carta", "fil", "gem", "brev", "dopis", "document",
    "documents", "documento", "documentos",
];

/// Stems that match at the start of a word (`document` → `documents`, `documento`).
#[rustfmt::skip]
const SAVE_STEMS: &[&str] = &[
    // en
    "report", "letter", "draft", "write", "save", "summar", "essay", "proposal",
    "outline", "checklist", "agenda", "template", "handout", "briefing",
    // es / ca / pt / it
    "archivo", "fichero", "informe", "borrador", "redacta", "escrib", "escriu", "guarda", "resum",
    "propuesta", "proposta", "esquema", "plantilla", "arxiu", "fitxer", "esborrany", "arquivo",
    "ficheiro", "relatório", "rascunho", "escrev", "salva", "rapporto", "relazione", "lettera",
    "bozza", "scrivi", "riassunt", "verbale",
    // fr / de / nl
    "fichier", "rapport", "lettre", "brouillon", "rédig", "écri", "enregistr", "sauvegard",
    "résumé", "compte rendu", "dokument", "datei", "bericht", "entwurf", "schreib", "speicher",
    "zusammenfass", "protokoll", "bestand", "verslag", "schrijf", "opslaan", "samenvatting",
    // sv / da / nb / fi / cs / el
    "utkast", "udkast", "skriv", "spara", "lagre", "sammanfatt", "sammendrag", "asiakirja",
    "dokumentti", "tiedosto", "raportti", "kirje", "luonnos", "kirjoita", "tallenna",
    "yhteenveto", "soubor", "zpráv", "napiš", "ulož", "shrnutí", "έγγραφ", "αρχεί", "αναφορ",
    "επιστολ", "γράψ", "αποθήκευ", "περίληψ",
];

/// Japanese has no spaces between words, so these match anywhere.
const SAVE_ANYWHERE: &[&str] = &[
    "文書",
    "ドキュメント",
    "ファイル",
    "報告",
    "レポート",
    "手紙",
    "下書き",
    "書いて",
    "保存",
    "要約",
    "議事録",
];

fn save_intent_re() -> &'static regex::Regex {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| {
        let join = |list: &[&str]| {
            list.iter()
                .map(|hint| regex::escape(hint))
                .collect::<Vec<_>>()
                .join("|")
        };
        regex::Regex::new(&format!(
            r"(?i)\b(?:{})\b|\b(?:{})|{}",
            join(SAVE_WORDS),
            join(SAVE_STEMS),
            join(SAVE_ANYWHERE)
        ))
        .expect("save intent")
    })
}

pub(crate) fn save_intent(text: &str) -> bool {
    save_intent_re().is_match(text)
}

const KNOWN_EXTENSIONS: &[&str] = &[
    "docx", "doc", "md", "markdown", "txt", "text", "pdf", "rtf", "odt", "html", "htm", "csv",
    "tsv",
];

fn format_mentions() -> &'static [(DocFormat, regex::Regex)] {
    static RE: OnceLock<Vec<(DocFormat, regex::Regex)>> = OnceLock::new();
    RE.get_or_init(|| {
        let re = |p: &str| regex::Regex::new(p).expect("format mention");
        vec![
            (DocFormat::Html, re(r"(?i)\bhtml?\b|\bweb ?page\b|\bp[áàa]gina web\b")),
            (DocFormat::Csv, re(r"(?i)\bcsv\b")),
            (DocFormat::Tsv, re(r"(?i)\btsv\b")),
            (DocFormat::Md, re(r"(?i)markdown|\.md\b|\bmd\b|マークダウン")),
            (
                DocFormat::Txt,
                re(r"(?i)\btxt\b|plain text|text file|texto plano|text pla|texte brut|reiner text|nur text|testo semplice|texto simples|platte tekst|ren text|ren tekst|vanlig tekst|pelkkä teksti|prostý text|απλό κείμενο|テキスト"),
            ),
            (DocFormat::Docx, re(r"(?i)\bdocx\b|\bword\b")),
        ]
    })
}

/// Formats the user's own message names. Models asked to write Markdown
/// often pick `md` on their own; that only counts when the user asked.
pub(crate) fn formats_mentioned(text: &str) -> Vec<DocFormat> {
    format_mentions()
        .iter()
        .filter(|(_, re)| re.is_match(text))
        .map(|(format, _)| *format)
        .collect()
}

/// The model's format when the user named it, else the one format the user
/// named, else Word.
pub(crate) fn choose_format(asked: Option<DocFormat>, mentioned: &[DocFormat]) -> DocFormat {
    match asked {
        Some(format) if mentioned.contains(&format) => format,
        _ if mentioned.len() == 1 => mentioned[0],
        _ => DocFormat::Docx,
    }
}

/// A safe, readable file stem: no path parts, no control characters, no
/// Windows reserved names, no trailing dots or spaces, bounded length.
/// Any extension the model typed is dropped; the format decides it.
pub(crate) fn sanitize_stem(raw: &str) -> String {
    let mut name: String = raw
        .chars()
        .map(|c| match c {
            '/' | '\\' => '-',
            ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    loop {
        let trimmed = name.trim().trim_end_matches('.').trim();
        let Some((stem, ext)) = trimmed.rsplit_once('.') else {
            name = trimmed.to_string();
            break;
        };
        if KNOWN_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()) {
            name = stem.to_string();
        } else {
            name = trimmed.to_string();
            break;
        }
    }
    while name.contains("..") {
        name = name.replace("..", ".");
    }
    let mut name = name
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_start_matches(['.', '-', ' '])
        .to_string();
    if name.len() > STEM_MAX_BYTES {
        let mut cut = STEM_MAX_BYTES;
        while !name.is_char_boundary(cut) {
            cut -= 1;
        }
        name.truncate(cut);
    }
    let name = name.trim_end_matches(['.', ' ']).trim().to_string();
    if name.is_empty() {
        return "Document".into();
    }
    let base_len = name.find('.').unwrap_or(name.len());
    if is_windows_reserved(&name[..base_len].trim().to_ascii_uppercase()) {
        let mut name = name;
        name.insert(base_len, '_');
        return name;
    }
    name
}

fn is_windows_reserved(base: &str) -> bool {
    matches!(base, "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || ((base.starts_with("COM") || base.starts_with("LPT"))
            && base.len() == 4
            && base[3..]
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, '¹' | '²' | '³')))
}

fn marker_re() -> &'static regex::Regex {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| {
        regex::Regex::new(r"[ \t]*\[S(\d+)(?:\s*[,;]\s*S?\d+)*\]").expect("citation marker")
    })
}

/// Drop `[S1]` markers. When they pointed at Shelf files, end with a short
/// Sources list naming those files instead.
pub(crate) fn document_text(answer: &str, sources: &[SourcePassage]) -> String {
    let body = unwrap_fence(answer.trim());
    let mut order: Vec<String> = Vec::new();
    for caps in marker_re().captures_iter(body) {
        for id in caps[0]
            .trim()
            .trim_matches(['[', ']'])
            .split([',', ';'])
            .map(|part| format!("S{}", part.trim().trim_start_matches(['S', 's'])))
        {
            if !order.contains(&id) {
                order.push(id);
            }
        }
    }
    let mut text = marker_re().replace_all(body, "").trim().to_string();
    let mut listed: Vec<String> = Vec::new();
    for id in &order {
        let Some(source) = sources.iter().find(|s| &s.sid == id) else {
            continue;
        };
        let mut line = source.title.clone();
        if let Some(page) = source.page_start {
            line.push_str(&format!(" (p. {page})"));
        }
        if source.written_by_rebost {
            line.push_str(&format!(" ({})", rust_i18n::t!("chat.writtenByRebost")));
        }
        if !listed.contains(&line) {
            listed.push(line);
        }
    }
    if !listed.is_empty() {
        text.push_str(&format!(
            "\n\n## {}\n\n",
            rust_i18n::t!("chat.saveSourcesHeading")
        ));
        for line in listed {
            text.push_str(&format!("- {line}\n"));
        }
    }
    text.trim_end().to_string() + "\n"
}

/// Some models wrap the whole document in a ```markdown fence.
fn unwrap_fence(text: &str) -> &str {
    let Some(rest) = text.strip_prefix("```") else {
        return text;
    };
    let Some(newline) = rest.find('\n') else {
        return text;
    };
    let lang = rest[..newline].trim().to_ascii_lowercase();
    if !matches!(lang.as_str(), "" | "markdown" | "md" | "text") {
        return text;
    }
    let inner = &rest[newline + 1..];
    match inner.trim_end().strip_suffix("```") {
        Some(body) if !body.contains("\n```") => body.trim(),
        _ => text,
    }
}

/// First `# Heading` of the text, or the stem.
fn title_for(text: &str, stem: &str) -> String {
    text.lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix("# ").map(|t| t.trim().to_string()))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| stem.to_string())
}

/// Prefer a file name in the introduction to a code block over its prose.
pub(crate) fn answer_stem(answer: &str, fallback: &str, format: DocFormat) -> String {
    if format.literal() {
        static NAME: OnceLock<regex::Regex> = OnceLock::new();
        let names = NAME.get_or_init(|| {
            regex::Regex::new(r"(?i)\b([\w-]+)\.(html?|csv|tsv)\b").expect("file name")
        });
        let intro = answer.split("```").next().unwrap_or("");
        if let Some(name) = names
            .captures_iter(intro)
            .find(|m| DocFormat::parse(&m[2]) == Some(format))
        {
            return sanitize_stem(&name[1]);
        }
        if format == DocFormat::Html {
            static TITLE: OnceLock<regex::Regex> = OnceLock::new();
            let title = TITLE.get_or_init(|| {
                regex::Regex::new(r"(?i)<title\b[^>]*>([^<]+)</title>").expect("page title")
            });
            if let Some(heading) = title.captures(answer) {
                return sanitize_stem(&heading[1]);
            }
        }
        return sanitize_stem(fallback);
    }
    default_stem(answer, fallback)
}

fn default_stem(answer: &str, fallback: &str) -> String {
    let line = unwrap_fence(answer.trim())
        .lines()
        .map(|line| line.trim().trim_start_matches('#').trim())
        .find(|line| !line.is_empty())
        .unwrap_or("");
    let line = marker_re().replace_all(line, "");
    let words: Vec<&str> = line
        .trim_matches(|c: char| c == '*' || c == '_')
        .split_whitespace()
        .collect();
    let mut stem = String::new();
    for word in words {
        if stem.chars().count() + word.chars().count() > 60 {
            break;
        }
        if !stem.is_empty() {
            stem.push(' ');
        }
        stem.push_str(word);
    }
    let stem = sanitize_stem(stem.trim_end_matches([',', ';', ':', '.']));
    if stem == "Document" && !fallback.trim().is_empty() {
        sanitize_stem(fallback)
    } else {
        stem
    }
}

pub(crate) fn render(text: &str, format: DocFormat, stem: &str) -> Result<Vec<u8>> {
    match format {
        DocFormat::Docx => crate::docx::markdown_to_docx(text, &title_for(text, stem)),
        DocFormat::Md | DocFormat::Html | DocFormat::Csv | DocFormat::Tsv => {
            Ok(text.as_bytes().to_vec())
        }
        DocFormat::Txt => Ok(markdown_to_plain(text).into_bytes()),
    }
}

/// Readable plain text from Markdown: no `#`, `**` or table pipes.
pub(crate) fn markdown_to_plain(markdown: &str) -> String {
    use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
    let mut out = String::new();
    let mut lists: Vec<Option<u64>> = Vec::new();
    let mut link: Vec<String> = Vec::new();
    let mut cell = 0usize;
    let newline = |out: &mut String| {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
    };
    let blank = |out: &mut String| {
        if out.is_empty() {
            return;
        }
        if !out.ends_with('\n') {
            out.push('\n');
        }
        if !out.ends_with("\n\n") {
            out.push('\n');
        }
    };
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    for event in Parser::new_ext(markdown, options) {
        match event {
            Event::Start(Tag::Paragraph) => {
                if lists.is_empty() && !out.ends_with("> ") {
                    blank(&mut out);
                }
            }
            Event::Start(Tag::Heading { .. }) | Event::Start(Tag::CodeBlock(_)) => blank(&mut out),
            Event::Start(Tag::BlockQuote(_)) => {
                blank(&mut out);
                out.push_str("> ");
            }
            Event::Start(Tag::List(start)) => {
                if lists.is_empty() {
                    blank(&mut out);
                } else {
                    newline(&mut out);
                }
                lists.push(start);
            }
            Event::Start(Tag::Item) => {
                newline(&mut out);
                let depth = lists.len().saturating_sub(1);
                out.push_str(&"  ".repeat(depth));
                match lists.last_mut() {
                    Some(Some(n)) => {
                        out.push_str(&format!("{n}. "));
                        *n += 1;
                    }
                    _ => out.push_str("- "),
                }
            }
            Event::End(TagEnd::List(_)) => {
                lists.pop();
                newline(&mut out);
            }
            Event::Start(Tag::Table(_)) => blank(&mut out),
            Event::Start(Tag::TableHead) | Event::Start(Tag::TableRow) => {
                newline(&mut out);
                cell = 0;
            }
            Event::Start(Tag::TableCell) => {
                if cell > 0 {
                    out.push('\t');
                }
                cell += 1;
            }
            Event::Start(Tag::Link { dest_url, .. }) => link.push(dest_url.to_string()),
            Event::End(TagEnd::Link) => {
                if let Some(url) = link.pop() {
                    if url.starts_with("http://") || url.starts_with("https://") {
                        out.push_str(&format!(" ({url})"));
                    }
                }
            }
            Event::Text(text) | Event::Code(text) => out.push_str(&text),
            Event::SoftBreak => out.push(' '),
            Event::HardBreak => out.push('\n'),
            Event::Rule => {
                blank(&mut out);
                out.push_str("----------");
            }
            Event::TaskListMarker(done) => out.push_str(if done { "[x] " } else { "[ ] " }),
            Event::Html(html) | Event::InlineHtml(html)
                if html.trim().to_ascii_lowercase().starts_with("<br") =>
            {
                out.push('\n');
            }
            _ => {}
        }
    }
    out.trim().to_string() + "\n"
}

/// Code and data must not go through Markdown conversion, citation removal,
/// or a Sources appendix. A reply can include prose around the actual file.
fn literal_body(answer: &str, format: DocFormat) -> Option<&str> {
    use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag};

    let mut body = answer.trim_matches(['\r', '\n']);
    for (event, range) in Parser::new(answer).into_offset_iter() {
        let Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(lang))) = event else {
            continue;
        };
        let tag = lang.split_whitespace().next().unwrap_or("");
        if !tag.is_empty() && DocFormat::parse(tag) != Some(format) {
            continue;
        }
        let block = answer[range].trim_end();
        let (_, inner) = block.split_once('\n')?;
        let (contents, end) = inner.rsplit_once('\n')?;
        if !(end.trim().starts_with("```") || end.trim().starts_with("~~~")) {
            return None;
        }
        body = contents.strip_suffix('\r').unwrap_or(contents);
        break;
    }
    let first = body.lines().next()?.trim_start();
    match format {
        DocFormat::Html => {
            static PAGE: OnceLock<regex::Regex> = OnceLock::new();
            let page = PAGE.get_or_init(|| {
                regex::Regex::new(r"(?is)(?:<!doctype\s+html[^>]*>\s*)?<html\b[^>]*>.*</html\s*>")
                    .expect("HTML page")
            });
            if let Some(full) = page.find(body) {
                return Some(full.as_str());
            }
            if !first.starts_with('<')
                || !body.trim_end().ends_with('>')
                || first.to_ascii_lowercase().starts_with("<!doctype")
                || first.to_ascii_lowercase().starts_with("<html")
            {
                return None;
            }
        }
        DocFormat::Csv if !first.contains([',', ';']) => return None,
        DocFormat::Tsv if !first.contains('\t') => return None,
        _ => {}
    }
    Some(body)
}

pub(crate) fn save_answer(
    ctx: &Ctx,
    target: &SaveTarget,
    stem: &str,
    format: DocFormat,
    answer: &str,
    sources: &[SourcePassage],
) -> (SavedDocument, Option<ProcessJob>) {
    let stem = sanitize_stem(stem);
    let fail = |reason| {
        (
            SavedDocument::failed(file_label(&stem, format), format, reason),
            None,
        )
    };
    if answer.trim().is_empty() {
        return fail("errors.saveEmpty");
    }
    let text = if format.literal() {
        let Some(body) = literal_body(answer, format) else {
            return fail("errors.saveIncomplete");
        };
        body.to_owned()
    } else {
        document_text(answer, sources)
    };
    if text.trim().is_empty() {
        return fail("errors.saveEmpty");
    }
    let result = render(&text, format, &stem).and_then(|bytes| match target {
        SaveTarget::Shelf(id) => write_to_shelf(ctx, id, &stem, format, &bytes),
        SaveTarget::Conversation(id) => {
            crate::ids::require_safe_id(id)?;
            Conversations::with_thread(&ctx.paths, id, |_| {
                let root = ctx.paths.conversation_files_dir(id);
                anyhow::ensure!(
                    !root.parent().is_some_and(Path::is_symlink),
                    "errors.notAvailable"
                );
                std::fs::create_dir_all(&root)?;
                let (saved, _) = write_file(&root, &stem, format, &bytes)?;
                Ok((saved, None))
            })
            .ok_or_else(|| anyhow!("errors.notAvailable"))?
        }
    });
    match result {
        Ok(done) => done,
        Err(error) => {
            log::warn!("saving a Chat file: {error:#}");
            fail("errors.saveFailed")
        }
    }
}

fn write_to_shelf(
    ctx: &Ctx,
    id: &str,
    stem: &str,
    format: DocFormat,
    bytes: &[u8],
) -> Result<(SavedDocument, Option<ProcessJob>)> {
    // The watcher sees the provenance flag as soon as the new file is visible.
    let mut library = crate::core::write_lock(&ctx.library);
    let shelf = library
        .writable_shelf(id)
        .ok_or_else(|| anyhow!("errors.notAvailable"))?;
    let (mut saved, path) = write_file(&shelf.managed_path, stem, format, bytes)?;
    let file_name = &saved.file_name;
    let doc_id = crate::ids::document_id(id, Shelf::IMPORTED_SOURCE, file_name);
    let job = ProcessJob {
        shelf_id: id.to_owned(),
        source_id: Shelf::IMPORTED_SOURCE.into(),
        source_type: SourceType::Imported,
        source_label: "Imported".into(),
        abs_path: path,
        rel_path: file_name.clone(),
        force: false,
        epoch: 0,
    };
    let mut meta = job.metadata(doc_id.clone());
    meta.written_by_rebost = true;
    library.upsert_document(meta.clone());
    if let Err(error) = library.save_documents(&ctx.paths, id) {
        library.remove_document(id, &doc_id);
        let _ = std::fs::remove_file(crate::shelf::with_long_path(&job.abs_path));
        return Err(error);
    }
    drop(library);
    saved.shelf_id = Some(id.to_owned());
    saved.document_id = Some(doc_id);
    crate::ingest::emit_file_event(ctx, &meta);
    Ok((saved, Some(job)))
}

/// Compare names case-insensitively on every OS. Write through the handle
/// returned by create_new, even if another program races us for a name.
fn write_file(
    root: &Path,
    stem: &str,
    format: DocFormat,
    bytes: &[u8],
) -> Result<(SavedDocument, PathBuf)> {
    anyhow::ensure!(!root.is_symlink(), "errors.notAvailable");
    let taken: HashSet<_> = std::fs::read_dir(crate::shelf::with_long_path(root))?
        .map(|entry| entry.map(|e| e.file_name().to_string_lossy().to_lowercase()))
        .collect::<std::io::Result<_>>()?;
    let ext = format.ext();
    let mut n = 0usize;
    loop {
        let file_name = if n == 0 {
            file_label(stem, format)
        } else {
            format!("{stem}-{n}.{ext}")
        };
        n += 1;
        if taken.contains(&file_name.to_lowercase()) {
            continue;
        }
        let path = root.join(&file_name);
        if path.parent() != Some(root) || crate::shelf::dest_too_long(&path) {
            return Err(anyhow!("errors.badFileName"));
        }
        let mut file = match std::fs::File::create_new(crate::shelf::with_long_path(&path)) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        };
        if let Err(error) = file.write_all(bytes).and_then(|_| file.sync_all()) {
            drop(file);
            let _ = std::fs::remove_file(crate::shelf::with_long_path(&path));
            return Err(error.into());
        }
        let saved = SavedDocument {
            status: SaveStatus::Saved,
            file_name,
            format,
            shelf_id: None,
            document_id: None,
            path: Some(path.to_string_lossy().into_owned()),
            hash: Some(crate::ids::content_hash(bytes)),
            error: None,
        };
        return Ok((saved, path));
    }
}

pub(crate) fn queue(ingestor: Option<&crate::ingest::Ingestor>, job: Option<ProcessJob>) {
    let (Some(ingestor), Some(job)) = (ingestor, job) else {
        return;
    };
    let ingestor = ingestor.clone();
    tokio::spawn(async move { ingestor.enqueue(Job::Process(job)).await });
}

/// Only the exact file associated with this message can be opened, copied
/// or removed. The webview never supplies a source or destination path.
pub(crate) fn saved_path(ctx: &Ctx, thread_id: &str, saved: &SavedDocument) -> Result<PathBuf> {
    crate::ids::require_safe_id(thread_id)?;
    let root = match (&saved.shelf_id, &saved.document_id) {
        (Some(id), Some(doc))
            if *doc == crate::ids::document_id(id, Shelf::IMPORTED_SOURCE, &saved.file_name) =>
        {
            crate::core::read_lock(&ctx.library)
                .writable_shelf(id)
                .ok_or_else(|| anyhow!("errors.notAvailable"))?
                .managed_path
                .clone()
        }
        (None, None) => ctx.paths.conversation_files_dir(thread_id),
        _ => return Err(anyhow!("errors.notAvailable")),
    };
    let path = root.join(&saved.file_name);
    if saved.status != SaveStatus::Saved
        || path.parent() != Some(root.as_path())
        || path.file_name().and_then(|n| n.to_str()) != Some(saved.file_name.as_str())
        || path.extension().and_then(|n| n.to_str()) != Some(saved.format.ext())
        || saved.path.as_deref().map(Path::new) != Some(path.as_path())
        || root.is_symlink()
        || root.parent().is_some_and(Path::is_symlink)
        || path.is_symlink()
    {
        return Err(anyhow!("errors.notAvailable"));
    }
    Ok(path)
}

pub(crate) fn export_copy(
    source: &Path,
    mut destination: PathBuf,
    format: DocFormat,
) -> Result<()> {
    if destination.extension().is_none() {
        destination.set_extension(format.ext());
        if destination.exists() {
            return Err(anyhow!("errors.badFileName"));
        }
    }
    if !destination
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(format.ext()))
        || destination.is_symlink()
        || destination
            .canonicalize()
            .is_ok_and(|d| Some(d) == source.canonicalize().ok())
    {
        return Err(anyhow!("errors.badFileName"));
    }
    let bytes = std::fs::read(crate::shelf::with_long_path(source))?;
    crate::paths::atomic_write(&destination, bytes)?;
    Ok(())
}

pub(crate) fn undo(
    ctx: &std::sync::Arc<Ctx>,
    thread_id: &str,
    saved: &SavedDocument,
) -> Result<()> {
    let path = saved_path(ctx, thread_id, saved)?;
    if path.exists() {
        let current = crate::ids::content_hash_file(&path)?;
        if saved.hash.as_deref() != Some(&current) {
            return Err(anyhow!("errors.saveUndoChanged"));
        }
        std::fs::remove_file(crate::shelf::with_long_path(&path))?;
    }
    if let (Some(shelf_id), Some(doc_id)) = (&saved.shelf_id, &saved.document_id) {
        crate::ingest::remove_document(ctx, shelf_id, doc_id);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::NoopEvents;
    use crate::ingest::extract::ExtractorSettings;
    use crate::paths::Paths;
    use crate::types::{DocStatus, DocumentMeta};
    use std::sync::Arc;

    fn setup() -> (tempfile::TempDir, Arc<Ctx>, Shelf) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path().join("appdata"));
        let ctx = Ctx::new(paths, Arc::new(NoopEvents), ExtractorSettings::default()).unwrap();
        let shelf = crate::core::write_lock(&ctx.library)
            .create_shelf(&ctx.paths, "Docs", &dir.path().join("Rebost"))
            .unwrap();
        (dir, ctx, shelf)
    }

    fn source(sid: &str, title: &str) -> SourcePassage {
        SourcePassage {
            anchor: None,
            written_by_rebost: false,
            sid: sid.into(),
            document_id: format!("d_{title}"),
            shelf_id: "s".into(),
            title: title.into(),
            section: None,
            page_start: None,
            page_end: None,
            body: String::new(),
            path: String::new(),
            score: 1.0,
        }
    }

    #[test]
    fn older_registries_and_messages_still_load() {
        let meta: DocumentMeta = serde_json::from_str(
            r#"{"id":"d_1","shelfId":"s_1","sourceId":"imported","sourceType":"imported",
            "path":"/x/a.md","relPath":"a.md","fileName":"a.md","format":"md","sizeBytes":1,
            "hash":"","status":"ready","passageCount":1,"piiTotal":0,
            "updatedAt":"2026-01-01T00:00:00Z","sourceLabel":"Imported"}"#,
        )
        .unwrap();
        assert!(!meta.written_by_rebost);
        assert!(!serde_json::to_string(&meta)
            .unwrap()
            .contains("writtenByRebost"));
        let passage: SourcePassage = serde_json::from_str(
            r#"{"sid":"S1","documentId":"d_1","shelfId":"s_1","title":"a.md","path":"/x","score":1}"#,
        )
        .unwrap();
        assert!(!passage.written_by_rebost);
        let message: crate::chat::conversations::StoredMessage = serde_json::from_str(
            r#"{"id":"m_1","role":"assistant","text":"Hi","ts":"2026-01-01T00:00:00Z"}"#,
        )
        .unwrap();
        assert!(message.saved.is_none());
    }

    #[test]
    fn names_collide_case_insensitively_and_count_up() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name, format| {
            write_file(dir.path(), name, format, b"x")
                .unwrap()
                .0
                .file_name
        };
        assert_eq!(write("report", DocFormat::Docx), "report.docx");
        assert_eq!(write("Report", DocFormat::Docx), "Report-1.docx");
        assert_eq!(write("Report", DocFormat::Docx), "Report-2.docx");
        assert_eq!(write("Report", DocFormat::Md), "Report.md");
    }

    #[test]
    fn sanitize_drops_paths_extensions_and_reserved_names() {
        assert_eq!(sanitize_stem("../../etc/passwd"), "etc-passwd");
        assert_eq!(
            sanitize_stem("C:\\Users\\me\\Plan.docx"),
            "C -Users-me-Plan"
        );
        assert_eq!(sanitize_stem("Budget 2027.md"), "Budget 2027");
        assert_eq!(sanitize_stem("notes.txt.docx"), "notes");
        assert_eq!(sanitize_stem("Release v1.2"), "Release v1.2");
        assert_eq!(sanitize_stem("  trailing dots...  "), "trailing dots");
        assert_eq!(sanitize_stem("bell\u{0007}ring\n"), "bell ring");
        assert_eq!(sanitize_stem("Q3: results?"), "Q3 results");
        assert_eq!(sanitize_stem("CON"), "CON_");
        assert_eq!(sanitize_stem("nul.txt"), "nul_");
        assert_eq!(sanitize_stem("com1.report"), "com1_.report");
        assert_eq!(sanitize_stem("Console"), "Console");
        assert_eq!(sanitize_stem(".hidden"), "hidden");
        assert_eq!(sanitize_stem(".."), "Document");
        assert_eq!(sanitize_stem(""), "Document");
        let long = sanitize_stem(&"é".repeat(300));
        assert!(long.len() <= STEM_MAX_BYTES && !long.is_empty());
        assert!(!sanitize_stem("a/b\\c").contains(['/', '\\']));
    }

    #[test]
    fn save_is_offered_only_when_the_message_asks_for_a_file() {
        assert!(save_intent("Write a cover letter for the Barcelona job"));
        assert!(save_intent("Redacta un informe sobre el contracte"));
        assert!(save_intent("Fes-me un resum de les notes"));
        assert!(save_intent("報告書を作成して"));
        assert!(!save_intent("When is the rent due?"));
        assert!(!save_intent("¿Cuánto cuesta el alquiler?"));
        assert!(save_intent("Put this in a doc"));
        assert!(save_intent("Desa-la com a document"));
        assert!(save_intent("この文書を要約して"));
        assert!(save_intent("Schreib mir einen Brief"));
        assert!(!save_intent("Ask the doctor about my password and profile"));
        assert!(
            !save_intent("What did the documentary crew film?"),
            "documentary"
        );
        assert!(!save_intent("The meeting starts in five minutes"));
        assert!(!save_intent("Can you redact the names in this answer?"));
    }

    #[test]
    fn the_model_picks_markdown_or_text_only_when_the_user_did() {
        let none = formats_mentioned("Write a short report on the lease");
        assert!(none.is_empty());
        assert_eq!(choose_format(Some(DocFormat::Md), &none), DocFormat::Docx);
        assert_eq!(choose_format(None, &none), DocFormat::Docx);
        let md = formats_mentioned("Save the notes as a Markdown file");
        assert_eq!(md, [DocFormat::Md]);
        assert_eq!(choose_format(Some(DocFormat::Md), &md), DocFormat::Md);
        assert_eq!(choose_format(None, &md), DocFormat::Md);
        let txt = formats_mentioned("Desa-ho com a text pla (.txt)");
        assert_eq!(txt, [DocFormat::Txt]);
        assert_eq!(choose_format(Some(DocFormat::Md), &txt), DocFormat::Txt);
        assert_eq!(formats_mentioned("a Word document"), [DocFormat::Docx]);
        assert!(formats_mentioned("a few words about mdma").is_empty());
    }

    #[test]
    fn format_parses_aliases() {
        assert_eq!(DocFormat::parse("Markdown"), Some(DocFormat::Md));
        assert_eq!(DocFormat::parse(".TXT"), Some(DocFormat::Txt));
        assert_eq!(DocFormat::parse("word"), Some(DocFormat::Docx));
        assert_eq!(DocFormat::parse("pdf"), None);
    }

    #[test]
    fn citations_become_a_sources_list() {
        let sources = [source("S1", "Lease.pdf"), source("S2", "Notes.md")];
        let text = document_text(
            "# Summary\n\nRent is 900 [S1]. Pets are allowed [S2][S1].\n\nUnknown [S9].",
            &sources,
        );
        assert!(!text.contains("[S"), "{text}");
        assert!(text.contains("Rent is 900. Pets are allowed."), "{text}");
        assert!(text.contains("- Lease.pdf\n- Notes.md"), "{text}");
        let plain = document_text("No citations here.", &sources);
        assert_eq!(plain, "No citations here.\n");
    }

    #[test]
    fn button_names_come_from_the_first_heading_or_line() {
        assert_eq!(
            default_stem("# Cover letter\n\nDear Ana,", "Chat"),
            "Cover letter"
        );
        assert_eq!(
            default_stem("**Rent summary** [S1]\n\nRent is 900.", "Chat"),
            "Rent summary"
        );
        assert_eq!(default_stem("   ", "Office move"), "Office move");
        let long = default_stem(&"word ".repeat(40), "x");
        assert!(long.chars().count() <= 60, "{long}");
    }

    #[test]
    fn a_fenced_document_is_unwrapped() {
        let text = document_text("```markdown\n# Letter\n\nDear Ana,\n```", &[]);
        assert_eq!(text, "# Letter\n\nDear Ana,\n");
        let code = document_text("```rust\nfn main() {}\n```", &[]);
        assert!(code.starts_with("```rust"));
    }

    #[test]
    fn plain_text_drops_markdown_syntax() {
        let plain = markdown_to_plain(
            "# Title\n\nSome **bold** text with [a link](https://x.org).\n\n- one\n- two\n\n1. first\n2. second\n\n| A | B |\n|---|---|\n| 1 | 2 |\n",
        );
        assert!(
            plain.starts_with("Title\n\nSome bold text with a link (https://x.org)."),
            "{plain}"
        );
        assert!(plain.contains("- one\n- two"), "{plain}");
        assert!(plain.contains("1. first\n2. second"), "{plain}");
        assert!(plain.contains("A\tB\n1\t2"), "{plain}");
        assert!(!plain.contains('#') && !plain.contains("**"));
    }

    #[test]
    fn saves_at_the_shelf_root_without_overwriting_and_marks_provenance() {
        let (_dir, ctx, shelf) = setup();
        let existing = shelf.managed_path.join("Plan.md");
        std::fs::write(&existing, "keep me").unwrap();
        let (saved, job) = save_answer(
            &ctx,
            &SaveTarget::Shelf(shelf.id.clone()),
            "../Plan.docx",
            DocFormat::Md,
            "# Plan\n\nStep one [S1].",
            &[source("S1", "Brief.pdf")],
        );
        assert_eq!(saved.status, SaveStatus::Saved, "{saved:?}");
        assert_eq!(saved.file_name, "Plan-1.md");
        let path = PathBuf::from(saved.path.as_deref().unwrap());
        assert_eq!(path.parent().unwrap(), shelf.managed_path);
        assert_eq!(std::fs::read_to_string(&existing).unwrap(), "keep me");
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("Step one.") && written.contains("- Brief.pdf"));
        let meta = crate::core::read_lock(&ctx.library)
            .document(&shelf.id, saved.document_id.as_deref().unwrap())
            .unwrap();
        assert!(meta.written_by_rebost);
        assert_eq!(meta.rel_path, "Plan-1.md");
        let job = job.unwrap();
        assert_eq!(job.abs_path, path);
        assert_eq!(job.source_id, Shelf::IMPORTED_SOURCE);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_saved_docx_is_read_like_any_other_file_and_keeps_its_mark() {
        let (_dir, ctx, shelf) = setup();
        let (saved, job) = save_answer(
            &ctx,
            &SaveTarget::Shelf(shelf.id.clone()),
            "Kitchen rota",
            DocFormat::Docx,
            "# Kitchen rota\n\n- Monday: Ana\n- Tuesday: Joan\n",
            &[],
        );
        assert_eq!(saved.file_name, "Kitchen rota.docx");
        crate::ingest::process_file(&ctx, &job.unwrap())
            .await
            .unwrap();
        let meta = crate::core::read_lock(&ctx.library)
            .document(&shelf.id, saved.document_id.as_deref().unwrap())
            .unwrap();
        assert_eq!(meta.status, DocStatus::Ready, "{meta:?}");
        assert!(meta.written_by_rebost, "ingest keeps the mark");
        let text = std::fs::read_to_string(ctx.paths.extracted_path(&shelf.id, &meta.id)).unwrap();
        assert!(text.contains("Tuesday: Joan"), "{text}");

        undo(&ctx, "t_test", &saved).unwrap();
        assert!(!PathBuf::from(saved.path.unwrap()).exists());
        assert!(crate::core::read_lock(&ctx.library)
            .document(&shelf.id, &meta.id)
            .is_none());
    }

    #[test]
    fn undo_refuses_an_edited_file_and_paths_outside_the_shelf() {
        let (dir, ctx, shelf) = setup();
        let (saved, _) = save_answer(
            &ctx,
            &SaveTarget::Shelf(shelf.id.clone()),
            "Memo",
            DocFormat::Txt,
            "Hello.",
            &[],
        );
        let path = PathBuf::from(saved.path.clone().unwrap());
        std::fs::write(&path, "Edited by hand").unwrap();
        assert!(undo(&ctx, "t_test", &saved).is_err());
        assert!(path.exists());

        let outside = dir.path().join("elsewhere.txt");
        std::fs::write(&outside, "not ours").unwrap();
        let mut forged = saved.clone();
        forged.path = Some(outside.to_string_lossy().to_string());
        forged.hash = None;
        assert!(undo(&ctx, "t_test", &forged).is_err());
        assert!(outside.exists());
    }

    #[test]
    fn user_requested_html_overrides_a_model_default() {
        let prompt = "Crea un archivo .html con un juego simple";
        assert!(save_intent(prompt));
        assert_eq!(
            choose_format(Some(DocFormat::Docx), &formats_mentioned(prompt)),
            DocFormat::Html
        );
        assert_eq!(
            choose_format(None, &formats_mentioned("Create report.CSV")),
            DocFormat::Csv
        );
        assert_eq!(
            choose_format(None, &formats_mentioned("Save it as TSV")),
            DocFormat::Tsv
        );
        assert_eq!(DocFormat::parse(".HTM"), Some(DocFormat::Html));
        assert_eq!(DocFormat::parse(".exe"), None);
        assert_eq!(sanitize_stem("Datos.CSV"), "Datos");
        assert_eq!(sanitize_stem("juego.html.docx"), "juego");
    }

    const GAME: &str = r#"<!doctype html>
<html lang="es"><head><title>Mi juego</title></head>
<body><button>Jugar</button><script>const cards = deck[S1];</script></body></html>"#;

    #[test]
    fn extract_files_from_explained_answers_without_altering_code_or_cells() {
        let reply =
            format!("Guárdalo como `juego.html`.\n\n```html\n{GAME}\n```\n\nAbre el archivo.");
        assert_eq!(answer_stem(&reply, "Chat", DocFormat::Html), "juego");
        assert_eq!(answer_stem(GAME, "Chat", DocFormat::Html), "Mi juego");
        assert_eq!(literal_body(&reply, DocFormat::Html), Some(GAME));
        assert_eq!(literal_body(GAME, DocFormat::Html), Some(GAME));
        assert_eq!(
            literal_body(
                "Aquí está.\n```CSV\r\na,b\r\n1,[S1]\r\n```\r\n",
                DocFormat::Csv
            ),
            Some("a,b\r\n1,[S1]")
        );
        assert_eq!(
            literal_body("a\tb\n1\t2", DocFormat::Tsv),
            Some("a\tb\n1\t2")
        );
        assert_eq!(
            literal_body("```html\n<html>unfinished\n```", DocFormat::Html),
            None
        );
        assert_eq!(literal_body("Nothing here", DocFormat::Html), None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn scanning_and_chat_writes_have_independent_budgets_even_after_restart() {
        let (_dir, ctx, shelf) = setup();
        let target = SaveTarget::Shelf(shelf.id.clone());
        let cap = crate::shelf::DEFAULT_FILE_LIMIT;
        let mut job = ProcessJob {
            shelf_id: shelf.id.clone(),
            source_id: Shelf::IMPORTED_SOURCE.into(),
            source_type: SourceType::Imported,
            source_label: "Imported".into(),
            abs_path: shelf.managed_path.join("scan.md"),
            rel_path: "scan.md".into(),
            force: false,
            epoch: 0,
        };
        {
            let mut library = crate::core::write_lock(&ctx.library);
            for i in 0..76 {
                library.upsert_document(job.metadata(format!("d_{i}")));
            }
        }
        for i in 76..cap {
            assert!(ctx.ingest_queue.try_queue(
                &shelf.id,
                &job.source_id,
                PathBuf::from(format!("queued{i}.md")),
                true,
                0
            ));
        }
        assert_eq!(crate::ingest::remaining_file_slots(&ctx, &shelf.id), 0);
        let (page, read) = save_answer(&ctx, &target, "juego.html", DocFormat::Html, GAME, &[]);
        let path = saved_path(&ctx, "t_test", &page).unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), GAME);
        crate::ingest::process_file(&ctx, &read.unwrap())
            .await
            .unwrap();
        {
            let mut library = crate::core::write_lock(&ctx.library);
            for i in 76..cap {
                job.rel_path = format!("queued{i}.md");
                library.upsert_document(job.metadata(format!("d_{i}")));
            }
        }
        let (next, work) = save_answer(&ctx, &target, "juego", DocFormat::Html, GAME, &[]);
        assert_eq!(next.file_name, "juego-1.html");
        crate::ingest::process_file(&ctx, &work.unwrap())
            .await
            .unwrap();
        let mut reopened = crate::shelf::Library::load(&ctx.paths).unwrap();
        assert_eq!(reopened.scanned_count(&shelf.id), cap);
        assert_eq!(reopened.document_count(&shelf.id), cap + 2);
        for saved in [page, next] {
            let doc = reopened
                .document(&shelf.id, saved.document_id.as_deref().unwrap())
                .unwrap();
            assert!(doc.written_by_rebost);
            assert_eq!(doc.status, DocStatus::Ready, "{doc:?}");
            assert!(reopened.accepts_document(&shelf.id, &doc.id));
        }
        assert!(!reopened.accepts_document(&shelf.id, "new"));
        reopened.remove_document(&shelf.id, "d_1");
        assert!(reopened.accepts_document(&shelf.id, "new"));
    }

    #[test]
    fn a_conversation_file_survives_reload_and_export_but_not_thread_deletion() {
        let (dir, ctx, _) = setup();
        let thread = Conversations::create(&ctx.paths, None).unwrap();
        let target = SaveTarget::new(&thread.id, None);
        let (saved, work) = save_answer(&ctx, &target, "Game", DocFormat::Html, GAME, &[]);
        assert!(work.is_none());
        assert_eq!(saved.status, SaveStatus::Saved);
        assert!(saved.shelf_id.is_none());
        let mut message: super::super::conversations::StoredMessage =
            serde_json::from_value(serde_json::json!({
                "id": "m_page", "role": "assistant", "text": GAME, "ts": "2026-01-01T00:00:00Z"
            }))
            .unwrap();
        message.saved = Some(saved);
        Conversations::append(&ctx.paths, &thread.id, &message).unwrap();
        let saved = Conversations::message(&ctx.paths, &thread.id, "m_page")
            .unwrap()
            .saved
            .unwrap();
        let original = saved_path(&ctx, &thread.id, &saved).unwrap();
        assert_eq!(
            original.parent().unwrap(),
            ctx.paths.conversation_files_dir(&thread.id)
        );
        assert!(saved_path(&ctx, "t_other", &saved).is_err());
        assert!(saved_path(&ctx, "../other", &saved).is_err());
        let copy = dir.path().join("Copy.html");
        export_copy(&original, copy.with_extension(""), saved.format).unwrap();
        assert!(export_copy(&original, copy.with_extension("exe"), saved.format).is_err());
        assert!(export_copy(&original, original.clone(), saved.format).is_err());
        assert_eq!(std::fs::read_to_string(&original).unwrap(), GAME);
        super::super::delete_thread(&ctx, &thread.id).unwrap();
        assert!(!original.exists());
        assert_eq!(std::fs::read_to_string(copy).unwrap(), GAME);
        let (late, _) = save_answer(&ctx, &target, "late", DocFormat::Html, GAME, &[]);
        assert_eq!(late.status, SaveStatus::Failed);
        assert!(!original.parent().unwrap().exists());
    }

    #[cfg(unix)]
    #[test]
    fn conversation_files_cannot_follow_a_redirected_folder() {
        let (dir, ctx, _) = setup();
        let thread = Conversations::create(&ctx.paths, None).unwrap();
        let external = dir.path().join("elsewhere");
        std::fs::create_dir_all(external.join("files")).unwrap();
        let keep = external.join("files/keep.txt");
        std::fs::write(&keep, "Keep").unwrap();
        let thread_dir = ctx.paths.conversations_dir().join(&thread.id);
        std::os::unix::fs::symlink(&external, &thread_dir).unwrap();
        let target = SaveTarget::new(&thread.id, None);
        let (file, _) = save_answer(&ctx, &target, "Note", DocFormat::Txt, "Draft", &[]);
        assert_eq!(file.status, SaveStatus::Failed);
        assert!(!external.join("files/Note.txt").exists());
        assert!(super::super::delete_thread(&ctx, &thread.id).is_err());
        assert_eq!(std::fs::read_to_string(keep).unwrap(), "Keep");
    }

    #[test]
    fn conversation_undo_never_removes_an_export_or_an_edited_file() {
        let (dir, ctx, _) = setup();
        let thread = Conversations::create(&ctx.paths, None).unwrap();
        let target = SaveTarget::new(&thread.id, None);
        let (first, _) = save_answer(&ctx, &target, "Notes", DocFormat::Txt, "Draft", &[]);
        let (second, _) = save_answer(&ctx, &target, "Notes", DocFormat::Txt, "Final", &[]);
        let path = saved_path(&ctx, &thread.id, &first).unwrap();
        let edited = saved_path(&ctx, &thread.id, &second).unwrap();
        assert_ne!(path, edited);
        let export = dir.path().join("Notes.txt");
        export_copy(&path, export.clone(), first.format).unwrap();
        std::fs::write(&edited, "Personal changes").unwrap();
        assert!(undo(&ctx, &thread.id, &second).is_err());
        undo(&ctx, &thread.id, &first).unwrap();
        assert!(!path.exists());
        assert_eq!(std::fs::read_to_string(edited).unwrap(), "Personal changes");
        assert_eq!(std::fs::read_to_string(export).unwrap().trim(), "Draft");
    }

    #[test]
    fn a_hidden_upload_shelf_is_not_a_save_target() {
        let (_dir, ctx, _) = setup();
        let upload = crate::core::write_lock(&ctx.library)
            .ensure_conversation_shelf(&ctx.paths, &crate::ids::thread_id())
            .unwrap();
        let (refused, _) = save_answer(
            &ctx,
            &SaveTarget::Shelf(upload.id.clone()),
            "x",
            DocFormat::Txt,
            "x",
            &[],
        );
        assert_eq!(refused.status, SaveStatus::Failed);
        assert!(std::fs::read_dir(&upload.managed_path)
            .unwrap()
            .flatten()
            .all(|e| e.file_name() == "shelf.yml"));
    }
}
