//! 分段转写：把音频按停顿切成 10～30 秒逐段识别，最后统一聚类说话人。
//! 录音中（边录边转）和处理已有文件共用；Python 版 live.py 的移植。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::asr::{Engine, Segment, SR};
use sherpa_onnx::VoiceActivityDetector;
use crate::audio::{
    duck_mix_default, find_cut, find_live_cut, GrowingWav, NoiseFloor, LIVE_MAX_CHUNK_S, LIVE_MIN_CHUNK_S, MAX_CHUNK_S, MIN_CHUNK_S, SEARCH_S,
};
use crate::cluster::cluster;

mod turns;
use crate::transcript::{Sentence, Transcript};

const MIX_MARGIN_S: f64 = 1.0; // 混音时往前多读一点，让"让路"的保持时间跨片段连续
const LOOKAHEAD_S: f64 = 0.2; // 文件末尾先不处理，留给"提前关麦克风"看后面的数据
const LIVE_STEP_S: f64 = 0.25; // 边录边转：攒够这么多新音频就混一次、看看能不能切
const LIVE_POLL: Duration = Duration::from_millis(250);
/// 单独一句话和某位说话人的声纹余弦相似度到这里就算同一个人。
/// 实测同一个人的两句话多在 0.5～0.8，不同人 95% 在 0.42 以下；定高了一个人说几句就会被编成好几位。
/// 录音中先按它临时编号，每出新句子再用 [`cluster`] 整场重新聚类改正（见 [`LIVE_RECLUSTER`]）。
const SAME_SPEAKER: f32 = 0.45;
/// 不足一个声纹小窗（1.5 秒）的句子，比如「好吧」「你好」，声纹很不稳，和本人的相似度常常只有 0～0.2：
/// 像谁就归谁，都不像就沿用上一句的说话人，不能凭它多编出一位。
const MIN_VOICE_MS: u64 = 1500;
/// 录音中整场重新聚类说话人的最短间隔；聚类耗时（15 分钟的会约 0.13 秒）长了就按耗时的 5 倍拉开，不拖慢出字
const LIVE_RECLUSTER: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct Timings {
    pub tail_s: f64,
    pub cluster_s: f64,
    pub segments: usize,
    /// 边录边转：一句话说完到识别出来的平均、最长延迟（秒）
    pub live_lag_avg_s: f64,
    pub live_lag_max_s: f64,
}

#[derive(Default)]
pub struct Chunker {
    pending: Vec<f32>,
    pending_start: f64, // pending 第一个样本对应的秒数
    pub segments: Vec<Segment>,
    pub timings: Timings,
    /// 边录边转：遇到停顿就切（见 [`find_live_cut`]），而不是攒 10～30 秒
    live: bool,
    /// 已经切走的样本数（pending 第一个样本的绝对位置），和静音检测的位置对齐用
    drained: usize,
    /// 挡掉没人说话时从底噪里识别出的字
    noise: NoiseFloor,
}

impl Chunker {
    pub fn feed(&mut self, audio: &[f32]) {
        self.pending.extend_from_slice(audio);
        self.noise.feed(audio);
    }

    pub fn processed_s(&self) -> f64 {
        self.pending_start
    }

    /// 去掉不像有人说话的段（见 [`NoiseFloor`]）：没人说话时自动增益把底噪、键盘声拉上来，识别出的"嗯""好的"之类。
    /// `chunk` 是这几段所在的原始音频，从 `offset_ms` 开始。
    fn drop_noise(&self, mut segs: Vec<Segment>, chunk: &[f32], offset_ms: u64) -> Vec<Segment> {
        let at = |ms: u64| ((ms.saturating_sub(offset_ms) as usize) * SR / 1000).min(chunk.len());
        segs.retain(|g| {
            let audio = &chunk[at(g.start_ms)..at(g.end_ms).max(at(g.start_ms))];
            self.noise.keep_transcript(g.start_ms, g.end_ms, audio, &g.text)
        });
        segs
    }

    /// 从待处理音频里切出下一段；不够长或找不到合适的切点时返回 None。
    pub fn next_chunk(&mut self, last: bool) -> Option<(Vec<f32>, f64)> {
        let min_len = if last {
            (0.3 * SR as f64) as usize
        } else {
            (MIN_CHUNK_S * SR as f64) as usize
        };
        if self.pending.len() < min_len {
            return None;
        }
        if self.live && !last {
            let max = (LIVE_MAX_CHUNK_S * SR as f64) as usize;
            let window = &self.pending[..self.pending.len().min(max)];
            let cut = find_live_cut(window, LIVE_MIN_CHUNK_S, LIVE_MAX_CHUNK_S)?;
            return Some(self.take(cut));
        }
        // 每段最长 MAX_CHUNK_S：处理落后时也不会攒出一个巨大的段
        let max = (MAX_CHUNK_S * SR as f64) as usize;
        let window = &self.pending[..self.pending.len().min(max)];
        let over = self.pending.len() > window.len();
        let cut = if last && !over {
            self.pending.len()
        } else {
            find_cut(
                window,
                last || over || window.len() >= max,
                MIN_CHUNK_S,
                SEARCH_S,
            )?
        };
        Some(self.take(cut))
    }

    /// 切走 pending 的前 `cut` 个样本，返回这段和它的起始秒数
    fn take(&mut self, cut: usize) -> (Vec<f32>, f64) {
        let chunk: Vec<f32> = self.pending.drain(..cut).collect();
        let offset = self.pending_start;
        self.pending_start += cut as f64 / SR as f64;
        self.drained += cut;
        (chunk, offset)
    }

    pub fn transcribe(&mut self, engine: &Engine, chunk: &[f32], offset_s: f64) -> Result<Vec<Segment>, String> {
        let offset_ms = (offset_s * 1000.0).round() as u64;
        let segs = self.drop_noise(engine.transcribe(chunk, offset_ms)?, chunk, offset_ms);
        self.segments.extend(segs.iter().cloned());
        Ok(segs)
    }

    pub fn duration_ms(&self) -> u64 {
        ((self.pending_start + self.pending.len() as f64 / SR as f64) * 1000.0).round() as u64
    }

    /// 全部声纹统一聚类，得到说话人编号全场一致的转写。
    pub fn assemble(&mut self, source: &Path) -> Transcript {
        let t = Instant::now();
        let labels = clustered_windows(&self.segments);
        let mut winners = majority_votes(&labels);
        turns::refine(&mut self.segments, &mut winners, &labels);
        let speaker = assign_short_turns(&self.segments, winners);
        let first = speaker.iter().flatten().next().copied().unwrap_or(0);
        self.timings.cluster_s = t.elapsed().as_secs_f64();
        self.timings.segments = self.segments.len();
        Transcript {
            source: source.to_string_lossy().into_owned(),
            duration_ms: self.duration_ms(),
            speaker_names: Default::default(),
            sentences: self
                .segments
                .iter()
                .zip(speaker)
                .map(|(seg, spk)| Sentence {
                    speaker: spk.unwrap_or(first),
                    start_ms: seg.start_ms,
                    end_ms: seg.end_ms,
                    text: seg.text.clone(),
                })
                .collect(),
        }
    }
}

/// 这一段够不够长，声纹能不能用来认出一位新的说话人（见 [`MIN_VOICE_MS`]）
fn has_voice(seg: &Segment) -> bool {
    !seg.embeddings.is_empty() && seg.end_ms.saturating_sub(seg.start_ms) >= MIN_VOICE_MS
}

/// 全部声纹统一聚类，给每段编说话人：每段取段内小窗的多数，按首次开口的先后编号（第一个开口的是 0）。
/// 太短的段（见 [`MIN_VOICE_MS`]）不参与聚类，归给声音最像的一位，都不像就归给前一段，开头的归给第一位；
/// 整场都没有够长的段时是 None。
fn segment_speakers(segments: &[Segment]) -> Vec<Option<usize>> {
    // A live preview retains its original line count until recording stops.
    let labels = clustered_windows(segments);
    assign_short_turns(segments, majority_votes(&labels))
}

fn clustered_windows(segments: &[Segment]) -> Vec<Vec<usize>> {
    let emb: Vec<_> = segments.iter().filter(|s| has_voice(s))
        .flat_map(|s| s.embeddings.iter().cloned()).collect();
    let mut labels = cluster(&emb).into_iter();
    segments.iter().map(|seg| {
        if has_voice(seg) {
            labels.by_ref().take(seg.embeddings.len()).collect()
        } else {
            Vec::new()
        }
    }).collect()
}

fn majority_votes(labels: &[Vec<usize>]) -> Vec<Option<usize>> {
    labels.iter().map(|windows| {
        let mut votes = std::collections::BTreeMap::<usize, usize>::new();
        for &label in windows {
            *votes.entry(label).or_default() += 1;
        }
        votes.into_iter().max_by_key(|&(label, n)| (n, std::cmp::Reverse(label))).map(|(label, _)| label)
    }).collect()
}

fn assign_short_turns(segments: &[Segment], mut speaker: Vec<Option<usize>>) -> Vec<Option<usize>> {
    let mut voices = LiveSpeakers::default();
    voices.reset(segments, &speaker);
    let mut last = speaker.iter().flatten().next().copied();
    for (s, seg) in speaker.iter_mut().zip(segments) {
        if s.is_none() {
            *s = voices.closest(&seg.embeddings).or(last);
        }
        last = *s;
    }
    // 按首次出现的先后重新编号（第一个开口的是说话人1），和 FunASR 一致
    let mut order: Vec<usize> = Vec::new();
    for s in speaker.iter().flatten() {
        if !order.contains(s) {
            order.push(*s);
        }
    }
    speaker.iter().map(|s| s.map(|l| order.iter().position(|&o| o == l).unwrap())).collect()
}

/// 分段转写一段完整音频（16 kHz 单声道）。
pub fn transcribe_samples(
    engine: &Engine,
    audio: &[f32],
    source: &Path,
    progress: impl FnMut(f64),
) -> Result<Transcript, String> {
    transcribe_segments(engine, audio, source, progress).map(|(t, _)| t)
}

pub(crate) fn transcribe_segments(
    engine: &Engine,
    audio: &[f32],
    source: &Path,
    mut progress: impl FnMut(f64),
) -> Result<(Transcript, Vec<Segment>), String> {
    let total = audio.len() as f64 / SR as f64;
    let mut c = Chunker::default();
    c.feed(audio);
    while let Some((chunk, offset)) = c.next_chunk(false).or_else(|| c.next_chunk(true)) {
        c.transcribe(engine, &chunk, offset)?;
        if total > 0.0 {
            progress((c.processed_s() / total).min(1.0));
        }
    }
    Ok((c.assemble(source), c.segments))
}

/// 录音进行中读取录音组件正在写的音轨，边录边转。
pub struct LiveTranscriber {
    inner: Arc<Mutex<LiveState>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

struct LiveState {
    tracks: Vec<(String, GrowingWav)>,
    mixed_until: f64,
    chunker: Chunker,
    /// 静音检测：找出每句话在哪结束，说完就切；加载失败时退回按音量找停顿
    vad: Option<VoiceActivityDetector>,
    vad_fed: usize,
    speech_ends: Vec<usize>,
    lines: Vec<LiveLine>,
    speakers: LiveSpeakers,
    /// 整场重新聚类改过前面句子的说话人就加一，界面据此整场重取
    speaker_rev: u64,
    /// 上次整场聚类：当时有几段、什么时候、花了多久
    clustered: usize,
    clustered_at: Option<Instant>,
    cluster_cost: Duration,
    /// 每句从说完到识别出来用了几秒
    lags: Vec<f64>,
    error: Option<String>,
}

/// 录音中实时显示的一句
#[derive(Clone, Debug, PartialEq)]
pub struct LiveLine {
    pub start_ms: u64,
    /// 临时说话人编号（第一个开口的是 0）；太短提不出声纹时沿用上一句
    pub speaker: Option<usize>,
    pub text: String,
}

/// 每位说话人记下声纹（单位向量）之和，方向就是平均声纹。录音中逐句编号、聚类后归置短句都用它
#[derive(Default)]
struct LiveSpeakers {
    centroids: Vec<Vec<f32>>,
}

impl LiveSpeakers {
    /// 声音最像的一位；都不够像（见 [`SAME_SPEAKER`]）时 None
    fn closest(&self, embeddings: &[Vec<f32>]) -> Option<usize> {
        let sum = unit_sum(embeddings.iter())?;
        self.centroids
            .iter()
            .enumerate()
            .map(|(i, c)| (i, cosine(c, &sum)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .filter(|(_, sim)| *sim >= SAME_SPEAKER)
            .map(|(i, _)| i)
    }

    /// 给一句话编号，都不像时算新的一位。太短的句子不会新编一位，也不影响已有的平均声纹；
    /// 认不出时 None，由调用方沿用上一句
    fn assign(&mut self, seg: &Segment) -> Option<usize> {
        let known = self.closest(&seg.embeddings);
        if !has_voice(seg) {
            return known;
        }
        let sum = unit_sum(seg.embeddings.iter())?;
        match known {
            Some(i) => {
                for (c, v) in self.centroids[i].iter_mut().zip(&sum) {
                    *c += v;
                }
                Some(i)
            }
            None => {
                self.centroids.push(sum);
                Some(self.centroids.len() - 1)
            }
        }
    }

    /// 按整场聚类的结果重建每位说话人的声纹（只用够长的段）
    fn reset(&mut self, segments: &[Segment], speaker: &[Option<usize>]) {
        let k = speaker.iter().flatten().max().map_or(0, |m| m + 1);
        self.centroids = (0..k)
            .map(|i| {
                let of_i = segments.iter().zip(speaker).filter(|(g, s)| **s == Some(i) && has_voice(g)).flat_map(|(g, _)| &g.embeddings);
                unit_sum(of_i).unwrap_or_default()
            })
            .collect();
    }
}

/// 一组声纹各自归一化后相加；没有声纹时 None
fn unit_sum<'a>(embeddings: impl Iterator<Item = &'a Vec<f32>>) -> Option<Vec<f32>> {
    let mut sum: Option<Vec<f32>> = None;
    for e in embeddings {
        let n = norm(e);
        let acc = sum.get_or_insert_with(|| vec![0.0; e.len()]);
        for (a, v) in acc.iter_mut().zip(e) {
            *a += v / n;
        }
    }
    sum
}

fn norm(v: &[f32]) -> f32 {
    v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9)
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>() / (norm(a) * norm(b))
}

impl LiveState {
    /// 边录边转的下一段：在刚说完的那句话后面一点切（句尾留 0.15 秒静音），这样说完一两秒就能出字；
    /// 一直没人说话就把静音切掉；一直在说、没有停顿时攒到 12 秒强制切。
    fn next_live_chunk(&mut self) -> Option<(Vec<f32>, f64)> {
        let Some(vad) = &self.vad else { return self.chunker.next_chunk(false) };
        let c = &mut self.chunker;
        let total = c.drained + c.pending.len();
        // 静音检测也看放大后的声音：新来的音频连同前面约 1 秒一起算增益，只喂新的部分
        let new_from = self.vad_fed.saturating_sub(c.drained).min(c.pending.len());
        let ctx = new_from.saturating_sub(SR);
        let leveled = crate::audio::agc(&c.pending[ctx..]);
        for part in leveled[new_from - ctx..].chunks(512) {
            vad.accept_waveform(part);
        }
        self.vad_fed = total;
        while let Some(seg) = vad.front() {
            self.speech_ends.push(seg.start().max(0) as usize + seg.n().max(0) as usize);
            vad.pop();
        }
        let tail = (0.15 * SR as f64) as usize;
        let min = SR / 2;
        if let Some(cut) = self.speech_ends.iter().rev().map(|e| (e + tail).min(total)).find(|&e| e >= c.drained + min) {
            self.speech_ends.retain(|&e| e > cut);
            return Some(c.take(cut - c.drained));
        }
        let pending = c.pending.len();
        if !vad.detected() && self.speech_ends.is_empty() && pending >= 3 * SR {
            // 没人说话：留最后半秒（可能是刚开口），前面的静音直接切走
            return Some(c.take(pending - SR / 2));
        }
        let max = (LIVE_MAX_CHUNK_S * SR as f64) as usize;
        if pending >= max {
            let cut = find_cut(&c.pending[..max], true, LIVE_MAX_CHUNK_S, 3.0)?;
            self.speech_ends.retain(|&e| e > c.drained + cut);
            return Some(c.take(cut));
        }
        None
    }

    /// 刚识别出的几段：编上临时说话人，记下说完到识别出来的延迟
    fn add_lines(&mut self, segs: &[Segment]) {
        let now = self.tracks.iter_mut().map(|(_, t)| t.seconds()).fold(f64::INFINITY, f64::min);
        for g in segs {
            if now.is_finite() {
                self.lags.push((now - g.end_ms as f64 / 1000.0).max(0.0));
            }
            let speaker = self
                .speakers
                .assign(g)
                .or_else(|| self.lines.last().and_then(|l| l.speaker))
                // 一开口就是短句：先算第一位，后面够长的第一句也会编成这一位
                .or(Some(0));
            self.lines.push(LiveLine { start_ms: g.start_ms, speaker, text: g.text.clone() });
        }
    }

    /// 该整场重新聚类了吗：有新的句子、声纹够聚类（太少时 [`cluster`] 只会归成一人），离上次够久
    fn recluster_due(&self) -> bool {
        let segs = &self.chunker.segments;
        segs.len() > self.clustered
            && segs.iter().filter(|g| has_voice(g)).map(|g| g.embeddings.len()).sum::<usize>() >= 20
            && self.clustered_at.is_none_or(|t| t.elapsed() >= LIVE_RECLUSTER.max(self.cluster_cost * 5))
    }

    /// 用整场聚类的结果（`speaker` 对应前 `speaker.len()` 段）改正各句的说话人；聚类期间新出的几句按新声纹重新归类
    fn apply_speakers(&mut self, speaker: &[Option<usize>], cost: Duration) {
        let segs = &self.chunker.segments;
        self.speakers.reset(&segs[..speaker.len()], speaker);
        let (mut changed, mut prev) = (false, None);
        for (i, line) in self.lines.iter_mut().enumerate() {
            let spk = match speaker.get(i) {
                Some(s) => *s,
                None => self.speakers.assign(&segs[i]).or(prev),
            };
            changed |= line.speaker != spk;
            line.speaker = spk;
            prev = spk;
        }
        self.speaker_rev += changed as u64;
        self.clustered = speaker.len();
        self.clustered_at = Some(Instant::now());
        self.cluster_cost = cost;
    }
}

impl LiveState {
    fn mix_new(&mut self, last: bool) {
        let avail = self
            .tracks
            .iter_mut()
            .map(|(_, t)| t.seconds())
            .fold(f64::INFINITY, f64::min);
        if !avail.is_finite() {
            return;
        }
        let commit_end = if last { avail } else { avail - LOOKAHEAD_S };
        if commit_end - self.mixed_until < if last { 0.05 } else { LIVE_STEP_S } {
            return;
        }
        let margin = MIX_MARGIN_S.min(self.mixed_until);
        let start = self.mixed_until - margin;
        let mut parts: Vec<(String, Vec<f32>)> = self
            .tracks
            .iter_mut()
            .map(|(name, t)| (name.clone(), t.read(start, avail)))
            .collect();
        let mixed = if parts.len() == 2 {
            let mic = parts.iter().position(|(n, _)| n == "mic").unwrap_or(1);
            let mic = parts.remove(mic).1;
            duck_mix_default(&parts[0].1, &mic)
        } else {
            parts.pop().map(|p| p.1).unwrap_or_default()
        };
        let a = (margin * SR as f64).round() as usize;
        let b = (((commit_end - start) * SR as f64).round() as usize).min(mixed.len());
        if b <= a {
            return;
        }
        self.chunker.feed(&mixed[a..b]);
        // 按实际拿到的样本数推进，两路长度差几个样本也不会累积漂移
        self.mixed_until = start + b as f64 / SR as f64;
    }
}

impl LiveTranscriber {
    /// `sources` 是实际在录的音轨名（"system" / "mic"），文件在 `dir/<名字>.wav`。
    pub fn start(engine: Arc<Engine>, dir: &Path, sources: &[String]) -> Self {
        let state = LiveState {
            tracks: sources
                .iter()
                .map(|s| (s.clone(), GrowingWav::new(dir.join(format!("{s}.wav")))))
                .collect(),
            mixed_until: 0.0,
            chunker: Chunker { live: true, ..Default::default() },
            vad: engine.live_vad(),
            vad_fed: 0,
            speech_ends: Vec::new(),
            lines: Vec::new(),
            speakers: LiveSpeakers::default(),
            speaker_rev: 0,
            clustered: 0,
            clustered_at: None,
            cluster_cost: Duration::ZERO,
            lags: Vec::new(),
            error: None,
        };
        let inner = Arc::new(Mutex::new(state));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (inner, stop) = (inner.clone(), stop.clone());
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    if !step(&inner, &engine, false) & !recluster(&inner) {
                        std::thread::sleep(LIVE_POLL);
                    }
                }
            })
        };
        Self {
            inner,
            stop,
            thread: Some(thread),
        }
    }

    /// 最近识别出的几句，给界面实时显示。
    pub fn recent(&self, n: usize) -> Vec<LiveLine> {
        let s = self.inner.lock().unwrap();
        s.lines[s.lines.len().saturating_sub(n)..].to_vec()
    }

    /// 从第 `from` 句起的全部句子、总句数和说话人版本：界面只取新增的，长会议也不用每次传整场。
    /// 界面手里的说话人版本 `rev` 已经过时（整场重新聚类改过前面的句子）时从头给。
    pub fn lines_from(&self, from: usize, rev: u64) -> (Vec<LiveLine>, usize, u64) {
        let s = self.inner.lock().unwrap();
        let from = if rev == s.speaker_rev { from.min(s.lines.len()) } else { 0 };
        (s.lines[from..].to_vec(), s.lines.len(), s.speaker_rev)
    }

    /// 从第 `from` 句起新出的句子和总句数，不管说话人版本：实时纪要只要新说的话，
    /// 前面的句子重新聚类改了说话人编号也不用重新整理
    pub fn new_lines(&self, from: usize) -> (Vec<LiveLine>, usize) {
        let s = self.inner.lock().unwrap();
        (s.lines[from.min(s.lines.len())..].to_vec(), s.lines.len())
    }

    /// 到目前为止识别出了多少句（有没有新出文字，自动结束录音时用来判断有没有人说话）。
    pub fn line_count(&self) -> usize {
        let s = self.inner.lock().unwrap();
        s.lines.iter().filter(|l| !l.text.trim().is_empty()).count()
    }

    /// 录音停止后调用：处理剩下的几秒，统一聚类，返回完整转写。
    pub fn finish(self, engine: &Engine, source: &Path) -> Result<(Transcript, Timings), String> {
        self.finish_segments(engine, source).map(|(tr, timings, _)| (tr, timings))
    }

    pub(crate) fn finish_segments(
        mut self,
        engine: &Engine,
        source: &Path,
    ) -> Result<(Transcript, Timings, Vec<Segment>), String> {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            t.join().map_err(|_| {
                crate::i18n::tr("边录边转线程异常退出", "The live transcription thread crashed").to_string()
            })?;
        }
        let t = Instant::now();
        loop {
            let mut s = self.inner.lock().unwrap();
            if let Some(e) = s.error.take() {
                return Err(e);
            }
            s.mix_new(true);
            let Some((chunk, offset)) = s.chunker.next_chunk(true) else {
                break;
            };
            let segs = s.chunker.transcribe(engine, &chunk, offset)?;
            s.lines.extend(segs.into_iter().map(|g| LiveLine { start_ms: g.start_ms, speaker: None, text: g.text }));
        }
        let mut s = self.inner.lock().unwrap();
        let tail_s = t.elapsed().as_secs_f64();
        let tr = s.chunker.assemble(source);
        let mut timings = std::mem::take(&mut s.chunker.timings);
        timings.tail_s = tail_s;
        if !s.lags.is_empty() {
            timings.live_lag_avg_s = s.lags.iter().sum::<f64>() / s.lags.len() as f64;
            timings.live_lag_max_s = s.lags.iter().copied().fold(0.0, f64::max);
        }
        Ok((tr, timings, std::mem::take(&mut s.chunker.segments)))
    }
}

/// 到时候了就整场重新聚类说话人，改正前面各句的临时编号；返回是否聚了类。聚类时不持锁。
fn recluster(inner: &Mutex<LiveState>) -> bool {
    let segs = {
        let s = inner.lock().unwrap();
        if !s.recluster_due() {
            return false;
        }
        s.chunker.segments.clone()
    };
    let t = Instant::now();
    let speaker = segment_speakers(&segs);
    inner.lock().unwrap().apply_speakers(&speaker, t.elapsed());
    true
}

/// 读新数据、必要时切一段识别；返回这一步是否处理了一段。
fn step(inner: &Mutex<LiveState>, engine: &Engine, last: bool) -> bool {
    let job = {
        let mut s = inner.lock().unwrap();
        if s.error.is_some() { return false; }
        s.mix_new(last);
        if last { s.chunker.next_chunk(true) } else { s.next_live_chunk() }
    };
    let Some((chunk, offset)) = job else {
        return false;
    };
    // 识别时不持锁：界面取实时文字不用等
    let offset_ms = (offset * 1000.0).round() as u64;
    let segs = engine.transcribe(&chunk, offset_ms);
    let mut s = inner.lock().unwrap();
    let segs = match segs { Ok(g) => s.chunker.drop_noise(g, &chunk, offset_ms), Err(e) => { s.error = Some(e); return false; } };
    s.add_lines(&segs);
    s.chunker.segments.extend(segs);
    true
}

pub fn wav_path(dir: &Path, source: &str) -> PathBuf {
    dir.join(format!("{source}.wav"))
}

#[cfg(test)]
mod live_tests {
    use super::*;

    #[test]
    fn weak_phrases_need_both_voicing_and_distinct_text() {
        // 前后 4 秒是底噪，中间 2 秒音量仅高 6 dB。也覆盖切段后的非零偏移。
        let mut audio: Vec<_> = (0..10 * SR)
            .map(|i| (i as f32 * 180.0 * std::f32::consts::TAU / SR as f32).sin() * 0.002)
            .collect();
        for v in &mut audio[4 * SR..6 * SR] {
            *v *= 2.0;
        }
        let mut c = Chunker::default();
        c.feed(&audio);
        let keep = |text: &str, start_ms: u64, len: u64, chunk: &[f32]| {
            let line = Segment { text: text.into(), start_ms, end_ms: start_ms + len, embeddings: vec![], turn_breaks: vec![] };
            !c.drop_noise(vec![line], chunk, 3000).is_empty()
        };
        let chunk = &audio[3 * SR..8 * SR];
        assert!(keep("合同下周再看。", 4000, 2000, chunk));
        assert!(!keep("合同下周再看。", 4000, 900, chunk));
        assert!(!keep("嗯，嗯，嗯。", 4000, 2000, chunk));
        assert!(!keep("OK, ok!", 4000, 2000, chunk));
        assert!(!keep("合同下周再看。", 6200, 1700, chunk));
        assert!(!keep("合同下周再看。", 4000, 2000, &vec![0.; chunk.len()]));
    }

    #[test]
    fn live_speakers_reuse_close_voices_and_split_distinct_ones() {
        let mut s = LiveSpeakers::default();
        let a = vec![1.0, 0.0, 0.0];
        let b = vec![0.0, 1.0, 0.0];
        assert_eq!(s.assign(&seg(2000, vec![a.clone()])), Some(0));
        assert_eq!(s.assign(&seg(2000, vec![b.clone()])), Some(1));
        // 同一个人的声音略有变化，仍归到第一位
        assert_eq!(s.assign(&seg(2000, vec![vec![0.95, 0.1, 0.05], a.clone()])), Some(0));
        assert_eq!(s.assign(&seg(2000, vec![vec![0.6, 0.0, 0.8]])), Some(0));
        assert_eq!(s.assign(&seg(2000, vec![b])), Some(1));
        // 太短提不出声纹：不编号，由调用方沿用上一句
        assert_eq!(s.assign(&seg(300, vec![])), None);
    }

    fn seg(ms: u64, embeddings: Vec<Vec<f32>>) -> Segment {
        Segment { start_ms: 0, end_ms: ms, text: String::new(), embeddings, turn_breaks: vec![] }
    }

    #[test]
    fn short_sentences_never_add_a_speaker() {
        let (a, b, odd) = (vec![1.0, 0.0, 0.0], vec![0.0, 1.0, 0.0], vec![0.0, 0.0, 1.0]);
        let mut s = LiveSpeakers::default();
        // 一开口就是短句：还没有说话人，不编号
        assert_eq!(s.assign(&seg(900, vec![odd.clone()])), None);
        assert_eq!(s.assign(&seg(3000, vec![a.clone()])), Some(0));
        assert_eq!(s.assign(&seg(3000, vec![b.clone()])), Some(1));
        // 短句像谁归谁，都不像就不编号；同样的声音说得够长才算新的一位
        assert_eq!(s.assign(&seg(900, vec![a.clone()])), Some(0));
        assert_eq!(s.assign(&seg(900, vec![odd.clone()])), None);
        assert_eq!(s.assign(&seg(3000, vec![odd.clone()])), Some(2));

        // 整场聚类也一样：开头和中间的杂音短句不多出说话人，像第二位的短句归给第二位
        let long = |v: &Vec<f32>| seg(9000, vec![v.clone(); 30]);
        let all = [seg(900, vec![odd.clone()]), long(&a), seg(900, vec![odd.clone()]), seg(900, vec![b.clone()]), long(&b), seg(900, vec![odd])];
        assert_eq!(segment_speakers(&all), [0, 0, 0, 1, 1, 1].map(Some));
        // 整场只有短句：聚不出来，由调用方当成一个人
        assert_eq!(segment_speakers(&all[..1]), [None]);
    }

    #[test]
    fn recluster_fixes_earlier_lines_and_bumps_revision() {
        let seg = |e: Vec<f32>| seg(2000, vec![e]);
        let (a, b) = (vec![1.0, 0.0, 0.0], vec![0.0, 1.0, 0.0]);
        let mut s = LiveState {
            tracks: Vec::new(),
            mixed_until: 0.0,
            chunker: Chunker::default(),
            vad: None,
            vad_fed: 0,
            speech_ends: Vec::new(),
            lines: Vec::new(),
            speakers: LiveSpeakers::default(),
            speaker_rev: 0,
            clustered: 0,
            clustered_at: None,
            cluster_cost: Duration::ZERO,
            lags: Vec::new(),
            error: None,
        };
        // 临时编号分得太碎：两个人被编成了 4 位
        let segs = vec![seg(a.clone()), seg(b.clone()), seg(vec![0.6, 0.0, 0.8]), seg(vec![0.0, 0.8, 0.6]), Segment { embeddings: vec![], ..seg(a.clone()) }];
        s.lines = (0..5).map(|i| LiveLine { start_ms: i, speaker: Some(i as usize), text: String::new() }).collect();
        s.chunker.segments = segs;
        // 整场聚类只覆盖前 3 段，后两段是聚类期间新出的：按新声纹归类，提不出声纹的沿用上一句
        s.apply_speakers(&[Some(0), Some(1), Some(0)], Duration::ZERO);
        assert_eq!(s.lines.iter().map(|l| l.speaker).collect::<Vec<_>>(), [Some(0), Some(1), Some(0), Some(1), Some(1)]);
        assert_eq!((s.speaker_rev, s.clustered), (1, 3));
        // 结果没变就不加版本
        s.apply_speakers(&[Some(0), Some(1), Some(0), Some(1), Some(1)], Duration::ZERO);
        assert_eq!(s.speaker_rev, 1);
    }
}
