//! Best-effort parse for models that dump a call as text instead of `tool_calls`.

use serde_json::{json, Value};

use crate::engine::ToolCall;

use super::{is_known_tool, normalize_tool_name, ToolName};

pub(crate) fn requested_file_name(call: &ToolCall) -> Option<String> {
    arg_string(
        &call.function.arguments,
        &["file", "name", "filename", "path", "title"],
    )
}

pub(crate) fn arg_string(arguments: &str, keys: &[&str]) -> Option<String> {
    let value = parse_arguments_value(arguments)?;
    string_field(&value, keys)
}

fn parse_arguments_value(arguments: &str) -> Option<Value> {
    let trimmed = arguments.trim();
    if trimmed.is_empty() {
        return None;
    }
    serde_json::from_str::<Value>(trimmed).ok()
}

pub(super) fn string_field(value: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(text) = value.get(*key).and_then(Value::as_str) {
            let cleaned = clean_requested(text);
            if !cleaned.is_empty() {
                return Some(cleaned);
            }
        }
    }
    None
}

pub(super) fn clean_requested(raw: &str) -> String {
    raw.trim()
        .trim_matches(|c| c == '"' || c == '\'' || c == '`')
        .trim()
        .replace('\\', "/")
        .to_string()
}

pub(crate) fn merge_tool_calls(native: Vec<ToolCall>, answer: &str) -> Vec<ToolCall> {
    if !native.is_empty() {
        return native
            .into_iter()
            .map(|mut call| {
                call.function.name = normalize_tool_name(&call.function.name);
                call
            })
            .collect();
    }
    parse_tool_calls_from_text(answer)
}

pub(crate) fn parse_tool_calls_from_text(text: &str) -> Vec<ToolCall> {
    let trimmed = strip_fences(text.trim());
    if trimmed.is_empty() || trimmed.chars().count() > 2_000 {
        return Vec::new();
    }
    if let Some(calls) = parse_json_tools(&trimmed) {
        return calls;
    }
    if let Some(calls) = parse_tagged_tools(&trimmed) {
        return calls;
    }
    if let Some(calls) = parse_function_tags(&trimmed) {
        return calls;
    }
    if let Some(calls) = parse_gemma_tools(&trimmed) {
        return calls;
    }
    Vec::new()
}

fn strip_fences(text: &str) -> String {
    let mut t = text.trim();
    if let Some(rest) = t.strip_prefix("```") {
        t = rest.trim_start();
        if let Some(nl) = t.find('\n') {
            t = t[nl + 1..].trim_start();
        }
        if let Some(end) = t.rfind("```") {
            t = t[..end].trim();
        }
    }
    t.to_string()
}

fn parse_json_tools(text: &str) -> Option<Vec<ToolCall>> {
    let value: Value = serde_json::from_str(text).ok()?;
    let calls = calls_from_value(&value);
    if calls.is_empty() {
        None
    } else {
        Some(calls)
    }
}

fn calls_from_value(value: &Value) -> Vec<ToolCall> {
    match value {
        Value::Array(items) => items.iter().flat_map(calls_from_value).collect(),
        Value::Object(_) => {
            if let Some(arr) = value.get("tool_calls").and_then(Value::as_array) {
                return arr.iter().flat_map(call_from_object).collect();
            }
            call_from_object(value).into_iter().collect()
        }
        _ => Vec::new(),
    }
}

fn call_from_object(value: &Value) -> Option<ToolCall> {
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .or_else(|| value.get("tool").and_then(Value::as_str))
        .or_else(|| value.get("tool_name").and_then(Value::as_str))
        .or_else(|| {
            value
                .get("function")
                .and_then(|f| f.get("name"))
                .and_then(Value::as_str)
        })
        .map(normalize_tool_name)?;
    if !is_known_tool(&name) {
        return None;
    }
    let args = if let Some(raw) = value.get("arguments") {
        if raw.is_string() {
            raw.as_str().unwrap_or("{}").to_string()
        } else {
            raw.to_string()
        }
    } else if let Some(raw) = value.get("parameters") {
        raw.to_string()
    } else if let Some(func) = value.get("function") {
        match func.get("arguments") {
            Some(Value::String(s)) => s.clone(),
            Some(other) => other.to_string(),
            None => leftover_args(value, &name),
        }
    } else {
        leftover_args(value, &name)
    };
    Some(ToolCall::function("call_1", name, args))
}

fn leftover_args(value: &Value, name: &str) -> String {
    let Some(tool) = ToolName::parse(name) else {
        return "{}".into();
    };
    match tool {
        ToolName::OpenFile => {
            if let Some(file) = string_field(value, &["file", "filename", "path", "title"]) {
                return json!({ "file": file }).to_string();
            }
            if let Some(file) = string_field(value, &["name"]) {
                if ToolName::parse(&file).is_none() {
                    return json!({ "file": file }).to_string();
                }
            }
        }
        ToolName::SearchShelf | ToolName::SearchChats | ToolName::SearchWeb => {
            if let Some(query) = string_field(value, &["query", "q", "search", "keywords", "text"])
            {
                return json!({ "query": query }).to_string();
            }
        }
        ToolName::LookAround => {
            if let Some(id) = string_field(value, &["id", "sid", "source", "source_id"]) {
                return json!({ "id": id }).to_string();
            }
        }
        ToolName::ReadWebPage => {
            if let Some(url) = string_field(value, &["url", "href", "link", "page", "uri"]) {
                return json!({ "url": url }).to_string();
            }
        }
        ToolName::SaveDocument => {
            let mut args = serde_json::Map::new();
            if let Some(file) = string_field(value, &["file_name", "filename", "title", "file"])
                .or_else(|| string_field(value, &["name"]).filter(|n| ToolName::parse(n).is_none()))
            {
                args.insert("file_name".into(), Value::String(file));
            }
            if let Some(format) = string_field(value, &["format", "type", "extension", "ext"]) {
                args.insert("format".into(), Value::String(format));
            }
            return Value::Object(args).to_string();
        }
        ToolName::OrganizeFiles => {
            if let Some(moves) = value.get("moves") {
                return json!({ "moves": moves }).to_string();
            }
        }
    }
    "{}".into()
}

fn parse_tagged_tools(text: &str) -> Option<Vec<ToolCall>> {
    for (open, close, kind) in [
        ("<tool_call>", "</tool_call>", None),
        ("<tool_call>", "<tool_call|>", None),
        (
            "<open_shelf_file>",
            "</open_shelf_file>",
            Some(ToolName::OpenFile),
        ),
        (
            "<search_shelf>",
            "</search_shelf>",
            Some(ToolName::SearchShelf),
        ),
        (
            "<look_around>",
            "</look_around>",
            Some(ToolName::LookAround),
        ),
        (
            "<search_chats>",
            "</search_chats>",
            Some(ToolName::SearchChats),
        ),
        ("<search_web>", "</search_web>", Some(ToolName::SearchWeb)),
        (
            "<read_web_page>",
            "</read_web_page>",
            Some(ToolName::ReadWebPage),
        ),
        (
            "<save_document>",
            "</save_document>",
            Some(ToolName::SaveDocument),
        ),
    ] {
        if let Some(inner) = between(text, open, close) {
            if let Some(calls) = parse_json_tools(inner.trim()) {
                return Some(calls);
            }
            if let Some(kind) = kind {
                let body = clean_requested(inner);
                if body.is_empty() {
                    continue;
                }
                let args = match kind {
                    ToolName::OpenFile => json!({ "file": body }).to_string(),
                    ToolName::SearchShelf | ToolName::SearchChats | ToolName::SearchWeb => {
                        json!({ "query": body }).to_string()
                    }
                    ToolName::LookAround => json!({ "id": body }).to_string(),
                    ToolName::ReadWebPage => json!({ "url": body }).to_string(),
                    ToolName::SaveDocument => json!({ "file_name": body }).to_string(),
                    ToolName::OrganizeFiles => json!({ "moves": body }).to_string(),
                };
                return Some(vec![ToolCall::function("call_1", kind.as_str(), args)]);
            }
        }
    }
    None
}

/// Qwen 3.5+ XML shape: `<function=name><parameter=key>value</parameter></function>`,
/// usually inside `<tool_call>`. Closing tags may be missing when generation stops early.
fn parse_function_tags(text: &str) -> Option<Vec<ToolCall>> {
    let start = text.find("<function=")? + "<function=".len();
    let rest = &text[start..];
    let name_end = rest.find('>')?;
    let name = normalize_tool_name(rest[..name_end].trim());
    ToolName::parse(&name)?;
    let body = &rest[name_end + 1..];
    let body = body.find("</function>").map_or(body, |end| &body[..end]);
    let mut params = serde_json::Map::new();
    for chunk in body.split("<parameter=").skip(1) {
        let Some(key_end) = chunk.find('>') else {
            continue;
        };
        let key = chunk[..key_end].trim();
        let value = &chunk[key_end + 1..];
        let value = value
            .find("</parameter>")
            .map_or(value, |end| &value[..end]);
        let value = value.trim();
        if !key.is_empty() && !value.is_empty() {
            params.insert(key.to_string(), Value::String(value.to_string()));
        }
    }
    let args = leftover_args(&Value::Object(params), &name);
    Some(vec![ToolCall::function("call_1", name, args)])
}

fn parse_gemma_tools(text: &str) -> Option<Vec<ToolCall>> {
    let start = text.find("call:")?;
    let rest = &text[start + 5..];
    let name_end = rest.find('{')?;
    let name = normalize_tool_name(rest[..name_end].trim());
    let tool = ToolName::parse(&name)?;
    let body = &rest[name_end..];
    let quoted = between(body, "<|\"|>", "<|\"|>").map(clean_requested);
    let args = match tool {
        ToolName::OpenFile => {
            let file = quoted.filter(|s| !s.is_empty()).or_else(|| {
                between(body, "file:", "}").map(|s| clean_requested(s.trim_end_matches(',')))
            })?;
            if file.is_empty() {
                return None;
            }
            json!({ "file": file }).to_string()
        }
        ToolName::SearchShelf | ToolName::SearchChats | ToolName::SearchWeb => {
            let query = quoted.filter(|s| !s.is_empty()).or_else(|| {
                between(body, "query:", "}").map(|s| clean_requested(s.trim_end_matches(',')))
            })?;
            if query.is_empty() {
                return None;
            }
            json!({ "query": query }).to_string()
        }
        ToolName::LookAround => {
            let id = quoted.filter(|s| !s.is_empty()).or_else(|| {
                between(body, "id:", "}").map(|s| clean_requested(s.trim_end_matches(',')))
            })?;
            if id.is_empty() {
                return None;
            }
            json!({ "id": id }).to_string()
        }
        ToolName::ReadWebPage => {
            let url = quoted.filter(|s| !s.is_empty()).or_else(|| {
                between(body, "url:", "}").map(|s| clean_requested(s.trim_end_matches(',')))
            })?;
            if url.is_empty() {
                return None;
            }
            json!({ "url": url }).to_string()
        }
        ToolName::SaveDocument => {
            let file = quoted.filter(|s| !s.is_empty()).or_else(|| {
                ["file_name:", "filename:", "name:"].iter().find_map(|key| {
                    between(body, key, "}")
                        .map(|s| clean_requested(s.split(',').next().unwrap_or(s)))
                })
            })?;
            if file.is_empty() {
                return None;
            }
            let mut args = json!({ "file_name": file });
            if let Some(format) = between(body, "format:", "}")
                .map(|s| {
                    clean_requested(
                        s.split(',')
                            .next()
                            .unwrap_or(s)
                            .replace("<|\"|>", "")
                            .as_str(),
                    )
                })
                .filter(|s| !s.is_empty())
            {
                args["format"] = json!(format);
            }
            args.to_string()
        }
        // A list of moves has no Gemma text shape; native tool calls carry it.
        ToolName::OrganizeFiles => return None,
    };
    Some(vec![ToolCall::function("call_1", name, args)])
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let from = text.find(start)? + start.len();
    let to = text[from..].find(end)? + from;
    Some(&text[from..to])
}

#[cfg(test)]
mod tests {
    use super::super::{
        LOOK_AROUND, OPEN_SHELF_FILE, READ_WEB_PAGE, SAVE_DOCUMENT, SEARCH_CHATS, SEARCH_SHELF,
        SEARCH_WEB,
    };
    use super::*;

    #[test]
    fn parse_native_json_and_aliases() {
        let calls = parse_tool_calls_from_text(
            r#"{"name":"read_file","arguments":{"file":"Staff handbook.md"}}"#,
        );
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].function.name, OPEN_SHELF_FILE);
        assert!(calls[0].function.arguments.contains("Staff handbook.md"));

        let search = parse_tool_calls_from_text(
            r#"{"name":"search_this_shelf","arguments":{"query":"zebra east wing"}}"#,
        );
        assert_eq!(search[0].function.name, SEARCH_SHELF);
        assert!(search[0].function.arguments.contains("zebra east wing"));
    }

    #[test]
    fn parse_tagged_and_gemma_shapes() {
        let tagged = parse_tool_calls_from_text(
            r#"<tool_call>{"name":"open_shelf_file","arguments":{"file":"notes.md"}}</tool_call>"#,
        );
        assert_eq!(tagged[0].function.name, OPEN_SHELF_FILE);
        let xml = parse_tool_calls_from_text("<open_shelf_file>notes.md</open_shelf_file>");
        assert!(xml[0].function.arguments.contains("notes.md"));
        let gemma = parse_tool_calls_from_text(
            r#"<|tool_call>call:open_shelf_file{file:<|"|>notes.md<|"|>}<tool_call|>"#,
        );
        assert_eq!(gemma.len(), 1);
        assert!(gemma[0].function.arguments.contains("notes.md"));

        let around = parse_tool_calls_from_text("<look_around>S2</look_around>");
        assert_eq!(around[0].function.name, LOOK_AROUND);
        assert!(around[0].function.arguments.contains("S2"));

        let chats = parse_tool_calls_from_text(
            r#"<|tool_call>call:search_chats{query:<|"|>office move<|"|>}<tool_call|>"#,
        );
        assert_eq!(chats[0].function.name, SEARCH_CHATS);
        assert!(chats[0].function.arguments.contains("office move"));

        let web = parse_tool_calls_from_text("<search_web>paris weather</search_web>");
        assert_eq!(web[0].function.name, SEARCH_WEB);
        assert!(web[0].function.arguments.contains("paris weather"));
        let page = parse_tool_calls_from_text("<read_web_page>https://example.com</read_web_page>");
        assert_eq!(page[0].function.name, READ_WEB_PAGE);
        assert!(page[0].function.arguments.contains("https://example.com"));
    }

    #[test]
    fn parse_qwen_function_tags() {
        let open = parse_tool_calls_from_text(
            "<tool_call>\n<function=open_shelf_file>\n<parameter=file>\ncódigo.gs.txt\n</parameter>\n</function>\n</tool_call>",
        );
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].function.name, OPEN_SHELF_FILE);
        assert_eq!(
            arg_string(&open[0].function.arguments, &["file"]).as_deref(),
            Some("código.gs.txt")
        );

        let cut_off = parse_tool_calls_from_text(
            "Let me check.\n<tool_call>\n<function=search_this_shelf>\n<parameter=q>\nboiler service\n",
        );
        assert_eq!(cut_off[0].function.name, SEARCH_SHELF);
        assert!(cut_off[0].function.arguments.contains("boiler service"));

        assert!(parse_tool_calls_from_text("<function=delete_everything></function>").is_empty());
    }

    #[test]
    fn parse_save_document_in_every_text_shape() {
        let json = parse_tool_calls_from_text(
            r#"{"name":"create_document","arguments":{"file_name":"Cover letter","format":"md"}}"#,
        );
        assert_eq!(json[0].function.name, SAVE_DOCUMENT);
        assert_eq!(
            arg_string(&json[0].function.arguments, &["file_name"]).as_deref(),
            Some("Cover letter")
        );
        assert_eq!(
            arg_string(&json[0].function.arguments, &["format"]).as_deref(),
            Some("md")
        );

        let flat = parse_tool_calls_from_text(r#"{"tool":"save_file","filename":"Rota.txt"}"#);
        assert_eq!(flat[0].function.name, SAVE_DOCUMENT);
        assert!(flat[0].function.arguments.contains("Rota.txt"));

        let tagged = parse_tool_calls_from_text("<save_document>Budget 2027</save_document>");
        assert_eq!(tagged[0].function.name, SAVE_DOCUMENT);
        assert!(tagged[0].function.arguments.contains("Budget 2027"));

        let qwen = parse_tool_calls_from_text(
            "<tool_call>\n<function=write_document>\n<parameter=file_name>\nInforme Q3\n</parameter>\n<parameter=format>\ndocx\n</parameter>\n</function>\n</tool_call>",
        );
        assert_eq!(qwen[0].function.name, SAVE_DOCUMENT);
        assert_eq!(
            arg_string(&qwen[0].function.arguments, &["file_name"]).as_deref(),
            Some("Informe Q3")
        );
        assert_eq!(
            arg_string(&qwen[0].function.arguments, &["format"]).as_deref(),
            Some("docx")
        );

        let gemma = parse_tool_calls_from_text(
            r#"<|tool_call>call:save_document{file_name:<|"|>Notes<|"|>}<tool_call|>"#,
        );
        assert_eq!(gemma[0].function.name, SAVE_DOCUMENT);
        assert!(gemma[0].function.arguments.contains("Notes"));
    }

    #[test]
    fn native_save_calls_keep_their_metadata_only() {
        let native = merge_tool_calls(
            vec![ToolCall::function(
                "c1",
                "save_to_shelf",
                r#"{"file_name":"Plan","format":"txt"}"#,
            )],
            "",
        );
        assert_eq!(native[0].function.name, SAVE_DOCUMENT);
        assert!(native[0].function.arguments.contains("Plan"));
    }

    #[test]
    fn prose_is_not_a_tool_call() {
        assert!(parse_tool_calls_from_text("The kitchen is restocked on Tuesday.").is_empty());
        assert!(parse_tool_calls_from_text("").is_empty());
    }
}
