"""Convert command handler."""
import os
from pathlib import Path
from PyEngine.core.ipc import send_progress, send_finished
from PyEngine.core.security import validate_file_exists, validate_output_path, validate_string, validate_output_dir
from PyEngine.core.validation import (
    ValidationError,
    extract_input_output_paths,
    validate_encoder_selection,
)
from PyEngine.workers.converter import ConverterWorker
from PyEngine.formats.video import VIDEO_OUTPUT_FORMATS
from PyEngine.formats.audio import AUDIO_OUTPUT_FORMATS
from PyEngine.formats.photo import PHOTO_OUTPUT_FORMATS

ALLOWED_FORMATS = set(VIDEO_OUTPUT_FORMATS) | set(AUDIO_OUTPUT_FORMATS) | set(PHOTO_OUTPUT_FORMATS)

def handle_start_convert(cmd_args: dict):
    try:
        input_path, output_path = extract_input_output_paths(cmd_args, "input", "output")
        output_format = cmd_args["format"]
    except KeyError as e:
        send_finished(False, f"Missing required field: {e}", "")
        return None
    except ValidationError as e:
        send_finished(False, str(e), "")
        return None
    except ValueError as e:
        send_finished(False, str(e), "")
        return None

    if not isinstance(output_format, str) or not output_format.strip():
        send_finished(False, "format must be a non-empty string", "")
        return None
    output_format = output_format.lower().strip()
    if output_format not in ALLOWED_FORMATS:
        send_finished(False, f"Invalid format: {output_format}. Allowed: {', '.join(sorted(ALLOWED_FORMATS))}", "")
        return None

    dev_mode = cmd_args.get("dev_mode", False)
    if not isinstance(dev_mode, bool):
        send_finished(False, "dev_mode must be a boolean", "")
        return None
    use_gpu = cmd_args.get("use_gpu", False)
    if not isinstance(use_gpu, bool):
        send_finished(False, "use_gpu must be a boolean", "")
        return None

    try:
        use_gpu, preferred_encoder = validate_encoder_selection(
            use_gpu, cmd_args.get("preferred_encoder", ""), cmd_args.get("selected_gpu", ""), output_format
        )
    except ValidationError as e:
        send_finished(False, str(e), "")
        return None

    def on_progress(percent):
        send_progress(percent)

    def on_finished(ok, message, file_path):
        send_finished(ok, message, file_path)

    worker = ConverterWorker(
        input_path=input_path,
        output_path=output_path,
        output_format=output_format,
        dev_mode=dev_mode,
        use_gpu=use_gpu,
        preferred_encoder=preferred_encoder,
    )
    worker.on_progress = on_progress
    worker.on_finished = on_finished
    worker.start()
    return worker