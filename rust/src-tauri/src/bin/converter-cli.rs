//! Converter CLI - A command-line interface for media downloading and conversion.
//!
//! Usage examples:
//!   converter-cli download "https://youtube.com/..." --format 1080p --output ./downloads
//!   converter-cli detect "https://youtube.com/..."
//!   converter-cli list-formats "https://youtube.com/..."

use std::io::Write;

use anyhow::{anyhow, Result};
use clap::{Parser, Subcommand};
use converter_lib::{operations, settings, system_specs};
use std::path::PathBuf;

/// Media Downloader - Download, convert, and transcode media files
#[derive(Parser, Debug)]
#[command(name = "converter")]
#[command(author, version, about, long_about = None)]
#[command(propagate_version = true)]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    /// Output directory for downloaded/converted files (overrides settings)
    #[arg(short, long, value_name = "DIR")]
    output: Option<PathBuf>,

    /// Use GPU acceleration if available
    #[arg(long)]
    no_gpu: bool,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Download media from a URL
    Download {
        /// URL to download from (YouTube, TikTok, etc.)
        #[arg(value_name = "URL")]
        url: String,

        /// Download format: "bestvideo", "bestaudio", or specific quality (e.g., "1080p", "720p") or itag (e.g., 137, 140)
        #[arg(short, long, default_value = "bestvideo")]
        format: String,

        /// Output file path (default: uses settings directory)
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,
    },

    /// Convert or transcode a media file
    Convert {
        /// Input file path
        #[arg(value_name = "INPUT")]
        input: PathBuf,

        /// Output format (mp4, mkv, webm, etc.)
        #[arg(short, long)]
        output_format: Option<String>,

        /// Quality setting (1-100)
        #[arg(short, long, default_value = "80")]
        quality: u8,

        /// Output file path (default: uses settings directory with new extension)
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,
    },

    /// Detect media information from a URL
    Detect {
        /// URL to analyze
        #[arg(value_name = "URL")]
        url: String,
    },

    /// List available formats for a URL
    ListFormats {
        /// URL to analyze
        #[arg(value_name = "URL")]
        url: String,
    },

    /// Show current settings
    Settings,

    /// Set a configuration value
    Set {
        /// Setting name (download_dir, output_dir, preferred_encoder, selected_gpu)
        #[arg(value_name = "KEY")]
        key: String,

        /// Setting value
        #[arg(value_name = "VALUE")]
        value: String,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    // Load settings
    let settings = settings::load_settings().map_err(|e| anyhow!("{}", e))?;

    let gpu_enabled = !cli.no_gpu;

    match cli.command {
        Commands::Download { url, format, output } => {
            handle_download(&url, &format, output, gpu_enabled).await?
        }
        Commands::Convert {
            input,
            output_format,
            quality,
            output,
        } => {
            handle_convert(&input, output_format, quality, output, gpu_enabled).await?
        }
        Commands::Detect { url } => {
            handle_detect(&url).await?
        }
        Commands::ListFormats { url } => {
            handle_list_formats(&url).await?
        }
        Commands::Settings => {
            handle_settings(&settings)?;
        }
        Commands::Set { key, value } => {
            handle_set(&key, &value).await?
        }
    }

    Ok(())
}

async fn handle_download(url: &str, format: &str, output: Option<PathBuf>, _gpu_enabled: bool) -> Result<()> {
    println!("Downloading from: {}", url);
    println!("Format: {}", format);

    // Validate URL
    if !url.starts_with("http://") && !url.starts_with("https://") {
        anyhow::bail!("Invalid URL: must start with http:// or https://");
    }

    // Auto-generate ID from URL path
    let job_id = url::Url::parse(url)
        .ok()
        .and_then(|u| u.path_segments().map(|seg| seg.into_iter().last().map(|s| s.to_string())))
        .flatten()
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs().to_string())
                .unwrap_or_else(|_| "download".to_string())
        });

    let output_dir = output.unwrap_or_else(|| {
        settings::load_settings()
            .map(|s| PathBuf::from(&s.download_dir))
            .unwrap_or_else(|_| PathBuf::from("."))
    });

    println!("Output directory: {}", output_dir.display());

    // First detect URL info
    let response = converter_lib::media_engine::detect_url_info(url)
        .await
        .map_err(|e| anyhow!("{}", e))?;

    println!("\nTitle: {}", response.title);
    println!("Duration: {:?}", response.duration);

    // Find matching format
    let format_entry = response.formats.iter().find(|f| {
        if format == "bestaudio" || format == "best_video" {
            true
        } else if format.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
            f.value == format
        } else {
            // Match by resolution
            f.label.contains(format)
        }
    });

    if let Some(fmt) = format_entry {
        println!("Selected format: {}", fmt.label);
        println!("Description: {}", fmt.desc);

        let out_path = output_dir.join(format!("{}.mp4", job_id));
        println!("Saving to: {}", out_path.display());
        
        // Run download using yt-dlp directly
        let yt = ytdown::Ytdown::builder().build()
            .map_err(|e| anyhow::anyhow!("Failed to initialize downloader: {}", e))?;
        let media_info = yt.resolve(url).await
            .map_err(|e| anyhow::anyhow!("Failed to resolve URL: {}", e))?;

        if let ytdown::MediaInfo::Single(video) = media_info {
            // Find matching format by itag
            let target_fmt = video.formats.iter().find(|f| {
                f.itag.map(|i| i.to_string() == format).unwrap_or(false)
            }).or_else(|| {
                video.formats.first()
            });

            if let Some(target_fmt) = target_fmt {
                std::fs::create_dir_all(&output_dir)
                    .map_err(|e| anyhow::anyhow!("Failed to create output directory: {}", e))?;
                
                yt.download(target_fmt, &out_path).await
                    .map_err(|e| anyhow::anyhow!("Download failed: {}", e))?;
                
                println!("Download completed!");
            } else {
                anyhow::bail!("No format found matching: {}", format);
            }
        } else {
            anyhow::bail!("Unsupported media type for download");
        }
    } else {
        println!("\nAvailable formats:");
        for f in &response.formats {
            println!("  [{}] {}", f.value, f.label);
        }
        anyhow::bail!("No matching format found for: {}", format);
    }

    Ok(())
}

async fn handle_convert(
    input: &PathBuf,
    output_format: Option<String>,
    quality: u8,
    output: Option<PathBuf>,
    _gpu_enabled: bool,
) -> Result<()> {
    println!("Converting: {}", input.display());

    if !input.exists() {
        anyhow::bail!("Input file does not exist: {}", input.display());
    }

    let output_path = if let Some(ref out) = output {
        out.clone()
    } else {
        let ext = output_format.as_deref().unwrap_or("mp4");
        input.with_extension(ext)
    };

    println!("Output: {} (quality: {})", output_path.display(), quality);

    // Use the operations system
    let ops = operations::Operations::from_limits(&system_specs::compute_concurrency());
    let operation = ops.begin(operations::OpType::Convert, "cli".to_string()).await
        .map_err(|e| anyhow!("{}", e))?;
    operation.wait_until_resumed().await
        .map_err(|e| anyhow!("{}", e))?;

    // Build conversion path using ffmpeg directly
    let ffmpeg_path = converter_lib::paths::ffmpeg();
    
    let crf = 23 + (100 - quality) / 5;
    
    let mut cmd = tokio::process::Command::new(ffmpeg_path);
    cmd.arg("-i").arg(input);
    cmd.args(["-crf", &crf.to_string()]);
    
    if let Some(format) = output_format {
        let encoder = match format.as_str() {
            "mp4" => "libx264",
            "mkv" => "libx264",
            "webm" => "libvpx-vp9",
            "mov" => "libx264",
            "avi" => "mpeg4",
            _ => "libx264",
        };
        cmd.args(["-c:v", encoder]);
    }

    cmd.arg(&output_path);

    let status = cmd.status().await
        .map_err(|e| anyhow::anyhow!("Failed to execute ffmpeg: {}", e))?;

    if status.success() {
        println!("Conversion completed!");
    } else {
        anyhow::bail!("Conversion failed with exit code: {:?}", status.code());
    }

    Ok(())
}

async fn handle_detect(url: &str) -> Result<()> {
    println!("Detecting: {}", url);

    let response = converter_lib::media_engine::detect_url_info(url)
        .await
        .map_err(|e| anyhow!("{}", e))?;

    println!("\nTitle: {}", response.title);
    println!("Duration: {:?}", response.duration);
    println!("Uploader: {:?}", response.thumbnail);
    println!("\nFormats available: {}", response.formats.len());

    for (i, f) in response.formats.iter().enumerate() {
        let size = f.filesize.map(format_file_size).unwrap_or_else(|| "Unknown".into());
        println!(
            "  {} [itag {}] {} - {}",
            i + 1,
            f.value,
            f.label,
            size
        );
    }

    Ok(())
}

async fn handle_list_formats(url: &str) -> Result<()> {
    print!("Analyzing: {} ...", url);
    let _ = std::io::stdout().flush();

    let response = converter_lib::media_engine::detect_url_info(url)
        .await
        .map_err(|e| anyhow!("{}", e))?;

    println!("\n\nTitle: {}", response.title);
    println!("Duration: {:?}", response.duration);
    println!("\nAvailable formats:\n");

    println!(
        "{:<8} {:<18} {:<12} {:<10} {:<10}",
        "ITAG", "Label", "Resolution", "Codec", "Type"
    );
    println!("{}", "-".repeat(55));

    for f in &response.formats {
        let itag = f.value.clone();
        let label = if f.label.contains("audio") || f.desc.contains("audio") {
            "Audio only".to_string()
        } else if f.label.contains("video") {
            "Video only".to_string()
        } else {
            "Progressive".to_string()
        };

        let resolution = f.label.split_whitespace().next().unwrap_or("Unknown").to_string();
        let codec = f.label.split_whitespace().nth(1).unwrap_or("Unknown").to_string();

        println!(
            "{:<8} {:<18} {:<12} {:<10} {:<10}",
            itag,
            f.label,
            resolution,
            codec,
            label
        );
    }

    Ok(())
}

fn format_file_size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;

    if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.2} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.2} KB", bytes as f64 / KB as f64)
    } else {
        format!("{} B", bytes)
    }
}

fn handle_settings(settings: &settings::AppSettings) -> Result<()> {
    println!("Converter Settings:");
    println!("  Download directory: {}", settings.download_dir);
    println!("  Output directory: {}", settings.output_dir);
    println!("  GPU enabled: {}", settings.use_gpu);
    println!("  Preferred encoder: {}", settings.preferred_encoder);
    println!("  Auto-detect GPU: {}", settings.auto_detect_gpu);
    println!("  Selected GPU: {}", settings.selected_gpu);
    Ok(())
}

async fn handle_set(key: &str, value: &str) -> Result<()> {
    let mut settings = settings::load_settings().map_err(|e| anyhow!("{}", e))?;

    match key {
        "download_dir" => settings.download_dir = value.to_string(),
        "output_dir" => settings.output_dir = value.to_string(),
        "preferred_encoder" => settings.preferred_encoder = value.to_string(),
        "selected_gpu" => settings.selected_gpu = value.to_string(),
        "use_gpu" => settings.use_gpu = value.parse().unwrap_or(true),
        "auto_detect_gpu" => settings.auto_detect_gpu = value.parse().unwrap_or(true),
        _ => {
            anyhow::bail!(
                "Unknown setting: {}. Valid options: download_dir, output_dir, preferred_encoder, selected_gpu, use_gpu, auto_detect_gpu",
                key
            );
        }
    }

    settings::save_settings(&settings).map_err(|e| anyhow!("{}", e))?;
    println!("Setting {} = {}", key, value);
    Ok(())
}