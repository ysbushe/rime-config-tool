use std::fs;
use std::path::PathBuf;

use serde_json::{json, Map, Value};

use super::paths::{
    atomic_write_str, backup_ini_path, detect_rime_dir, is_foreign_user_path, rime_dir_candidates,
    settings_path,
};
use super::Result;

#[derive(Debug, Clone)]
pub struct Settings {
    raw: Map<String, Value>,
    pub rime_path_warning: String,
    pub rime_path_candidates: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self::new_defaults()
    }
}

impl Settings {
    pub fn new_defaults() -> Self {
        let mut raw = Map::new();
        raw.insert("rime_dir".into(), json!(""));
        raw.insert("rime_dir_source".into(), json!(""));
        raw.insert("auto_deploy".into(), json!(false));
        raw.insert("hotkey_enabled".into(), json!(true));
        raw.insert("hotkey_combo".into(), json!("Ctrl+Alt+Q"));
        raw.insert("autostart".into(), json!(false));
        raw.insert("backup_count".into(), json!(2));
        raw.insert("backup_auto_cleanup".into(), json!(true));
        raw.insert("backup_dir".into(), json!(""));
        raw.insert("theme".into(), json!("light"));
        raw.insert("auto_group_done".into(), json!(false));
        raw.insert("deployer_path".into(), json!(""));
        Self {
            raw,
            rime_path_warning: String::new(),
            rime_path_candidates: Vec::new(),
        }
    }

    pub fn load() -> Self {
        let mut s = Self::new_defaults();
        let path = settings_path();
        if path.is_file() {
            if let Ok(text) = fs::read_to_string(&path) {
                if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&text) {
                    for (k, v) in map {
                        s.raw.insert(k, v);
                    }
                }
            }
        }
        s.load_backup_ini();
        s.validate_or_detect_rime_dir();
        s
    }

    fn load_backup_ini(&mut self) {
        let ini = backup_ini_path();
        if !ini.is_file() {
            return;
        }
        if let Ok(text) = fs::read_to_string(&ini) {
            let mut in_backup = false;
            for line in text.lines() {
                let t = line.trim();
                if t.starts_with('[') && t.ends_with(']') {
                    in_backup = t.eq_ignore_ascii_case("[backup]");
                    continue;
                }
                if in_backup {
                    if let Some((k, v)) = t.split_once('=') {
                        if k.trim().eq_ignore_ascii_case("path") {
                            self.raw.insert("backup_dir".into(), json!(v.trim()));
                        }
                    }
                }
            }
        }
    }

    fn save_backup_ini(&self) {
        let ini = backup_ini_path();
        let content = format!("[backup]\npath = {}\n", self.backup_dir());
        let _ = atomic_write_str(&ini, &content);
    }

    fn validate_or_detect_rime_dir(&mut self) {
        let configured = self.rime_dir();
        if !configured.is_empty() {
            let p = PathBuf::from(&configured);
            if is_foreign_user_path(&p) && self.get_str("rime_dir_source") != "manual" {
                self.rime_path_warning =
                    format!("旧路径属于其它用户且来源未确认，请重新选择：{configured}");
            } else if !p.is_dir() {
                self.rime_path_warning =
                    format!("已配置的 Rime 目录不可用，请重新选择；原路径保留：{configured}");
            }
            return;
        }
        if let Some(detected) = detect_rime_dir() {
            self.raw
                .insert("rime_dir".into(), json!(detected.to_string_lossy().to_string()));
            self.raw.insert("rime_dir_source".into(), json!("auto"));
            let _ = self.save();
        } else {
            self.rime_path_candidates = rime_dir_candidates()
                .into_iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect();
            self.rime_path_warning = if self.rime_path_candidates.len() > 1 {
                "发现多个 Rime 目录，请在设置页重新探测并选择。".into()
            } else {
                "未发现可用 Rime 目录，请在设置页指定。".into()
            };
        }
    }

    pub fn save(&self) -> Result<()> {
        let json_text = serde_json::to_string_pretty(&Value::Object(self.raw.clone()))?;
        atomic_write_str(&settings_path(), &(json_text + "\n"))
    }

    pub fn get_str(&self, key: &str) -> String {
        self.raw
            .get(key)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    }

    pub fn get_bool(&self, key: &str, default: bool) -> bool {
        self.raw.get(key).and_then(|v| v.as_bool()).unwrap_or(default)
    }

    pub fn get_i64(&self, key: &str, default: i64) -> i64 {
        self.raw.get(key).and_then(|v| v.as_i64()).unwrap_or(default)
    }

    pub fn set_value(&mut self, key: &str, val: Value) {
        self.raw.insert(key.to_string(), val);
    }

    pub fn rime_dir(&self) -> String {
        self.get_str("rime_dir")
    }

    pub fn set_rime_dir_manual(&mut self, dir: &str) -> Result<()> {
        self.raw.insert("rime_dir".into(), json!(dir));
        self.raw.insert("rime_dir_source".into(), json!("manual"));
        self.rime_path_warning.clear();
        self.save()
    }

    pub fn is_rime_dir_valid(&self) -> bool {
        let d = self.rime_dir();
        !d.is_empty() && PathBuf::from(d).is_dir()
    }

    pub fn auto_deploy(&self) -> bool {
        self.get_bool("auto_deploy", false)
    }

    pub fn hotkey_enabled(&self) -> bool {
        self.get_bool("hotkey_enabled", true)
    }

    pub fn hotkey_combo(&self) -> String {
        let s = self.get_str("hotkey_combo");
        if s.is_empty() {
            "Ctrl+Alt+Q".into()
        } else {
            s
        }
    }

    pub fn backup_count(&self) -> usize {
        self.get_i64("backup_count", 2).clamp(1, 50) as usize
    }

    pub fn backup_dir(&self) -> String {
        self.get_str("backup_dir")
    }

    pub fn set_backup_dir(&mut self, dir: &str) -> Result<()> {
        self.raw.insert("backup_dir".into(), json!(dir));
        self.save_backup_ini();
        self.save()
    }

    pub fn theme(&self) -> String {
        match self.get_str("theme").as_str() {
            "dark" => "dark".into(),
            "ink" => "ink".into(),
            _ => "light".into(),
        }
    }

    pub fn set_theme(&mut self, theme: &str) -> Result<()> {
        self.raw.insert("theme".into(), json!(theme));
        self.save()
    }

    pub fn deployer_path(&self) -> String {
        self.get_str("deployer_path")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_preserves_unknown_legacy_fields() {
        let mut s = Settings::new_defaults();
        s.set_value("legacy_extra_flag", json!("keep_me"));
        let serialized = serde_json::to_string(&Value::Object(s.raw.clone())).unwrap();
        let parsed: Value = serde_json::from_str(&serialized).unwrap();
        assert_eq!(parsed.get("legacy_extra_flag").and_then(|v| v.as_str()), Some("keep_me"));
    }
}
