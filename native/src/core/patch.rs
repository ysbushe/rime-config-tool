use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_yaml::{Mapping, Value};

use super::backup::BackupService;
use super::paths::{atomic_write_str, read_text_utf8_sig, FileRevision};
use super::{CoreError, Result};

#[derive(Debug, Clone)]
pub enum PatchUpdate {
    Set(Value),
    Remove,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthIssue {
    pub id: &'static str,
    pub severity: &'static str,
    pub title: String,
    pub detail: String,
    pub fixable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputHabits {
    pub page_size: i32,
    pub enable_user_dict: bool,
    pub default_chinese: bool,
    pub inline_preedit: bool,
    pub shift_l_mode: String,
}

impl Default for InputHabits {
    fn default() -> Self {
        Self {
            page_size: 5,
            enable_user_dict: true,
            default_chinese: true,
            inline_preedit: true,
            shift_l_mode: "commit_code".into(),
        }
    }
}

pub fn read_input_habits(rime_dir: &Path, schema_id: &str) -> InputHabits {
    let mut out = InputHabits::default();
    if !rime_dir.is_dir() {
        return out;
    }

    let def_custom = read_yaml_doc(&rime_dir.join("default.custom.yaml"));
    let def_built = read_yaml_doc(&rime_dir.join("build").join("default.yaml"));
    if let Some(p) = def_custom.as_ref().and_then(|d| d.get("patch")) {
        if let Some(sz) = p.get("menu/page_size").and_then(Value::as_i64) {
            out.page_size = sz.clamp(3, 10) as i32;
        }
        if let Some(m) = p
            .get("ascii_composer/switch_key/Shift_L")
            .and_then(Value::as_str)
        {
            out.shift_l_mode = m.to_string();
        }
    } else if let Some(doc) = def_built.as_ref() {
        if let Some(sz) = doc
            .get("menu")
            .and_then(|m| m.get("page_size"))
            .and_then(Value::as_i64)
        {
            out.page_size = sz.clamp(3, 10) as i32;
        }
        if let Some(m) = doc
            .get("ascii_composer")
            .and_then(|a| a.get("switch_key"))
            .and_then(|s| s.get("Shift_L"))
            .and_then(Value::as_str)
        {
            out.shift_l_mode = m.to_string();
        }
    }

    if !schema_id.is_empty() {
        let sc_custom = read_yaml_doc(&rime_dir.join(format!("{schema_id}.custom.yaml")));
        let sc_built = read_yaml_doc(&rime_dir.join("build").join(format!("{schema_id}.schema.yaml")));
        if let Some(p) = sc_custom.as_ref().and_then(|d| d.get("patch")) {
            if let Some(b) = p.get("translator/enable_user_dict").and_then(Value::as_bool) {
                out.enable_user_dict = b;
            }
            if let Some(r) = p.get("switches/@0/reset").and_then(Value::as_i64) {
                out.default_chinese = r == 0;
            }
        } else if let Some(doc) = sc_built.as_ref() {
            if let Some(b) = doc
                .get("translator")
                .and_then(|t| t.get("enable_user_dict"))
                .and_then(Value::as_bool)
            {
                out.enable_user_dict = b;
            }
        }
    }

    let weasel_custom = read_yaml_doc(&rime_dir.join("weasel.custom.yaml"));
    if let Some(b) = weasel_custom
        .as_ref()
        .and_then(|d| d.get("patch"))
        .and_then(|p| p.get("style/inline_preedit"))
        .and_then(Value::as_bool)
    {
        out.inline_preedit = b;
    }

    out
}

pub fn save_input_habits(
    rime_dir: &Path,
    schema_id: &str,
    habits: &InputHabits,
    backup: &BackupService,
) -> Result<()> {
    let (_, rev_def) = read_patch(rime_dir, "default.custom.yaml")?;
    let mut def_map = BTreeMap::new();
    def_map.insert(
        "menu/page_size".into(),
        PatchUpdate::Set(Value::Number((habits.page_size.clamp(3, 10) as i64).into())),
    );
    def_map.insert(
        "ascii_composer/switch_key/Shift_L".into(),
        PatchUpdate::Set(Value::String(habits.shift_l_mode.clone())),
    );
    save_patch_updates(rime_dir, "default.custom.yaml", def_map, &rev_def, backup)?;

    if !schema_id.is_empty() {
        let sc_file = format!("{schema_id}.custom.yaml");
        let (_, rev_sc) = read_patch(rime_dir, &sc_file)?;
        let mut sc_map = BTreeMap::new();
        sc_map.insert(
            "translator/enable_user_dict".into(),
            PatchUpdate::Set(Value::Bool(habits.enable_user_dict)),
        );
        sc_map.insert(
            "switches/@0/reset".into(),
            if habits.default_chinese {
                PatchUpdate::Set(Value::Number(0.into()))
            } else {
                PatchUpdate::Remove
            },
        );
        save_patch_updates(rime_dir, &sc_file, sc_map, &rev_sc, backup)?;
    }

    let (_, rev_w) = read_patch(rime_dir, "weasel.custom.yaml")?;
    let mut w_map = BTreeMap::new();
    w_map.insert(
        "style/inline_preedit".into(),
        PatchUpdate::Set(Value::Bool(habits.inline_preedit)),
    );
    save_patch_updates(rime_dir, "weasel.custom.yaml", w_map, &rev_w, backup)?;
    Ok(())
}

pub fn read_patch(rime_dir: &Path, filename: &str) -> Result<(Mapping, FileRevision)> {
    let target = rime_dir.join(filename);
    let rev = FileRevision::capture(&target);
    if !rev.exists {
        let mut root = Mapping::new();
        root.insert(Value::String("patch".into()), Value::Mapping(Mapping::new()));
        return Ok((root, rev));
    }
    let text = read_text_utf8_sig(&target)?;
    let val: Value = serde_yaml::from_str(&text.replace('\t', " "))?;
    let mut root = match val {
        Value::Null => Mapping::new(),
        Value::Mapping(m) => m,
        _ => return Err(CoreError::Invalid(format!("{filename} 顶层结构不是 YAML 映射"))),
    };
    let patch_key = Value::String("patch".into());
    match root.get(&patch_key) {
        None | Some(Value::Null) => {
            root.insert(patch_key, Value::Mapping(Mapping::new()));
        }
        Some(Value::Mapping(_)) => {}
        _ => return Err(CoreError::Invalid(format!("{filename} 的 patch 节点不是映射"))),
    }
    Ok((root, rev))
}

pub fn save_patch_updates(
    rime_dir: &Path,
    filename: &str,
    updates: BTreeMap<String, PatchUpdate>,
    expected: &FileRevision,
    backup: &BackupService,
) -> Result<PathBuf> {
    if !rime_dir.is_dir() {
        return Err(CoreError::Invalid("Rime 目录无效".into()));
    }
    let target = rime_dir.join(filename);
    if &FileRevision::capture(&target) != expected {
        return Err(CoreError::Conflict(format!(
            "文件已被其他程序修改，本次未写入：{}",
            target.display()
        )));
    }
    let (mut root, _) = read_patch(rime_dir, filename)?;
    let patch_val = root
        .get_mut(&Value::String("patch".into()))
        .and_then(Value::as_mapping_mut)
        .ok_or_else(|| CoreError::Invalid("patch 节点无效".into()))?;

    for (k, upd) in updates {
        let key = Value::String(k);
        match upd {
            PatchUpdate::Remove => {
                patch_val.remove(&key);
            }
            PatchUpdate::Set(v) => {
                patch_val.insert(key, v);
            }
        }
    }

    if expected.exists {
        backup.backup_file(filename)?;
    }
    let yaml_text = serde_yaml::to_string(&Value::Mapping(root))?;
    atomic_write_str(&target, &yaml_text)?;
    Ok(target)
}

fn read_yaml_doc(path: &Path) -> Option<Value> {
    let text = read_text_utf8_sig(path).ok()?;
    serde_yaml::from_str::<Value>(&text.replace('\t', " ")).ok()
}

pub fn input_environment_health_check(rime_dir: &Path, schema_id: &str) -> Vec<HealthIssue> {
    let mut issues = Vec::new();
    if !rime_dir.is_dir() || schema_id.is_empty() {
        return issues;
    }

    let custom_name = format!("{schema_id}.custom.yaml");
    let custom_doc = read_yaml_doc(&rime_dir.join(&custom_name));
    let built_schema = read_yaml_doc(&rime_dir.join("build").join(format!("{schema_id}.schema.yaml")));
    let src_schema = read_yaml_doc(&rime_dir.join(format!("{schema_id}.schema.yaml")));
    let active_schema = built_schema.as_ref().or(src_schema.as_ref());

    // 1) 新会话默认英文问题：switches 中 ascii_mode 缺少 reset: 0
    let mut has_ascii_reset_0 = false;
    if let Some(doc) = active_schema {
        if let Some(Value::Sequence(switches)) = doc.get("switches") {
            for item in switches {
                if item.get("name").and_then(Value::as_str) == Some("ascii_mode") {
                    if item.get("reset").and_then(Value::as_i64) == Some(0) {
                        has_ascii_reset_0 = true;
                    }
                }
            }
        }
    }
    if let Some(patch) = custom_doc.as_ref().and_then(|d| d.get("patch")) {
        if patch.get("switches/@0/reset").and_then(Value::as_i64) == Some(0) {
            has_ascii_reset_0 = true;
        }
    }
    if !has_ascii_reset_0 {
        issues.push(HealthIssue {
            id: "missing_ascii_reset_0",
            severity: "warning",
            title: "新会话首次输入可能默认英文".into(),
            detail: format!("{schema_id} 的 ascii_mode 缺少 reset: 0，可一键写入开关补丁。"),
            fixable: true,
        });
    }

    // 2) global_ascii 错位写在方案 custom 中
    if let Some(patch) = custom_doc.as_ref().and_then(|d| d.get("patch")) {
        if patch.get("global_ascii").is_some() {
            issues.push(HealthIssue {
                id: "misplaced_global_ascii",
                severity: "warning",
                title: "方案补丁内存在无效键 global_ascii".into(),
                detail: format!("{custom_name} 中的 global_ascii 属于 weasel.custom.yaml 全局项，建议移除。"),
                fixable: true,
            });
        }
    }

    // 3) inline_preedit: false 导致小狼毫 TSF 下偶尔需要按两次退格
    let weasel_custom = read_yaml_doc(&rime_dir.join("weasel.custom.yaml"));
    let weasel_built = read_yaml_doc(&rime_dir.join("build").join("weasel.yaml"));
    let inline_false_in_custom = weasel_custom
        .as_ref()
        .and_then(|d| d.get("patch"))
        .and_then(|p| p.get("style/inline_preedit"))
        .and_then(Value::as_bool)
        == Some(false);
    let inline_false_in_built = weasel_built
        .as_ref()
        .and_then(|d| d.get("style"))
        .and_then(|s| s.get("inline_preedit"))
        .and_then(Value::as_bool)
        == Some(false);
    if inline_false_in_custom || inline_false_in_built {
        issues.push(HealthIssue {
            id: "inline_preedit_false",
            severity: "warning",
            title: "关闭行内编辑可能导致删除需连按两次退格".into(),
            detail: "检测到 style/inline_preedit: false，在部分 Windows 应用中易触发首退格只清预编辑缓冲的问题。".into(),
            fixable: true,
        });
    }

    issues
}

pub fn apply_health_fix(
    rime_dir: &Path,
    schema_id: &str,
    issue_id: &str,
    backup: &BackupService,
) -> Result<()> {
    match issue_id {
        "missing_ascii_reset_0" => {
            let file = format!("{schema_id}.custom.yaml");
            let (_, rev) = read_patch(rime_dir, &file)?;
            let mut map = BTreeMap::new();
            map.insert(
                "switches/@0/reset".into(),
                PatchUpdate::Set(Value::Number(0.into())),
            );
            save_patch_updates(rime_dir, &file, map, &rev, backup)?;
            Ok(())
        }
        "misplaced_global_ascii" => {
            let file = format!("{schema_id}.custom.yaml");
            let (_, rev) = read_patch(rime_dir, &file)?;
            let mut map = BTreeMap::new();
            map.insert("global_ascii".into(), PatchUpdate::Remove);
            save_patch_updates(rime_dir, &file, map, &rev, backup)?;
            Ok(())
        }
        "inline_preedit_false" => {
            let file = "weasel.custom.yaml";
            let (_, rev) = read_patch(rime_dir, file)?;
            let mut map = BTreeMap::new();
            map.insert(
                "style/inline_preedit".into(),
                PatchUpdate::Set(Value::Bool(true)),
            );
            save_patch_updates(rime_dir, file, map, &rev, backup)?;
            Ok(())
        }
        _ => Err(CoreError::Invalid(format!("未知的体检修复项：{issue_id}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn health_check_detects_and_fixes_all_three_issues() {
        let dir = std::env::temp_dir().join(format!("rime_native_patch_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("build")).unwrap();

        fs::write(
            dir.join("build").join("rime_frost.schema.yaml"),
            "switches:\n  - name: ascii_mode\n",
        )
        .unwrap();
        fs::write(
            dir.join("rime_frost.custom.yaml"),
            "patch:\n  global_ascii: false\n",
        )
        .unwrap();
        fs::write(
            dir.join("weasel.custom.yaml"),
            "patch:\n  style/inline_preedit: false\n",
        )
        .unwrap();

        let issues = input_environment_health_check(&dir, "rime_frost");
        assert_eq!(issues.len(), 3);

        let backup = BackupService::new(&dir, "", 2, "baishuang");
        for issue in &issues {
            apply_health_fix(&dir, "rime_frost", issue.id, &backup).unwrap();
        }
        let after = input_environment_health_check(&dir, "rime_frost");
        assert!(after.is_empty(), "remaining issues: {after:?}");

        let habits = InputHabits {
            page_size: 7,
            enable_user_dict: false,
            default_chinese: true,
            inline_preedit: true,
            shift_l_mode: "inline_ascii".into(),
        };
        save_input_habits(&dir, "rime_frost", &habits, &backup).unwrap();
        let reloaded = read_input_habits(&dir, "rime_frost");
        assert_eq!(reloaded, habits);

        let _ = fs::remove_dir_all(&dir);
    }
}
