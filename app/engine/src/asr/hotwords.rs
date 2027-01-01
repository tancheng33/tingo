//! Local context hints for the streaming Chinese/English X-ASR model.
//! A hint changes search scores, never the text after decoding.

use super::is_cjk;
use sherpa_onnx::OnlineRecognizerConfig;
use std::{collections::BTreeSet, path::Path};

const MAX_TERMS: usize = 128;

pub(super) fn chinese_phrases(words: &[String]) -> Vec<String> {
    // Two-character homophones cause substitutions in unrelated speech.
    // Never forward raw score directives or line breaks into sherpa's parser.
    let mut terms = BTreeSet::new();
    for word in words {
        let term = word.trim();
        if (3..=12).contains(&term.chars().take(13).count()) && term.chars().all(is_cjk) {
            terms.insert(term);
            if terms.len() == MAX_TERMS {
                break;
            }
        }
    }
    terms.into_iter().map(str::to_owned).collect()
}

pub(super) fn configure(c: &mut OnlineRecognizerConfig, path: &Path, terms: &[String]) {
    if terms.is_empty() {
        return;
    }
    let Ok(raw) = std::fs::read_to_string(path) else {
        return;
    };
    let Some((symbols, phrases)) = encode(&raw, terms) else {
        return;
    };
    c.model_config.tokens = None;
    c.model_config.tokens_buf = Some(symbols.into_bytes());
    c.model_config.modeling_unit = Some("cjkchar".into());
    c.hotwords_buf = Some(phrases.into_bytes());
    c.hotwords_score = 2.25;
}

// X-ASR stores Han characters as SentencePiece word starts. sherpa's
// cjkchar matcher looks them up as plain characters. Keep all numeric IDs
// and non-Han symbols intact. Do not modify the installed vocabulary.
fn encode(raw: &str, terms: &[String]) -> Option<(String, String)> {
    let mut symbols = String::with_capacity(raw.len());
    let mut han = BTreeSet::new();
    for (index, line) in raw.lines().enumerate() {
        let (token, id) = line.rsplit_once(' ')?;
        if token.is_empty() || id.parse::<usize>().ok()? != index {
            return None;
        }
        let atom = token.strip_prefix('▁').unwrap_or(token);
        let mut chars = atom.chars();
        if let Some(ch) = chars
            .next()
            .filter(|&ch| is_cjk(ch) && chars.next().is_none())
        {
            if !han.insert(ch) {
                return None;
            }
            symbols.push(ch);
            symbols.push(' ');
            symbols.push_str(id);
        } else {
            symbols.push_str(line);
        }
        symbols.push('\n');
    }
    let supported: Vec<_> = terms
        .iter()
        .filter(|term| term.chars().all(|ch| han.contains(&ch)))
        .map(String::as_str)
        .collect();
    (!supported.is_empty()).then(|| (symbols, supported.join("\n")))
}

// Removing the Han word-start marker for the hint encoder also removes
// the space after an English word. Restore it before computing byte offsets.
// Leave numbers, punctuation and existing spaces alone.
pub(super) fn restore_word_boundaries(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut after_letter = false;
    for ch in text.chars() {
        if after_letter && is_cjk(ch) {
            out.push(' ');
        }
        out.push(ch);
        after_letter = ch.is_ascii_alphabetic();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asr::AsrKind;

    #[test]
    fn latin_words_keep_their_boundary_when_hints_are_enabled() {
        let raw = "下次选 Mac还是 PC？B 方案在 3月12日。";
        let expected = "下次选 Mac 还是 PC？B 方案在 3月12日。";
        assert_eq!(restore_word_boundaries(raw), expected);
        assert_eq!(restore_word_boundaries(expected), expected);
    }

    const SYMBOLS: &str = "<blk> 0\n▁会 1\n▁议 2\n▁室 3\n▁Test 4\ning 5\n▁， 6\n";

    #[test]
    fn only_recognition_terms_change_the_model_cache_key() {
        let words = [
            "会议室",
            "  会议室 ",
            "会议",
            "A股通",
            "会\n议室",
            "会议室 :9",
            "第一二三四五六七八九十百千",
        ]
        .map(String::from);
        assert_eq!(AsrKind::XAsr.recognition_terms(&words), ["会议室"]);
        assert_eq!(AsrKind::FunAsrNano.recognition_terms(&words), words);
        assert!(AsrKind::XAsrInt8.recognition_terms(&words).is_empty());
        assert!(AsrKind::SenseVoice.recognition_terms(&words).is_empty());
        let many: Vec<_> = ('一'..='千').map(|c| format!("会议{c}")).collect();
        assert_eq!(chinese_phrases(&many).len(), MAX_TERMS);
    }

    #[test]
    fn never_hint_a_partial_term_or_rewrite_english_word_starts() {
        let (symbols, phrases) = encode(SYMBOLS, &["会议室".into(), "会议室号".into()]).unwrap();
        assert_eq!(phrases, "会议室");
        assert_eq!(
            symbols,
            "<blk> 0\n会 1\n议 2\n室 3\n▁Test 4\ning 5\n▁， 6\n"
        );
        assert!(encode(SYMBOLS, &["会议室号".into()]).is_none());
        assert!(encode(SYMBOLS, &[]).is_none());
    }

    #[test]
    fn ambiguous_or_malformed_symbols_fall_back_to_the_installed_table() {
        let terms = ["会议室".into()];
        for extra in ["会 7\n", "▁外 1\n", "broken\n"] {
            assert!(encode(&format!("{SYMBOLS}{extra}"), &terms).is_none());
        }
        let mut c = OnlineRecognizerConfig::default();
        c.model_config.tokens = Some("original".into());
        configure(&mut c, Path::new(""), &terms);
        assert_eq!(c.model_config.tokens.as_deref(), Some("original"));
        assert!(c.hotwords_buf.is_none());
    }
}
