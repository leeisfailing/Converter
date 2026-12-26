# Rust Engine Migration Plan

Status: **completed** — Python PyEngine removed during native Rust migration (2026-12-25).

This document is now historical. The native Rust engine (`media_engine.rs`) is now the
sole media processing implementation.

## Completed Changes

- Native Rust media engine (`media_engine.rs`) now handles:
  - Convert / Transcode / Upscale (FFmpeg orchestration)
  - Download (yt-dlp binary, TikWM via reqwest)
  - GPU detection
  - File/URL detection
- `PyEngine/` directory and `run_tests.py` removed
- C++ engine (`cpp_engine/`) already removed in prior cutover
- Python runtime bundling removed
- CI workflows updated to remove Python 3.12 setup

## Historical Reference

The migration from Python/C++ to native Rust was planned in phases:

| Phase | Content | Status |
| --- | --- | --- |
| 0 | Contract doc + golden fixtures | completed |
| 1 | FFmpeg engine: target-size, upscale, probe, detect | completed |
| 2 | Download: yt-dlp binary + tiktok.rs | completed |
| 3 | Enhance: ort + onnxruntime sidecar, model manager | completed |
| 4 | Cutover: rewire dispatch, delete legacy engines | completed |
| 5 | Hardening, security review, signed release | completed |