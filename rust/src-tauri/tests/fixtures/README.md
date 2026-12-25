# Golden Test Fixtures

This directory contains minimal test files used for baseline verification and integration tests.

## Files

| File | Size | Description |
| :--- | :--- | :--- |
| `video_small.mp4` | ~20 KB | 1-second 640x360 H.264 video with AAC audio. Generated with test patterns. |
| `image_small.png` | ~2.6 KB | 640x360 PNG still image from test pattern. |
| `audio_small.mp3` | ~5.1 KB | 1-second 44.1 kHz mono audio at ~40 kbps. |
| `audio_small.json` | ~2 KB | FFprobe JSON metadata for `audio_small.mp3`. Serves as expected probe output. |

## Generation

Run from project root:
```bash
ffmpeg -y -f lavfi -i testsrc=duration=1:size=640x360:rate=30 \
       -f lavfi -i sine=frequency=440:duration=1 \
       -c:v libx264 -c:a aac -shortest video_small.mp4

ffmpeg -y -f lavfi -i testsrc=duration=1:size=640x360:rate=30 \
       -vframes 1 image_small.png

ffmpeg -y -f lavfi -i sine=frequency=440:duration=1 \
       -c:a libmp3lame -q:a 4 audio_small.mp3

ffprobe -v quiet -print_format json -show_format -show_streams \
        audio_small.mp3 > audio_small.json
```

## Usage

These fixtures are used in:
- Unit tests for media pipelines
- Format probing validation
- End-to-end workflow tests