"""Centralized validation helpers for request handlers.

This module provides reusable validation patterns used across all handler modules,
reducing code duplication and ensuring consistent error reporting.

Each validation function raises ValueError with a human-readable message on failure.
Handlers should catch these and use send_finished() or send_response() to report
the error to the UI via IPC.
"""

from pathlib import Path
from typing import Callable, Any, Tuple, Set

from PyEngine.core.security import (
    validate_file_exists,
    validate_output_path,
    validate_string,
    validate_output_dir,
    validate_no_null_bytes,
)


class ValidationError(Exception):
    """Raised when request validation fails in a handler.

    This exception wraps ValueError for validation failures to make
    it easier to catch validation-specific errors in handlers that
    need different handling for validation vs other exceptions.
    """

    def __init__(self, message: str):
        super().__init__(message)
        self.message = message


def validate_required_string(value: Any, field_name: str) -> str:
    """Validate that a value is a non-empty string.

    Args:
        value: The value to validate.
        field_name: Human-readable field name for error messages.

    Returns:
        The validated string value (stripped of leading/trailing whitespace).

    Raises:
        ValidationError: If the value is not a non-empty string.
    """
    if not isinstance(value, str) or not value.strip():
        raise ValidationError(f"{field_name} must be a non-empty string")
    return value


def validate_file_input(path_str: str, field_name: str = "input") -> str:
    """Validate that a file path exists and is readable.

    Args:
        path_str: The file path to validate.
        field_name: Human-readable field name for error messages.

    Returns:
        The validated, resolved file path.

    Raises:
        ValidationError: If the file doesn't exist or path is invalid.
    """
    try:
        return validate_file_exists(path_str, field_name)
    except ValueError as e:
        raise ValidationError(str(e))


def validate_output_destination(path_str: str, field_name: str = "output") -> str:
    """Validate that an output path's parent directory exists and create if needed.

    Args:
        path_str: The output path to validate.
        field_name: Human-readable field name for error messages.

    Returns:
        The validated output path.

    Raises:
        ValidationError: If the path or its parent directory is invalid.
    """
    try:
        return validate_output_path(path_str, field_name)
    except ValueError as e:
        raise ValidationError(str(e))


def ensure_output_directory(output_path: str) -> None:
    """Ensure the parent directory for an output path exists, creating it if necessary.

    Args:
        output_path: The output file path.

    Raises:
        ValidationError: If the directory cannot be created.
    """
    import os
    output_parent = str(Path(output_path).parent)
    try:
        validate_output_dir(output_parent)
    except ValueError:
        try:
            os.makedirs(output_parent, exist_ok=True)
        except OSError as e:
            raise ValidationError(f"Cannot create output directory: {e}")


def validate_boolean(value: Any, field_name: str) -> bool:
    """Validate that a value is a boolean.

    Args:
        value: The value to validate.
        field_name: Human-readable field name for error messages.

    Returns:
        The validated boolean value.

    Raises:
        ValidationError: If the value is not a boolean.
    """
    if not isinstance(value, bool):
        raise ValidationError(f"{field_name} must be a boolean")
    return value


def validate_integer(value: Any, field_name: str, min_val: int | None = None,
                      max_val: int | None = None) -> int:
    """Validate that a value is an integer within optional bounds.

    Args:
        value: The value to validate.
        field_name: Human-readable field name for error messages.
        min_val: Optional minimum value (inclusive).
        max_val: Optional maximum value (inclusive).

    Returns:
        The validated integer value.

    Raises:
        ValidationError: If the value is not a valid integer or out of bounds.
    """
    if not isinstance(value, int) or isinstance(value, bool):
        raise ValidationError(f"{field_name} must be an integer")
    if min_val is not None and value < min_val:
        raise ValidationError(f"{field_name} must be at least {min_val}")
    if max_val is not None and value > max_val:
        raise ValidationError(f"{field_name} must be at most {max_val}")
    return value


def validate_encoder_selection(
    use_gpu: bool,
    preferred_encoder: str,
    selected_gpu: str,
    output_format: str | None = None,
) -> Tuple[bool, str]:
    """Normalize and validate encoder selection parameters.

    Args:
        use_gpu: Whether GPU encoding is requested.
        preferred_encoder: The preferred encoder name.
        selected_gpu: A specific GPU encoder to use.
        output_format: Optional output format for compatibility checking.

    Returns:
        A tuple of (use_gpu_final, encoder_name).

    Raises:
        ValidationError: If encoder selection is invalid.
    """
    from PyEngine.core.gpu import resolve_encoder_selection, get_video_encoder

    try:
        use_gpu_final, encoder = resolve_encoder_selection(
            use_gpu, preferred_encoder, selected_gpu
        )
    except ValueError as e:
        raise ValidationError(str(e))

    if encoder:
        # Verify the encoder is still available
        try:
            get_video_encoder(use_gpu_final, encoder, fallback="libx264",
                              output_format=output_format)
        except ValueError as e:
            raise ValidationError(str(e))

    return use_gpu_final, encoder


def extract_input_output_paths(
    cmd_args: dict,
    input_field: str = "input",
    output_field: str = "output",
) -> Tuple[str, str]:
    """Extract and validate input/output paths from command arguments.

    This is a convenience function for handlers that need to validate
    file input and output paths with directory creation.

    Args:
        cmd_args: The command arguments dictionary.
        input_field: Key for the input path field.
        output_field: Key for the output path field.

    Returns:
        A tuple of (validated_input_path, validated_output_path).

    Raises:
        ValidationError: If paths are missing or invalid.
    """
    if input_field not in cmd_args:
        raise ValidationError(f"Missing required field: {input_field}")
    if output_field not in cmd_args:
        raise ValidationError(f"Missing required field: {output_field}")

    input_path = validate_required_string(cmd_args[input_field], input_field)
    output_path = validate_required_string(cmd_args[output_field], output_field)

    validated_input = validate_file_input(input_path, input_field)
    validated_output = validate_output_destination(output_path, output_field)
    ensure_output_directory(validated_output)

    return validated_input, validated_output


def extract_common_media_params(
    cmd_args: dict,
    file_type_field: str = "file_type",
    allowed_types: Set[str] | None = None,
) -> str:
    """Extract and validate file type parameter from command arguments.

    Args:
        cmd_args: The command arguments dictionary.
        file_type_field: Key for the file type field.
        allowed_types: Set of allowed file type values.

    Returns:
        The validated, normalized file type string.

    Raises:
        ValidationError: If file_type is missing or invalid.
    """
    if file_type_field not in cmd_args:
        raise ValidationError(f"Missing required field: {file_type_field}")

    file_type = validate_required_string(cmd_args[file_type_field], file_type_field)
    file_type = file_type.lower().strip()

    if allowed_types is not None and file_type not in allowed_types:
        raise ValidationError(
            f"Invalid {file_type_field}: {file_type}. Allowed: {', '.join(sorted(allowed_types))}"
        )

    return file_type


def extract_encoded_params(
    cmd_args: dict,
) -> Tuple[bool, str, str]:
    """Extract and validate GPU/encoder parameters from command arguments.

    Returns:
        A tuple of (use_gpu, preferred_encoder, selected_gpu).

    Raises:
        ValidationError: If parameters are invalid.
    """
    use_gpu = cmd_args.get("use_gpu", False)
    if not isinstance(use_gpu, bool):
        raise ValidationError("use_gpu must be a boolean")

    preferred_encoder = cmd_args.get("preferred_encoder", "")
    if not isinstance(preferred_encoder, str):
        preferred_encoder = ""

    selected_gpu = cmd_args.get("selected_gpu", "")
    if not isinstance(selected_gpu, str):
        selected_gpu = ""

    return use_gpu, preferred_encoder, selected_gpu


def validate_with_output_dir(
    cmd_args: dict,
    output_path: str,
) -> None:
    """Validate output directory creation for a given output path.

    This is a helper that combines validation and directory creation
    for handlers that have already validated the output path.

    Args:
        cmd_args: The command arguments dictionary (for potential reuse).
        output_path: The validated output path.

    Raises:
        ValidationError: If the directory cannot be created.
    """
    import os
    output_parent = str(Path(output_path).parent)
    try:
        validate_output_dir(output_parent)
    except ValueError:
        try:
            os.makedirs(output_parent, exist_ok=True)
        except OSError as e:
            raise ValidationError(f"Cannot create output directory: {e}")


def validate_file_with_output(
    input_path: str,
    output_path: str,
    field_name: str = "input",
) -> Tuple[str, str]:
    """Validate an input file and its output destination with directory creation.

    This is used by handlers that need both input validation and output
    directory creation in a single call.

    Args:
        input_path: The input file path.
        output_path: The output file path.
        field_name: Field name for error messages.

    Returns:
        A tuple of (validated_input_path, validated_output_path).

    Raises:
        ValidationError: If validation fails.
    """
    validated_input = validate_file_input(input_path, field_name or "input")
    validated_output = validate_output_destination(output_path, field_name or "output")
    ensure_output_directory(validated_output)
    return validated_input, validated_output