use std::collections::HashMap;
use std::fs;
use std::path::Path;

use super::paths::{atomic_write_str, read_text_utf8_sig};
use super::phrase_repo::{text_to_pinyin_code, Phrase, PhraseRepo, DEFAULT_WEIGHT};
use super::Result;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportStats {
    pub added: usize,
    pub updated: usize,
    pub skipped: usize,
}

pub fn find_duplicate_keys(phrases: &[Phrase]) -> usize {
    let mut seen = HashMap::<String, usize>::new();
    for p in phrases {
        *seen.entry(p.key()).or_insert(0) += 1;
    }
    seen.values().filter(|&&c| c > 1).map(|&c| c - 1).sum()
}

pub fn deduplicate_phrases(phrases: &mut Vec<Phrase>) -> usize {
    let before = phrases.len();
    let mut best: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<Phrase> = Vec::with_capacity(before);
    for p in phrases.drain(..) {
        let key = p.key();
        if let Some(&idx) = best.get(&key) {
            if p.weight > out[idx].weight {
                out[idx].weight = p.weight;
            }
            out[idx].is_conflict = false;
        } else {
            best.insert(key, out.len());
            out.push(p);
        }
    }
    let removed = before - out.len();
    *phrases = out;
    removed
}

pub fn import_phrases_from_file(path: &Path, repo: &mut PhraseRepo) -> Result<ImportStats> {
    let content = read_text_utf8_sig(path)?;
    let is_dict_yaml = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.ends_with(".dict.yaml"))
        || content.contains("\n...");
    let mut in_body = !is_dict_yaml;
    let mut stats = ImportStats::default();

    for line in content.lines() {
        let trimmed = line.trim();
        if !in_body {
            if trimmed == "..." {
                in_body = true;
            }
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        let text = parts.first().map(|s| s.trim()).unwrap_or("");
        if text.is_empty() {
            stats.skipped += 1;
            continue;
        }
        let code = if parts.len() >= 2 && !parts[1].trim().is_empty() {
            parts[1].trim().replace(' ', "")
        } else {
            text_to_pinyin_code(text)
        };
        if code.is_empty() {
            stats.skipped += 1;
            continue;
        }
        let weight = parts
            .get(2)
            .map(|s| s.trim())
            .and_then(|s| s.parse::<i32>().ok())
            .filter(|&w| w >= 0)
            .unwrap_or(DEFAULT_WEIGHT);

        let key = format!("{text}\t{code}");
        let existed = repo.entries().iter().any(|e| e.key() == key);
        repo.upsert(text.to_string(), code, weight);
        if existed {
            stats.updated += 1;
        } else {
            stats.added += 1;
        }
    }
    Ok(stats)
}

pub fn export_phrases_to_file(path: &Path, repo: &PhraseRepo) -> Result<usize> {
    let text = repo.serialized_text();
    atomic_write_str(path, &text)?;
    Ok(repo.entries().len())
}

pub fn cleanup_legacy_index_caches(config_dir: &Path) -> usize {
    let indexes = config_dir.join("indexes");
    let Ok(rd) = fs::read_dir(&indexes) else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if (name.ends_with(".sqlite") || name.ends_with(".db") || name.ends_with(".json"))
            && !name.ends_with(".v2.sqlite")
        {
            if fs::remove_file(&p).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn maintenance_dedup_import_export_and_cache_cleanup_work() {
        let dir = env::temp_dir().join(format!("rime_native_maint_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("indexes")).unwrap();

        let mut list = vec![
            Phrase { text: "测试".into(), code: "cs".into(), weight: 2, is_conflict: false },
            Phrase { text: "测试".into(), code: "cs".into(), weight: 80, is_conflict: false },
            Phrase { text: "保留".into(), code: "bl".into(), weight: 1, is_conflict: false },
        ];
        assert_eq!(find_duplicate_keys(&list), 1);
        assert_eq!(deduplicate_phrases(&mut list), 1);
        assert_eq!(list[0].weight, 80);

        let imp = dir.join("import.txt");
        fs::write(&imp, "新词\txinci\t5\n白霜拼音\n").unwrap();
        let mut repo = PhraseRepo::empty();
        let stats = import_phrases_from_file(&imp, &mut repo).unwrap();
        assert_eq!(stats.added, 2);
        assert_eq!(repo.entries()[1].code, "baishuangpinyin");

        let exp = dir.join("export.txt");
        assert_eq!(export_phrases_to_file(&exp, &repo).unwrap(), 2);
        assert!(fs::read_to_string(&exp).unwrap().contains("新词\txinci\t5"));

        fs::write(dir.join("indexes").join("legacy.db"), b"old").unwrap();
        fs::write(dir.join("indexes").join("rime_frost.v2.sqlite"), b"new").unwrap();
        assert_eq!(cleanup_legacy_index_caches(&dir), 1);
        assert!(dir.join("indexes").join("rime_frost.v2.sqlite").is_file());

        let _ = fs::remove_dir_all(&dir);
    }
}
