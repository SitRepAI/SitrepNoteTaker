//! Note insights — the AI summary + action items generated from a transcript
//! when a wake-word "note" recording finishes. Reuses the on-device LLM
//! ([`crate::managers::llm::LlmManager`]) and the task schema/prompt from
//! [`crate::tasks`].

use crate::managers::llm::LlmManager;
use crate::managers::model::ModelManager;
use crate::settings::{get_settings, ModelUnloadTimeout};
use crate::tasks::{
    parse_summary, parse_tasks, summary_json_schema, task_json_schema, TaskItem,
    DEFAULT_SUMMARY_PROMPT, DEFAULT_TASK_PROMPT,
};
use log::warn;
use std::sync::Arc;
use tauri::{AppHandle, Manager};

/// AI insights attached to a note recording.
pub struct NoteInsights {
    pub summary: Option<String>,
    pub tasks: Vec<TaskItem>,
}

impl NoteInsights {
    fn empty() -> Self {
        Self {
            summary: None,
            tasks: Vec::new(),
        }
    }
}

/// The task LLM model id, if one is selected in settings and downloaded.
fn resolve_model_id(app: &AppHandle) -> Option<String> {
    let model_id = get_settings(app).tasks_llm_model_id.clone()?;
    let info = app.state::<Arc<ModelManager>>().get_model_info(&model_id)?;
    info.is_downloaded.then_some(model_id)
}

/// Generate a summary + action items from a transcript using the on-device LLM.
///
/// Never hard-fails: if no model is configured/downloaded, or generation
/// errors, it returns whatever it produced (possibly empty) and logs. Blocking
/// — run inside `spawn_blocking`.
pub fn generate_note_insights(app: &AppHandle, transcript: &str) -> NoteInsights {
    if transcript.trim().is_empty() {
        return NoteInsights::empty();
    }
    let Some(model_id) = resolve_model_id(app) else {
        warn!("Note insights skipped: no task LLM model selected/downloaded");
        return NoteInsights::empty();
    };

    let settings = get_settings(app);
    let llm = (*app.state::<Arc<LlmManager>>()).clone();

    // Summary.
    let summary = match llm.generate(
        &model_id,
        DEFAULT_SUMMARY_PROMPT,
        transcript,
        &summary_json_schema().to_string(),
    ) {
        Ok(raw) => parse_summary(&raw),
        Err(e) => {
            warn!("Note summary generation failed: {e}");
            None
        }
    };

    // Action items, using the user's selected task prompt (-> first -> default).
    let base_prompt = settings
        .task_selected_prompt_id
        .as_ref()
        .and_then(|id| settings.task_prompts.iter().find(|p| &p.id == id))
        .or_else(|| settings.task_prompts.first())
        .map(|p| p.prompt.clone())
        .unwrap_or_else(|| DEFAULT_TASK_PROMPT.to_string());
    let mut task_system = base_prompt.replace("${output}", "").trim().to_string();

    // If the user has teammates, ask the model to assign each action item to the
    // teammate whose role best fits the work.
    let teammate_names: Vec<String> = settings.teammates.iter().map(|t| t.name.clone()).collect();
    if !teammate_names.is_empty() {
        let roster = settings
            .teammates
            .iter()
            .map(|t| match t.role.as_deref() {
                Some(role) if !role.trim().is_empty() => format!("{} ({})", t.name, role.trim()),
                _ => t.name.clone(),
            })
            .collect::<Vec<_>>()
            .join(", ");
        task_system.push_str(&format!(
            "\n\nAssign each action item to the teammate whose role best fits the work. \
             Teammates: {}. Set \"assignee\" to exactly one of these names, \
             or omit it if no teammate clearly fits.",
            roster
        ));
    }

    let mut tasks = match llm.generate(
        &model_id,
        &task_system,
        transcript,
        &task_json_schema(&teammate_names).to_string(),
    ) {
        Ok(raw) => parse_tasks(&raw).unwrap_or_default(),
        Err(e) => {
            warn!("Note task extraction failed: {e}");
            Vec::new()
        }
    };

    // Belt-and-suspenders: drop any assignee that isn't a known teammate.
    for task in &mut tasks {
        if let Some(a) = &task.assignee {
            if !teammate_names.iter().any(|n| n.eq_ignore_ascii_case(a)) {
                task.assignee = None;
            }
        }
    }

    // Honour the user's "unload immediately" preference.
    if settings.model_unload_timeout == ModelUnloadTimeout::Immediately {
        llm.unload();
    }

    NoteInsights { summary, tasks }
}
