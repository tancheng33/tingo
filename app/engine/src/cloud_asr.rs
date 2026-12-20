//! 第三方在线识别：OpenAI 兼容的语音转写接口（硅基流动、OpenAI、Groq 等）。
//!
//! 只把「一句话的音频」发出去换回文字；VAD 切句、时间戳、声纹和说话人聚类仍在本机完成。
//! 接口只返回整段文本（没有时间戳），所以按 VAD 切好的每一句单独发一次请求。
//! 实测硅基流动 `POST {base_url}/audio/transcriptions`：multipart 的 `file` + `model`，
//! `Authorization: Bearer <key>`，返回 `{"text": "...", "usage": {"seconds": 53}, "language": "Chinese"}`。

use std::time::Duration;

use serde_json::Value;

use crate::i18n::tr;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_ATTEMPTS: usize = 4;
/// 第一次重试前等多久，之后翻倍；测试里设成 0
const DEFAULT_RETRY_BASE: Duration = Duration::from_millis(400);
/// 16 kHz 单声道 16-bit PCM
const SAMPLE_RATE: u32 = 16000;
const BYTES_PER_SAMPLE: u32 = 2;

/// 在线识别配置（来自 config.toml 的 [asr.cloud]）
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudConfig {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    /// 会议语言 zh | en | auto：zh/en 时附带 `language` 字段，服务端不认时自动去掉重试
    pub language: String,
}

/// 一次转写的结果
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CloudResult {
    pub text: String,
    /// 服务端统计的音频秒数（有的服务不返回）
    pub seconds: Option<f64>,
    /// 服务端识别出的语种（有的服务不返回）
    pub language: Option<String>,
}

enum AttemptError {
    Network(reqwest::Error),
    Status { status: u16, body: String },
    BadResponse(String),
}

pub struct CloudAsr {
    cfg: CloudConfig,
    client: reqwest::blocking::Client,
    retry_base: Duration,
}

impl CloudAsr {
    pub fn new(cfg: CloudConfig) -> Result<Self, String> {
        Self::with_retry_base(cfg, DEFAULT_RETRY_BASE)
    }

    fn with_retry_base(cfg: CloudConfig, retry_base: Duration) -> Result<Self, String> {
        let base = cfg.base_url.trim().trim_end_matches('/').to_string();
        let lower = base.to_ascii_lowercase();
        if !(lower.starts_with("http://") || lower.starts_with("https://")) {
            return Err(tr(
                "在线识别的接口地址要以 http:// 或 https:// 开头",
                "The online recognition base URL must start with http:// or https://",
            )
            .into());
        }
        if !lower.starts_with("https://") && !is_loopback_url(&base) {
            return Err(tr(
                "在线识别地址必须用 https://（仅本机 localhost/127.0.0.1 可用 http://），避免 API Key 和录音明文传输",
                "Online recognition must use https:// (http:// is allowed only for localhost/127.0.0.1) so the API key and audio aren't sent in cleartext",
            )
            .into());
        }
        if cfg.model.trim().is_empty() {
            return Err(tr("请先填写在线识别的模型名", "Enter a model name for online recognition").into());
        }
        let cfg = CloudConfig {
            base_url: base,
            api_key: cfg.api_key.trim().to_string(),
            model: cfg.model.trim().to_string(),
            language: cfg.language.trim().to_ascii_lowercase(),
        };
        let client = reqwest::blocking::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .user_agent("tingo")
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { cfg, client, retry_base })
    }

    pub fn config(&self) -> &CloudConfig {
        &self.cfg
    }

    /// 识别一段 16 kHz 单声道音频（一句话），返回文字和用量
    pub fn transcribe(&self, samples: &[f32]) -> Result<CloudResult, String> {
        self.transcribe_wav(&wav_bytes(samples))
    }

    /// 直接发一个 WAV 文件的内容（测试连接用内置样例；其它情况由 [`Self::transcribe`] 调用）
    fn transcribe_wav(&self, wav: &[u8]) -> Result<CloudResult, String> {
        let mut send_language = matches!(self.cfg.language.as_str(), "zh" | "en");
        let mut attempt = 0usize;
        loop {
            attempt += 1;
            match self.post_once(wav, send_language) {
                Ok(r) => return Ok(r),
                Err(AttemptError::BadResponse(msg)) => return Err(msg),
                Err(AttemptError::Status { status, body }) => {
                    if status == 400 && send_language {
                        // 有的服务不认这个可选字段：去掉再试一次，不占用重试次数
                        send_language = false;
                        attempt -= 1;
                        continue;
                    }
                    let msg = http_error(status, &body);
                    if !retryable_status(status) || attempt >= MAX_ATTEMPTS {
                        return Err(msg);
                    }
                }
                Err(AttemptError::Network(e)) => {
                    let msg = tr(
                        &format!("连不上识别服务（{}）：{e}", self.cfg.base_url),
                        &format!("Couldn't reach the recognition service ({}): {e}", self.cfg.base_url),
                    )
                    .to_string();
                    if attempt >= MAX_ATTEMPTS {
                        return Err(msg);
                    }
                }
            }
            // 退避重试：400ms、800ms、1600ms（重试间隔不再继续翻倍）
            let shift = (attempt - 1).min(3) as u32;
            std::thread::sleep(self.retry_base.saturating_mul(1 << shift));
        }
    }

    /// 发一次请求。`with_language` 为 true 时附带 language 字段
    fn post_once(&self, wav: &[u8], with_language: bool) -> Result<CloudResult, AttemptError> {
        let url = format!("{}/audio/transcriptions", self.cfg.base_url);
        let mut form = reqwest::blocking::multipart::Form::new()
            .part(
                "file",
                reqwest::blocking::multipart::Part::bytes(wav.to_vec())
                    .file_name("audio.wav")
                    .mime_str("audio/wav")
                    .expect("audio/wav is a valid mime type"),
            )
            .text("model", self.cfg.model.clone());
        if with_language {
            form = form.text("language", self.cfg.language.clone());
        }
        let mut req = self.client.post(&url).multipart(form);
        if !self.cfg.api_key.is_empty() {
            req = req.bearer_auth(&self.cfg.api_key);
        }
        let resp = req.send().map_err(AttemptError::Network)?;
        let status = resp.status().as_u16();
        let body = resp.text().unwrap_or_default();
        if !(200..300).contains(&status) {
            return Err(AttemptError::Status { status, body });
        }
        let v: Value = serde_json::from_str(&body).map_err(|_| {
            AttemptError::BadResponse(tr(
                &format!("识别服务返回的内容不是 JSON：{}", clip(&body, 160)),
                &format!("The recognition service didn't return JSON: {}", clip(&body, 160)),
            )
            .to_string())
        })?;
        let text = v.get("text").and_then(Value::as_str).ok_or_else(|| {
            AttemptError::BadResponse(tr(
                &format!("识别服务的返回里没有 text 字段：{}", clip(&body, 160)),
                &format!("The recognition service response has no text field: {}", clip(&body, 160)),
            )
            .to_string())
        })?;
        Ok(CloudResult {
            text: clean_text(text),
            seconds: v["usage"]["seconds"].as_f64(),
            language: v["language"].as_str().map(String::from),
        })
    }
}

/// 仅本机回环地址（本地自建识别服务）允许明文 http。服务端校验和客户端共用这一份判断。
pub fn is_loopback_url(base_url: &str) -> bool {
    reqwest::Url::parse(base_url)
        .ok()
        .and_then(|u| u.host_str().map(|h| matches!(h, "localhost" | "127.0.0.1" | "::1" | "[::1]")))
        .unwrap_or(false)
}

/// 测试连接用的一小段人声（约 1.5 秒）：有些兼容服务把纯静音当无效音频回 400，不能拿静音测。
const TEST_WAV: &[u8] = include_bytes!("../assets/cloud_test.wav");

/// 测试连接：发一小段人声，能拿到 200 就说明地址、Key、模型名都通
pub fn test_connection(cfg: &CloudConfig) -> Result<CloudResult, String> {
    CloudAsr::new(cfg.clone())?.transcribe_wav(TEST_WAV)
}

fn retryable_status(status: u16) -> bool {
    matches!(status, 429 | 500 | 502 | 503 | 504)
}

/// 16 kHz 单声道 16-bit PCM WAV，直接在内存里拼（不落盘）
pub fn wav_bytes(samples: &[f32]) -> Vec<u8> {
    let data_len = samples.len() as u32 * BYTES_PER_SAMPLE;
    let byte_rate = SAMPLE_RATE * BYTES_PER_SAMPLE;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // 单声道
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&(BYTES_PER_SAMPLE as u16).to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// 去掉 SenseVoice 一类模型可能带出的 `<|zh|>` 之类的标签，并去掉首尾空白
pub fn clean_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<|") {
        let Some(end) = rest[start + 2..].find("|>") else { break };
        out.push_str(&rest[..start]);
        rest = &rest[start + 2 + end + 2..];
    }
    out.push_str(rest);
    out.trim().to_string()
}

fn clip(s: &str, max: usize) -> String {
    let t = s.trim();
    if t.chars().count() <= max {
        t.to_string()
    } else {
        format!("{}…", t.chars().take(max).collect::<String>())
    }
}

/// 错误体可能是 OpenAI 的 {"error":{"message":…}}，也可能是硅基流动的 {"code":…,"message":…}，还可能是纯文本
fn server_detail(body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body).ok().and_then(|v| {
        v["error"]["message"]
            .as_str()
            .or_else(|| v["message"].as_str())
            .map(String::from)
    });
    clip(detail.as_deref().unwrap_or(body), 200)
}

fn http_error(status: u16, body: &str) -> String {
    let detail = server_detail(body);
    let (zh, en) = match status {
        401 | 403 => (
            format!("识别服务鉴权失败（{status}）：{detail}。请检查 API Key、实名认证或账号权限"),
            format!("Recognition service rejected the credentials ({status}): {detail}. Check the API key, account verification or permissions"),
        ),
        404 => (
            format!("识别服务找不到接口或模型（404）：{detail}。请检查接口地址和模型名"),
            format!("Recognition service couldn't find the endpoint or model (404): {detail}. Check the base URL and model name"),
        ),
        400 => (
            format!("识别服务拒绝了这次请求（400）：{detail}"),
            format!("Recognition service rejected the request (400): {detail}"),
        ),
        413 => (
            "音频片段太大，识别服务拒绝了这次请求（413）".to_string(),
            "The audio clip is too large for the recognition service (413)".to_string(),
        ),
        429 => (
            format!("识别服务限流或额度不足（429）：{detail}"),
            format!("Recognition service is rate-limited or out of quota (429): {detail}"),
        ),
        s if (500..600).contains(&s) => (
            format!("识别服务暂时不可用（{s}）：{detail}"),
            format!("Recognition service is temporarily unavailable ({s}): {detail}"),
        ),
        _ => (
            format!("识别服务返回 {status}：{detail}"),
            format!("Recognition service returned {status}: {detail}"),
        ),
    };
    tr(&zh, &en).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};

    /// 本地假接口：依次用 `replies`（状态码, 正文）回答，返回收到的请求（只保留请求头 + 文本化的请求体）
    fn fixture(replies: Vec<(u16, &'static str)>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for (status, reply) in replies {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut length = 0usize;
                let mut head = String::new();
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    head.push_str(&header);
                    if header == "\r\n" {
                        break;
                    }
                    if let Some(v) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let mut req = head + "\n";
                req.push_str(&String::from_utf8_lossy(&body));
                requests.push(req);
                let mut out = stream;
                write!(out, "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len()).unwrap();
            }
            requests
        });
        (url, server)
    }

    fn cfg(url: &str) -> CloudConfig {
        CloudConfig {
            base_url: format!("{url}/v1"),
            api_key: "pk-test".into(),
            model: "Qwen/Qwen3-ASR-1.7B".into(),
            language: "zh".into(),
        }
    }

    #[test]
    fn wav_has_valid_header_and_payload() {
        let wav = wav_bytes(&[0.0, 0.5, -0.5, 1.0, -1.0, 2.0]);
        assert_eq!(wav.len(), 44 + 12);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()), 36 + 12);
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16000);
        assert_eq!(u32::from_le_bytes(wav[28..32].try_into().unwrap()), 32000);
        assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16);
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 12);
        let sample = |i: usize| i16::from_le_bytes(wav[44 + i * 2..46 + i * 2].try_into().unwrap());
        assert_eq!(sample(0), 0);
        assert_eq!(sample(3), i16::MAX);
        assert_eq!(sample(4), -i16::MAX);
        assert_eq!(sample(5), i16::MAX); // 超出范围先夹到 [-1, 1]
    }

    #[test]
    fn transcribe_posts_multipart_with_model_and_audio() {
        let reply = r#"{"text":" 大家好，散会。 ","usage":{"type":"duration","seconds":53},"language":"Chinese"}"#;
        let (url, server) = fixture(vec![(200, reply)]);
        let cloud = CloudAsr::with_retry_base(cfg(&url), Duration::ZERO).unwrap();
        let result = cloud.transcribe(&vec![0.1; 1600]).unwrap();
        assert_eq!(result.text, "大家好，散会。");
        assert_eq!(result.seconds, Some(53.0));
        assert_eq!(result.language.as_deref(), Some("Chinese"));
        let reqs = server.join().unwrap();
        assert_eq!(reqs.len(), 1);
        let r = &reqs[0];
        assert!(r.starts_with("POST /v1/audio/transcriptions HTTP/1.1"), "{r}");
        assert!(r.to_ascii_lowercase().contains("authorization: bearer pk-test"), "{r}");
        assert!(r.contains("name=\"model\"") && r.contains("Qwen/Qwen3-ASR-1.7B"));
        assert!(r.contains("name=\"file\"") && r.contains("filename=\"audio.wav\""));
        assert!(r.contains("name=\"language\"") && r.contains("zh"));
        assert!(r.contains("RIFF"));
    }

    #[test]
    fn retries_rate_limit_and_server_errors() {
        let ok = r#"{"text":"好了"}"#;
        let (url, server) = fixture(vec![(429, r#"{"message":"rate limited"}"#), (503, r#"{"message":"busy"}"#), (200, ok)]);
        let cloud = CloudAsr::with_retry_base(cfg(&url), Duration::ZERO).unwrap();
        assert_eq!(cloud.transcribe(&[0.0; 160]).unwrap().text, "好了");
        assert_eq!(server.join().unwrap().len(), 3);

        // 一直 500：试满 4 次后报错
        let (url, server) = fixture(vec![(500, "boom"), (500, "boom"), (500, "boom"), (500, "boom")]);
        let cloud = CloudAsr::with_retry_base(cfg(&url), Duration::ZERO).unwrap();
        let err = cloud.transcribe(&[0.0; 160]).unwrap_err();
        assert!(err.contains("500") && err.contains("boom"), "{err}");
        assert_eq!(server.join().unwrap().len(), 4);
    }

    #[test]
    fn auth_and_model_errors_are_not_retried() {
        let (url, server) = fixture(vec![(401, r#"{"code":30014,"data":null,"message":"Token is invalid."}"#)]);
        let cloud = CloudAsr::with_retry_base(cfg(&url), Duration::ZERO).unwrap();
        let err = cloud.transcribe(&[0.0; 160]).unwrap_err();
        assert!(err.contains("401") && err.contains("Token is invalid.") && err.contains("API Key"), "{err}");
        assert_eq!(server.join().unwrap().len(), 1);

        // 第一次带 language 被 400（服务不认这个可选字段），去掉后重发：两次请求都是 400，不触碰重试次数
        let missing = r#"{"code":20012,"message":"Model does not exist. Please check it carefully.","data":null}"#;
        let (url, server) = fixture(vec![(400, missing), (400, missing)]);
        let cloud = CloudAsr::with_retry_base(cfg(&url), Duration::ZERO).unwrap();
        let err = cloud.transcribe(&[0.0; 160]).unwrap_err();
        assert!(err.contains("400") && err.contains("Model does not exist"), "{err}");
        let reqs = server.join().unwrap();
        assert_eq!(reqs.len(), 2);
        assert!(reqs[0].contains("name=\"language\""));
        assert!(!reqs[1].contains("name=\"language\""));
    }

    #[test]
    fn invalid_settings_and_network_errors_are_explained() {
        let bad = CloudConfig { base_url: "api.siliconflow.cn/v1".into(), ..cfg("http://x") };
        assert!(CloudAsr::new(bad).err().expect("bad url").contains("http"));
        // 远程地址用明文 http：拒绝；本机回环地址允许（测试 mock 都是 http://127.0.0.1）
        let insecure = CloudConfig { base_url: "http://api.siliconflow.cn/v1".into(), ..cfg("http://127.0.0.1:9") };
        let err = CloudAsr::new(insecure).err().expect("insecure http should be rejected");
        assert!(err.contains("https"), "{err}");
        let no_model = CloudConfig { model: "  ".into(), ..cfg("http://127.0.0.1:9") };
        assert!(CloudAsr::new(no_model).err().expect("missing model").contains("模型"));
        // 端口没人监听：连不上，重试后报错
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let cloud = CloudAsr::with_retry_base(cfg(&format!("http://127.0.0.1:{port}")), Duration::ZERO).unwrap();
        let err = cloud.transcribe(&[0.0; 160]).unwrap_err();
        assert!(err.contains("连不上识别服务"), "{err}");
    }

    #[test]
    #[ignore = "需要真实的在线识别服务：设置 TINGO_ASR_API_KEY（可选 TINGO_ASR_BASE_URL / TINGO_ASR_MODEL）后 --ignored 运行"]
    fn live_cloud_smoke() {
        let cfg = CloudConfig {
            base_url: std::env::var("TINGO_ASR_BASE_URL").unwrap_or_else(|_| "https://api.siliconflow.cn/v1".into()),
            api_key: std::env::var("TINGO_ASR_API_KEY").expect("TINGO_ASR_API_KEY"),
            model: std::env::var("TINGO_ASR_MODEL").unwrap_or_else(|_| "Qwen/Qwen3-ASR-1.7B".into()),
            language: "zh".into(),
        };
        // 测试连接：发一小段人声能通过就说明地址、Key、模型名都可用
        let probe = test_connection(&cfg).expect("test_connection");
        assert!(!probe.text.trim().is_empty(), "内置人声样例应能识别出文字：{:?}", probe.text);
        // 真实语音：仓库里的 53 秒中文测试录音，截前 6 秒（16 kHz 单声道 16-bit PCM）
        let wav = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/meeting_zh.wav")).unwrap();
        let pcm = &wav[44..44 + 16000 * 2 * 6];
        let samples: Vec<f32> = pcm
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0)
            .collect();
        let cloud = CloudAsr::new(cfg).unwrap();
        let out = cloud.transcribe(&samples).unwrap();
        assert!(out.text.contains("今天") || out.text.contains("会议"), "unexpected text: {}", out.text);
        assert_eq!(out.seconds, Some(6.0));
    }

    #[test]
    fn test_connection_sends_speech_sample() {
        // 测试连接：发内置的真实人声样例，不再发静音
        let (url, server) = fixture(vec![(200, r#"{"text":"大家好"}"#)]);
        let probe = test_connection(&cfg(&url)).unwrap();
        assert_eq!(probe.text, "大家好");
        let reqs = server.join().unwrap();
        assert!(reqs[0].contains("name=\"file\"") && reqs[0].contains("RIFF"));
        assert!(TEST_WAV.starts_with(b"RIFF") && TEST_WAV.len() > 20_000);
    }

    #[test]
    fn clean_text_strips_sensevoice_tags() {
        assert_eq!(clean_text("  <|zh|><|NEUTRAL|>今天开会。<|HAPPY|> "), "今天开会。");
        assert_eq!(clean_text("普通文本"), "普通文本");
        assert_eq!(clean_text("没有闭合 <| 标签"), "没有闭合 <| 标签");
    }
}
