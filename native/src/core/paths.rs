use std::collections::HashSet;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    KEY_READ, REG_EXPAND_SZ, REG_SZ,
};

use super::Result;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileRevision {
    pub exists: bool,
    pub len: u64,
    pub modified_ns: u128,
}

impl FileRevision {
    pub fn missing() -> Self {
        Self::default()
    }

    pub fn capture(path: &Path) -> Self {
        match fs::metadata(path) {
            Ok(meta) if meta.is_file() => {
                let modified_ns = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                Self {
                    exists: true,
                    len: meta.len(),
                    modified_ns,
                }
            }
            _ => Self::missing(),
        }
    }
}

pub fn user_config_dir() -> PathBuf {
    if let Some(root) = env::var_os("RIME_CONFIG_USER_ROOT").filter(|s| !s.is_empty()) {
        return PathBuf::from(root).join("RimeConfig");
    }
    if let Some(local) = env::var_os("LOCALAPPDATA").filter(|s| !s.is_empty()) {
        return PathBuf::from(local).join("RimeConfig");
    }
    if let Some(home) = env::var_os("USERPROFILE").filter(|s| !s.is_empty()) {
        return PathBuf::from(home).join("AppData").join("Local").join("RimeConfig");
    }
    PathBuf::from("RimeConfig")
}

pub fn settings_path() -> PathBuf {
    user_config_dir().join("settings.json")
}

pub fn backup_ini_path() -> PathBuf {
    user_config_dir().join("backup.ini")
}

pub fn indexes_dir() -> PathBuf {
    user_config_dir().join("indexes")
}

pub fn is_foreign_user_path(path: &Path) -> bool {
    let profile = match env::var_os("USERPROFILE").filter(|s| !s.is_empty()) {
        Some(v) => PathBuf::from(v),
        None => return false,
    };
    let Some(current_user) = profile.file_name().map(|s| s.to_string_lossy().to_lowercase()) else {
        return false;
    };
    let parts: Vec<String> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
        .collect();
    if let Some(idx) = parts.iter().position(|p| p == "users") {
        if let Some(owner) = parts.get(idx + 1) {
            return owner != &current_user;
        }
    }
    false
}

pub fn read_text_utf8_sig(path: &Path) -> Result<String> {
    let raw = fs::read_to_string(path)?;
    Ok(raw.strip_prefix('\u{feff}').unwrap_or(&raw).to_string())
}

pub fn atomic_write_bytes(path: &Path, payload: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let tmp_name = format!(
        ".{}.{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("rime_tmp"),
        std::process::id()
    );
    let tmp_path = path.with_file_name(tmp_name);
    {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(payload)?;
        file.sync_all()?;
    }
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp_path, path)?;
    Ok(())
}

pub fn atomic_write_str(path: &Path, text: &str) -> Result<()> {
    atomic_write_bytes(path, text.as_bytes())
}

pub fn rime_dir_candidates() -> Vec<PathBuf> {
    let mut raw: Vec<PathBuf> = Vec::new();
    let isolated = env::var_os("RIME_CONFIG_USER_ROOT").is_some_and(|v| !v.is_empty());
    if !isolated {
        for (root, subkey) in [
            (HKEY_CURRENT_USER, r"Software\Rime\Weasel"),
            (HKEY_LOCAL_MACHINE, r"Software\Rime\Weasel"),
            (HKEY_CURRENT_USER, r"Software\Rime"),
            (HKEY_LOCAL_MACHINE, r"Software\Rime"),
        ] {
            if let Some(val) = read_registry_string(root, subkey, "RimeUserDir") {
                raw.push(PathBuf::from(val));
            }
        }
    }
    if let Some(appdata) = env::var_os("APPDATA").filter(|s| !s.is_empty()) {
        raw.push(PathBuf::from(appdata).join("Rime"));
    }
    if let Some(env_dir) = env::var_os("RIME_USER_DIR").filter(|s| !s.is_empty()) {
        raw.push(PathBuf::from(env_dir));
    }

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for cand in raw {
        if cand.is_dir() && !is_foreign_user_path(&cand) {
            let norm = fs::canonicalize(&cand)
                .unwrap_or_else(|_| cand.clone())
                .to_string_lossy()
                .to_lowercase();
            if seen.insert(norm) {
                out.push(cand);
            }
        }
    }
    out
}

pub fn detect_rime_dir() -> Option<PathBuf> {
    let cands = rime_dir_candidates();
    if cands.len() == 1 {
        cands.into_iter().next()
    } else {
        None
    }
}

pub(crate) fn read_registry_string(root: HKEY, subkey: &str, name: &str) -> Option<String> {
    let sub_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let name_w: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut hkey = HKEY::default();
    let ok = unsafe { RegOpenKeyExW(root, PCWSTR(sub_w.as_ptr()), 0, KEY_READ, &mut hkey) };
    if ok.is_err() {
        return None;
    }
    let mut reg_type = windows::Win32::System::Registry::REG_VALUE_TYPE(0);
    let mut buf_bytes = 0u32;
    let q1 = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(name_w.as_ptr()),
            None,
            Some(&mut reg_type),
            None,
            Some(&mut buf_bytes),
        )
    };
    if q1.is_err() || buf_bytes == 0 || (reg_type != REG_SZ && reg_type != REG_EXPAND_SZ) {
        unsafe { let _ = RegCloseKey(hkey); };
        return None;
    }
    let mut buf = vec![0u16; (buf_bytes as usize / 2) + 1];
    let mut actual = buf_bytes;
    let q2 = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(name_w.as_ptr()),
            None,
            Some(&mut reg_type),
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut actual),
        )
    };
    unsafe { let _ = RegCloseKey(hkey); };
    if q2.is_err() {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let val = String::from_utf16_lossy(&buf[..len]).trim().to_string();
    if val.is_empty() {
        None
    } else {
        let _ = PWSTR::null();
        Some(val)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_and_revision_work() {
        let dir = env::temp_dir().join(format!("rime_native_paths_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sample.txt");
        assert!(!FileRevision::capture(&file).exists);
        atomic_write_str(&file, "\u{feff}hello\tworld\t1\n").unwrap();
        let rev = FileRevision::capture(&file);
        assert!(rev.exists);
        assert_eq!(read_text_utf8_sig(&file).unwrap(), "hello\tworld\t1\n");
        let _ = fs::remove_dir_all(&dir);
    }
}
