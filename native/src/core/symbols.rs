use std::path::{Path, PathBuf};

use serde_yaml::{Mapping, Value};

use super::paths::{atomic_write_str, read_text_utf8_sig, FileRevision};
use super::{CoreError, Result};

#[derive(Debug, Clone)]
pub struct SymbolsRepo {
    pub path: PathBuf,
    root: Value,
    pub loaded_revision: FileRevision,
    load_error: String,
}

impl SymbolsRepo {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let mut repo = Self {
            path: path.into(),
            root: Self::empty_doc(),
            loaded_revision: FileRevision::missing(),
            load_error: String::new(),
        };
        let _ = repo.load();
        repo
    }

    fn empty_doc() -> Value {
        let mut m = Mapping::new();
        m.insert(Value::String("symbols".into()), Value::Mapping(Mapping::new()));
        Value::Mapping(m)
    }

    pub fn load(&mut self) -> Result<()> {
        self.load_error.clear();
        if self.path.as_os_str().is_empty() || !self.path.is_file() {
            self.root = Self::empty_doc();
            self.loaded_revision = FileRevision::missing();
            return Ok(());
        }
        let rev = FileRevision::capture(&self.path);
        let text = read_text_utf8_sig(&self.path)?;
        self.loaded_revision = rev;
        let parsed: Value = match serde_yaml::from_str(&text.replace('\t', " ")) {
            Ok(v) => v,
            Err(e) => {
                self.load_error = format!("符号表解析失败：{e}");
                self.root = Self::empty_doc();
                return Err(CoreError::Invalid(self.load_error.clone()));
            }
        };
        let mut map = match parsed {
            Value::Null => Mapping::new(),
            Value::Mapping(m) => m,
            _ => {
                self.load_error = "符号表顶层结构不是 YAML 映射".into();
                self.root = Self::empty_doc();
                return Err(CoreError::Invalid(self.load_error.clone()));
            }
        };
        if !matches!(map.get(&Value::String("symbols".into())), Some(Value::Mapping(_))) {
            map.insert(Value::String("symbols".into()), Value::Mapping(Mapping::new()));
        }
        self.root = Value::Mapping(map);
        Ok(())
    }

    pub fn categories(&self) -> Vec<(String, Vec<String>)> {
        let Some(symbols) = self
            .root
            .get("symbols")
            .and_then(Value::as_mapping)
        else {
            return Vec::new();
        };
        symbols
            .iter()
            .filter_map(|(k, v)| {
                let name = k.as_str()?.to_string();
                let list = match v {
                    Value::Sequence(seq) => seq
                        .iter()
                        .filter_map(|item| item.as_str().map(ToString::to_string))
                        .collect(),
                    _ => Vec::new(),
                };
                Some((name, list))
            })
            .collect()
    }

    pub fn set_category(&mut self, category: &str, items: Vec<String>) {
        if let Some(root_map) = self.root.as_mapping_mut() {
            let sym_val = root_map
                .entry(Value::String("symbols".into()))
                .or_insert_with(|| Value::Mapping(Mapping::new()));
            if let Some(sym_map) = sym_val.as_mapping_mut() {
                let seq = items.into_iter().map(Value::String).collect();
                sym_map.insert(Value::String(category.to_string()), Value::Sequence(seq));
            }
        }
    }

    pub fn remove_category(&mut self, category: &str) -> bool {
        if let Some(sym_map) = self
            .root
            .as_mapping_mut()
            .and_then(|m| m.get_mut(&Value::String("symbols".into())))
            .and_then(Value::as_mapping_mut)
        {
            return sym_map.remove(&Value::String(category.to_string())).is_some();
        }
        false
    }

    pub fn save(&mut self) -> Result<()> {
        if !self.load_error.is_empty() {
            return Err(CoreError::Invalid(format!(
                "{}，已阻止写回",
                self.load_error
            )));
        }
        if self.path.as_os_str().is_empty() || self.path.is_dir() {
            return Err(CoreError::Invalid("符号表路径无效".into()));
        }
        if FileRevision::capture(&self.path) != self.loaded_revision {
            return Err(CoreError::Conflict(format!(
                "符号表已被其他程序修改：{}",
                self.path.display()
            )));
        }
        let text = serde_yaml::to_string(&self.root)?;
        atomic_write_str(&self.path, &text)?;
        self.loaded_revision = FileRevision::capture(&self.path);
        Ok(())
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
    fn symbols_repo_reads_and_blocks_corrupt_overwrite() {
        let dir = std::env::temp_dir().join(format!("rime_native_sym_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("symbols_v.yaml");
        fs::write(&file, "symbols:\n  /bd:\n    - \"。\"\n    - \"，\"\n").unwrap();

        let mut repo = SymbolsRepo::new(&file);
        assert_eq!(repo.categories().len(), 1);
        repo.set_category("/xh", vec!["★".into(), "☆".into()]);
        repo.save().unwrap();

        let reloaded = SymbolsRepo::new(&file);
        assert_eq!(reloaded.categories().len(), 2);

        fs::write(&file, "symbols: [\n  broken").unwrap();
        let mut corrupt = SymbolsRepo::new(&file);
        assert!(corrupt.save().is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
