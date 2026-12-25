"""Upscale command handler."""
import os
from pathlib import Path
from PyEngine.core.ipc import send_progress, send_finished
from PyEngine.core.security import validate_file_exists, validate_output_path, validate_string, validate_output_dir
from PyEngine.core.validation import (
    ValidationError,
    extract_input_output_paths,
    validate_with_output_dir,
)
from PyEngine.workers.upscaler import UpscalerWorker, UPSCALE_PRESETS

ALLOWED_TYPES = {"video", "photo"}

def handle_start_upscale(cmd_args: dict):
    try:
        input_path, output_path = extract_input_output_paths(cmd_args, "input", "output")
        target = cmd_args["target"]
        file_type = cmd_args["file_type"]
    except KeyError as e:
        send_finished(False, f"Missing required field: {e}", "")
        return None
    except ValidationError as e:
        send_finished(False, str(e), "")
        return None
    except ValueError as e:
        send_finished(False, str(e), "")
        return None

    if not isinstance(target, str) or target not in UPSCALE_PRESETS:
        send_finished(False, f"Invalid target: {target}. Must be one of: {', '.join(sorted(UPSCALE_PRESETS))}", "")
        return None
    if not isinstance(file_type, str) or not file_type.strip():
        send_finished(False, "file_type must be a non-empty string", "")
        return None
    file_type = file_type.lower().strip()
    if file_type not in ALLOWED_TYPES:
        send_finished(False, f"Invalid file_type: {file_type}. Allowed: {', '.join(sorted(ALLOWED_TYPES))}", "")
        return None

    try:
        input_path = validate_file_exists(input_path, "input")
        output_path = validate_output_path(output_path, "output")
        validate_string(file_type, "file_type", 32)
    except ValidationError as e:
        send_finished(False, str(e), "")
        return None
    except ValueError as e:
        send_finished(False, str(e), "")
        return None

    try:
        validate_with_output_dir(cmd_args, output_path)
    except ValidationError as e:
        send_finished(False, str(e), "")
        return None

    use_gpu = cmd_args.get("use_gpu", False)
    if not isinstance(use_gpu, bool):
        send_finished(False, "use_gpu must be a boolean", "")
        return None

    def on_progress(percent):
        send_progress(percent)

    def on_finished(ok, message, file_path):
        send_finished(ok, message, file_path)

    worker = UpscalerWorker(
        input_path=input_path,
        output_path=output_path,
        target=target,
        file_type=file_type,
        use_gpu=use_gpu,
    )
    worker.on_progress = on_progress
    worker.on_finished = on_finished
    worker.start()
    return worker