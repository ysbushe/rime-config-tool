use std::collections::HashSet;
use std::path::{Path, PathBuf};

use pinyin::ToPinyin;

use super::paths::{atomic_write_str, read_text_utf8_sig, FileRevision};
use super::{CoreError, Result};

pub const DEFAULT_WEIGHT: i32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phrase {
    pub text: String,
    pub code: String,
    pub weight: i32,
    pub is_conflict: bool,
}

impl Phrase {
    pub fn key(&self) -> String {
        format!("{}\t{}", self.text, self.code)
    }

    pub fn to_line(&self) -> String {
        format!("{}\t{}\t{}", self.text, self.code, self.weight)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeSuggestion {
    pub label: &'static str,
    pub code: String,
}

pub fn text_to_pinyin_units(text: &str) -> Vec<String> {
    const POLYPHONE_WORDS: &[(&str, &[&str])] = &[
        ("银行", &["yin", "hang"]),
        ("行业", &["hang", "ye"]),
        ("一行", &["yi", "hang"]),
        ("重庆", &["chong", "qing"]),
        ("重要", &["zhong", "yao"]),
        ("重复", &["chong", "fu"]),
        ("音乐", &["yin", "yue"]),
        ("快乐", &["kuai", "le"]),
        ("长短", &["chang", "duan"]),
        ("成长", &["cheng", "zhang"]),
    ];
    let mut rest = text.trim();
    let mut units = Vec::new();
    while !rest.is_empty() {
        if let Some(&(word, pys)) = POLYPHONE_WORDS.iter().find(|&&(w, _)| rest.starts_with(w)) {
            for p in pys {
                units.push((*p).to_string());
            }
            rest = &rest[word.len()..];
            continue;
        }
        let mut chars = rest.chars();
        if let Some(ch) = chars.next() {
            if let Some(py) = ch.to_pinyin() {
                units.push(py.plain().to_string());
            } else if ch.is_ascii_alphanumeric() {
                units.push(ch.to_ascii_lowercase().to_string());
            }
            rest = chars.as_str();
        }
    }
    units
}

pub fn text_to_pinyin_code(text: &str) -> String {
    text_to_pinyin_units(text).concat()
}

pub fn build_code_suggestions(text: &str) -> Vec<CodeSuggestion> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let is_english = trimmed
        .chars()
        .all(|c| c.is_ascii_alphabetic() || c == ' ' || c == '-');
    if is_english && trimmed.chars().any(|c| c.is_ascii_alphabetic()) {
        let compact: String = trimmed
            .chars()
            .filter(|c| !matches!(c, ' ' | '-'))
            .collect();
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for (label, code) in [
            ("英文小写", compact.to_ascii_lowercase()),
            ("英文大写", compact.to_ascii_uppercase()),
            ("原样保留", compact),
        ] {
            if !code.is_empty() && seen.insert(code.clone()) {
                out.push(CodeSuggestion { label, code });
            }
        }
        return out;
    }

    let units = text_to_pinyin_units(trimmed);
    if units.is_empty() {
        return Vec::new();
    }
    let full = units.concat();
    let mut candidates = vec![CodeSuggestion {
        label: "全拼",
        code: full,
    }];
    if units.len() > 1 {
        let strict: String = units.iter().filter_map(|u| u.chars().next()).collect();
        let compact: String = units
            .iter()
            .enumerate()
            .filter_map(|(i, u)| {
                if i == 0 {
                    Some(u.as_str())
                } else {
                    u.get(0..1)
                }
            })
            .collect();
        let mixed: String = units
            .iter()
            .enumerate()
            .filter_map(|(i, u)| {
                if i == 0 {
                    u.get(0..1)
                } else {
                    Some(u.as_str())
                }
            })
            .collect();
        candidates.push(CodeSuggestion {
            label: "严格简拼",
            code: strict,
        });
        candidates.push(CodeSuggestion {
            label: "紧凑简拼",
            code: compact,
        });
        candidates.push(CodeSuggestion {
            label: "混剪简拼",
            code: mixed,
        });
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in candidates {
        if !item.code.is_empty() && seen.insert(item.code.clone()) {
            out.push(item);
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct PhraseRepo {
    pub path: PathBuf,
    header: Vec<String>,
    entries: Vec<Phrase>,
    pub loaded_revision: FileRevision,
}

impl PhraseRepo {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let mut repo = Self {
            path: path.into(),
            header: Vec::new(),
            entries: Vec::new(),
            loaded_revision: FileRevision::missing(),
        };
        let _ = repo.load();
        repo
    }

    pub fn empty() -> Self {
        Self {
            path: PathBuf::new(),
            header: Vec::new(),
            entries: Vec::new(),
            loaded_revision: FileRevision::missing(),
        }
    }

    pub fn load(&mut self) -> Result<()> {
        self.header.clear();
        self.entries.clear();
        if self.path.as_os_str().is_empty() || !self.path.is_file() {
            self.loaded_revision = FileRevision::missing();
            return Ok(());
        }
        let rev = FileRevision::capture(&self.path);
        let content = read_text_utf8_sig(&self.path)?;
        if FileRevision::capture(&self.path) != rev {
            return Err(CoreError::Conflict(format!(
                "读取时文件已变化，请重新载入：{}",
                self.path.display()
            )));
        }
        self.loaded_revision = rev;

        for line in content.lines() {
            if line.starts_with('#') {
                self.header.push(line.to_string());
                continue;
            }
            if line.trim().is_empty() {
                continue;
            }
            let mut parts = line.split('\t');
            let text = parts.next().unwrap_or("").to_string();
            let code = parts.next().unwrap_or("").to_string();
            let weight = parts
                .next()
                .map(str::trim)
                .and_then(|s| s.parse::<i32>().ok())
                .filter(|&w| w >= 0)
                .unwrap_or(DEFAULT_WEIGHT);
            self.entries.push(Phrase {
                text,
                code,
                weight,
                is_conflict: false,
            });
        }
        Ok(())
    }

    pub fn serialized_text(&self) -> String {
        let mut lines = Vec::with_capacity(self.header.len() + self.entries.len());
        lines.extend(self.header.iter().cloned());
        lines.extend(self.entries.iter().map(Phrase::to_line));
        if lines.is_empty() {
            String::new()
        } else {
            lines.join("\n") + "\n"
        }
    }

    pub fn save(&mut self) -> Result<()> {
        if self.path.as_os_str().is_empty() || self.path.is_dir() {
            return Err(CoreError::Invalid("词库路径无效，无法保存".into()));
        }
        if FileRevision::capture(&self.path) != self.loaded_revision {
            return Err(CoreError::Conflict(format!(
                "文件已被其他程序修改，本次未写入：{}",
                self.path.display()
            )));
        }
        let payload = self.serialized_text();
        atomic_write_str(&self.path, &payload)?;
        self.loaded_revision = FileRevision::capture(&self.path);
        Ok(())
    }

    pub fn entries(&self) -> &[Phrase] {
        &self.entries
    }

    pub fn entries_mut(&mut self) -> &mut Vec<Phrase> {
        &mut self.entries
    }

    pub fn snapshot(&self) -> Vec<Phrase> {
        self.entries.clone()
    }

    pub fn restore_snapshot(&mut self, items: Vec<Phrase>) {
        self.entries = items;
    }

    pub fn entries_for_text(&self, text: &str) -> Vec<&Phrase> {
        self.entries.iter().filter(|e| e.text == text).collect()
    }

    pub fn update_entry(
        &mut self,
        old_key: &str,
        text: String,
        code: String,
        weight: i32,
    ) -> bool {
        let Some(pos) = self.entries.iter().position(|e| e.key() == old_key) else {
            return false;
        };
        let new_key = format!("{text}\t{code}");
        if new_key != old_key {
            if let Some(other_pos) = self.entries.iter().position(|e| e.key() == new_key) {
                self.entries[other_pos].weight = weight;
                self.entries[other_pos].is_conflict = true;
                self.entries.remove(pos);
                return true;
            }
        }
        self.entries[pos].text = text;
        self.entries[pos].code = code;
        self.entries[pos].weight = weight;
        self.entries[pos].is_conflict = false;
        true
    }

    pub fn upsert(&mut self, text: String, code: String, weight: i32) {
        if let Some(existing) = self
            .entries
            .iter_mut()
            .find(|e| e.text == text && e.code == code)
        {
            existing.weight = weight;
            existing.is_conflict = true;
            return;
        }
        self.entries.push(Phrase {
            text,
            code,
            weight,
            is_conflict: false,
        });
    }

    pub fn delete_by_keys(&mut self, keys: &HashSet<String>) -> usize {
        let before = self.entries.len();
        self.entries.retain(|e| !keys.contains(&e.key()));
        before - self.entries.len()
    }

    pub fn set_path(&mut self, path: impl Into<PathBuf>) {
        self.path = path.into();
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn phrase_repo_preserves_headers_tabs_and_detects_conflict() {
        let dir = std::env::temp_dir().join(format!("rime_native_phrase_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("custom_phrase.txt");
        fs::write(&file, "# header\n测试\tceshi\t5\n").unwrap();

        let mut repo = PhraseRepo::new(&file);
        assert_eq!(repo.entries().len(), 1);
        assert_eq!(repo.entries()[0].weight, 5);

        repo.upsert("测试".into(), "ceshi".into(), 99);
        assert_eq!(repo.entries().len(), 1);
        assert!(repo.entries()[0].is_conflict);
        assert_eq!(repo.entries()[0].weight, 99);

        repo.upsert("你好".into(), "nihao".into(), 2);
        repo.save().unwrap();

        let saved = fs::read_to_string(&file).unwrap();
        assert!(saved.starts_with("# header\n"));
        assert!(saved.contains("测试\tceshi\t99\n"));
        assert!(saved.contains("你好\tnihao\t2\n"));

        // External modification conflict check
        fs::write(&file, "# header\n外部\twaibu\t1\n").unwrap();
        assert!(matches!(repo.save(), Err(CoreError::Conflict(_))));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pinyin_conversion_works_in_process() {
        assert_eq!(text_to_pinyin_code("银行"), "yinhang");
        assert_eq!(text_to_pinyin_code("白霜拼音"), "baishuangpinyin");

        let s1 = build_code_suggestions("白霜拼音");
        assert_eq!(s1.len(), 4);
        assert_eq!(s1[0].code, "baishuangpinyin");
        assert_eq!(s1[1].code, "bspy");
        assert_eq!(s1[2].code, "baispy");
        assert_eq!(s1[3].code, "bshuangpinyin");

        let s_en = build_code_suggestions("VS Code");
        assert_eq!(s_en[0].code, "vscode");
        assert_eq!(s_en[1].code, "VSCODE");
    }

    #[test]
    fn phrase_repo_update_snapshot_and_delete_work() {
        let mut repo = PhraseRepo::empty();
        repo.upsert("甲".into(), "jia".into(), 1);
        repo.upsert("乙".into(), "yi".into(), 2);
        let snap = repo.snapshot();

        assert!(repo.update_entry("甲\tjia", "甲".into(), "ja".into(), 50));
        assert_eq!(repo.entries_for_text("甲")[0].weight, 50);

        let mut del = HashSet::new();
        del.insert("乙\tyi".into());
        assert_eq!(repo.delete_by_keys(&del), 1);
        assert_eq!(repo.entries().len(), 1);

        repo.restore_snapshot(snap);
        assert_eq!(repo.entries().len(), 2);
        assert_eq!(repo.entries()[0].code, "jia");
    }
}
