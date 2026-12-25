# Engine Contract

This document defines the strict interface between the Tauri shell (Rust) and the media engines (Python/C++). Any change to this contract requires a coordinated update across the UI, Shell, and Engines.

---

## 1. Tauri Commands

All commands are called via `invoke` from the frontend. Arguments are serialized using serde's camelCase naming convention from TypeScript.

### Media Operations

| Command | Arguments | Return Type | Description |
| :--- | :--- | :--- | :--- |
| `get_concurrency` | `()` | `ConcurrencySnapshot` | Returns current job counts and limits. |
| `start_convert` | `id`, `input`, `output`, `format`, `devMode`, `useGpu`, `preferredEncoder`, `selectedGpu?` | `Result<void, string>` | Legacy: Starts conversion via Python or C++ sidecar. |
| `start_convert_native` | `id`, `input`, `output`, `format`, `devMode`, `useGpu`, `preferredEncoder`, `selectedGpu?` | `Result<void, string>` | Native Rust: Starts conversion via direct ffmpeg. |
| `start_download` | `id`, `url`, `outputDir`, `formatType`, `writeSubtitles?`, `writeThumbnail?`, `useBrowserCookies?` | `Result<void, string>` | Legacy: Starts download via yt-dlp. |
| `start_transcoder` | `id`, `input`, `output`, `quality`, `targetBytes?`, `fileType`, `useGpu`, `preferredEncoder`, `selectedGpu?` | `Result<void, string>` | Legacy: Starts quality-based transcoding. |
| `start_transcoder_native` | `id`, `input`, `output`, `quality`, `targetBytes?`, `fileType`, `useGpu`, `preferredEncoder`, `selectedGpu?` | `Result<void, string>` | Native: Starts transcoding with direct ffmpeg (fallbacks to legacy for target-bytes reduction). |
| `start_upscale` | `id`, `input`, `output`, `target`, `fileType`, `useGpu`, `preferredEncoder`, `selectedGpu?` | `Result<void, string>` | Legacy or Native: Starts upscaling via Real-ESRGAN + ffmpeg. |
| `start_enhance` | `id`, `input`, `output`, `fileType`, `model`, `tileSize`, `useGpu`, `selectedGpu?` | `Result<void, string>` | Legacy: Starts AI enhancement via Python Real-ESRGAN. |
| `cancel_operation` | `()` | `Result<void, string>` | Cancels the oldest active operation. |
| `cancel_operation_by_id` | `id` | `Result<void, string>` | Cancels a specific operation by ID. |
| `cancel_cpp_operation` | `()` | `Result<void, string>` | Cancels the oldest C++ operation (upscale/convert). |

### Detection & Info

| Command | Arguments | Return Type | Description |
| :--- | :--- | :--- | :--- |
| `detect_file` | `path`, `devMode` | `DetectFileResponse` | Validates if a file can be processed. |
| `detect_url` | `url` | `DetectUrlResponse` | Fetches available formats for a URL. |
| `detect_gpu` | `()` | `GpuInfo` | Probes for GPU availability (cached). |
| `detect_gpus_native` | `()` | `GpuCapability[]` | Lists all available hardware encoders. |
| `probe_file` | `input` | `ProbeInfo` | Returns media metadata (width, height, duration, codecs). |
| `get_cache_stats` | `()` | `CacheStats` | Returns GPU cache hit/miss statistics. |
| `get_persistent_cache_stats` | `()` | `PersistentCacheStats` | Returns file/encoder cache statistics. |
| `get_gpu_info` | `()` | `GpuInfoResponse` (legacy alias) | Same as `detect_gpu`. |

### Configuration

| Command | Arguments | Return Type | Description |
| :--- | :--- | :--- | :--- |
| `get_settings` | `()` | `AppSettingsResponse` | Loads current user settings. |
| `save_settings` | `downloadDir`, `outputDir`, `useGpu`, `preferredEncoder`, `autoDetectGpu?`, `selectedGpu?` | `AppSettingsResponse` | Persists user settings. |
| `reset_settings` | `()` | `AppSettingsResponse` | Restores default settings. |
| `get_default_download_dir` | `()` | `string` | Returns default download folder path. |
| `get_default_output_dir` | `()` | `string` | Returns default output folder path. |

### Cache Management

| Command | Arguments | Return Type | Description |
| :--- | :--- | :--- | :--- |
| `clear_cache` | `()` | `void` | Clears the in-memory GPU cache. |
| `clear_persistent_cache` | `()` | `void` | Clears the disk-based file/cache. |
| `get_cache_stats` | `()` | `CacheStats` | GPU cache hit/miss counts. |
| `get_persistent_cache_stats` | `()` | `PersistentCacheStats` | Persistent entry counts. |

### Update

| Command | Arguments | Return Type | Description |
| :--- | :--- | :--- | :--- |
| `get_update_distribution` | `()` | `DistributionKind` | Returns update channel (WindowsInstaller, LinuxAppimage, Unsupported). |

---

## 2. Types

### Request/Response Types

```typescript
// Settings
interface AppSettings {
  downloadDir: string;
  outputDir: string;
  useGpu: boolean;
  preferredEncoder: string;
  autoDetectGpu: boolean;
  selectedGpu: string;
}

// Settings response wraps settings
type AppSettingsResponse = AppSettings;

// Detection
interface DetectFileResponse {
  ok: boolean;
  fileType: string;
  allowedFormats: string[];
}

interface DetectUrlResponse {
  ok: boolean;
  title: string;
  duration: string;
  thumbnail: string;
  formats: UrlFormat[];
}

interface UrlFormat {
  available?: boolean;
  filesize?: number;
  label: string;
  value: string;
  desc: string;
  qualities?: UrlFormatQuality[];
}

interface UrlFormatQuality {
  label: string;
  value: string;
}

// GPU
interface GpuInfo {
  ok: boolean;
  available: boolean;
  encoder?: string;
  vendor?: string;
  hwaccel?: string;
  name?: string;
  message: string;
  allEncoders: GpuCapability[];
}

interface GpuCapability {
  encoder: string;
  vendor: string;
  hwaccel: string;
  label: string;
  works: boolean;
}

// Media probing
interface ProbeInfo {
  width: number | null;
  height: number | null;
  duration: number | null;
  vcodec: string | null;
  acodec: string | null;
  formatName: string | null;
  bitrate: number | null;
}

// Concurrency
interface ConcurrencySnapshot {
  download: number;
  convert: number;
  transcoder: number;
  upscale: number;
  activeDownload: number;
  activeConvert: number;
  activeTranscoder: number;
  activeUpscale: number;
}

// Cache
// Note: Rust `cache.rs` uses kebab-case: gpu_hits, gpu_misses, gpu_entries
interface CacheStats {
  gpuHits: number;
  gpuMisses: number;
  gpuEntries: number;
}

// Note: Rust `persistent_cache.rs` uses snake_case: total_entries, file_hits, etc.
interface PersistentCacheStats {
  totalEntries: number;
  fileHits: number;
  fileMisses: number;
  encoderHits: number;
  encoderMisses: number;
}

// Upscale capability
interface UpscaleCapability {
  canUpscale: boolean;
  target: string;
  requiredRamGb: number;
  availableRamGb: number;
  message: string;
}

// Distribution
type DistributionKind = "WindowsInstaller" | "LinuxAppimage" | "Unsupported";
```

---

## 3. Events

Events are emitted from the Rust shell to the frontend via `emit`. Event names are formed as `{prefix}-{type}` (e.g., `convert-progress`, `download-finished`).

### Event Payloads

All events include an `id` field matching the job ID.

| Event | Payload | Trigger |
| :--- | :--- | :--- |
| `{prefix}-progress` | `{ id: string, percent: number }` | Periodic progress during active operations. |
| `{prefix}-finished` | `{ id: string, ok: boolean, message: string, file_path: string }` | Emitted when a job terminates. |
| `download-status` | `{ id: string, percent: number, speed: number, eta: number, is_live: boolean, status: string }` | Download-specific detailed status (Python engine only). |

**Prefix values by operation:**
- `convert` — `start_convert*` and format conversion
- `download` — `start_download`
- `transcoder` — `start_transcoder*` / reduction
- `upscale` — `start_upscale*`
- `enhance` — `start_enhance*`

---

## 4. Settings Schema

The `AppSettings` object is serialized using `camelCase` in the frontend and `snake_case` in Rust file.

| Key | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `downloadDir` | `string` | `~/Documents/Converter/Downloads/` | Target folder for downloads. |
| `outputDir` | `string` | `~/Documents/Converter/Output/` | Target folder for processed files. |
| `useGpu` | `boolean` | `true` | Enable hardware acceleration. |
| `preferredEncoder` | `string` | `""` | Specific encoder to use when `useGpu` is false. |
| `autoDetectGpu` | `boolean` | `true` | Automatically select best GPU on startup. |
| `selectedGpu` | `string` | `""` | User-specified GPU or `"parallel"`. |

---

## 5. Validation & Error Strings

Input validation is performed at the Tauri command boundary.

### Path Validation
- `"{field}" exceeds maximum length of 2048`
- `"{field}" cannot be empty`
- `"{field}" contains invalid path traversal`

### URL Validation
- `URL exceeds maximum length of 2048`
- `URL cannot be empty`
- `URL contains invalid characters`
- `URL contains blocked hostname`

---

## 6. Ambiguities & Known Gaps (Phase 0)

1. **CacheStats Mismatch**: The TypeScript interface `CacheStats` uses `camelCase` (`gpuHits`, `gpuMisses`, `gpuEntries`), but the Rust `cache.rs` struct uses snake_case (`gpu_hits`, `gpu_misses`, `gpu_entries`). JSON serialization via serde's `#[serde(rename_all = "camelCase")]` handles the frontend ↔ Rust translation. The Python engine uses different keys (`total_entries`, `file_hits`, etc.) under `PersistentCacheStats`.

2. **Native Event Gaps**: The native `media_engine.rs::run_ffmpeg` emits only `{prefix}-progress` and `{prefix}-finished` events. There is no dedicated `status` event for conversion phase changes (e.g., "Analyzing", "Encoding"). The legacy Python engine provides `download_status` event for detailed download progress.

3. **GPU Selection Discrepancy**: 
   - `startConvert` (legacy) omits `selectedGpu` from its TypeScript interface but passes it through to the engine.
   - `startConvertNative` includes `selectedGpu` as an optional parameter.
   - `start_transcoder` legacy passes `selectedGpu` as optional but `start_transcoder_native` also passes it to the engine for GPU transcoding.

4. **Target-Size Reduction**: `start_transcoder_native` with `target_bytes` falls back to the legacy Python engine (see `media_engine.rs` line 916-917). The Rust native engine does not implement target-size estimation.

5. **Model Names**: Enhancement uses hardcoded model strings: `"realesrgan-x4plus"`, `"realesrgan-x2plus"`, `"realesr-general-x4v3"`.

---

## 7. File Format Support

### Input formats (convert/enhance/upscale detection)
- Video: `mp4`, `mkv`, `mov`, `avi`, `webm`, `flv`, `wmv`, `m4v`, `3gp`, `mpg`, `mpeg`, `vob`, `mts`, `mxf`, `ts`, `m2ts`, `mjpeg`, `gif`, `avi`, `avif`, `webp`
- Audio: `mp3`, `aac`, `m4a`, `wav`, `flac`, `ogg`, `opus`, `wma`
- Image: `jpg`, `jpeg`, `png`, `webp`, `bmp`, `tiff`, `tif`, `gif`

### Output formats
- Video: same as input plus `mp4`, `mkv`, `mov`, `avi`, `webm`, `wmv`, `flv`, `m4v`, `gif`
- Audio: `mp3`, `aac`, `m4a`, `wav`, `flac`, `ogg`, `opus`, `wma`
- Image: `jpg`, `jpeg`, `png`, `webp`, `bmp`, `tiff`, `tif`, `gif`, `avif`

---

## 8. Error Handling

Errors are returned as `Result<T, String>` from commands. The message string is displayed to the user. Common error patterns:
- Validation failures: descriptive error from `validation.rs`
- Process failures: ffmpeg exit code + stderr tail
- Cancellation: `"Operation was cancelled"`
- Missing GPU: GPU-specific guidance messages