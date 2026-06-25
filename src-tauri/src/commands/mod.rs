pub mod audio;
pub mod history;
pub mod models;
pub mod transcription;

use crate::settings::{get_settings, write_settings, AppSettings, LogLevel, Profile, Teammate};
use crate::utils::cancel_current_operation;
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

#[tauri::command]
#[specta::specta]
pub fn cancel_operation(app: AppHandle) {
    cancel_current_operation(&app);
}

/// Start/stop a recording binding from the UI (dashboard launch buttons,
/// meeting mode). Toggles the binding via the transcription coordinator exactly
/// like a shortcut press / wake word. Restricted to known recording bindings.
#[tauri::command]
#[specta::specta]
pub fn trigger_binding(app: AppHandle, binding_id: String) -> Result<(), String> {
    const ALLOWED: [&str; 4] = [
        "transcribe",
        "transcribe_note",
        "transcribe_with_post_process",
        "transcribe_meeting",
    ];
    if !ALLOWED.contains(&binding_id.as_str()) {
        return Err(format!("Unknown binding: {binding_id}"));
    }
    crate::signal_handle::send_transcription_input(&app, &binding_id, "ui");
    Ok(())
}

// --- Profiles (local, no password) -----------------------------------------

#[tauri::command]
#[specta::specta]
pub fn list_profiles(app: AppHandle) -> Result<Vec<Profile>, String> {
    Ok(get_settings(&app).profiles)
}

/// Create a profile and make it active. The first profile uses the id
/// "default" so any pre-existing notes (tagged profile_id 'default') carry over.
#[tauri::command]
#[specta::specta]
pub fn create_profile(
    app: AppHandle,
    name: String,
    company: String,
    teammates: Vec<Teammate>,
) -> Result<Profile, String> {
    let mut settings = get_settings(&app);
    let id = if settings.profiles.is_empty() {
        "default".to_string()
    } else {
        format!("profile_{}", chrono::Utc::now().timestamp_millis())
    };
    let profile = Profile {
        id: id.clone(),
        name,
        company,
        teammates,
        created_at: chrono::Utc::now().timestamp(),
    };
    settings.profiles.push(profile.clone());
    settings.current_profile_id = Some(id);
    settings.user_name = profile.name.clone();
    settings.company = profile.company.clone();
    settings.teammates = profile.teammates.clone();
    write_settings(&app, settings);
    Ok(profile)
}

/// Make `id` the active profile and mirror its identity into the working copy.
#[tauri::command]
#[specta::specta]
pub fn switch_profile(app: AppHandle, id: String) -> Result<(), String> {
    let mut settings = get_settings(&app);
    let profile = settings
        .profiles
        .iter()
        .find(|p| p.id == id)
        .cloned()
        .ok_or_else(|| format!("Profile {} not found", id))?;
    settings.current_profile_id = Some(profile.id.clone());
    settings.user_name = profile.name;
    settings.company = profile.company;
    settings.teammates = profile.teammates;
    write_settings(&app, settings);
    Ok(())
}

/// Log out: clear the active profile so the next launch shows the picker.
#[tauri::command]
#[specta::specta]
pub fn logout_profile(app: AppHandle) -> Result<(), String> {
    let mut settings = get_settings(&app);
    settings.current_profile_id = None;
    write_settings(&app, settings);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn delete_profile(app: AppHandle, id: String) -> Result<(), String> {
    let mut settings = get_settings(&app);
    settings.profiles.retain(|p| p.id != id);
    if settings.current_profile_id.as_deref() == Some(id.as_str()) {
        if let Some(p) = settings.profiles.first().cloned() {
            settings.current_profile_id = Some(p.id);
            settings.user_name = p.name;
            settings.company = p.company;
            settings.teammates = p.teammates;
        } else {
            settings.current_profile_id = None;
            settings.user_name = String::new();
            settings.company = String::new();
            settings.teammates = Vec::new();
        }
    }
    write_settings(&app, settings);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn is_portable() -> bool {
    crate::portable::is_portable()
}

#[tauri::command]
#[specta::specta]
pub fn get_app_dir_path(app: AppHandle) -> Result<String, String> {
    let app_data_dir = crate::portable::app_data_dir(&app)
        .map_err(|e| format!("Failed to get app data directory: {}", e))?;

    Ok(app_data_dir.to_string_lossy().to_string())
}

#[tauri::command]
#[specta::specta]
pub fn get_app_settings(app: AppHandle) -> Result<AppSettings, String> {
    Ok(get_settings(&app))
}

#[tauri::command]
#[specta::specta]
pub fn get_default_settings() -> Result<AppSettings, String> {
    Ok(crate::settings::get_default_settings())
}

#[tauri::command]
#[specta::specta]
pub fn get_log_dir_path(app: AppHandle) -> Result<String, String> {
    let log_dir = crate::portable::app_log_dir(&app)
        .map_err(|e| format!("Failed to get log directory: {}", e))?;

    Ok(log_dir.to_string_lossy().to_string())
}

#[specta::specta]
#[tauri::command]
pub fn set_log_level(app: AppHandle, level: LogLevel) -> Result<(), String> {
    let tauri_log_level: tauri_plugin_log::LogLevel = level.into();
    let log_level: log::Level = tauri_log_level.into();
    // Update the file log level atomic so the filter picks up the new level
    crate::FILE_LOG_LEVEL.store(
        log_level.to_level_filter() as u8,
        std::sync::atomic::Ordering::Relaxed,
    );

    let mut settings = get_settings(&app);
    settings.log_level = level;
    write_settings(&app, settings);

    Ok(())
}

#[specta::specta]
#[tauri::command]
pub fn open_recordings_folder(app: AppHandle) -> Result<(), String> {
    let app_data_dir = crate::portable::app_data_dir(&app)
        .map_err(|e| format!("Failed to get app data directory: {}", e))?;

    let recordings_dir = app_data_dir.join("recordings");

    let path = recordings_dir.to_string_lossy().as_ref().to_string();
    app.opener()
        .open_path(path, None::<String>)
        .map_err(|e| format!("Failed to open recordings folder: {}", e))?;

    Ok(())
}

#[specta::specta]
#[tauri::command]
pub fn open_log_dir(app: AppHandle) -> Result<(), String> {
    let log_dir = crate::portable::app_log_dir(&app)
        .map_err(|e| format!("Failed to get log directory: {}", e))?;

    let path = log_dir.to_string_lossy().as_ref().to_string();
    app.opener()
        .open_path(path, None::<String>)
        .map_err(|e| format!("Failed to open log directory: {}", e))?;

    Ok(())
}

#[specta::specta]
#[tauri::command]
pub fn open_app_data_dir(app: AppHandle) -> Result<(), String> {
    let app_data_dir = crate::portable::app_data_dir(&app)
        .map_err(|e| format!("Failed to get app data directory: {}", e))?;

    let path = app_data_dir.to_string_lossy().as_ref().to_string();
    app.opener()
        .open_path(path, None::<String>)
        .map_err(|e| format!("Failed to open app data directory: {}", e))?;

    Ok(())
}

/// Check if Apple Intelligence is available on this device.
/// Called by the frontend when the user selects Apple Intelligence provider.
#[specta::specta]
#[tauri::command]
pub fn check_apple_intelligence_available() -> bool {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        crate::apple_intelligence::check_apple_intelligence_availability()
    }
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    {
        false
    }
}

/// Try to initialize Enigo (keyboard/mouse simulation).
/// On macOS, this will return an error if accessibility permissions are not granted.
#[specta::specta]
#[tauri::command]
pub fn initialize_enigo(app: AppHandle) -> Result<(), String> {
    use crate::input::EnigoState;

    // Check if already initialized
    if app.try_state::<EnigoState>().is_some() {
        log::debug!("Enigo already initialized");
        return Ok(());
    }

    // Try to initialize
    match EnigoState::new() {
        Ok(enigo_state) => {
            app.manage(enigo_state);
            log::info!("Enigo initialized successfully after permission grant");
            Ok(())
        }
        Err(e) => {
            if cfg!(target_os = "macos") {
                log::warn!(
                    "Failed to initialize Enigo: {} (accessibility permissions may not be granted)",
                    e
                );
            } else {
                log::warn!("Failed to initialize Enigo: {}", e);
            }
            Err(format!("Failed to initialize input system: {}", e))
        }
    }
}

/// Marker state to track if shortcuts have been initialized.
pub struct ShortcutsInitialized;

/// Initialize keyboard shortcuts.
/// On macOS, this should be called after accessibility permissions are granted.
/// This is idempotent - calling it multiple times is safe.
#[specta::specta]
#[tauri::command]
pub fn initialize_shortcuts(app: AppHandle) -> Result<(), String> {
    // Check if already initialized
    if app.try_state::<ShortcutsInitialized>().is_some() {
        log::debug!("Shortcuts already initialized");
        return Ok(());
    }

    // Initialize shortcuts
    crate::shortcut::init_shortcuts(&app);

    // Mark as initialized
    app.manage(ShortcutsInitialized);

    log::info!("Shortcuts initialized successfully");
    Ok(())
}
