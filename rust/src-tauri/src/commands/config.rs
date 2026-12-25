use crate::models::*;
use crate::settings::AppSettings;
use crate::{settings, validation};

/// Validate GPU name/encoder identifier - alphanumeric with underscores and hyphens only
fn validate_gpu_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Ok(()); // Empty is allowed (use default)
    }
    for c in name.chars() {
        if !c.is_ascii_alphanumeric() && c != '_' && c != '-' {
            return Err(format!("Invalid GPU name: contains disallowed character '{}'", c));
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn get_settings() -> Result<AppSettingsResponse, String> {
    let s = tokio::task::spawn_blocking(settings::load_settings)
        .await
        .map_err(|e| format!("Task failed: {e}"))??;
    settings::ensure_default_dirs(&s)?;
    Ok(s.into())
}

#[tauri::command]
pub async fn save_settings(
    download_dir: String,
    output_dir: String,
    use_gpu: bool,
    preferred_encoder: String,
    auto_detect_gpu: Option<bool>,
    selected_gpu: Option<String>,
) -> Result<AppSettingsResponse, String> {
    validation::validate_output_dir(&download_dir)?;
    validation::validate_output_dir(&output_dir)?;
    // Validate GPU names to prevent command injection via encoder selection
    if let Some(ref gpu) = selected_gpu {
        validate_gpu_name(gpu)?;
    }
    if !preferred_encoder.is_empty() {
        validate_gpu_name(&preferred_encoder)?;
    }

    let s = AppSettings {
        download_dir,
        output_dir,
        use_gpu,
        preferred_encoder,
        auto_detect_gpu: auto_detect_gpu.unwrap_or(true),
        selected_gpu: selected_gpu.unwrap_or_default(),
    };
    let settings = s.clone();
    tokio::task::spawn_blocking(move || settings::save_settings(&settings))
        .await
        .map_err(|e| format!("Task failed: {e}"))??;
    settings::ensure_default_dirs(&s)?;
    Ok(s.into())
}

#[tauri::command]
pub async fn reset_settings() -> Result<AppSettingsResponse, String> {
    let s = tokio::task::spawn_blocking(settings::reset_settings)
        .await
        .map_err(|e| format!("Task failed: {e}"))??;
    Ok(s.into())
}

#[tauri::command]
pub async fn get_default_download_dir() -> Result<String, String> {
    Ok(settings::get_default_download_dir())
}

#[tauri::command]
pub async fn get_default_output_dir() -> Result<String, String> {
    Ok(settings::get_default_output_dir())
}
