"""AI enhancement command handler using Real-ESRGAN ONNX models."""
import os
from pathlib import Path
from PyEngine.core.ipc import send_progress, send_finished
from PyEngine.core.security import validate_file_exists, validate_output_path, validate_string, validate_gpu_name
from PyEngine.core.validation import (
    ValidationError,
    extract_input_output_paths,
)
from PyEngine.workers.enhancer import EnhancerWorker


ALLOWED_MODELS = {"realesrgan-x4plus", "realesrgan-x2plus", "realesr-general-x4v3"}
ALLOWED_FILE_TYPES = {"video", "photo"}


def handle_start_enhance(cmd_args: dict):
    try:
        input_path, output_path = extract_input_output_paths(cmd_args, "input", "output")
        model = cmd_args["model"]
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

    if not isinstance(model, str) or not model.strip():
        send_finished(False, "model must be a non-empty string", "")
        return None
    model = model.lower().strip()
    if model not in ALLOWED_MODELS:
        send_finished(False, f"Invalid model: {model}. Allowed: {', '.join(sorted(ALLOWED_MODELS))}", "")
        return None

    if not isinstance(file_type, str) or not file_type.strip():
        send_finished(False, "file_type must be a non-empty string", "")
        return None
    file_type = file_type.lower().strip()
    if file_type not in ALLOWED_FILE_TYPES:
        send_finished(False, f"Invalid file_type: {file_type}. Allowed: {', '.join(sorted(ALLOWED_FILE_TYPES))}", "")
        return None

    tile_size = cmd_args.get("tile_size", 256)
    if not isinstance(tile_size, int) or tile_size < 64 or tile_size > 512:
        send_finished(False, "tile_size must be an integer between 64 and 512", "")
        return None

    use_gpu = cmd_args.get("use_gpu", False)
    if not isinstance(use_gpu, bool):
        send_finished(False, "use_gpu must be a boolean", "")
        return None

    selected_gpu = cmd_args.get("selected_gpu", "")
    if not isinstance(selected_gpu, str):
        selected_gpu = ""
    # Validate selected_gpu to prevent command injection via GPU name
    try:
        validate_gpu_name(selected_gpu)
    except ValueError as e:
        send_finished(False, str(e), "")
        return None

    try:
        validated_input = validate_file_exists(input_path, "input")
        validated_output = validate_output_path(output_path, "output")
    except ValidationError as e:
        send_finished(False, str(e), "")
        return None
    except ValueError as e:
        send_finished(False, str(e), "")
        return None

    def on_progress(percent):
        send_progress(percent)

    def on_finished(ok, message, file_path):
        send_finished(ok, message, file_path)

    worker = EnhancerWorker(
        input_path=validated_input,
        output_path=validated_output,
        model_name=model,
        tile_size=tile_size,
        use_gpu=use_gpu,
        selected_gpu=selected_gpu,
    )
    worker.on_progress = on_progress
    worker.on_finished = on_finished
    worker.start()
    return worker