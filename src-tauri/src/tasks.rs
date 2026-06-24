//! Task extraction from transcripts via a local LLM.
//!
//! Defines the structured [`TaskItem`] output, the JSON schema the LLM is
//! constrained to, the default extraction prompt, and parsing of the model's raw
//! output (including stripping reasoning models' `<think>…</think>` blocks).

use serde::{Deserialize, Serialize};
use specta::Type;

/// A single actionable task extracted from a transcript.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct TaskItem {
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub priority: Option<String>,
}

/// Default system prompt used when the user hasn't defined one. Uses the same
/// `${output}` placeholder convention as post-processing prompts (the transcript
/// is supplied as the user message, so the placeholder is stripped out).
pub const DEFAULT_TASK_PROMPT: &str = "You are an assistant that extracts a list of actionable tasks from a meeting or voice-note transcript. \
Read the transcript and identify concrete, actionable to-do items. \
For each task, write a short imperative title, an optional one-sentence description for extra context, \
and a priority of \"high\", \"medium\", or \"low\". \
Only include real action items; ignore small talk. If there are no tasks, return an empty list. \
Respond with JSON only.\n\n${output}";

/// JSON schema the LLM output is constrained to (via a GBNF grammar). An object
/// with a `tasks` array is used rather than a bare array because some grammar
/// generators handle a named root more reliably.
pub fn task_json_schema() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "properties": {
            "tasks": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "title": { "type": "string" },
                        "description": { "type": "string" },
                        "priority": { "type": "string", "enum": ["high", "medium", "low"] }
                    },
                    "required": ["title"],
                    "additionalProperties": false
                }
            }
        },
        "required": ["tasks"],
        "additionalProperties": false
    })
}

/// Remove a leading reasoning block (e.g. DeepSeek-R1's `<think>…</think>`) so it
/// doesn't interfere with JSON parsing.
fn strip_reasoning(raw: &str) -> &str {
    if let Some(end) = raw.find("</think>") {
        raw[end + "</think>".len()..].trim_start()
    } else {
        raw
    }
}

/// Parse the model's raw output into a list of tasks. Tolerates surrounding
/// prose by extracting the outermost JSON object, and accepts either a wrapped
/// `{ "tasks": [...] }` object or a bare `[...]` array.
pub fn parse_tasks(raw: &str) -> Result<Vec<TaskItem>, String> {
    let cleaned = strip_reasoning(raw).trim();

    // Prefer the wrapped object; fall back to the first JSON value found.
    let json_slice = extract_json(cleaned).unwrap_or(cleaned);

    // Try the wrapped { "tasks": [...] } shape first.
    if let Ok(wrapper) = serde_json::from_str::<TaskWrapper>(json_slice) {
        return Ok(wrapper.tasks);
    }
    // Fall back to a bare array.
    if let Ok(tasks) = serde_json::from_str::<Vec<TaskItem>>(json_slice) {
        return Ok(tasks);
    }

    Err(format!(
        "Could not parse tasks from model output: {}",
        cleaned.chars().take(200).collect::<String>()
    ))
}

#[derive(Deserialize)]
struct TaskWrapper {
    #[serde(default)]
    tasks: Vec<TaskItem>,
}

/// Extract the substring spanning the first `{`/`[` to its matching close,
/// so trailing/leading prose doesn't break parsing.
fn extract_json(s: &str) -> Option<&str> {
    let start = s.find(['{', '['])?;
    let open = s.as_bytes()[start];
    let close = if open == b'{' { b'}' } else { b']' };
    let mut depth = 0i32;
    for (i, b) in s.bytes().enumerate().skip(start) {
        if b == open {
            depth += 1;
        } else if b == close {
            depth -= 1;
            if depth == 0 {
                return Some(&s[start..=i]);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wrapped_object() {
        let raw = r#"{"tasks":[{"title":"Email Bob","priority":"high"}]}"#;
        let tasks = parse_tasks(raw).unwrap();
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].title, "Email Bob");
        assert_eq!(tasks[0].priority.as_deref(), Some("high"));
    }

    #[test]
    fn parses_bare_array() {
        let raw = r#"[{"title":"Book room"}]"#;
        let tasks = parse_tasks(raw).unwrap();
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].title, "Book room");
    }

    #[test]
    fn strips_reasoning_and_prose() {
        let raw =
            "<think>let me think…</think> Here you go: {\"tasks\":[{\"title\":\"Ship it\"}]} done";
        let tasks = parse_tasks(raw).unwrap();
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].title, "Ship it");
    }

    #[test]
    fn empty_tasks_ok() {
        let tasks = parse_tasks(r#"{"tasks":[]}"#).unwrap();
        assert!(tasks.is_empty());
    }
}
