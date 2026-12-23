use std::env;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

use super::paths::read_registry_string;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(crate) fn extract_weasel_dir_version(path: &Path) -> Option<(u32, u32, u32)> {
    let dir_name = path.parent()?.file_name()?.to_str()?;
    let ver_part = dir_name
        .to_ascii_lowercase()
        .strip_prefix("weasel-")?
        .to_string();
    let mut parts = ver_part.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    Some((major, minor, patch))
}

fn prefer_newer_deployer(manual: Option<PathBuf>, detected: Option<PathBuf>) -> Option<PathBuf> {
    match (manual, detected) {
        (Some(m), Some(d)) => {
            if let (Some(mv), Some(dv)) = (extract_weasel_dir_version(&m), extract_weasel_dir_version(&d)) {
                if dv > mv {
                    return Some(d);
                }
            }
            Some(m)
        }
        (Some(m), None) => Some(m),
        (None, d) => d,
    }
}

pub fn detect_deployer_path(manual_override: &str) -> Option<PathBuf> {
    let manual_exe = if !manual_override.trim().is_empty() {
        let p = PathBuf::from(manual_override.trim());
        if p.is_file() {
            Some(p)
        } else {
            None
        }
    } else {
        None
    };

    let isolated = env::var_os("RIME_CONFIG_USER_ROOT").is_some_and(|v| !v.is_empty());
    let mut reg_exe = None;
    if !isolated {
        for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
            if let Some(weasel_root) = read_registry_string(root, r"Software\Rime\Weasel", "WeaselRoot") {
                let exe = PathBuf::from(weasel_root).join("WeaselDeployer.exe");
                if exe.is_file() {
                    reg_exe = Some(exe);
                    break;
                }
            }
        }
    }
    if manual_exe.is_some() || reg_exe.is_some() {
        return prefer_newer_deployer(manual_exe, reg_exe);
    }

    let mut versioned: Vec<((u32, u32, u32), PathBuf)> = Vec::new();
    for env_key in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
        if let Some(base) = env::var_os(env_key) {
            let base = PathBuf::from(base);
            for direct in [
                base.join("Rime").join("WeaselDeployer.exe"),
                base.join("Weasel").join("WeaselDeployer.exe"),
            ] {
                if direct.is_file() {
                    return Some(direct);
                }
            }
            if let Ok(rd) = std::fs::read_dir(base.join("Rime")) {
                for entry in rd.flatten() {
                    let cand = entry.path().join("WeaselDeployer.exe");
                    if cand.is_file() {
                        let ver = extract_weasel_dir_version(&cand).unwrap_or((0, 0, 0));
                        versioned.push((ver, cand));
                    }
                }
            }
        }
    }
    versioned.sort_by(|a, b| b.0.cmp(&a.0));
    versioned.into_iter().next().map(|(_, p)| p)
}

pub fn run_deploy(deployer: Option<&Path>) -> (bool, String) {
    let Some(exe) = deployer else {
        return (false, "未找到 WeaselDeployer.exe，请右键小狼毫托盘 → 重新部署".into());
    };
    if !exe.is_file() {
        return (false, "部署程序路径无效，请重新探测或手动指定".into());
    }
    let res = Command::new(exe)
        .arg("/deploy")
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match res {
        Ok(out) if out.status.success() => (true, "小狼毫重新部署已完成".into()),
        Ok(out) => (
            false,
            format!("部署返回非零状态（{:?}），请检查 Rime 配置", out.status.code()),
        ),
        Err(e) => (false, format!("调用部署程序失败：{e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_weasel_dir_version_parses_semver() {
        assert_eq!(
            extract_weasel_dir_version(Path::new(r"C:\Program Files\Rime\weasel-0.17.4\WeaselDeployer.exe")),
            Some((0, 17, 4))
        );
        assert_eq!(
            extract_weasel_dir_version(Path::new(r"C:\Program Files\Rime\weasel-0.18.0\WeaselDeployer.exe")),
            Some((0, 18, 0))
        );
        assert_eq!(
            extract_weasel_dir_version(Path::new(r"C:\Custom\Rime\WeaselDeployer.exe")),
            None
        );
    }

    #[test]
    fn prefer_newer_deployer_upgrades_versioned_path() {
        let old = PathBuf::from(r"C:\Program Files\Rime\weasel-0.17.4\WeaselDeployer.exe");
        let new = PathBuf::from(r"C:\Program Files\Rime\weasel-0.18.0\WeaselDeployer.exe");
        assert_eq!(prefer_newer_deployer(Some(old.clone()), Some(new.clone())), Some(new.clone()));
        assert_eq!(prefer_newer_deployer(Some(new.clone()), Some(old)), Some(new));
    }
}
