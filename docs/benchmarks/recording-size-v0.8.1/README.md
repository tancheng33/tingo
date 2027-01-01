# Recording size in Tingo v0.8.1

The [measurements](mac.csv) cover **one finished M4A file** produced by the desktop recording engine on an Apple silicon Mac running macOS 27.0. We repeated a public, fictional meeting as input to make the test reproducible. A 60-minute input produced 21,788,109 bytes (21.79 MB). A different recording, system encoder, or OS version can change the result.

The guides use the target bitrate to estimate storage. At 48,000 bits per second, an hour of audio takes 48,000 × 3,600 ÷ 8 = 21,600,000 bytes before container overhead. One MB means 1,000,000 bytes.

| Input | Mac at 48 kb/s, estimated | Mac M4A, measured |
| --- | ---: | ---: |
| 2 min | 0.72 MB | 0.73 MB |
| 30 min | 10.80 MB | 10.90 MB |
| 60 min | 21.60 MB | 21.79 MB |

- [Mac encoder and mixdown](https://github.com/tancheng33/tingo/blob/587c78eeee14178e5210ea200598187ba96478e4/app/engine/src/record.rs#L461-L550)
- [Windows Media Foundation settings](https://github.com/tancheng33/tingo/blob/587c78eeee14178e5210ea200598187ba96478e4/app/engine/src/win.rs#L500-L526) target 12,000 bytes per second, or 43.2 MB an hour. The Windows figure is an estimate only.

Temporary WAV tracks need extra space during capture and mixing. The estimate excludes models, transcripts, notes, exports, imported files and backups. Do not use this estimate as the minimum free space needed to record.

## Repeat the Mac measurement

Run from a clone of Tingo that contains the v0.8.1 commit. This requires the desktop Rust build dependencies, FFmpeg and the system AAC encoder. The commands write a temporary working copy and use only the bundled sample. Keep the 120-second PCM clip separate from the temporary mic tracks that the mixdown function consumes.

```sh
set -eu
tmp=$(mktemp -d)
echo "$tmp"
git archive 587c78eeee14178e5210ea200598187ba96478e4 app/engine src/tingo/sample | tar -xf - -C "$tmp"
cd "$tmp/app/engine"
ffmpeg -v error -i ../../src/tingo/sample/录音.m4a -ar 16000 -ac 1 -c:a pcm_s16le -t 120 sample.wav
for n in 2 30 60; do
  mkdir "$n"
  ffmpeg -v error -stream_loop -1 -i sample.wav -t "$((n*60))" -ar 16000 -ac 1 -c:a pcm_s16le "$n/mic.wav"
  ffprobe -v error -show_entries stream=duration,sample_rate,channels -of compact "$n/mic.wav"
done
cat > examples/measure.rs <<'RS'
fn main() {
    for name in ["2", "30", "60"] {
        let dir = std::path::Path::new(name);
        let output = dir.join("meeting.m4a");
        tingo_engine::record::mixdown(dir, &output).unwrap();
        println!("{name} min, {} bytes", std::fs::metadata(output).unwrap().len());
    }
}
RS
cargo run --release --locked --example measure
```

The input is mono 16-bit PCM at 16 kHz. The three clips contain 1,920,000, 28,800,000 and 57,600,000 samples respectively. This measures the storage cost of encoding a fixed signal. It does not test microphone quality, speaker separation, transcription accuracy or live recording limits.

## Reading the calculator

The [Chinese](zh-320.png) and [English](en-320.png) mobile views show five one-hour meetings a week. Over four weeks the same schedule totals 1,200 minutes. At the target bitrates the final files would take about 432 MB on Mac and 864 MB on Windows.
