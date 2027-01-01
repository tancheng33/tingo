//! 识别引擎：sherpa-onnx 运行识别模型 + Silero VAD + CT-Transformer 标点 + CAM++ 声纹。
//! 默认使用中英双语 X-ASR zh-en。其他引擎见 [`AsrKind`]。
//!
//! 按检测到的语音段识别，用滑动小窗提取声纹。X-ASR 另外保留自然停顿的时间，
//! 方便在长段落里确认说话人交接的位置。

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use sherpa_onnx::{
    OfflinePunctuation, OfflinePunctuationConfig, OfflinePunctuationModelConfig, OfflineRecognizer,
    OfflineRecognizerConfig, OnlineRecognizer, OnlineRecognizerConfig, SpeakerEmbeddingExtractor,
    SpeakerEmbeddingExtractorConfig, VadModelConfig, VoiceActivityDetector,
};

use crate::i18n::tr;

mod hotwords;
mod timing;

pub const SR: usize = 16000;

/// X-ASR 的文件（1.92 秒一块的流式模型：几个版本里最准的，延迟对逐段识别无所谓）
pub const XASR_FILES: [&str; 4] = ["encoder-1920ms.onnx", "decoder-1920ms.onnx", "joiner-1920ms.onnx", "tokens.txt"];

// Non-streaming INT8 package. File order is also the transducer load order.
const COMPACT_FILES: [&str; 4] = [
    "encoder-epoch-99-avg-1.int8.onnx",
    "decoder-epoch-99-avg-1.onnx",
    "joiner-epoch-99-avg-1.int8.onnx",
    "tokens.txt",
];

/// 识别模型共用 VAD 和声纹模型，只有部分引擎需要独立标点模型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AsrKind {
    Paraformer,
    SenseVoice,
    FunAsrNano,
    AppleSpeech,
    /// NVIDIA Parakeet-TDT 0.6B v2：只认英文
    Parakeet,
    /// X-ASR-zh-en（上海交大等）：中英双语的流式 Zipformer，自带标点和大小写
    XAsr,
    /// 每句话整体解码的中英双语模型，INT8 权重，自带标点。
    XAsrInt8,
}

impl AsrKind {
    pub const DEFAULT: Self = Self::XAsr;
    pub const ALL: [Self; 7] = [Self::XAsr, Self::XAsrInt8, Self::Paraformer, Self::SenseVoice, Self::FunAsrNano, Self::AppleSpeech, Self::Parakeet];

    pub fn id(self) -> &'static str {
        match self {
            AsrKind::Paraformer => "paraformer",
            AsrKind::SenseVoice => "sensevoice",
            AsrKind::FunAsrNano => "funasr-nano",
            AsrKind::AppleSpeech => "apple-speech",
            AsrKind::Parakeet => "parakeet",
            AsrKind::XAsr => "x-asr",
            AsrKind::XAsrInt8 => "x-asr-int8",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.id() == id)
    }

    /// The engine cache only depends on terms used at recognition time.
    /// Keep the full glossary in the settings for the minutes generator.
    pub(crate) fn recognition_terms(self, words: &[String]) -> Vec<String> {
        match self {
            AsrKind::XAsr => hotwords::chinese_phrases(words),
            AsrKind::FunAsrNano => words.to_vec(),
            _ => Vec::new(),
        }
    }

    /// 能指定会议语言（[asr] language）；Paraformer 只认中文，Parakeet 只认英文
    pub fn uses_language(self) -> bool {
        matches!(self, AsrKind::SenseVoice | AsrKind::FunAsrNano | AsrKind::AppleSpeech)
    }

    /// 模型自己会加标点（不用再过 CT-Transformer）。SenseVoice 按 VAD 切出的短段识别时基本不出标点，照样要过；
    /// Parakeet、X-ASR 自带标点和大小写
    pub(crate) fn punctuates(self) -> bool {
        matches!(self, AsrKind::FunAsrNano | AsrKind::AppleSpeech | AsrKind::Parakeet | AsrKind::XAsr | AsrKind::XAsrInt8)
    }

    fn is_x_asr(self) -> bool {
        matches!(self, Self::XAsr | Self::XAsrInt8)
    }
}

/// 模型文件布局（相对模型目录）。
pub struct ModelPaths {
    pub dir: PathBuf,
}

impl ModelPaths {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }
    pub fn paraformer(&self) -> PathBuf {
        self.dir.join("paraformer/model.int8.onnx")
    }
    pub fn tokens(&self) -> PathBuf {
        self.dir.join("paraformer/tokens.txt")
    }
    pub fn vad(&self) -> PathBuf {
        self.dir.join("silero_vad.onnx")
    }
    /// GitHub 上下的是量化版，国内镜像只有完整版（models::Source）
    pub fn punct(&self) -> PathBuf {
        let int8 = self.dir.join("punct/model.int8.onnx");
        if int8.is_file() {
            int8
        } else {
            self.dir.join("punct/model.onnx")
        }
    }
    pub fn speaker(&self) -> PathBuf {
        self.dir.join("campplus_zh.onnx")
    }
    /// 识别模型所在目录（Paraformer 沿用最早的位置，老用户不用重新下载）
    pub fn asr_dir(&self, kind: AsrKind) -> PathBuf {
        self.dir.join(match kind {
            AsrKind::Paraformer => "paraformer",
            AsrKind::SenseVoice => "sensevoice",
            AsrKind::FunAsrNano => "funasr-nano",
            AsrKind::AppleSpeech => "apple-speech",
            AsrKind::Parakeet => "parakeet",
            AsrKind::XAsr => "x-asr",
            AsrKind::XAsrInt8 => "x-asr-int8",
        })
    }
    pub fn asr_files(&self, kind: AsrKind) -> Vec<PathBuf> {
        let d = self.asr_dir(kind);
        match kind {
            AsrKind::AppleSpeech => vec![],
            AsrKind::Paraformer => vec![self.paraformer(), self.tokens()],
            AsrKind::SenseVoice => vec![d.join("model.int8.onnx"), d.join("tokens.txt")],
            AsrKind::FunAsrNano => vec![
                d.join("encoder_adaptor.int8.onnx"),
                d.join("llm.int8.onnx"),
                d.join("embedding.int8.onnx"),
                d.join("Qwen3-0.6B/tokenizer.json"),
            ],
            AsrKind::Parakeet => vec![
                d.join("encoder.int8.onnx"),
                d.join("decoder.int8.onnx"),
                d.join("joiner.int8.onnx"),
                d.join("tokens.txt"),
            ],
            AsrKind::XAsr => XASR_FILES.iter().map(|f| d.join(f)).collect(),
            AsrKind::XAsrInt8 => COMPACT_FILES.iter().map(|f| d.join(f)).collect(),
        }
    }
    pub fn base(&self) -> [PathBuf; 2] {
        [self.vad(), self.speaker()]
    }
    pub fn base_ready(&self) -> bool {
        self.base().iter().all(|p| p.is_file())
    }
    pub fn asr_ready(&self, kind: AsrKind) -> bool {
        self.asr_files(kind).iter().all(|p| p.is_file())
    }
    /// 下载检查与实际加载使用同一组必需文件。
    pub(crate) fn required_files(&self, kind: AsrKind) -> impl Iterator<Item = PathBuf> {
        self.base().into_iter()
            .chain((!kind.punctuates()).then(|| self.punct()))
            .chain(self.asr_files(kind))
    }
    pub fn ready_for(&self, kind: AsrKind) -> bool {
        self.required_files(kind).all(|p| p.is_file())
    }
    pub fn ready(&self) -> bool {
        self.ready_for(self.active())
    }
    fn active_file(&self) -> PathBuf {
        self.dir.join("active-asr.txt")
    }
    /// 优先使用用户选择。早期版本首次下载 Paraformer 后没有写选择文件，
    /// 升级时若只有这套模型可用，继续支持离线录音。
    pub fn active(&self) -> AsrKind {
        if let Some(kind) = std::fs::read_to_string(self.active_file())
            .ok()
            .and_then(|s| AsrKind::from_id(s.trim()))
            .filter(|&k| self.asr_ready(k))
        {
            return kind;
        }
        if !self.asr_ready(AsrKind::DEFAULT) && self.ready_for(AsrKind::Paraformer) {
            return AsrKind::Paraformer;
        }
        AsrKind::DEFAULT
    }
    pub fn set_active(&self, kind: AsrKind) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        std::fs::write(self.active_file(), kind.id())
    }
}

/// 一段语音的识别结果（时间是整段音频里的绝对毫秒）。
#[derive(Clone, Debug)]
pub struct Segment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    /// 声纹：段内每 1.5 秒一个小窗（滑动 0.75 秒），和 FunASR 的做法一致；太短提不出时为空
    pub embeddings: Vec<Vec<f32>>,
    /// Pause or punctuation boundaries as (relative ms, UTF-8 byte offset).
    /// Only held while grouping speakers. Never serialized with meetings.
    pub turn_breaks: Vec<(u64, usize)>,
}

pub struct Engine {
    pub kind: AsrKind,
    /// 加载时交给模型的热词（有效热词变化后重新加载）
    pub hotwords: Vec<String>,
    /// 加载时定下的会议语言（zh | en | auto；Paraformer 不用，为空。语言变了要重新加载）
    pub language: String,
    rec: Option<OfflineRecognizer>,
    /// 流式模型（X-ASR）用这个；每段整段喂进去再收尾
    online: Option<OnlineRecognizer>,
    adapted_han_tokens: bool,
    apple_bin: Option<PathBuf>,
    punct: Option<OfflinePunctuation>,
    spk: SpeakerEmbeddingExtractor,
    vad: VadModelConfig,
    // sherpa 的对象单线程使用是安全的，这里统一串行化
    lock: Mutex<()>,
}

// SAFETY: 所有使用都经过 `lock` 串行化；sherpa-onnx 的 C 对象在单线程使用时是安全的。
unsafe impl Sync for Engine {}
unsafe impl Send for Engine {}

fn path_str(p: &Path) -> Option<String> {
    Some(p.to_string_lossy().into_owned())
}

/// SenseVoice 的 language：zh / en / auto 原样给
fn sense_voice_language(lang: &str) -> &'static str {
    match lang {
        "en" => "en",
        "auto" => "auto",
        _ => "zh", // auto 在中文会议上错字明显多；中英混说照样能认英文
    }
}

/// Fun-ASR-Nano 的 language 会拼进提示词「语音转写成{language}」；auto 不设，让模型自己判断
fn funasr_nano_language(lang: &str) -> Option<String> {
    match lang {
        "en" => Some("英文".into()),
        "auto" => None,
        _ => Some("中文".into()),
    }
}

// Restore quiet word boundaries using only audio that the detector left
// between turns. Split a short pause evenly so a syllable is never decoded
// in both neighbouring segments. Ranges are ordered, nonempty and in bounds.
fn add_context(spans: &mut [Range<usize>], len: usize, before: usize, after: usize) {
    let Some((mut prev, rest)) = spans.split_first_mut() else { return };
    prev.start = prev.start.saturating_sub(before);
    for next in rest {
        let half = next.start.saturating_sub(prev.end) / 2;
        prev.end += after.min(half);
        next.start -= before.min(half);
        prev = next;
    }
    prev.end = prev.end.saturating_add(after).min(len);
}

impl Engine {
    /// `language` 是配置里的会议语言（zh | en | auto），只有 SenseVoice、Fun-ASR-Nano 用
    pub fn load(models: &ModelPaths, kind: AsrKind, hotwords: &[String], language: &str, threads: i32) -> Result<Self, String> {
        if let Some(missing) = models.required_files(kind).find(|p| !p.is_file()) {
            let m = missing.display();
            return Err(tr(&format!("缺少模型文件：{m}"), &format!("Missing model file: {m}")).into());
        }
        let hotwords = kind.recognition_terms(hotwords);
        let mut cfg = OfflineRecognizerConfig::default();
        cfg.model_config.num_threads = threads;
        let mut adapted_han_tokens = false;
        let online = if kind == AsrKind::XAsr {
            let dir = models.asr_dir(kind);
            let mut c = OnlineRecognizerConfig::default();
            c.model_config.transducer.encoder = path_str(&dir.join(XASR_FILES[0]));
            c.model_config.transducer.decoder = path_str(&dir.join(XASR_FILES[1]));
            c.model_config.transducer.joiner = path_str(&dir.join(XASR_FILES[2]));
            c.model_config.tokens = path_str(&dir.join(XASR_FILES[3]));
            c.model_config.num_threads = threads;
            c.decoding_method = Some("modified_beam_search".into());
            c.max_active_paths = 4;
            hotwords::configure(&mut c, &dir.join(XASR_FILES[3]), &hotwords);
            adapted_han_tokens = c.hotwords_buf.is_some();
            Some(OnlineRecognizer::create(&c).ok_or(tr("识别模型加载失败", "Couldn't load the speech recognition model"))?)
        } else {
            None
        };
        let rec = if matches!(kind, AsrKind::AppleSpeech | AsrKind::XAsr) { None } else {
        let [first, second, ..] = &models.asr_files(kind)[..] else { unreachable!() };
        let dir = models.asr_dir(kind);
        match kind {
            AsrKind::AppleSpeech | AsrKind::XAsr => unreachable!(),
            AsrKind::Paraformer => {
                cfg.model_config.paraformer.model = path_str(first);
                cfg.model_config.tokens = path_str(second);
            }
            AsrKind::SenseVoice => {
                cfg.model_config.sense_voice.model = path_str(first);
                cfg.model_config.sense_voice.language = Some(sense_voice_language(language).into());
                cfg.model_config.sense_voice.use_itn = true;
                cfg.model_config.tokens = path_str(second);
            }
            AsrKind::FunAsrNano => {
                let n = &mut cfg.model_config.funasr_nano;
                n.encoder_adaptor = path_str(&dir.join("encoder_adaptor.int8.onnx"));
                n.llm = path_str(&dir.join("llm.int8.onnx"));
                n.embedding = path_str(&dir.join("embedding.int8.onnx"));
                n.tokenizer = path_str(&dir.join("Qwen3-0.6B"));
                // Rust 绑定的默认值是随机采样（temperature 1.0），改成和官方 Python 接口一样的近似贪心
                n.max_new_tokens = 512;
                n.temperature = 1e-6;
                n.top_p = 0.8;
                n.itn = 1;
                n.language = funasr_nano_language(language);
                if !hotwords.is_empty() {
                    n.hotwords = Some(hotwords.join(","));
                }
            }
            AsrKind::XAsrInt8 => {
                let t = &mut cfg.model_config.transducer;
                t.encoder = path_str(&dir.join(COMPACT_FILES[0]));
                t.decoder = path_str(&dir.join(COMPACT_FILES[1]));
                t.joiner = path_str(&dir.join(COMPACT_FILES[2]));
                cfg.model_config.tokens = path_str(&dir.join(COMPACT_FILES[3]));
                cfg.decoding_method = Some("modified_beam_search".into());
                cfg.max_active_paths = 4;
            }
            AsrKind::Parakeet => {
                let t = &mut cfg.model_config.transducer;
                t.encoder = path_str(&dir.join("encoder.int8.onnx"));
                t.decoder = path_str(&dir.join("decoder.int8.onnx"));
                t.joiner = path_str(&dir.join("joiner.int8.onnx"));
                cfg.model_config.tokens = path_str(&dir.join("tokens.txt"));
                cfg.model_config.model_type = Some("nemo_transducer".into());
            }
        }
        Some(OfflineRecognizer::create(&cfg).ok_or(tr("识别模型加载失败", "Couldn't load the speech recognition model"))?)
        };

        let punct = if kind.punctuates() {
            None
        } else {
            Some(
                OfflinePunctuation::create(&OfflinePunctuationConfig {
                    model: OfflinePunctuationModelConfig {
                        ct_transformer: path_str(&models.punct()),
                        num_threads: 2,
                        ..Default::default()
                    },
                })
                .ok_or(tr("标点模型加载失败", "Couldn't load the punctuation model"))?,
            )
        };

        let spk = SpeakerEmbeddingExtractor::create(&SpeakerEmbeddingExtractorConfig {
            model: path_str(&models.speaker()),
            num_threads: 2,
            ..Default::default()
        })
        .ok_or(tr("声纹模型加载失败", "Couldn't load the speaker model"))?;

        let mut vad = VadModelConfig::default();
        vad.silero_vad.model = path_str(&models.vad());
        // X-ASR can decode short, quiet turns. Keep the post-decode noise
        // filter and the pause needed to separate adjacent voices.
        let x_asr = kind.is_x_asr();
        vad.silero_vad.threshold = if x_asr { 0.30 } else { 0.5 };
        vad.silero_vad.min_silence_duration = 0.3;
        vad.silero_vad.min_speech_duration = if x_asr { 0.16 } else { 0.25 };
        vad.silero_vad.window_size = 512;
        vad.silero_vad.max_speech_duration = 10.0;
        vad.sample_rate = SR as i32;
        vad.num_threads = 1;
        Ok(Self {
            kind,
            hotwords,
            language: if kind.uses_language() { language.to_string() } else { String::new() },
            rec,
            online,
            adapted_han_tokens,
            apple_bin: None,
            punct,
            spk,
            vad,
            lock: Mutex::new(()),
        })
    }

    /// 检查本机的系统语音模型。
    pub fn with_apple_helper(mut self, bin: &Path) -> Result<Self, String> {
        let status = crate::apple_speech::status(bin, &self.language)?;
        if !status.available || !status.ready { return Err("请先检查／安装系统语音模型 / Install the system speech model first".into()); }
        self.apple_bin = Some(bin.to_owned());
        Ok(self)
    }

    /// 边录边转用的静音检测：持续喂音频，一句话说完（停顿约 0.3 秒）就能知道它在哪结束。
    /// 和识别用的是同一个 Silero 模型和参数。
    pub fn live_vad(&self) -> Option<VoiceActivityDetector> {
        VoiceActivityDetector::create(&self.vad, 60.0)
    }

    /// 识别一段 16 kHz 单声道音频，时间以整场会议为起点。
    pub fn transcribe(&self, samples: &[f32], offset_ms: u64) -> Result<Vec<Segment>, String> {
        let _guard = self.lock.lock().unwrap();
        if self.kind == AsrKind::AppleSpeech {
            let bin = self.apple_bin.as_ref().ok_or("Apple speech helper is not configured")?;
            let spans = crate::apple_speech::transcribe(bin, &self.language, samples)?;
            return Ok(spans.into_iter().filter(|s| !s.text.trim().is_empty()).map(|s| {
                let a = ((s.start * SR as f64) as usize).min(samples.len());
                let b = ((s.end * SR as f64) as usize).min(samples.len());
                Segment { start_ms: offset_ms + (s.start * 1000.0) as u64, end_ms: offset_ms + (s.end * 1000.0) as u64,
                    text: s.text,
                    embeddings: windows(b-a).filter_map(|(x,y)| self.embed(&samples[a+x..a+y])).collect(),
                    turn_breaks: Vec::new(),
                }
            }).collect());
        }
        if self.rec.is_none() && self.online.is_none() {
            return Err("Speech recognizer is not loaded".into());
        }
        // 偏轻的声音先放大，不然静音检测会把轻声说话整句当成安静
        let leveled = crate::audio::agc(samples);
        let samples = leveled.as_slice();
        let Some(vad) = VoiceActivityDetector::create(&self.vad, 120.0) else {
            return Err("Voice activity detector failed to load".into());
        };
        for chunk in samples.chunks(512) {
            vad.accept_waveform(chunk);
        }
        vad.flush();
        let mut out = Vec::new();
        let mut recognize = |at: usize, audio: &[f32]| {
            let start = offset_ms + at as u64 * 1000 / SR as u64;
            let end = start + audio.len() as u64 * 1000 / SR as u64;
            let (raw, turn_breaks) = self.decode(audio);
            let raw = raw.trim();
            if !raw.is_empty() {
                if self.kind == AsrKind::XAsrInt8 && !crate::audio::plausible_short_turn(audio, raw) {
                    return;
                }
                let text = match &self.punct {
                    Some(p) => p.add_punctuation(raw).unwrap_or_else(|| raw.to_string()),
                    None => raw.to_string(),
                };
                let embeddings = windows(audio.len())
                    .filter_map(|(a, b)| self.embed(&audio[a..b]))
                    .collect();
                out.push(Segment {
                    start_ms: start,
                    end_ms: end,
                    text,
                    embeddings,
                    turn_breaks,
                });
            }
        };
        let mut spans = Vec::new();
        while let Some(seg) = vad.front() {
            let start = seg.start().max(0) as usize;
            if self.kind.is_x_asr() {
                let end = start.saturating_add(seg.n().max(0) as usize).min(samples.len());
                if start < end {
                    spans.push(start..end);
                }
            } else {
                recognize(start, seg.samples());
            }
            vad.pop();
        }
        add_context(&mut spans, samples.len(), SR * 320 / 1000, SR * 240 / 1000);
        for span in spans {
            recognize(span.start, &samples[span]);
        }
        Ok(out)
    }

    /// 识别一段（VAD 切出的一句话）
    fn decode(&self, audio: &[f32]) -> (String, Vec<(u64, usize)>) {
        if let Some(rec) = &self.online {
            let stream = rec.create_stream();
            stream.accept_waveform(SR as i32, audio);
            // 流式模型攒够一块（1.92 秒，加右侧上下文）才出字：补 2.5 秒静音把最后几个字吐出来
            stream.accept_waveform(SR as i32, &vec![0.0; SR * 5 / 2]);
            stream.input_finished();
            while rec.is_ready(&stream) {
                rec.decode(&stream);
            }
            return rec.get_result(&stream)
                .map(|r| {
                    let text = if self.adapted_han_tokens {
                        hotwords::restore_word_boundaries(&r.text)
                    } else {
                        r.text
                    };
                    timing::decoded(&text, &r.tokens, r.timestamps.as_deref(), audio.len())
                })
                .unwrap_or_default();
        }
        let Some(rec) = &self.rec else { return Default::default() };
        let stream = rec.create_stream();
        stream.accept_waveform(SR as i32, audio);
        rec.decode(&stream);
        let Some(r) = stream.get_result() else { return Default::default() };
        if self.kind.is_x_asr() {
            timing::decoded(&r.text, &r.tokens, r.timestamps.as_deref(), audio.len())
        } else {
            (r.text, Vec::new())
        }
    }

    pub(crate) fn voice_vector(&self, audio: &[f32]) -> Option<Vec<f32>> {
        let _guard = self.lock.lock().unwrap();
        self.embed(audio)
    }

    fn embed(&self, audio: &[f32]) -> Option<Vec<f32>> {
        let stream = self.spk.create_stream()?;
        stream.accept_waveform(SR as i32, audio);
        stream.input_finished();
        if !self.spk.is_ready(&stream) {
            return None;
        }
        self.spk.compute(&stream).filter(|e| !e.is_empty())
    }
}

fn is_cjk(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}')
}

/// X-ASR 的输出在中文里夹空格：标点后面有空格（"转化， 上个月"），停顿处是空格（"出在哪 说数据"）。
/// 中文标点旁边的空格去掉；两个汉字中间的空格是停顿，换成逗号；句末没有标点的补上（中文句号、英文句点）。英文单词之间的空格不动
pub fn tidy_cjk_spaces(text: &str) -> String {
    const PUNCT: &str = "，。？！、；：）」』”…,.?!;:";
    let chars: Vec<char> = text.trim().chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            let mut j = i;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            let prev = out.chars().last();
            let next = chars.get(j).copied();
            match (prev, next) {
                (Some(a), Some(b)) if is_cjk(a) && is_cjk(b) => out.push('，'),
                (Some(a), _) if PUNCT.contains(a) && !a.is_ascii() => {}
                (_, Some(b)) if PUNCT.contains(b) && !b.is_ascii() => {}
                (Some(_), Some(_)) => out.push(' '),
                _ => {}
            }
            i = j;
            continue;
        }
        out.push(c);
        i += 1;
    }
    match out.chars().last() {
        Some(c) if is_cjk(c) => out.push('。'),
        Some(c) if c.is_ascii_alphanumeric() => out.push('.'),
        _ => {}
    }
    out
}

/// 声纹小窗：1.5 秒一窗、滑动 0.75 秒，最后一窗贴着段尾；不足 1.5 秒的段整段一窗（FunASR sv_chunk）。
pub fn windows(len: usize) -> impl Iterator<Item = (usize, usize)> {
    let (win, shift) = (SR * 3 / 2, SR * 3 / 4);
    let mut st = 0;
    let mut done = false;
    std::iter::from_fn(move || {
        if done || len == 0 {
            return None;
        }
        let ed = (st + win).min(len);
        let a = ed.saturating_sub(win);
        done = ed == len;
        st += shift;
        Some((a, ed))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speech_context_never_reads_past_the_audio() {
        let mut empty = [];
        add_context(&mut empty, 0, 4, 3);
        let mut single = 1..5;
        add_context(std::slice::from_mut(&mut single), 6, 4, 3);
        assert_eq!(single, 0..6);
        let mut single = 9..14;
        add_context(std::slice::from_mut(&mut single), 30, 4, 3);
        assert_eq!(single, 5..17);
    }

    #[test]
    fn speech_context_shares_short_pauses_and_respects_touching_turns() {
        let mut spans = [2..4, 9..11, 11..12, 30..33];
        add_context(&mut spans, 35, 4, 3);
        assert_eq!(spans, [0..6, 7..11, 11..15, 26..35]);
        assert!(spans.windows(2).all(|pair| pair[0].end <= pair[1].start));
    }


    #[test]
    fn apple_selection_survives_without_onnx_files() {
        let dir = std::env::temp_dir().join(format!("tingo-apple-choice-{}", std::process::id()));
        let paths = ModelPaths::new(&dir);
        let kind = AsrKind::from_id("apple-speech").expect("Apple engine in catalog");
        paths.set_active(kind).unwrap();
        assert_eq!(paths.active(), kind);
        assert!(paths.asr_files(kind).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn tidy_cjk_spaces_cleans_x_asr_output() {
        // 真实输出：标点后面的空格、停顿处的空格
        assert_eq!(tidy_cjk_spaces("今天复盘一下官网注册转化， 上个月转化率掉了， 大家看看原因出在哪 说数据"),
            "今天复盘一下官网注册转化，上个月转化率掉了，大家看看原因出在哪，说数据。");
        // 中英混说：英文单词之间、中英之间的空格留着
        assert_eq!(tidy_cjk_spaces("就是后端布一个 A S R 模型， 呃有一个 top hub 之后"), "就是后端布一个 A S R 模型，呃有一个 top hub 之后。");
        // 英文句子不动
        assert_eq!(tidy_cjk_spaces("  So let's figure out why.  "), "So let's figure out why.");
        assert_eq!(tidy_cjk_spaces("If you break down the funnel"), "If you break down the funnel.");
        assert_eq!(tidy_cjk_spaces("行。"), "行。");
        assert_eq!(tidy_cjk_spaces(""), "");
    }

    #[test]
    fn windows_cover_segment() {
        assert_eq!(windows(SR).collect::<Vec<_>>(), vec![(0, SR)]);
        let w: Vec<_> = windows(SR * 3).collect();
        assert_eq!(w.first(), Some(&(0, SR * 3 / 2)));
        assert_eq!(w.last().unwrap().1, SR * 3);
        assert!(w.windows(2).all(|p| p[1].0 - p[0].0 <= SR * 3 / 4));
        assert_eq!(windows(0).count(), 0);
    }

    #[test]
    fn language_options() {
        assert_eq!(
            ["zh", "en", "auto"].map(sense_voice_language),
            ["zh", "en", "auto"]
        );
        assert_eq!(funasr_nano_language("zh").as_deref(), Some("中文"));
        assert_eq!(funasr_nano_language("en").as_deref(), Some("英文"));
        assert_eq!(funasr_nano_language("auto"), None);
        assert!(!AsrKind::Paraformer.uses_language() && AsrKind::SenseVoice.uses_language());
        // Parakeet 只认英文、自带标点：不传会议语言，也不再过中文标点模型
        assert!(!AsrKind::Parakeet.uses_language() && AsrKind::Parakeet.punctuates());
        assert_eq!(AsrKind::from_id("parakeet"), Some(AsrKind::Parakeet));
        // X-ASR 中英都认、自带标点
        assert!(!AsrKind::XAsr.uses_language() && AsrKind::XAsr.punctuates());
        assert_eq!(AsrKind::from_id("x-asr"), Some(AsrKind::XAsr));
    }
}
