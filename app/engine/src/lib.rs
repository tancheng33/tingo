//! 纪要的核心：识别、说话人区分、会议存储、纪要生成。

pub mod apple_speech;
pub mod asr;
pub mod audio;
pub mod autostop;
pub mod browser_pdf;
pub mod chunked;
pub mod cloud_asr;
pub mod cluster;
pub mod config;
mod corrections;
mod voices;
pub mod docx;
pub mod fishbone;
pub mod i18n;
pub mod live_minutes;
pub mod meetings;
pub mod merge;
pub mod minutes_history;
pub mod models;
pub mod obsidian;
pub mod platform;
pub mod push;
pub mod record;
pub mod server;
pub mod speakers;
pub mod storage;
pub mod summarize;
pub mod terms;
pub mod track;
pub mod transcript;
pub mod update;
#[cfg(windows)]
pub mod win;
