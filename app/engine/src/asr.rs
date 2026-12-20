//! 识别引擎：sherpa-onnx 运行识别模型 + Silero VAD + CT-Transformer 标点 + CAM++ 声纹。
//! 默认使用中英双语 X-ASR zh-en。其他引擎见 [`AsrKind`]。
//!
//! 这条路线的选型依据见 spike/sherpa/RESULTS.md。识别结果没有逐字时间戳，
//! 所以按 VAD 切出的语音段识别、每段提一个声纹，说话人以语音段为单位判断。

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use sherpa_onnx::{
    OfflinePunctuation, OfflinePunctuationConfig, OfflinePunctuationModelConfig, OfflineRecognizer,
    OfflineRecognizerConfig, OnlineRecognizer, OnlineRecognizerConfig, SpeakerEmbeddingExtractor,
    SpeakerEmbeddingExtractorConfig, VadModelConfig, VoiceActivityDetector,
};

use crate::i18n::tr;

pub const SR: usize = 16000;

/// X-ASR 的文件（1.92 秒一块的流式模型：几个版本里最准的，延迟对逐段识别无所谓）
pub const XASR_FILES: [&str; 4] = ["encoder-1920ms.onnx", "decoder-1920ms.onnx", "joiner-1920ms.onnx", "tokens.txt"];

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
}

impl AsrKind {
    pub const DEFAULT: Self = Self::XAsr;
    pub const ALL: [Self; 6] = [Self::XAsr, Self::Paraformer, Self::SenseVoice, Self::FunAsrNano, Self::AppleSpeech, Self::Parakeet];

    pub fn id(self) -> &'static str {
        match self {
            AsrKind::Paraformer => "paraformer",
            AsrKind::SenseVoice => "sensevoice",
            AsrKind::FunAsrNano => "funasr-nano",
            AsrKind::AppleSpeech => "apple-speech",
            AsrKind::Parakeet => "parakeet",
            AsrKind::XAsr => "x-asr",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.id() == id)
    }

    /// 能指定会议语言（[asr] language）；Paraformer 只认中文，Parakeet 只认英文
    pub fn uses_language(self) -> bool {
        matches!(self, AsrKind::SenseVoice | AsrKind::FunAsrNano | AsrKind::AppleSpeech)
    }

    /// 模型自己会加标点（不用再过 CT-Transformer）。SenseVoice 按 VAD 切出的短段识别时基本不出标点，照样要过；
    /// Parakeet、X-ASR 自带标点和大小写
    pub(crate) fn punctuates(self) -> bool {
        matches!(self, AsrKind::FunAsrNano | AsrKind::AppleSpeech | AsrKind::Parakeet | AsrKind::XAsr)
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
}

pub struct Engine {
    /// 本机引擎的类型；第三方在线识别为 None
    pub kind: Option<AsrKind>,
    /// 加载时交给模型的热词（只有 Fun-ASR-Nano 用；热词变了要重新加载）
    pub hotwords: Vec<String>,
    /// 加载时定下的会议语言（zh | en | auto；Paraformer 不用，为空。语言变了要重新加载）
    pub language: String,
    rec: Option<OfflineRecognizer>,
    /// 流式模型（X-ASR）用这个；每段整段喂进去再收尾
    online: Option<OnlineRecognizer>,
    apple_bin: Option<PathBuf>,
    punct: Option<OfflinePunctuation>,
    /// 第三方在线识别（OpenAI 兼容的语音转写接口）；与 rec/online 互斥
    cloud: Option<crate::cloud_asr::CloudAsr>,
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

/// 本机引擎和在线引擎共用的基础模型：CAM++ 声纹提取器 + Silero VAD（参数和实时 VAD 一致）
fn load_base(models: &ModelPaths) -> Result<(SpeakerEmbeddingExtractor, VadModelConfig), String> {
    let spk = SpeakerEmbeddingExtractor::create(&SpeakerEmbeddingExtractorConfig {
        model: path_str(&models.speaker()),
        num_threads: 2,
        ..Default::default()
    })
    .ok_or(tr("声纹模型加载失败", "Couldn't load the speaker model"))?;

    let mut vad = VadModelConfig::default();
    vad.silero_vad.model = path_str(&models.vad());
    vad.silero_vad.threshold = 0.5;
    vad.silero_vad.min_silence_duration = 0.3;
    vad.silero_vad.min_speech_duration = 0.25;
    vad.silero_vad.window_size = 512;
    vad.silero_vad.max_speech_duration = 10.0;
    vad.sample_rate = SR as i32;
    vad.num_threads = 1;
    Ok((spk, vad))
}

impl Engine {
    /// `language` 是配置里的会议语言（zh | en | auto），只有 SenseVoice、Fun-ASR-Nano 用
    pub fn load(models: &ModelPaths, kind: AsrKind, hotwords: &[String], language: &str, threads: i32) -> Result<Self, String> {
        if let Some(missing) = models.required_files(kind).find(|p| !p.is_file()) {
            let m = missing.display();
            return Err(tr(&format!("缺少模型文件：{m}"), &format!("Missing model file: {m}")).into());
        }
        let mut cfg = OfflineRecognizerConfig::default();
        cfg.model_config.num_threads = threads;
        let online = if kind == AsrKind::XAsr {
            let dir = models.asr_dir(kind);
            let mut c = OnlineRecognizerConfig::default();
            c.model_config.transducer.encoder = path_str(&dir.join(XASR_FILES[0]));
            c.model_config.transducer.decoder = path_str(&dir.join(XASR_FILES[1]));
            c.model_config.transducer.joiner = path_str(&dir.join(XASR_FILES[2]));
            c.model_config.tokens = path_str(&dir.join(XASR_FILES[3]));
            c.model_config.num_threads = threads;
            c.decoding_method = Some("greedy_search".into());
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

        let (spk, vad) = load_base(models)?;
        Ok(Self {
            kind: Some(kind),
            hotwords: if kind == AsrKind::FunAsrNano { hotwords.to_vec() } else { Vec::new() },
            language: if kind.uses_language() { language.to_string() } else { String::new() },
            rec,
            online,
            apple_bin: None,
            punct,
            cloud: None,
            spk,
            vad,
            lock: Mutex::new(()),
        })
    }

    /// 第三方在线识别引擎：本地只加载 VAD 和声纹模型，识别按句发给在线接口。
    /// 配置（地址、Key、模型、语言）变了要重新加载。
    pub fn load_cloud(models: &ModelPaths, cloud: crate::cloud_asr::CloudConfig, _threads: i32) -> Result<Self, String> {
        if let Some(missing) = models.base().iter().find(|p| !p.is_file()) {
            let m = missing.display();
            return Err(tr(&format!("缺少基础模型文件：{m}"), &format!("Missing base model file: {m}")).into());
        }
        let cloud = crate::cloud_asr::CloudAsr::new(cloud)?;
        let (spk, vad) = load_base(models)?;
        Ok(Self {
            kind: None,
            hotwords: Vec::new(),
            language: String::new(),
            rec: None,
            online: None,
            apple_bin: None,
            punct: None,
            cloud: Some(cloud),
            spk,
            vad,
            lock: Mutex::new(()),
        })
    }

    /// 在线识别的配置（本机引擎为 None）
    pub fn cloud_config(&self) -> Option<&crate::cloud_asr::CloudConfig> {
        self.cloud.as_ref().map(|c| c.config())
    }

    /// 识别一段 16 kHz 单声道音频。`offset_ms` 是这段在整场会议里的起点。
    /// 除了 Fun-ASR-Nano，识别模型都不支持热词；热词在生成纪要时作为术语表交给大模型纠正。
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

    pub fn transcribe(&self, samples: &[f32], offset_ms: u64) -> Result<Vec<Segment>, String> {
        // 在线识别：锁内只做 VAD 切句和本机声纹，HTTP 请求在锁外发，避免另一个任务的转写被网络等待卡住
        if let Some(cloud) = &self.cloud {
            let prepared = {
                let _guard = self.lock.lock().unwrap();
                self.prepare_cloud(samples, offset_ms)?
            };
            let audios: Vec<&[f32]> = prepared.iter().map(|(_, _, a, _)| a.as_slice()).collect();
            let texts = transcribe_cloud(cloud, &audios)?;
            let mut out = Vec::new();
            for ((start, end, _, embeddings), raw) in prepared.into_iter().zip(texts) {
                if let Some(text) = cloud_text(&raw) {
                    out.push(Segment { start_ms: start, end_ms: end, text: text.to_string(), embeddings });
                }
            }
            return Ok(out);
        }
        let _guard = self.lock.lock().unwrap();
        if self.kind == Some(AsrKind::AppleSpeech) {
            let bin = self.apple_bin.as_ref().ok_or("Apple speech helper is not configured")?;
            let spans = crate::apple_speech::transcribe(bin, &self.language, samples)?;
            return Ok(spans.into_iter().filter(|s| !s.text.trim().is_empty()).map(|s| {
                let a = ((s.start * SR as f64) as usize).min(samples.len());
                let b = ((s.end * SR as f64) as usize).min(samples.len());
                Segment { start_ms: offset_ms + (s.start * 1000.0) as u64, end_ms: offset_ms + (s.end * 1000.0) as u64,
                    text: s.text, embeddings: windows(b-a).filter_map(|(x,y)| self.embed(&samples[a+x..a+y])).collect() }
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
        while let Some(seg) = vad.front() {
            let audio = seg.samples();
            let start = offset_ms + seg.start() as u64 * 1000 / SR as u64;
            let end = start + audio.len() as u64 * 1000 / SR as u64;
            let raw = self.decode(audio);
            let raw = raw.trim();
            if !raw.is_empty() {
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
                });
            }
            vad.pop();
        }
        Ok(out)
    }

    /// 在线识别用：本机 VAD 切句 + 声纹（调用方持有 `self.lock`，网络请求不放在锁里）
    fn prepare_cloud(&self, samples: &[f32], offset_ms: u64) -> Result<Vec<PreparedCloudLine>, String> {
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
        while let Some(seg) = vad.front() {
            let audio = seg.samples();
            let start = offset_ms + seg.start() as u64 * 1000 / SR as u64;
            let end = start + audio.len() as u64 * 1000 / SR as u64;
            let embeddings = windows(audio.len())
                .filter_map(|(a, b)| self.embed(&audio[a..b]))
                .collect();
            out.push((start, end, audio.to_vec(), embeddings));
            vad.pop();
        }
        Ok(out)
    }

    /// 识别一段（VAD 切出的一句话）
    fn decode(&self, audio: &[f32]) -> String {
        if let Some(rec) = &self.online {
            let stream = rec.create_stream();
            stream.accept_waveform(SR as i32, audio);
            // 流式模型攒够一块（1.92 秒，加右侧上下文）才出字：补 2.5 秒静音把最后几个字吐出来
            stream.accept_waveform(SR as i32, &vec![0.0; SR * 5 / 2]);
            stream.input_finished();
            while rec.is_ready(&stream) {
                rec.decode(&stream);
            }
            return tidy_cjk_spaces(&rec.get_result(&stream).map(|r| r.text).unwrap_or_default());
        }
        let Some(rec) = &self.rec else { return String::new() };
        let stream = rec.create_stream();
        stream.accept_waveform(SR as i32, audio);
        rec.decode(&stream);
        stream.get_result().map(|r| r.text).unwrap_or_default()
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

/// 在线识别待发的一句：起止毫秒、16 kHz 音频样本、本机算好的声纹
type PreparedCloudLine = (u64, u64, Vec<f32>, Vec<Vec<f32>>);

/// 在线识别的每句文本：去掉首尾空白后为空就不算一句（服务对静音/噪音可能返回空白）
fn cloud_text(raw: &str) -> Option<&str> {
    let t = raw.trim();
    (!t.is_empty()).then_some(t)
}

/// 在线识别一批（本次 chunk 里 VAD 切出的）句子：每句一次请求，句数 > 1 时最多 4 个线程并发。
/// 结果按句子原顺序返回；任何一句失败就返回原顺序里第一个错误（cloud_asr 的错误文案已经翻译过，直接透传）。
fn transcribe_cloud(cloud: &crate::cloud_asr::CloudAsr, audios: &[&[f32]]) -> Result<Vec<String>, String> {
    if audios.len() <= 1 {
        return audios.iter().map(|a| cloud.transcribe(a).map(|r| r.text)).collect();
    }
    let workers = audios.len().min(4);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results: std::sync::Mutex<Vec<Option<Result<String, String>>>> =
        std::sync::Mutex::new((0..audios.len()).map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            let _ = scope.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= audios.len() {
                    break;
                }
                let r = cloud.transcribe(audios[i]).map(|r| r.text);
                let mut guard = results.lock().unwrap();
                guard[i] = Some(r);
            });
        }
    });
    let slots = results.into_inner().unwrap_or_else(|e| e.into_inner());
    let mut out = Vec::with_capacity(audios.len());
    for slot in slots {
        match slot.expect("each sentence is transcribed once") {
            Ok(text) => out.push(text),
            Err(e) => return Err(e),
        }
    }
    Ok(out)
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

    #[test]
    fn cloud_text_skips_blank_sentences() {
        assert_eq!(cloud_text("  大家好，散会。 \n"), Some("大家好，散会。"));
        assert_eq!(cloud_text(""), None);
        assert_eq!(cloud_text("  \t\r\n "), None);
    }

    #[test]
    fn load_cloud_needs_base_models_and_valid_settings() {
        let dir = std::env::temp_dir().join(format!("tingo-cloud-load-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let paths = ModelPaths::new(&dir);
        let cfg = crate::cloud_asr::CloudConfig {
            base_url: "http://127.0.0.1:9/v1".into(),
            api_key: "pk-test".into(),
            model: "Qwen/Qwen3-ASR-1.7B".into(),
            language: "zh".into(),
        };
        // 没有 VAD / 声纹模型：先报缺基础模型
        let err = match Engine::load_cloud(&paths, cfg.clone(), 4) {
            Ok(_) => panic!("missing base models should fail"),
            Err(e) => e,
        };
        assert!(err.contains("silero_vad.onnx"), "{err}");
        // 基础模型文件在位但接口地址不合法：在加载模型前就报配置错误，不会读空文件
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(paths.vad(), b"").unwrap();
        std::fs::write(paths.speaker(), b"").unwrap();
        let bad = crate::cloud_asr::CloudConfig { base_url: "api.example.com/v1".into(), ..cfg };
        let err = match Engine::load_cloud(&paths, bad, 4) {
            Ok(_) => panic!("invalid base url should fail"),
            Err(e) => e,
        };
        assert!(err.contains("http"), "{err}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[ignore = "需要真实在线识别服务与基础模型：设置 TINGO_ASR_API_KEY 和 TINGO_E2E_MODELS（目录里放 silero_vad.onnx、campplus_zh.onnx）"]
    fn live_cloud_engine_with_local_vad_timestamps_and_voiceprints() {
        let dir = std::env::var("TINGO_E2E_MODELS").expect("TINGO_E2E_MODELS");
        let cfg = crate::cloud_asr::CloudConfig {
            base_url: std::env::var("TINGO_ASR_BASE_URL").unwrap_or_else(|_| "https://api.siliconflow.cn/v1".into()),
            api_key: std::env::var("TINGO_ASR_API_KEY").expect("TINGO_ASR_API_KEY"),
            model: std::env::var("TINGO_ASR_MODEL").unwrap_or_else(|_| "Qwen/Qwen3-ASR-1.7B".into()),
            language: "zh".into(),
        };
        let paths = ModelPaths::new(dir);
        assert!(paths.base_ready(), "模型目录需要 silero_vad.onnx 和 campplus_zh.onnx");
        let engine = Engine::load_cloud(&paths, cfg, 4).expect("加载在线识别引擎");
        assert!(engine.kind.is_none() && engine.cloud_config().is_some());
        // 仓库里的中文会议录音前 12 秒（16 kHz 单声道 16-bit PCM）
        let wav = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/meeting_zh.wav")).unwrap();
        let pcm = &wav[44..44 + 16000 * 2 * 12];
        let samples: Vec<f32> = pcm
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0)
            .collect();
        let segs = engine.transcribe(&samples, 0).expect("在线识别");
        assert!(!segs.is_empty(), "应该至少识别出一句");
        let text: String = segs.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" ");
        assert!(text.contains("今天") || text.contains("会议"), "识别文本不对：{text}");
        for s in &segs {
            assert!(s.end_ms > s.start_ms && s.end_ms <= 12_500, "时间戳不对：{}..{}", s.start_ms, s.end_ms);
        }
        assert!(segs[0].start_ms < 1_500, "第一句起点不对：{}", segs[0].start_ms);
        assert!(segs.iter().any(|s| !s.embeddings.is_empty()), "应该在本机算出至少一句的声纹");
        assert!(segs.iter().flat_map(|s| &s.embeddings).all(|e| e.iter().all(|v| v.is_finite())));
    }
}
