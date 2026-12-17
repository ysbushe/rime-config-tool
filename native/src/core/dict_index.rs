use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{params, Connection, OpenFlags};

use super::paths::read_text_utf8_sig;
use super::phrase_repo::Phrase;
use super::Result;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DictCandidate {
    pub text: String,
    pub code: String,
    pub weight: i64,
    pub source: String,
}

#[derive(Debug, Clone)]
pub struct BuildStats {
    pub db_path: PathBuf,
    pub file_count: usize,
    pub entry_count: usize,
    pub elapsed_ms: f64,
}

pub struct DictIndex {
    db_path: PathBuf,
    cached_conn: Mutex<Option<Connection>>,
}

impl DictIndex {
    pub fn open_for_scheme(index_dir: &Path, schema_id: &str) -> Self {
        let safe_id = if schema_id.is_empty() { "default" } else { schema_id };
        Self {
            db_path: index_dir.join(format!("{safe_id}.v2.sqlite")),
            cached_conn: Mutex::new(None),
        }
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    pub fn exists(&self) -> bool {
        self.db_path.is_file()
    }

    pub fn close_cached(&self) {
        if let Ok(mut guard) = self.cached_conn.lock() {
            *guard = None;
        }
    }

    pub fn entry_count(&self) -> usize {
        if !self.exists() {
            return 0;
        }
        let Ok(mut guard) = self.cached_conn.lock() else {
            return 0;
        };
        if guard.is_none() {
            *guard = self.open_readonly().ok();
        }
        let Some(conn) = guard.as_ref() else {
            return 0;
        };
        conn.query_row("SELECT COUNT(*) FROM entries", [], |r| r.get::<_, i64>(0))
            .unwrap_or(0)
            .max(0) as usize
    }

    fn open_readonly(&self) -> Result<Connection> {
        let conn = Connection::open_with_flags(
            &self.db_path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        conn.pragma_update(None, "mmap_size", 67_108_864i64)?;
        Ok(conn)
    }

    pub fn collect_scheme_dict_files(rime_dir: &Path, schema_id: &str) -> Vec<PathBuf> {
        let mut files = Vec::new();
        let mut seen = HashSet::new();
        let prefix = if schema_id.is_empty() {
            String::new()
        } else {
            format!("{schema_id}.")
        };

        let mut scan_dirs = vec![rime_dir.to_path_buf()];
        for sub in ["cn_dicts", "en_dicts", "dicts", "rime_frost", "wanxiang"] {
            let d = rime_dir.join(sub);
            if d.is_dir() {
                scan_dirs.push(d);
            }
        }

        for dir in scan_dirs {
            let Ok(rd) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in rd.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if !name.ends_with(".dict.yaml") {
                    continue;
                }
                // Match schema-named dict or dicts under cn_dicts/dicts folder
                let in_sub = dir != rime_dir;
                if in_sub || prefix.is_empty() || name.starts_with(&prefix) {
                    let norm = p.to_string_lossy().to_lowercase();
                    if seen.insert(norm) {
                        files.push(p);
                    }
                }
            }
        }
        files.sort();
        files
    }

    pub fn build_from_files(&self, files: &[PathBuf]) -> Result<BuildStats> {
        self.close_cached();
        let started = std::time::Instant::now();
        if let Some(parent) = self.db_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp_path = self.db_path.with_extension("sqlite.building");
        let _ = fs::remove_file(&tmp_path);

        let mut conn = Connection::open(&tmp_path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "OFF")?;
        conn.pragma_update(None, "temp_store", "MEMORY")?;
        conn.pragma_update(None, "cache_size", -32_768i64)?;

        conn.execute_batch(
            "CREATE TABLE entries (
                text TEXT NOT NULL,
                code TEXT NOT NULL,
                compact_code TEXT NOT NULL,
                initials TEXT NOT NULL,
                weight INTEGER NOT NULL,
                source TEXT NOT NULL
            );",
        )?;

        let mut total_entries = 0usize;
        {
            let tx = conn.transaction()?;
            let mut stmt = tx.prepare_cached(
                "INSERT INTO entries (text, code, compact_code, initials, weight, source)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for file in files {
                let Ok(content) = read_text_utf8_sig(file) else {
                    continue;
                };
                let source = file
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("dict")
                    .to_string();
                let mut in_body = !content.contains("\n...");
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
                    let mut parts = line.split('\t');
                    let text = parts.next().unwrap_or("").trim();
                    let raw_code = parts.next().unwrap_or("").trim();
                    if text.is_empty() || raw_code.is_empty() {
                        continue;
                    }
                    let weight = parts
                        .next()
                        .map(str::trim)
                        .and_then(|s| s.parse::<i64>().ok())
                        .unwrap_or(1);
                    let (compact, initials) = compact_and_initials(raw_code);
                    stmt.execute(params![text, raw_code, compact, initials, weight, source])?;
                    total_entries += 1;
                }
            }
            drop(stmt);
            tx.commit()?;
        }

        conn.execute_batch(
            "CREATE INDEX idx_entries_compact ON entries(compact_code, weight DESC);
             CREATE INDEX idx_entries_initials ON entries(initials, weight DESC);
             CREATE INDEX idx_entries_text ON entries(text);
             CREATE INDEX idx_entries_source ON entries(source);",
        )?;
        conn.pragma_update(None, "journal_mode", "DELETE")?;
        drop(conn);

        self.close_cached();
        if self.db_path.exists() {
            let _ = fs::remove_file(&self.db_path);
        }
        fs::rename(&tmp_path, &self.db_path)?;

        Ok(BuildStats {
            db_path: self.db_path.clone(),
            file_count: files.len(),
            entry_count: total_entries,
            elapsed_ms: started.elapsed().as_secs_f64() * 1000.0,
        })
    }

    pub fn list_sources(&self) -> Vec<String> {
        if !self.exists() {
            return Vec::new();
        }
        let Ok(mut guard) = self.cached_conn.lock() else {
            return Vec::new();
        };
        if guard.is_none() {
            *guard = self.open_readonly().ok();
        }
        let Some(conn) = guard.as_ref() else {
            return Vec::new();
        };
        let Ok(mut stmt) = conn.prepare_cached("SELECT DISTINCT source FROM entries ORDER BY source ASC") else {
            return Vec::new();
        };
        let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) else {
            return Vec::new();
        };
        rows.flatten().collect()
    }

    pub fn browse_entries(
        &self,
        source_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<DictCandidate>> {
        if !self.exists() {
            return Ok(Vec::new());
        }
        let mut guard = self
            .cached_conn
            .lock()
            .map_err(|_| super::CoreError::Invalid("索引连接锁异常".into()))?;
        if guard.is_none() {
            *guard = Some(self.open_readonly()?);
        }
        let conn = guard.as_ref().unwrap();
        let limit_i64 = limit.clamp(1, 500) as i64;
        let mut out = Vec::new();
        if let Some(src) = source_filter.filter(|s| !s.is_empty()) {
            let mut stmt = conn.prepare_cached(
                "SELECT text, code, weight, source FROM entries WHERE source = ?1 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![src, limit_i64], |r| {
                Ok(DictCandidate {
                    text: r.get(0)?,
                    code: r.get(1)?,
                    weight: r.get(2)?,
                    source: r.get(3)?,
                })
            })?;
            for row in rows {
                out.push(row?);
            }
        } else {
            let mut stmt =
                conn.prepare_cached("SELECT text, code, weight, source FROM entries LIMIT ?1")?;
            let rows = stmt.query_map(params![limit_i64], |r| {
                Ok(DictCandidate {
                    text: r.get(0)?,
                    code: r.get(1)?,
                    weight: r.get(2)?,
                    source: r.get(3)?,
                })
            })?;
            for row in rows {
                out.push(row?);
            }
        }
        Ok(out)
    }

    pub fn lookup(&self, query: &str, limit: usize) -> Result<Vec<DictCandidate>> {
        self.lookup_in_source(query, None, limit)
    }

    pub fn lookup_in_source(
        &self,
        query: &str,
        source_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<DictCandidate>> {
        let q = query.trim();
        if q.is_empty() || !self.exists() {
            return Ok(Vec::new());
        }
        let mut guard = self.cached_conn.lock().map_err(|_| {
            super::CoreError::Invalid("索引连接锁异常".into())
        })?;
        if guard.is_none() {
            *guard = Some(self.open_readonly()?);
        }
        let conn = guard.as_ref().unwrap();
        let limit_i64 = limit.clamp(1, 200) as i64;
        let is_ascii = q.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ');
        let src = source_filter.filter(|s| !s.is_empty()).unwrap_or("");
        let has_src = !src.is_empty();

        let mut out = Vec::new();
        if is_ascii {
            let compact: String = q
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .map(|c| c.to_ascii_lowercase())
                .collect();
            let prefix_upper = format!("{compact}\u{10ffff}");
            let mut stmt = conn.prepare_cached(
                "SELECT text, code, weight, source FROM (
                    SELECT text, code, weight, source,
                           CASE WHEN compact_code = ?1 THEN 0 ELSE 1 END AS prio
                    FROM entries
                    WHERE compact_code >= ?1 AND compact_code < ?2
                      AND (?4 = '' OR source = ?4)
                    UNION ALL
                    SELECT text, code, weight, source, 2 AS prio
                    FROM entries
                    WHERE initials >= ?1 AND initials < ?2
                      AND NOT (compact_code >= ?1 AND compact_code < ?2)
                      AND (?4 = '' OR source = ?4)
                )
                ORDER BY prio ASC, weight DESC
                LIMIT ?3",
            )?;
            let rows = stmt.query_map(params![compact, prefix_upper, limit_i64, src], |r| {
                Ok(DictCandidate {
                    text: r.get(0)?,
                    code: r.get(1)?,
                    weight: r.get(2)?,
                    source: r.get(3)?,
                })
            })?;
            for row in rows {
                out.push(row?);
            }
        } else {
            let pattern = format!("{q}%");
            let _ = has_src;
            let mut stmt = conn.prepare_cached(
                "SELECT text, code, weight, source FROM entries
                 WHERE text LIKE ?1 AND (?4 = '' OR source = ?4)
                 ORDER BY CASE WHEN text = ?2 THEN 0 ELSE 1 END, weight DESC
                 LIMIT ?3",
            )?;
            let rows = stmt.query_map(params![pattern, q, limit_i64, src], |r| {
                Ok(DictCandidate {
                    text: r.get(0)?,
                    code: r.get(1)?,
                    weight: r.get(2)?,
                    source: r.get(3)?,
                })
            })?;
            for row in rows {
                out.push(row?);
            }
        }
        Ok(out)
    }

    /// 本地毫秒级候选模拟：合并用户 custom_phrase（高优先权重）与系统词典候选项。
    pub fn simulate_candidates(
        &self,
        code: &str,
        custom_phrases: &[Phrase],
        limit: usize,
    ) -> Vec<DictCandidate> {
        let compact_q: String = code
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        if compact_q.is_empty() {
            return Vec::new();
        }
        let mut merged: Vec<(i64, DictCandidate)> = Vec::new();
        for p in custom_phrases {
            let pc: String = p
                .code
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .map(|c| c.to_ascii_lowercase())
                .collect();
            if pc == compact_q {
                merged.push((
                    1_000_000_000 + p.weight as i64,
                    DictCandidate {
                        text: p.text.clone(),
                        code: p.code.clone(),
                        weight: p.weight as i64,
                        source: "个人词库".into(),
                    },
                ));
            }
        }
        if let Ok(sys) = self.lookup(&compact_q, limit * 2) {
            for item in sys {
                let ic: String = item
                    .code
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric())
                    .map(|c| c.to_ascii_lowercase())
                    .collect();
                let bonus = if ic == compact_q { 100_000 } else { 0 };
                if !merged.iter().any(|(_, m)| m.text == item.text) {
                    merged.push((bonus + item.weight, item));
                }
            }
        }
        merged.sort_by(|a, b| b.0.cmp(&a.0));
        merged.into_iter().take(limit).map(|(_, c)| c).collect()
    }
}

fn compact_and_initials(raw_code: &str) -> (String, String) {
    let mut compact = String::with_capacity(raw_code.len());
    let mut initials = String::with_capacity(8);
    for syllable in raw_code.split(|c: char| !c.is_ascii_alphanumeric()) {
        if syllable.is_empty() {
            continue;
        }
        if let Some(first) = syllable.chars().next() {
            initials.push(first.to_ascii_lowercase());
        }
        for ch in syllable.chars() {
            compact.push(ch.to_ascii_lowercase());
        }
    }
    (compact, initials)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dict_index_builds_queries_and_simulates_candidates_fast() {
        let dir = std::env::temp_dir().join(format!("rime_native_dict_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let dict = dir.join("rime_frost.base.dict.yaml");
        let mut body = String::from("---\nname: rime_frost.base\n...\n");
        body.push_str("银行\tyin hang\t5000\n");
        body.push_str("银杏\tyin xing\t1200\n");
        for i in 0..2000 {
            body.push_str(&format!("词条{i}\tci tiao\t{}\n", i % 500));
        }
        fs::write(&dict, body).unwrap();

        let idx = DictIndex::open_for_scheme(&dir, "rime_frost");
        let stats = idx.build_from_files(&[dict]).unwrap();
        assert_eq!(stats.entry_count, 2002);

        let full = idx.lookup("yinhang", 10).unwrap();
        assert_eq!(full[0].text, "银行");

        let init = idx.lookup("yh", 10).unwrap();
        assert!(init.iter().any(|c| c.text == "银行"));

        let custom = vec![Phrase {
            text: "隐行".into(),
            code: "yinhang".into(),
            weight: 10,
            is_conflict: false,
        }];
        let sim = idx.simulate_candidates("yinhang", &custom, 5);
        assert_eq!(sim[0].text, "隐行");
        assert_eq!(sim[1].text, "银行");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dict_index_reuses_connection_and_rebuilds_cleanly() {
        let dir = std::env::temp_dir().join(format!("rime_native_dict_reuse_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let dict = dir.join("rime_frost.base.dict.yaml");
        fs::write(&dict, "---\n...\n测试\tce shi\t10\n").unwrap();

        let idx = DictIndex::open_for_scheme(&dir, "rime_frost");
        idx.build_from_files(&[dict.clone()]).unwrap();
        for _ in 0..20 {
            let res = idx.lookup("ceshi", 10).unwrap();
            assert_eq!(res.len(), 1);
            assert_eq!(res[0].text, "测试");
        }

        fs::write(&dict, "---\n...\n测试\tce shi\t10\n重建\tchong jian\t20\n").unwrap();
        idx.build_from_files(&[dict]).unwrap();
        assert_eq!(idx.entry_count(), 2);
        let res2 = idx.lookup("chongjian", 10).unwrap();
        assert_eq!(res2[0].text, "重建");
        assert_eq!(idx.list_sources(), vec!["rime_frost.base.dict.yaml".to_string()]);
        assert_eq!(idx.browse_entries(None, 10).unwrap().len(), 2);
        assert_eq!(
            idx.lookup_in_source("chongjian", Some("rime_frost.base.dict.yaml"), 10)
                .unwrap()
                .len(),
            1
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
