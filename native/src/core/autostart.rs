use std::env;
use std::fs;
use std::path::PathBuf;

use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_WRITE, REG_SZ,
};

use super::paths::{atomic_write_str, read_registry_string, user_config_dir};
use super::Result;

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "RimeConfig";

fn is_isolated() -> bool {
    env::var_os("RIME_CONFIG_USER_ROOT").is_some_and(|v| !v.is_empty())
}

fn isolated_marker() -> PathBuf {
    user_config_dir().join("autostart.isolated")
}

fn legacy_startup_lnk_path() -> Option<PathBuf> {
    let appdata = env::var_os("APPDATA").filter(|s| !s.is_empty())?;
    Some(
        PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup")
            .join("RimeConfig.lnk"),
    )
}

pub fn is_autostart_enabled() -> bool {
    if is_isolated() {
        return isolated_marker().is_file();
    }
    if read_registry_string(HKEY_CURRENT_USER, RUN_SUBKEY, VALUE_NAME).is_some() {
        return true;
    }
    legacy_startup_lnk_path().is_some_and(|p| p.is_file())
}

pub fn set_autostart_enabled(enabled: bool) -> Result<()> {
    if is_isolated() {
        let marker = isolated_marker();
        if enabled {
            atomic_write_str(&marker, "enabled\n")?;
        } else if marker.is_file() {
            let _ = fs::remove_file(marker);
        }
        return Ok(());
    }

    let sub_w: Vec<u16> = RUN_SUBKEY.encode_utf16().chain(std::iter::once(0)).collect();
    let name_w: Vec<u16> = VALUE_NAME.encode_utf16().chain(std::iter::once(0)).collect();
    let mut hkey = HKEY::default();
    let open = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sub_w.as_ptr()),
            0,
            KEY_WRITE,
            &mut hkey,
        )
    };
    if open.is_err() {
        return Err(super::CoreError::Invalid("无法打开 Windows 启动项注册表键".into()));
    }

    let res = if enabled {
        let exe = env::current_exe().unwrap_or_else(|_| PathBuf::from("RimeConfigNative.exe"));
        let cmd = format!("\"{}\" --autostart", exe.display());
        let val_w: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = unsafe {
            std::slice::from_raw_parts(
                val_w.as_ptr() as *const u8,
                val_w.len() * std::mem::size_of::<u16>(),
            )
        };
        unsafe { RegSetValueExW(hkey, PCWSTR(name_w.as_ptr()), 0, REG_SZ, Some(bytes)) }
    } else {
        unsafe { RegDeleteValueW(hkey, PCWSTR(name_w.as_ptr())) }
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if enabled && res.is_err() {
        return Err(super::CoreError::Invalid("写入开机自启注册表失败".into()));
    }
    if let Some(lnk) = legacy_startup_lnk_path() {
        if lnk.is_file() {
            let _ = fs::remove_file(lnk);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_uses_isolated_marker_when_user_root_set() {
        let dir = env::temp_dir().join(format!("rime_native_auto_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        env::set_var("RIME_CONFIG_USER_ROOT", &dir);

        set_autostart_enabled(true).unwrap();
        assert!(is_autostart_enabled());
        set_autostart_enabled(false).unwrap();
        assert!(!is_autostart_enabled());

        env::remove_var("RIME_CONFIG_USER_ROOT");
        let _ = fs::remove_dir_all(&dir);
    }
}
