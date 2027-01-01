//! 首次安装下载 X-ASR zh-en、声纹和 VAD。其他引擎在设置里按需安装。
//! X-ASR 等模型自带标点，只有 Paraformer 和 SenseVoice 需要额外下载 CT-Transformer。
//!
//! FunASR Paraformer-large int8 的原始 ONNX 来自 ModelScope。sherpa-onnx 要求模型里带
//! lfr_window_size / neg_mean / inv_stddev / vocab_size 等元数据，下载后补上。
//!
//! 补元数据不解析整个模型：protobuf 的消息在末尾追加字段等于给它加字段，
//! 所以直接在文件末尾追加 ModelProto.metadata_props（字段 14）即可，238 MB 的模型不用整个读进内存。

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::asr::{AsrKind, ModelPaths, XASR_FILES};
use crate::i18n::tr;

const MODELSCOPE: &str = "https://modelscope.cn/models/damo/speech_paraformer-large_asr_nat-zh-cn-16k-common-vocab8404-onnx/resolve/master";
const SHERPA: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download";
/// 国内镜像：sherpa-onnx 作者在 ModelScope、HuggingFace 上传的同一批模型
const MS_PUNCT: &str =
    "https://modelscope.cn/models/csukuangfj/sherpa-onnx-punct-ct-transformer-zh-en-vocab272727-2024-04-12/resolve/master";
const HF_MIRROR: &str = "https://hf-mirror.com/csukuangfj";
/// X-ASR 的文件：作者只放在 HuggingFace（国内走 hf-mirror）；ModelScope 国内站上没有
const XASR_PATH: &str = "GilgameshWind/X-ASR-zh-en/resolve/main/deployment/models/chunk-1920ms-model";
const XASR_SIZES: [u64; 4] = [592_958_528, 11_309_084, 10_260_467, 58_806];
const PUNCT_TAR: &str = "sherpa-onnx-punct-ct-transformer-zh-en-vocab272727-2024-04-12-int8";

/// 模型从哪儿下：界面里让用户选。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    /// 国内镜像：X-ASR、声纹、VAD 走 hf-mirror，Paraformer 和标点走 ModelScope
    Cn,
    /// 官方源：X-ASR 走 Hugging Face，声纹和 VAD 走 GitHub
    Github,
}

impl Source {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "cn" => Some(Self::Cn),
            "github" => Some(Self::Github),
            _ => None,
        }
    }
}

struct Download {
    url: String,
    /// 下载到模型目录下的这个相对路径
    to: &'static str,
    /// 大致大小，用来算总进度
    size: u64,
}

/// 设置页里列出的识别模型
pub struct ModelInfo {
    pub kind: AsrKind,
    pub name: &'static str,
    pub desc: &'static str,
    /// 下载大小（字节）
    pub size: u64,
}

pub fn catalog() -> [ModelInfo; 7] {
    [
        ModelInfo {
            kind: AsrKind::XAsr,
            name: "X-ASR zh-en",
            desc: tr(
                "支持中文、英文和中英混说，自动添加标点并处理英文大小写。",
                "Recognizes Chinese, English and mixed speech with automatic punctuation and capitalization.",
            ),
            size: XASR_SIZES.iter().sum(),
        },
        ModelInfo {
            kind: AsrKind::XAsrInt8,
            name: "X-ASR zh-en INT8",
            desc: tr(
                "中英文混说，自动加标点。按句识别，模型包约 136 MB，不含共用的声纹和语音检测模型。",
                "Chinese and English with automatic punctuation. Decodes one turn at a time. The 136 MB download excludes shared voice and speech detection models.",
            ),
            size: 136_396_739,
        },
        ModelInfo { kind: AsrKind::AppleSpeech, name: "Apple Speech",
            desc: tr("macOS 26+ 系统本地识别；请明确选择中文或英文。系统管理语言模型，仍需基础声纹模型", "On-device system speech on macOS 26+. Select Chinese or English. Language assets are system-managed; shared speaker models are still needed"), size: 0 },
        ModelInfo {
            kind: AsrKind::Paraformer,
            name: "Paraformer-large",
            desc: tr(
                "适合纯中文会议，速度快、内存占用小。热词由大模型在纪要里纠正",
                "Chinese only. Fast and light on memory. The language model corrects hotwords in the minutes.",
            ),
            size: paraformer_downloads().iter().map(|d| d.size).sum(),
        },
        ModelInfo {
            kind: AsrKind::SenseVoice,
            name: "SenseVoice",
            desc: tr(
                "多语种：中、英、日、韩、粤语混着说也能认；纯中文会议的错字比 Paraformer 多一些",
                "Multilingual: Chinese, English, Japanese, Korean and Cantonese, even mixed; a few more errors than Paraformer on all-Chinese meetings",
            ),
            size: 165_783_878,
        },
        ModelInfo {
            kind: AsrKind::FunAsrNano,
            name: "Fun-ASR-Nano",
            desc: tr(
                "最准、断句最自然，识别时直接用上热词（人名、项目代号）；速度约为 Paraformer 的 1/4，内存约 2 GB",
                "Most accurate with the most natural sentence breaks, and uses hotwords (names, project code names) while recognizing; about 1/4 the speed of Paraformer, about 2 GB of memory",
            ),
            size: 841_730_611,
        },
        ModelInfo {
            kind: AsrKind::Parakeet,
            name: "Parakeet-TDT 0.6B v2",
            desc: tr(
                "只认英文：英文会议最准，自带标点和大小写；速度约为 Paraformer 的 1/3，比 Fun-ASR-Nano 省电得多",
                "English only: the most accurate for English meetings, with punctuation and capitalization; about 1/3 the speed of Paraformer and far lighter than Fun-ASR-Nano",
            ),
            size: 482_440_461,
        },
    ]
}

/// 可选模型的发布包（sherpa-onnx 打包好的，解压即用）
fn archive(kind: AsrKind) -> Option<(&'static str, &'static str)> {
    match kind {
        // X-ASR 不是 sherpa-onnx 的发布包，是几个单独的文件，见 [`xasr_downloads`]
        AsrKind::Paraformer | AsrKind::AppleSpeech | AsrKind::XAsr => None,
        AsrKind::XAsrInt8 => Some((
            "sherpa-onnx-x-asr-zipformer-transducer-zh-en-punct-int8-2026-06-03",
            "download/x-asr-int8.tar.bz2",
        )),
        AsrKind::SenseVoice => Some(("sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2025-09-09", "download/sensevoice.tar.bz2")),
        AsrKind::FunAsrNano => Some(("sherpa-onnx-funasr-nano-int8-2025-12-30", "download/funasr-nano.tar.bz2")),
        AsrKind::Parakeet => Some(("sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8", "download/parakeet.tar.bz2")),
    }
}

fn paraformer_downloads() -> Vec<Download> {
    vec![
        Download { url: format!("{MODELSCOPE}/model_quant.onnx"), to: "download/paraformer.onnx", size: 238_380_216 },
        Download { url: format!("{MODELSCOPE}/am.mvn"), to: "download/am.mvn", size: 11_203 },
        Download { url: format!("{MODELSCOPE}/tokens.json"), to: "download/tokens.json", size: 93_676 },
    ]
}

/// 声纹和 VAD 共用，标点根据识别引擎选取。
fn base_downloads(source: Source) -> Vec<Download> {
    if source == Source::Cn {
        // 和 GitHub 上的结果实测一致：分段、说话人完全相同，只是标点偶尔差一个逗号（完整版 vs 量化版）
        return vec![
            Download { url: format!("{MS_PUNCT}/model.onnx"), to: "punct/model.onnx", size: 294_372_519 },
            Download {
                url: format!("{HF_MIRROR}/speaker-embedding-models/resolve/main/3dspeaker_speech_campplus_sv_zh-cn_16k-common.onnx"),
                to: "campplus_zh.onnx",
                size: 28_281_138,
            },
            Download { url: format!("{HF_MIRROR}/vad/resolve/main/silero_vad.onnx"), to: "silero_vad.onnx", size: 1_807_522 },
        ];
    }
    vec![
        Download { url: format!("{SHERPA}/punctuation-models/{PUNCT_TAR}.tar.bz2"), to: "download/punct.tar.bz2", size: 64_000_000 },
        Download {
            url: format!("{SHERPA}/speaker-recongition-models/3dspeaker_speech_campplus_sv_zh-cn_16k-common.onnx"),
            to: "campplus_zh.onnx",
            size: 28_281_138,
        },
        Download { url: format!("{SHERPA}/asr-models/silero_vad.onnx"), to: "silero_vad.onnx", size: 643_854 },
    ]
}

/// 下载计划同时供首装、设置页和进度提示使用。
fn downloads(kind: AsrKind, source: Source) -> Vec<Download> {
    let mut list = base_downloads(source);
    if kind.punctuates() {
        list.retain(|d| !matches!(d.to, "punct/model.onnx" | "download/punct.tar.bz2"));
    }
    match kind {
        AsrKind::AppleSpeech => {}
        AsrKind::XAsr => list.extend(xasr_downloads(source)),
        AsrKind::Paraformer => list.extend(paraformer_downloads()),
        other => {
            let (name, to) = archive(other).expect("archive for packaged ASR model");
            let size = catalog().iter().find(|m| m.kind == other).unwrap().size;
            list.push(Download { url: format!("{SHERPA}/asr-models/{name}.tar.bz2"), to, size });
        }
    }
    list
}

fn pending(paths: &ModelPaths, kind: AsrKind, source: Source) -> Vec<Download> {
    downloads(kind, source).into_iter().filter(|d| !final_exists(paths, d.to)).collect()
}

pub fn total_size(source: Source) -> u64 {
    downloads(AsrKind::DEFAULT, source).iter().map(|d| d.size).sum()
}

/// 未安装时按实际缺少的文件估算，已安装时只显示识别模型本身的大小。
pub(crate) fn size_mb(paths: &ModelPaths, model: &ModelInfo, source: Source) -> u64 {
    let bytes = if paths.ready_for(model.kind) {
        model.size
    } else {
        pending(paths, model.kind, source).iter().map(|d| d.size).sum()
    };
    (bytes + 500_000) / 1_000_000
}

/// 把 `list` 下完还要占多少空间：扣掉已经下好的部分；`download/` 里的是中间文件，解压、转换时会和成品同时占着磁盘
fn space_needed(paths: &ModelPaths, list: &[Download]) -> u64 {
    list.iter()
        .map(|d| {
            let dest = paths.dir.join(d.to);
            let have = if download_complete(&dest, &d.url) {
                d.size
            } else {
                fs::metadata(model_part(&dest, &d.url)).map(|m| m.len()).unwrap_or(0)
            };
            let unpacked = if d.to.ends_with(".tar.bz2") { d.size * 3 / 2 } else if d.to.starts_with("download/") { d.size } else { 0 };
            d.size.saturating_sub(have) + unpacked
        })
        .sum()
}

/// 模型目录里属于听过的东西；换位置后清理旧目录只碰这些，用户放在旁边的文件不动
pub const OWNED: [&str; 12] = [
    "paraformer", "sensevoice", "funasr-nano", "apple-speech", "parakeet", "x-asr", "x-asr-int8", "punct", "download",
    "silero_vad.onnx", "campplus_zh.onnx", "active-asr.txt",
];

pub fn owned_bytes(dir: &Path) -> u64 {
    OWNED.iter().map(|n| crate::meetings::size_of(&dir.join(n))).sum()
}

/// 删掉旧模型目录里的模型，返回腾出多少；目录空了也一起删
pub fn remove_owned(dir: &Path) -> Result<u64, String> {
    let before = owned_bytes(dir);
    for name in OWNED {
        let path = dir.join(name);
        let Ok(meta) = fs::symlink_metadata(&path) else { continue };
        if meta.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) }.map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let _ = fs::remove_dir(dir);
    Ok(before)
}

/// 下载一个识别模型及其缺少的依赖。`progress(已下载字节, 总字节)`。
pub fn ensure_model(
    paths: &ModelPaths,
    kind: AsrKind,
    source: Source,
    mut progress: impl FnMut(u64, u64),
) -> Result<(), String> {
    if paths.ready_for(kind) {
        return Ok(());
    }
    let list = pending(paths, kind, source);
    let need = space_needed(paths, &list);
    if let Some(free) = crate::platform::free_bytes(&paths.dir).filter(|free| *free < need) {
        let (need, free, dir) = (need.div_ceil(1_000_000), free / 1_000_000, paths.dir.display());
        return Err(tr(
            &format!("磁盘空间不够：下载和解压还需要约 {need} MB，{dir} 所在的磁盘只剩 {free} MB。请换个下载位置，或先清理磁盘"),
            &format!("Not enough disk space: about {need} MB more is needed, but the disk holding {dir} has {free} MB free. Choose another download location or free up space"),
        ).into());
    }
    fetch_all(paths, &list, &mut progress)?;
    if !kind.punctuates() && !paths.punct().is_file() {
        extract_punct(&paths.dir.join("download/punct.tar.bz2"), &paths.dir.join("punct"))?;
    }
    if !paths.asr_ready(kind) {
        if kind == AsrKind::Paraformer {
            prepare_paraformer(&paths.dir.join("download"), &paths.asr_dir(kind))?;
        } else if let Some((_, tar)) = archive(kind) {
            let package = paths.dir.join(tar);
            extract_dir(&package, paths, kind).inspect_err(|_| {
                if kind == AsrKind::XAsrInt8 {
                    // The download marker otherwise makes every retry reuse the rejected archive.
                    let _ = fs::remove_file(ok_marker(&package));
                    let _ = fs::remove_file(&package);
                    let _ = fs::remove_dir_all(paths.asr_dir(kind).with_extension("tmp"));
                }
            })?;
        }
    }
    if !paths.ready_for(kind) {
        return Err(tr(
            "模型下载完了但文件不全，请重新下载",
            "Some model files are missing. Please retry the download.",
        ).into());
    }
    cleanup(paths, &list);
    Ok(())
}

/// X-ASR 的四个文件直接下到模型目录（断点续传；下完的文件跳过）
fn xasr_downloads(source: Source) -> Vec<Download> {
    const TO: [&str; 4] = ["x-asr/encoder-1920ms.onnx", "x-asr/decoder-1920ms.onnx", "x-asr/joiner-1920ms.onnx", "x-asr/tokens.txt"];
    let host = match source {
        Source::Cn => "https://hf-mirror.com",
        Source::Github => "https://huggingface.co",
    };
    XASR_FILES
        .iter()
        .zip(TO)
        .zip(XASR_SIZES)
        .map(|((file, to), size)| Download { url: format!("{host}/{XASR_PATH}/{file}"), to, size })
        .collect()
}

/// 删除一个可选的识别模型，保留默认引擎和系统管理的模型。
pub fn remove_model(paths: &ModelPaths, kind: AsrKind) -> Result<(), String> {
    if matches!(kind, AsrKind::DEFAULT | AsrKind::AppleSpeech) {
        return Err(tr("默认模型不能删除", "The default model can't be deleted").into());
    }
    fs::remove_dir_all(paths.asr_dir(kind)).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e.to_string()) })
}

fn ok_marker(dest: &Path) -> PathBuf {
    dest.with_extension(format!("{}.ok", dest.extension().and_then(|e| e.to_str()).unwrap_or("")))
}

// Mirrors can serve different models under the same file name. Leave unlabelled legacy parts alone.
fn model_part(dest: &Path, url: &str) -> PathBuf {
    let key: String = Sha256::digest(url.as_bytes()).iter().take(12).map(|b| format!("{b:02x}")).collect();
    let mut name = dest.as_os_str().to_owned();
    name.push(format!(".{key}.part"));
    PathBuf::from(name)
}

// Download.size is a progress estimate. Bind the marker to the actual verified transfer length.
fn download_complete(dest: &Path, url: &str) -> bool {
    let Ok(meta) = fs::metadata(dest) else { return false };
    meta.is_file() && meta.len() > 0
        && fs::read_to_string(ok_marker(dest)).is_ok_and(|s| s == format!("{}\n{url}", meta.len()))
}

fn fetch_all(paths: &ModelPaths, list: &[Download], progress: &mut impl FnMut(u64, u64)) -> Result<(), String> {
    let total: u64 = list.iter().map(|d| d.size).sum();
    let mut done_before = 0u64;
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        // 阻塞客户端的超时按每次等待算（等响应头、每读一块），不是整个下载：
        // 连着但不来数据（国内连 GitHub 常见）30 秒就断开，从断点重连
        .timeout(Duration::from_secs(30))
        .user_agent("tingo")
        .build()
        .map_err(|e| e.to_string())?;
    for d in list {
        let dest = paths.dir.join(d.to);
        if !final_exists(paths, d.to) && !download_complete(&dest, &d.url) {
            let part = model_part(&dest, &d.url);
            let len = fetch_to(&client, &d.url, &dest, &part, |n| progress(done_before + n, total))?;
            fs::write(ok_marker(&dest), format!("{len}\n{}", d.url)).map_err(|e| e.to_string())?;
        }
        done_before += d.size;
        progress(done_before, total);
    }
    Ok(())
}

/// 断点续传用的完成标记和下载的压缩包，全部就绪后就不需要了
fn cleanup(paths: &ModelPaths, list: &[Download]) {
    fs::remove_dir_all(paths.dir.join("download")).ok();
    for d in list {
        let _ = fs::remove_file(ok_marker(&paths.dir.join(d.to)));
    }
}

/// 首次启动安装默认引擎，已有选择时补齐该引擎的依赖。
pub fn ensure(paths: &ModelPaths, source: Source, progress: impl FnMut(u64, u64)) -> Result<(), String> {
    ensure_model(paths, paths.active(), source, progress)
}

/// 中间文件（download/ 下的）在最终产物已就绪时不用再下。
fn final_exists(paths: &ModelPaths, to: &str) -> bool {
    match to {
        "download/paraformer.onnx" | "download/am.mvn" | "download/tokens.json" => {
            paths.paraformer().is_file() && paths.tokens().is_file()
        }
        "download/punct.tar.bz2" | "punct/model.onnx" => paths.punct().is_file(),
        "download/x-asr-int8.tar.bz2" => paths.asr_ready(AsrKind::XAsrInt8),
        "download/sensevoice.tar.bz2" => paths.asr_ready(AsrKind::SenseVoice),
        "download/funasr-nano.tar.bz2" => paths.asr_ready(AsrKind::FunAsrNano),
        "download/parakeet.tar.bz2" => paths.asr_ready(AsrKind::Parakeet),
        other => paths.dir.join(other).is_file(),
    }
}

/// 断点续传下载，失败自动重试几次（GitHub 在国内经常中途断开）。
/// 下载到 dest（先写 .part，断点续传、失败重试）。`progress(已写字节)`。
pub fn fetch(
    client: &reqwest::blocking::Client,
    url: &str,
    dest: &Path,
    progress: impl FnMut(u64),
) -> Result<(), String> {
    // The installer updater explicitly clears this path before each new download.
    fetch_to(client, url, dest, &dest.with_extension("part"), progress).map(|_| ())
}

// Return the exclusive end of this response and the length of the entire representation.
fn resume_range(header: &str, have: u64, len: Option<u64>) -> Option<(u64, u64)> {
    let (unit, bytes) = header.split_once(' ')?;
    let (range, total) = bytes.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    let start = start.parse::<u64>().ok()?;
    let end = end.parse::<u64>().ok()?.checked_add(1)?;
    let total = total.parse::<u64>().ok()?;
    (unit.eq_ignore_ascii_case("bytes") && have > 0 && start == have && start < end && end <= total
        && len.is_none_or(|n| n == end - start)).then_some((end, total))
}

// A rejected offset must stay invalid even if the full request fails before
// opening the file. Only discard the in-progress transfer, never the installed file.
fn discard_rejected_part(part: &Path) -> Result<(), String> {
    match fs::remove_file(part) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

fn fetch_to(
    client: &reqwest::blocking::Client,
    url: &str,
    dest: &Path,
    part: &Path,
    mut progress: impl FnMut(u64),
) -> Result<u64, String> {
    use reqwest::{header::CONTENT_RANGE, StatusCode};

    fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
    let mut last_err = String::new();
    let mut restart = false;
    for attempt in 0..8 {
        if std::mem::take(&mut restart) {
            discard_rejected_part(part)?;
        } else if attempt > 0 {
            std::thread::sleep(Duration::from_secs(2));
        }
        let have = fs::metadata(part).map(|m| m.len()).unwrap_or(0);
        let mut req = client.get(url).header("Accept-Encoding", "identity");
        if have > 0 {
            req = req.header("Range", format!("bytes={have}-"));
        }
        let mut resp = match req.send() {
            Ok(r) if r.status() == StatusCode::OK || r.status() == StatusCode::PARTIAL_CONTENT => r,
            Ok(r) => {
                // A 416 can also mean the partial file is larger than the current object.
                restart = have > 0 && r.status() == StatusCode::RANGE_NOT_SATISFIABLE;
                last_err = format!("HTTP {}", r.status());
                continue;
            }
            Err(e) => {
                last_err = e.to_string();
                continue;
            }
        };
        // 服务器不支持续传时从头写
        let resumed = resp.status() == StatusCode::PARTIAL_CONTENT;
        let (end, total) = if resumed {
            let range = resp.headers().get(CONTENT_RANGE).and_then(|v| v.to_str().ok());
            let Some((end, total)) = range.and_then(|r| resume_range(r, have, resp.content_length())) else {
                last_err = tr("下载断点不匹配", "Invalid Content-Range").into();
                restart = true;
                continue;
            };
            (Some(end), Some(total))
        } else if resp.headers().contains_key(CONTENT_RANGE) {
            last_err = tr("下载范围不匹配", "Unexpected Content-Range").into();
            restart = have > 0;
            continue;
        } else {
            (resp.content_length(), resp.content_length())
        };
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .append(resumed)
            .truncate(!resumed)
            .open(part)
            .map_err(|e| e.to_string())?;
        let mut written = if resumed { have } else { 0 };
        let mut buf = vec![0u8; 1 << 16];
        let result = loop {
            match resp.read(&mut buf) {
                Ok(0) => break Ok(()),
                Ok(n) => {
                    if end.is_some_and(|limit| written + n as u64 > limit) {
                        restart = true;
                        break Err(tr("下载长度不匹配", "Download length mismatch").to_string());
                    }
                    file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
                    written += n as u64;
                    progress(written);
                }
                Err(e) => break Err(e.to_string()),
            }
        };
        match result {
            Ok(()) if written > 0 && total.is_none_or(|len| len == written)
                && file.metadata().map_err(|e| e.to_string())?.len() == written => {
                drop(file);
                fs::rename(part, dest).map_err(|e| e.to_string())?;
                return Ok(written);
            }
            Ok(()) => last_err = tr("下载尚未完成", "Incomplete download").into(),
            Err(e) => last_err = e,
        }
    }
    // Keep interrupted transfers for the next call, except a range rejected on the final attempt.
    if restart {
        discard_rejected_part(part)?;
    }
    Err(tr(
        &format!("下载失败（{url}）：{last_err}"),
        &format!("Download failed ({url}): {last_err}"),
    )
    .into())
}

/// FunASR 官方 Paraformer ONNX → sherpa-onnx：补元数据、词表改成 "符号 编号" 一行一个。
pub fn prepare_paraformer(src: &Path, dst: &Path) -> Result<(), String> {
    let model = dst.join("model.int8.onnx");
    let tokens_txt = dst.join("tokens.txt");
    if model.is_file() && tokens_txt.is_file() {
        return Ok(());
    }
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    let mvn = fs::read_to_string(src.join("am.mvn"))
        .map_err(|e| tr(&format!("读 am.mvn：{e}"), &format!("Reading am.mvn: {e}")).to_string())?;
    let tokens: Vec<String> = serde_json::from_str(
        &fs::read_to_string(src.join("tokens.json"))
            .map_err(|e| tr(&format!("读 tokens.json：{e}"), &format!("Reading tokens.json: {e}")).to_string())?,
    )
    .map_err(|e| tr(&format!("tokens.json 格式不对：{e}"), &format!("tokens.json is malformed: {e}")).to_string())?;
    let lines: String = tokens
        .iter()
        .enumerate()
        .map(|(i, t)| format!("{t} {i}\n"))
        .collect();
    fs::write(&tokens_txt, lines).map_err(|e| e.to_string())?;

    let meta = [
        ("lfr_window_size", "7".to_string()),
        ("lfr_window_shift", "6".to_string()),
        ("neg_mean", join(&mvn_vector(&mvn, "<AddShift>")?)),
        ("inv_stddev", join(&mvn_vector(&mvn, "<Rescale>")?)),
        ("vocab_size", tokens.len().to_string()),
        ("model_type", "paraformer".to_string()),
        ("version", "1".to_string()),
    ];
    let tmp = dst.join("model.int8.onnx.tmp");
    fs::copy(src.join("paraformer.onnx"), &tmp)
        .map_err(|e| tr(&format!("复制模型：{e}"), &format!("Copying the model: {e}")).to_string())?;
    let mut f = OpenOptions::new()
        .append(true)
        .open(&tmp)
        .map_err(|e| e.to_string())?;
    for (k, v) in &meta {
        f.write_all(&metadata_entry(k, v))
            .map_err(|e| e.to_string())?;
    }
    drop(f);
    fs::rename(&tmp, &model).map_err(|e| e.to_string())
}

fn join(v: &[f32]) -> String {
    v.iter()
        .map(|x| x.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

/// am.mvn 里 `<AddShift>` / `<Rescale>` 后面方括号中的向量。
fn mvn_vector(mvn: &str, tag: &str) -> Result<Vec<f32>, String> {
    let after = mvn
        .split_once(tag)
        .ok_or_else(|| tr(&format!("am.mvn 里没有 {tag}"), &format!("{tag} not found in am.mvn")).to_string())?
        .1;
    let body = after
        .split_once('[')
        .and_then(|(_, b)| b.split_once(']'))
        .ok_or_else(|| tr(&format!("{tag} 格式不对"), &format!("{tag} is malformed")).to_string())?
        .0;
    body.split_whitespace()
        .map(|x| {
            x.parse()
                .map_err(|_| tr(&format!("{tag} 里有非数字：{x}"), &format!("Non-number in {tag}: {x}")).to_string())
        })
        .collect()
}

/// ModelProto.metadata_props（字段 14，length-delimited）的一条 StringStringEntryProto{key=1, value=2}。
fn metadata_entry(key: &str, value: &str) -> Vec<u8> {
    let mut entry = Vec::new();
    for (field, s) in [(1u8, key), (2u8, value)] {
        entry.push((field << 3) | 2);
        varint(&mut entry, s.len() as u64);
        entry.extend_from_slice(s.as_bytes());
    }
    let mut out = vec![(14 << 3) | 2];
    varint(&mut out, entry.len() as u64);
    out.extend(entry);
    out
}

fn varint(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

fn extract_punct(tar_bz2: &Path, dst: &Path) -> Result<(), String> {
    let model = dst.join("model.int8.onnx");
    if model.is_file() {
        return Ok(());
    }
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    let f = File::open(tar_bz2).map_err(|e| {
        tr(&format!("打开标点模型包：{e}"), &format!("Opening the punctuation model archive: {e}")).to_string()
    })?;
    let mut archive = tar::Archive::new(bzip2::read::BzDecoder::new(f));
    for entry in archive.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        let path: PathBuf = entry.path().map_err(|e| e.to_string())?.into_owned();
        if path.file_name().is_some_and(|n| n == "model.int8.onnx") {
            let tmp = dst.join("model.int8.onnx.tmp");
            entry.unpack(&tmp).map_err(|e| e.to_string())?;
            return fs::rename(&tmp, &model).map_err(|e| e.to_string());
        }
    }
    Err(tr("标点模型包里没有 model.int8.onnx", "model.int8.onnx not found in the punctuation model archive").into())
}

/// 解压 sherpa-onnx 的模型包：去掉最外层目录，跳过示例音频和说明。先解到临时目录，完整了再改名。
fn extract_dir(tar_bz2: &Path, paths: &ModelPaths, kind: AsrKind) -> Result<(), String> {
    let dst = paths.asr_dir(kind);
    // The compact package includes a Python demo and a separate BPE model.
    // It has a fixed four-file layout, unlike models with runtime tokenizer assets.
    let required = (kind == AsrKind::XAsrInt8).then(|| paths.asr_files(kind));
    let tmp = dst.with_extension("tmp");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let f = File::open(tar_bz2)
        .map_err(|e| tr(&format!("打开模型包：{e}"), &format!("Opening the model archive: {e}")).to_string())?;
    let mut archive = tar::Archive::new(bzip2::read::BzDecoder::new(f));
    for entry in archive.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        let path: PathBuf = entry.path().map_err(|e| e.to_string())?.into_owned();
        let rel: PathBuf = path.components().skip(1).collect();
        let skip = rel.as_os_str().is_empty()
            || rel.starts_with("test_wavs")
            || required.as_ref().is_some_and(|files| !files.contains(&dst.join(&rel)))
            || rel.extension().is_some_and(|e| e == "md")
            || rel.components().any(|c| matches!(c, std::path::Component::ParentDir));
        if skip || !entry.header().entry_type().is_file() {
            continue;
        }
        let out = tmp.join(&rel);
        fs::create_dir_all(out.parent().unwrap()).map_err(|e| e.to_string())?;
        entry.unpack(&out).map_err(|e| e.to_string())?;
    }
    if let Some(files) = required {
        for file in files {
            let rel = file.strip_prefix(&dst).map_err(|e| e.to_string())?;
            if !tmp.join(rel).is_file() || tmp.join(rel).metadata().map_err(|e| e.to_string())?.len() == 0 {
                let _ = fs::remove_dir_all(&tmp);
                return Err(tr("模型包不完整，请重新下载", "The model archive is incomplete. Please download it again.").into());
            }
        }
    }
    let _ = fs::remove_dir_all(&dst);
    fs::rename(&tmp, dst).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resume_requires_an_exact_offset_and_a_known_total() {
        assert_eq!(resume_range("bytes 3-5/6", 3, Some(3)), Some((6, 6)));
        assert_eq!(resume_range("bytes 3-4/6", 3, None), Some((5, 6)));
        for range in ["bytes 2-5/6", "bytes 3-5/*", "bytes 3-6/6", "bytes 3-2/6", "bytes */3", "items 3-5/6"] {
            assert_eq!(resume_range(range, 3, None), None, "{range}");
        }
        assert_eq!(resume_range("bytes 3-5/6", 3, Some(2)), None);
        assert_eq!(resume_range("bytes 0-5/6", 0, None), None);
    }

    #[test]
    fn partial_downloads_and_markers_belong_to_their_source() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&dir).unwrap();
        let paths = ModelPaths::new(&dir);
        let vad = |src| base_downloads(src).into_iter().find(|d| d.to == "silero_vad.onnx").unwrap();
        let (cn, gh) = (vad(Source::Cn), vad(Source::Github));
        let dest = dir.join(cn.to);
        let marker = ok_marker(&dest);
        fs::write(model_part(&dest, &cn.url), b"abc").unwrap();
        assert_eq!(space_needed(&paths, std::slice::from_ref(&cn)), cn.size - 3);
        assert_eq!(space_needed(&paths, std::slice::from_ref(&gh)), gh.size);
        fs::write(&marker, format!("3\n{}", cn.url)).unwrap();
        assert!(!download_complete(&dest, &cn.url));
        fs::write(&dest, b"ab").unwrap();
        assert!(!download_complete(&dest, &cn.url));
        fs::write(&dest, b"abc").unwrap();
        assert!(download_complete(&dest, &cn.url));
        assert!(!download_complete(&dest, &gh.url));
        fs::remove_dir_all(dir).unwrap();
    }

    // The fixture serves exactly one response per connection. Check the actual Range
    // header after writing the response so a failed assertion isn't a network error.
    fn check_transfer(steps: &'static [(Option<&'static str>, &'static str)], expected: &[u8]) {
        use std::io::{BufRead, BufReader};
        use std::net::TcpListener;

        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("silero_vad.onnx");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model", listener.local_addr().unwrap());
        let part = model_part(&dest, &url);
        fs::write(&part, b"abc").unwrap();
        let worker = std::thread::spawn(move || {
            for &(range, response) in steps {
                let (mut socket, _) = listener.accept().unwrap();
                let request = BufReader::new(&socket).lines().map(Result::unwrap)
                    .take_while(|s| !s.is_empty()).collect::<Vec<_>>();
                let ranges = request.iter().filter_map(|line| {
                    let (key, value) = line.split_once(':')?;
                    key.eq_ignore_ascii_case("range").then(|| value.trim())
                }).collect::<Vec<_>>();
                let (status, headers) = response.split_once("\r\n").unwrap();
                let reply = format!("HTTP/1.1 {status}\r\nConnection: close\r\n{headers}");
                socket.write_all(reply.as_bytes()).unwrap();
                assert_eq!(ranges.as_slice(), range.as_slice(), "{status}");
            }
        });
        let client = reqwest::blocking::Client::builder().no_proxy().timeout(Duration::from_secs(3)).build().unwrap();
        let size = fetch_to(&client, &url, &dest, &part, |_| {}).unwrap();
        assert_eq!(size, expected.len() as u64);
        assert_eq!(fs::read(&dest).unwrap(), expected);
        assert!(!part.exists());
        fs::remove_dir_all(dir).unwrap();
        worker.join().unwrap();
    }

    const RESUME: Option<&str> = Some("bytes=3-");
    const BAD_RANGE: &str = "206 Partial Content\r\nContent-Range: bytes 0-2/3\r\nContent-Length: 3\r\n\r\nbad";
    const REJECTED: &str = "416 Range Not Satisfiable\r\nContent-Range: bytes */3\r\nContent-Length: 0\r\n\r\n";
    const REPLACEMENT: &str = "200 OK\r\nContent-Length: 3\r\n\r\nnew";

    #[test]
    fn only_a_valid_partial_response_can_append_to_a_model() {
        check_transfer(&[(RESUME, "206 Partial Content\r\nContent-Range: bytes 3-5/6\r\nContent-Length: 3\r\n\r\ndef")], b"abcdef");
        check_transfer(&[(RESUME, BAD_RANGE), (None, REPLACEMENT)], b"new");
        check_transfer(&[(RESUME, REJECTED), (None, REPLACEMENT)], b"new");
    }

    #[test]
    fn a_failed_restart_does_not_revive_a_rejected_range() {
        const BUSY: &str = "503 Service Unavailable\r\nContent-Length: 0\r\n\r\n";
        check_transfer(&[(RESUME, REJECTED), (None, BUSY), (None, REPLACEMENT)], b"new");
        check_transfer(&[(RESUME, BAD_RANGE), (None, BUSY), (None, REPLACEMENT)], b"new");
    }

    #[test]
    fn interrupted_replacement_resumes_only_its_own_bytes() {
        check_transfer(&[
            (RESUME, REJECTED),
            (None, "200 OK\r\nContent-Length: 6\r\n\r\nxy"),
            (Some("bytes=2-"), "206 Partial Content\r\nContent-Range: bytes 2-5/6\r\nContent-Length: 4\r\n\r\nz123"),
        ], b"xyz123");
    }

    #[test]
    fn compact_install_allows_a_fresh_download_after_a_bad_archive() {
        let paths = ModelPaths::new(std::env::temp_dir().join(uuid::Uuid::new_v4().to_string()));
        let kind = AsrKind::XAsrInt8;
        for file in paths.required_files(AsrKind::XAsr) {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, b"installed").unwrap();
        }
        paths.set_active(AsrKind::XAsr).unwrap();
        let list = pending(&paths, kind, Source::Github);
        assert_eq!(list.len(), 1);
        let package = paths.dir.join(list[0].to);
        fs::create_dir_all(package.parent().unwrap()).unwrap();
        fs::write(&package, b"broken archive").unwrap();
        let marker = ok_marker(&package);
        fs::write(&marker, format!("{}\n{}", fs::metadata(&package).unwrap().len(), list[0].url)).unwrap();

        assert!(ensure_model(&paths, kind, Source::Github, |_, _| {}).is_err());
        assert!(!marker.exists(), "retry must not skip the download");
        assert!(!package.exists());
        assert!(!paths.asr_dir(kind).with_extension("tmp").exists());
        assert_eq!(paths.active(), AsrKind::XAsr);
        assert!(paths.ready() && !paths.ready_for(kind));
        fs::remove_dir_all(paths.dir).unwrap();
    }

    #[test]
    fn compact_package_ignores_demos_and_checks_completeness_before_replacing_files() {
        let paths = ModelPaths::new(std::env::temp_dir().join(uuid::Uuid::new_v4().to_string()));
        let kind = AsrKind::XAsrInt8;
        let dir = paths.asr_dir(kind);
        let archive = paths.dir.join("archive.tar.bz2");
        fs::create_dir_all(&dir).unwrap();
        let files = paths.asr_files(kind);
        fs::write(&files[0], b"existing").unwrap();

        let write_archive = |count: usize| {
            let writer = bzip2::write::BzEncoder::new(File::create(&archive).unwrap(), bzip2::Compression::fast());
            let mut builder = tar::Builder::new(writer);
            let extras = [dir.join("demo.py"), dir.join("bpe.model"), dir.join("extra/tokens.txt")];
            for file in files.iter().take(count).chain(extras.iter()) {
                let mut header = tar::Header::new_gnu();
                header.set_size(4);
                header.set_mode(0o600);
                header.set_cksum();
                let rel = Path::new("pkg").join(file.strip_prefix(&dir).unwrap());
                builder.append_data(&mut header, rel, &b"data"[..]).unwrap();
            }
            builder.into_inner().unwrap().finish().unwrap();
        };

        write_archive(3);
        assert!(extract_dir(&archive, &paths, kind).is_err());
        assert_eq!(fs::read(&files[0]).unwrap(), b"existing");
        write_archive(4);
        extract_dir(&archive, &paths, kind).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 4);
        assert!(paths.asr_ready(kind));
        fs::remove_dir_all(&paths.dir).unwrap();
    }

    #[test]
    fn compact_x_asr_is_separate_and_reuses_the_base_models() {
        let paths = ModelPaths::new(std::env::temp_dir().join(uuid::Uuid::new_v4().to_string()));
        let kind = AsrKind::from_id("x-asr-int8").expect("optional compact X-ASR");
        assert!(kind.punctuates() && !kind.uses_language());
        assert_ne!(paths.asr_dir(kind), paths.asr_dir(AsrKind::XAsr));
        for file in paths.required_files(AsrKind::XAsr) {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, []).unwrap();
        }
        assert!(paths.ready() && !paths.ready_for(kind));
        for source in [Source::Github, Source::Cn] {
            let needed = pending(&paths, kind, source);
            assert_eq!(needed.len(), 1);
            assert_eq!(needed[0].size, 136_396_739);
            assert!(needed[0].url.ends_with("zh-en-punct-int8-2026-06-03.tar.bz2"));
        }
        fs::create_dir_all(paths.asr_dir(kind)).unwrap();
        for file in paths.asr_files(kind) {
            fs::write(file, []).unwrap();
        }
        assert!(paths.ready_for(kind) && pending(&paths, kind, Source::Github).is_empty());
        assert_eq!(paths.active(), AsrKind::XAsr);
        paths.set_active(kind).unwrap();
        assert_eq!(paths.active(), kind);
        assert!(paths.ready() && paths.ready_for(AsrKind::XAsr));
        fs::remove_dir_all(paths.dir).unwrap();
    }

    #[test]
    fn first_install_only_needs_x_asr_vad_and_speaker() {
        let paths = ModelPaths::new(std::env::temp_dir().join(format!("tingo-x-asr-{}", uuid::Uuid::new_v4())));
        assert_eq!(paths.active(), AsrKind::XAsr);
        assert!(!paths.ready());
        let mut expected: Vec<_> = paths.required_files(AsrKind::XAsr).collect();
        expected.sort();
        assert_eq!(expected.len(), 6);
        assert!(!expected.contains(&paths.punct()));
        for (source, bytes) in [(Source::Github, 643_511_877), (Source::Cn, 644_675_545)] {
            let mut plan: Vec<_> = pending(&paths, paths.active(), source).iter().map(|d| paths.dir.join(d.to)).collect();
            plan.sort();
            assert_eq!(plan, expected);
            assert_eq!(total_size(source), bytes);
        }
        for path in expected {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "test").unwrap();
        }
        assert!(paths.ready());
        ensure(&paths, Source::Cn, |_, _| panic!("unexpected download")).unwrap();
        assert!(remove_model(&paths, AsrKind::XAsr).is_err());
        // 从 X-ASR 切到中文模型时仍会补齐标点，但不会重下声纹和 VAD。
        for kind in [AsrKind::Paraformer, AsrKind::SenseVoice] {
            let list = pending(&paths, kind, Source::Github);
            assert!(list.iter().any(|d| d.to == "download/punct.tar.bz2"));
            assert!(!list.iter().any(|d| d.to.starts_with("x-asr/") || d.to == "campplus_zh.onnx" || d.to == "silero_vad.onnx"));
        }
        fs::remove_dir_all(paths.dir).unwrap();
    }

    #[test]
    fn upgrades_keep_working_offline_and_respect_explicit_choices() {
        let paths = ModelPaths::new(std::env::temp_dir().join(format!("tingo-upgrade-{}", uuid::Uuid::new_v4())));
        let install = |kind| {
            for path in paths.required_files(kind) {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, "test").unwrap();
            }
        };
        install(AsrKind::Paraformer);
        assert_eq!(paths.active(), AsrKind::Paraformer);
        assert!(paths.ready());
        install(AsrKind::XAsr);
        assert_eq!(paths.active(), AsrKind::XAsr);
        paths.set_active(AsrKind::Paraformer).unwrap();
        assert_eq!(paths.active(), AsrKind::Paraformer);
        fs::remove_file(paths.punct()).unwrap();
        assert!(!paths.ready());
        assert!(paths.ready_for(AsrKind::XAsr));
        paths.set_active(AsrKind::XAsr).unwrap();
        remove_model(&paths, AsrKind::Paraformer).unwrap();
        assert!(paths.ready());
        assert!(!paths.paraformer().exists());
        fs::remove_dir_all(paths.dir).unwrap();
    }

    #[test]
    fn space_needed_counts_unpacking_and_what_is_already_there() {
        let dir = std::env::temp_dir().join(format!("tingo-space-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(dir.join("x-asr")).unwrap();
        let paths = ModelPaths::new(&dir);
        let d = |to: &'static str, size| Download { url: String::new(), to, size };
        assert_eq!(space_needed(&paths, &[d("x-asr/encoder.onnx", 1000)]), 1000);
        assert_eq!(space_needed(&paths, &[d("download/a.tar.bz2", 1000)]), 2500);
        // 断点续传：已经下了 400
        let dest = dir.join("x-asr/encoder.onnx");
        fs::write(dest.with_extension("part"), vec![0; 400]).unwrap();
        assert_eq!(space_needed(&paths, &[d("x-asr/encoder.onnx", 1000)]), 1000);
        fs::write(model_part(&dest, ""), vec![0; 400]).unwrap();
        assert_eq!(space_needed(&paths, &[d("x-asr/encoder.onnx", 1000)]), 600);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_optional_model_has_a_catalog_entry_and_an_archive() {
        for kind in AsrKind::ALL {
            let info = catalog().into_iter().find(|m| m.kind == kind).expect("in the catalog");
            let packaged = !matches!(kind, AsrKind::Paraformer | AsrKind::AppleSpeech | AsrKind::XAsr);
            assert_eq!(archive(kind).is_some(), packaged, "{kind:?}");
            assert!(!packaged || info.size > 0, "{kind:?}");
        }
        // X-ASR 是四个单独的文件，下到模型目录里 asr_files 要找的位置
        let paths = ModelPaths::new("/m");
        let list = xasr_downloads(Source::Cn);
        let targets: Vec<PathBuf> = list.iter().map(|d| paths.dir.join(d.to)).collect();
        assert_eq!(targets, paths.asr_files(AsrKind::XAsr));
        assert!(list.iter().all(|d| d.url.starts_with("https://hf-mirror.com/GilgameshWind/X-ASR-zh-en/")));
        assert!(xasr_downloads(Source::Github)[0].url.starts_with("https://huggingface.co/"));
        assert_eq!(catalog().iter().find(|m| m.kind == AsrKind::XAsr).unwrap().size, 614_586_885);
        assert_eq!(archive(AsrKind::Parakeet), Some(("sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8", "download/parakeet.tar.bz2")));
    }

    #[test]
    fn varint_and_entry_encoding() {
        let mut v = Vec::new();
        varint(&mut v, 300);
        assert_eq!(v, vec![0xAC, 0x02]);
        let e = metadata_entry("k", "vv");
        assert_eq!(e, vec![0x72, 7, 0x0A, 1, b'k', 0x12, 2, b'v', b'v']);
    }

    #[test]
    fn mvn_parse() {
        let mvn = "<Nnet>\n<AddShift> 3 3\n<LearnRateCoef> 0 [ -1.5 2 3e-1 ]\n<Rescale> 3 3\n<LearnRateCoef> 0 [ 0.1 0.2 0.3 ]\n";
        assert_eq!(mvn_vector(mvn, "<AddShift>").unwrap(), vec![-1.5, 2.0, 0.3]);
        assert_eq!(mvn_vector(mvn, "<Rescale>").unwrap(), vec![0.1, 0.2, 0.3]);
        assert!(mvn_vector(mvn, "<Nope>").is_err());
    }
}
