"""Tests for the centralized validation helpers."""

import os
import tempfile
import unittest
from pathlib import Path

from PyEngine.core.validation import (
    ValidationError,
    validate_required_string,
    validate_file_input,
    validate_output_destination,
    ensure_output_directory,
    validate_boolean,
    validate_integer,
    validate_encoder_selection,
    extract_input_output_paths,
    extract_common_media_params,
    extract_encoded_params,
    validate_with_output_dir,
    validate_file_with_output,
)


class TestValidateRequiredString(unittest.TestCase):
    def test_accepts_non_empty_string(self):
        result = validate_required_string("  hello world  ", "field")
        self.assertEqual(result, "  hello world  ")

    def test_accepts_string_with_internal_whitespace(self):
        result = validate_required_string("hello  world", "field")
        self.assertEqual(result, "hello  world")

    def test_rejects_empty_string(self):
        with self.assertRaisesRegex(ValidationError, "must be a non-empty string"):
            validate_required_string("", "field")

    def test_rejects_whitespace_only(self):
        with self.assertRaisesRegex(ValidationError, "must be a non-empty string"):
            validate_required_string("   ", "field")

    def test_rejects_non_string(self):
        with self.assertRaisesRegex(ValidationError, "must be a non-empty string"):
            validate_required_string(123, "field")
        with self.assertRaisesRegex(ValidationError, "must be a non-empty string"):
            validate_required_string(None, "field")
        with self.assertRaisesRegex(ValidationError, "must be a non-empty string"):
            validate_required_string(["list"], "field")


class TestValidateFileInput(unittest.TestCase):
    def test_accepts_existing_file(self):
        with tempfile.NamedTemporaryFile(delete=False, suffix=".txt") as f:
            f.write(b"test content")
            temp_path = f.name
        try:
            result = validate_file_input(temp_path, "input")
            self.assertIsNotNone(result)
            self.assertTrue("test" in result or os.path.exists(result))
        finally:
            os.unlink(temp_path)

    def test_rejects_nonexistent_file(self):
        with self.assertRaisesRegex(ValidationError, "File not found"):
            validate_file_input("/nonexistent/file.txt", "input")


class TestValidateOutputDestination(unittest.TestCase):
    def test_accepts_existing_parent_directory(self):
        with tempfile.TemporaryDirectory() as tmpdir:
            output_path = os.path.join(tmpdir, "output.mp4")
            path = Path(output_path).parent
            path.mkdir(exist_ok=True)
            result = validate_output_destination(output_path, "output")
            self.assertEqual(result, output_path)


class TestEnsureOutputDirectory(unittest.TestCase):
    def test_existing_directory_passes(self):
        with tempfile.TemporaryDirectory() as tmpdir:
            output_path = os.path.join(tmpdir, "subdir", "output.mp4")
            Path(tmpdir, "subdir").mkdir(exist_ok=True)
            # Should not raise
            ensure_output_directory(output_path)

    def test_creates_missing_directory(self):
        with tempfile.TemporaryDirectory() as tmpdir:
            output_path = os.path.join(tmpdir, "newdir", "output.mp4")
            ensure_output_directory(output_path)
            self.assertTrue(os.path.isdir(os.path.dirname(output_path)))


class TestValidateBoolean(unittest.TestCase):
    def test_accepts_true(self):
        self.assertTrue(validate_boolean(True, "field"))

    def test_accepts_false(self):
        self.assertFalse(validate_boolean(False, "field"))

    def test_rejects_integer(self):
        with self.assertRaisesRegex(ValidationError, "must be a boolean"):
            validate_boolean(1, "field")
        with self.assertRaisesRegex(ValidationError, "must be a boolean"):
            validate_boolean(0, "field")

    def test_rejects_string(self):
        with self.assertRaisesRegex(ValidationError, "must be a boolean"):
            validate_boolean("true", "field")


class TestValidateInteger(unittest.TestCase):
    def test_accepts_valid_integer(self):
        self.assertEqual(5, validate_integer(5, "count"))

    def test_rejects_float(self):
        with self.assertRaisesRegex(ValidationError, "must be an integer"):
            validate_integer(5.0, "count")

    def test_rejects_string(self):
        with self.assertRaisesRegex(ValidationError, "must be an integer"):
            validate_integer("5", "count")

    def test_rejects_negative_when_min_set(self):
        with self.assertRaisesRegex(ValidationError, "must be at least"):
            validate_integer(0, "count", min_val=1)

    def test_respects_maximum(self):
        with self.assertRaisesRegex(ValidationError, "must be at most"):
            validate_integer(101, "count", max_val=100)

    def test_accepts_boolean_true(self):
        # bool is subclass of int in Python, but we reject it
        with self.assertRaisesRegex(ValidationError, "must be an integer"):
            validate_integer(True, "flag")


class TestExtractInputOutputPaths(unittest.TestCase):
    def test_extracts_and_validates_paths(self):
        with tempfile.TemporaryDirectory() as tmpdir:
            input_path = os.path.join(tmpdir, "input.txt")
            Path(input_path).touch()
            output_path = os.path.join(tmpdir, "output.txt")

            cmd_args = {"input": input_path, "output": output_path}
            in_val, out_val = extract_input_output_paths(cmd_args)

            self.assertEqual(in_val, input_path)
            self.assertEqual(out_val, output_path)

    def test_rejects_missing_input(self):
        with self.assertRaisesRegex(ValidationError, "Missing required field: input"):
            extract_input_output_paths({"output": "/tmp/out.txt"})

    def test_rejects_missing_output(self):
        with self.assertRaisesRegex(ValidationError, "Missing required field: output"):
            extract_input_output_paths({"input": "/tmp/in.txt"})


class TestExtractCommonMediaParams(unittest.TestCase):
    def test_accepts_valid_file_type(self):
        cmd_args = {"file_type": "video"}
        result = extract_common_media_params(cmd_args, allowed_types={"video", "audio"})
        self.assertEqual(result, "video")

    def test_normalizes_to_lowercase(self):
        cmd_args = {"file_type": "VIDEO"}
        result = extract_common_media_params(cmd_args, allowed_types={"video", "audio"})
        self.assertEqual(result, "video")

    def test_strips_whitespace(self):
        cmd_args = {"file_type": "  video  "}
        result = extract_common_media_params(cmd_args, allowed_types={"video", "audio"})
        self.assertEqual(result, "video")

    def test_rejects_missing_field(self):
        with self.assertRaisesRegex(ValidationError, "Missing required field: file_type"):
            extract_common_media_params({})

    def test_rejects_invalid_type(self):
        with self.assertRaisesRegex(ValidationError, "Invalid file_type"):
            extract_common_media_params(
                {"file_type": "invalid"},
                allowed_types={"video", "audio"}
            )


class TestExtractEncodedParams(unittest.TestCase):
    def test_extracts_defaults(self):
        cmd_args = {}
        use_gpu, preferred, selected = extract_encoded_params(cmd_args)
        self.assertFalse(use_gpu)
        self.assertEqual(preferred, "")
        self.assertEqual(selected, "")

    def test_extracts_gpu_settings(self):
        cmd_args = {
            "use_gpu": True,
            "preferred_encoder": "h264_nvenc",
            "selected_gpu": "h264_cuda"
        }
        use_gpu, preferred, selected = extract_encoded_params(cmd_args)
        self.assertTrue(use_gpu)
        self.assertEqual(preferred, "h264_nvenc")
        self.assertEqual(selected, "h264_cuda")

    def test_rejects_non_boolean_use_gpu(self):
        with self.assertRaisesRegex(ValidationError, "use_gpu must be a boolean"):
            extract_encoded_params({"use_gpu": "true"})


class TestValidateWithOutputDir(unittest.TestCase):
    def test_validates_existing_directory(self):
        with tempfile.TemporaryDirectory() as tmpdir:
            output_path = os.path.join(tmpdir, "output.mp4")
            # Should not raise
            validate_with_output_dir({}, output_path)

    def test_raises_on_invalid_path(self):
        with self.assertRaisesRegex(ValidationError, "Cannot create output directory"):
            validate_with_output_dir({}, "/nonexistent_mount/output.mp4")


class TestValidateFileWithOutput(unittest.TestCase):
    def test_validates_both_paths(self):
        with tempfile.TemporaryDirectory() as tmpdir:
            input_path = os.path.join(tmpdir, "input.txt")
            Path(input_path).touch()
            output_path = os.path.join(tmpdir, "output.txt")

            in_val, out_val = validate_file_with_output(input_path, output_path)
            self.assertEqual(in_val, input_path)
            self.assertEqual(out_val, output_path)

    def test_rejects_missing_input(self):
        with tempfile.TemporaryDirectory() as tmpdir:
            output_path = os.path.join(tmpdir, "output.txt")
            with self.assertRaisesRegex(ValidationError, "File not found"):
                validate_file_with_output("/nonexistent/input.txt", output_path)


if __name__ == "__main__":
    unittest.main()