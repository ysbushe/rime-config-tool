use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForMultipleObjects, EVENT_MODIFY_STATE,
    INFINITE,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use super::to_wide;

pub const WM_APP_WAKE_WINDOW: u32 = WM_APP + 1;
const MUTEX_NAME: &str = "Local\\RimeConfigNative_Mutex_v2";
const EVENT_NAME: &str = "Local\\RimeConfigNative_Wake_v2";

pub struct SingleInstance {
    mutex: HANDLE,
    wake_event: HANDLE,
    stop_event: HANDLE,
    stopped: Arc<AtomicBool>,
}

unsafe impl Send for SingleInstance {}

impl SingleInstance {
    pub fn acquire() -> Result<Self, ()> {
        let mutex_w = to_wide(MUTEX_NAME);
        let mutex = unsafe { CreateMutexW(None, false, PCWSTR(mutex_w.as_ptr())) }.map_err(|_| ())?;
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe {
                let _ = CloseHandle(mutex);
            }
            let event_w = to_wide(EVENT_NAME);
            if let Ok(ev) = unsafe { OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(event_w.as_ptr())) } {
                unsafe {
                    let _ = SetEvent(ev);
                    let _ = CloseHandle(ev);
                }
            }
            return Err(());
        }

        let event_w = to_wide(EVENT_NAME);
        let wake_event =
            unsafe { CreateEventW(None, false, false, PCWSTR(event_w.as_ptr())) }.map_err(|_| ())?;
        let stop_event = unsafe { CreateEventW(None, true, false, None) }.map_err(|_| ())?;
        Ok(Self {
            mutex,
            wake_event,
            stop_event,
            stopped: Arc::new(AtomicBool::new(false)),
        })
    }

    /// 零轮询后台监听：仅在另一个实例触发 Wake Event 时才向窗口投递 WM_APP_WAKE_WINDOW。
    pub fn start_wake_listener(&self, target_hwnd: HWND) {
        let wake_raw = self.wake_event.0 as usize;
        let stop_raw = self.stop_event.0 as usize;
        let hwnd_raw = target_hwnd.0 as usize;
        let stopped = Arc::clone(&self.stopped);

        thread::Builder::new()
            .name("single-instance-wake".into())
            .spawn(move || {
                let handles = [HANDLE(wake_raw as _), HANDLE(stop_raw as _)];
                while !stopped.load(Ordering::Acquire) {
                    let wait = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
                    if wait.0 == 0 {
                        unsafe {
                            let _ = PostMessageW(
                                HWND(hwnd_raw as _),
                                WM_APP_WAKE_WINDOW,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    } else {
                        break;
                    }
                }
            })
            .ok();
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        unsafe {
            let _ = SetEvent(self.stop_event);
            let _ = CloseHandle(self.stop_event);
            let _ = CloseHandle(self.wake_event);
            let _ = CloseHandle(self.mutex);
        }
    }
}
