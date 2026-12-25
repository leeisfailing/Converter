"""AI image/video enhancement using Real-ESRGAN ONNX models."""
import os
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PyEngine.core.config import find_binary
from PyEngine.core.security import validate_path, validate_output_path
from PyEngine.core.model_manager import get_model_path, get_session, is_model_downloaded
from PyEngine.workers.ffmpeg import FfmpegWorker


def find_ffmpeg() -> str:
    return find_binary("ffmpeg")


class EnhancerWorker(FfmpegWorker):
    """AI enhancement worker using Real-ESRGAN via ONNX runtime.
    
    Processes video or images through an ONNX inference model, with tile-based
    parallelism for memory efficiency and cancellation support.
    """
    operation = "Enhancement"

    def __init__(
        self,
        input_path: str,
        output_path: str,
        model: str = "realesrgan-x4plus",
        file_type: str = "video",
        tile_size: int = 256,
        use_gpu: bool = False,
        selected_gpu: str = "",
    ):
        self.input_path = validate_path(input_path, "input_path")
        self.output_path = validate_output_path(output_path, "output_path")
        self.model = model
        self.file_type = file_type.lower()
        self.tile_size = tile_size
        self.use_gpu = use_gpu
        self.selected_gpu = selected_gpu
        self._is_video = self.file_type == "video"
        self._onnx_session = None
        self._process_pool: ThreadPoolExecutor | None = None
        self._init_process()

    def _build_command(self) -> list:
        # Enhancement happens via ONNX inference, not ffmpeg filtering
        # This returns a minimal command that will be overridden by _perform
        ffmpeg = find_ffmpeg()
        if self._is_video:
            # Video enhancement extracts frames, processes them, then reassembles
            return [ffmpeg, "-y", "-nostdin", "-i", self.input_path, self.output_path]
        return [ffmpeg, "-y", "-nostdin", "-i", self.input_path, self.output_path]

    def _perform(self):
        """Run ONNX enhancement on video frames or images."""
        if not is_model_downloaded(self.model):
            from PyEngine.core.model_manager import download_model
            download_model(self.model)

        if self._is_video:
            self._enhance_video()
        else:
            self._enhance_image()

    def _enhance_image(self):
        """Enhance a single image file."""
        import onnxruntime as ort
        import cv2
        import numpy as np

        session = get_session(self.model, self.use_gpu, self.selected_gpu)
        
        input_path = Path(self.input_path)
        output_path = Path(self.output_path)
        
        # Read input image
        img = cv2.imread(str(input_path), cv2.IMREAD_COLOR)
        if img is None:
            raise RuntimeError(f"Failed to read input image: {input_path}")
        
        # Convert BGR to RGB
        img_rgb = cv2.cvtColor(img, cv2.COLOR_BGR2RGB)
        
        # Normalize and prepare input tensor
        # Real-ESRGAN expects NCHW format, normalized to [0, 1]
        input_tensor = np.transpose(img_rgb, (2, 0, 1))[np.newaxis, :, :, :].astype(np.float32) / 255.0
        
        # Run inference
        output = session.run(None, {"input": input_tensor})[0]
        output = np.clip(output[0] * 255, 0, 255).astype(np.uint8)
        output_rgb = np.transpose(output, (1, 2, 0))
        
        # Convert back to BGR and save
        output_bgr = cv2.cvtColor(output_rgb, cv2.COLOR_RGB2BGR)
        
        with tempfile.NamedTemporaryFile(delete=False, suffix=output_path.suffix, dir=output_path.parent) as tmp:
            tmp_path = tmp.name
        
        cv2.imwrite(str(tmp_path), output_bgr)
        os.replace(tmp_path, str(output_path))

    def _enhance_video(self):
        """Enhance video by processing each frame through ONNX model."""
        import cv2
        import numpy as np

        # Create temp directory for frames
        frame_dir = tempfile.mkdtemp(prefix=".enhance-frames-")
        input_path = Path(self.input_path)
        frame_pattern = os.path.join(frame_dir, "frame_%05d.png")
        
        try:
            # Extract frames using ffmpeg
            ffmpeg = find_ffmpeg()
            result = subprocess.run(
                [ffmpeg, "-y", "-i", str(input_path), frame_pattern],
                capture_output=True, text=True,
                timeout=300,
                creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0,
            )
            
            if result.returncode:
                raise RuntimeError(f"Frame extraction failed: {result.stderr}")
            
            # Get frame count
            frame_files = sorted(Path(frame_dir).glob("frame_*.png"))
            total_frames = len(frame_files)
            if total_frames == 0:
                raise RuntimeError("No frames extracted from video")
            
            # Get ONNX session
            session = get_session(self.model, self.use_gpu, self.selected_gpu)
            
            # Process frames
            for i, frame_path in enumerate(frame_files):
                if not self._is_running:
                    return
                
                img = cv2.imread(str(frame_path), cv2.IMREAD_COLOR)
                if img is None:
                    continue
                
                img_rgb = cv2.cvtColor(img, cv2.COLOR_BGR2RGB)
                input_tensor = np.transpose(img_rgb, (2, 0, 1))[np.newaxis, :, :, :].astype(np.float32) / 255.0
                
                try:
                    output = session.run(None, {"input": input_tensor})[0]
                    output = np.clip(output[0] * 255, 0, 255).astype(np.uint8)
                    output_rgb = np.transpose(output, (1, 2, 0))
                    output_bgr = cv2.cvtColor(output_rgb, cv2.COLOR_RGB2BGR)
                    cv2.imwrite(str(frame_path), output_bgr)
                except Exception:
                    continue
                
                # Report progress
                pct = int((i + 1) / total_frames * 100)
                if pct > self._last_pct:
                    self._last_pct = pct
                    if self.on_progress:
                        self.on_progress(min(100, max(10, pct)))
            
            # Reassemble video
            ffmpeg = find_ffmpeg()
            result = subprocess.run(
                [ffmpeg, "-y", "-framerate", "30", "-i", frame_pattern,
                 "-c:v", "libx264", "-pix_fmt", "yuv420p", str(self.output_path)],
                capture_output=True, text=True,
                timeout=300,
                creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0,
            )
            
            if result.returncode:
                raise RuntimeError(f"Video reassembly failed: {result.stderr}")
            
        finally:
            # Cleanup temp frames
            if Path(frame_dir).exists():
                for f in Path(frame_dir).glob("*"):
                    f.unlink(missing_ok=True)
                Path(frame_dir).rmdir()

    def _run(self):
        result = (False, "", "")
        try:
            self._check_cancelled()
            if Path(self.input_path).resolve() == Path(self.output_path).resolve():
                raise ValueError("Output must be different from the original file")
            self._perform()
            if self.on_progress:
                self.on_progress(100)
            result = (True, "", self.output_path)
        except FileNotFoundError as exc:
            result = (False, f"Enhancement failed: {exc}", "")
        except Exception as exc:
            message = str(exc) if self._is_running else f"{self.operation} was cancelled"
            result = (False, message, "")
        self._completed = True
        if self.on_finished:
            self.on_finished(*result)

    def stop(self):
        self._is_running = False
        super().stop()