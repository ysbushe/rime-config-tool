use std::path::Path;

use serde_yaml::Value;

use super::paths::read_text_utf8_sig;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagedSchemeFiles {
    pub schema_id: &'static str,
    pub display_name: &'static str,
    pub backup_prefix: &'static str,
    pub phrase_filename: &'static str,
    pub schema_filename: &'static str,
    pub symbols_filename: &'static str,
    pub custom_filename: &'static str,
}

impl ManagedSchemeFiles {
    pub fn group_filename(&self) -> String {
        format!("{}.groups.json", self.phrase_filename)
    }
}

pub const KNOWN_SCHEMES: &[ManagedSchemeFiles] = &[
    ManagedSchemeFiles {
        schema_id: "rime_frost",
        display_name: "白霜拼音",
        backup_prefix: "baishuang",
        phrase_filename: "custom_phrase.txt",
        schema_filename: "rime_frost.schema.yaml",
        symbols_filename: "symbols_v.yaml",
        custom_filename: "rime_frost.custom.yaml",
    },
    ManagedSchemeFiles {
        schema_id: "wanxiang",
        display_name: "万象拼音",
        backup_prefix: "wanxiang",
        phrase_filename: "wanxiang_user_phrase.txt",
        schema_filename: "wanxiang.schema.yaml",
        symbols_filename: "symbols_v.yaml",
        custom_filename: "wanxiang.custom.yaml",
    },
];

#[derive(Debug, Clone)]
pub struct ActiveSchemeResolution {
    pub schema_id: String,
    pub files: Option<ManagedSchemeFiles>,
    pub writable: bool,
    pub reason: String,
}

pub fn managed_scheme(schema_id: &str) -> Option<ManagedSchemeFiles> {
    let key = schema_id.trim();
    KNOWN_SCHEMES.iter().find(|s| s.schema_id == key).cloned()
}

pub fn scheme_display_name(schema_id: &str) -> String {
    if let Some(m) = managed_scheme(schema_id) {
        return m.display_name.to_string();
    }
    schema_id.to_string()
}

fn read_yaml_normalized(path: &Path) -> Option<Value> {
    let text = read_text_utf8_sig(path).ok()?;
    serde_yaml::from_str::<Value>(&text.replace('\t', " ")).ok()
}

pub fn active_schema_ids(rime_dir: &Path) -> Vec<String> {
    for rel in [
        "build/default.yaml",
        "default.custom.yaml",
        "default.yaml",
    ] {
        let p = rime_dir.join(rel);
        if !p.is_file() {
            continue;
        }
        let Some(doc) = read_yaml_normalized(&p) else {
            continue;
        };
        let list_node = doc
            .get("schema_list")
            .or_else(|| doc.get("patch").and_then(|patch| patch.get("schema_list")));
        if let Some(Value::Sequence(seq)) = list_node {
            let mut ids = Vec::new();
            for item in seq {
                if let Some(id) = item.get("schema").and_then(|v| v.as_str()) {
                    let clean = id.trim();
                    if !clean.is_empty() && !ids.iter().any(|x| x == clean) {
                        ids.push(clean.to_string());
                    }
                }
            }
            if !ids.is_empty() {
                return ids;
            }
        }
    }
    Vec::new()
}

pub fn last_selected_schema_id(rime_dir: &Path) -> String {
    let user_yaml = rime_dir.join("user.yaml");
    if !user_yaml.is_file() {
        return String::new();
    }
    let Some(doc) = read_yaml_normalized(&user_yaml) else {
        return String::new();
    };
    doc.get("var")
        .and_then(|v| v.get("previously_selected_schema"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

pub fn resolve_active_scheme(rime_dir: &Path) -> ActiveSchemeResolution {
    if rime_dir.as_os_str().is_empty() || !rime_dir.is_dir() {
        return ActiveSchemeResolution {
            schema_id: String::new(),
            files: None,
            writable: false,
            reason: "Rime 目录无效".into(),
        };
    }
    let enabled = active_schema_ids(rime_dir);
    let previous = last_selected_schema_id(rime_dir);

    if !previous.is_empty() && enabled.iter().any(|s| s == &previous) {
        return match managed_scheme(&previous) {
            Some(files) => ActiveSchemeResolution {
                schema_id: previous,
                files: Some(files),
                writable: true,
                reason: "已从 Rime 当前选择确认".into(),
            },
            None => ActiveSchemeResolution {
                schema_id: previous.clone(),
                files: None,
                writable: false,
                reason: format!("当前方案 {} 尚未适配", scheme_display_name(&previous)),
            },
        };
    }
    if enabled.len() == 1 {
        let schema_id = enabled[0].clone();
        return match managed_scheme(&schema_id) {
            Some(files) => ActiveSchemeResolution {
                schema_id,
                files: Some(files),
                writable: true,
                reason: "已从唯一启用方案确认".into(),
            },
            None => ActiveSchemeResolution {
                schema_id: schema_id.clone(),
                files: None,
                writable: false,
                reason: format!("唯一启用方案 {} 尚未适配", scheme_display_name(&schema_id)),
            },
        };
    }
    if enabled.len() > 1 {
        return ActiveSchemeResolution {
            schema_id: previous.clone(),
            files: managed_scheme(&previous),
            writable: false,
            reason: "Rime 启用了多个方案，但尚未确认当前正在使用的方案".into(),
        };
    }
    ActiveSchemeResolution {
        schema_id: String::new(),
        files: None,
        writable: false,
        reason: "未读取到 Rime 启用方案".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn scheme_resolution_respects_single_and_ambiguous_states() {
        let root = std::env::temp_dir().join(format!("rime_native_scheme_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        fs::write(root.join("default.yaml"), "schema_list:\n  - schema: rime_frost\n").unwrap();
        let res = resolve_active_scheme(&root);
        assert!(res.writable);
        assert_eq!(res.schema_id, "rime_frost");

        fs::write(
            root.join("default.yaml"),
            "schema_list:\n  - schema: rime_frost\n  - schema: wanxiang\n",
        )
        .unwrap();
        let res_ambig = resolve_active_scheme(&root);
        assert!(!res_ambig.writable);

        fs::write(
            root.join("user.yaml"),
            "var:\n  previously_selected_schema: wanxiang\n",
        )
        .unwrap();
        let res_wx = resolve_active_scheme(&root);
        assert!(res_wx.writable);
        assert_eq!(res_wx.schema_id, "wanxiang");

        let _ = fs::remove_dir_all(&root);
    }
}
