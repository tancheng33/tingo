//! Local opt-in speaker recognition. Only enrolled centroids are persisted,
//! separately from meeting folders, API responses and minutes.
use crate::{
    asr::{windows, Engine, Segment, SR},
    i18n::tr,
    transcript::Transcript,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::Path,
};

#[derive(Default, Deserialize, Serialize)]
pub(crate) struct Library {
    pub enabled: bool,
    profiles: Vec<Profile>,
}

#[derive(Deserialize, Serialize)]
struct Profile {
    id: String,
    name: String,
    centroid: Vec<f32>,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Attribution {
    pub speaker: usize,
    profile: String,
    pub automatic: bool,
}

impl Library {
    pub fn load(path: &Path) -> io::Result<Self> {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::other),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension(format!(
            "{}.{}.tmp",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&tmp)?;
        let write = (|| {
            file.write_all(&serde_json::to_vec(self)?)?;
            file.sync_all()
        })();
        drop(file);
        let result = write.and_then(|_| fs::rename(&tmp, path));
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }

    pub fn summary(&self) -> serde_json::Value {
        use serde_json::json;
        let profiles: Vec<_> = self
            .profiles
            .iter()
            .map(|p| json!({"id":p.id,"name":p.name}))
            .collect();
        json!({"enabled":self.enabled,"profiles":profiles})
    }

    pub fn suggestion(&self, m: &Attribution) -> Option<&str> {
        if !self.enabled || m.automatic {
            return None;
        }
        self.profiles
            .iter()
            .find(|p| p.id == m.profile)
            .map(|p| p.name.as_str())
    }

    pub fn forget(&mut self, id: &str) -> bool {
        let len = self.profiles.len();
        self.profiles.retain(|v| v.id != id);
        if self.profiles.is_empty() {
            self.enabled = false;
        }
        len != self.profiles.len()
    }

    pub fn remember(&mut self, name: &str, centroid: Vec<f32>) -> Result<(), &'static str> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
            return Err(tr(
                "请输入有效姓名（最多 40 字）",
                "Enter a valid name (up to 40 characters).",
            ));
        }
        if self.profiles.iter().any(|p| p.name == name) {
            return Err(tr("已记住同名说话人，请使用不同名字，或在设置中先删除旧声纹", "Name already saved. Use a distinct name or delete the old voice in Settings first."));
        }
        if self.profiles.is_empty() {
            self.enabled = true;
        }
        self.profiles.push(Profile {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.into(),
            centroid,
        });
        Ok(())
    }

    fn best(&self, probe: &[f32]) -> Option<(&Profile, bool)> {
        let mut ranked: Vec<_> = self
            .profiles
            .iter()
            .filter(|p| p.centroid.len() == probe.len())
            .map(|p| {
                (
                    p,
                    probe
                        .iter()
                        .zip(&p.centroid)
                        .map(|(x, y)| x * y)
                        .sum::<f32>(),
                )
            })
            .filter(|(_, score)| score.is_finite())
            .collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        let &(p, score) = ranked.first()?;
        let separation = ranked.get(1).map_or(1., |q| score - q.1);
        if score < 0.65 || separation < 0.05 {
            return None;
        }
        Some((p, score >= 0.75 && separation >= 0.12))
    }

    pub fn identify(&self, t: &mut Transcript, segments: &[Segment]) -> Vec<Attribution> {
        if !self.enabled || self.profiles.is_empty() || t.sentences.len() != segments.len() {
            return vec![];
        }
        let mut groups = BTreeMap::<usize, Voice>::new();
        for (sentence, segment) in t.sentences.iter().zip(segments) {
            if !t.speaker_names.contains_key(&sentence.speaker) {
                let voice = groups.entry(sentence.speaker).or_default();
                voice.add(
                    segment.end_ms.saturating_sub(segment.start_ms),
                    segment.embeddings.iter().map(Vec::as_slice),
                );
            }
        }
        let mut matches = vec![];
        for (speaker, voice) in groups {
            let Some(probe) = voice.finish(4000) else {
                continue;
            };
            let Some((p, strong)) = self.best(&probe) else {
                continue;
            };
            // A diarization cluster can contain two distinct voices. Withhold
            // a name when another clear clip points at a different profile.
            let conflict = t
                .sentences
                .iter()
                .zip(segments)
                .filter(|(line, _)| line.speaker == speaker)
                .any(|(_, segment)| {
                    let mut clip = Voice::default();
                    clip.add(
                        segment.end_ms.saturating_sub(segment.start_ms),
                        segment.embeddings.iter().map(Vec::as_slice),
                    );
                    clip.finish(2000)
                        .and_then(|v| self.best(&v))
                        .is_some_and(|(other, _)| other.id != p.id)
                });
            if conflict {
                continue;
            }
            matches.push((speaker, p, strong));
        }
        matches
            .iter()
            .map(|&(speaker, p, strong)| {
                let automatic = strong
                    && matches.iter().filter(|(_, q, _)| q.id == p.id).count() == 1
                    && !t.speaker_names.values().any(|n| n == &p.name);
                if automatic {
                    t.speaker_names.insert(speaker, p.name.clone());
                }
                Attribution {
                    speaker,
                    profile: p.id.clone(),
                    automatic,
                }
            })
            .collect()
    }
}

#[derive(Default)]
struct Voice {
    sum: Vec<f32>,
    duration: u64,
    count: usize,
}

fn norm(v: &[f32]) -> f32 {
    v.iter().map(|x| x * x).sum::<f32>().sqrt()
}

impl Voice {
    fn add<'a>(&mut self, ms: u64, embeddings: impl Iterator<Item = &'a [f32]>) {
        if ms < 900 {
            return;
        }
        let before = self.count;
        for vector in embeddings {
            let size = norm(vector);
            if !size.is_finite() || size < 1e-6 {
                continue;
            }
            if self.sum.is_empty() {
                self.sum.resize(vector.len(), 0.);
            }
            if self.sum.len() != vector.len() {
                continue;
            }
            for (a, b) in self.sum.iter_mut().zip(vector) {
                *a += b / size;
            }
            self.count += 1;
        }
        if self.count > before {
            self.duration += ms;
        }
    }

    fn finish(mut self, min_ms: u64) -> Option<Vec<f32>> {
        let size = norm(&self.sum);
        if self.duration < min_ms || self.count < 2 || size < 0.55 * self.count as f32 {
            return None;
        }
        for v in &mut self.sum {
            *v /= size;
        }
        Some(self.sum)
    }
}

// Re-extract only on explicit enrollment, including for older meetings.
// Limit model work to the longest clean clips and never keep the decoded audio.
pub fn enroll(engine: &Engine, audio: &[f32], t: &Transcript, speaker: usize) -> Option<Vec<f32>> {
    let mut clips: Vec<_> = t
        .sentences
        .iter()
        .filter(|s| s.speaker == speaker)
        .collect();
    clips.sort_by_key(|s| std::cmp::Reverse(s.end_ms.saturating_sub(s.start_ms)));
    let mut voice = Voice::default();
    for clip in clips {
        let at =
            |ms: u64| ms.saturating_mul(SR as u64).min(audio.len() as u64 * 1000) as usize / 1000;
        let start = at(clip.start_ms);
        let end = at(clip.end_ms).min(start + SR * 10);
        if end < start + SR * 9 / 10 {
            continue;
        }
        let samples = &audio[start..end];
        if !samples.iter().any(|x| x.abs() > 0.001) {
            continue;
        }
        let vectors: Vec<_> = windows(samples.len())
            .filter_map(|(a, b)| engine.voice_vector(&samples[a..b]))
            .collect();
        voice.add(
            ((end - start) * 1000 / SR) as u64,
            vectors.iter().map(Vec::as_slice),
        );
        if voice.duration >= 30_000 {
            break;
        }
    }
    voice.finish(4000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcript::Sentence;

    fn sample(vectors: &[(usize, [f32; 2], u64)]) -> (Transcript, Vec<Segment>) {
        let mut t = Transcript::default();
        let mut segments = vec![];
        for &(speaker, v, ms) in vectors {
            let start_ms = t.duration_ms;
            t.duration_ms += ms;
            t.sentences.push(Sentence {
                speaker,
                start_ms,
                end_ms: t.duration_ms,
                text: "test".into(),
            });
            segments.push(Segment {
                start_ms,
                end_ms: t.duration_ms,
                text: "test".into(),
                embeddings: vec![v.to_vec(); 4],
            });
        }
        (t, segments)
    }

    #[test]
    fn profiles_are_opt_in_private_and_independently_deletable() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let path = dir.join("library.json");
        let mut lib = Library::load(&path).unwrap();
        assert!(!lib.enabled);
        for i in 0..10 {
            lib.remember(&format!("Lin {i}"), vec![1., 0.]).unwrap();
        }
        assert!(lib.remember(" Lin 0 ", vec![0., 1.]).is_err());
        assert!(lib.enabled);
        assert!(!lib.summary().to_string().contains("centroid"));
        lib.save(&path).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
        }
        let mut loaded = Library::load(&path).unwrap();
        for (i, p) in lib.profiles.iter().enumerate() {
            assert!(loaded.forget(&p.id));
            assert_eq!(loaded.profiles.len(), 9 - i);
        }
        assert!(!loaded.enabled);
        loaded.save(&path).unwrap();
        assert!(Library::load(&path).unwrap().profiles.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_clear_matches_get_names_and_manual_names_win() {
        let mut lib = Library::default();
        lib.remember("Lin", vec![1., 0.]).unwrap();
        let (mut t, seg) = sample(&[
            (9, [1., 0.], 5000),
            (2, [0., 1.], 9000),
            (3, [1., 0.], 1600),
            (1, [1., 0.], 6000),
        ]);
        t.speaker_names.insert(1, "Pat".into());
        lib.enabled = false;
        assert!(lib.identify(&mut t, &seg).is_empty());
        lib.enabled = true;
        let result = lib.identify(&mut t, &seg);
        assert_eq!(result.len(), 1);
        assert!(result[0].automatic);
        assert_eq!(t.name_of(9), "Lin");
        assert_eq!(t.name_of(1), "Pat");
        assert_eq!(t.speaker_names.len(), 2);
        let (mut t, seg) = sample(&[(2, [0.69, 0.72], 6500)]);
        let m = lib.identify(&mut t, &seg);
        assert!(t.speaker_names.is_empty());
        assert_eq!(lib.suggestion(&m[0]), Some("Lin"));
        lib.enabled = false;
        assert_eq!(lib.suggestion(&m[0]), None);
    }

    #[test]
    fn ambiguity_mixed_speakers_and_duplicate_assignments_are_not_auto_named() {
        let mut lib = Library::default();
        lib.remember("Lin", vec![1., 0.]).unwrap();
        lib.remember("Mo", vec![0., 1.]).unwrap();
        let (mut t, seg) = sample(&[
            (0, [1., 0.], 8000),
            (0, [0., 1.], 3000),
            (1, [1., 1.], 5000),
        ]);
        assert!(lib.identify(&mut t, &seg).is_empty());
        assert!(t.speaker_names.is_empty());
        let (mut t, seg) = sample(&[(1, [1., 0.], 6000), (3, [1., 0.], 5000)]);
        assert_eq!(lib.identify(&mut t, &seg).len(), 2);
        assert!(t.speaker_names.is_empty());
    }
}
