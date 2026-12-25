"""Transcoder command handler."""
import os
from pathlib import Path
from PyEngine.core.ipc import send_progress, send_finished
from PyEngine.core.security import validate_file_exists, validate_output_path, validate_string, validate_output_dir
from PyEngine.core.validation import (
    ValidationError,
    extract_input_output_paths,
    validate_encoder_selection,
    validate_with_output_dir,
)
from PyEngine.workers.reducer import ReducerWorker

ALLOWED_TYPES = {"video", "photo", "audio"}

def handle_start_transcoder(cmd_args: dict):
    try:
        input_path, output_path = extract_input_output_paths(cmd_args, "input", "output")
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

    file_type = file_type.lower().strip()
    if file_type not in ALLOWED_TYPES:
        send_finished(False, f"Invalid file_type: {file_type}. Allowed: {', '.join(sorted(ALLOWED_TYPES))}", "")
        return None

    quality = cmd_args.get("quality", 50)
    if not isinstance(quality, int) or quality < 1 or quality > 100:
        send_finished(False, "quality must be an integer between 1 and 100", "")
        return None
    target_bytes = cmd_args.get("target_bytes")
    if target_bytes is not None and (type(target_bytes) is not int or not 0 < target_bytes <= 10_000_000_000):
        send_finished(False, "Target size must be greater than zero and at most 10 GB", "")
        return None

    use_gpu = cmd_args.get("use_gpu", False)
    if not isinstance(use_gpu, bool):
        send_finished(False, "use_gpu must be a boolean", "")
        return None

    try:
        use_gpu, preferred_encoder = validate_encoder_selection(
            use_gpu, cmd_args.get("preferred_encoder", ""), cmd_args.get("selected_gpu", ""), file_type
        )
    except ValidationError as e:
        send_finished(False, str(e), "")
        return None

    def on_progress(percent):
        send_progress(percent)

    def on_finished(ok, message, file_path):
        send_finished(ok, message, file_path)

    worker = ReducerWorker(
        input_path=input_path,
        output_path=output_path,
        quality=quality,
        file_type=file_type,
        target_bytes=target_bytes,
        use_gpu=use_gpu,
        preferred_encoder=preferred_encoder,
    )
    worker.on_progress = on_progress
    worker.on_finished = on_finished
    worker.start()
    return worker