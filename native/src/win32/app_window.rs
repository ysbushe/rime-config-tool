use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use serde::Serialize;
use serde_json::json;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    GetLastError, ERROR_HOTKEY_ALREADY_REGISTERED, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    DrawTextW, FillRect, InvalidateRect, RedrawWindow, SelectObject, SetBkMode, SetTextColor,
    UpdateWindow, DT_LEFT, DT_SINGLELINE, DT_VCENTER, HBRUSH, HDC, RDW_ALLCHILDREN, RDW_ERASE,
    RDW_FRAME, RDW_INVALIDATE, RDW_UPDATENOW, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    InitCommonControlsEx, DRAWITEMSTRUCT, HIMAGELIST, ICC_LISTVIEW_CLASSES, ICC_STANDARD_CLASSES,
    INITCOMMONCONTROLSEX, LVCFMT_LEFT, LVCF_FMT, LVCF_TEXT, LVCF_WIDTH, LVCOLUMNW, LVIF_TEXT,
    LVNI_SELECTED, LVM_INSERTCOLUMNW, LVM_SETCOLUMNWIDTH, LVM_SETEXTENDEDLISTVIEWSTYLE,
    LVM_SETIMAGELIST, LVM_SETITEMCOUNT, LVSIL_SMALL, LVN_COLUMNCLICK, LVN_GETDISPINFOW,
    LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT, LVS_OWNERDATA, LVS_REPORT, LVS_SHOWSELALWAYS,
    MEASUREITEMSTRUCT, NMHDR, NMLISTVIEW, NMLVDISPINFOW, NM_DBLCLK, NM_RCLICK, ODS_SELECTED,
};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, GetKeyState, RegisterHotKey, SetFocus, UnregisterHotKey,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetClientRect, GetCursorPos, GetMessageW, GetWindowLongPtrW, KillTimer,
    MessageBoxW, MoveWindow, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SendMessageW, SetForegroundWindow, SetTimer, SetWindowLongPtrW,
    ShowWindow, TrackPopupMenu, TranslateMessage, CREATESTRUCTW, CW_USEDEFAULT, GWLP_USERDATA,
    HMENU, ICON_BIG, ICON_SMALL, IDCANCEL, IDYES, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK,
    MB_YESNO, MB_YESNOCANCEL, MF_POPUP, MF_STRING, MSG, SM_CXSMICON, SW_HIDE, SW_RESTORE,
    SW_SHOW, TPM_BOTTOMALIGN, TPM_LEFTALIGN, WM_APP, WM_CLOSE, WM_COMMAND, WM_CREATE,
    WM_CTLCOLORBTN, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DESTROY, WM_DRAWITEM, WM_ERASEBKGND,
    WM_GETMINMAXINFO, WM_HOTKEY, WM_MEASUREITEM, WM_NOTIFY, WM_RBUTTONUP, WM_SETICON, WM_SIZE,
    WM_TIMER, WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN, WS_EX_CLIENTEDGE, WS_OVERLAPPEDWINDOW,
    WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

use crate::core::autostart::set_autostart_enabled;
use crate::core::backup::BackupService;
use crate::core::deploy::{detect_deployer_path, run_deploy};
use crate::core::dict_index::{BuildStats, DictIndex};
use crate::core::group_repo::GroupRepo;
use crate::core::maintenance::{
    cleanup_legacy_index_caches, deduplicate_phrases, export_phrases_to_file,
    import_phrases_from_file,
};
use crate::core::patch::{
    apply_health_fix, input_environment_health_check, read_input_habits, save_input_habits,
};
use crate::core::paths::{detect_rime_dir, indexes_dir, user_config_dir};
use crate::core::phrase_repo::{Phrase, PhraseRepo};
use crate::core::scheme::resolve_active_scheme;
use crate::core::settings::Settings;
use crate::core::symbols::SymbolsRepo;
use crate::core::update::{
    apply_self_update_atomic, check_github_latest, download_and_verify_update,
    rollback_self_update, UpdateCheckResult,
};

use super::clipboard::capture_selected_text;
use super::command_palette::{show_command_palette, PaletteAction};
use super::diagnostics_dialog::show_diagnostics_dialog;
use super::hotkey::{check_hotkey_conflict, format_hotkey_from_vk, parse_hotkey};
use super::pages::*;
use super::phrase_dialog::{show_phrase_dialog, PhraseDialogInput, PhraseDialogMode};
use super::single_instance::{SingleInstance, WM_APP_WAKE_WINDOW};
use super::theme::ThemeResources;
use super::toast::{show_corner_toast, show_tray_balloon};
use super::{
    apply_ctl_colors, browse_folder_dialog, create_row_height_imagelist, destroy_imagelist,
    draw_primary_button, get_window_text, load_app_icon, open_file_dialog, open_in_shell,
    process_memory_mb, prompt_text_input, save_file_dialog, set_edit_placeholder, set_ux_theme,
    set_window_text, to_wide, trim_working_set,
};

const ID_NAV_LIST: usize = 101;
const ID_SEARCH_EDIT: usize = 102;
const ID_PHRASE_LIST: usize = 103;
const ID_BTN_DEPLOY: usize = 104;
const ID_STATUS_LABEL: usize = 105;
const ID_TITLE_LABEL: usize = 106;
const ID_CB_GROUP_FILTER: usize = 107;
const ID_BTN_ADD: usize = 108;
const ID_BTN_EDIT: usize = 109;
const ID_BTN_DELETE: usize = 110;
const ID_BTN_AUTOGROUP: usize = 111;
const ID_BTN_SAVE: usize = 112;
const ID_BTN_UNDO: usize = 113;
const ID_BTN_PALETTE: usize = 114;
const ID_BANNER_TEXT: usize = 115;
const ID_BANNER_DEPLOY: usize = 116;
const ID_BTN_GROUP_MENU: usize = 117;
const ID_STATUS_RIGHT_LABEL: usize = 118;

const ID_TRAY_SHOW: usize = 2001;
const ID_TRAY_DEPLOY: usize = 2002;
const ID_TRAY_EXIT: usize = 2003;

const ID_CTX_EDIT: usize = 2101;
const ID_CTX_PIN_TOP: usize = 2102;
const ID_CTX_DELETE: usize = 2103;
const ID_CTX_ADD: usize = 2104;
const ID_GRP_NEW: usize = 2111;
const ID_GRP_RENAME: usize = 2112;
const ID_GRP_DELETE: usize = 2113;
const ID_CTX_MOVE_BASE: usize = 2200;

const WM_TRAY_ICON: u32 = WM_APP + 2;
const WM_APP_DEPLOY_DONE: u32 = WM_APP + 3;
const WM_APP_INDEX_DONE: u32 = WM_APP + 4;
const WM_APP_UPDATE_DONE: u32 = WM_APP + 5;
const WM_APP_UPDATE_APPLY_DONE: u32 = WM_APP + 6;
const TIMER_TRAY_TRIM: usize = 1;
const HOTKEY_ID: i32 = 1;

const NAV_ITEMS: &[&str] = &[
    "词库工作台",
    "词典中心",
    "词库维护",
    "输入习惯",
    "符号管理",
    "设置",
];

#[derive(Debug, Serialize)]
pub struct SelfTestMetrics {
    pub version: &'static str,
    pub cold_start_ms: f64,
    pub phrase_count: usize,
    pub dict_entry_count: usize,
    pub avg_lookup_ms: f64,
    pub pages_verified: usize,
    pub active_private_mb: f64,
    pub active_working_set_mb: f64,
    pub tray_trimmed_working_set_mb: f64,
}

struct AppState {
    settings: Settings,
    rime_dir: PathBuf,
    scheme_id: String,
    scheme_label: String,
    phrase_filename: String,
    symbols_filename: String,
    backup_prefix: String,
    scheme_writable: bool,
    scheme_reason: String,
    phrase_repo: PhraseRepo,
    groups: GroupRepo,
    symbols_repo: SymbolsRepo,
    dict_index: Option<DictIndex>,
    undo_stack: Vec<Vec<Phrase>>,
    dirty: bool,
    pending_deploy: bool,
    active_group: String,
    sort_col: Option<usize>,
    sort_asc: bool,
    filtered_indices: Vec<usize>,
    theme: ThemeResources,
    active_tab: usize,
    search_query: String,
    deploy_running: bool,
    deploy_result: Arc<Mutex<Option<(bool, String)>>>,
    index_running: bool,
    index_result: Arc<Mutex<Option<Result<BuildStats, String>>>>,
    update_running: bool,
    update_result: Arc<Mutex<Option<Result<UpdateCheckResult, String>>>>,
    update_apply_result: Arc<Mutex<Option<Result<(PathBuf, String), String>>>>,
    self_test: bool,
    single_instance: Option<SingleInstance>,
    taskbar_created_msg: u32,
    hwnd: HWND,
    hwnd_nav: HWND,
    hwnd_title: HWND,
    hwnd_search: HWND,
    hwnd_deploy: HWND,
    hwnd_group_filter: HWND,
    hwnd_btn_group: HWND,
    hwnd_btn_add: HWND,
    hwnd_btn_edit: HWND,
    hwnd_btn_del: HWND,
    hwnd_btn_autogroup: HWND,
    hwnd_btn_save: HWND,
    hwnd_btn_undo: HWND,
    hwnd_btn_palette: HWND,
    hwnd_banner_text: HWND,
    hwnd_banner_deploy: HWND,
    hwnd_list: HWND,
    hwnd_status: HWND,
    hwnd_status_right: HWND,
    list_himl: HIMAGELIST,
    pages: Option<PagesHost>,
    tray_added: bool,
    hotkey_registered: bool,
    hotkey_paused_for_edit: bool,
    capture_dialog_open: bool,
    registered_hotkey_canonical: Option<String>,
    hotkey_status_text: String,
    list_cell_buf: Vec<u16>,
    status_text: String,
}

impl AppState {
    fn load_initial() -> Self {
        let settings = Settings::load();
        let mut s = Self {
            settings,
            rime_dir: PathBuf::new(),
            scheme_id: String::new(),
            scheme_label: "未选择方案".into(),
            phrase_filename: "custom_phrase.txt".into(),
            symbols_filename: "symbols_v.yaml".into(),
            backup_prefix: "default".into(),
            scheme_writable: false,
            scheme_reason: String::new(),
            phrase_repo: PhraseRepo::empty(),
            groups: GroupRepo::new(&PathBuf::new(), "custom_phrase.txt"),
            symbols_repo: SymbolsRepo::new(""),
            dict_index: None,
            undo_stack: Vec::new(),
            dirty: false,
            pending_deploy: false,
            active_group: "全部".into(),
            sort_col: None,
            sort_asc: false,
            filtered_indices: Vec::new(),
            theme: ThemeResources::new("light", 96),
            active_tab: 0,
            search_query: String::new(),
            deploy_running: false,
            deploy_result: Arc::new(Mutex::new(None)),
            index_running: false,
            index_result: Arc::new(Mutex::new(None)),
            update_running: false,
            update_result: Arc::new(Mutex::new(None)),
            update_apply_result: Arc::new(Mutex::new(None)),
            self_test: false,
            single_instance: None,
            taskbar_created_msg: 0,
            hwnd: HWND::default(),
            hwnd_nav: HWND::default(),
            hwnd_title: HWND::default(),
            hwnd_search: HWND::default(),
            hwnd_deploy: HWND::default(),
            hwnd_group_filter: HWND::default(),
            hwnd_btn_group: HWND::default(),
            hwnd_btn_add: HWND::default(),
            hwnd_btn_edit: HWND::default(),
            hwnd_btn_del: HWND::default(),
            hwnd_btn_autogroup: HWND::default(),
            hwnd_btn_save: HWND::default(),
            hwnd_btn_undo: HWND::default(),
            hwnd_btn_palette: HWND::default(),
            hwnd_banner_text: HWND::default(),
            hwnd_banner_deploy: HWND::default(),
            hwnd_list: HWND::default(),
            hwnd_status: HWND::default(),
            hwnd_status_right: HWND::default(),
            list_himl: HIMAGELIST::default(),
            pages: None,
            tray_added: false,
            hotkey_registered: false,
            hotkey_paused_for_edit: false,
            capture_dialog_open: false,
            registered_hotkey_canonical: None,
            hotkey_status_text: "热键状态：未检测".into(),
            list_cell_buf: Vec::with_capacity(128),
            status_text: String::new(),
        };
        s.theme = ThemeResources::new(&s.settings.theme(), 96);
        s.reattach_rime_dir();
        s
    }

    fn reattach_rime_dir(&mut self) {
        self.rime_dir = PathBuf::from(self.settings.rime_dir());
        let scheme = resolve_active_scheme(&self.rime_dir);
        self.scheme_id = scheme.schema_id.clone();
        self.scheme_writable = scheme.writable;
        self.scheme_reason = if self.settings.rime_path_warning.is_empty() {
            scheme.reason.clone()
        } else {
            self.settings.rime_path_warning.clone()
        };

        if let Some(ref f) = scheme.files {
            self.scheme_label = format!("{} ({})", f.display_name, f.schema_id);
            self.phrase_filename = f.phrase_filename.to_string();
            self.symbols_filename = f.symbols_filename.to_string();
            self.backup_prefix = f.backup_prefix.to_string();
            self.phrase_repo = PhraseRepo::new(self.rime_dir.join(f.phrase_filename));
            self.groups = GroupRepo::new(&self.rime_dir, f.phrase_filename);
            self.symbols_repo = SymbolsRepo::new(self.rime_dir.join(f.symbols_filename));
        } else {
            self.scheme_label = if !scheme.schema_id.is_empty() {
                scheme.schema_id.clone()
            } else {
                "未选择方案".into()
            };
            self.phrase_repo = PhraseRepo::empty();
            self.groups = GroupRepo::new(&PathBuf::new(), "custom_phrase.txt");
            self.symbols_repo = SymbolsRepo::new("");
        }
        self.dict_index = if !self.scheme_id.is_empty() {
            Some(DictIndex::open_for_scheme(&indexes_dir(), &self.scheme_id))
        } else {
            None
        };
        self.undo_stack.clear();
        self.dirty = false;
    }

    fn backup_service(&self) -> BackupService {
        BackupService::new(
            &self.rime_dir,
            &self.settings.backup_dir(),
            self.settings.backup_count(),
            &self.backup_prefix,
        )
    }

    fn push_undo(&mut self) {
        if self.undo_stack.len() >= 20 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.phrase_repo.snapshot());
        self.dirty = true;
    }

    fn apply_filter_and_sort(&mut self) {
        let q = self.search_query.trim().to_lowercase();
        let phrases = self.phrase_repo.entries();
        self.filtered_indices.clear();
        for (idx, p) in phrases.iter().enumerate() {
            let grp = self.groups.group_of(&p.key());
            let group_ok = match self.active_group.as_str() {
                "全部" => true,
                "未分组" => grp == "未分组",
                other => grp == other,
            };
            if !group_ok {
                continue;
            }
            if !q.is_empty()
                && !p.text.to_lowercase().contains(&q)
                && !p.code.to_lowercase().contains(&q)
                && !grp.to_lowercase().contains(&q)
            {
                continue;
            }
            self.filtered_indices.push(idx);
        }

        let sort_col = self.sort_col;
        let sort_asc = self.sort_asc;
        let groups = &self.groups;
        self.filtered_indices.sort_by(|&a, &b| {
            let Some(col) = sort_col else {
                return b.cmp(&a);
            };
            let pa = &phrases[a];
            let pb = &phrases[b];
            let ord = match col {
                0 => pa.text.cmp(&pb.text),
                1 => pa.code.cmp(&pb.code),
                2 => pa.weight.cmp(&pb.weight),
                _ => groups.group_of(&pa.key()).cmp(groups.group_of(&pb.key())),
            };
            let primary = if sort_asc { ord } else { ord.reverse() };
            primary.then_with(|| b.cmp(&a))
        });

        if !self.hwnd_list.is_invalid() {
            unsafe {
                SendMessageW(
                    self.hwnd_list,
                    LVM_SETITEMCOUNT,
                    WPARAM(self.filtered_indices.len()),
                    LPARAM(0),
                );
                let _ = InvalidateRect(self.hwnd_list, None, true);
            }
        }
        self.refresh_status();
    }

    fn refresh_group_filter_combo(&self) {
        if self.hwnd_group_filter.is_invalid() {
            return;
        }
        unsafe {
            SendMessageW(self.hwnd_group_filter, 0x014B, WPARAM(0), LPARAM(0));
            let mut items = vec!["全部".to_string(), "未分组".to_string()];
            for g in &self.groups.state.groups {
                if !items.iter().any(|x| x == g) {
                    items.push(g.clone());
                }
            }
            let mut sel_idx = 0usize;
            for (i, item) in items.iter().enumerate() {
                let w = to_wide(item);
                SendMessageW(self.hwnd_group_filter, 0x0143, WPARAM(0), LPARAM(w.as_ptr() as isize));
                if item == &self.active_group {
                    sel_idx = i;
                }
            }
            SendMessageW(self.hwnd_group_filter, 0x014E, WPARAM(sel_idx), LPARAM(0));
        }
    }

    fn refresh_status(&mut self) {
        let mem = process_memory_mb();
        let dict_count = self.dict_index.as_ref().map(|d| d.entry_count()).unwrap_or(0);
        let dirty_tag = if self.dirty { " · 未保存*" } else { "" };
        let deploy_tag = if self.deploy_running {
            " · 部署中..."
        } else if self.pending_deploy {
            " · 待部署"
        } else {
            ""
        };
        self.status_text = format!(
            "方案：{} | 词条：{}/{}{} | 索引：{}",
            self.scheme_label,
            self.filtered_indices.len(),
            self.phrase_repo.entries().len(),
            dirty_tag,
            dict_count,
        );
        if !self.hwnd_status.is_invalid() {
            set_window_text(self.hwnd_status, &self.status_text);
        }
        if !self.hwnd_status_right.is_invalid() {
            let right_text = format!(
                "{}{} | 私有内存：{:.2} MB",
                self.scheme_reason, deploy_tag, mem.private_mb
            );
            set_window_text(self.hwnd_status_right, &right_text);
        }
    }

    fn sync_tab_visibility(&self) {
        let tab0_flag = if self.active_tab == 0 { SW_SHOW } else { SW_HIDE };
        unsafe {
            for h in [
                self.hwnd_search,
                self.hwnd_group_filter,
                self.hwnd_btn_group,
                self.hwnd_btn_add,
                self.hwnd_btn_edit,
                self.hwnd_btn_del,
                self.hwnd_btn_autogroup,
                self.hwnd_btn_save,
                self.hwnd_btn_undo,
                self.hwnd_list,
            ] {
                let _ = ShowWindow(h, tab0_flag);
            }
            let banner_flag = if self.pending_deploy { SW_SHOW } else { SW_HIDE };
            let _ = ShowWindow(self.hwnd_banner_text, banner_flag);
            let _ = ShowWindow(self.hwnd_banner_deploy, banner_flag);
            if let Some(ref pages) = self.pages {
                pages.set_tab_visible(self.active_tab);
            }
            layout_children(self.hwnd, self);
            let _ = InvalidateRect(self.hwnd, None, true);
        }
    }

    fn selected_phrase_indices(&self) -> Vec<usize> {
        let mut out = Vec::new();
        if self.hwnd_list.is_invalid() {
            return out;
        }
        let mut idx: isize = -1;
        loop {
            idx = unsafe {
                SendMessageW(
                    self.hwnd_list,
                    0x100C,
                    WPARAM(idx as usize),
                    LPARAM(LVNI_SELECTED as isize),
                )
                .0
            };
            if idx < 0 {
                break;
            }
            if let Some(&phrase_idx) = self.filtered_indices.get(idx as usize) {
                out.push(phrase_idx);
            }
        }
        out
    }

    fn save_all(&mut self) -> Result<(), String> {
        if !self.scheme_writable {
            return Err(format!("当前方案为只读状态，禁止写盘：{}", self.scheme_reason));
        }
        let backup = self.backup_service();
        if self.phrase_repo.path().is_file() {
            backup.backup_file(&self.phrase_filename).map_err(|e| e.to_string())?;
        }
        let group_file = format!("{}.groups.json", self.phrase_filename);
        if self.rime_dir.join(&group_file).is_file() {
            backup.backup_file(&group_file).map_err(|e| e.to_string())?;
        }
        self.phrase_repo.save().map_err(|e| e.to_string())?;
        self.groups.save().map_err(|e| e.to_string())?;
        self.dirty = false;
        self.refresh_status();
        Ok(())
    }

    fn notify_user(&self, title: &str, body: &str, is_error: bool) {
        if self.self_test || self.hwnd.is_invalid() {
            return;
        }
        let dark_mode = self.settings.theme() == "dark";
        unsafe {
            if self.tray_added {
                show_tray_balloon(self.hwnd, title, body, is_error);
            }
            show_corner_toast(title, body, is_error, dark_mode);
        }
    }

    fn after_config_written(&mut self, msg: &str) {
        self.scheme_reason = msg.to_string();
        if self.settings.auto_deploy() {
            self.notify_user("词库已保存", &format!("{msg}，正在后台重新部署…"), false);
            self.start_background_deploy();
        } else {
            self.pending_deploy = true;
            self.sync_tab_visibility();
            self.notify_user(
                "词库已保存",
                &format!("{msg}（点击「重新部署」后生效）"),
                false,
            );
        }
        self.refresh_status();
    }

    fn start_background_deploy(&mut self) {
        if self.deploy_running {
            return;
        }
        self.deploy_running = true;
        unsafe {
            let _ = EnableWindow(self.hwnd_deploy, false);
            let _ = EnableWindow(self.hwnd_banner_deploy, false);
        }
        set_window_text(self.hwnd_deploy, "部署中...");
        set_window_text(self.hwnd_banner_deploy, "部署中...");
        self.refresh_status();
        let deployer = detect_deployer_path(&self.settings.deployer_path());
        let slot = Arc::clone(&self.deploy_result);
        let hwnd_raw = self.hwnd.0 as usize;
        thread::Builder::new()
            .name("rime-deploy".into())
            .spawn(move || {
                let res = run_deploy(deployer.as_deref());
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(res);
                }
                unsafe {
                    let _ = PostMessageW(HWND(hwnd_raw as _), WM_APP_DEPLOY_DONE, WPARAM(0), LPARAM(0));
                }
            })
            .ok();
    }

    fn start_background_index_rebuild(&mut self) {
        if self.index_running {
            return;
        }
        if !self.rime_dir.is_dir() || self.scheme_id.is_empty() {
            return;
        }
        self.index_running = true;
        if let Some(ref pages) = self.pages {
            unsafe {
                let _ = EnableWindow(pages.dict_rebuild, false);
            }
            set_window_text(pages.dict_rebuild, "重建中...");
            set_window_text(pages.dict_info, "正在后台扫描并重建 SQLite 词典索引，请稍候...");
        }
        let rime_dir = self.rime_dir.clone();
        let scheme_id = self.scheme_id.clone();
        let idx_dir = indexes_dir();
        if let Some(ref cur) = self.dict_index {
            cur.close_cached();
        }
        let slot = Arc::clone(&self.index_result);
        let hwnd_raw = self.hwnd.0 as usize;
        thread::Builder::new()
            .name("dict-index-build".into())
            .spawn(move || {
                let files = DictIndex::collect_scheme_dict_files(&rime_dir, &scheme_id);
                let res = if files.is_empty() {
                    Err("未在当前 Rime 目录找到该方案的 .dict.yaml 词典文件".into())
                } else {
                    let idx = DictIndex::open_for_scheme(&idx_dir, &scheme_id);
                    idx.build_from_files(&files).map_err(|e| e.to_string())
                };
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(res);
                }
                unsafe {
                    let _ = PostMessageW(HWND(hwnd_raw as _), WM_APP_INDEX_DONE, WPARAM(0), LPARAM(0));
                }
            })
            .ok();
    }

    fn start_background_update_check(&mut self) {
        if self.update_running {
            return;
        }
        self.update_running = true;
        if let Some(ref pages) = self.pages {
            unsafe {
                let _ = EnableWindow(pages.set_update, false);
            }
            set_window_text(pages.set_update, "检查中...");
            set_window_text(pages.set_update_lbl, "正在通过 WinHTTP 检查 GitHub 最新版本...");
        }
        let slot = Arc::clone(&self.update_result);
        let hwnd_raw = self.hwnd.0 as usize;
        thread::Builder::new()
            .name("github-update-check".into())
            .spawn(move || {
                let res = check_github_latest(env!("CARGO_PKG_VERSION")).map_err(|e| e.to_string());
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(res);
                }
                unsafe {
                    let _ = PostMessageW(HWND(hwnd_raw as _), WM_APP_UPDATE_DONE, WPARAM(0), LPARAM(0));
                }
            })
            .ok();
    }

    fn start_background_update_apply(&mut self, info: UpdateCheckResult) {
        if self.update_running {
            return;
        }
        self.update_running = true;
        if let Some(ref pages) = self.pages {
            unsafe {
                let _ = EnableWindow(pages.set_update, false);
            }
            set_window_text(pages.set_update, "下载更新中...");
            set_window_text(
                pages.set_update_lbl,
                &format!("正在下载 v{} 并校验 SHA-256...", info.latest_version),
            );
        }
        let slot = Arc::clone(&self.update_apply_result);
        let hwnd_raw = self.hwnd.0 as usize;
        thread::Builder::new()
            .name("github-update-apply".into())
            .spawn(move || {
                let outcome = (|| -> std::result::Result<(PathBuf, String), String> {
                    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                    let staged = exe.with_extension("update.part");
                    download_and_verify_update(&info, &staged).map_err(|e| e.to_string())?;
                    Ok((staged, info.latest_version))
                })();
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(outcome);
                }
                unsafe {
                    let _ = PostMessageW(
                        HWND(hwnd_raw as _),
                        WM_APP_UPDATE_APPLY_DONE,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            })
            .ok();
    }
}

pub fn run_app(
    start_minimized: bool,
    self_test: bool,
    self_test_out: Option<PathBuf>,
    updated_from: Option<String>,
    single_instance: Option<SingleInstance>,
) -> i32 {
    let startup_clock = Instant::now();
    unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES | ICC_STANDARD_CLASSES,
        };
        let _ = InitCommonControlsEx(&icc);
    }

    let hinstance = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let class_name = to_wide("RimeConfigNativeWindowV2");
    let icon_big = load_app_icon(32);
    let icon_sm = load_app_icon(16);

    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(wnd_proc),
        hInstance: HINSTANCE(hinstance.0),
        hIcon: icon_big,
        hIconSm: icon_sm,
        hbrBackground: HBRUSH::default(),
        lpszClassName: PCWSTR(class_name.as_ptr()),
        ..Default::default()
    };
    unsafe {
        RegisterClassExW(&wc);
    }

    let mut state = Box::new(AppState::load_initial());
    state.self_test = self_test;
    state.single_instance = single_instance;
    let taskbar_msg_w = to_wide("TaskbarCreated");
    state.taskbar_created_msg = unsafe { RegisterWindowMessageW(PCWSTR(taskbar_msg_w.as_ptr())) };
    let testing_suffix = if std::env::var("RIME_CONFIG_GUI_TEST").as_deref() == Ok("1") {
        " · GUI测试中"
    } else {
        ""
    };
    let title = to_wide(&format!(
        "RIME 配置小工具 v{}{}",
        env!("CARGO_PKG_VERSION"),
        testing_suffix
    ));

    let state_ptr: *mut AppState = &mut *state;
    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1180,
            760,
            HWND::default(),
            HMENU::default(),
            HINSTANCE(hinstance.0),
            Some(state_ptr.cast()),
        )
    }
    .unwrap_or_default();

    if hwnd.is_invalid() {
        return 1;
    }

    if let Some(ref si) = state.single_instance {
        si.start_wake_listener(hwnd);
    }

    if self_test {
        let cold_ms = startup_clock.elapsed().as_secs_f64() * 1000.0;
        let mem_active = process_memory_mb();

        // Exercise all 6 tabs to verify zero crash on page switching/refreshing
        for tab in 0..NAV_ITEMS.len() {
            unsafe {
                switch_to_tab(&mut state, tab);
            }
        }
        unsafe {
            switch_to_tab(&mut state, 0);
        }

        let mut dict_count = 0usize;
        let mut avg_lookup_ms = 0.0f64;
        if let Some(ref idx) = state.dict_index {
            if !idx.exists() && state.rime_dir.is_dir() {
                let files = DictIndex::collect_scheme_dict_files(&state.rime_dir, &state.scheme_id);
                if !files.is_empty() {
                    let _ = idx.build_from_files(&files);
                }
            }
            dict_count = idx.entry_count();
            if idx.exists() {
                let _ = idx.lookup("yinhang", 20);
                let t0 = Instant::now();
                for _ in 0..10 {
                    let _ = idx.lookup("yinhang", 20);
                }
                avg_lookup_ms = t0.elapsed().as_secs_f64() * 1000.0 / 10.0;
            }
        }

        trim_working_set();
        let mem_trimmed = process_memory_mb();

        let metrics = SelfTestMetrics {
            version: env!("CARGO_PKG_VERSION"),
            cold_start_ms: (cold_ms * 100.0).round() / 100.0,
            phrase_count: state.phrase_repo.entries().len(),
            dict_entry_count: dict_count,
            avg_lookup_ms: (avg_lookup_ms * 1000.0).round() / 1000.0,
            pages_verified: NAV_ITEMS.len(),
            active_private_mb: (mem_active.private_mb * 100.0).round() / 100.0,
            active_working_set_mb: (mem_active.working_set_mb * 100.0).round() / 100.0,
            tray_trimmed_working_set_mb: (mem_trimmed.working_set_mb * 100.0).round() / 100.0,
        };
        let json = serde_json::to_string_pretty(&metrics).unwrap_or_default();
        if let Some(out_path) = self_test_out {
            let _ = std::fs::write(out_path, &json);
        }
        println!("{json}");
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        return 0;
    }

    unsafe {
        if !start_minimized {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = UpdateWindow(hwnd);
        } else {
            trim_working_set();
        }
    }

    if let Some(old_ver) = updated_from {
        state.notify_user(
            "更新完成",
            &format!(
                "已热更新至 v{}（原版本 v{}）",
                env!("CARGO_PKG_VERSION"),
                old_ver
            ),
            false,
        );
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let hk_focused = state.active_tab == 5
                && state
                    .pages
                    .as_ref()
                    .is_some_and(|p| GetFocus() == p.set_hotkey_combo);
            if hk_focused {
                if msg.message == 0x0102 || msg.message == 0x0106 {
                    // Swallow WM_CHAR / WM_SYSCHAR so raw characters don't pollute combo text
                    continue;
                }
                if (msg.message == 0x0100 || msg.message == 0x0104)
                    && handle_hotkey_box_keydown(&mut state, msg.wParam.0 as u32)
                {
                    continue;
                }
            }
            if (msg.message == 0x0100 || msg.message == 0x0104)
                && handle_keydown(&mut state, msg.wParam.0 as u32)
            {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    0
}

unsafe fn handle_hotkey_box_keydown(state: &mut AppState, vk: u32) -> bool {
    let ctrl = (GetKeyState(0x11) as u16 & 0x8000) != 0;
    let alt = (GetKeyState(0x12) as u16 & 0x8000) != 0;
    let shift = (GetKeyState(0x10) as u16 & 0x8000) != 0;
    let win = ((GetKeyState(0x5B) as u16 | GetKeyState(0x5C) as u16) & 0x8000) != 0;
    let has_mod = ctrl || alt || shift || win;

    let Some(ref pages) = state.pages else {
        return false;
    };
    let ed = pages.set_hotkey_combo;
    let lbl = pages.set_hotkey_status;

    if vk == 0x09 && !has_mod {
        return false; // Tab moves focus normally
    }
    if vk == 0x0D && !has_mod {
        let _ = apply_hotkey_from_ui(state, true);
        return true;
    }
    if vk == 0x1B && !has_mod {
        let saved = state.settings.hotkey_combo();
        set_window_text(ed, &saved);
        set_window_text(lbl, &state.hotkey_status_text);
        return true;
    }
    if (vk == 0x08 || vk == 0x2E) && !has_mod {
        set_window_text(ed, "");
        set_window_text(lbl, "已清空，请按下新组合键或点击「确定」");
        return true;
    }
    if matches!(
        vk,
        0x10 | 0x11 | 0x12 | 0xA0 | 0xA1 | 0xA2 | 0xA3 | 0xA4 | 0xA5 | 0x5B | 0x5C
    ) {
        set_window_text(lbl, "正在按下修饰键，请继续按下主键...");
        return true;
    }
    if let Some(combo) = format_hotkey_from_vk(vk, ctrl, alt, shift, win) {
        set_window_text(ed, &combo);
        set_window_text(
            lbl,
            &format!("待确认：{combo}（点击「确定」或按 Enter 核查并生效）"),
        );
    } else {
        set_window_text(lbl, "非 F1-F12 键须配合 Ctrl/Alt/Shift/Win 使用");
    }
    true
}

unsafe fn handle_keydown(state: &mut AppState, vk: u32) -> bool {
    let ctrl = (GetKeyState(0x11) as u16 & 0x8000) != 0;

    if ctrl {
        match vk {
            0x4B => {
                open_command_palette(state);
                return true;
            }
            0x4E => {
                open_add_phrase(state, String::new(), String::new(), state.hwnd);
                return true;
            }
            0x53 if state.active_tab == 0 => {
                trigger_save(state);
                return true;
            }
            0x5A if state.active_tab == 0 => {
                trigger_undo(state);
                return true;
            }
            0x46 if state.active_tab == 0 => {
                let _ = SetFocus(state.hwnd_search);
                return true;
            }
            _ => {}
        }
    } else if vk == 0x2E && state.active_tab == 0 && GetFocus() == state.hwnd_list {
        trigger_delete_selected(state);
        return true;
    } else if vk == 0x1B && GetFocus() != state.hwnd_search {
        let _ = ShowWindow(state.hwnd, SW_HIDE);
        SetTimer(state.hwnd, TIMER_TRAY_TRIM, 1500, None);
        return true;
    }
    false
}

unsafe fn switch_to_tab(state: &mut AppState, tab: usize) {
    if tab >= NAV_ITEMS.len() {
        return;
    }
    state.active_tab = tab;
    SendMessageW(state.hwnd_nav, 0x0186, WPARAM(tab), LPARAM(0));
    set_window_text(state.hwnd_title, NAV_ITEMS[tab]);
    match tab {
        1 => {
            if let Some(ref idx) = state.dict_index {
                let sources = idx.list_sources();
                if let Some(ref pages) = state.pages {
                    let cur_src = get_window_text(pages.dict_source_filter);
                    pages.refresh_dict_sources(&sources, &cur_src);
                }
            }
            refresh_dict_center(state);
        }
        2 => {
            let issues = input_environment_health_check(&state.rime_dir, &state.scheme_id);
            let backups = state.backup_service().list_backups();
            if let Some(ref mut pages) = state.pages {
                pages.refresh_maintenance(&issues, backups);
            }
        }
        3 => {
            let habits = read_input_habits(&state.rime_dir, &state.scheme_id);
            if let Some(ref pages) = state.pages {
                pages.load_habits(&habits);
            }
        }
        4 => {
            let _ = state.symbols_repo.load();
            let repo_clone = state.symbols_repo.clone();
            if let Some(ref mut pages) = state.pages {
                pages.load_symbols(&repo_clone);
            }
        }
        5 => {
            let dep = detect_deployer_path(&state.settings.deployer_path());
            if let Some(ref pages) = state.pages {
                pages.load_settings(&state.settings, dep.as_ref());
                set_window_text(pages.set_hotkey_status, &state.hotkey_status_text);
            }
        }
        _ => {}
    }
    state.sync_tab_visibility();
}

unsafe fn refresh_dict_center(state: &mut AppState) {
    let (q, selected_src) = state
        .pages
        .as_ref()
        .map(|p| {
            (
                get_window_text(p.dict_search),
                get_window_text(p.dict_source_filter),
            )
        })
        .unwrap_or_default();
    let src_filter = if selected_src.is_empty() || selected_src == "全部词典" {
        None
    } else {
        Some(selected_src.as_str())
    };
    let files_count = if state.rime_dir.is_dir() && !state.scheme_id.is_empty() {
        DictIndex::collect_scheme_dict_files(&state.rime_dir, &state.scheme_id).len()
    } else {
        0
    };
    let total = state.dict_index.as_ref().map(|d| d.entry_count()).unwrap_or(0);
    let results = if total == 0 {
        Vec::new()
    } else if !q.trim().is_empty() {
        state
            .dict_index
            .as_ref()
            .and_then(|d| d.lookup_in_source(&q, src_filter, 150).ok())
            .unwrap_or_default()
    } else {
        state
            .dict_index
            .as_ref()
            .and_then(|d| d.browse_entries(src_filter, 200).ok())
            .unwrap_or_default()
    };
    let info = if total == 0 {
        format!("当前尚未构建 SQLite 索引（扫描到 {files_count} 个方案词典），点击“重建词典索引”即可。")
    } else if q.trim().is_empty() {
        format!(
            "已加载 {total} 条词典索引（来自 {files_count} 个 .dict.yaml），当前预览前 {} 条；输入拼音/简拼/汉字可瞬间检索全部。",
            results.len()
        )
    } else {
        format!("匹配 {} 条结果（总索引 {total} 条）", results.len())
    };
    if let Some(ref mut pages) = state.pages {
        pages.refresh_dict_results(results, &info);
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        let state_ptr = cs.lpCreateParams as *mut AppState;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
        let state = &mut *state_ptr;
        state.hwnd = hwnd;
        let _ = SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_BIG as usize), LPARAM(load_app_icon(32).0 as isize));
        let _ = SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_SMALL as usize), LPARAM(load_app_icon(16).0 as isize));
        let dpi = GetDpiForWindow(hwnd).max(96);
        state.theme = ThemeResources::new(&state.settings.theme(), dpi);
        state.theme.apply_titlebar(hwnd);
        build_child_controls(hwnd, state);
        state.pages = Some(PagesHost::create(hwnd, &state.theme));
        apply_theme_to_all_controls(state);
        state.refresh_group_filter_combo();
        state.sync_tab_visibility();
        add_tray_icon(hwnd, state);
        register_app_hotkey(hwnd, state);
        state.apply_filter_and_sort();
        return LRESULT(0);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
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
            let dpi = GetDpiForWindow(hwnd).max(96) as i32;
            let s = |v: i32| (v * dpi + 48) / 96;
            let split_x = s(12 + 168 + 8);
            let side_rc = RECT {
                left: 0,
                top: 0,
                right: split_x,
                bottom: rc.bottom,
            };
            let _ = FillRect(hdc, &side_rc, state.theme.brush_sidebar);
            let div_rc = RECT {
                left: split_x,
                top: 0,
                right: split_x + 1,
                bottom: rc.bottom,
            };
            let _ = FillRect(hdc, &div_rc, state.theme.brush_border);
            LRESULT(1)
        }
        WM_MEASUREITEM => {
            let mi = &mut *(lparam.0 as *mut MEASUREITEMSTRUCT);
            if mi.CtlID as usize == ID_NAV_LIST {
                let dpi = GetDpiForWindow(hwnd).max(96);
                mi.itemHeight = (38 * dpi / 96).max(32);
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DRAWITEM => {
            let dis = &*(lparam.0 as *const DRAWITEMSTRUCT);
            match dis.CtlID as usize {
                ID_NAV_LIST => {
                    draw_nav_item(dis, state);
                    return LRESULT(1);
                }
                ID_BTN_SAVE => {
                    draw_primary_button(dis, "保存", &state.theme);
                    return LRESULT(1);
                }
                ID_BANNER_DEPLOY => {
                    draw_primary_button(dis, "立即部署", &state.theme);
                    return LRESULT(1);
                }
                _ => {
            if state.taskbar_created_msg != 0 && msg == state.taskbar_created_msg {
                state.tray_added = false;
                add_tray_icon(hwnd, state);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
            }
        }
        WM_SIZE => {
            layout_children(hwnd, state);
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mm = &mut *(lparam.0 as *mut windows::Win32::UI::WindowsAndMessaging::MINMAXINFO);
            mm.ptMinTrackSize.x = 940;
            mm.ptMinTrackSize.y = 600;
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = ShowWindow(hwnd, SW_HIDE);
            SetTimer(hwnd, TIMER_TRAY_TRIM, 1500, None);
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_TRAY_TRIM {
                let _ = KillTimer(hwnd, TIMER_TRAY_TRIM);
                trim_working_set();
            }
            LRESULT(0)
        }
        WM_APP_WAKE_WINDOW => {
            restore_and_focus(hwnd);
            LRESULT(0)
        }
        WM_APP_DEPLOY_DONE => {
            state.deploy_running = false;
            let _ = EnableWindow(state.hwnd_deploy, true);
            let _ = EnableWindow(state.hwnd_banner_deploy, true);
            set_window_text(state.hwnd_deploy, "重新部署");
            set_window_text(state.hwnd_banner_deploy, "立即部署");
            let mut deploy_notice: Option<(bool, String)> = None;
            if let Ok(mut guard) = state.deploy_result.lock() {
                if let Some((ok, msg)) = guard.take() {
                    state.pending_deploy = !ok;
                    state.scheme_reason = msg.clone();
                    state.sync_tab_visibility();
                    deploy_notice = Some((ok, msg));
                }
            }
            state.refresh_status();
            if let Some((ok, msg)) = deploy_notice {
                if ok {
                    state.notify_user(
                        "重新部署完成",
                        "小狼毫已完成重新部署，新词条与配置已生效。",
                        false,
                    );
                } else {
                    state.notify_user("重新部署失败", &msg, true);
                }
            }
            LRESULT(0)
        }
        WM_APP_INDEX_DONE => {
            state.index_running = false;
            if let Some(ref pages) = state.pages {
                let _ = EnableWindow(pages.dict_rebuild, true);
                set_window_text(pages.dict_rebuild, "重建词典索引");
            }
            if let Ok(mut guard) = state.index_result.lock() {
                if let Some(res) = guard.take() {
                    match res {
                        Ok(stats) => {
                            state.scheme_reason = format!(
                                "索引重建完成：{} 条（{} 个文件，{:.0} ms）",
                                stats.entry_count, stats.file_count, stats.elapsed_ms
                            );
                        }
                        Err(e) => {
                            state.scheme_reason = format!("索引重建失败：{e}");
                        }
                    }
                }
            }
            refresh_dict_center(state);
            state.refresh_status();
            LRESULT(0)
        }
        WM_APP_UPDATE_DONE => {
            state.update_running = false;
            if let Some(ref pages) = state.pages {
                let _ = EnableWindow(pages.set_update, true);
                set_window_text(pages.set_update, "检查 GitHub 更新");
            }
            if let Some(res) = state.update_result.lock().ok().and_then(|mut g| g.take()) {
                match res {
                        Ok(info) => {
                            let label_msg = if info.has_update {
                                if info.download_url.is_some() {
                                    format!(
                                        "发现新版 v{}（当前 v{}），支持应用内一键热更新。",
                                        info.latest_version, info.current_version
                                    )
                                } else {
                                    format!(
                                        "发现新版 v{}（当前 v{}）—— 请前往 GitHub Releases 下载。",
                                        info.latest_version, info.current_version
                                    )
                                }
                            } else {
                                format!("当前已是最新版本 v{}。", info.current_version)
                            };
                            if let Some(ref pages) = state.pages {
                                set_window_text(pages.set_update_lbl, &label_msg);
                            }
                            if info.has_update {
                                if info.download_url.is_some() {
                                    let prompt = format!(
                                        "发现新版本 v{}（当前 v{}）。\n\n是否立即下载、校验 SHA-256 并热更新重启？",
                                        info.latest_version, info.current_version
                                    );
                                    let w = to_wide(&prompt);
                                    let cap = to_wide("发现新版本");
                                    if MessageBoxW(hwnd, PCWSTR(w.as_ptr()), PCWSTR(cap.as_ptr()), MB_YESNO | MB_ICONINFORMATION) == IDYES {
                                        state.start_background_update_apply(info);
                                    }
                                } else {
                                    let w = to_wide(&label_msg);
                                    let cap = to_wide("发现新版本");
                                    if MessageBoxW(hwnd, PCWSTR(w.as_ptr()), PCWSTR(cap.as_ptr()), MB_YESNO | MB_ICONINFORMATION) == IDYES {
                                        open_in_shell(&info.release_url);
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            if let Some(ref pages) = state.pages {
                                set_window_text(pages.set_update_lbl, &format!("检查更新失败：{e}"));
                            }
                        }
                    }
            }
            LRESULT(0)
        }
        WM_APP_UPDATE_APPLY_DONE => {
            state.update_running = false;
            if let Some(ref pages) = state.pages {
                let _ = EnableWindow(pages.set_update, true);
                set_window_text(pages.set_update, "检查 GitHub 更新");
            }
            let outcome = state.update_apply_result.lock().ok().and_then(|mut g| g.take());
            if let Some(res) = outcome {
                match res {
                    Ok((staged_path, new_ver)) => {
                        match std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| {
                            apply_self_update_atomic(&staged_path, &exe).map_err(|e| e.to_string())
                        }) {
                            Ok(target_exe) => {
                                state.single_instance.take();
                                remove_tray_icon(hwnd, state);
                                let mut cmd = std::process::Command::new(&target_exe);
                                cmd.arg("--updated-from").arg(env!("CARGO_PKG_VERSION"));
                                if !windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd).as_bool() {
                                    cmd.arg("--autostart");
                                }
                                if let Err(e) = cmd.spawn() {
                                    rollback_self_update(&target_exe);
                                    add_tray_icon(hwnd, state);
                                    show_warn(hwnd, &format!("新版本启动失败，已回滚原版本：{e}"));
                                } else {
                                    if let Some(ref pages) = state.pages {
                                        set_window_text(pages.set_update_lbl, &format!("v{new_ver} 已就绪，正在重启..."));
                                    }
                                    let _ = DestroyWindow(hwnd);
                                }
                            }
                            Err(e) => {
                                if let Some(ref pages) = state.pages {
                                    set_window_text(pages.set_update_lbl, &format!("热替换失败：{e}"));
                                }
                                show_warn(hwnd, &format!("替换程序文件失败，当前版本未受影响：{e}"));
                            }
                        }
                    }
                    Err(e) => {
                        if let Some(ref pages) = state.pages {
                            set_window_text(pages.set_update_lbl, &format!("更新失败：{e}"));
                        }
                        show_warn(hwnd, &format!("下载或校验更新失败：{e}"));
                    }
                }
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            if wparam.0 == HOTKEY_ID as usize && !state.capture_dialog_open {
                let captured = capture_selected_text();
                open_add_phrase(state, captured, String::new(), HWND::default());
            }
            LRESULT(0)
        }
        WM_TRAY_ICON => {
            let ev = (lparam.0 as u32) & 0xFFFF;
            if ev == 0x0203 || ev == 0x0201 {
                restore_and_focus(hwnd);
            } else if ev == WM_RBUTTONUP {
                show_tray_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            handle_command(hwnd, state, wparam, lparam);
            LRESULT(0)
        }
        WM_NOTIFY => {
            let hdr = &*(lparam.0 as *const NMHDR);
            if hdr.hwndFrom == state.hwnd_list {
                match hdr.code {
                    LVN_GETDISPINFOW => {
                        let disp = &mut *(lparam.0 as *mut NMLVDISPINFOW);
                        if (disp.item.mask & LVIF_TEXT) != Default::default() {
                            let row = disp.item.iItem as usize;
                            if let Some(&phrase_idx) = state.filtered_indices.get(row) {
                                let p = &state.phrase_repo.entries()[phrase_idx];
                                let text = match disp.item.iSubItem {
                                    0 => p.text.as_str(),
                                    1 => p.code.as_str(),
                                    2 => {
                                        state.list_cell_buf = to_wide(&p.weight.to_string());
                                        ""
                                    }
                                    _ => state.groups.group_of(&p.key()),
                                };
                                if disp.item.iSubItem != 2 {
                                    state.list_cell_buf = to_wide(text);
                                }
                                let max_chars = disp.item.cchTextMax.max(1) as usize;
                                let copy_len = state.list_cell_buf.len().min(max_chars);
                                if !disp.item.pszText.is_null() && copy_len > 0 {
                                    std::ptr::copy_nonoverlapping(
                                        state.list_cell_buf.as_ptr(),
                                        disp.item.pszText.0,
                                        copy_len,
                                    );
                                    *disp.item.pszText.0.add(copy_len - 1) = 0;
                                }
                            }
                        }
                        return LRESULT(0);
                    }
                    LVN_COLUMNCLICK => {
                        let lv = &*(lparam.0 as *const NMLISTVIEW);
                        let col = lv.iSubItem.max(0) as usize;
                        match state.sort_col {
                            Some(cur) if cur == col => {
                                let default_asc = col != 2;
                                if state.sort_asc == default_asc {
                                    state.sort_asc = !state.sort_asc;
                                } else {
                                    state.sort_col = None;
                                    state.sort_asc = false;
                                }
                            }
                            _ => {
                                state.sort_col = Some(col);
                                state.sort_asc = col != 2;
                            }
                        }
                        state.apply_filter_and_sort();
                        return LRESULT(0);
                    }
                    NM_DBLCLK => {
                        open_edit_selected(state);
                        return LRESULT(0);
                    }
                    NM_RCLICK => {
                        show_list_context_menu(hwnd, state);
                        return LRESULT(0);
                    }
                    _ => {}
                }
            } else if let Some(ref pages) = state.pages {
                if hdr.hwndFrom == pages.dict_list && hdr.code == NM_DBLCLK {
                    add_selected_dict_entry(state);
                    return LRESULT(0);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            if lparam.0 as isize == state.hwnd_banner_text.0 as isize {
                return apply_ctl_colors(
                    wparam,
                    state.theme.palette.text_primary,
                    state.theme.palette.banner_bg,
                    state.theme.brush_banner,
                );
            }
            apply_ctl_colors(
                wparam,
                state.theme.palette.text_primary,
                state.theme.palette.app_bg,
                state.theme.brush_app,
            )
        }
        0x0133 | WM_CTLCOLORLISTBOX => {
            if lparam.0 as isize == state.hwnd_nav.0 as isize {
                return apply_ctl_colors(
                    wparam,
                    state.theme.palette.text_primary,
                    state.theme.palette.sidebar_bg,
                    state.theme.brush_sidebar,
                );
            }
            apply_ctl_colors(
                wparam,
                state.theme.palette.text_primary,
                state.theme.palette.surface_bg,
                state.theme.brush_surface,
            )
        }
        WM_DESTROY => {
            remove_tray_icon(hwnd, state);
            if state.hotkey_registered {
                let _ = UnregisterHotKey(hwnd, HOTKEY_ID);
            }
            destroy_imagelist(state.list_himl);
            state.list_himl = HIMAGELIST::default();
            if let Some(ref mut pages) = state.pages {
                pages.destroy_imagelists();
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => {
            if state.taskbar_created_msg != 0 && msg == state.taskbar_created_msg {
                state.tray_added = false;
                add_tray_icon(hwnd, state);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

unsafe fn draw_nav_item(dis: &DRAWITEMSTRUCT, state: &AppState) {
    let idx = dis.itemID as usize;
    if idx >= NAV_ITEMS.len() {
        return;
    }
    let selected = (dis.itemState.0 & ODS_SELECTED.0) != 0;
    let bg_brush = if selected {
        state.theme.brush_selection
    } else {
        state.theme.brush_sidebar
    };
    let _ = FillRect(dis.hDC, &dis.rcItem, bg_brush);

    if selected {
        let bar = RECT {
            left: dis.rcItem.left,
            top: dis.rcItem.top + 6,
            right: dis.rcItem.left + 4,
            bottom: dis.rcItem.bottom - 6,
        };
        let _ = FillRect(dis.hDC, &bar, state.theme.brush_accent);
    }

    let fg = if selected {
        state.theme.palette.selection_text
    } else {
        state.theme.palette.text_primary
    };
    let font = if selected {
        state.theme.font_ui_bold
    } else {
        state.theme.font_ui
    };
    let old_font = SelectObject(dis.hDC, font);
    SetBkMode(dis.hDC, TRANSPARENT);
    SetTextColor(dis.hDC, fg);

    let mut text_rc = dis.rcItem;
    text_rc.left += 16;
    let mut text_w = to_wide(NAV_ITEMS[idx]);
    let text_len = text_w.len().saturating_sub(1);
    DrawTextW(
        dis.hDC,
        &mut text_w[..text_len],
        &mut text_rc,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    SelectObject(dis.hDC, old_font);
}

unsafe fn handle_command(hwnd: HWND, state: &mut AppState, wparam: WPARAM, _lparam: LPARAM) {
    let id = (wparam.0 & 0xFFFF) as usize;
    let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
    match id {
        ID_SEARCH_EDIT if code == 0x0300 => {
            state.search_query = get_window_text(state.hwnd_search);
            state.apply_filter_and_sort();
        }
        ID_CB_GROUP_FILTER if code == 1 => {
            state.active_group = get_window_text(state.hwnd_group_filter);
            if state.active_group.is_empty() {
                state.active_group = "全部".into();
            }
            state.apply_filter_and_sort();
        }
        ID_NAV_LIST if code == 1 => {
            let sel = SendMessageW(state.hwnd_nav, 0x0188, WPARAM(0), LPARAM(0)).0 as usize;
            switch_to_tab(state, sel);
        }
        ID_BTN_ADD | ID_CTX_ADD => open_add_phrase(state, String::new(), String::new(), state.hwnd),
        ID_BTN_EDIT | ID_CTX_EDIT => open_edit_selected(state),
        ID_CTX_PIN_TOP => pin_selected_to_top(state),
        ID_BTN_DELETE | ID_CTX_DELETE => trigger_delete_selected(state),
        ID_BTN_GROUP_MENU => show_group_manage_menu(hwnd, state),
        ID_GRP_NEW => trigger_new_group(state),
        ID_GRP_RENAME => trigger_rename_group(state),
        ID_GRP_DELETE => trigger_delete_group(state),
        x if x >= ID_CTX_MOVE_BASE => move_selected_to_group_index(state, x - ID_CTX_MOVE_BASE),
        ID_BTN_AUTOGROUP => trigger_auto_group(state),
        ID_BTN_SAVE => trigger_save(state),
        ID_BTN_UNDO => trigger_undo(state),
        ID_BTN_PALETTE => open_command_palette(state),
        ID_BTN_DEPLOY | ID_BANNER_DEPLOY | ID_TRAY_DEPLOY => state.start_background_deploy(),
        ID_TRAY_SHOW => restore_and_focus(hwnd),
        ID_TRAY_EXIT => {
            if state.dirty {
                restore_and_focus(hwnd);
                let msg = to_wide("当前有尚未保存写盘的修改，退出前是否先保存？");
                let cap = to_wide("未保存修改提醒");
                let ans = MessageBoxW(
                    hwnd,
                    PCWSTR(msg.as_ptr()),
                    PCWSTR(cap.as_ptr()),
                    MB_YESNOCANCEL | MB_ICONWARNING,
                );
                if ans == IDCANCEL {
                    return;
                }
                if ans == IDYES && state.save_all().is_err() {
                    return;
                }
            }
            remove_tray_icon(hwnd, state);
            let _ = DestroyWindow(hwnd);
        }
        // Page 1: 词典中心
        ID_DICT_SEARCH if code == 0x0300 => refresh_dict_center(state),
        ID_DICT_SOURCE_FILTER if code == 1 => refresh_dict_center(state),
        ID_DICT_REBUILD => state.start_background_index_rebuild(),
        ID_DICT_ADD_PHRASE => add_selected_dict_entry(state),
        // Page 2: 词库维护
        ID_MAINT_HEALTH_RUN => {
            let issues = input_environment_health_check(&state.rime_dir, &state.scheme_id);
            let backups = state.backup_service().list_backups();
            if let Some(ref mut pages) = state.pages {
                pages.refresh_maintenance(&issues, backups);
                set_window_text(
                    pages.maint_summary,
                    &format!("体检完成：发现 {} 项需要注意。", issues.len()),
                );
            }
        }
        ID_MAINT_HEALTH_FIX => run_health_check_ui(state),
        ID_MAINT_IMPORT => trigger_import_phrases(state),
        ID_MAINT_EXPORT => trigger_export_phrases(state),
        ID_MAINT_DEDUP => trigger_dedup_phrases(state),
        ID_MAINT_CLEAN_CACHE => {
            let n = cleanup_legacy_index_caches(&user_config_dir());
            if let Some(ref pages) = state.pages {
                set_window_text(pages.maint_summary, &format!("已清理 {n} 个旧版索引缓存文件。"));
            }
        }
        ID_MAINT_BACKUP_NOW => {
            let bak = state.backup_service();
            let _ = bak.backup_file(&state.phrase_filename);
            let _ = bak.backup_file(&format!("{}.groups.json", state.phrase_filename));
            let issues = input_environment_health_check(&state.rime_dir, &state.scheme_id);
            let backups = bak.list_backups();
            if let Some(ref mut pages) = state.pages {
                pages.refresh_maintenance(&issues, backups);
                set_window_text(pages.maint_summary, "已创建当前方案词库与分组备份。");
            }
        }
        ID_MAINT_RESTORE => trigger_restore_backup(state),
        ID_MAINT_OPEN_BAK_DIR => {
            let dir = state.backup_service().backup_dir;
            let _ = std::fs::create_dir_all(&dir);
            open_in_shell(&dir.to_string_lossy());
        }
        // Page 3: 输入习惯
        ID_HABIT_RELOAD => switch_to_tab(state, 3),
        ID_HABIT_SAVE => {
            if !state.scheme_writable {
                show_warn(hwnd, &format!("当前方案为只读：{}", state.scheme_reason));
                return;
            }
            if let Some(ref pages) = state.pages {
                let habits = pages.read_habits_form();
                let bak = state.backup_service();
                match save_input_habits(&state.rime_dir, &state.scheme_id, &habits, &bak) {
                    Ok(()) => {
                        set_window_text(pages.habit_hint, "已备份并保存输入习惯补丁，部署后生效。");
                        state.after_config_written("已保存输入习惯");
                    }
                    Err(e) => show_warn(hwnd, &format!("保存输入习惯失败：{e}")),
                }
            }
        }
        // Page 4: 符号管理
        ID_SYM_CAT_LIST if code == 1 => {
            apply_current_symbol_category(state);
            if let Some(ref mut pages) = state.pages {
                let sel = SendMessageW(pages.sym_cat_list, 0x0188, WPARAM(0), LPARAM(0)).0 as isize;
                if sel >= 0 && (sel as usize) < pages.sym_categories.len() {
                    pages.sym_active_idx = Some(sel as usize);
                    let joined = pages.sym_categories[sel as usize].1.join(" ");
                    set_window_text(pages.sym_items_edit, &joined);
                }
            }
        }
        ID_SYM_ADD_CAT => {
            if let Some(ref mut pages) = state.pages {
                let name = get_window_text(pages.sym_new_name).trim().to_string();
                if name.is_empty() {
                    return;
                }
                state.symbols_repo.set_category(&name, Vec::new());
                set_window_text(pages.sym_new_name, "");
                let clone = state.symbols_repo.clone();
                pages.load_symbols(&clone);
            }
        }
        ID_SYM_DEL_CAT => {
            if let Some(ref mut pages) = state.pages {
                let sel = SendMessageW(pages.sym_cat_list, 0x0188, WPARAM(0), LPARAM(0)).0 as isize;
                if sel >= 0 && (sel as usize) < pages.sym_categories.len() {
                    let cat = pages.sym_categories[sel as usize].0.clone();
                    state.symbols_repo.remove_category(&cat);
                    let clone = state.symbols_repo.clone();
                    pages.load_symbols(&clone);
                }
            }
        }
        ID_SYM_APPLY_CAT => apply_current_symbol_category(state),
        ID_SYM_SAVE => {
            if !state.scheme_writable {
                show_warn(hwnd, &format!("当前方案为只读：{}", state.scheme_reason));
                return;
            }
            apply_current_symbol_category(state);
            let bak = state.backup_service();
            if state.symbols_repo.path().is_file() {
                let _ = bak.backup_file(&state.symbols_filename);
            }
            match state.symbols_repo.save() {
                Ok(()) => state.after_config_written("已备份并保存 symbols_v.yaml"),
                Err(e) => show_warn(hwnd, &format!("保存符号表失败：{e}")),
            }
        }
        // Page 5: 设置与诊断
        ID_SET_BROWSE_RIME => {
            if let Some(dir) = browse_folder_dialog(hwnd, "选择 Rime 用户目录") {
                if let Some(ref pages) = state.pages {
                    set_window_text(pages.set_rime_dir, &dir.to_string_lossy());
                }
            }
        }
        ID_SET_DETECT_RIME => {
            if let Some(dir) = detect_rime_dir() {
                if let Some(ref pages) = state.pages {
                    set_window_text(pages.set_rime_dir, &dir.to_string_lossy());
                }
            } else {
                show_warn(hwnd, "未能自动唯一确认 Rime 目录，请手动浏览指定。");
            }
        }
        ID_SET_OPEN_RIME => {
            if state.rime_dir.is_dir() {
                open_in_shell(&state.rime_dir.to_string_lossy());
            }
        }
        ID_SET_DETECT_DEPLOYER => {
            if let Some(exe) = detect_deployer_path("") {
                if let Some(ref pages) = state.pages {
                    set_window_text(pages.set_deployer, &exe.to_string_lossy());
                }
            } else {
                show_warn(hwnd, "未探测到 WeaselDeployer.exe，请确认小狼毫已安装。");
            }
        }
        ID_SET_BROWSE_BACKUP => {
            if let Some(dir) = browse_folder_dialog(hwnd, "选择自定义备份目录") {
                if let Some(ref pages) = state.pages {
                    set_window_text(pages.set_backup_dir, &dir.to_string_lossy());
                }
            }
        }
        ID_SET_THEME if code == 1 => {
            if let Some(ref pages) = state.pages {
                let tidx = SendMessageW(pages.set_theme, 0x0147, WPARAM(0), LPARAM(0)).0;
                let theme = match tidx {
                    1 => "dark",
                    2 => "ink",
                    _ => "light",
                };
                let _ = state.settings.set_theme(theme);
                apply_theme_to_window(state, theme);
            }
        }
        ID_SET_HOTKEY_RECORD => {
            let _ = apply_hotkey_from_ui(state, true);
        }
        ID_SET_HOTKEY_CHECK => {
            if let Some(ref pages) = state.pages {
                let combo = get_window_text(pages.set_hotkey_combo);
                let res = check_hotkey_conflict(&combo, state.registered_hotkey_canonical.as_deref());
                set_window_text(pages.set_hotkey_status, res.message());
            }
        }
        ID_SET_HOTKEY_COMBO if code == 0x0100 => {
            if state.hotkey_registered {
                let _ = UnregisterHotKey(state.hwnd, HOTKEY_ID);
                state.hotkey_registered = false;
                state.hotkey_paused_for_edit = true;
            }
            if let Some(ref pages) = state.pages {
                set_window_text(
                    pages.set_hotkey_status,
                    "请直接按下新的快捷键组合（如 Ctrl+Alt+Q、F3；Esc 恢复，Backspace 清空）",
                );
            }
        }
        ID_SET_HOTKEY_COMBO if code == 0x0200 => {
            if state.hotkey_paused_for_edit {
                state.hotkey_paused_for_edit = false;
                if state.settings.hotkey_enabled() {
                    register_app_hotkey(state.hwnd, state);
                }
            }
            if let Some(ref pages) = state.pages {
                set_window_text(pages.set_hotkey_status, &state.hotkey_status_text);
            }
        }
        ID_SET_HOTKEY_COMBO if code == 0x0300 => {
            if let Some(ref pages) = state.pages {
                let combo = get_window_text(pages.set_hotkey_combo);
                let hint = match parse_hotkey(&combo) {
                    Ok(p) => format!("待确认：{}（点击「确定」或按 Enter 核查并生效）", p.canonical),
                    Err(e) => format!("格式提示：{e}"),
                };
                set_window_text(pages.set_hotkey_status, &hint);
            }
        }
        ID_SET_SAVE => save_settings_form(state),
        ID_SET_DIAG => open_diagnostics(state),
        ID_SET_UPDATE => state.start_background_update_check(),
        ID_SET_OPEN_CFG => {
            let dir = user_config_dir();
            let _ = std::fs::create_dir_all(&dir);
            open_in_shell(&dir.to_string_lossy());
        }
        _ => {}
    }
}

unsafe fn show_warn(hwnd: HWND, text: &str) {
    let w = to_wide(text);
    let cap = to_wide("提示");
    MessageBoxW(hwnd, PCWSTR(w.as_ptr()), PCWSTR(cap.as_ptr()), MB_OK | MB_ICONWARNING);
}

unsafe fn add_selected_dict_entry(state: &mut AppState) {
    let Some(ref pages) = state.pages else {
        return;
    };
    let idx = SendMessageW(pages.dict_list, 0x100C, WPARAM(usize::MAX), LPARAM(LVNI_SELECTED as isize)).0;
    if idx < 0 || (idx as usize) >= pages.dict_results.len() {
        return;
    }
    let item = pages.dict_results[idx as usize].clone();
    open_add_phrase(state, item.text, item.code.replace(' ', ""), state.hwnd);
}

unsafe fn trigger_import_phrases(state: &mut AppState) {
    if !state.scheme_writable {
        show_warn(state.hwnd, &format!("当前方案为只读：{}", state.scheme_reason));
        return;
    }
    let Some(path) = open_file_dialog(
        state.hwnd,
        "选择外部词库文件 (.txt / .dict.yaml)",
        &[("词库文件 (*.txt;*.yaml)", "*.txt;*.yaml"), ("所有文件 (*.*)", "*.*")],
    ) else {
        return;
    };
    state.push_undo();
    match import_phrases_from_file(&path, &mut state.phrase_repo) {
        Ok(stats) => {
            state.apply_filter_and_sort();
            if let Some(ref pages) = state.pages {
                set_window_text(
                    pages.maint_summary,
                    &format!(
                        "已导入：新增 {}、更新 {}、跳过 {}（请在词库工作台点击保存或 Ctrl+S）。",
                        stats.added, stats.updated, stats.skipped
                    ),
                );
            }
        }
        Err(e) => show_warn(state.hwnd, &format!("导入失败：{e}")),
    }
}

unsafe fn trigger_export_phrases(state: &mut AppState) {
    let Some(path) = save_file_dialog(
        state.hwnd,
        "导出当前个人词库",
        &state.phrase_filename,
        &[("文本词库 (*.txt)", "*.txt"), ("所有文件 (*.*)", "*.*")],
    ) else {
        return;
    };
    match export_phrases_to_file(&path, &state.phrase_repo) {
        Ok(n) => {
            if let Some(ref pages) = state.pages {
                set_window_text(pages.maint_summary, &format!("已成功导出 {n} 条词条。"));
            }
        }
        Err(e) => show_warn(state.hwnd, &format!("导出失败：{e}")),
    }
}

unsafe fn trigger_dedup_phrases(state: &mut AppState) {
    state.push_undo();
    let removed = deduplicate_phrases(state.phrase_repo.entries_mut());
    if removed == 0 {
        state.undo_stack.pop();
        state.dirty = !state.undo_stack.is_empty();
    }
    state.apply_filter_and_sort();
    if let Some(ref pages) = state.pages {
        set_window_text(
            pages.maint_summary,
            &format!("去重完成：清理 {removed} 条同文本同编码重复项。"),
        );
    }
}

unsafe fn trigger_restore_backup(state: &mut AppState) {
    let Some(ref pages) = state.pages else {
        return;
    };
    let sel = SendMessageW(
        pages.maint_backup_list,
        0x100C,
        WPARAM(usize::MAX),
        LPARAM(LVNI_SELECTED as isize),
    )
    .0;
    if sel < 0 || (sel as usize) >= pages.backup_entries.len() {
        show_warn(state.hwnd, "请先在下方列表选中一条备份记录。");
        return;
    }
    let entry = pages.backup_entries[sel as usize].clone();
    let target = if entry.name.ends_with(".groups.json.bak") {
        format!("{}.groups.json", state.phrase_filename)
    } else if entry.name.ends_with("symbols_v.yaml.bak") {
        state.symbols_filename.clone()
    } else if entry.name.ends_with(".custom.yaml.bak") {
        if entry.name.contains("default.custom.yaml") {
            "default.custom.yaml".into()
        } else if entry.name.contains("weasel.custom.yaml") {
            "weasel.custom.yaml".into()
        } else {
            format!("{}.custom.yaml", state.scheme_id)
        }
    } else {
        state.phrase_filename.clone()
    };

    let msg = to_wide(&format!("确定从 {} 还原到 {} 吗？（还原前会自动备份当前文件）", entry.name, target));
    let cap = to_wide("确认还原备份");
    if MessageBoxW(state.hwnd, PCWSTR(msg.as_ptr()), PCWSTR(cap.as_ptr()), MB_YESNO | MB_ICONWARNING) != IDYES {
        return;
    }
    match state.backup_service().restore_file(&entry.path, &target) {
        Ok(()) => {
            state.reattach_rime_dir();
            state.refresh_group_filter_combo();
            state.apply_filter_and_sort();
            switch_to_tab(state, 2);
            state.after_config_written(&format!("已从 {} 还原 {target}", entry.name));
        }
        Err(e) => show_warn(state.hwnd, &format!("还原失败：{e}")),
    }
}

unsafe fn apply_current_symbol_category(state: &mut AppState) {
    let Some(ref mut pages) = state.pages else {
        return;
    };
    let Some(idx) = pages.sym_active_idx else {
        return;
    };
    if idx >= pages.sym_categories.len() {
        return;
    }
    let cat = pages.sym_categories[idx].0.clone();
    let raw = get_window_text(pages.sym_items_edit);
    let items: Vec<String> = raw
        .split_whitespace()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect();
    state.symbols_repo.set_category(&cat, items.clone());
    pages.sym_categories[idx].1 = items;
}

unsafe fn apply_hotkey_from_ui(state: &mut AppState, notify_on_success: bool) -> bool {
    state.hotkey_paused_for_edit = false;
    let Some(ref pages) = state.pages else {
        return false;
    };
    let hwnd_hk_combo = pages.set_hotkey_combo;
    let hwnd_hk_status = pages.set_hotkey_status;
    let hk_en = is_checked(pages.set_hotkey_en);
    let hk_combo = get_window_text(hwnd_hk_combo).trim().to_string();

    if !hk_en {
        if state.hotkey_registered {
            let _ = UnregisterHotKey(state.hwnd, HOTKEY_ID);
            state.hotkey_registered = false;
            state.registered_hotkey_canonical = None;
        }
        state.settings.set_value("hotkey_enabled", json!(false));
        let _ = state.settings.save();
        state.hotkey_status_text = "全局热键已停用".into();
        set_window_text(hwnd_hk_status, &state.hotkey_status_text);
        if notify_on_success {
            state.notify_user("快捷键已更新", "全局热键选词收藏已停用", false);
        }
        return true;
    }

    let parsed = match parse_hotkey(&hk_combo) {
        Ok(p) => p,
        Err(msg) => {
            let err_msg = format!("无效快捷键：{msg}");
            set_window_text(hwnd_hk_status, &err_msg);
            show_warn(state.hwnd, &format!("全局快捷键设置未生效：\n{err_msg}"));
            state.notify_user("快捷键更新失败", &err_msg, true);
            return false;
        }
    };

    let prev_combo = state.settings.hotkey_combo();
    let prev_registered = state.hotkey_registered;
    if state.hotkey_registered {
        let _ = UnregisterHotKey(state.hwnd, HOTKEY_ID);
        state.hotkey_registered = false;
        state.registered_hotkey_canonical = None;
    }

    state.settings.set_value("hotkey_enabled", json!(true));
    state.settings.set_value("hotkey_combo", json!(parsed.canonical));
    register_app_hotkey(state.hwnd, state);

    if state.hotkey_registered {
        let canon = state
            .registered_hotkey_canonical
            .clone()
            .unwrap_or(parsed.canonical);
        state.settings.set_value("hotkey_combo", json!(canon));
        let _ = state.settings.save();
        set_window_text(hwnd_hk_combo, &canon);
        set_window_text(hwnd_hk_status, &state.hotkey_status_text);
        if notify_on_success {
            state.notify_user(
                "快捷键已更新",
                &format!("全局快捷键 {canon} 已核查并生效"),
                false,
            );
        }
        true
    } else {
        let err_msg = state.hotkey_status_text.clone();
        if prev_registered {
            state.settings.set_value("hotkey_combo", json!(prev_combo));
            register_app_hotkey(state.hwnd, state);
            let _ = state.settings.save();
        }
        let ui_msg = if prev_registered && state.hotkey_registered {
            format!("{err_msg}（已保留原热键 {prev_combo}）")
        } else {
            err_msg.clone()
        };
        set_window_text(hwnd_hk_status, &ui_msg);
        show_warn(
            state.hwnd,
            &format!("全局快捷键设置未生效：\n{ui_msg}"),
        );
        state.notify_user("快捷键更新失败", &ui_msg, true);
        false
    }
}

unsafe fn save_settings_form(state: &mut AppState) {
    let Some(ref pages) = state.pages else {
        return;
    };
    let rime_dir = get_window_text(pages.set_rime_dir).trim().to_string();
    let deployer = get_window_text(pages.set_deployer).trim().to_string();
    let backup_dir = get_window_text(pages.set_backup_dir).trim().to_string();
    let keep = get_window_text(pages.set_backup_count)
        .trim()
        .parse::<i64>()
        .unwrap_or(2)
        .clamp(1, 50);
    let auto_deploy = is_checked(pages.set_auto_deploy);
    let autostart = is_checked(pages.set_autostart);
    let tidx = SendMessageW(pages.set_theme, 0x0147, WPARAM(0), LPARAM(0)).0;
    let theme = match tidx {
        1 => "dark",
        2 => "ink",
        _ => "light",
    };

    if rime_dir != state.settings.rime_dir() {
        let _ = state.settings.set_rime_dir_manual(&rime_dir);
    }
    state.settings.set_value("deployer_path", json!(deployer));
    let _ = state.settings.set_backup_dir(&backup_dir);
    state.settings.set_value("backup_count", json!(keep));
    state.settings.set_value("auto_deploy", json!(auto_deploy));
    let _ = state.settings.set_theme(theme);
    let _ = set_autostart_enabled(autostart);

    let hk_ok = apply_hotkey_from_ui(state, false);

    state.reattach_rime_dir();
    state.refresh_group_filter_combo();
    state.apply_filter_and_sort();
    apply_theme_to_window(state, theme);
    state.scheme_reason = "已保存全部设置".into();
    state.refresh_status();
    if hk_ok {
        state.notify_user("设置已保存", "全部设置已保存并生效。", false);
    }
}

unsafe fn apply_theme_to_all_controls(state: &AppState) {
    let ux = if state.theme.palette.is_dark {
        Some("DarkMode_Explorer")
    } else {
        Some("Explorer")
    };
    state.theme.apply_titlebar(state.hwnd);
    apply_lv_theme(state.hwnd_list, &state.theme);
    set_ux_theme(state.hwnd_list, ux, None);
    set_ux_theme(state.hwnd_nav, ux, None);
    SendMessageW(
        state.hwnd_list,
        0x0030,
        WPARAM(state.theme.font_ui.0 as usize),
        LPARAM(1),
    );
    SendMessageW(
        state.hwnd_nav,
        0x0030,
        WPARAM(state.theme.font_ui.0 as usize),
        LPARAM(1),
    );

    for ctrl in [
        state.hwnd_search,
        state.hwnd_deploy,
        state.hwnd_group_filter,
        state.hwnd_btn_group,
        state.hwnd_btn_add,
        state.hwnd_btn_edit,
        state.hwnd_btn_del,
        state.hwnd_btn_autogroup,
        state.hwnd_btn_save,
        state.hwnd_btn_undo,
        state.hwnd_btn_palette,
        state.hwnd_banner_text,
        state.hwnd_banner_deploy,
    ] {
        SendMessageW(ctrl, 0x0030, WPARAM(state.theme.font_ui.0 as usize), LPARAM(0));
        set_ux_theme(ctrl, ux, None);
    }
    SendMessageW(
        state.hwnd_title,
        0x0030,
        WPARAM(state.theme.font_title.0 as usize),
        LPARAM(0),
    );
    SendMessageW(
        state.hwnd_status,
        0x0030,
        WPARAM(state.theme.font_ui.0 as usize),
        LPARAM(0),
    );
    SendMessageW(
        state.hwnd_status_right,
        0x0030,
        WPARAM(state.theme.font_ui.0 as usize),
        LPARAM(0),
    );
    if let Some(ref pages) = state.pages {
        pages.apply_theme(&state.theme);
    }
}

unsafe fn apply_theme_to_window(state: &mut AppState, theme_name: &str) {
    state.theme.update_palette(theme_name);
    apply_theme_to_all_controls(state);
    let _ = RedrawWindow(
        state.hwnd,
        None,
        None,
        RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW | RDW_FRAME,
    );
}

unsafe fn open_diagnostics(state: &AppState) {
    let mem = process_memory_mb();
    let issues = input_environment_health_check(&state.rime_dir, &state.scheme_id);
    let deployer = detect_deployer_path(&state.settings.deployer_path())
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "未探测到".into());
    let dict_cnt = state.dict_index.as_ref().map(|d| d.entry_count()).unwrap_or(0);
    let issue_lines = if issues.is_empty() {
        "  无异常（首字中文/退格环境健康）".into()
    } else {
        issues
            .iter()
            .map(|it| format!("  - [{}] {}：{}", it.id, it.title, it.detail))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let report = format!(
        "RIME 配置小工具 v{} 输入环境诊断报告\n\
        ----------------------------------------\n\
        Rime 目录：{}\n\
        当前方案：{}（可写={}，{}）\n\
        部署程序：{}\n\
        个人词条数：{}\n\
        SQLite 索引条目：{}\n\
        进程私有内存：{:.2} MB（工作集 {:.2} MB）\n\
        \n输入环境体检：\n{}",
        env!("CARGO_PKG_VERSION"),
        state.rime_dir.display(),
        state.scheme_label,
        state.scheme_writable,
        state.scheme_reason,
        deployer,
        state.phrase_repo.entries().len(),
        dict_cnt,
        mem.private_mb,
        mem.working_set_mb,
        issue_lines
    );
    show_diagnostics_dialog(state.hwnd, report, &state.settings.theme());
}

unsafe fn apply_phrase_dialog_output(
    state: &mut AppState,
    old_key: Option<&str>,
    out: super::phrase_dialog::PhraseDialogOutput,
) {
    state.push_undo();
    let mut iter = out.entries.iter();
    if let (Some(ok_key), Some((primary_code, primary_weight))) = (old_key, iter.next()) {
        state.phrase_repo.update_entry(
            ok_key,
            out.text.clone(),
            primary_code.clone(),
            *primary_weight,
        );
        let new_primary_key = format!("{}\t{}", out.text, primary_code);
        state.groups.rekey_entry(ok_key, &new_primary_key);
        state.groups.set_group(&new_primary_key, &out.group);
    }

    if !out.removed_codes.is_empty() {
        let rm_keys: HashSet<String> = out
            .removed_codes
            .iter()
            .map(|c| format!("{}\t{}", out.text, c))
            .collect();
        state.phrase_repo.delete_by_keys(&rm_keys);
        for k in &rm_keys {
            state.groups.remove_entry(k);
        }
    }

    let start_idx = if old_key.is_some() { 1 } else { 0 };
    for (code, weight) in out.entries.iter().skip(start_idx) {
        state
            .phrase_repo
            .upsert(out.text.clone(), code.clone(), *weight);
        let key = format!("{}\t{}", out.text, code);
        state.groups.set_group(&key, &out.group);
    }

    state.refresh_group_filter_combo();
    state.apply_filter_and_sort();
    if state.scheme_writable {
        match state.save_all() {
            Ok(()) => {
                let msg = if out.entries.len() > 1 {
                    format!(
                        "已备份并写入「{}」共 {} 组编码",
                        out.text,
                        out.entries.len()
                    )
                } else {
                    format!("已备份并保存「{}」", out.text)
                };
                state.after_config_written(&msg);
            }
            Err(e) => show_warn(state.hwnd, &e),
        }
    }
}

unsafe fn open_add_phrase(state: &mut AppState, text: String, code: String, owner: HWND) {
    if state.capture_dialog_open {
        return;
    }
    state.capture_dialog_open = true;
    let input = PhraseDialogInput {
        mode: PhraseDialogMode::Add,
        initial_text: text,
        initial_code: code,
        initial_weight: 1,
        initial_group: if state.active_group == "全部" {
            "未分组".into()
        } else {
            state.active_group.clone()
        },
        existing_groups: state.groups.state.groups.clone(),
        all_phrases: state.phrase_repo.entries().to_vec(),
        dict_index: state.dict_index.as_ref(),
        theme_name: state.settings.theme(),
    };
    let result = show_phrase_dialog(owner, input);
    state.capture_dialog_open = false;
    if let Some(out) = result {
        apply_phrase_dialog_output(state, None, out);
    }
}

unsafe fn open_edit_selected(state: &mut AppState) {
    let selected = state.selected_phrase_indices();
    let Some(&idx) = selected.first() else {
        return;
    };
    let p = state.phrase_repo.entries()[idx].clone();
    let old_key = p.key();
    let old_group = state.groups.group_of(&old_key).to_string();
    let input = PhraseDialogInput {
        mode: PhraseDialogMode::Edit,
        initial_text: p.text,
        initial_code: p.code,
        initial_weight: p.weight,
        initial_group: old_group,
        existing_groups: state.groups.state.groups.clone(),
        all_phrases: state.phrase_repo.entries().to_vec(),
        dict_index: state.dict_index.as_ref(),
        theme_name: state.settings.theme(),
    };
    if let Some(out) = show_phrase_dialog(state.hwnd, input) {
        apply_phrase_dialog_output(state, Some(&old_key), out);
    }
}

unsafe fn pin_selected_to_top(state: &mut AppState) {
    let selected = state.selected_phrase_indices();
    if selected.is_empty() {
        return;
    }
    state.push_undo();
    for idx in selected {
        let p = &mut state.phrase_repo.entries_mut()[idx];
        p.weight = p.weight.max(100);
    }
    state.apply_filter_and_sort();
}

unsafe fn trigger_delete_selected(state: &mut AppState) {
    let selected = state.selected_phrase_indices();
    if selected.is_empty() {
        return;
    }
    let prompt = to_wide(&format!("确定删除选中的 {} 条词条吗？（保存前可随时 Ctrl+Z 撤销）", selected.len()));
    let cap = to_wide("确认删除");
    if MessageBoxW(state.hwnd, PCWSTR(prompt.as_ptr()), PCWSTR(cap.as_ptr()), MB_YESNO | MB_ICONWARNING) != IDYES {
        return;
    }
    let keys: HashSet<String> = selected
        .iter()
        .map(|&i| state.phrase_repo.entries()[i].key())
        .collect();
    state.push_undo();
    state.phrase_repo.delete_by_keys(&keys);
    for k in &keys {
        state.groups.remove_entry(k);
    }
    state.apply_filter_and_sort();
}

unsafe fn trigger_auto_group(state: &mut AppState) {
    let snapshot = state.phrase_repo.entries().to_vec();
    let count = state.groups.auto_group_phrases(&snapshot);
    if count > 0 {
        state.dirty = true;
    }
    state.refresh_group_filter_combo();
    state.scheme_reason = format!("自动分组完成：本次归类 {count} 条未分组词条（点击保存生效）");
    state.apply_filter_and_sort();
}

unsafe fn trigger_save(state: &mut AppState) {
    match state.save_all() {
        Ok(()) => state.after_config_written("已备份并保存词库"),
        Err(err) => show_warn(state.hwnd, &err),
    }
}

unsafe fn trigger_undo(state: &mut AppState) {
    if let Some(prev) = state.undo_stack.pop() {
        state.phrase_repo.restore_snapshot(prev);
        state.dirty = !state.undo_stack.is_empty();
        if state.scheme_writable {
            if let Err(e) = state.save_all() {
                show_warn(state.hwnd, &e);
            }
        }
        state.scheme_reason = "已撤销上一步编辑".into();
        state.apply_filter_and_sort();
    }
}

unsafe fn show_group_manage_menu(hwnd: HWND, state: &AppState) {
    let Ok(menu) = CreatePopupMenu() else {
        return;
    };
    let w_new = to_wide("新建分组...");
    let _ = AppendMenuW(menu, MF_STRING, ID_GRP_NEW, PCWSTR(w_new.as_ptr()));
    if state.active_group != "全部" && state.active_group != "未分组" {
        let w_ren = to_wide(&format!("重命名「{}」...", state.active_group));
        let w_del = to_wide(&format!("删除分组「{}」", state.active_group));
        let _ = AppendMenuW(menu, MF_STRING, ID_GRP_RENAME, PCWSTR(w_ren.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, ID_GRP_DELETE, PCWSTR(w_del.as_ptr()));
    }
    let mut pt = Default::default();
    let _ = GetCursorPos(&mut pt);
    let _ = TrackPopupMenu(menu, TPM_LEFTALIGN, pt.x, pt.y, 0, hwnd, None);
    let _ = DestroyMenu(menu);
}

unsafe fn trigger_new_group(state: &mut AppState) {
    let Some(name) = prompt_text_input(
        state.hwnd,
        "新建分组",
        "请输入新分组名称：",
        "",
        &state.settings.theme(),
    ) else {
        return;
    };
    if state.groups.add_group(&name) {
        state.active_group = name;
        state.dirty = true;
        state.refresh_group_filter_combo();
        state.apply_filter_and_sort();
    } else {
        show_warn(state.hwnd, "分组名称无效或已存在。");
    }
}

unsafe fn trigger_rename_group(state: &mut AppState) {
    let old = state.active_group.clone();
    if old == "全部" || old == "未分组" {
        return;
    }
    let Some(new_name) = prompt_text_input(
        state.hwnd,
        "重命名分组",
        &format!("将分组「{old}」重命名为："),
        &old,
        &state.settings.theme(),
    ) else {
        return;
    };
    if state.groups.rename_group(&old, &new_name) {
        state.active_group = new_name;
        state.dirty = true;
        state.refresh_group_filter_combo();
        state.apply_filter_and_sort();
    } else {
        show_warn(state.hwnd, "重命名失败：目标名称无效或已存在。");
    }
}

unsafe fn trigger_delete_group(state: &mut AppState) {
    let target = state.active_group.clone();
    if target == "全部" || target == "未分组" {
        return;
    }
    let msg = to_wide(&format!(
        "确定删除分组「{target}」吗？该组内词条将恢复为“未分组”，词条本身不会被删除。"
    ));
    let cap = to_wide("删除分组");
    if MessageBoxW(state.hwnd, PCWSTR(msg.as_ptr()), PCWSTR(cap.as_ptr()), MB_YESNO | MB_ICONWARNING) == IDYES
        && state.groups.delete_group(&target)
    {
        state.active_group = "全部".into();
        state.dirty = true;
        state.refresh_group_filter_combo();
        state.apply_filter_and_sort();
    }
}

unsafe fn move_selected_to_group_index(state: &mut AppState, idx: usize) {
    let selected = state.selected_phrase_indices();
    if selected.is_empty() {
        return;
    }
    let target_group = if idx == 0 {
        "未分组".to_string()
    } else if let Some(g) = state.groups.state.groups.get(idx - 1) {
        g.clone()
    } else {
        return;
    };
    let count = selected.len();
    for pi in selected {
        let key = state.phrase_repo.entries()[pi].key();
        state.groups.set_group(&key, &target_group);
    }
    state.dirty = true;
    state.scheme_reason = format!("已将 {count} 条词条移至「{target_group}」（点击保存生效）");
    state.refresh_group_filter_combo();
    state.apply_filter_and_sort();
}

unsafe fn run_health_check_ui(state: &mut AppState) {
    let issues = input_environment_health_check(&state.rime_dir, &state.scheme_id);
    if issues.is_empty() {
        let msg = to_wide("未发现首字默认英文、错位 global_ascii 或双退格风险，当前输入环境健康。");
        let cap = to_wide("输入环境体检");
        MessageBoxW(state.hwnd, PCWSTR(msg.as_ptr()), PCWSTR(cap.as_ptr()), MB_OK | MB_ICONINFORMATION);
        return;
    }
    let summary: String = issues
        .iter()
        .enumerate()
        .map(|(i, it)| format!("{}. {}\n   {}", i + 1, it.title, it.detail))
        .collect::<Vec<_>>()
        .join("\n\n");
    let prompt = to_wide(&format!(
        "发现 {} 项输入环境问题：\n\n{}\n\n是否立即备份并一键修复全部问题？",
        issues.len(),
        summary
    ));
    let cap = to_wide("输入环境体检");
    if MessageBoxW(state.hwnd, PCWSTR(prompt.as_ptr()), PCWSTR(cap.as_ptr()), MB_YESNO | MB_ICONWARNING) == IDYES {
        let backup = state.backup_service();
        for it in &issues {
            if let Err(e) = apply_health_fix(&state.rime_dir, &state.scheme_id, it.id, &backup) {
                show_warn(state.hwnd, &format!("修复 {} 失败：{e}", it.title));
                return;
            }
        }
        state.after_config_written("已完成输入环境一键修复，请部署生效");
        if state.active_tab == 2 {
            switch_to_tab(state, 2);
        }
    }
}

unsafe fn open_command_palette(state: &mut AppState) {
    let act = show_command_palette(
        state.hwnd,
        state.phrase_repo.entries(),
        state.dict_index.as_ref(),
        &state.settings.theme(),
    );
    let Some(action) = act else {
        return;
    };
    match action {
        PaletteAction::SwitchTab(tab) => switch_to_tab(state, tab),
        PaletteAction::NewPhrase(text, code) => {
            switch_to_tab(state, 0);
            open_add_phrase(state, text, code, state.hwnd);
        }
        PaletteAction::EditPhraseByKey(key) => {
            switch_to_tab(state, 0);
            if let Some(pos) = state.phrase_repo.entries().iter().position(|p| p.key() == key) {
                let p = state.phrase_repo.entries()[pos].clone();
                let old_group = state.groups.group_of(&key).to_string();
                let input = PhraseDialogInput {
                    mode: PhraseDialogMode::Edit,
                    initial_text: p.text,
                    initial_code: p.code,
                    initial_weight: p.weight,
                    initial_group: old_group,
                    existing_groups: state.groups.state.groups.clone(),
                    all_phrases: state.phrase_repo.entries().to_vec(),
                    dict_index: state.dict_index.as_ref(),
                    theme_name: state.settings.theme(),
                };
                if let Some(out) = show_phrase_dialog(state.hwnd, input) {
                    apply_phrase_dialog_output(state, Some(&key), out);
                }
            }
        }
        PaletteAction::SaveAll => trigger_save(state),
        PaletteAction::Deploy => state.start_background_deploy(),
        PaletteAction::RunHealthCheck => run_health_check_ui(state),
        PaletteAction::AutoGroup => trigger_auto_group(state),
        PaletteAction::CycleTheme => {
            let next = match state.settings.theme().as_str() {
                "light" => "dark",
                "dark" => "ink",
                _ => "light",
            };
            let _ = state.settings.set_theme(next);
            apply_theme_to_window(state, next);
        }
    }
}

unsafe fn build_child_controls(hwnd: HWND, state: &mut AppState) {
    let lb_cls = to_wide("LISTBOX");
    let st_cls = to_wide("STATIC");
    let ed_cls = to_wide("EDIT");
    let bt_cls = to_wide("BUTTON");
    let cb_cls = to_wide("COMBOBOX");
    let lv_cls = to_wide("SysListView32");

    // LBS_NOTIFY (0x0001) | LBS_OWNERDRAWFIXED (0x0010) | LBS_HASSTRINGS (0x0040) — 无 WS_BORDER，由父窗绘制柔和分割线
    state.hwnd_nav = CreateWindowExW(
        Default::default(),
        PCWSTR(lb_cls.as_ptr()),
        PCWSTR::null(),
        WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x0051),
        0, 0, 180, 500,
        hwnd,
        HMENU(ID_NAV_LIST as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();

    for item in NAV_ITEMS {
        let w = to_wide(item);
        SendMessageW(state.hwnd_nav, 0x0180, WPARAM(0), LPARAM(w.as_ptr() as isize));
    }
    SendMessageW(state.hwnd_nav, 0x0186, WPARAM(0), LPARAM(0));

    let title_w = to_wide("词库工作台");
    state.hwnd_title = CreateWindowExW(
        Default::default(),
        PCWSTR(st_cls.as_ptr()),
        PCWSTR(title_w.as_ptr()),
        WS_CHILD | WS_VISIBLE,
        0, 0, 200, 32,
        hwnd,
        HMENU(ID_TITLE_LABEL as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();

    state.hwnd_search = CreateWindowExW(
        WS_EX_CLIENTEDGE,
        PCWSTR(ed_cls.as_ptr()),
        PCWSTR::null(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        0, 0, 320, 28,
        hwnd,
        HMENU(ID_SEARCH_EDIT as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();
    set_edit_placeholder(state.hwnd_search, "搜索词条、编码或分组 (Ctrl+F)...");

    let mk_btn = |label: &str, id: usize| {
        let w = to_wide(label);
        CreateWindowExW(
            Default::default(),
            PCWSTR(bt_cls.as_ptr()),
            PCWSTR(w.as_ptr()),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            0, 0, 90, 28,
            hwnd,
            HMENU(id as _),
            HINSTANCE::default(),
            None,
        )
        .unwrap_or_default()
    };

    state.hwnd_deploy = mk_btn("重新部署", ID_BTN_DEPLOY);
    state.hwnd_group_filter = CreateWindowExW(
        Default::default(),
        PCWSTR(cb_cls.as_ptr()),
        PCWSTR::null(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x0003),
        0, 0, 140, 200,
        hwnd,
        HMENU(ID_CB_GROUP_FILTER as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();

    state.hwnd_btn_group = mk_btn("分组...", ID_BTN_GROUP_MENU);
    state.hwnd_btn_add = mk_btn("+ 新增", ID_BTN_ADD);
    state.hwnd_btn_edit = mk_btn("编辑/调序", ID_BTN_EDIT);
    state.hwnd_btn_del = mk_btn("删除", ID_BTN_DELETE);
    state.hwnd_btn_autogroup = mk_btn("自动分组", ID_BTN_AUTOGROUP);
    let save_w = to_wide("保存");
    state.hwnd_btn_save = CreateWindowExW(
        Default::default(),
        PCWSTR(bt_cls.as_ptr()),
        PCWSTR(save_w.as_ptr()),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x000B),
        0, 0, 72, 28,
        hwnd,
        HMENU(ID_BTN_SAVE as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();
    state.hwnd_btn_undo = mk_btn("撤销", ID_BTN_UNDO);
    state.hwnd_btn_palette = mk_btn("Ctrl+K 直达", ID_BTN_PALETTE);

    let banner_w = to_wide("改动已写入词库或配置，尚未重新部署使其生效。");
    state.hwnd_banner_text = CreateWindowExW(
        Default::default(),
        PCWSTR(st_cls.as_ptr()),
        PCWSTR(banner_w.as_ptr()),
        WS_CHILD,
        0, 0, 400, 26,
        hwnd,
        HMENU(ID_BANNER_TEXT as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();
    let banner_btn_w = to_wide("立即部署");
    state.hwnd_banner_deploy = CreateWindowExW(
        Default::default(),
        PCWSTR(bt_cls.as_ptr()),
        PCWSTR(banner_btn_w.as_ptr()),
        WS_CHILD | WS_TABSTOP | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x000B),
        0, 0, 90, 26,
        hwnd,
        HMENU(ID_BANNER_DEPLOY as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();

    state.hwnd_list = CreateWindowExW(
        WS_EX_CLIENTEDGE,
        PCWSTR(lv_cls.as_ptr()),
        PCWSTR::null(),
        WS_CHILD
            | WS_VISIBLE
            | WS_VSCROLL
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                LVS_REPORT | LVS_OWNERDATA | LVS_SHOWSELALWAYS,
            ),
        0, 0, 700, 500,
        hwnd,
        HMENU(ID_PHRASE_LIST as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();

    let ex_style = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER;
    SendMessageW(
        state.hwnd_list,
        LVM_SETEXTENDEDLISTVIEWSTYLE,
        WPARAM(ex_style as usize),
        LPARAM(ex_style as isize),
    );
    let dpi = GetDpiForWindow(hwnd).max(96) as i32;
    state.list_himl = create_row_height_imagelist((28 * dpi + 48) / 96);
    SendMessageW(
        state.hwnd_list,
        LVM_SETIMAGELIST,
        WPARAM(LVSIL_SMALL as usize),
        LPARAM(state.list_himl.0),
    );
    apply_lv_theme(state.hwnd_list, &state.theme);

    for (idx, (col_name, width)) in [("文本", 280), ("编码", 240), ("权重", 100), ("分组", 160)]
        .iter()
        .enumerate()
    {
        let mut col_w = to_wide(col_name);
        let col = LVCOLUMNW {
            mask: LVCF_FMT | LVCF_WIDTH | LVCF_TEXT,
            fmt: LVCFMT_LEFT,
            cx: *width,
            pszText: PWSTR(col_w.as_mut_ptr()),
            ..Default::default()
        };
        SendMessageW(
            state.hwnd_list,
            LVM_INSERTCOLUMNW,
            WPARAM(idx),
            LPARAM((&col as *const LVCOLUMNW) as isize),
        );
    }

    state.hwnd_status = CreateWindowExW(
        Default::default(),
        PCWSTR(st_cls.as_ptr()),
        PCWSTR::null(),
        WS_CHILD | WS_VISIBLE,
        0, 0, 400, 24,
        hwnd,
        HMENU(ID_STATUS_LABEL as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();

    // SS_RIGHT = 0x0002
    state.hwnd_status_right = CreateWindowExW(
        Default::default(),
        PCWSTR(st_cls.as_ptr()),
        PCWSTR::null(),
        WS_CHILD | WS_VISIBLE | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x0002),
        0, 0, 400, 24,
        hwnd,
        HMENU(ID_STATUS_RIGHT_LABEL as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();

    for ctrl in [
        state.hwnd_nav,
        state.hwnd_search,
        state.hwnd_deploy,
        state.hwnd_group_filter,
        state.hwnd_btn_group,
        state.hwnd_btn_add,
        state.hwnd_btn_edit,
        state.hwnd_btn_del,
        state.hwnd_btn_autogroup,
        state.hwnd_btn_save,
        state.hwnd_btn_undo,
        state.hwnd_btn_palette,
        state.hwnd_banner_text,
        state.hwnd_banner_deploy,
        state.hwnd_list,
        state.hwnd_status,
        state.hwnd_status_right,
    ] {
        SendMessageW(ctrl, 0x0030, WPARAM(state.theme.font_ui.0 as usize), LPARAM(1));
    }
    SendMessageW(
        state.hwnd_title,
        0x0030,
        WPARAM(state.theme.font_title.0 as usize),
        LPARAM(1),
    );
}

unsafe fn layout_children(hwnd: HWND, state: &AppState) {
    let mut rc = RECT::default();
    if GetClientRect(hwnd, &mut rc).is_err() {
        return;
    }
    let dpi = GetDpiForWindow(hwnd).max(96);
    let s = |v: i32| (v * dpi as i32 + 48) / 96;
    let w = (rc.right - rc.left).max(s(640));
    let h = (rc.bottom - rc.top).max(s(440));
    let pad = s(12);
    let nav_w = s(168);
    let top_h = s(30);
    let bar_h = s(28);
    let status_h = s(22);
    let content_x = nav_w + pad * 2;
    let content_w = (w - content_x - pad).max(s(360));

    let _ = MoveWindow(state.hwnd_nav, pad, pad, nav_w, h - pad * 2, true);
    let _ = MoveWindow(state.hwnd_title, content_x, pad, s(160), top_h, true);
    let deploy_w = s(98);
    let palette_w = s(106);
    let search_w = (content_w - s(168) - deploy_w - palette_w - s(20)).max(s(160));
    let _ = MoveWindow(state.hwnd_search, content_x + s(168), pad + s(1), search_w, s(28), true);
    let _ = MoveWindow(
        state.hwnd_btn_palette,
        content_x + content_w - deploy_w - palette_w - s(8),
        pad + s(1),
        palette_w,
        s(28),
        true,
    );
    let _ = MoveWindow(
        state.hwnd_deploy,
        content_x + content_w - deploy_w,
        pad + s(1),
        deploy_w,
        s(28),
        true,
    );

    let mut body_y = pad + top_h + s(10);
    if state.pending_deploy {
        let _ = MoveWindow(
            state.hwnd_banner_text,
            content_x,
            body_y + s(3),
            content_w - s(102),
            s(22),
            true,
        );
        let _ = MoveWindow(
            state.hwnd_banner_deploy,
            content_x + content_w - s(94),
            body_y,
            s(94),
            s(26),
            true,
        );
        body_y += s(32);
    }

    if state.active_tab == 0 {
        let _ = MoveWindow(state.hwnd_group_filter, content_x, body_y, s(126), s(200), true);
        let mut bx = content_x + s(132);
        for (btn, bw) in [
            (state.hwnd_btn_group, s(66)),
            (state.hwnd_btn_add, s(74)),
            (state.hwnd_btn_edit, s(86)),
            (state.hwnd_btn_del, s(62)),
            (state.hwnd_btn_autogroup, s(80)),
            (state.hwnd_btn_save, s(66)),
            (state.hwnd_btn_undo, s(64)),
        ] {
            let _ = MoveWindow(btn, bx, body_y, bw, bar_h, true);
            bx += bw + s(6);
        }
        let list_y = body_y + bar_h + s(8);
        let list_h = (h - list_y - status_h - pad * 2).max(s(120));
        let _ = MoveWindow(state.hwnd_list, content_x, list_y, content_w, list_h, true);
        let last_col_w = (content_w - s(645)).max(s(120));
        SendMessageW(
            state.hwnd_list,
            LVM_SETCOLUMNWIDTH,
            WPARAM(3),
            LPARAM(last_col_w as isize),
        );
    } else if let Some(ref pages) = state.pages {
        pages.layout(
            RECT {
                left: content_x,
                top: body_y,
                right: content_x + content_w,
                bottom: h - status_h - pad * 2,
            },
            dpi,
        );
    }

    let left_w = content_w / 2;
    let status_y = h - status_h - pad + s(4);
    let _ = MoveWindow(state.hwnd_status, content_x, status_y, left_w, status_h, true);
    let _ = MoveWindow(
        state.hwnd_status_right,
        content_x + left_w + s(8),
        status_y,
        content_w - left_w - s(8),
        status_h,
        true,
    );
}

unsafe fn show_list_context_menu(hwnd: HWND, state: &AppState) {
    let Ok(menu) = CreatePopupMenu() else {
        return;
    };
    for (id, label) in [
        (ID_CTX_EDIT, "编辑 / 多编码调序"),
        (ID_CTX_PIN_TOP, "一键置顶权重 (+100)"),
        (ID_CTX_ADD, "新增词条"),
        (ID_CTX_DELETE, "删除选中词条"),
    ] {
        let w = to_wide(label);
        let _ = AppendMenuW(menu, MF_STRING, id, PCWSTR(w.as_ptr()));
    }
    if let Ok(sub) = CreatePopupMenu() {
        let w_ung = to_wide("未分组");
        let _ = AppendMenuW(sub, MF_STRING, ID_CTX_MOVE_BASE, PCWSTR(w_ung.as_ptr()));
        for (i, g) in state.groups.state.groups.iter().enumerate() {
            let gw = to_wide(g);
            let _ = AppendMenuW(sub, MF_STRING, ID_CTX_MOVE_BASE + 1 + i, PCWSTR(gw.as_ptr()));
        }
        let w_move = to_wide("移至分组");
        let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, PCWSTR(w_move.as_ptr()));
    }
    let mut pt = Default::default();
    let _ = GetCursorPos(&mut pt);
    let _ = TrackPopupMenu(menu, TPM_LEFTALIGN, pt.x, pt.y, 0, hwnd, None);
    let _ = DestroyMenu(menu);
}

unsafe fn add_tray_icon(hwnd: HWND, state: &mut AppState) {
    let dpi = GetDpiForWindow(hwnd).max(96);
    let sm = GetSystemMetricsForDpi(SM_CXSMICON, dpi).max(16);
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY_ICON,
        hIcon: load_app_icon(sm),
        ..Default::default()
    };
    let tip = to_wide(&format!("RIME 配置小工具 v{}", env!("CARGO_PKG_VERSION")));
    let copy_len = tip.len().min(nid.szTip.len());
    nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);
    state.tray_added = Shell_NotifyIconW(NIM_ADD, &nid).as_bool();
}

unsafe fn remove_tray_icon(hwnd: HWND, state: &mut AppState) {
    if !state.tray_added {
        return;
    }
    let nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    };
    let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    state.tray_added = false;
}

unsafe fn show_tray_menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else {
        return;
    };
    let show_w = to_wide("打开主窗口");
    let deploy_w = to_wide("立即重新部署");
    let exit_w = to_wide("退出");
    let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_SHOW, PCWSTR(show_w.as_ptr()));
    let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_DEPLOY, PCWSTR(deploy_w.as_ptr()));
    let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_EXIT, PCWSTR(exit_w.as_ptr()));
    let mut pt = Default::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let _ = TrackPopupMenu(
        menu,
        TPM_LEFTALIGN | TPM_BOTTOMALIGN,
        pt.x,
        pt.y,
        0,
        hwnd,
        None,
    );
    let _ = DestroyMenu(menu);
}

unsafe fn restore_and_focus(hwnd: HWND) {
    let _ = ShowWindow(hwnd, SW_RESTORE);
    let _ = ShowWindow(hwnd, SW_SHOW);
    let _ = SetForegroundWindow(hwnd);
}

unsafe fn register_app_hotkey(hwnd: HWND, state: &mut AppState) {
    state.hotkey_registered = false;
    state.registered_hotkey_canonical = None;
    if !state.settings.hotkey_enabled() {
        state.hotkey_status_text = "全局热键已停用".into();
        return;
    }
    let combo = state.settings.hotkey_combo();
    let parsed = match parse_hotkey(&combo) {
        Ok(p) => p,
        Err(msg) => {
            state.hotkey_status_text = format!("无效快捷键：{msg}");
            return;
        }
    };
    if RegisterHotKey(hwnd, HOTKEY_ID, parsed.mods, parsed.vk).is_ok() {
        state.hotkey_registered = true;
        state.registered_hotkey_canonical = Some(parsed.canonical.clone());
        state.hotkey_status_text = format!("已生效：{}（全局无冲突）", parsed.canonical);
    } else {
        let err = GetLastError();
        if err == ERROR_HOTKEY_ALREADY_REGISTERED {
            state.hotkey_status_text = format!(
                "冲突：{} 已被其他程序或系统占用，请更换组合",
                parsed.canonical
            );
        } else {
            state.hotkey_status_text = format!(
                "注册失败：{}（系统错误 {}）",
                parsed.canonical, err.0
            );
        }
    }
}
