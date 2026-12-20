//! Desktop editing metadata travels with transcript.json. Playback and exports
//! only consume the current Transcript, never the undo history.
use crate::i18n::tr;
use crate::transcript::Transcript;
use crate::voices::Attribution;
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Document {
    #[serde(flatten)]
    pub transcript: Transcript,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corrections: Vec<Correction>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub voice_matches: Vec<Attribution>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Correction {
    pub from: String,
    pub to: String,
    pub count: usize,
    lines: Vec<Change>,
}

#[derive(Serialize, Deserialize)]
struct Change {
    index: usize,
    before: String,
    after: String,
}

#[derive(Deserialize)]
pub(super) struct Replacement {
    pub from: String,
    pub to: String,
    // Non-overlapping match ordinals, in transcript order. No byte offsets
    // cross the UTF-16/UTF-8 boundary and repeated timestamps are harmless.
    pub occurrences: Vec<usize>,
}

impl Document {
    pub fn replace(&mut self, r: Replacement) -> Result<(), &'static str> {
        let invalid = tr(
            "请检查原词、替换词和勾选的内容",
            "Check the words and selected matches.",
        );
        if [&r.from, &r.to].iter().any(|s| {
            s.trim().is_empty() || s.chars().count() > 120 || s.contains(['\n', '\r', '\0'])
        }) || r.from == r.to
            || r.occurrences.is_empty()
            || r.occurrences.windows(2).any(|w| w[0] >= w[1])
        {
            return Err(invalid);
        }
        let mut lines = vec![];
        let mut selected = r.occurrences.iter().copied().peekable();
        let mut ordinal = 0;
        let mut growth = 0;
        for (index, sentence) in self.transcript.sentences.iter().enumerate() {
            let mut after = String::new();
            let mut cursor = 0;
            for (pos, _) in sentence.text.match_indices(&r.from) {
                if selected.next_if_eq(&ordinal).is_some() {
                    growth += r.to.len().saturating_sub(r.from.len());
                    if growth > 1_000_000 {
                        return Err(invalid);
                    }
                    after.push_str(&sentence.text[cursor..pos]);
                    after.push_str(&r.to);
                    cursor = pos + r.from.len();
                }
                ordinal += 1;
            }
            if cursor > 0 {
                after.push_str(&sentence.text[cursor..]);
                lines.push(Change {
                    index,
                    before: sentence.text.clone(),
                    after,
                });
            }
        }
        if selected.next().is_some() {
            return Err(invalid);
        }
        for line in &lines {
            self.transcript.sentences[line.index]
                .text
                .clone_from(&line.after);
        }
        self.corrections.push(Correction {
            from: r.from,
            to: r.to,
            count: r.occurrences.len(),
            lines,
        });
        Ok(())
    }

    pub fn undo(&mut self) -> Result<(), &'static str> {
        let edit = self
            .corrections
            .last()
            .ok_or(tr("没有可以撤销的纠错", "No correction to undo."))?;
        if edit.lines.iter().any(|c| {
            self.transcript
                .sentences
                .get(c.index)
                .is_none_or(|s| s.text != c.after)
        }) {
            return Err(tr(
                "原文已变更，无法安全撤销",
                "The text has changed. Cannot undo safely.",
            ));
        }
        for c in &edit.lines {
            self.transcript.sentences[c.index]
                .text
                .clone_from(&c.before);
        }
        self.corrections.pop();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcript::Sentence;
    fn sample() -> Document {
        let mut d = Document::default();
        for speaker in [3, 7] {
            d.transcript.sentences.push(Sentence {
                speaker,
                start_ms: 200,
                end_ms: 800,
                text: "🔈中单，中单。$1.*".into(),
            });
        }
        d
    }
    fn change(from: &str, to: &str, occurrences: Vec<usize>) -> Replacement {
        Replacement {
            from: from.into(),
            to: to.into(),
            occurrences,
        }
    }
    #[test]
    fn selection_matches_literal_unicode_and_undo_preserves_later_speaker_edits() {
        let mut d = sample();
        let original = d.transcript.sentences.clone();
        d.replace(change("中单", "工单", vec![1, 2])).unwrap();
        assert_eq!(d.transcript.sentences[0].text, "🔈中单，工单。$1.*");
        assert_eq!(d.transcript.sentences[1].text, "🔈工单，中单。$1.*");
        d.replace(change("$1.*", "[foo]", vec![0, 1])).unwrap();
        let mut d: Document = serde_json::from_slice(&serde_json::to_vec(&d).unwrap()).unwrap();
        d.transcript.sentences[0].speaker = 42;
        d.undo().unwrap();
        assert_eq!(d.transcript.sentences[0].text, "🔈中单，工单。$1.*");
        d.undo().unwrap();
        assert_eq!(d.transcript.sentences[0].speaker, 42);
        d.transcript.sentences[0].speaker = 3;
        assert_eq!(d.transcript.sentences, original);
        assert!(d.undo().is_err());
    }
    #[test]
    fn invalid_or_stale_selections_never_partially_apply() {
        let mut d = sample();
        for selection in [vec![0, 55], vec![], vec![1, 1], vec![2, 0]] {
            assert!(d.replace(change("中单", "工单", selection)).is_err());
        }
        assert!(d.replace(change("", "x", vec![0])).is_err());
        assert!(d.replace(change("中单", "\n", vec![0])).is_err());
        assert!(d.replace(change("中单", "中单", vec![0])).is_err());
        assert!(d.corrections.is_empty());
        assert_eq!(d.transcript.sentences, sample().transcript.sentences);
        d.replace(change("中单", "工单", vec![0, 1, 2, 3])).unwrap();
        d.transcript.sentences[1].text = "external edit".into();
        assert!(d.undo().is_err());
        assert!(d.transcript.sentences[0].text.contains("工单"));
    }
}
