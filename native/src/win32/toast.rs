use std::sync::atomic::{AtomicIsize, Ordering};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint,
    FillRect, Rectangle, SelectObject, SetBkMode, SetTextColor, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX,
    DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, FF_SWISS, HFONT, OUT_DEFAULT_PRECIS, PAINTSTRUCT,
    PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_INFO, NIIF_LARGE_ICON, NIIF_NOSOUND, NIIF_USER, NIIF_WARNING,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DrawIconEx, GetClientRect, GetWindowLongPtrW,
    KillTimer, LoadCursorW, RegisterClassExW, SetTimer, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, SystemParametersInfoW, CREATESTRUCTW, DI_NORMAL, GWLP_USERDATA, HMENU, HWND_TOPMOST,
    IDC_HAND, SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE,
    WM_CREATE, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_PAINT, WM_TIMER, WNDCLASSEXW,
    WS_CLIPSIBLINGS, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::{load_app_icon, to_wide};

const TIMER_HIDE_ID: usize = 1;
static TOAST_HWND: AtomicIsize = AtomicIsize::new(0);

struct ToastState {
    title: String,
    body: String,
    is_error: bool,
    dark_mode: bool,
    font_title: HFONT,
    font_body: HFONT,
}

fn copy_utf16_bounded(dst: &mut [u16], text: &str) {
    dst.fill(0);
    if dst.len() <= 1 {
        return;
    }
    let max_units = dst.len() - 1;
    let mut i = 0usize;
    for unit in text.encode_utf16() {
        if i >= max_units {
            break;
        }
        dst[i] = unit;
        i += 1;
    }
}

pub unsafe fn show_tray_balloon(hwnd: HWND, title: &str, body: &str, is_error: bool) {
    let icon = load_app_icon(32);
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_INFO,
        dwInfoFlags: if is_error {
            NIIF_WARNING | NIIF_NOSOUND
        } else {
            NIIF_USER | NIIF_LARGE_ICON | NIIF_NOSOUND
        },
        hBalloonIcon: icon,
        ..Default::default()
    };
    copy_utf16_bounded(&mut nid.szInfoTitle, title);
    copy_utf16_bounded(&mut nid.szInfo, body);
    let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
}

unsafe fn ensure_toast_window() -> HWND {
    let existing = TOAST_HWND.load(Ordering::Acquire);
    if existing != 0 {
        return HWND(existing as _);
    }

    let hinst = GetModuleHandleW(None).unwrap_or_default();
    let cls = to_wide("RimeConfigNativeToastV2");
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(toast_wnd_proc),
        hInstance: HINSTANCE(hinst.0),
        hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(),
        lpszClassName: PCWSTR(cls.as_ptr()),
        ..Default::default()
    };
    let _ = RegisterClassExW(&wc);

    let dpi_dummy = 96i32;
    let face = to_wide("Microsoft YaHei");
    let font_title = CreateFontW(
        -(14 * dpi_dummy / 96),
        0,
        0,
        0,
        700,
        0,
        0,
        0,
        DEFAULT_CHARSET.0 as u32,
        OUT_DEFAULT_PRECIS.0 as u32,
        CLIP_DEFAULT_PRECIS.0 as u32,
        CLEARTYPE_QUALITY.0 as u32,
        (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
        PCWSTR(face.as_ptr()),
    );
    let font_body = CreateFontW(
        -(13 * dpi_dummy / 96),
        0,
        0,
        0,
        400,
        0,
        0,
        0,
        DEFAULT_CHARSET.0 as u32,
        OUT_DEFAULT_PRECIS.0 as u32,
        CLIP_DEFAULT_PRECIS.0 as u32,
        CLEARTYPE_QUALITY.0 as u32,
        (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
        PCWSTR(face.as_ptr()),
    );

    let state = Box::new(ToastState {
        title: String::new(),
        body: String::new(),
        is_error: false,
        dark_mode: false,
        font_title,
        font_body,
    });
    let state_ptr = Box::into_raw(state);

    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        PCWSTR(cls.as_ptr()),
        PCWSTR::null(),
        WS_POPUP | WS_CLIPSIBLINGS,
        0,
        0,
        340,
        82,
        HWND::default(),
        HMENU::default(),
        HINSTANCE(hinst.0),
        Some(state_ptr.cast()),
    )
    .unwrap_or_default();

    if !hwnd.is_invalid() {
        TOAST_HWND.store(hwnd.0 as isize, Ordering::Release);
    } else {
        drop(Box::from_raw(state_ptr));
    }
    hwnd
}

pub unsafe fn show_corner_toast(title: &str, body: &str, is_error: bool, dark_mode: bool) {
    let hwnd = ensure_toast_window();
    if hwnd.is_invalid() {
        return;
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ToastState;
    if ptr.is_null() {
        return;
    }
    let st = &mut *ptr;
    st.title = title.to_string();
    st.body = body.to_string();
    st.is_error = is_error;
    st.dark_mode = dark_mode;

    let dpi = GetDpiForWindow(hwnd).max(96) as i32;
    let s = |v: i32| v * dpi / 96;
    let width = s(344);
    let height = s(84);

    let mut work = RECT::default();
    let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&mut work as *mut RECT).cast()), Default::default());
    let x = work.right - width - s(16);
    let y = work.bottom - height - s(16);

    let _ = SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        x,
        y,
        width,
        height,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, true);
    let _ = SetTimer(hwnd, TIMER_HIDE_ID, 3800, None);
}

unsafe extern "system" fn toast_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return LRESULT(0);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ToastState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let dpi = GetDpiForWindow(hwnd).max(96) as i32;
            let s = |v: i32| v * dpi / 96;

            let (bg, border, fg_title, fg_body) = if st.dark_mode {
                (
                    COLORREF(0x002B_241E),
                    COLORREF(0x0052_463D),
                    COLORREF(0x00F8_FAFC),
                    COLORREF(0x00CB_D5E1),
                )
            } else {
                (
                    COLORREF(0x00FF_FFFF),
                    COLORREF(0x00E2_D8CF),
                    COLORREF(0x001E_293B),
                    COLORREF(0x0047_5569),
                )
            };
            let accent = if st.is_error {
                COLORREF(0x0026_49DC) // crimson-red BGR
            } else {
                COLORREF(0x00EB_6325) // azure-blue BGR
            };

            let bg_brush = CreateSolidBrush(bg);
            let border_pen = CreatePen(PS_SOLID, 1, border);
            let old_brush = SelectObject(hdc, bg_brush);
            let old_pen = SelectObject(hdc, border_pen);
            let _ = Rectangle(hdc, rc.left, rc.top, rc.right, rc.bottom);
            SelectObject(hdc, old_pen);
            SelectObject(hdc, old_brush);
            let _ = DeleteObject(border_pen);
            let _ = DeleteObject(bg_brush);

            let bar_rc = RECT {
                left: rc.left,
                top: rc.top,
                right: rc.left + s(4),
                bottom: rc.bottom,
            };
            let bar_brush = CreateSolidBrush(accent);
            let _ = FillRect(hdc, &bar_rc, bar_brush);
            let _ = DeleteObject(bar_brush);

            let icon_sz = s(22);
            let icon = load_app_icon(icon_sz);
            let _ = DrawIconEx(
                hdc,
                s(14),
                s(14),
                icon,
                icon_sz,
                icon_sz,
                0,
                None,
                DI_NORMAL,
            );

            SetBkMode(hdc, TRANSPARENT);
            let text_left = s(44);
            let text_right = rc.right - s(12);

            let old_font = SelectObject(hdc, st.font_title);
            SetTextColor(hdc, fg_title);
            let mut title_rc = RECT {
                left: text_left,
                top: s(12),
                right: text_right,
                bottom: s(32),
            };
            let mut tw = to_wide(&st.title);
            let tlen = tw.len().saturating_sub(1);
            DrawTextW(
                hdc,
                &mut tw[..tlen],
                &mut title_rc,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );

            SelectObject(hdc, st.font_body);
            SetTextColor(hdc, fg_body);
            let mut body_rc = RECT {
                left: text_left,
                top: s(34),
                right: text_right,
                bottom: rc.bottom - s(10),
            };
            let mut bw = to_wide(&st.body);
            let blen = bw.len().saturating_sub(1);
            DrawTextW(
                hdc,
                &mut bw[..blen],
                &mut body_rc,
                DT_LEFT | DT_WORDBREAK | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            SelectObject(hdc, old_font);

            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let _ = KillTimer(hwnd, TIMER_HIDE_ID);
            let _ = ShowWindow(hwnd, SW_HIDE);
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_HIDE_ID {
                let _ = KillTimer(hwnd, TIMER_HIDE_ID);
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(hwnd, TIMER_HIDE_ID);
            let _ = DeleteObject(st.font_title);
            let _ = DeleteObject(st.font_body);
            TOAST_HWND.store(0, Ordering::Release);
            drop(Box::from_raw(ptr));
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
