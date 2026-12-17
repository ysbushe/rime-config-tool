#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod win32;

use std::env;
use std::path::PathBuf;
use std::process::Command;

use windows::core::PCWSTR;
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;

use core::update::{
    apply_self_update_atomic, check_github_latest, cleanup_old_executable_on_startup,
    download_and_verify_update, rollback_self_update,
};
use win32::app_window::run_app;
use win32::single_instance::SingleInstance;
use win32::to_wide;

fn run_headless_update_e2e(updated_from: Option<&str>, test_update_now: bool) -> Option<i32> {
    if let Some(old_ver) = updated_from {
        if let Ok(result_file) = env::var("RIME_CONFIG_UPDATE_RESULT_FILE") {
            let cleaned = cleanup_old_executable_on_startup(true);
            let old_exists = env::current_exe()
                .map(|p| p.with_extension("exe.old").exists())
                .unwrap_or(true);
            let payload = serde_json::json!({
                "new_version": env!("CARGO_PKG_VERSION"),
                "updated_from": old_ver,
                "old_cleaned": cleaned && !old_exists,
            });
            let _ = std::fs::write(&result_file, payload.to_string());
            return Some(0);
        }
    }

    if test_update_now && env::var("RIME_CONFIG_UPDATE_API_URL").is_ok() {
        let info = match check_github_latest(env!("CARGO_PKG_VERSION")) {
            Ok(i) => i,
            Err(e) => {
                eprintln!("UPDATE_E2E_ERR: {e}");
                return Some(2);
            }
        };
        if !info.has_update {
            eprintln!("UPDATE_E2E_ERR: no newer version");
            return Some(3);
        }
        let Ok(current_exe) = env::current_exe() else {
            return Some(4);
        };
        let staged = current_exe.with_extension("update.part");
        if let Err(e) = download_and_verify_update(&info, &staged) {
            eprintln!("UPDATE_E2E_ERR: {e}");
            return Some(5);
        }
        if let Err(e) = apply_self_update_atomic(&staged, &current_exe) {
            eprintln!("UPDATE_E2E_ERR: {e}");
            return Some(6);
        }
        if Command::new(&current_exe)
            .arg("--updated-from")
            .arg(env!("CARGO_PKG_VERSION"))
            .spawn()
            .is_err()
        {
            rollback_self_update(&current_exe);
            return Some(7);
        }
        return Some(0);
    }

    None
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut start_minimized = false;
    let mut self_test = false;
    let mut self_test_out: Option<PathBuf> = None;
    let mut updated_from: Option<String> = None;
    let mut test_update_now = false;

    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "--autostart" => start_minimized = true,
            "--self-test" => self_test = true,
            "--test-update-now" => test_update_now = true,
            "--updated-from" => {
                if let Some(v) = args.get(i + 1) {
                    updated_from = Some(v.clone());
                    i += 1;
                }
            }
            "--self-test-out" => {
                if let Some(p) = args.get(i + 1) {
                    self_test_out = Some(PathBuf::from(p));
                    i += 1;
                }
            }
            "--user-root" => {
                if let Some(p) = args.get(i + 1) {
                    env::set_var("RIME_CONFIG_USER_ROOT", p);
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }

    if self_test || test_update_now {
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }

    if let Some(exit_code) = run_headless_update_e2e(updated_from.as_deref(), test_update_now) {
        std::process::exit(exit_code);
    }

    let _ = cleanup_old_executable_on_startup(updated_from.is_some());

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let aumid = to_wide("RimeConfigTool.Desktop");
        let _ = SetCurrentProcessExplicitAppUserModelID(PCWSTR(aumid.as_ptr()));
    }

    let instance = if self_test {
        None
    } else {
        match SingleInstance::acquire() {
            Ok(guard) => Some(guard),
            Err(()) => return,
        }
    };

    let code = run_app(
        start_minimized,
        self_test,
        self_test_out,
        updated_from,
        instance,
    );
    std::process::exit(code);
}
