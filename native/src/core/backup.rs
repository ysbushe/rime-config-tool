use std::fs;
use std::path::{Path, PathBuf};

use chrono::Local;

use super::{CoreError, Result};

#[derive(Debug, Clone)]
pub struct BackupEntry {
    pub path: PathBuf,
    pub name: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct BackupService {
    pub rime_dir: PathBuf,
    pub backup_dir: PathBuf,
    pub keep: usize,
    pub namespace: String,
    pub auto_cleanup: bool,
}

impl BackupService {
    pub fn new(
        rime_dir: impl Into<PathBuf>,
        backup_dir_override: &str,
        keep: usize,
        namespace: &str,
    ) -> Self {
        let rime_dir = rime_dir.into();
        let backup_dir = if backup_dir_override.trim().is_empty() {
            rime_dir.join(".backup")
        } else {
            PathBuf::from(backup_dir_override.trim())
        };
        Self {
            rime_dir,
            backup_dir,
            keep: keep.max(1),
            namespace: if namespace.is_empty() {
                "default".into()
            } else {
                namespace.into()
            },
            auto_cleanup: true,
        }
    }

    pub fn backup_file(&self, filename: &str) -> Result<Option<PathBuf>> {
        let src = self.rime_dir.join(filename);
        if !src.is_file() {
            return Ok(None);
        }
        fs::create_dir_all(&self.backup_dir)?;
        let stamp = Local::now().format("%Y%m%d-%H%M%S%.3f");
        let base_name = Path::new(filename)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(filename);
        let mut dest = self
            .backup_dir
            .join(format!("{}_{}_{}.bak", self.namespace, stamp, base_name));
        let mut seq = 1u32;
        while dest.exists() {
            dest = self.backup_dir.join(format!(
                "{}_{}-{:02}_{}.bak",
                self.namespace, stamp, seq, base_name
            ));
            seq += 1;
        }
        fs::copy(&src, &dest)?;
        if self.auto_cleanup {
            let _ = self.cleanup_for(base_name);
        }
        Ok(Some(dest))
    }

    pub fn list_backups(&self) -> Vec<BackupEntry> {
        let Ok(rd) = fs::read_dir(&self.backup_dir) else {
            return Vec::new();
        };
        let mut items: Vec<BackupEntry> = rd
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                if !path.is_file() {
                    return None;
                }
                let name = path.file_name()?.to_string_lossy().to_string();
                let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
                Some(BackupEntry {
                    path,
                    name,
                    size_bytes,
                })
            })
            .collect();
        items.sort_by(|a, b| b.name.cmp(&a.name));
        items
    }

    pub fn restore_file(&self, backup_path: &Path, target_filename: &str) -> Result<()> {
        if !backup_path.is_file() {
            return Err(CoreError::Invalid("备份文件不存在".into()));
        }
        let target = self.rime_dir.join(target_filename);
        if target.is_file() {
            let _ = self.backup_file(target_filename);
        }
        fs::copy(backup_path, &target)?;
        Ok(())
    }

    fn cleanup_for(&self, base_name: &str) -> Result<()> {
        let suffix = format!("_{base_name}.bak");
        let prefix = format!("{}_", self.namespace);
        let mut matches: Vec<PathBuf> = self
            .list_backups()
            .into_iter()
            .filter(|b| b.name.starts_with(&prefix) && b.name.ends_with(&suffix))
            .map(|b| b.path)
            .collect();
        if matches.len() > self.keep {
            for old in matches.drain(self.keep..) {
                let _ = fs::remove_file(old);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_rotates_and_restores() {
        let dir = std::env::temp_dir().join(format!("rime_native_bak_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("custom_phrase.txt");
        fs::write(&target, "旧内容\tjiu\t1\n").unwrap();

        let svc = BackupService::new(&dir, "", 2, "baishuang");
        let bak = svc.backup_file("custom_phrase.txt").unwrap().unwrap();
        assert!(bak.is_file());

        fs::write(&target, "新内容\txin\t2\n").unwrap();
        svc.restore_file(&bak, "custom_phrase.txt").unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "旧内容\tjiu\t1\n");

        let _ = fs::remove_dir_all(&dir);
    }
}
