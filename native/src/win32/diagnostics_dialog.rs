use std::sync::Once;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{FillRect, HBRUSH, HDC};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetWindowLongPtrW, GetWindowRect, LoadCursorW, MessageBoxW, RegisterClassExW, SendMessageW,
    SetForegroundWindow, SetWindowLongPtrW, ShowWindow, TranslateMessage, CREATESTRUCTW,
    GWLP_USERDATA, HMENU, IDC_ARROW, MB_ICONINFORMATION, MB_OK, MSG, SW_SHOW, WM_CLOSE,
    WM_COMMAND, WM_CREATE, WM_CTLCOLORBTN, WM_CTLCOLORSTATIC, WM_DESTROY, WM_ERASEBKGND,
    WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME,
    WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

use super::clipboard::write_clipboard_text;
use super::theme::ThemeResources;
use super::{apply_ctl_colors, set_ux_theme, set_window_text, to_wide};

const ID_ED_REPORT: usize = 501;
const ID_ED_IME_TEST: usize = 502;
const ID_BTN_COPY: usize = 503;
const ID_BTN_CLOSE: usize = 504;

struct DiagState {
    report: String,
    theme: ThemeResources,
    closed: bool,
    hwnd: HWND,
    ed_report: HWND,
    ed_ime: HWND,
}

static DIAG_REG: Once = Once::new();

pub fn show_diagnostics_dialog(parent: HWND, report: String, theme_name: &str) {
    let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let cls_w = to_wide("RimeConfigDiagnosticsDialogV2");
    DIAG_REG.call_once(|| {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(diag_proc),
            hInstance: HINSTANCE(hinst.0),
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
            hbrBackground: HBRUSH::default(),
            lpszClassName: PCWSTR(cls_w.as_ptr()),
            ..Default::default()
        };
        unsafe {
            RegisterClassExW(&wc);
        }
    });

    let dpi = unsafe { GetDpiForWindow(parent).max(96) };
    let scale = |v: i32| (v * dpi as i32 + 48) / 96;
    let theme = ThemeResources::new(theme_name, dpi);
    let title_w = to_wide("输入诊断与 IME 实测窗（按需运行）");

    let mut prc = RECT::default();
    unsafe {
        let _ = GetWindowRect(parent, &mut prc);
    }
    let w = scale(640);
    let h = scale(490);
    let x = prc.left + ((prc.right - prc.left) - w) / 2;
    let y = prc.top + ((prc.bottom - prc.top) - h) / 2;

    let mut state = Box::new(DiagState {
        report,
        theme,
        closed: false,
        hwnd: HWND::default(),
        ed_report: HWND::default(),
        ed_ime: HWND::default(),
    });
    let ptr: *mut DiagState = &mut *state;
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            PCWSTR(cls_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
            x,
            y,
            w,
            h,
            parent,
            HMENU::default(),
            HINSTANCE(hinst.0),
            Some(ptr.cast()),
        )
    }
    .unwrap_or_default();
    if hwnd.is_invalid() {
        return;
    }

    unsafe {
        let _ = EnableWindow(parent, false);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetFocus(state.ed_ime);

        let mut msg = MSG::default();
        while !state.closed && GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == 0x0100 && msg.wParam.0 as u32 == 0x1B {
                let _ = DestroyWindow(hwnd);
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = EnableWindow(parent, true);
        let _ = SetForegroundWindow(parent);
    }
}

unsafe extern "system" fn diag_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        let ptr = cs.lpCreateParams as *mut DiagState;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
        let state = &mut *ptr;
        state.hwnd = hwnd;
        state.theme.apply_titlebar(hwnd);

        let st = to_wide("STATIC");
        let ed = to_wide("EDIT");
        let bt = to_wide("BUTTON");
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        let s = |v: i32| (v * dpi + 48) / 96;
        let mut crc = RECT::default();
        let _ = GetClientRect(hwnd, &mut crc);
        let cw = (crc.right - crc.left).max(s(560));
        let ch = (crc.bottom - crc.top).max(s(400));
        let pad = s(16);
        let inner_w = cw - pad * 2;

        let l1 = to_wide("环境与输入体检摘要：");
        let h_l1 = CreateWindowExW(
            Default::default(),
            PCWSTR(st.as_ptr()),
            PCWSTR(l1.as_ptr()),
            WS_CHILD | WS_VISIBLE,
            pad,
            s(14),
            inner_w,
            s(20),
            hwnd,
            HMENU::default(),
            HINSTANCE::default(),
            None,
        )
        .unwrap_or_default();

        // ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL = 0x0004 | 0x0800 | 0x0040
        let rep_h = (ch - s(170)).max(s(160));
        state.ed_report = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            PCWSTR(ed.as_ptr()),
            PCWSTR::null(),
            WS_CHILD
                | WS_VISIBLE
                | WS_VSCROLL
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x0844),
            pad,
            s(38),
            inner_w,
            rep_h,
            hwnd,
            HMENU(ID_ED_REPORT as _),
            HINSTANCE::default(),
            None,
        )
        .unwrap_or_default();
        set_window_text(state.ed_report, &state.report.replace('\n', "\r\n"));

        let y_l2 = s(48) + rep_h;
        let l2 = to_wide("IME 实时打字测试框（切到小狼毫直接打字验证首字中文与退格手感）：");
        let h_l2 = CreateWindowExW(
            Default::default(),
            PCWSTR(st.as_ptr()),
            PCWSTR(l2.as_ptr()),
            WS_CHILD | WS_VISIBLE,
            pad,
            y_l2,
            inner_w,
            s(20),
            hwnd,
            HMENU::default(),
            HINSTANCE::default(),
            None,
        )
        .unwrap_or_default();

        state.ed_ime = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            PCWSTR(ed.as_ptr()),
            PCWSTR::null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            pad,
            y_l2 + s(24),
            inner_w,
            s(32),
            hwnd,
            HMENU(ID_ED_IME_TEST as _),
            HINSTANCE::default(),
            None,
        )
        .unwrap_or_default();

        let btn_y = ch - pad - s(32);
        let copy_w = to_wide("复制诊断报告");
        let btn_copy = CreateWindowExW(
            Default::default(),
            PCWSTR(bt.as_ptr()),
            PCWSTR(copy_w.as_ptr()),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            cw - pad - s(230),
            btn_y,
            s(124),
            s(32),
            hwnd,
            HMENU(ID_BTN_COPY as _),
            HINSTANCE::default(),
            None,
        )
        .unwrap_or_default();

        let close_w = to_wide("关闭");
        let btn_close = CreateWindowExW(
            Default::default(),
            PCWSTR(bt.as_ptr()),
            PCWSTR(close_w.as_ptr()),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            cw - pad - s(96),
            btn_y,
            s(96),
            s(32),
            hwnd,
            HMENU(ID_BTN_CLOSE as _),
            HINSTANCE::default(),
            None,
        )
        .unwrap_or_default();

        let ux = if state.theme.palette.is_dark {
            Some("DarkMode_Explorer")
        } else {
            Some("Explorer")
        };
        for h in [h_l1, h_l2, state.ed_ime, btn_copy, btn_close] {
            SendMessageW(h, 0x0030, WPARAM(state.theme.font_ui.0 as usize), LPARAM(1));
            set_ux_theme(h, ux, None);
        }
        set_ux_theme(state.ed_report, ux, None);
        SendMessageW(
            state.ed_report,
            0x0030,
            WPARAM(state.theme.font_mono.0 as usize),
            LPARAM(1),
        );
        return LRESULT(0);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DiagState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *ptr;

    match msg {
        WM_ERASEBKGND => {
            let hdc = HDC(wparam.0 as _);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let _ = FillRect(hdc, &rc, state.theme.brush_app);
            LRESULT(1)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | 0x0136 => apply_ctl_colors(
            wparam,
            state.theme.palette.text_primary,
            state.theme.palette.app_bg,
            state.theme.brush_app,
        ),
        0x0133 => apply_ctl_colors(
            wparam,
            state.theme.palette.text_primary,
            state.theme.palette.surface_bg,
            state.theme.brush_surface,
        ),
        WM_COMMAND => {
            match (wparam.0 & 0xFFFF) as usize {
                ID_BTN_COPY => {
                    write_clipboard_text(&state.report);
                    let m = to_wide("诊断报告已复制到剪贴板。");
                    let c = to_wide("提示");
                    MessageBoxW(hwnd, PCWSTR(m.as_ptr()), PCWSTR(c.as_ptr()), MB_OK | MB_ICONINFORMATION);
                }
                ID_BTN_CLOSE => {
                    state.closed = true;
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            state.closed = true;
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            state.closed = true;
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
