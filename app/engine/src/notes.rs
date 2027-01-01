//! 自己记的笔记与实时纪要、模型生成的最终纪要分开保存。时间始终相对本段录音。
use crate::i18n::tr;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, io::Write, path::Path};

const FILE: &str = "notes.json";
const MAX_NOTES: usize = 300;
const MAX_CHARS: usize = 500;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Note {
    pub ms: u64,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

fn normalize(mut notes: Vec<Note>) -> Result<Vec<Note>, String> {
    notes.retain(|n| !n.text.trim().is_empty());
    if notes.len() > MAX_NOTES {
        return Err(tr("一场会议最多记 300 条笔记", "Up to 300 notes per meeting").into());
    }
    for note in &mut notes {
        note.text = note.text.trim().to_owned();
        if note.text.chars().count() > MAX_CHARS {
            return Err(tr("每条笔记最多 500 字", "Up to 500 characters per note").into());
        }
        note.kind = note
            .kind
            .as_deref()
            .map(str::trim)
            .filter(|kind| matches!(*kind, "todo" | "decision" | "question"))
            .map(str::to_owned);
    }
    notes.sort_by_key(|n| n.ms);
    Ok(notes)
}

pub(crate) fn load(dir: &Path) -> Result<Vec<Note>, String> {
    // 会议目录可以导入或从别处复制，笔记只读本场的普通文件。
    let path = dir.join(FILE);
    match fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_file() => (),
        Ok(_) => return Err(tr("笔记必须是普通文件", "Notes must be a regular file").into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.to_string()),
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let notes = serde_json::from_slice(&bytes).map_err(|_| {
        tr(
            "笔记文件损坏，已保留原文件",
            "Can't read notes. The original file has been preserved.",
        )
    })?;
    normalize(notes)
}

// 同一份笔记可在录音页和会后详情里打开，旧窗口不能覆盖新内容。
pub(crate) fn revision(notes: &[Note]) -> String {
    Sha256::digest(serde_json::to_vec(notes).unwrap())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub(crate) fn save(dir: &Path, notes: Vec<Note>) -> Result<Vec<Note>, String> {
    let notes = normalize(notes)?;
    let path = dir.join(FILE);
    if notes.is_empty() {
        match fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
            _ => return Ok(notes),
        }
    }
    let tmp = dir.join(format!(".notes-{}.tmp", uuid::Uuid::new_v4()));
    let mut file = fs::File::create_new(&tmp).map_err(|e| e.to_string())?;
    let result = file
        .write_all(&serde_json::to_vec_pretty(&notes).unwrap())
        .and_then(|_| file.sync_all());
    drop(file);
    if let Err(e) = result.and_then(|_| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(tmp);
        return Err(e.to_string());
    }
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_mobile_json_and_sorts_equal_times_stably() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&dir).unwrap();
        let raw = r#"[{"ms":80,"text":"  复盘  ","kind":"todo"},
            {"ms":25,"text":"📆"},{"ms":25,"text":"  "},{"ms":25,"text":"明天","kind":"future"}]"#;
        fs::write(dir.join(FILE), raw).unwrap();
        let notes = load(&dir).unwrap();
        assert_eq!(
            notes.iter().map(|n| n.text.as_str()).collect::<Vec<_>>(),
            ["📆", "明天", "复盘"]
        );
        assert_eq!(notes[1].kind, None);
        assert_eq!(notes[2].kind.as_deref(), Some("todo"));
        let rev = revision(&notes);
        save(&dir, notes.clone()).unwrap();
        assert_eq!(revision(&load(&dir).unwrap()), rev);
        assert!(save(&dir, vec![notes[0].clone(); 301]).is_err());
        assert_eq!(load(&dir).unwrap(), notes);
        save(&dir, vec![]).unwrap();
        assert!(!dir.join(FILE).exists());
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    #[cfg(unix)]
    fn refuses_links_to_another_meetings_notes() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let dir = root.join("other");
        fs::create_dir_all(&dir).unwrap();
        fs::write(root.join(FILE), "[]").unwrap();
        std::os::unix::fs::symlink(root.join(FILE), dir.join(FILE)).unwrap();
        assert!(load(&dir).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn limits_count_unicode_scalars_and_never_truncate() {
        let mut note = Note {
            ms: 0,
            text: "🎙".repeat(500),
            kind: None,
        };
        assert!(normalize(vec![note.clone(); 300]).is_ok());
        note.text.push('好');
        assert!(normalize(vec![note]).is_err());
    }
}
