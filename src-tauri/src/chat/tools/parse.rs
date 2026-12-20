//! Tool calls as models send them: tool names, and arguments under the keys
//! models use.

use serde_json::Value;

use crate::engine::ToolCall;

use super::normalize_tool_name;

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

/// Native calls, with each tool named as Rebost names it.
pub(crate) fn normalize_tool_calls(calls: Vec<ToolCall>) -> Vec<ToolCall> {
    calls
        .into_iter()
        .map(|mut call| {
            call.function.name = normalize_tool_name(&call.function.name);
            call
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::SAVE_DOCUMENT;
    use super::*;

    #[test]
    fn native_save_calls_keep_their_metadata_only() {
        let native = normalize_tool_calls(vec![ToolCall::function(
            "c1",
            "save_to_shelf",
            r#"{"file_name":"Plan","format":"txt"}"#,
        )]);
        assert_eq!(native[0].function.name, SAVE_DOCUMENT);
        assert!(native[0].function.arguments.contains("Plan"));
    }
}
