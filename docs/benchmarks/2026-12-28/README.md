# One four-speaker Mandarin meeting on three local engines

The Tingo maintainer tested a [fictional two-minute meeting](../../guides/sample.m4a) on an Apple M1 Pro with 16 GB of memory and macOS 27.0 on 28 December 2026. These are first-pass file transcripts from three release tags. Each setup ran in a fresh process three times with identical text, timestamps and labels within each set. There were no hotwords, edits, second-pass corrections, translations or remote ASR calls.

We used the file-processing code directly. This test covers one sample. It cannot establish how the desktop apps, Windows builds, live captions or generated notes compare.

The guide is available in [Chinese](https://tancheng33.github.io/tingo/guides/meeting-tools.html#recording) and [English](https://tancheng33.github.io/tingo/guides/meeting-tools.en.html#recording). View the results as published on [desktop](results-zh.png) and [mobile](results-en.png).

## Check the results offline

Run `python3 score.py` here with Python 3.11 or later. Scoring needs only the standard library. The files below retain original text, labels and millisecond boundaries. They contain no voice vectors or session identifiers.

| File | Character errors after reading numbers aloud | Raw errors | Groups | Matched speech |
| --- | ---: | ---: | ---: | ---: |
| [Tingo · X-ASR zh-en](tingo.json) | 46 (9.73%) | 46 (9.73%) | 2 | 72,635 ms (65.05%) |
| [HuiYi · SenseVoice](huiyi.json) | 53 (11.21%) | 81 (17.12%) | 2 | 74,288 ms (66.53%) |
| [TranscriptionSuite · SenseVoice on CPU](transcriptionsuite.json) | 109 (23.04%) | 133 (28.12%) | 4 | 61,573 ms (55.15%) |
| [Tingo · optional SenseVoice](tingo-sensevoice.json) | 76 (16.07%) | 76 (16.07%) | 2 | 72,635 ms (65.05%) |

The [reference](../v0.7.0/reference.json) has 473 characters after the [original scorer](../v0.7.0/score.py) applies NFKC, folds case and drops punctuation and spaces. Raw errors count insertions, deletions and substitutions after that step. The guide first expands the sample's Arabic numerals, decimal fractions and percentages in Mandarin. For example, `8.5%` becomes `百分之八点五`. A mistaken `18秒` still differs from `八秒`. Both rates ignore punctuation, which can change who appears responsible for a task.

We match the anonymous groups to the four speakers one to one, maximizing overlap across 111,655 ms of reference speech. Unlabeled segments and gaps get no credit. There are no overlapping voices. This percentage measures matched reference time only. It cannot establish identity and differs from standard diarization error rate.

## Repeat the file runs

Use a clean working directory. Set `BENCH` to this folder's absolute path. We used FFmpeg 7.1 to decode the same 16 kHz mono PCM for each tool.

```sh
ffmpeg -i "$BENCH/../../guides/sample.m4a" -ar 16000 -ac 1 -c:a pcm_s16le sample.wav
```

The M4A SHA-256 is `e46ea826b88b3e0c0d0434519f47f483887322533448a1f390f551b4ac71238e`. Our WAV SHA-256 is `a1d0688c8a1e8e6dd425b54a986f05df9b44b9a3aff4684ea435adef6cf5f71a`. FFmpeg versions may write different WAV headers.

### Tingo v0.8.1

Set `TINGO_MODELS` to a directory with the [checked model files](../v0.7.0/models.sha256). The [transcribe example](https://github.com/tancheng33/tingo/blob/v0.8.1/app/engine/examples/transcribe.rs) uses four threads and requests Chinese where supported. X-ASR is the default.

```sh
git clone --depth 1 --branch v0.8.1 https://github.com/tancheng33/tingo.git tingo
(cd tingo/app/engine && cargo build --locked --release --example transcribe)
tingo/app/engine/target/release/examples/transcribe "$TINGO_MODELS" sample.wav x-asr.json x-asr
tingo/app/engine/target/release/examples/transcribe "$TINGO_MODELS" sample.wav sensevoice.json sensevoice
```

### HuiYi v0.8.11

Use the .NET 8 SDK and Xcode on macOS. The [probe](Program.cs) calls [MacMediaImport.Recognize](https://github.com/LingyiChen-AI/huiyi/blob/v0.8.11/src/HuiYi.Platform.Mac/Speech/MacMediaImport.cs#L39-L51) with speaker separation enabled, language detection and four threads. The one-argument call downloads or checks models. We used the earlier CAM++ file accepted by [ModelStore](https://github.com/LingyiChen-AI/huiyi/blob/v0.8.11/src/HuiYi.Core/Speech/ModelStore.cs#L88-L112), SHA-256 `f682b514c05d947ee3fa91cd6ec6c5c7543479a128373fa29b1faedccd21fd11`.

```sh
git clone --depth 1 --branch v0.8.11 https://github.com/LingyiChen-AI/huiyi.git huiyi
dotnet new console -n Probe -f net8.0
dotnet add Probe/Probe.csproj reference huiyi/src/HuiYi.Platform.Mac/HuiYi.Platform.Mac.csproj
cp "$BENCH/Program.cs" Probe/Program.cs
dotnet build Probe/Probe.csproj -c Release
dotnet Probe/bin/Release/net8.0/Probe.dll "$PWD/huiyi-models"
dotnet Probe/bin/Release/net8.0/Probe.dll "$PWD/huiyi-models" sample.wav huiyi.json
```

### TranscriptionSuite v1.3.10

The [probe](transcribe_suite.py) calls the [SenseVoice file backend](https://github.com/homelab-00/TranscriptionSuite/blob/v1.3.10/server/backend/core/stt/backends/sensevoice_backend.py#L240-L293) with integrated CAM++ on CPU, automatic language detection and the backend's own segment merging. It bypasses the dashboard and server transport. The native Mac Metal version uses different engines.

```sh
git clone --depth 1 --branch v1.3.10 https://github.com/homelab-00/TranscriptionSuite.git suite
(cd suite/server/backend && uv export --frozen --no-dev --no-emit-project --no-hashes --no-annotate \
  --extra sensevoice --extra whisper) > constraints.txt
uv venv --python 3.13.2 ts-env
uv pip install --python ts-env/bin/python --constraint constraints.txt funasr torch torchaudio scikit-learn soundfile numpy
mkdir lib
ln -s "$PWD/suite/server/backend" lib/server
```

Cache [SenseVoiceSmall](https://huggingface.co/FunAudioLLM/SenseVoiceSmall/tree/9958dae7b381e725e8169610baa031a812073ca0), [FSMN VAD](https://huggingface.co/funasr/fsmn-vad/tree/2c4818994a011a6b339a00d246b2c40ca5fcb84c) and [CAM++](https://huggingface.co/funasr/campplus/tree/4fabf087b172c8d3c2e461a824025321bfab0240) in the Hugging Face cache first. FunASR resolves each repository's cached `main` revision. Check it against the links before comparing results. These are different model files from the two ONNX setups above.

```sh
HF_HUB_OFFLINE=1 TRANSFORMERS_OFFLINE=1 PYTHONPATH="$PWD/lib" TORCH_FORCE_WEIGHTS_ONLY_LOAD=1 \
  OMP_NUM_THREADS=4 OPENBLAS_NUM_THREADS=4 VECLIB_MAXIMUM_THREADS=4 MKL_NUM_THREADS=4 \
  ts-env/bin/python "$BENCH/transcribe_suite.py" sample.wav suite.json
```

For any output above, pass its path to `measure()` in [score.py](score.py) or place it beside that script under a new JSON filename and rerun the scorer.
