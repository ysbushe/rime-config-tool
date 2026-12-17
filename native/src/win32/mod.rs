pub mod app_window;
pub mod clipboard;
pub mod command_palette;
pub mod diagnostics_dialog;
pub mod hotkey;
pub mod pages;
pub mod phrase_dialog;
pub mod single_instance;
pub mod theme;
pub mod toast;

use std::path::PathBuf;
use std::sync::Once;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    DrawTextW, FillRect, SelectObject, SetBkColor, SetBkMode, SetTextColor, DT_CENTER,
    DT_SINGLELINE, DT_VCENTER, HBRUSH, HDC, TRANSPARENT,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::{
    EmptyWorkingSet, GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST,
    OPENFILENAMEW,
};
use windows::Win32::UI::Controls::{
    ImageList_Create, ImageList_Destroy, SetWindowTheme, DRAWITEMSTRUCT, HIMAGELIST, ILC_COLOR32,
    ODS_DISABLED, ODS_SELECTED,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::Shell::{
    BROWSEINFOW, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, SHBrowseForFolderW,
    SHGetPathFromIDListW, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetWindowLongPtrW, GetWindowRect, GetWindowTextW, LoadCursorW, LoadIconW, LoadImageW,
    RegisterClassExW, SendMessageW,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowTextW, ShowWindow, TranslateMessage,
    CREATESTRUCTW, GWLP_USERDATA, HICON, HMENU, IDC_ARROW, IDI_APPLICATION, IMAGE_ICON,
    LR_DEFAULTCOLOR, LR_SHARED, MSG, SW_SHOW, SW_SHOWNORMAL, WM_CLOSE,
    WM_COMMAND, WM_CREATE, WM_CTLCOLORBTN, WM_CTLCOLORSTATIC, WM_DESTROY, WM_ERASEBKGND,
    WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME,
    WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

use theme::ThemeResources;

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn set_window_text(hwnd: HWND, text: &str) {
    let w = to_wide(text);
    unsafe {
        let _ = SetWindowTextW(hwnd, PCWSTR(w.as_ptr()));
    }
}

pub fn get_window_text(hwnd: HWND) -> String {
    let mut buf = [0u16; 4096];
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..len])
}

pub fn set_edit_placeholder(hwnd: HWND, placeholder: &str) {
    let w = to_wide(placeholder);
    unsafe {
        SendMessageW(hwnd, 0x1501, WPARAM(1), LPARAM(w.as_ptr() as isize)); // EM_SETCUEBANNER
    }
}

pub fn create_row_height_imagelist(height_px: i32) -> HIMAGELIST {
    unsafe { ImageList_Create(1, height_px.max(20), ILC_COLOR32, 1, 0) }
}

pub fn destroy_imagelist(himl: HIMAGELIST) {
    if !himl.is_invalid() {
        unsafe {
            let _ = ImageList_Destroy(himl);
        }
    }
}

pub unsafe fn draw_primary_button(dis: &DRAWITEMSTRUCT, text: &str, theme: &ThemeResources) {
    let disabled = (dis.itemState.0 & ODS_DISABLED.0) != 0;
    let pressed = (dis.itemState.0 & ODS_SELECTED.0) != 0;
    let brush = if disabled {
        theme.brush_disabled
    } else if pressed {
        theme.brush_accent_pressed
    } else {
        theme.brush_accent
    };
    let _ = FillRect(dis.hDC, &dis.rcItem, brush);

    let fg = if disabled {
        theme.palette.text_secondary
    } else {
        COLORREF(0x00FF_FFFF)
    };
    let old_font = SelectObject(dis.hDC, theme.font_ui_bold);
    SetBkMode(dis.hDC, TRANSPARENT);
    SetTextColor(dis.hDC, fg);
    let mut tw = to_wide(text);
    let len = tw.len().saturating_sub(1);
    let mut rc = dis.rcItem;
    DrawTextW(
        dis.hDC,
        &mut tw[..len],
        &mut rc,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
    SelectObject(dis.hDC, old_font);
}

pub fn load_app_icon(size_px: i32) -> HICON {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        if let Ok(h) = LoadImageW(
            HINSTANCE(hinst.0),
            PCWSTR(1usize as *const u16),
            IMAGE_ICON,
            size_px,
            size_px,
            LR_DEFAULTCOLOR | LR_SHARED,
        ) {
            if !h.is_invalid() {
                return HICON(h.0);
            }
        }
        LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
    }
}

pub fn trim_working_set() {
    unsafe {
        let _ = EmptyWorkingSet(GetCurrentProcess());
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct MemorySnapshot {
    pub working_set_mb: f64,
    pub private_mb: f64,
}

pub fn process_memory_mb() -> MemorySnapshot {
    let mut pmc = PROCESS_MEMORY_COUNTERS_EX::default();
    pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    let ok = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&mut pmc as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
            pmc.cb,
        )
    };
    if ok.is_ok() {
        const MB: f64 = 1024.0 * 1024.0;
        MemorySnapshot {
            working_set_mb: pmc.WorkingSetSize as f64 / MB,
            private_mb: pmc.PrivateUsage as f64 / MB,
        }
    } else {
        MemorySnapshot::default()
    }
}

pub fn apply_ctl_colors(wparam: WPARAM, fg: COLORREF, bg: COLORREF, brush: HBRUSH) -> LRESULT {
    let hdc = HDC(wparam.0 as _);
    unsafe {
        let _ = SetTextColor(hdc, fg);
        let _ = SetBkColor(hdc, bg);
    }
    LRESULT(brush.0 as isize)
}

pub fn open_file_dialog(owner: HWND, title: &str, filter_pairs: &[(&str, &str)]) -> Option<PathBuf> {
    let mut filter_w = Vec::<u16>::new();
    for (desc, pat) in filter_pairs {
        filter_w.extend(desc.encode_utf16());
        filter_w.push(0);
        filter_w.extend(pat.encode_utf16());
        filter_w.push(0);
    }
    filter_w.push(0);
    let title_w = to_wide(title);
    let mut file_buf = vec![0u16; 1024];
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter_w.as_ptr()),
        lpstrFile: PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        lpstrTitle: PCWSTR(title_w.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    if unsafe { GetOpenFileNameW(&mut ofn) }.as_bool() {
        let len = file_buf.iter().position(|&c| c == 0).unwrap_or(0);
        if len > 0 {
            return Some(PathBuf::from(String::from_utf16_lossy(&file_buf[..len])));
        }
    }
    None
}

pub fn save_file_dialog(
    owner: HWND,
    title: &str,
    default_name: &str,
    filter_pairs: &[(&str, &str)],
) -> Option<PathBuf> {
    let mut filter_w = Vec::<u16>::new();
    for (desc, pat) in filter_pairs {
        filter_w.extend(desc.encode_utf16());
        filter_w.push(0);
        filter_w.extend(pat.encode_utf16());
        filter_w.push(0);
    }
    filter_w.push(0);
    let title_w = to_wide(title);
    let mut file_buf = vec![0u16; 1024];
    let def_w: Vec<u16> = default_name.encode_utf16().collect();
    let copy_n = def_w.len().min(file_buf.len() - 1);
    file_buf[..copy_n].copy_from_slice(&def_w[..copy_n]);

    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter_w.as_ptr()),
        lpstrFile: PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        lpstrTitle: PCWSTR(title_w.as_ptr()),
        Flags: OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    if unsafe { GetSaveFileNameW(&mut ofn) }.as_bool() {
        let len = file_buf.iter().position(|&c| c == 0).unwrap_or(0);
        if len > 0 {
            return Some(PathBuf::from(String::from_utf16_lossy(&file_buf[..len])));
        }
    }
    None
}

pub fn browse_folder_dialog(owner: HWND, title: &str) -> Option<PathBuf> {
    let title_w = to_wide(title);
    let bi = BROWSEINFOW {
        hwndOwner: owner,
        lpszTitle: PCWSTR(title_w.as_ptr()),
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
        ..Default::default()
    };
    let pidl = unsafe { SHBrowseForFolderW(&bi) };
    if pidl.is_null() {
        return None;
    }
    let mut path_buf = [0u16; 260];
    let ok = unsafe { SHGetPathFromIDListW(pidl, &mut path_buf) }.as_bool();
    unsafe {
        CoTaskMemFree(Some(pidl.cast()));
    }
    if ok {
        let len = path_buf.iter().position(|&c| c == 0).unwrap_or(0);
        if len > 0 {
            return Some(PathBuf::from(String::from_utf16_lossy(&path_buf[..len])));
        }
    }
    None
}

pub fn open_in_shell(target: &str) {
    let op = to_wide("open");
    let tgt = to_wide(target);
    unsafe {
        let _ = ShellExecuteW(
            HWND::default(),
            PCWSTR(op.as_ptr()),
            PCWSTR(tgt.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

pub fn set_ux_theme(hwnd: HWND, app_name: Option<&str>, id_list: Option<&str>) {
    let app_w = app_name.map(to_wide);
    let id_w = id_list.map(to_wide);
    let p_app = app_w
        .as_ref()
        .map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr()));
    let p_id = id_w
        .as_ref()
        .map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr()));
    unsafe {
        let _ = SetWindowTheme(hwnd, p_app, p_id);
    }
}

struct PromptState {
    prompt: String,
    initial: String,
    theme: ThemeResources,
    ed: HWND,
    accepted: Option<String>,
    closed: bool,
}

static PROMPT_REG: Once = Once::new();

pub fn prompt_text_input(
    parent: HWND,
    title: &str,
    prompt: &str,
    initial: &str,
    theme_name: &str,
) -> Option<String> {
    let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let cls_w = to_wide("RimeConfigPromptV2");
    PROMPT_REG.call_once(|| {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(prompt_proc),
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
    let s = |v: i32| (v * dpi as i32 + 48) / 96;
    let theme = ThemeResources::new(theme_name, dpi);
    let title_w = to_wide(title);
    let mut prc = RECT::default();
    unsafe {
        let _ = GetWindowRect(parent, &mut prc);
    }
    let w = s(400);
    let h = s(170);
    let x = prc.left + ((prc.right - prc.left) - w) / 2;
    let y = prc.top + ((prc.bottom - prc.top) - h) / 2;

    let mut st = Box::new(PromptState {
        prompt: prompt.to_string(),
        initial: initial.to_string(),
        theme,
        ed: HWND::default(),
        accepted: None,
        closed: false,
    });
    let ptr: *mut PromptState = &mut *st;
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
        return None;
    }
    unsafe {
        let _ = EnableWindow(parent, false);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetFocus(st.ed);
        let mut msg = MSG::default();
        while !st.closed && GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == 0x0100 {
                let vk = msg.wParam.0 as u32;
                if vk == 0x1B {
                    st.closed = true;
                    let _ = DestroyWindow(hwnd);
                    continue;
                }
                if vk == 0x0D {
                    let val = get_window_text(st.ed).trim().to_string();
                    if !val.is_empty() {
                        st.accepted = Some(val);
                    }
                    st.closed = true;
                    let _ = DestroyWindow(hwnd);
                    continue;
                }
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = EnableWindow(parent, true);
        let _ = SetForegroundWindow(parent);
    }
    st.accepted
}

unsafe extern "system" fn prompt_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        let ptr = cs.lpCreateParams as *mut PromptState;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
        let st = &mut *ptr;
        st.theme.apply_titlebar(hwnd);
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        let s = |v: i32| (v * dpi + 48) / 96;
        let mut crc = RECT::default();
        let _ = GetClientRect(hwnd, &mut crc);
        let cw = (crc.right - crc.left).max(s(360));
        let pad = s(16);

        let cls_st = to_wide("STATIC");
        let cls_ed = to_wide("EDIT");
        let cls_bt = to_wide("BUTTON");
        let pw = to_wide(&st.prompt);
        let lbl = CreateWindowExW(
            Default::default(),
            PCWSTR(cls_st.as_ptr()),
            PCWSTR(pw.as_ptr()),
            WS_CHILD | WS_VISIBLE,
            pad,
            s(14),
            cw - pad * 2,
            s(20),
            hwnd,
            HMENU::default(),
            HINSTANCE::default(),
            None,
        )
        .unwrap_or_default();
        st.ed = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            PCWSTR(cls_ed.as_ptr()),
            PCWSTR::null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            pad,
            s(40),
            cw - pad * 2,
            s(28),
            hwnd,
            HMENU(1 as _),
            HINSTANCE::default(),
            None,
        )
        .unwrap_or_default();
        set_window_text(st.ed, &st.initial);
        let ok_w = to_wide("确定");
        let btn_ok = CreateWindowExW(
            Default::default(),
            PCWSTR(cls_bt.as_ptr()),
            PCWSTR(ok_w.as_ptr()),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x0001),
            cw - pad - s(180),
            s(82),
            s(84),
            s(28),
            hwnd,
            HMENU(2 as _),
            HINSTANCE::default(),
            None,
        )
        .unwrap_or_default();
        let can_w = to_wide("取消");
        let btn_can = CreateWindowExW(
            Default::default(),
            PCWSTR(cls_bt.as_ptr()),
            PCWSTR(can_w.as_ptr()),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            cw - pad - s(88),
            s(82),
            s(88),
            s(28),
            hwnd,
            HMENU(3 as _),
            HINSTANCE::default(),
            None,
        )
        .unwrap_or_default();
        let ux = if st.theme.palette.is_dark {
            Some("DarkMode_Explorer")
        } else {
            Some("Explorer")
        };
        for h in [lbl, st.ed, btn_ok, btn_can] {
            SendMessageW(h, 0x0030, WPARAM(st.theme.font_ui.0 as usize), LPARAM(1));
            set_ux_theme(h, ux, None);
        }
        return LRESULT(0);
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PromptState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;
    match msg {
        WM_ERASEBKGND => {
            let hdc = HDC(wparam.0 as _);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let _ = FillRect(hdc, &rc, st.theme.brush_app);
            LRESULT(1)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | 0x0136 => apply_ctl_colors(
            wparam,
            st.theme.palette.text_primary,
            st.theme.palette.app_bg,
            st.theme.brush_app,
        ),
        0x0133 => apply_ctl_colors(
            wparam,
            st.theme.palette.text_primary,
            st.theme.palette.surface_bg,
            st.theme.brush_surface,
        ),
        WM_COMMAND => {
            match (wparam.0 & 0xFFFF) as usize {
                2 => {
                    let val = get_window_text(st.ed).trim().to_string();
                    if !val.is_empty() {
                        st.accepted = Some(val);
                    }
                    st.closed = true;
                    let _ = DestroyWindow(hwnd);
                }
                3 => {
                    st.closed = true;
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            st.closed = true;
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            st.closed = true;
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
