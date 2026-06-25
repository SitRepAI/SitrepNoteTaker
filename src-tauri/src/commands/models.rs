use crate::managers::llm::LlmManager;
use crate::managers::model::{ModelInfo, ModelManager};
use crate::managers::transcription::{ModelStateEvent, TranscriptionManager};
use crate::settings::{get_settings, write_settings, ModelUnloadTimeout};
use crate::tasks::{parse_tasks, task_json_schema, TaskItem, DEFAULT_TASK_PROMPT};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command]
#[specta::specta]
pub async fn get_available_models(
    model_manager: State<'_, Arc<ModelManager>>,
) -> Result<Vec<ModelInfo>, String> {
    Ok(model_manager.get_available_models())
}

#[tauri::command]
#[specta::specta]
pub async fn get_model_info(
    model_manager: State<'_, Arc<ModelManager>>,
    model_id: String,
) -> Result<Option<ModelInfo>, String> {
    Ok(model_manager.get_model_info(&model_id))
}

#[tauri::command]
#[specta::specta]
pub async fn download_model(
    app_handle: AppHandle,
    model_manager: State<'_, Arc<ModelManager>>,
    model_id: String,
) -> Result<(), String> {
    let result = model_manager
        .download_model(&model_id)
        .await
        .map_err(|e| e.to_string());

    if let Err(ref error) = result {
        let _ = app_handle.emit(
            "model-download-failed",
            serde_json::json!({ "model_id": &model_id, "error": error }),
        );
    }

    result
}

#[tauri::command]
#[specta::specta]
pub async fn delete_model(
    app_handle: AppHandle,
    model_manager: State<'_, Arc<ModelManager>>,
    transcription_manager: State<'_, Arc<TranscriptionManager>>,
    model_id: String,
) -> Result<(), String> {
    // If deleting the active transcription model, unload it and clear the setting
    let settings = get_settings(&app_handle);
    if settings.selected_model == model_id {
        transcription_manager
            .unload_model()
            .map_err(|e| format!("Failed to unload model: {}", e))?;

        let mut settings = get_settings(&app_handle);
        settings.selected_model = String::new();
        write_settings(&app_handle, settings);
    }

    // If deleting the active LLM model, unload it and clear the task setting.
    let llm_manager = app_handle.state::<Arc<LlmManager>>();
    if llm_manager.current_model_id().as_deref() == Some(model_id.as_str()) {
        llm_manager.unload();
    }
    if settings.tasks_llm_model_id.as_deref() == Some(model_id.as_str()) {
        let mut settings = get_settings(&app_handle);
        settings.tasks_llm_model_id = None;
        write_settings(&app_handle, settings);
    }

    model_manager
        .delete_model(&model_id)
        .map_err(|e| e.to_string())
}

/// Shared logic for switching the active model, used by both the Tauri command
/// and the tray menu handler.
///
/// Validates the model, updates the persisted setting, and loads the model
/// unless the unload timeout is set to "Immediately" (in which case the model
/// will be loaded on-demand during the next transcription).
pub fn switch_active_model(app: &AppHandle, model_id: &str) -> Result<(), String> {
    let model_manager = app.state::<Arc<ModelManager>>();
    let transcription_manager = app.state::<Arc<TranscriptionManager>>();

    // Atomically claim the loading slot — prevents concurrent model loads
    // from tray double-clicks or overlapping commands. The guard resets the
    // flag on drop (including early returns, errors, and panics).
    let _loading_guard = transcription_manager
        .try_start_loading()
        .ok_or_else(|| "Model load already in progress".to_string())?;

    // Check if model exists and is available
    let model_info = model_manager
        .get_model_info(model_id)
        .ok_or_else(|| format!("Model not found: {}", model_id))?;

    if !model_info.is_downloaded {
        return Err(format!("Model not downloaded: {}", model_id));
    }

    let settings = get_settings(app);
    let unload_timeout = settings.model_unload_timeout;
    let old_model = settings.selected_model.clone();

    // Persist the new selection early so the frontend sees the correct model
    // when it reacts to events emitted by load_model.
    let mut settings = settings;
    settings.selected_model = model_id.to_string();

    // Reset language to auto if the new model doesn't support the currently selected language.
    // This prevents stale language settings from causing errors (e.g. Canary receiving zh-Hans)
    // and stops downstream processing (e.g. OpenCC) from running on an irrelevant language.
    if settings.selected_language != "auto"
        && !model_info.supported_languages.is_empty()
        && !model_info
            .supported_languages
            .contains(&settings.selected_language)
    {
        log::info!(
            "Resetting language from '{}' to 'auto' (not supported by {})",
            settings.selected_language,
            model_id
        );
        settings.selected_language = "auto".to_string();
    }

    write_settings(app, settings);

    // Skip eager loading if unload is set to "Immediately" — the model
    // will be loaded on-demand during the next transcription.
    if unload_timeout == ModelUnloadTimeout::Immediately {
        // Notify frontend — load_model won't be called so no events
        // would otherwise be emitted.
        let _ = app.emit(
            "model-state-changed",
            ModelStateEvent {
                event_type: "selection_changed".to_string(),
                model_id: Some(model_id.to_string()),
                model_name: Some(model_info.name.clone()),
                error: None,
            },
        );
        log::info!(
            "Model selection changed to {} (not loading — unload set to Immediately).",
            model_id
        );
        return Ok(());
    }

    // Load the model. On failure, revert the persisted selection.
    if let Err(e) = transcription_manager.load_model(model_id) {
        let mut settings = get_settings(app);
        settings.selected_model = old_model;
        write_settings(app, settings);
        return Err(e.to_string());
    }

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn set_active_model(
    app_handle: AppHandle,
    _model_manager: State<'_, Arc<ModelManager>>,
    _transcription_manager: State<'_, Arc<TranscriptionManager>>,
    model_id: String,
) -> Result<(), String> {
    switch_active_model(&app_handle, &model_id)
}

#[tauri::command]
#[specta::specta]
pub async fn get_current_model(app_handle: AppHandle) -> Result<String, String> {
    let settings = get_settings(&app_handle);
    Ok(settings.selected_model)
}

#[tauri::command]
#[specta::specta]
pub async fn get_transcription_model_status(
    transcription_manager: State<'_, Arc<TranscriptionManager>>,
) -> Result<Option<String>, String> {
    Ok(transcription_manager.get_current_model())
}

#[tauri::command]
#[specta::specta]
pub async fn is_model_loading(
    transcription_manager: State<'_, Arc<TranscriptionManager>>,
) -> Result<bool, String> {
    // Check if transcription manager has a loaded model
    let current_model = transcription_manager.get_current_model();
    Ok(current_model.is_none())
}

#[tauri::command]
#[specta::specta]
pub async fn has_any_models_available(
    model_manager: State<'_, Arc<ModelManager>>,
) -> Result<bool, String> {
    let models = model_manager.get_available_models();
    Ok(models.iter().any(|m| m.is_downloaded))
}

#[tauri::command]
#[specta::specta]
pub async fn has_any_models_or_downloads(
    model_manager: State<'_, Arc<ModelManager>>,
) -> Result<bool, String> {
    let models = model_manager.get_available_models();
    // Return true if any models are downloaded OR if any downloads are in progress
    Ok(models.iter().any(|m| m.is_downloaded))
}

#[tauri::command]
#[specta::specta]
pub async fn cancel_download(
    model_manager: State<'_, Arc<ModelManager>>,
    model_id: String,
) -> Result<(), String> {
    model_manager
        .cancel_download(&model_id)
        .map_err(|e| e.to_string())
}

// --- Local LLM models / task generation -----------------------------------

/// List all local LLM models (used for task extraction). Separate from
/// [`get_available_models`] so the voice model selector never shows LLMs.
#[tauri::command]
#[specta::specta]
pub async fn get_available_llm_models(
    model_manager: State<'_, Arc<ModelManager>>,
) -> Result<Vec<ModelInfo>, String> {
    Ok(model_manager.get_available_llm_models())
}

/// Id of the LLM model currently loaded in memory (not the selected one), if any.
#[tauri::command]
#[specta::specta]
pub async fn get_llm_model_status(
    llm_manager: State<'_, Arc<LlmManager>>,
) -> Result<Option<String>, String> {
    Ok(llm_manager.current_model_id())
}

/// Manually unload the LLM model to free memory.
#[tauri::command]
#[specta::specta]
pub async fn unload_llm_model_manually(
    llm_manager: State<'_, Arc<LlmManager>>,
) -> Result<(), String> {
    llm_manager.unload();
    Ok(())
}

/// Extract a structured task list from a transcript using a local LLM.
///
/// `model_id`/`prompt_id` fall back to the persisted task settings when `None`.
/// The heavy llama.cpp work runs on a blocking thread so the async runtime is
/// never starved.
#[tauri::command]
#[specta::specta]
pub async fn generate_tasks_from_transcript(
    app_handle: AppHandle,
    llm_manager: State<'_, Arc<LlmManager>>,
    transcript: String,
    prompt_id: Option<String>,
    model_id: Option<String>,
) -> Result<Vec<TaskItem>, String> {
    if transcript.trim().is_empty() {
        return Err("Transcript is empty".to_string());
    }

    let settings = get_settings(&app_handle);

    // Resolve which LLM model to use.
    let model_id = model_id
        .or(settings.tasks_llm_model_id.clone())
        .ok_or_else(|| "No task model selected. Choose one in Tasks settings.".to_string())?;

    let model_info = app_handle
        .state::<Arc<ModelManager>>()
        .get_model_info(&model_id)
        .ok_or_else(|| format!("Model not found: {}", model_id))?;
    if !model_info.is_downloaded {
        return Err(format!(
            "Model '{}' is not downloaded yet.",
            model_info.name
        ));
    }

    // Resolve the prompt: explicit id -> selected id -> first prompt -> default.
    let resolved_prompt_id = prompt_id.or(settings.task_selected_prompt_id.clone());
    let prompt_template = resolved_prompt_id
        .and_then(|id| {
            settings
                .task_prompts
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.prompt.clone())
        })
        .or_else(|| settings.task_prompts.first().map(|p| p.prompt.clone()))
        .unwrap_or_else(|| DEFAULT_TASK_PROMPT.to_string());

    // The transcript is sent separately, so drop the ${output} placeholder.
    let mut system_prompt = prompt_template.replace("${output}", "").trim().to_string();

    // Include teammates (and their roles) so the model can assign each task to
    // the person whose role best fits.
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
        system_prompt.push_str(&format!(
            "\n\nAssign each action item to the teammate whose role best fits the work. \
             Teammates: {}. Set \"assignee\" to exactly one of these names, \
             or omit it if no teammate clearly fits.",
            roster
        ));
    }
    let schema = task_json_schema(&teammate_names).to_string();

    let manager = (*llm_manager).clone();
    let raw = tokio::task::spawn_blocking(move || {
        manager.generate(&model_id, &system_prompt, &transcript, &schema)
    })
    .await
    .map_err(|e| format!("Task generation thread failed: {}", e))?
    .map_err(|e| e.to_string())?;

    // Free the model immediately if the user has opted into that.
    if settings.model_unload_timeout == ModelUnloadTimeout::Immediately {
        llm_manager.unload();
    }

    parse_tasks(&raw)
}
