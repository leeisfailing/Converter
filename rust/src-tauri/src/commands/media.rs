use crate::{media_engine, validation};
use tauri::{AppHandle, Emitter, Manager};

#[tauri::command]
pub async fn get_concurrency(app: AppHandle) -> Result<crate::operations::ConcurrencySnapshot, String> {
    let ops = app.state::<crate::operations::Operations>();
    Ok(ops.snapshot())
}

pub(crate) fn sidecar_encoder_selection(use_gpu: bool, preferred: String, selected: &str) -> (bool, String) {
    if use_gpu && !selected.is_empty() {
        (false, selected.to_owned())
    } else {
        (use_gpu, preferred)
    }
}

#[tauri::command]
pub async fn start_convert(
    app: AppHandle,
    id: String,
    input: String,
    output: String,
    format: String,
    _dev_mode: bool,
    use_gpu: bool,
    preferred_encoder: String,
    selected_gpu: Option<String>,
) -> Result<(), String> {
    validation::validate_file_exists(&input, "input")?;
    validation::validate_output_path(&output, "output")?;
    validation::validate_string(&format, "format", 64)?;

    let gpu_str = selected_gpu.unwrap_or_default();
    let (use_gpu, preferred_encoder) = sidecar_encoder_selection(use_gpu, preferred_encoder, &gpu_str);

    media_engine::run_convert(app, id, input, output, format, use_gpu, preferred_encoder).await
}

#[tauri::command]
pub async fn start_download(
    app: AppHandle,
    id: String,
    url: String,
    format_type: String,
    output_dir: String,
    _write_subtitles: Option<bool>,
    _write_thumbnail: Option<bool>,
    _use_browser_cookies: Option<bool>,
) -> Result<(), String> {
    validation::validate_url(&url)?;
    validation::validate_string(&format_type, "format_type", 64)?;
    validation::validate_output_dir(&output_dir)?;

    media_engine::run_download(app, id, url, format_type, output_dir).await
}

#[tauri::command]
pub async fn start_transcoder(
    app: AppHandle,
    id: String,
    input: String,
    output: String,
    quality: u8,
    target_bytes: Option<u64>,
    file_type: String,
    use_gpu: bool,
    preferred_encoder: String,
    selected_gpu: Option<String>,
) -> Result<(), String> {
    validation::validate_file_exists(&input, "input")?;
    validation::validate_output_path(&output, "output")?;
    if target_bytes.is_some_and(|size| size == 0 || size > 10_000_000_000) {
        return Err("Target size must be greater than zero and at most 10 GB".into());
    }
    if quality == 0 || quality > 100 {
        return Err("quality must be between 1 and 100".to_string());
    }
    if !matches!(file_type.as_str(), "video" | "photo" | "audio") {
        return Err("file_type must be one of: video, photo, audio".to_string());
    }

    let gpu_str = selected_gpu.unwrap_or_default();
    let (use_gpu, preferred_encoder) = sidecar_encoder_selection(use_gpu, preferred_encoder, &gpu_str);

    media_engine::run_transcoder(app, id, input, output, quality, use_gpu, preferred_encoder).await
}

#[tauri::command]
pub async fn start_upscale(
    app: AppHandle,
    id: String,
    input: String,
    output: String,
    target: String,
    file_type: String,
    _use_gpu: bool,
    _preferred_encoder: String,
    _selected_gpu: Option<String>,
) -> Result<(), String> {
    validation::validate_file_exists(&input, "input")?;
    validation::validate_output_path(&output, "output")?;
    if !matches!(target.as_str(), "2k" | "4k" | "8k" | "16k") {
        return Err("target must be one of: 2k, 4k, 8k, 16k".to_string());
    }
    if !matches!(file_type.as_str(), "video" | "photo") {
        return Err("file_type must be one of: video, photo".to_string());
    }

    media_engine::run_upscale(app, id, input, output, target, file_type).await
}

#[tauri::command]
pub async fn start_enhance(
    app: AppHandle,
    id: String,
    input: String,
    output: String,
    file_type: String,
    model: String,
    tile_size: u32,
    _use_gpu: bool,
    selected_gpu: Option<String>,
) -> Result<(), String> {
    validation::validate_file_exists(&input, "input")?;
    validation::validate_output_path(&output, "output")?;
    if !matches!(file_type.as_str(), "video" | "photo") {
        return Err("file_type must be one of: video, photo".to_string());
    }
    if tile_size == 0 || tile_size > 512 {
        return Err("tile_size must be between 64 and 512".to_string());
    }
    if !matches!(model.as_str(), "realesrgan-x4plus" | "realesrgan-x2plus" | "realesr-general-x4v3") {
        return Err("model must be one of: realesrgan-x4plus, realesrgan-x2plus, realesr-general-x4v3".to_string());
    }
    if let Some(ref gpu) = selected_gpu {
        validation::validate_gpu_name(gpu)?;
    }

    // Emit finished with error because ONNX enhance has been dropped
    let finished_event = "enhance-finished";
    let message = "AI Enhancement (ONNX/Real-ESRGAN) has been dropped in the pure-Rust version".to_string();
    let _ = app.emit(finished_event, serde_json::json!({
        "id": &id, "ok": false, "message": &message, "file_path": ""
    }));
    Err(message)
}

#[cfg(test)]
mod gpu_selection_tests {
    use super::sidecar_encoder_selection;

    #[test]
    fn manual_gpu_reaches_sidecar_as_explicit_encoder() {
        assert_eq!(sidecar_encoder_selection(true, String::new(), "h264_amf"), (false, "h264_amf".into()));
        assert_eq!(sidecar_encoder_selection(true, String::new(), ""), (true, String::new()));
        assert_eq!(sidecar_encoder_selection(false, String::new(), "h264_amf"), (false, String::new()));
    }
}
