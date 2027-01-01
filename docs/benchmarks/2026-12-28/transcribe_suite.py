"""Run TranscriptionSuite v1.3.10's file backend on a cached CPU model."""

import json
import sys
from pathlib import Path
from time import perf_counter

import soundfile as sf
import torch
from server.core.stt.backends.sensevoice_backend import SenseVoiceBackend

if len(sys.argv) != 3:
    raise SystemExit("Usage: python transcribe_suite.py sample.wav result.json")

torch.set_num_threads(4)
audio, rate = sf.read(sys.argv[1], dtype="float32")
if rate != 16000 or audio.ndim != 1:
    raise ValueError("Expected mono audio at 16 kHz")
model = SenseVoiceBackend()
start = perf_counter()
model.load("iic/SenseVoiceSmall", device="cpu", sensevoice_diarization=True)
print(f"Setup {perf_counter() - start:.2f}s", file=sys.stderr)
start = perf_counter()
result = model.transcribe_with_diarization(audio, audio_sample_rate=rate)
print(f"File transcription {perf_counter() - start:.2f}s", file=sys.stderr)
if result is None or not result.segments:
    raise RuntimeError("No result from the integrated speaker backend")
print(f"Speakers {result.num_speakers}", file=sys.stderr)
sentences = [
    {
        "speaker": item["speaker"],
        "start_ms": round(item["start"] * 1000),
        "end_ms": round(item["end"] * 1000),
        "text": item["text"],
    }
    for item in result.segments
]
Path(sys.argv[2]).write_text(json.dumps({"sentences": sentences}, ensure_ascii=False), encoding="utf-8")
