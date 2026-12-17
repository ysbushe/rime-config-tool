use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::paths::{atomic_write_str, read_text_utf8_sig, FileRevision};
use super::phrase_repo::Phrase;
use super::{CoreError, Result};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GroupState {
    #[serde(default)]
    pub groups: Vec<String>,
    #[serde(default)]
    pub membership: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct GroupRepo {
    path: PathBuf,
    enabled: bool,
    pub state: GroupState,
    pub loaded_revision: FileRevision,
}

impl GroupRepo {
    pub fn new(rime_dir: &Path, phrase_filename: &str) -> Self {
        let enabled = !rime_dir.as_os_str().is_empty();
        let path = if enabled {
            rime_dir.join(format!("{phrase_filename}.groups.json"))
        } else {
            PathBuf::new()
        };
        let mut repo = Self {
            path,
            enabled,
            state: GroupState::default(),
            loaded_revision: FileRevision::missing(),
        };
        let _ = repo.load();
        repo
    }

    pub fn load(&mut self) -> Result<()> {
        self.state = GroupState::default();
        if !self.enabled || !self.path.is_file() {
            self.loaded_revision = FileRevision::missing();
            return Ok(());
        }
        let rev = FileRevision::capture(&self.path);
        let text = read_text_utf8_sig(&self.path)?;
        self.loaded_revision = rev;
        if text.trim().is_empty() {
            return Ok(());
        }
        self.state = serde_json::from_str(&text)?;
        Ok(())
    }

    pub fn save(&mut self) -> Result<()> {
        if !self.enabled {
            return Ok(());
        }
        if FileRevision::capture(&self.path) != self.loaded_revision {
            return Err(CoreError::Conflict(format!(
                "分组文件已被其他程序修改：{}",
                self.path.display()
            )));
        }
        let json = serde_json::to_string_pretty(&self.state)?;
        atomic_write_str(&self.path, &(json + "\n"))?;
        self.loaded_revision = FileRevision::capture(&self.path);
        Ok(())
    }

    pub fn group_of(&self, entry_key: &str) -> &str {
        self.state
            .membership
            .get(entry_key)
            .map(String::as_str)
            .unwrap_or("未分组")
    }

    pub fn set_group(&mut self, entry_key: &str, group_name: &str) {
        if group_name == "未分组" || group_name.is_empty() {
            self.state.membership.remove(entry_key);
            return;
        }
        if !self.state.groups.iter().any(|g| g == group_name) {
            self.state.groups.push(group_name.to_string());
        }
        self.state
            .membership
            .insert(entry_key.to_string(), group_name.to_string());
    }

    pub fn add_group(&mut self, name: &str) -> bool {
        let clean = name.trim();
        if clean.is_empty() || clean == "全部" || clean == "未分组" {
            return false;
        }
        if self.state.groups.iter().any(|g| g == clean) {
            return false;
        }
        self.state.groups.push(clean.to_string());
        true
    }

    pub fn rename_group(&mut self, old: &str, new_name: &str) -> bool {
        let clean = new_name.trim();
        if clean.is_empty() || clean == "全部" || clean == "未分组" || old == clean {
            return false;
        }
        let Some(pos) = self.state.groups.iter().position(|g| g == old) else {
            return false;
        };
        if self.state.groups.iter().any(|g| g == clean) {
            return false;
        }
        self.state.groups[pos] = clean.to_string();
        for v in self.state.membership.values_mut() {
            if v == old {
                *v = clean.to_string();
            }
        }
        true
    }

    pub fn delete_group(&mut self, name: &str) -> bool {
        let before = self.state.groups.len();
        self.state.groups.retain(|g| g != name);
        self.state.membership.retain(|_, v| v != name);
        self.state.groups.len() != before
    }

    pub fn remove_entry(&mut self, entry_key: &str) {
        self.state.membership.remove(entry_key);
    }

    pub fn rekey_entry(&mut self, old_key: &str, new_key: &str) {
        if old_key == new_key {
            return;
        }
        if let Some(group) = self.state.membership.remove(old_key) {
            self.state.membership.insert(new_key.to_string(), group);
        }
    }

    pub fn auto_group_phrases(&mut self, phrases: &[Phrase]) -> usize {
        let mut count = 0usize;
        for p in phrases {
            let key = p.key();
            if self.state.membership.contains_key(&key) {
                continue;
            }
            let target = classify_phrase_text(&p.text);
            self.set_group(&key, target);
            count += 1;
        }
        count
    }
}

fn classify_phrase_text(text: &str) -> &'static str {
    let t = text.trim();
    if t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return "英文与缩写";
    }
    if t.chars()
        .any(|c| !c.is_alphanumeric() && !('\u{4e00}'..='\u{9fff}').contains(&c))
    {
        return "符号与特殊";
    }
    if t.chars().count() >= 5 {
        return "常用短句";
    }
    "常用词汇"
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn group_repo_roundtrips_compatible_sidecar() {
        let dir = std::env::temp_dir().join(format!("rime_native_group_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let mut repo = GroupRepo::new(&dir, "custom_phrase.txt");
        repo.set_group("你好\tnihao", "常用");
        repo.save().unwrap();

        let reloaded = GroupRepo::new(&dir, "custom_phrase.txt");
        assert_eq!(reloaded.group_of("你好\tnihao"), "常用");
        assert_eq!(reloaded.state.groups, vec!["常用".to_string()]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn group_repo_auto_groups_only_ungrouped_entries() {
        let mut repo = GroupRepo::new(Path::new(""), "custom_phrase.txt");
        repo.set_group("自定义\tzdy", "保留组");
        let phrases = vec![
            Phrase { text: "自定义".into(), code: "zdy".into(), weight: 1, is_conflict: false },
            Phrase { text: "VSCode".into(), code: "vsc".into(), weight: 1, is_conflict: false },
            Phrase { text: "你好世界啊".into(), code: "nhsj".into(), weight: 1, is_conflict: false },
            Phrase { text: "测试".into(), code: "cs".into(), weight: 1, is_conflict: false },
        ];
        let changed = repo.auto_group_phrases(&phrases);
        assert_eq!(changed, 3);
        assert_eq!(repo.group_of("自定义\tzdy"), "保留组");
        assert_eq!(repo.group_of("VSCode\tvsc"), "英文与缩写");
        assert_eq!(repo.group_of("你好世界啊\tnhsj"), "常用短句");
        assert_eq!(repo.group_of("测试\tcs"), "常用词汇");
        assert!(repo.rename_group("常用词汇", "高频词"));
        assert_eq!(repo.group_of("测试\tcs"), "高频词");
    }
}
