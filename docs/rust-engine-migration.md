# Rust Engine Migration Plan

Status: **proposed** — reviewed against repository state on 2026-12-24 (branch `main`, commit `c73520c`).
Goal: rewrite the media engine in Rust as far as is practical; delete the C++ engine
(`cpp_engine`); keep the Python `PyEngine` for `start_download` and `start_enhance`;
keep the UI, Tauri command contract, and shipped sidecar binaries.

## 1. Scope

**In scope** — replace with Rust:

| Current component | Tech | Replaced by |
| --- | --- | --- |
| `PyEngine/` (~6.1k lines incl. tests) | Python | Rust modules in `src-tauri` + sidecars |
| `engine.rs` (Python launcher, JSON-lines IPC) | Rust glue | deleted |
| `cpp_engine.rs` (C++ launcher, JSON-lines IPC) | Rust glue | deleted |
| Python runtime bundling, `run_tests.py`, CMake/CTest CI | build infra | deleted |

The C++ engine (`cpp_engine/`) was deleted during cutover; only the
Python `PyEngine` remains for the download/enhance commands.

**Out of scope (stays as-is):**

- React/TypeScript UI (`rust/src`). The Tauri webview frontend is a first-class
  part of Tauri v2; rewriting it in an in-Rust GUI would be a regression. The
  UI keeps calling the same Tauri commands and events.
- FFmpeg/ffprobe sidecars (already shell-executed from Rust).
- yt-dlp as a **standalone binary** sidecar (see §4.3).
- ONNX Runtime native library (loaded by Rust via the `ort` crate, §4.4).
- `.onnx` Real-ESRGAN model files.

## 2. Verified current state (what dispatch does today)

- `commands/media.rs` dispatches per operation:
  - `start_convert` / `start_upscale` → C++ engine **if its binary exists**,
    else Python.
  - `start_transcoder` → C++ **only when `target_bytes == None`** and binary
    exists; target-size reduction always Python.
  - `start_download`, `start_enhance` → **Python only**.
- `commands/detect.rs` → `detect_gpu` via C++ (or Python fallback),
  `detect_file` / `detect_url` via Python.
- **A native Rust engine already exists and is partially live**:
  `media_engine.rs` (tokio + direct ffmpeg) exposes
  `probe_file`, `detect_gpus_native`, `start_convert_native`,
  `start_transcoder_native` (incl. a `target_bytes` branch), and the frontend
  (`tauri-commands.ts`) already calls the `*_native` variants for probe,
  GPU detection, convert, and transcode. This is the starting point — the
  migration *completes* it, it does not start from zero.
- `check_upscale` is already Rust (`system_specs.rs`).

## 3. Target architecture

```text
UI (React/TS, unchanged contract)
  ↕ Tauri commands + events (identical shapes, §6)
Rust app shell (src-tauri)
  ├─ media_engine.rs  → expanded: convert / transcode (incl. target-size) /
  │                    upscale / probe / detect_file / detect_url / detect_gpu
  ├─ engine/download/ ytdlp.rs (drives yt-dlp binary), tiktok.rs (TikWM via
  │                    reqwest), http_fallback.rs
  ├─ engine/enhance/  onnx session via `ort`, frame pipeline via ffmpeg,
  │                   tiling + blending, progress + cancellation
  ├─ model_manager.rs HF download of .onnx models, cache, SHA-256 verify
  └─ sidecars: ffmpeg, ffprobe, yt-dlp (pinned binary), onnxruntime (lib)
```

Design decision (confirmed): **in-process engine**. The JSON-lines IPC layer,
its protocol, and both launchers go away. Cancellation becomes plain tokio
task cancellation; progress flows through the existing Tauri event channel.
Trade-off: a native crash in ONNX Runtime would take down the app instead of
just the engine process. Mitigation: ONNX inference runs in a
`catch_unwind`-hostile but isolated module; onnxruntime itself is
segfault-stable in practice; if parity testing shows instability, ship the
enhancer as a small Rust sidecar binary instead (same code, different entry
point — structure `engine/enhance` as a lib with a bin target from day one).

## 4. Migration map (capability → Rust implementation)

### 4.1 Convert / Transcode / Upscale (FFmpeg orchestration)

Port from `cpp_engine/src/{converter,target_size,upscaler,reducer,
ffmpeg_worker,gpu}.cpp` + `PyEngine/workers/{converter,reducer,target_size,
upscaler,ffmpeg}.py` into `media_engine.rs` (existing):

- `start_upscale_native` (new command, mirrors `start_convert_native` shape).
- Target-size search: iterative re-encode loop with the GPU retry semantics
  from `target_size.cpp` **and** the recent `c73520c` "GPU target-size
  retries" fix — port both, verify against golden fixtures.
- Progress parsing, cancellation-safe cleanup, GPU encoder selection,
  concurrency (`DEFAULT_MAX_CONCURRENT`) — already present in `run_ffmpeg`.
- `detect_file` / `detect_url`: ffprobe sidecar (`Probe::probe` exists) +
  URL classification regexes ported from `PyEngine/formats/` and
  `handlers/url.py`.
- `detect_gpu`: `detect_gpus_native` exists — remove the C++ branch, keep the
  caching behavior from `commands/detect.rs` (transient failures must not be
  cached).

Validation: unit tests for every arg-builder; golden-file parity of ffmpeg
argument vectors vs. the C++ engine's output on a fixed probe fixture.

### 4.2 GPU detection

Already Rust. No work beyond removing the sidecar branch.

### 4.3 Download (URL → file)

- **yt-dlp**: bundle the official **standalone `yt-dlp` binary** (one per
  target: Windows x64 `.exe`, Linux glibc x86_64/aarch64) as a Tauri
  resource, pinned to a version constant; verify SHA-256 at install/first-run.
  Rust drives it via `--progress-template` (stdout parsing → existing
  progress events) and `--print json` for the result record.
  Port `PyEngine/core/ytdlp_options.py` (format selection, JS-enabled flags,
  cookie handling, subtitle/thumbnail options) into a Rust arg-builder module
  with unit tests. This is the one component that cannot itself be written in
  Rust (it is a Python codebase with hundreds of site extractors); shipping
  its official binary is the supported distribution mode and matches "Rust as
  far as practical".
- **TikTok (TikWM)**: port `PyEngine/core/tiktok.py` + `workers/tiktok.py` to
  `engine/download/tiktok.rs` with `reqwest` (new dependency). Keep the
  existing error messages contract ("TikTok service could not be reached…").
- **Generic HTTP fallback**: port the `urllib` fallback to `reqwest`.
- `use_browser_cookies` → `--cookies-from-browser` passthrough (validate
  browser name, whitelist chrome/firefox/edge).

### 4.4 Enhance (Real-ESRGAN ONNX)

- **Inference**: `ort` crate (onnxruntime FFI). New dependencies: `ort`,
  `image` (or `ndarray`+`image`), `sha2`. Bundle `onnxruntime` native lib
  (`onnxruntime.dll` / `libonnxruntime.so` + glibc) as a resource; `ort`
  loads it dynamically.
- **Model manager**: port `PyEngine/core/model_manager.py` (registry with
  pinned HF URLs, persistent cache dir, download with progress, SHA-256
  verify, session reuse) to `model_manager.rs` + `reqwest`.
- **Pipeline**: ffmpeg frame extraction (existing sidecar plumbing) →
  tile loop (default tile 256, range 64–512 already validated in
  `commands/media.rs`) → ORT session per tile → blend → re-encode via
  ffmpeg. Port progress semantics (frames processed / total) and
  cancellation from `PyEngine/workers/enhancer.py` (4-worker tile pool).
- **GPU execution providers**: phase this. CPU EP first (default).
  `use_gpu`/`selected_gpu` initially maps to provider selection among
  available EPs (DirectML on Windows, CUDA on Linux when present); fall
  back to CPU with a visible diagnostic event if the chosen EP is missing.
- **Parity gate**: same input + model + tile size → PSNR ≥ 42 dB vs. the
  Python enhancer's output (deterministic CPU EP, fixed model) before
  cutover.

### 4.5 Everything else

Settings, cache, validation, updater, concurrency, and system specs are
already Rust. No change.

## 5. Deletions (cutover)

- `PyEngine/` (incl. tests), `engine.rs`, `cpp_engine.rs`, `run_tests.py`.
  The C++ engine (`cpp_engine/`) was deleted in a prior cutover.
- Python runtime bundling: `scripts/bundle_runtime.py` (Python parts),
  `scripts/setup_linux.py` Python install,
  `rust/src-tauri/bin/python/`.
- Legacy Tauri commands: `start_convert`, `start_transcoder`,
  `start_upscale`, `start_download`, `start_enhance`, `detect_gpu`,
  `detect_file`, `detect_url` — replaced by their native equivalents;
  frontend `tauri-commands.ts` switches to the native names (no event-shape
  change).
- CI: drop Python 3.12 setup + `run_tests.py`/unittest stages and
  CMake/CTest stages from `linux.yml`/`ci.yml`; keep typecheck, Vitest,
  `cargo test`, build, release checks.
- Packaging: updater manifests now ship `ffmpeg`, `ffprobe`, `yt-dlp`,
  `onnxruntime` sidecars; Linux AppImage host-library check gains
  `libonnxruntime`/`libcudart` (optional) in `appimage-host-libraries.mjs`.

## 6. Contract freeze (per AGENTS.md: commands, events, settings are contracts)

Documented in `docs/engine-contract.md` during Phase 0:

- Exact Tauri command signatures + arg names (camelCase wire form) as seen
  from `rust/src/lib/tauri-commands.ts`.
- Exact event names and payload shapes consumed by `useQueue.ts` /
  `tauri-events.ts` (job progress, completion, error, cleanup).
- Settings keys and their types (GPU selection, themes, output folders).
- Error message strings the UI displays (keep stable where user-visible).

No silent contract changes at any point; the UI diff is limited to
swapping command names (same args, same events).

## 7. Phases (each ends green: typecheck + full test suites + cargo build)

| Phase | Content | Owner(s) | Est. |
| --- | --- | --- | --- |
| 0 | Contract doc + golden fixtures (probe files, event-stream captures from C++/Python runs) + green baseline | qa-engineer | 0.5–1 d |
| 1 | Complete FFmpeg engine: target-size search w/ GPU retry, `start_upscale_native`, `detect_file`/`detect_url`/`detect_gpu` native | backend-engineer | 3–5 d |
| 2 | Download: yt-dlp binary bundling + `ytdlp.rs`, `tiktok.rs` (reqwest), HTTP fallback | backend-engineer | 3–4 d |
| 3 | Enhance: `ort` + onnxruntime sidecar, model manager, tile pipeline, CPU EP; GPU EP mapping + fallback | backend-engineer | 5–8 d |
| 4 | Cutover: rewire dispatch + frontend names, delete §5 list, CI/packaging updates, updater manifest, AGENTS.md refresh | devops-engineer + backend | 2–3 d |
| 5 | Hardening: parity suite in CI, soak runs Windows+Linux, security review, code review, signed release | qa + security + code-reviewer | 3–5 d |

Parallelism: Phases 1 and 2 touch disjoint files (`media_engine.rs` vs.
`engine/download/*`) and can run in parallel after Phase 0. Phase 3 is
independent of 1–2 (own module + `model_manager.rs`) and can also run
in parallel. Phase 4 is strictly sequential after 1–3. No two agents edit
the same file at any point; `media_engine.rs` is backend-engineer's
exclusive artifact in Phase 1.

## 8. Risks and mitigations

| Risk | Likelihood | Mitigation |
| --- | --- | --- |
| ONNX numeric parity vs. Python path | Medium | Phase-3 gate: PSNR ≥ 42 dB on CPU EP with fixed model before cutover |
| onnxruntime native lib packaging (glibc vs. musl, .so path in AppImage) | Medium | Host-library CI check (§5); load-time fallback to clear error |
| GPU EP (DirectML/CUDA) missing on user machine | High (by design) | CPU fallback with diagnostic event; EP probing at detect time |
| yt-dlp binary breakage on new sites | Ongoing | Pinned version + SHA-256; upgrade via release channel; version surfaced in UI |
| Target-size retry semantics drift | Medium | Golden fixtures from both legacy engines in Phase 0; CI parity test |
| In-process ONNX crash takes down app | Low | Enhancer structured as lib+bin from day one; can be re-shipped as sidecar without code changes |
| AppImage size growth (onnxruntime + yt-dlp) | Medium | Expected; track in release review; optional model download already on-demand |

## 9. Effort and teaming

Total: ~2–3 engineer-weeks, one release cycle for cutover + one for
deletion/defaults.

- **backend-engineer** — Phases 1–3 (exclusive ownership:
  `media_engine.rs`, `engine/**`, `model_manager.rs`, `Cargo.toml` deps).
- **devops-engineer** — Phase 4 (CI, `scripts/`, packaging, updater
  manifests, `AGENTS.md`).
- **qa-engineer** — Phase 0 fixtures + parity suite; runs real suites after
  every phase.
- **security-reviewer** — Phase 5: sidecar argv construction (URLs into
  `--progress-template`/`--print`), yt-dlp binary supply chain, model
  download verification, path validation at every new boundary.
- **code-reviewer** — end of each phase, final before release.
- **frontend-engineer** — Phase 4 only: command-name swaps in
  `tauri-commands.ts` + queue wiring touch-ups (~small diff, disjoint from
  backend files).

## 10. Decisions (confirmed 2026-12-24)

1. **In-process engine** — no JSON-lines IPC; ONNX enhance module
   structured as lib + optional bin target so it can be re-shipped as a
   sidecar later without code changes.
2. **CPU-first ONNX** — CPU execution provider at cutover; GPU EP
   (DirectML/CUDA) mapped from the existing `use_gpu`/`selected_gpu`
   settings in the same phase, with automatic CPU fallback + diagnostic
   event when the EP is absent.
3. **Default now, delete next** — native engine ships as the default
   immediately behind the unchanged Tauri command names (UI cannot tell
   the difference; legacy command names keep working because their
   server-side handlers now execute the native engine). Legacy engines
   (`PyEngine/`, `cpp_engine/`, launchers, bundling) are deleted in the
   next release. No user-facing "engine" setting.
