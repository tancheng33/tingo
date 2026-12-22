<p align="center"><img src="brand/tingo-icon.svg" width="120" alt="Tingo"></p>

<h1 align="center">Tingo 听过</h1>

<p align="center"><b>Every meeting, heard.</b><br>Open-source AI meeting notes for Windows and macOS. Transcribe locally and jump from a decision to the exact words in the recording.</p>

<p align="center"><a href="README.zh-CN.md">中文介绍</a> · 本地 AI 会议纪要、录音转文字、说话人识别和待办提取</p>

<p align="center">
  <a href="https://github.com/tancheng33/tingo/releases/latest"><img src="https://img.shields.io/badge/download-Windows%20%7C%20macOS-1f4bff" alt="Download for Windows and macOS"></a>
  <img src="https://img.shields.io/badge/license-MIT-34c6f4" alt="MIT">
  <a href="https://tancheng33.github.io/tingo/en.html"><img src="https://img.shields.io/badge/website-tancheng33.github.io%2Ftingo-555" alt="Website"></a>
  <a href="README.zh-CN.md"><img src="https://img.shields.io/badge/README-%E4%B8%AD%E6%96%87-555" alt="中文"></a>
</p>

<p align="center">
  <b><a href="https://tancheng33.github.io/tingo/en.html#download">Download for Windows or Mac</a></b> ·
  <a href="https://tancheng33.github.io/tingo/guides/free-meeting-notes.en.html#sample">Play the two-minute demo</a> ·
  <a href="https://tancheng33.github.io/tingo/guides/transcription-benchmark.en.html">Transcription benchmark</a>
</p>

<p align="center">
  <a href="https://tancheng33.github.io/tingo/assets/tingo.mp4">
    <img src="docs/assets/tingo-film.jpg" width="880" alt="One proposal, two voices, three drafts. Watch the Tingo film."><br>
    <b>▶ Watch the 20-second Tingo film (Chinese)</b>
  </a>
</p>

Tingo records the audio of Zoom, Teams, Google Meet, Tencent Meeting or Feishu calls together with your microphone, transcribes it **on your computer** by default, tells the speakers apart, and has the LLM of your choice write structured minutes: topics, decisions, action items with owners and due dates, and risks. When the meeting discussed *why* something happened, it also draws a **fishbone diagram whose every branch is bound to the original quotes**.

<p align="center"><img src="docs/screenshots/en/demo.gif" width="880" alt="Demo: search across meetings, jump to the original words, expand fishbone quotes, watch the minutes being written"></p>

- **Your audio stays on your computer.** By default, transcription and speaker diarization run locally. A cloud model receives the transcript when it writes the minutes. For offline minutes, download a local model and use Ollama. Online recognition is opt-in and sends audio clips to the service you choose; see [Swappable speech models](#swappable-speech-models).
- **Mix English and Chinese in one meeting** with X-ASR zh-en, the default desktop model. Switch to SenseVoice for Japanese, Korean or Cantonese. Tingo resolves relative dates like "next Wednesday" against the meeting date.
- **Every claim has a source.** Each line of the minutes carries a timestamp that jumps to that second of the recording. The fishbone diagram counts how much original speech backs each branch and flags the ones with **no evidence**, so hand-waving is visible at a glance.
- **English and Chinese interface.** The app, the minutes and every export work in both languages, and the minutes can be written in a different language from the meeting.
- **The desktop installer is about 13 MB.** Tingo downloads speech models separately at first launch. The app runs without Python or ffmpeg.

Looking for a **free, open-source, local alternative to Otter.ai, Granola, Fireflies.ai or Fathom**, an AI meeting note taker that keeps your audio on your own computer? That's what Tingo is for.

*Tingo* comes from 听 (*tīng*, "to listen"); its Chinese name 听过 means "heard it".

> [Read the minutes of a two-minute sample meeting](src/tingo/sample/纪要.en.md) · [View its transcript](src/tingo/sample/transcript.json). All sample and screenshot data is fictional.

[Download the latest release](https://github.com/tancheng33/tingo/releases/latest) · see [Releases](https://github.com/tancheng33/tingo/releases) for what changed in each version.

[Try the interactive two-minute demo](https://tancheng33.github.io/tingo/guides/free-meeting-notes.en.html) · [Offline transcription](https://tancheng33.github.io/tingo/guides/offline-transcription.en.html) · [Feishu Minutes alternative](https://tancheng33.github.io/tingo/guides/feishu-minutes-alternative.en.html)

## Features

### Evidence-bound fishbone diagrams

When a meeting analyzes causes (why conversion dropped, why a project slipped), the minutes include a fishbone diagram. Every branch is bound to the quotes it's based on: expand it to see who said what and when, and click a timestamp to listen.

Each branch counts how many passages and how much original speech it cites. Branches whose cited timestamps can't be found in the transcript are marked **no evidence** (red); thinly supported ones are marked amber. Conclusions someone reached on gut feeling stand out immediately.

<p align="center"><img src="docs/screenshots/en/fishbone.png" width="820" alt="Fishbone diagram bound to quotes"></p>

Export the fishbone to [Excalidraw](https://excalidraw.com) with one click to keep editing or present it:

<p align="center"><img src="docs/screenshots/en/excalidraw.png" width="720" alt="Fishbone exported to Excalidraw"></p>

### Live minutes while you meet

While recording, Tingo sends what was just said to your LLM every two minutes and keeps a running draft of the minutes under **Live minutes** on the recording page: summary, topics, decisions, action items and risks. Click a timestamp to jump to that line of the live transcript. Earlier topics settle so updates stay fast even in long meetings; when you stop, the full minutes are written from the whole transcript as usual. Turn it off in Settings › LLM.

### Never wait: start the next meeting right away

After you stop recording, transcription and minutes run in the background and the home page is ready for the next meeting. The sidebar shows where each task is; open a meeting to watch the LLM write the minutes section by section. Minutes skip the model's deep thinking by default, so an hour-long meeting takes well under a minute; turn **Deep thinking** on in Settings › LLM for more careful owners and due dates.

<p align="center"><img src="docs/screenshots/en/home.png" width="49%" alt="Home: background tasks"> <img src="docs/screenshots/en/generating.png" width="49%" alt="Minutes being written"></p>

### Crash-safe recording and live transcript

Recording is written to disk as it happens: the raw tracks (`system.wav`, `mic.wav`) are flushed continuously, and every time a sentence is recognized — or speaker clustering is refined — the live transcript is snapshotted to `.live-transcript.json` in the meeting folder. If Tingo crashes or is force-quit mid-meeting, the next launch recovers the audio into `录音.wav` and the already-recognized lines into `transcript.json` / `转写.md`, and marks the meeting as interrupted. At most the sentence being recognized at that instant is lost. Open the meeting and click **Transcribe** to re-run the whole recovered audio, or click **Continue** to record another part that is joined to it.

### Search everything that was said

Search the meeting list and Tingo looks through every transcript, lists the matching sentences, and jumps to that second of that meeting. **Names & terms** at the end of the minutes shows the correct spelling alongside misheard variants so you can search for either. Check the terms you want and click **Add selected**, or click **Add all to hotwords** in one step. Tingo saves only the correct spellings and skips existing hotwords.

### Who said what

Transcription happens while you record, so the full transcript is ready seconds after you stop. Speakers are separated by voice. Instead of renaming them one by one, let the AI guess who's who from how people address each other and introduce themselves; every guess comes with its evidence. Names you've already entered are kept, and you can save and regenerate the minutes in one step.

Click a timestamp to play the recording from that point. The current passage is highlighted as you listen.

If a line is attributed to the wrong person, open **Transcript** and click **Assign speaker** beside the passage. Listen to each clip, select the sentences to correct and choose an existing speaker or add a new one. If one person has two labels, merge all their clips under one name. Saving updates the transcript. Regenerate the minutes to include your changes.

**Voice memory (desktop v0.8.0+)** is off by default. Check the speaker’s clips, get consent, then choose **Names & voices**, enter a name, check **Remember voice** and confirm. Each speaker needs at least four seconds of clear speech. Saving the first voice enables matching. Voice matches only suggest names after transcription. Listen to the recording, then select a suggestion in **Names & voices** and save to apply it. Regenerate existing minutes to reflect the change. Noise, short clips and similar voices can lead to missed or incorrect matches.

Profiles stay in `voices-v1.json` in the local configuration folder. Pause matching or forget individual voices in **Settings → Voice memory**. Deleting meetings leaves profiles intact. Forgetting a voice keeps names in past transcripts. Online LLMs receive names included in the text for minutes.

**Find & replace (desktop v0.8.0+)** lets you select a word in the transcript and click **Correct**, or enter text in **Find & replace**. Matches are literal, case-sensitive and within individual sentences. Review each match by speaker, timestamp and context. Optionally add the replacement to hotwords or regenerate minutes. Undo restores one batch at a time and leaves minutes and hotwords alone. The original passages remain in the undo history in `transcript.json`. Use an export when sharing.

On desktop, recording continues when you close the window. Click Tingo in the Mac Dock or the Windows taskbar to return. Quitting Tingo stops recording. Tingo can also stop when the meeting app quits or after 10 minutes of silence (adjustable), trimming the silent tail.

<p align="center"><img src="docs/screenshots/en/transcript.png" width="820" alt="Transcript with speakers"></p>

### Export and share

- **PDF**: A4 layout that keeps the fishbone's problem, branches and notes, ready to send.
- **Word**: an editable .docx.
- **SRT subtitles**: sentence by sentence with speakers, for meeting recordings.
- **Obsidian**: one note per meeting with date, duration and participants as properties; fishbones are embedded as Excalidraw drawings. Can be saved automatically after the minutes are written.
- **Feishu / DingTalk / WeCom group bots**: paste a webhook and share to the group in one click.
- **Markdown**: copy and paste anywhere.

Exported fishbones leave out the quotes, citation counts and timestamps, and PDF and Word leave out the names & terms table. They stay in the app for checking and search.

<p align="center"><img src="docs/screenshots/en/pdf.png" width="820" alt="A4 PDF export"></p>

### Minutes history

Regenerating or editing the minutes keeps the previous version, and a failed generation never overwrites the current one. Open **History** to browse versions by time and preview, export, copy or share any of them. Historical exports get their own filenames; SRT always uses the meeting transcript. Deleting a historical version is permanent and leaves the current minutes unchanged.

### Stay organized

- **Tags and archive**: tag meetings by project or type and filter by tag; archive finished ones (they stay searchable).
- **Bulk actions**: select several meetings to tag, archive or delete them at once.
- **Rename** any meeting without touching its folder.
- **Continue and merge**. On startup, the desktop app tries to recover audio saved before an interruption. Click **Continue** to include the previous duration in the timer when available. Tingo joins the parts when you stop. You can also select separate recordings in the meeting list and merge them.
- **Undoable deletes**: deleting a meeting or only its recording moves it to the Trash.
- **Storage**: see what takes space and remove recordings older than N days (optionally only archived ones) while keeping transcripts and minutes.

### Swappable speech models

Choose a local recognizer in **Settings → Speech model**. New desktop installations use the same default in both interface languages. If you selected a model in Settings, Tingo keeps that choice when you upgrade.

| Model | Best for |
|---|---|
| **X-ASR zh-en** (default) | English, Chinese or both in the same meeting, with automatic punctuation and capitalization |
| **SenseVoice** | English, Chinese, Japanese, Korean and Cantonese, including mixed-language meetings |
| **Paraformer-large** | Fast, low-memory transcription for Chinese meetings |
| **Fun-ASR-Nano** | Applying your hotwords, such as names and project codes, during transcription. Uses about 2 GB of memory |
| **Parakeet-TDT 0.6B v2** | English-only meetings, with automatic punctuation and capitalization |
| **Apple Speech** | macOS 26+: the system's on-device recognizer for English or Chinese, with language assets managed by macOS |

Speaker separation always uses Tingo's own voice model, whichever recognizer you pick.

#### Online recognition (third-party)

Below the local models, **Settings → Speech model** also offers **Online recognition (third-party)**. Local models stay the default, and recognition runs entirely on your computer unless you switch.

- **What it does**: each sentence cut out by VAD is sent as an audio clip to the service you configure, which returns the text. VAD, per-sentence timestamps, voiceprints and speaker clustering still run locally. Online models bring their own punctuation but don't return timestamps or speaker labels; Tingo adds those locally.
- **A much smaller download**: VAD and voiceprint models are about 30 MB in total. You don't need the roughly 644 MB local recognizer to use online recognition.
- **What it works with**: any OpenAI-compatible `POST {base_url}/audio/transcriptions` (multipart `file` + `model`, Bearer auth). A **SiliconFlow** preset is built in: Base URL `https://api.siliconflow.cn/v1`, default model `Qwen/Qwen3-ASR-1.7B`. You can also enter `TeleAI/TeleSpeechASR`, `FunAudioLLM/SenseVoiceSmall` or any other model name; **Custom (OpenAI-compatible)** takes any other service. The base URL must use `https://`; `http://` is accepted only for loopback (`localhost` / `127.0.0.1`).
- **Speed and cost**: in our test, Qwen/Qwen3-ASR-1.7B returned punctuated text for a 53-second Chinese meeting recording in about 1.3 seconds, at about ¥0.00022 per second (roughly ¥0.79 per hour).
- **Testing and switching back**: **Test connection** in Settings sends a short built-in speech sample (never your recordings) to verify the URL, key and model. Online recognition is available in the desktop app only (the Rust engine); the Python command line keeps these config fields but doesn't use them yet. To go back to local, click **Switch back to local** on the online card (or **Use** on any local model) — Tingo keeps the online settings, and the change takes effect on the next transcription.

<p align="center"><img src="docs/screenshots/en/online-recognition.png" width="620" alt="Settings: online recognition (third-party)"></p>
<p align="center"><img src="docs/screenshots/en/online-recording.png" width="820" alt="Recording page: online recognition audio upload notice"></p>

<p align="center"><img src="docs/screenshots/en/settings.png" width="820" alt="Settings: speech models"></p>

## Install

### Desktop app (recommended)

Choose the installer under Assets in the [latest GitHub release](https://github.com/tancheng33/tingo/releases/latest).

| Platform | Requirements | Installation |
| --- | --- | --- |
| Windows | Windows 10 version 1809 or later, or Windows 11 (x64) | Run `Tingo_x.y.z_x64-setup.exe`. SmartScreen may warn you because the installer is not yet code-signed. |
| Mac | Apple silicon, macOS 13 or later. System audio capture requires macOS 15 or later. | Open `Tingo_x.y.z_aarch64.dmg` and drag Tingo into Applications. The official Mac app has a Developer ID signature and Apple notarization. |

A short tour on first launch downloads X-ASR zh-en and the models for voice activity detection and speaker separation. The one-time download is about 644 MB from Hugging Face and GitHub or 645 MB via the China mirror. Downloads can resume after an interruption. Transcription then works fully offline.

The tour also checks permissions with a three-second recording, helps you connect an LLM and opens a sample meeting.

On macOS, the first recording asks for **Microphone** and **Screen & System Audio Recording** permission (the latter captures the other side of the call).

New versions are announced next to the version number in the sidebar. Download, let the signature check pass, then choose **Restart and update**; meetings, history and settings are preserved. On Mac, you can also replace the app with a newer DMG.

### Command line

The command-line version is built on Python (FunASR) and suits scripts and batch processing. It needs Python 3.11+ and ffmpeg:

```bash
brew install ffmpeg
uv tool install git+https://github.com/tancheng33/tingo      # or pipx install git+…
tingo doctor                                                 # check the environment
```

```bash
tingo record -t standup -w "Lin Zhou,signup funnel"   # record system audio + mic, Ctrl+C to stop, minutes follow
tingo run ~/Downloads/design-review.mp4                # process an existing recording or screen capture
tingo summarize ~/Documents/Tingo/2026-10-28_1400_retro -s "Lin Zhou,Chen Mo"   # regenerate after renaming speakers
tingo push ~/Documents/Tingo/2026-10-28_1400_retro     # share to a group chat
tingo ui                                               # open the GUI
```

Each meeting is a folder, by default under `~/Documents/Tingo/`, shared by the app and the command line. In the app, **Settings → Storage** moves the library to another folder without restarting: by default recordings, transcripts, minutes and history are copied to a new empty folder and verified, and the original stays in place. You can also just switch folders and switch back later. Speech models stay where they are.

```
2026-10-28_1400_signup-funnel-retro/
├── 录音.m4a          # recording, 16 kHz mono, about 30 MB per hour
├── 转写.md           # transcript
├── transcript.json   # structured transcript
└── 纪要.md           # minutes
```

## Connect an LLM

Transcription doesn't need an LLM; the minutes do. Pick one in Settings and test the connection:

| Choice | Notes |
|---|---|
| OpenAI, Claude, Gemini, DeepSeek, Qwen (Bailian) | Paste an API key. On a 76-minute meeting, DeepSeek V4 Flash writes the minutes in about 50 seconds |
| Local relays (Magpie, CC Switch) | Detected automatically when running; pick a model from the list |
| Local Ollama | Processing stays local and no key is needed. Local models have shorter contexts, so long meetings are summarized in parts and merged |
| Custom | Any OpenAI-compatible URL, or an Anthropic (Claude) API |

Some models only accept a fixed temperature (Kimi only accepts 1, for example). Tingo handles that automatically, and the temperature can be adjusted in Settings.

The config file is `~/.config/tingo/config.toml`; the environment variables `TINGO_LLM_BASE_URL`, `TINGO_LLM_API_KEY` and `TINGO_LLM_MODEL` work too.

Speech recognition lives in the same file (see *Online recognition (third-party)* above):

```toml
[asr]
language = "zh"
engine = "cloud"    # local (default, on-device model) | cloud (third-party online recognition)

[asr.cloud]
base_url = "https://api.siliconflow.cn/v1"
api_key = "sk-..."
model = "Qwen/Qwen3-ASR-1.7B"
```

The environment variables `TINGO_ASR_ENGINE`, `TINGO_ASR_BASE_URL`, `TINGO_ASR_MODEL` and `TINGO_ASR_API_KEY` work too.

## Privacy

- Tingo stores recordings and transcripts locally. By default, speech models run on your computer.
- If you switch to online recognition yourself, the audio clip of each sentence is sent to the service you configured; the minutes still go to your LLM as described below.
- When generating minutes, Tingo sends the **transcript text** to the LLM you configured. With a local Ollama model, that step also runs on your computer.
- You can send minutes to a group chat manually or configure Tingo to save them to an Obsidian vault automatically.
- The app's built-in server listens on 127.0.0.1 only. No analytics, no telemetry.

## How it works

```
Recording ─┬─ system audio (native capture) ─┐
           └─ microphone ──────────────────────┴─ 16 kHz mono, chunked at pauses while recording
                                                    │
         VAD → speech recognition (X-ASR zh-en on desktop by default) → punctuation if needed → CAM++ voiceprints
                                                    │
                 spectral clustering separates speakers (once per meeting, so labels stay consistent)
                                                    │
     LLM writes the minutes (long meetings in parts, then merged; dates resolved; a glossary fixes homophones)
                                                    │
          every fishbone citation is checked against the transcript → minutes → PDF / Obsidian / group chat
```

A few details:

- **The desktop app** uses a Tauri shell and a Rust core. [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) runs X-ASR zh-en locally. Speaker clustering was ported from the Python version and matches it on 93.6% of seconds. See the [earlier comparison of eight recognition engines](spike/sherpa/RESULTS.md) (in Chinese).
- **Speaker echo**: with speakers instead of headphones, the microphone picks up the other side again. Tingo ducks the microphone while the system audio has speech and uses it when the other side is quiet; when both talk at once, the local side is drowned out. **Headphones work best.**
- **Metadata isn't left to the model**: the date, duration and participants in the minutes are filled in by the program; the model only writes the content, so it can't make them up.
- **Reasoning models**: the thinking of DeepSeek-R1, Qwen3 and similar models is filtered out of the minutes.

## Compare tools and workflows

Check numbers, owners and deadlines against the same recording, then choose by platform and sharing needs.

- [Tingo vs Meetily, Otter, Feishu Minutes and Tongyi Tingwu](https://tancheng33.github.io/tingo/guides/meeting-tools.en.html)
- [How to record both sides of a Zoom or Tencent Meeting call](https://tancheng33.github.io/tingo/guides/record-online-meetings.en.html)
- [Turn a customer interview into notes you can verify](https://tancheng33.github.io/tingo/guides/interview-notes.en.html)
- [Save meeting notes and cause diagrams to Obsidian](https://tancheng33.github.io/tingo/guides/obsidian-meetings.en.html)
- [A two-minute Mandarin transcription benchmark on Apple M1 Pro](https://tancheng33.github.io/tingo/guides/transcription-benchmark.en.html)

## FAQ

**How do I record and transcribe a Zoom, Teams or Google Meet call?**
Hit record in Tingo. It captures the system audio (the other side) and your microphone at the same time; no BlackHole or other virtual audio device needed. You can also drop in recordings exported by the meeting app (m4a, mp4, mp3, wav, …).

**My computer has no microphone. Can I still record?**
Yes. If Tingo finds no microphone, the microphone toggle is disabled and it records system audio only — on a desktop with speakers this still captures the meeting app. A machine with neither a playback device nor a microphone cannot record.

**Is my audio uploaded?**
Not by default. Transcription and speaker separation run locally, and online recognition is off unless you turn it on. With online recognition, each sentence's audio clip is sent to the service you choose; when generating minutes, cloud models receive the transcript. To work offline, download the speech models and an Ollama model first.

**Does it write minutes and action items automatically?**
Yes: a one-line summary, topics, decisions, action items (owner, due date) and risks, each with a timestamp that plays the original words. Phrases like "next Wednesday" become actual dates.

**Which LLMs are supported?**
Any OpenAI-compatible API (OpenAI, Gemini, DeepSeek, Qwen, Kimi, Zhipu, local Ollama, …) and the Anthropic (Claude) API.

**Can it tell different speakers apart?**
Yes. If a speaker is misidentified, listen to individual clips in **Transcript**, select them and reassign them. You can also merge speakers. Regenerate existing minutes to reflect your corrections.

**Which languages does it understand?**
The default desktop model, X-ASR zh-en, recognizes English and Chinese in the same meeting without changing language settings. For Japanese, Korean or Cantonese, choose SenseVoice. You can write the minutes in English or Chinese regardless of the meeting's language.

**Does it run on Windows or Linux?**
The Windows x64 app records system audio and your microphone with WASAPI. Windows N needs the Media Feature Pack to compress recordings and import media. On Linux, the command line supports microphone recording.

## Known limitations

- The Mac app requires Apple silicon. System audio capture on Mac needs macOS 15 or later.
- Overlapping or similar voices can confuse speaker detection. Correct individual lines in **Transcript** and regenerate the minutes.
- Online recognition needs a working connection to the service you configure; if it fails mid-recording, switch back to a local model and transcribe the recovered recording again.
- With speakers, echo handling ducks the microphone rather than truly cancelling echo, so a word or two may be misrecognized at speaker changes.

## Roadmap

- [ ] Real acoustic echo cancellation (AEC), so speakers work as well as headphones
- [ ] Quick recording from the menu bar, with a reminder when a meeting app starts
- [ ] Export to Feishu Docs / DingTalk Docs

## Development

```bash
git clone https://github.com/tancheng33/tingo && cd tingo

# Command line / Python backend
uv sync
uv run pytest -m "not slow"          # unit tests that don't download models

# Interface (TypeScript + Vite), built into src/tingo/web and shared by the desktop app and `tingo ui`
cd app && pnpm install
pnpm dev                             # http://localhost:1420, API proxied to the backend on port 8765

# Desktop app (Tauri + Rust)
pnpm tauri dev                       # development window
pnpm tauri build                     # build .app / .dmg
cd engine && cargo test              # Rust core tests
cargo run --release --example serve -- <models dir> <recorder> 8765   # backend only, for pnpm dev
```

Official releases are built with `cd app && npm run release:mac`, then notarized and stapled; see [the macOS release guide](app/scripts/README.md). Regular source builds don't need a distribution certificate.

Issues and pull requests are welcome, in English or Chinese.

## Acknowledgements

- [X-ASR zh-en](https://huggingface.co/GilgameshWind/X-ASR-zh-en) for English and Chinese transcription
- [FunASR](https://github.com/modelscope/FunASR): speech recognition, VAD, punctuation and speaker models
- [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx): local inference in the desktop app
- [Tauri](https://tauri.app), [Excalidraw](https://excalidraw.com)
- [Meetily](https://github.com/Zackriya-Solutions/meetily), [Hyprnote](https://github.com/fastrepl/anarlog): ideas for local meeting assistants

## Former name

The project was first called jiyao (纪要, "minutes"). The old `jiyao` command, `JIYAO_*` environment variables, `~/.config/jiyao/` config folder and `~/Documents/jiyao/` meeting folder all keep working; no data needs to move.

## License

[MIT](LICENSE)
