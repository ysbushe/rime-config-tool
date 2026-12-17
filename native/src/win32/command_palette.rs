use std::sync::Once;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{FillRect, HBRUSH, HDC};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetWindowLongPtrW, GetWindowRect, LoadCursorW, RegisterClassExW, SendMessageW,
    SetForegroundWindow, SetWindowLongPtrW, ShowWindow, TranslateMessage, CREATESTRUCTW,
    GWLP_USERDATA, HMENU, IDC_ARROW, MSG, SW_SHOW, WM_CLOSE, WM_COMMAND, WM_CREATE,
    WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DESTROY, WM_ERASEBKGND, WNDCLASSEXW, WS_BORDER,
    WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME, WS_POPUP,
    WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

use crate::core::dict_index::DictIndex;
use crate::core::phrase_repo::Phrase;

use super::theme::ThemeResources;
use super::{apply_ctl_colors, get_window_text, set_edit_placeholder, set_ux_theme, to_wide};

const ID_ED_QUERY: usize = 401;
const ID_LB_RESULTS: usize = 402;

#[derive(Debug, Clone)]
pub enum PaletteAction {
    SwitchTab(usize),
    NewPhrase(String, String),
    EditPhraseByKey(String),
    SaveAll,
    Deploy,
    RunHealthCheck,
    CycleTheme,
    AutoGroup,
}

struct PaletteRow {
    label: String,
    action: PaletteAction,
}

struct PaletteState<'a> {
    phrases: &'a [Phrase],
    dict_index: Option<&'a DictIndex>,
    theme: ThemeResources,
    rows: Vec<PaletteRow>,
    chosen: Option<PaletteAction>,
    closed: bool,
    hwnd: HWND,
    ed_query: HWND,
    lb_results: HWND,
}

static PALETTE_REG: Once = Once::new();

pub fn show_command_palette(
    parent: HWND,
    phrases: &[Phrase],
    dict_index: Option<&DictIndex>,
    theme_name: &str,
) -> Option<PaletteAction> {
    let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let cls_w = to_wide("RimeConfigCommandPaletteV2");
    PALETTE_REG.call_once(|| {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(palette_proc),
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
    let title_w = to_wide("Ctrl+K 快速直达（查词 / 跳页 / 体检 / 部署）");

    let mut prc = RECT::default();
    unsafe {
        let _ = GetWindowRect(parent, &mut prc);
    }
    let w = scale(640);
    let h = scale(440);
    let x = prc.left + ((prc.right - prc.left) - w) / 2;
    let y = prc.top + scale(80);

    let mut state = Box::new(PaletteState {
        phrases,
        dict_index,
        theme,
        rows: Vec::new(),
        chosen: None,
        closed: false,
        hwnd: HWND::default(),
        ed_query: HWND::default(),
        lb_results: HWND::default(),
    });
    let ptr: *mut PaletteState<'_> = &mut *state;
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
        let _ = SetFocus(state.ed_query);

        let mut msg = MSG::default();
        while !state.closed && GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == 0x0100 {
                let vk = msg.wParam.0 as u32;
                if vk == 0x1B {
                    let _ = DestroyWindow(hwnd);
                    continue;
                }
                if vk == 0x0D {
                    accept_current(&mut state);
                    continue;
                }
                if vk == 0x26 || vk == 0x28 {
                    // Up / Down moves listbox selection while keeping focus in query box
                    let count = SendMessageW(state.lb_results, 0x018B, WPARAM(0), LPARAM(0)).0 as i32; // LB_GETCOUNT
                    if count > 0 {
                        let cur = SendMessageW(state.lb_results, 0x0188, WPARAM(0), LPARAM(0)).0 as i32;
                        let next = if vk == 0x28 {
                            (cur + 1).min(count - 1)
                        } else {
                            (cur - 1).max(0)
                        };
                        SendMessageW(state.lb_results, 0x0186, WPARAM(next as usize), LPARAM(0));
                    }
                    continue;
                }
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = EnableWindow(parent, true);
        let _ = SetForegroundWindow(parent);
    }

    state.chosen
}

unsafe extern "system" fn palette_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        let ptr = cs.lpCreateParams as *mut PaletteState<'_>;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
        let state = &mut *ptr;
        state.hwnd = hwnd;
        state.theme.apply_titlebar(hwnd);

        let ed = to_wide("EDIT");
        let lb = to_wide("LISTBOX");
        let mut crc = RECT::default();
        let _ = GetClientRect(hwnd, &mut crc);
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        let s = |v: i32| (v * dpi + 48) / 96;
        let pad = s(14);
        let cw = (crc.right - crc.left).max(s(560));
        let ch = (crc.bottom - crc.top).max(s(360));
        let ed_h = s(30);
        state.ed_query = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            PCWSTR(ed.as_ptr()),
            PCWSTR::null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            pad,
            pad,
            cw - pad * 2,
            ed_h,
            hwnd,
            HMENU(ID_ED_QUERY as _),
            HINSTANCE::default(),
            None,
        )
        .unwrap_or_default();

        state.lb_results = CreateWindowExW(
            Default::default(),
            PCWSTR(lb.as_ptr()),
            PCWSTR::null(),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_VSCROLL
                | WS_TABSTOP
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x0001),
            pad,
            pad + ed_h + s(8),
            cw - pad * 2,
            ch - pad * 2 - ed_h - s(8),
            hwnd,
            HMENU(ID_LB_RESULTS as _),
            HINSTANCE::default(),
            None,
        )
        .unwrap_or_default();

        let ux = if state.theme.palette.is_dark {
            Some("DarkMode_Explorer")
        } else {
            Some("Explorer")
        };
        set_ux_theme(state.ed_query, ux, None);
        set_ux_theme(state.lb_results, ux, None);
        set_edit_placeholder(state.ed_query, "输入命令、个人词条或系统词典拼音...");

        SendMessageW(
            state.ed_query,
            0x0030,
            WPARAM(state.theme.font_ui.0 as usize),
            LPARAM(1),
        );
        SendMessageW(
            state.lb_results,
            0x0030,
            WPARAM(state.theme.font_ui.0 as usize),
            LPARAM(1),
        );
        rebuild_rows(state, "");
        return LRESULT(0);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PaletteState<'_>;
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
        WM_CTLCOLORSTATIC | 0x0136 => apply_ctl_colors(
            wparam,
            state.theme.palette.text_primary,
            state.theme.palette.app_bg,
            state.theme.brush_app,
        ),
        0x0133 | WM_CTLCOLORLISTBOX => apply_ctl_colors(
            wparam,
            state.theme.palette.text_primary,
            state.theme.palette.surface_bg,
            state.theme.brush_surface,
        ),
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as usize;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            match id {
                ID_ED_QUERY if code == 0x0300 => {
                    let q = get_window_text(state.ed_query);
                    rebuild_rows(state, &q);
                }
                ID_LB_RESULTS if code == 2 => {
                    // LBN_DBLCLK
                    accept_current(state);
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

unsafe fn rebuild_rows(state: &mut PaletteState<'_>, query: &str) {
    let q = query.trim();
    let q_low = q.to_lowercase();
    state.rows.clear();

    let builtin = [
        ("命令：新增词条 / 快速调序 (Ctrl+N)", PaletteAction::NewPhrase(String::new(), String::new())),
        ("命令：保存当前词库并备份 (Ctrl+S)", PaletteAction::SaveAll),
        ("命令：立即重新部署小狼毫", PaletteAction::Deploy),
        ("命令：运行输入环境体检（首字英文/双退格检查）", PaletteAction::RunHealthCheck),
        ("命令：对未分组词条执行自动分组", PaletteAction::AutoGroup),
        ("命令：切换界面主题（浅色 / 深色 / 墨韵）", PaletteAction::CycleTheme),
        ("页面：跳转到 [词库工作台]", PaletteAction::SwitchTab(0)),
        ("页面：跳转到 [词典中心]", PaletteAction::SwitchTab(1)),
        ("页面：跳转到 [词库维护]", PaletteAction::SwitchTab(2)),
        ("页面：跳转到 [输入习惯]", PaletteAction::SwitchTab(3)),
        ("页面：跳转到 [符号管理]", PaletteAction::SwitchTab(4)),
        ("页面：跳转到 [设置]", PaletteAction::SwitchTab(5)),
    ];

    for (label, act) in builtin {
        if q_low.is_empty() || label.to_lowercase().contains(&q_low) {
            state.rows.push(PaletteRow {
                label: label.to_string(),
                action: act,
            });
        }
    }

    if !q.is_empty() {
        let mut custom_hits = 0usize;
        for p in state.phrases {
            if p.text.to_lowercase().contains(&q_low) || p.code.to_lowercase().contains(&q_low) {
                state.rows.push(PaletteRow {
                    label: format!("[个人词库] {}  ({})  权重 {}", p.text, p.code, p.weight),
                    action: PaletteAction::EditPhraseByKey(p.key()),
                });
                custom_hits += 1;
                if custom_hits >= 12 {
                    break;
                }
            }
        }

        if let Some(idx) = state.dict_index {
            if let Ok(cands) = idx.lookup(q, 10) {
                for c in cands {
                    state.rows.push(PaletteRow {
                        label: format!(
                            "[系统词典] {}  ({})  权重 {}  [回车置顶/调序]",
                            c.text, c.code, c.weight
                        ),
                        action: PaletteAction::NewPhrase(c.text, c.code.replace(' ', "")),
                    });
                }
            }
        }
    }

    SendMessageW(state.lb_results, 0x0184, WPARAM(0), LPARAM(0)); // LB_RESETCONTENT
    for row in &state.rows {
        let w = to_wide(&row.label);
        SendMessageW(
            state.lb_results,
            0x0180,
            WPARAM(0),
            LPARAM(w.as_ptr() as isize),
        );
    }
    if !state.rows.is_empty() {
        SendMessageW(state.lb_results, 0x0186, WPARAM(0), LPARAM(0));
    }
}

unsafe fn accept_current(state: &mut PaletteState<'_>) {
    let sel = SendMessageW(state.lb_results, 0x0188, WPARAM(0), LPARAM(0)).0 as isize;
    if sel >= 0 && (sel as usize) < state.rows.len() {
        state.chosen = Some(state.rows[sel as usize].action.clone());
        state.closed = true;
        let _ = DestroyWindow(state.hwnd);
    }
}
