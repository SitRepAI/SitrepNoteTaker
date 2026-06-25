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
    /// Suggested assignee (a teammate name), or `None`. Set by the LLM when the
    /// user has teammates configured.
    #[serde(default)]
    pub assignee: Option<String>,
    /// Whether the user has marked this action item complete. Defaults to false;
    /// the LLM never sets it.
    #[serde(default)]
    pub done: bool,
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
pub fn task_json_schema(assignees: &[String]) -> serde_json::Value {
    let mut item_props = serde_json::json!({
        "title": { "type": "string" },
        "description": { "type": "string" },
        "priority": { "type": "string", "enum": ["high", "medium", "low"] }
    });
    // Constrain the assignee to a known teammate name (grammar enum) when the
    // user has teammates. Not "required", so the model can omit it (= unassigned).
    if !assignees.is_empty() {
        item_props["assignee"] = serde_json::json!({ "type": "string", "enum": assignees });
    }
    serde_json::json!({
        "type": "object",
        "properties": {
            "tasks": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": item_props,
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

/// Default prompt for summarizing a note transcript.
pub const DEFAULT_SUMMARY_PROMPT: &str =
    "You are an assistant that writes a concise summary of a meeting or voice-note transcript. \
Capture the key points, decisions, and any context in 2-4 sentences of plain prose. \
Do not invent details. Respond with JSON only.";

/// JSON schema constraining the summary model output to `{ "summary": string }`.
pub fn summary_json_schema() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "properties": { "summary": { "type": "string" } },
        "required": ["summary"]
    })
}

#[derive(Deserialize)]
struct SummaryWrapper {
    #[serde(default)]
    summary: String,
}

/// Parse the model's raw output into a summary string, tolerating reasoning
/// blocks and surrounding prose. Returns `None` if no non-empty summary found.
pub fn parse_summary(raw: &str) -> Option<String> {
    let cleaned = strip_reasoning(raw).trim();
    let json_slice = extract_json(cleaned).unwrap_or(cleaned);
    if let Ok(w) = serde_json::from_str::<SummaryWrapper>(json_slice) {
        let s = w.summary.trim().to_string();
        if !s.is_empty() {
            return Some(s);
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
