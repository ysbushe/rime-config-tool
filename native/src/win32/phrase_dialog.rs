use std::sync::Once;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    FillRect, GetMonitorInfoW, MonitorFromPoint, HBRUSH, HDC, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    DRAWITEMSTRUCT, HIMAGELIST, LVCFMT_LEFT, LVCF_FMT, LVCF_TEXT, LVCF_WIDTH, LVCOLUMNW,
    LVIF_TEXT, LVITEMW, LVM_DELETEALLITEMS, LVM_INSERTCOLUMNW, LVM_INSERTITEMW, LVM_SETBKCOLOR,
    LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETIMAGELIST, LVM_SETITEMTEXTW, LVM_SETTEXTBKCOLOR,
    LVM_SETTEXTCOLOR, LVSIL_SMALL, LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT, LVS_REPORT,
    TTTOOLINFOW, TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_UPDATETIPTEXTW,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetCursorPos,
    GetMessageW, GetWindowLongPtrW, GetWindowRect, IsWindowVisible, LoadCursorW, MessageBoxW,
    RegisterClassExW, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow,
    SystemParametersInfoW, TranslateMessage, CREATESTRUCTW, GWLP_USERDATA, HMENU, IDC_ARROW,
    MB_ICONWARNING, MB_OK, MSG, SPI_GETWORKAREA, SW_HIDE, SW_SHOW, WM_CLOSE, WM_COMMAND, WM_CREATE,
    WM_CTLCOLORBTN, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DESTROY, WM_DRAWITEM, WM_ERASEBKGND,
    WNDCLASSEXW, WS_BORDER, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_EX_CLIENTEDGE,
    WS_EX_DLGMODALFRAME, WS_EX_TOPMOST, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

use crate::core::dict_index::DictIndex;
use crate::core::phrase_repo::{
    build_code_suggestions, text_to_pinyin_code, CodeSuggestion, Phrase,
};

use super::theme::ThemeResources;
use super::{
    apply_ctl_colors, create_row_height_imagelist, destroy_imagelist, draw_primary_button,
    get_window_text, load_app_icon, set_edit_placeholder, set_ux_theme, set_window_text, to_wide,
};

const ID_ED_TEXT: usize = 301;
const ID_ED_CODE: usize = 302;
const ID_ED_WEIGHT: usize = 303;
const ID_CB_GROUP: usize = 304;
const ID_BTN_TOP: usize = 305;
const ID_BTN_UP: usize = 306;
const ID_BTN_DEF: usize = 307;
const ID_BTN_DOWN: usize = 308;
const ID_LV_SIM: usize = 310;
const ID_BTN_OK: usize = 311;
const ID_BTN_CANCEL: usize = 312;
const ID_BTN_SUG_0: usize = 313;
const ID_BTN_SUG_3: usize = 316;
const ID_ED_EXTRA_CODE: usize = 317;
const ID_BTN_ADD_EXTRA: usize = 318;
const ID_BTN_DEL_EXTRA: usize = 319;
const ID_LB_EXTRA_CODES: usize = 320;
const ID_LBL_SIM_TITLE: usize = 321;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhraseDialogMode {
    Add,
    Edit,
}

pub struct PhraseDialogInput<'a> {
    pub mode: PhraseDialogMode,
    pub initial_text: String,
    pub initial_code: String,
    pub initial_weight: i32,
    pub initial_group: String,
    pub existing_groups: Vec<String>,
    pub all_phrases: Vec<Phrase>,
    pub dict_index: Option<&'a DictIndex>,
    pub theme_name: String,
}

#[derive(Debug, Clone)]
pub struct PhraseDialogOutput {
    pub text: String,
    pub entries: Vec<(String, i32)>,
    pub removed_codes: Vec<String>,
    pub group: String,
}

struct DialogState<'a> {
    input: PhraseDialogInput<'a>,
    theme: ThemeResources,
    dpi: u32,
    code_edited_manually: bool,
    updating_fields: bool,
    suggestions: Vec<CodeSuggestion>,
    extra_entries: Vec<(String, i32)>,
    initial_other_codes: Vec<String>,
    preview_code_override: Option<String>,
    accepted: Option<PhraseDialogOutput>,
    closed: bool,
    hwnd: HWND,
    hwnd_tooltip: HWND,
    sim_himl: HIMAGELIST,
    ed_text: HWND,
    ed_code: HWND,
    ed_weight: HWND,
    cb_group: HWND,
    sug_btns: [HWND; 4],
    ed_extra_code: HWND,
    lb_extra_codes: HWND,
    lbl_sim_title: HWND,
    lv_sim: HWND,
}

impl<'a> DialogState<'a> {
    fn s(&self, px: i32) -> i32 {
        (px * self.dpi as i32 + 48) / 96
    }
}

static REG_ONCE: Once = Once::new();

pub fn show_phrase_dialog(parent: HWND, input: PhraseDialogInput<'_>) -> Option<PhraseDialogOutput> {
    let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let cls_w = to_wide("RimeConfigPhraseDialogV2");
    REG_ONCE.call_once(|| {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(dlg_proc),
            hInstance: HINSTANCE(hinst.0),
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
            hIcon: load_app_icon(32),
            hIconSm: load_app_icon(16),
            hbrBackground: HBRUSH::default(),
            lpszClassName: PCWSTR(cls_w.as_ptr()),
            ..Default::default()
        };
        unsafe {
            RegisterClassExW(&wc);
        }
    });

    let standalone = parent.is_invalid() || unsafe { !IsWindowVisible(parent).as_bool() };
    let dpi = if standalone {
        96u32
    } else {
        unsafe { GetDpiForWindow(parent).max(96) }
    };
    let scale = |v: i32| (v * dpi as i32 + 48) / 96;
    let theme = ThemeResources::new(&input.theme_name, dpi);
    let title_str = match input.mode {
        PhraseDialogMode::Add => "采集与多编码调序",
        PhraseDialogMode::Edit => "编辑词条与多编码调序",
    };
    let title_w = to_wide(title_str);

    let w = scale(700);
    let h = scale(670);
    let (x, y) = if standalone {
        let mut work = RECT::default();
        let mut pt = POINT::default();
        let mut got_mon = false;
        unsafe {
            if GetCursorPos(&mut pt).is_ok() {
                let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                    work = mi.rcWork;
                    got_mon = true;
                }
            }
            if !got_mon {
                let _ = SystemParametersInfoW(
                    SPI_GETWORKAREA,
                    0,
                    Some((&mut work as *mut RECT).cast()),
                    Default::default(),
                );
            }
        }
        (
            work.left + ((work.right - work.left) - w) / 2,
            work.top + ((work.bottom - work.top) - h) / 2,
        )
    } else {
        let mut prc = RECT::default();
        unsafe {
            let _ = GetWindowRect(parent, &mut prc);
        }
        (
            prc.left + ((prc.right - prc.left) - w) / 2,
            prc.top + ((prc.bottom - prc.top) - h) / 2,
        )
    };

    let code_edited = !input.initial_code.is_empty();
    let mut initial_other = Vec::new();
    let mut extra_entries = Vec::new();
    if !input.initial_text.is_empty() {
        for p in &input.all_phrases {
            if p.text == input.initial_text && p.code != input.initial_code {
                initial_other.push(p.code.clone());
                extra_entries.push((p.code.clone(), p.weight));
            }
        }
    }

    let mut state = Box::new(DialogState {
        input,
        theme,
        dpi,
        code_edited_manually: code_edited,
        updating_fields: false,
        suggestions: Vec::new(),
        extra_entries,
        initial_other_codes: initial_other,
        preview_code_override: None,
        accepted: None,
        closed: false,
        hwnd: HWND::default(),
        hwnd_tooltip: HWND::default(),
        sim_himl: HIMAGELIST::default(),
        ed_text: HWND::default(),
        ed_code: HWND::default(),
        ed_weight: HWND::default(),
        cb_group: HWND::default(),
        sug_btns: [HWND::default(); 4],
        ed_extra_code: HWND::default(),
        lb_extra_codes: HWND::default(),
        lbl_sim_title: HWND::default(),
        lv_sim: HWND::default(),
    });

    let state_ptr: *mut DialogState<'_> = &mut *state;
    let ex_style = if standalone {
        WS_EX_DLGMODALFRAME | WS_EX_TOPMOST
    } else {
        WS_EX_DLGMODALFRAME
    };
    let owner = if standalone { HWND::default() } else { parent };
    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            PCWSTR(cls_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
            x,
            y,
            w,
            h,
            owner,
            HMENU::default(),
            HINSTANCE(hinst.0),
            Some(state_ptr.cast()),
        )
    }
    .unwrap_or_default();

    if hwnd.is_invalid() {
        return None;
    }

    unsafe {
        if !standalone {
            let _ = EnableWindow(parent, false);
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(state.ed_text);

        let mut msg = MSG::default();
        while !state.closed && GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == 0x0100 {
                let vk = msg.wParam.0 as u32;
                if vk == 0x1B {
                    let _ = DestroyWindow(hwnd);
                    continue;
                }
                if vk == 0x0D {
                    let focus = windows::Win32::UI::Input::KeyboardAndMouse::GetFocus();
                    if focus == state.ed_extra_code {
                        add_extra_code_from_input(&mut state);
                        continue;
                    }
                    try_accept(&mut state);
                    if state.closed {
                        continue;
                    }
                }
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if !standalone {
            let _ = EnableWindow(parent, true);
            let _ = SetForegroundWindow(parent);
        }
    }

    state.accepted
}

unsafe extern "system" fn dlg_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        let ptr = cs.lpCreateParams as *mut DialogState<'_>;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
        let state = &mut *ptr;
        state.hwnd = hwnd;
        state.theme.apply_titlebar(hwnd);
        build_controls(hwnd, state);
        refresh_extra_listbox(state);
        refresh_suggestions(state);
        refresh_sim(state);
        return LRESULT(0);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DialogState<'_>;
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
        WM_DRAWITEM => {
            let dis = &*(lparam.0 as *const DRAWITEMSTRUCT);
            if dis.CtlID as usize == ID_BTN_OK {
                draw_primary_button(dis, "确定保存", &state.theme);
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | 0x0136 => apply_ctl_colors(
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
                ID_ED_TEXT if code == 0x0300 && !state.updating_fields => {
                    if !state.code_edited_manually {
                        let txt = get_window_text(state.ed_text);
                        let py = text_to_pinyin_code(txt.trim());
                        state.updating_fields = true;
                        set_window_text(state.ed_code, &py);
                        state.updating_fields = false;
                    }
                    state.preview_code_override = None;
                    refresh_suggestions(state);
                    refresh_sim(state);
                }
                ID_ED_CODE if code == 0x0300 && !state.updating_fields => {
                    state.code_edited_manually = true;
                    state.preview_code_override = None;
                    refresh_sim(state);
                }
                ID_ED_WEIGHT if code == 0x0300 && !state.updating_fields => {
                    refresh_sim(state);
                }
                ID_BTN_SUG_0..=ID_BTN_SUG_3 => {
                    let idx = id - ID_BTN_SUG_0;
                    apply_suggestion(state, idx);
                }
                ID_BTN_ADD_EXTRA => add_extra_code_from_input(state),
                ID_BTN_DEL_EXTRA => remove_selected_extra_code(state),
                ID_LB_EXTRA_CODES if code == 1 => {
                    let sel = SendMessageW(state.lb_extra_codes, 0x0188, WPARAM(0), LPARAM(0)).0 as isize;
                    if sel >= 0 && (sel as usize) < state.extra_entries.len() {
                        state.preview_code_override =
                            Some(state.extra_entries[sel as usize].0.clone());
                        refresh_sim(state);
                    }
                }
                ID_BTN_TOP => adjust_weight(state, 100, false),
                ID_BTN_UP => adjust_weight(state, 10, true),
                ID_BTN_DEF => adjust_weight(state, 1, false),
                ID_BTN_DOWN => adjust_weight(state, -10, true),
                ID_BTN_OK => try_accept(state),
                ID_BTN_CANCEL => {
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
            destroy_imagelist(state.sim_himl);
            state.sim_himl = HIMAGELIST::default();
            state.closed = true;
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn build_controls(hwnd: HWND, state: &mut DialogState<'_>) {
    let st = to_wide("STATIC");
    let ed = to_wide("EDIT");
    let bt = to_wide("BUTTON");
    let cb = to_wide("COMBOBOX");
    let lb = to_wide("LISTBOX");
    let lv = to_wide("SysListView32");
    let tt = to_wide("tooltips_class32");
    let ux = if state.theme.palette.is_dark {
        Some("DarkMode_Explorer")
    } else {
        Some("Explorer")
    };

    state.hwnd_tooltip = CreateWindowExW(
        WS_EX_TOPMOST,
        PCWSTR(tt.as_ptr()),
        PCWSTR::null(),
        WS_POPUP,
        0,
        0,
        0,
        0,
        hwnd,
        HMENU::default(),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();

    let mut crc = RECT::default();
    let _ = GetClientRect(hwnd, &mut crc);
    let cw = (crc.right - crc.left).max(state.s(640));
    let ch = (crc.bottom - crc.top).max(state.s(580));
    let pad = state.s(18);
    let lbl_w = state.s(84);
    let field_x = pad + lbl_w + state.s(6);
    let field_w = cw - field_x - pad;

    let mk_label = |text: &str, x: i32, y: i32, w: i32, h: i32, id: usize| {
        let tw = to_wide(text);
        let h_ctrl = CreateWindowExW(
            Default::default(),
            PCWSTR(st.as_ptr()),
            PCWSTR(tw.as_ptr()),
            WS_CHILD | WS_VISIBLE,
            x,
            y,
            w,
            h,
            hwnd,
            HMENU(id as _),
            HINSTANCE::default(),
            None,
        )
        .unwrap_or_default();
        SendMessageW(
            h_ctrl,
            0x0030,
            WPARAM(state.theme.font_ui.0 as usize),
            LPARAM(1),
        );
        h_ctrl
    };

    let y1 = state.s(16);
    mk_label("词条文本：", pad, y1 + state.s(4), lbl_w, state.s(22), 0);
    state.ed_text = CreateWindowExW(
        WS_EX_CLIENTEDGE,
        PCWSTR(ed.as_ptr()),
        PCWSTR::null(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        field_x,
        y1,
        field_w,
        state.s(28),
        hwnd,
        HMENU(ID_ED_TEXT as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();
    set_window_text(state.ed_text, &state.input.initial_text);
    set_edit_placeholder(state.ed_text, "输入中文词组或英文缩写...");

    let y2 = y1 + state.s(36);
    mk_label("主用编码：", pad, y2 + state.s(4), lbl_w, state.s(22), 0);
    state.ed_code = CreateWindowExW(
        WS_EX_CLIENTEDGE,
        PCWSTR(ed.as_ptr()),
        PCWSTR::null(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        field_x,
        y2,
        field_w,
        state.s(28),
        hwnd,
        HMENU(ID_ED_CODE as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();
    let init_code = if state.input.initial_code.is_empty() && !state.input.initial_text.is_empty() {
        text_to_pinyin_code(&state.input.initial_text)
    } else {
        state.input.initial_code.clone()
    };
    set_window_text(state.ed_code, &init_code);
    set_edit_placeholder(state.ed_code, "自动生成或手动修改编码");

    // 推荐编码：2x2 宽网格左对齐（适配长词组）
    let y_sug = y2 + state.s(36);
    mk_label("推荐编码：", pad, y_sug + state.s(4), lbl_w, state.s(22), 0);
    let sug_w = ((field_w - state.s(8)) / 2).max(state.s(180));
    let sug_h = state.s(26);
    for i in 0..4 {
        let row = (i / 2) as i32;
        let col = (i % 2) as i32;
        let bx = field_x + (sug_w + state.s(8)) * col;
        let by = y_sug + (sug_h + state.s(6)) * row;
        // BS_LEFT = 0x0100
        let btn = CreateWindowExW(
            Default::default(),
            PCWSTR(bt.as_ptr()),
            PCWSTR::null(),
            WS_CHILD | WS_TABSTOP | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x0100),
            bx,
            by,
            sug_w,
            sug_h,
            hwnd,
            HMENU((ID_BTN_SUG_0 + i) as _),
            HINSTANCE::default(),
            None,
        )
        .unwrap_or_default();
        SendMessageW(btn, 0x0030, WPARAM(state.theme.font_ui.0 as usize), LPARAM(1));
        set_ux_theme(btn, ux, None);
        if !state.hwnd_tooltip.is_invalid() {
            let ti = TTTOOLINFOW {
                cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
                uFlags: TTF_IDISHWND | TTF_SUBCLASS,
                hwnd,
                uId: btn.0 as usize,
                ..Default::default()
            };
            SendMessageW(
                state.hwnd_tooltip,
                TTM_ADDTOOLW,
                WPARAM(0),
                LPARAM((&ti as *const TTTOOLINFOW) as isize),
            );
        }
        state.sug_btns[i] = btn;
    }

    let y3 = y_sug + sug_h * 2 + state.s(14);
    mk_label("候选权重：", pad, y3 + state.s(4), lbl_w, state.s(22), 0);
    let wt_w = state.s(92);
    state.ed_weight = CreateWindowExW(
        WS_EX_CLIENTEDGE,
        PCWSTR(ed.as_ptr()),
        PCWSTR::null(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        field_x,
        y3,
        wt_w,
        state.s(28),
        hwnd,
        HMENU(ID_ED_WEIGHT as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();
    set_window_text(state.ed_weight, &state.input.initial_weight.to_string());

    let mut bx = field_x + wt_w + state.s(10);
    let bw = ((cw - pad - bx - state.s(18)) / 4).max(state.s(76));
    for (label, id) in [
        ("置顶(100)", ID_BTN_TOP),
        ("上移+10", ID_BTN_UP),
        ("默认(1)", ID_BTN_DEF),
        ("下移-10", ID_BTN_DOWN),
    ] {
        let lw = to_wide(label);
        let btn = CreateWindowExW(
            Default::default(),
            PCWSTR(bt.as_ptr()),
            PCWSTR(lw.as_ptr()),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            bx,
            y3,
            bw,
            state.s(28),
            hwnd,
            HMENU(id as _),
            HINSTANCE::default(),
            None,
        )
        .unwrap_or_default();
        SendMessageW(btn, 0x0030, WPARAM(state.theme.font_ui.0 as usize), LPARAM(1));
        set_ux_theme(btn, ux, None);
        bx += bw + state.s(6);
    }

    let y4 = y3 + state.s(36);
    mk_label("所属分组：", pad, y4 + state.s(4), lbl_w, state.s(22), 0);
    state.cb_group = CreateWindowExW(
        Default::default(),
        PCWSTR(cb.as_ptr()),
        PCWSTR::null(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x0002),
        field_x,
        y4,
        state.s(240),
        state.s(180),
        hwnd,
        HMENU(ID_CB_GROUP as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();
    let ungrouped_w = to_wide("未分组");
    SendMessageW(state.cb_group, 0x0143, WPARAM(0), LPARAM(ungrouped_w.as_ptr() as isize));
    for g in &state.input.existing_groups {
        let gw = to_wide(g);
        SendMessageW(state.cb_group, 0x0143, WPARAM(0), LPARAM(gw.as_ptr() as isize));
    }
    set_window_text(
        state.cb_group,
        if state.input.initial_group.is_empty() {
            "未分组"
        } else {
            &state.input.initial_group
        },
    );

    // 多组编码区
    let y5 = y4 + state.s(36);
    mk_label("附加编码：", pad, y5 + state.s(4), lbl_w, state.s(22), 0);
    let extra_ed_w = state.s(240);
    state.ed_extra_code = CreateWindowExW(
        WS_EX_CLIENTEDGE,
        PCWSTR(ed.as_ptr()),
        PCWSTR::null(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        field_x,
        y5,
        extra_ed_w,
        state.s(28),
        hwnd,
        HMENU(ID_ED_EXTRA_CODE as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();
    set_edit_placeholder(state.ed_extra_code, "输入额外编码，回车快速添加");

    let add_w = to_wide("+ 新增编码");
    let btn_add_extra = CreateWindowExW(
        Default::default(),
        PCWSTR(bt.as_ptr()),
        PCWSTR(add_w.as_ptr()),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        field_x + extra_ed_w + state.s(8),
        y5,
        state.s(100),
        state.s(28),
        hwnd,
        HMENU(ID_BTN_ADD_EXTRA as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();

    let del_w = to_wide("移除选中");
    let btn_del_extra = CreateWindowExW(
        Default::default(),
        PCWSTR(bt.as_ptr()),
        PCWSTR(del_w.as_ptr()),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        field_x + extra_ed_w + state.s(116),
        y5,
        state.s(92),
        state.s(28),
        hwnd,
        HMENU(ID_BTN_DEL_EXTRA as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();

    let y_lb_lbl = y5 + state.s(32);
    mk_label(
        "已设定的同词附加编码（点击可预览排序）：",
        field_x,
        y_lb_lbl,
        field_w,
        state.s(20),
        0,
    );
    let y_lb = y_lb_lbl + state.s(22);
    let lb_h = state.s(64);
    state.lb_extra_codes = CreateWindowExW(
        Default::default(),
        PCWSTR(lb.as_ptr()),
        PCWSTR::null(),
        WS_CHILD
            | WS_VISIBLE
            | WS_BORDER
            | WS_VSCROLL
            | WS_TABSTOP
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x0001),
        field_x,
        y_lb,
        field_w,
        lb_h,
        hwnd,
        HMENU(ID_LB_EXTRA_CODES as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();

    let y6 = y_lb + lb_h + state.s(10);
    state.lbl_sim_title = mk_label(
        "同编码候选模拟排序：",
        pad,
        y6,
        cw - pad * 2,
        state.s(22),
        ID_LBL_SIM_TITLE,
    );

    let lv_y = y6 + state.s(24);
    let btn_h = state.s(32);
    let btn_y = ch - pad - btn_h;
    let lv_h = (btn_y - lv_y - state.s(10)).max(state.s(125));
    let lv_w = cw - pad * 2;
    state.lv_sim = CreateWindowExW(
        WS_EX_CLIENTEDGE,
        PCWSTR(lv.as_ptr()),
        PCWSTR::null(),
        WS_CHILD
            | WS_VISIBLE
            | WS_BORDER
            | WS_VSCROLL
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(LVS_REPORT),
        pad,
        lv_y,
        lv_w,
        lv_h,
        hwnd,
        HMENU(ID_LV_SIM as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();
    let ex = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER;
    SendMessageW(
        state.lv_sim,
        LVM_SETEXTENDEDLISTVIEWSTYLE,
        WPARAM(ex as usize),
        LPARAM(ex as isize),
    );
    state.sim_himl = create_row_height_imagelist(state.s(26));
    SendMessageW(
        state.lv_sim,
        LVM_SETIMAGELIST,
        WPARAM(LVSIL_SMALL as usize),
        LPARAM(state.sim_himl.0),
    );
    SendMessageW(
        state.lv_sim,
        LVM_SETBKCOLOR,
        WPARAM(0),
        LPARAM(state.theme.palette.surface_bg.0 as isize),
    );
    SendMessageW(
        state.lv_sim,
        LVM_SETTEXTBKCOLOR,
        WPARAM(0),
        LPARAM(state.theme.palette.surface_bg.0 as isize),
    );
    SendMessageW(
        state.lv_sim,
        LVM_SETTEXTCOLOR,
        WPARAM(0),
        LPARAM(state.theme.palette.text_primary.0 as isize),
    );

    let c0 = state.s(54);
    let c1 = state.s(190);
    let c2 = state.s(170);
    let c3 = state.s(76);
    let c4 = (lv_w - c0 - c1 - c2 - c3 - state.s(22)).max(state.s(90));
    for (idx, (col, col_w)) in [
        ("位次", c0),
        ("候选词", c1),
        ("编码", c2),
        ("权重", c3),
        ("来源", c4),
    ]
    .iter()
    .enumerate()
    {
        let mut cw_buf = to_wide(col);
        let col_def = LVCOLUMNW {
            mask: LVCF_FMT | LVCF_WIDTH | LVCF_TEXT,
            fmt: LVCFMT_LEFT,
            cx: *col_w,
            pszText: PWSTR(cw_buf.as_mut_ptr()),
            ..Default::default()
        };
        SendMessageW(
            state.lv_sim,
            LVM_INSERTCOLUMNW,
            WPARAM(idx),
            LPARAM((&col_def as *const LVCOLUMNW) as isize),
        );
    }

    let ok_w_px = state.s(112);
    let cancel_w_px = state.s(96);
    let ok_w = to_wide("确定保存");
    // BS_OWNERDRAW = 0x000B
    let btn_ok = CreateWindowExW(
        Default::default(),
        PCWSTR(bt.as_ptr()),
        PCWSTR(ok_w.as_ptr()),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x000B),
        cw - pad - cancel_w_px - state.s(10) - ok_w_px,
        btn_y,
        ok_w_px,
        btn_h,
        hwnd,
        HMENU(ID_BTN_OK as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();

    let cancel_w = to_wide("取消");
    let btn_cancel = CreateWindowExW(
        Default::default(),
        PCWSTR(bt.as_ptr()),
        PCWSTR(cancel_w.as_ptr()),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        cw - pad - cancel_w_px,
        btn_y,
        cancel_w_px,
        btn_h,
        hwnd,
        HMENU(ID_BTN_CANCEL as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();

    for h in [
        state.ed_text,
        state.ed_code,
        state.ed_weight,
        state.cb_group,
        state.ed_extra_code,
        btn_add_extra,
        btn_del_extra,
        state.lb_extra_codes,
        state.lv_sim,
        btn_ok,
        btn_cancel,
    ] {
        SendMessageW(h, 0x0030, WPARAM(state.theme.font_ui.0 as usize), LPARAM(1));
        set_ux_theme(h, ux, None);
    }
}

fn short_tag(label: &str) -> &str {
    match label {
        "全拼" => "全拼",
        "严格简拼" => "简拼",
        "紧凑简拼" => "紧凑",
        "混剪简拼" => "混剪",
        "英文小写" => "小写",
        "英文大写" => "大写",
        "原样保留" => "原样",
        _ => label,
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

unsafe fn refresh_suggestions(state: &mut DialogState<'_>) {
    let text = get_window_text(state.ed_text);
    state.suggestions = build_code_suggestions(&text);
    for i in 0..4 {
        let btn = state.sug_btns[i];
        if let Some(sug) = state.suggestions.get(i) {
            let preview = truncate_chars(&sug.code, 22);
            set_window_text(btn, &format!(" [{}] {}", short_tag(sug.label), preview));
            if !state.hwnd_tooltip.is_invalid() {
                let mut tip_w = to_wide(&format!("{}：{}", sug.label, sug.code));
                let ti = TTTOOLINFOW {
                    cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
                    hwnd: state.hwnd,
                    uId: btn.0 as usize,
                    lpszText: PWSTR(tip_w.as_mut_ptr()),
                    ..Default::default()
                };
                SendMessageW(
                    state.hwnd_tooltip,
                    TTM_UPDATETIPTEXTW,
                    WPARAM(0),
                    LPARAM((&ti as *const TTTOOLINFOW) as isize),
                );
            }
            let _ = ShowWindow(btn, SW_SHOW);
        } else {
            let _ = ShowWindow(btn, SW_HIDE);
        }
    }
}

unsafe fn apply_suggestion(state: &mut DialogState<'_>, idx: usize) {
    let Some(sug) = state.suggestions.get(idx).cloned() else {
        return;
    };
    let main_code = get_window_text(state.ed_code).trim().to_string();
    let weight = get_window_text(state.ed_weight)
        .trim()
        .parse::<i32>()
        .unwrap_or(1)
        .max(0);
    if main_code.is_empty() {
        state.updating_fields = true;
        set_window_text(state.ed_code, &sug.code);
        state.updating_fields = false;
        state.code_edited_manually = true;
        state.preview_code_override = None;
    } else if main_code != sug.code {
        add_extra_code(state, sug.code.clone(), weight);
        state.preview_code_override = Some(sug.code);
    }
    refresh_sim(state);
}

unsafe fn add_extra_code_from_input(state: &mut DialogState<'_>) {
    let code = get_window_text(state.ed_extra_code).trim().to_string();
    if code.is_empty() {
        return;
    }
    let weight = get_window_text(state.ed_weight)
        .trim()
        .parse::<i32>()
        .unwrap_or(1)
        .max(0);
    add_extra_code(state, code.clone(), weight);
    set_window_text(state.ed_extra_code, "");
    state.preview_code_override = Some(code);
    refresh_sim(state);
}

unsafe fn add_extra_code(state: &mut DialogState<'_>, code: String, weight: i32) {
    let main_code = get_window_text(state.ed_code).trim().to_string();
    if code == main_code {
        return;
    }
    if let Some(existing) = state.extra_entries.iter_mut().find(|(c, _)| c == &code) {
        existing.1 = weight;
    } else {
        state.extra_entries.push((code, weight));
    }
    refresh_extra_listbox(state);
}

unsafe fn remove_selected_extra_code(state: &mut DialogState<'_>) {
    let sel = SendMessageW(state.lb_extra_codes, 0x0188, WPARAM(0), LPARAM(0)).0 as isize;
    if sel >= 0 && (sel as usize) < state.extra_entries.len() {
        state.extra_entries.remove(sel as usize);
        state.preview_code_override = None;
        refresh_extra_listbox(state);
        refresh_sim(state);
    }
}

unsafe fn refresh_extra_listbox(state: &DialogState<'_>) {
    SendMessageW(state.lb_extra_codes, 0x0184, WPARAM(0), LPARAM(0));
    for (c, w) in &state.extra_entries {
        let label = to_wide(&format!("{c}  (权重 {w})"));
        SendMessageW(
            state.lb_extra_codes,
            0x0180,
            WPARAM(0),
            LPARAM(label.as_ptr() as isize),
        );
    }
}

unsafe fn adjust_weight(state: &mut DialogState<'_>, value: i32, delta: bool) {
    let cur = get_window_text(state.ed_weight)
        .trim()
        .parse::<i32>()
        .unwrap_or(1);
    let next = if delta { (cur + value).max(0) } else { value.max(0) };
    state.updating_fields = true;
    set_window_text(state.ed_weight, &next.to_string());
    state.updating_fields = false;
    refresh_sim(state);
}

unsafe fn refresh_sim(state: &mut DialogState<'_>) {
    let text = get_window_text(state.ed_text).trim().to_string();
    let main_code = get_window_text(state.ed_code).trim().to_string();
    let preview_code = state
        .preview_code_override
        .clone()
        .unwrap_or_else(|| main_code.clone());
    let weight = get_window_text(state.ed_weight)
        .trim()
        .parse::<i32>()
        .unwrap_or(1)
        .max(0);

    let sim_title = if preview_code.is_empty() {
        "同编码候选模拟排序：".to_string()
    } else {
        format!("同编码候选模拟排序（当前预览编码：{preview_code}）：")
    };
    set_window_text(state.lbl_sim_title, &sim_title);

    SendMessageW(state.lv_sim, LVM_DELETEALLITEMS, WPARAM(0), LPARAM(0));
    if preview_code.is_empty() {
        return;
    }

    let mut preview_phrases = state.input.all_phrases.clone();
    if !text.is_empty() {
        let mut draft_codes = vec![(main_code.clone(), weight)];
        for (ec, ew) in &state.extra_entries {
            draft_codes.push((ec.clone(), *ew));
        }
        for (dc, dw) in draft_codes {
            if dc.is_empty() {
                continue;
            }
            if let Some(existing) = preview_phrases
                .iter_mut()
                .find(|p| p.text == text && p.code == dc)
            {
                existing.weight = dw;
            } else {
                preview_phrases.push(Phrase {
                    text: text.clone(),
                    code: dc,
                    weight: dw,
                    is_conflict: false,
                });
            }
        }
    }

    let candidates = if let Some(idx) = state.input.dict_index {
        idx.simulate_candidates(&preview_code, &preview_phrases, 8)
    } else {
        let mut only_custom: Vec<_> = preview_phrases
            .iter()
            .filter(|p| p.code == preview_code)
            .map(|p| crate::core::dict_index::DictCandidate {
                text: p.text.clone(),
                code: p.code.clone(),
                weight: p.weight as i64,
                source: "个人词库".into(),
            })
            .collect();
        only_custom.sort_by(|a, b| b.weight.cmp(&a.weight));
        only_custom.truncate(8);
        only_custom
    };

    for (row, cand) in candidates.iter().enumerate() {
        let mut rank_w = to_wide(&format!("#{}", row + 1));
        let item = LVITEMW {
            mask: LVIF_TEXT,
            iItem: row as i32,
            iSubItem: 0,
            pszText: PWSTR(rank_w.as_mut_ptr()),
            ..Default::default()
        };
        SendMessageW(
            state.lv_sim,
            LVM_INSERTITEMW,
            WPARAM(0),
            LPARAM((&item as *const LVITEMW) as isize),
        );

        let w_str = cand.weight.to_string();
        for (col, val) in [
            (1, cand.text.as_str()),
            (2, cand.code.as_str()),
            (3, w_str.as_str()),
            (4, cand.source.as_str()),
        ] {
            let mut val_w = to_wide(val);
            let sub = LVITEMW {
                mask: LVIF_TEXT,
                iItem: row as i32,
                iSubItem: col,
                pszText: PWSTR(val_w.as_mut_ptr()),
                ..Default::default()
            };
            SendMessageW(
                state.lv_sim,
                LVM_SETITEMTEXTW,
                WPARAM(row),
                LPARAM((&sub as *const LVITEMW) as isize),
            );
        }
    }
}

unsafe fn try_accept(state: &mut DialogState<'_>) {
    let text = get_window_text(state.ed_text).trim().to_string();
    let main_code = get_window_text(state.ed_code).trim().to_string();
    let weight_raw = get_window_text(state.ed_weight).trim().to_string();
    let group = get_window_text(state.cb_group).trim().to_string();

    if text.is_empty() || main_code.is_empty() {
        let msg = to_wide("文本和主用编码均不能为空。");
        let cap = to_wide("提示");
        MessageBoxW(state.hwnd, PCWSTR(msg.as_ptr()), PCWSTR(cap.as_ptr()), MB_OK | MB_ICONWARNING);
        return;
    }
    let Ok(weight) = weight_raw.parse::<i32>() else {
        let msg = to_wide("权重必须是非负整数。");
        let cap = to_wide("提示");
        MessageBoxW(state.hwnd, PCWSTR(msg.as_ptr()), PCWSTR(cap.as_ptr()), MB_OK | MB_ICONWARNING);
        return;
    };
    if weight < 0 {
        let msg = to_wide("权重不能为负数。");
        let cap = to_wide("提示");
        MessageBoxW(state.hwnd, PCWSTR(msg.as_ptr()), PCWSTR(cap.as_ptr()), MB_OK | MB_ICONWARNING);
        return;
    }

    let mut entries = vec![(main_code.clone(), weight)];
    for (c, w) in &state.extra_entries {
        if !c.is_empty() && !entries.iter().any(|(ec, _)| ec == c) {
            entries.push((c.clone(), *w));
        }
    }
    if entries
        .iter()
        .any(|(c, _)| text.contains('\t') || text.contains('\n') || c.contains('\t') || c.contains('\n'))
    {
        let msg = to_wide("文本或编码不能包含 Tab 制表符或换行符。");
        let cap = to_wide("提示");
        MessageBoxW(state.hwnd, PCWSTR(msg.as_ptr()), PCWSTR(cap.as_ptr()), MB_OK | MB_ICONWARNING);
        return;
    }

    let removed_codes: Vec<String> = state
        .initial_other_codes
        .iter()
        .filter(|old| !entries.iter().any(|(c, _)| c == *old))
        .cloned()
        .collect();

    state.accepted = Some(PhraseDialogOutput {
        text,
        entries,
        removed_codes,
        group: if group.is_empty() {
            "未分组".into()
        } else {
            group
        },
    });
    state.closed = true;
    let _ = DestroyWindow(state.hwnd);
}
