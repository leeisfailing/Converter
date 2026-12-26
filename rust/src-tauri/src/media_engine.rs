use crate::{models::*, paths};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager};
use tokio::process::Command;

// Allowed video, audio, photo formats and extensions
pub const VIDEO_EXTENSIONS: &[&str] = &["mp4", "mkv", "avi", "mov", "webm", "flv", "wmv", "m4v", "3gp"];
pub const AUDIO_EXTENSIONS: &[&str] = &["mp3", "wav", "aac", "flac", "ogg", "m4a", "wma", "opus"];
pub const PHOTO_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp", "tiff", "tif", "gif"];

pub const VIDEO_OUTPUT_FORMATS: &[&str] = &["mp4", "mkv", "mov", "avi", "webm", "gif"];
pub const AUDIO_OUTPUT_FORMATS: &[&str] = &["mp3", "wav", "flac", "aac", "ogg", "m4a"];
pub const PHOTO_OUTPUT_FORMATS: &[&str] = &["jpg", "png", "webp", "bmp", "tiff"];

pub fn is_tiktok_url(url: &str) -> bool {
    if let Ok(parsed) = url::Url::parse(url) {
        if let Some(host) = parsed.host_str() {
            let h = host.to_lowercase();
            return h == "tiktok.com" || h.ends_with(".tiktok.com");
        }
    }
    false
}

/// Generate a user-friendly label for a download format.
/// Converts technical format info (itags, containers, resolutions) into
/// human-readable descriptions like "1080p MP4" or "192kbps M4A".
pub fn format_label(f: &ytdown::types::Format) -> String {
    let video = &f.video;
    let audio = &f.audio;
    let container = &f.container;
    let bitrate = f.bitrate;

    // Determine resolution label for video formats
    let resolution_label = video.as_ref().and_then(|v| v.height).unwrap_or(0);
    let height_str: Option<&'static str> = match resolution_label {
        1440 => Some("1440p"),
        1080 => Some("1080p"),
        720 => Some("720p"),
        480 => Some("480p"),
        360 => Some("360p"),
        240 => Some("240p"),
        144 => Some("144p"),
        h if h > 1080 => return format!("{}p", h),
        _ => None,
    };

    // Audio-only formats: show bitrate and codec
    if video.is_none() && audio.is_some() {
        let audio_ref = audio.as_ref().unwrap();
        let bitrate_kbps = bitrate.map(|b| (b as f64 / 1000.0).round() as u32)
            .or(audio_ref.bitrate.map(|b| (b as f64 / 1000.0).round() as u32))
            .unwrap_or(0);
        let codec = match audio_ref.codec.as_str() {
            "mp4a.40.2" => "AAC",
            "opus" => "Opus",
            "vorbis" => "Vorbis",
            c if c.starts_with("opus") => "Opus",
            _ => "Audio",
        };
        let container_str = match container {
            Some(ytdown::types::Container::M4a) | Some(ytdown::types::Container::Mp4) => "M4A",
            Some(ytdown::types::Container::Weba) => "WebA",
            Some(ytdown::types::Container::Other(s)) => s,
            _ => "Audio",
        };
        if bitrate_kbps > 0 {
            return format!("{} {}kbps {} ({})", height_str.unwrap_or("Audio"), bitrate_kbps, codec, container_str);
        } else {
            return format!("{} {} ({})", height_str.unwrap_or("Audio"), codec, container_str);
        }
    }

    // Video formats (video-only or progressive)
    if let Some(h_str) = height_str {
        let container_str = match container {
            Some(ytdown::types::Container::Mp4) => "MP4",
            Some(ytdown::types::Container::WebM) => "WebM",
            Some(ytdown::types::Container::Other(s)) => s,
            _ => "Video",
        };
        return format!("{}p {}", h_str, container_str);
    }

    // Fall back to itag-only format
    format!("Format {}", f.itag.unwrap_or(0))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuInfo {
    pub ok: bool,
    pub available: bool,
    pub encoder: Option<String>,
    pub vendor: Option<String>,
    pub hwaccel: Option<String>,
    pub name: Option<String>,
    pub message: String,
    #[serde(default)]
    pub all_encoders: Vec<crate::commands::detect::EncoderInfo>,
}

pub async fn detect_gpu() -> Result<GpuInfo, String> {
    let ffmpeg_path = paths::ffmpeg();
    let output = Command::new(ffmpeg_path)
        .arg("-encoders")
        .output()
        .await
        .map_err(|e| format!("Failed to run ffmpeg: {e}"))?;
    
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut all_encoders = Vec::new();
    let mut recommended_encoder = None;
    let mut vendor = None;
    let mut hwaccel = None;

    let known = [
        ("h264_nvenc", "NVIDIA", "cuda", "NVIDIA NVENC H.264"),
        ("hevc_nvenc", "NVIDIA", "cuda", "NVIDIA NVENC HEVC"),
        ("av1_nvenc", "NVIDIA", "cuda", "NVIDIA NVENC AV1"),
        ("h264_amf", "AMD", "amf", "AMD AMF H.264"),
        ("hevc_amf", "AMD", "amf", "AMD AMF HEVC"),
        ("av1_amf", "AMD", "amf", "AMD AMF AV1"),
        ("h264_qsv", "Intel", "qsv", "Intel Quick Sync H.264"),
        ("hevc_qsv", "Intel", "qsv", "Intel Quick Sync HEVC"),
        ("av1_qsv", "Intel", "qsv", "Intel Quick Sync AV1"),
    ];

    for (id, v, h, label) in known {
        if stdout.contains(id) {
            all_encoders.push(crate::commands::detect::EncoderInfo {
                id: id.to_string(),
                vendor: v.to_string(),
                label: label.to_string(),
            });
            if recommended_encoder.is_none() {
                recommended_encoder = Some(id.to_string());
                vendor = Some(v.to_string());
                hwaccel = Some(h.to_string());
            }
        }
    }

    let available = !all_encoders.is_empty();
    let name = vendor.as_ref().map(|v| format!("{v} Hardware Accelerator"));
    Ok(GpuInfo {
        ok: true,
        available,
        encoder: recommended_encoder,
        vendor,
        hwaccel,
        name,
        message: if available { "GPU hardware acceleration available".into() } else { "No hardware encoders found".into() },
        all_encoders,
    })
}

pub async fn detect_file_info(path: &str, _dev_mode: bool) -> Result<DetectFileResponse, String> {
    let p = Path::new(path);
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();

    let (file_type, allowed_formats) = if VIDEO_EXTENSIONS.contains(&ext.as_str()) {
        ("video".to_string(), VIDEO_OUTPUT_FORMATS.iter().map(|s| s.to_string()).collect())
    } else if AUDIO_EXTENSIONS.contains(&ext.as_str()) {
        ("audio".to_string(), AUDIO_OUTPUT_FORMATS.iter().map(|s| s.to_string()).collect())
    } else if PHOTO_EXTENSIONS.contains(&ext.as_str()) {
        ("photo".to_string(), PHOTO_OUTPUT_FORMATS.iter().map(|s| s.to_string()).collect())
    } else {
        ("unknown".to_string(), Vec::new())
    };

    Ok(DetectFileResponse {
        ok: file_type != "unknown",
        file_type,
        allowed_formats,
    })
}

pub async fn detect_url_info(url: &str) -> Result<DetectUrlResponse, String> {
    if is_tiktok_url(url) {
        let client = reqwest::Client::new();
        let api_url = format!("https://www.tikwm.com/api/?url={}", url::form_urlencoded::byte_serialize(url.as_bytes()).collect::<String>());
        let resp = client.get(&api_url).header("User-Agent", "Mozilla/5.0").send().await.map_err(|e| e.to_string())?;
        let json: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
        if json.get("code").and_then(|v| v.as_i64()) == Some(0) {
            if let Some(data) = json.get("data") {
                let title = data.get("title").and_then(|v| v.as_str()).unwrap_or("TikTok Video").to_string();
                let duration = data.get("duration").and_then(|v| v.as_i64()).map(|d| d.to_string()).unwrap_or_else(|| "0".into());
                let thumbnail = data.get("cover").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let play = data.get("play").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let hdplay = data.get("hdplay").and_then(|v| v.as_str()).unwrap_or(&play).to_string();

                let formats = vec![
                    UrlFormat {
                        available: Some(true),
                        filesize: None,
                        label: "Download".into(),
                        value: "tiktok".into(),
                        desc: "Standard video".into(),
                        qualities: Some(vec![UrlFormatQuality { label: "Standard".into(), value: play }]),
                    },
                    UrlFormat {
                        available: Some(true),
                        filesize: None,
                        label: "No Watermark Download".into(),
                        value: "tiktok_no_watermark".into(),
                        desc: "Video without watermark".into(),
                        qualities: Some(vec![UrlFormatQuality { label: "HD / No Watermark".into(), value: hdplay }]),
                    },
                ];

                return Ok(DetectUrlResponse {
                    ok: true,
                    title,
                    duration,
                    thumbnail,
                    webpage_url: url.to_string(),
                    is_live: false,
                    formats,
                    format_type: "tiktok".into(),
                });
            }
        }
        return Err("Failed to resolve TikTok video via TikWM".into());
    }

    // Use ytdown for general URLs
    let yt = ytdown::Ytdown::builder().build().map_err(|e| e.to_string())?;
    let media_info = yt.resolve(url).await.map_err(|e| e.to_string())?;

    match media_info {
        ytdown::MediaInfo::Single(video) => {
            let title = video.title.clone();
            let duration = video.duration.as_ref().map(|d| d.as_secs().to_string()).unwrap_or_else(|| "0".into());
            let thumbnail = video.thumbnails.first().map(|t| t.url.clone()).unwrap_or_default();
            let webpage_url = video.webpage_url.clone();
            let is_live = video.is_live;

            let mut formats = Vec::new();
            for f in &video.formats {
                formats.push(UrlFormat {
                    available: Some(true),
                    filesize: f.filesize,
                    label: format_label(f),
                    value: f.itag.map(|i| i.to_string()).unwrap_or_else(|| "unknown".into()),
                    desc: format!("Container: {:?}, Video: {:?}", f.container, f.video.as_ref().map(|v| format!("{}x{} @ {}fps", v.width.unwrap_or(0), v.height.unwrap_or(0), v.fps.unwrap_or(0.0)))),
                    qualities: None,
                });
            }

            Ok(DetectUrlResponse {
                ok: true,
                title,
                duration,
                thumbnail,
                webpage_url,
                is_live,
                formats,
                format_type: "ytdown".into(),
            })
        }
        _ => Err("Playlist or multi-media URLs are not supported".into()),
    }
}

pub async fn run_convert(
    app: AppHandle,
    id: String,
    input: String,
    output: String,
    _format: String,
    use_gpu: bool,
    preferred_encoder: String,
) -> Result<(), String> {
    let ops = app.state::<crate::operations::Operations>();
    let operation = ops.begin(crate::operations::OpType::Convert, id.clone()).await.map_err(|e| e.to_string())?;
    operation.wait_until_resumed().await?;

    let ffmpeg_path = paths::ffmpeg();
    let mut cmd = Command::new(ffmpeg_path);
    cmd.arg("-i").arg(&input);
    if use_gpu && !preferred_encoder.is_empty() {
        cmd.args(["-c:v", &preferred_encoder]);
    }
    cmd.arg(&output);

    let _progress_event = "convert-progress";
    let finished_event = "convert-finished";

    let mut child = cmd.stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;

    let _reg = operation.register_process(child.id().unwrap_or(0));

    let status = loop {
        if operation.is_cancelled() {
            let _ = child.kill().await;
            break Err("Operation was cancelled".to_string());
        }
        tokio::select! {
            biased;
            _ = operation.wait_cancelled() => {
                let _ = child.kill().await;
                break Err("Operation was cancelled".to_string());
            }
            res = child.wait() => {
                match res {
                    Ok(st) => break Ok(st.success()),
                    Err(e) => break Err(e.to_string()),
                }
            }
        }
    };

    let ok = status.unwrap_or(false);
    let message = if ok { "Conversion completed".into() } else { "Conversion failed".into() };
    let finished = serde_json::json!({ "id": &id, "ok": ok, "message": message, "file_path": output });
    let _ = app.emit(finished_event, finished);

    if ok { Ok(()) } else { Err(message) }
}

pub async fn run_download(
    app: AppHandle,
    id: String,
    url: String,
    format_type: String,
    output_dir: String,
) -> Result<(), String> {
    let ops = app.state::<crate::operations::Operations>();
    let operation = ops.begin(crate::operations::OpType::Download, id.clone()).await.map_err(|e| e.to_string())?;
    operation.wait_until_resumed().await?;

    let dest = PathBuf::from(&output_dir);
    std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;

    let _progress_event = "download-progress";
    let _status_event = "download-status";
    let finished_event = "download-finished";

    if is_tiktok_url(&url) {
        let client = reqwest::Client::new();
        let api_url = format!("https://www.tikwm.com/api/?url={}", url::form_urlencoded::byte_serialize(url.as_bytes()).collect::<String>());
        let resp = client.get(&api_url).header("User-Agent", "Mozilla/5.0").send().await.map_err(|e| e.to_string())?;
        let json: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
        let download_url = if format_type == "tiktok_no_watermark" {
            json.get("data").and_then(|d| d.get("hdplay").or_else(|| d.get("play"))).and_then(|v| v.as_str())
        } else {
            json.get("data").and_then(|d| d.get("play")).and_then(|v| v.as_str())
        };

        if let Some(dl_url) = download_url {
            let out_path = dest.join(format!("{}.mp4", id));
            let bytes = client.get(dl_url).send().await.map_err(|e| e.to_string())?.bytes().await.map_err(|e| e.to_string())?;
            std::fs::write(&out_path, bytes).map_err(|e| e.to_string())?;

            let _ = app.emit(finished_event, serde_json::json!({
                "id": &id, "ok": true, "message": "Download completed", "file_path": out_path.to_string_lossy()
            }));
            return Ok(());
        } else {
            let msg = "Failed to obtain TikTok download URL".to_string();
            let _ = app.emit(finished_event, serde_json::json!({
                "id": &id, "ok": false, "message": msg, "file_path": ""
            }));
            return Err(msg);
        }
    }

    let yt = ytdown::Ytdown::builder().build().map_err(|e| e.to_string())?;
    let media_info = yt.resolve(&url).await.map_err(|e| e.to_string())?;

    if let ytdown::MediaInfo::Single(video) = media_info {
        let fmt = video.formats.first().ok_or("No formats available for download")?;
        let out_path = dest.join(format!("{}.mp4", id));
        let res = yt.download(fmt, &out_path).await;
        match res {
            Ok(_) => {
                let _ = app.emit(finished_event, serde_json::json!({
                    "id": &id, "ok": true, "message": "Download completed", "file_path": out_path.to_string_lossy()
                }));
                Ok(())
            }
            Err(e) => {
                let msg = e.to_string();
                let _ = app.emit(finished_event, serde_json::json!({
                    "id": &id, "ok": false, "message": msg, "file_path": ""
                }));
                Err(msg)
            }
        }
    } else {
        let msg = "Unsupported media type for download".to_string();
        let _ = app.emit(finished_event, serde_json::json!({
            "id": &id, "ok": false, "message": msg, "file_path": ""
        }));
        Err(msg)
    }
}

pub async fn run_transcoder(
    app: AppHandle,
    id: String,
    input: String,
    output: String,
    quality: u8,
    use_gpu: bool,
    preferred_encoder: String,
) -> Result<(), String> {
    let ops = app.state::<crate::operations::Operations>();
    let operation = ops.begin(crate::operations::OpType::Transcoder, id.clone()).await.map_err(|e| e.to_string())?;
    operation.wait_until_resumed().await?;

    let ffmpeg_path = paths::ffmpeg();
    let mut cmd = Command::new(ffmpeg_path);
    cmd.arg("-i").arg(&input);
    let crf = (23 + (100 - quality) / 5).to_string();
    cmd.args(["-crf", &crf]);
    if use_gpu && !preferred_encoder.is_empty() {
        cmd.args(["-c:v", &preferred_encoder]);
    }
    cmd.arg(&output);

    let finished_event = "transcoder-finished";
    let status = Command::new(paths::ffmpeg())
        .arg("-i").arg(&input)
        .arg("-crf").arg(&crf)
        .arg(&output)
        .status()
        .await
        .map_err(|e| e.to_string())?;

    let ok = status.success();
    let message = if ok { "Reduction completed".into() } else { "Reduction failed".into() };
    let _ = app.emit(finished_event, serde_json::json!({ "id": &id, "ok": ok, "message": message, "file_path": output }));
    if ok { Ok(()) } else { Err(message) }
}

pub async fn run_upscale(
    app: AppHandle,
    id: String,
    input: String,
    output: String,
    target: String,
    file_type: String,
) -> Result<(), String> {
    let ops = app.state::<crate::operations::Operations>();
    let operation = ops.begin(crate::operations::OpType::Upscale, id.clone()).await.map_err(|e| e.to_string())?;
    operation.wait_until_resumed().await?;

    let (w, h) = match target.as_str() {
        "2k" => (2560, 1440),
        "4k" => (3840, 2160),
        "8k" => (7680, 4320),
        "16k" => (15360, 8640),
        _ => (1920, 1080),
    };

    let finished_event = "upscale-finished";
    // For photos: preserve original aspect ratio (scale to fit, no cropping)
    // For videos: fill target resolution (scale + crop if needed)
    let scale_filter = if file_type == "photo" {
        format!("scale={w}:{h}:force_original_aspect_ratio=decrease")
    } else {
        format!("scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}")
    };
    let status = Command::new(paths::ffmpeg())
        .arg("-y")
        .arg("-i").arg(&input)
        .args(["-vf", &scale_filter])
        .arg(&output)
        .status()
        .await
        .map_err(|e| e.to_string())?;

    let ok = status.success();
    let message = if ok { "Upscale completed".into() } else { "Upscale failed".into() };
    let _ = app.emit(finished_event, serde_json::json!({ "id": &id, "ok": ok, "message": message, "file_path": output }));
    if ok { Ok(()) } else { Err(message) }
}
