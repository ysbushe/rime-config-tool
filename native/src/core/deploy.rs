use std::env;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

use super::paths::read_registry_string;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn detect_deployer_path(manual_override: &str) -> Option<PathBuf> {
    if !manual_override.trim().is_empty() {
        let p = PathBuf::from(manual_override.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    let isolated = env::var_os("RIME_CONFIG_USER_ROOT").is_some_and(|v| !v.is_empty());
    if !isolated {
        for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
            if let Some(weasel_root) = read_registry_string(root, r"Software\Rime\Weasel", "WeaselRoot") {
                let exe = PathBuf::from(weasel_root).join("WeaselDeployer.exe");
                if exe.is_file() {
                    return Some(exe);
                }
            }
        }
    }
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
                        return Some(cand);
                    }
                }
            }
        }
    }
    None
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
