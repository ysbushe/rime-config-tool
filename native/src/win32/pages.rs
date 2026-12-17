use std::path::PathBuf;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::Controls::{
    HIMAGELIST, LVCFMT_LEFT, LVCF_FMT, LVCF_TEXT, LVCF_WIDTH, LVCOLUMNW, LVIF_TEXT, LVITEMW,
    LVM_DELETEALLITEMS, LVM_INSERTCOLUMNW, LVM_INSERTITEMW, LVM_SETBKCOLOR,
    LVM_SETCOLUMNWIDTH, LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETIMAGELIST, LVM_SETITEMTEXTW,
    LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR, LVSIL_SMALL, LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT,
    LVS_REPORT, LVS_SHOWSELALWAYS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, MoveWindow, SendMessageW, ShowWindow, HMENU, SW_HIDE, SW_SHOW, WS_BORDER,
    WS_CHILD, WS_EX_CLIENTEDGE, WS_TABSTOP, WS_VSCROLL,
};

use crate::core::autostart::is_autostart_enabled;
use crate::core::backup::BackupEntry;
use crate::core::dict_index::DictCandidate;
use crate::core::patch::{HealthIssue, InputHabits};
use crate::core::settings::Settings;
use crate::core::symbols::SymbolsRepo;

use super::theme::ThemeResources;
use super::{
    create_row_height_imagelist, destroy_imagelist, get_window_text, set_edit_placeholder,
    set_ux_theme, set_window_text, to_wide,
};

// Page 1: 词典中心 (1100..1199)
pub const ID_DICT_SEARCH: usize = 1101;
pub const ID_DICT_REBUILD: usize = 1102;
pub const ID_DICT_ADD_PHRASE: usize = 1103;
pub const ID_DICT_LIST: usize = 1104;
pub const ID_DICT_INFO: usize = 1105;
pub const ID_DICT_SOURCE_FILTER: usize = 1106;

// Page 2: 词库维护 (1200..1299)
pub const ID_MAINT_HEALTH_RUN: usize = 1201;
pub const ID_MAINT_HEALTH_FIX: usize = 1202;
pub const ID_MAINT_HEALTH_BOX: usize = 1203;
pub const ID_MAINT_IMPORT: usize = 1204;
pub const ID_MAINT_EXPORT: usize = 1205;
pub const ID_MAINT_DEDUP: usize = 1206;
pub const ID_MAINT_CLEAN_CACHE: usize = 1207;
pub const ID_MAINT_BACKUP_NOW: usize = 1208;
pub const ID_MAINT_RESTORE: usize = 1209;
pub const ID_MAINT_OPEN_BAK_DIR: usize = 1210;
pub const ID_MAINT_BACKUP_LIST: usize = 1211;
pub const ID_MAINT_SUMMARY: usize = 1212;

// Page 3: 输入习惯 (1300..1399)
pub const ID_HABIT_PAGE_SIZE: usize = 1301;
pub const ID_HABIT_USER_DICT: usize = 1302;
pub const ID_HABIT_DEF_CHINESE: usize = 1303;
pub const ID_HABIT_INLINE_PREEDIT: usize = 1304;
pub const ID_HABIT_SHIFT_L: usize = 1305;
pub const ID_HABIT_SAVE: usize = 1306;
pub const ID_HABIT_RELOAD: usize = 1307;
pub const ID_HABIT_HINT: usize = 1308;

// Page 4: 符号管理 (1400..1499)
pub const ID_SYM_CAT_LIST: usize = 1401;
pub const ID_SYM_NEW_NAME: usize = 1402;
pub const ID_SYM_ADD_CAT: usize = 1403;
pub const ID_SYM_DEL_CAT: usize = 1404;
pub const ID_SYM_ITEMS_EDIT: usize = 1405;
pub const ID_SYM_APPLY_CAT: usize = 1406;
pub const ID_SYM_SAVE: usize = 1407;

// Page 5: 设置与诊断 (1500..1599)
pub const ID_SET_RIME_DIR: usize = 1501;
pub const ID_SET_BROWSE_RIME: usize = 1502;
pub const ID_SET_DETECT_RIME: usize = 1503;
pub const ID_SET_OPEN_RIME: usize = 1504;
pub const ID_SET_DEPLOYER: usize = 1505;
pub const ID_SET_DETECT_DEPLOYER: usize = 1506;
pub const ID_SET_BACKUP_DIR: usize = 1507;
pub const ID_SET_BROWSE_BACKUP: usize = 1508;
pub const ID_SET_BACKUP_COUNT: usize = 1509;
pub const ID_SET_AUTO_DEPLOY: usize = 1510;
pub const ID_SET_HOTKEY_EN: usize = 1511;
pub const ID_SET_HOTKEY_COMBO: usize = 1512;
pub const ID_SET_AUTOSTART: usize = 1513;
pub const ID_SET_THEME: usize = 1514;
pub const ID_SET_SAVE: usize = 1515;
pub const ID_SET_DIAG: usize = 1516;
pub const ID_SET_UPDATE: usize = 1517;
pub const ID_SET_OPEN_CFG: usize = 1518;
pub const ID_SET_UPDATE_LBL: usize = 1519;
pub const ID_SET_HOTKEY_RECORD: usize = 1520;
pub const ID_SET_HOTKEY_CHECK: usize = 1521;
pub const ID_SET_HOTKEY_STATUS: usize = 1522;

unsafe fn mk_ctrl(
    parent: HWND,
    cls: &str,
    text: &str,
    ex_style: u32,
    style: u32,
    id: usize,
    font: windows::Win32::Graphics::Gdi::HFONT,
) -> HWND {
    let cw = to_wide(cls);
    let tw = to_wide(text);
    let h = CreateWindowExW(
        windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(ex_style),
        PCWSTR(cw.as_ptr()),
        PCWSTR(tw.as_ptr()),
        windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(style),
        0,
        0,
        100,
        24,
        parent,
        HMENU(id as _),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();
    SendMessageW(h, 0x0030, WPARAM(font.0 as usize), LPARAM(1));
    h
}

unsafe fn mk_label(parent: HWND, text: &str, id: usize, theme: &ThemeResources) -> HWND {
    mk_ctrl(
        parent,
        "STATIC",
        text,
        0,
        WS_CHILD.0,
        id,
        theme.font_ui,
    )
}

unsafe fn mk_btn(parent: HWND, text: &str, id: usize, theme: &ThemeResources) -> HWND {
    mk_ctrl(
        parent,
        "BUTTON",
        text,
        0,
        WS_CHILD.0 | WS_TABSTOP.0,
        id,
        theme.font_ui,
    )
}

unsafe fn mk_check(parent: HWND, text: &str, id: usize, theme: &ThemeResources) -> HWND {
    // BS_AUTOCHECKBOX = 0x0003
    mk_ctrl(
        parent,
        "BUTTON",
        text,
        0,
        WS_CHILD.0 | WS_TABSTOP.0 | 0x0003,
        id,
        theme.font_ui,
    )
}

unsafe fn mk_edit(parent: HWND, text: &str, id: usize, extra: u32, theme: &ThemeResources) -> HWND {
    mk_ctrl(
        parent,
        "EDIT",
        text,
        WS_EX_CLIENTEDGE.0,
        WS_CHILD.0 | WS_TABSTOP.0 | extra,
        id,
        theme.font_ui,
    )
}

unsafe fn mk_listview(
    parent: HWND,
    id: usize,
    cols: &[(&str, i32)],
    theme: &ThemeResources,
) -> HWND {
    let lv = mk_ctrl(
        parent,
        "SysListView32",
        "",
        WS_EX_CLIENTEDGE.0,
        WS_CHILD.0 | WS_VSCROLL.0 | LVS_REPORT | LVS_SHOWSELALWAYS,
        id,
        theme.font_ui,
    );
    let ex = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER;
    SendMessageW(lv, LVM_SETEXTENDEDLISTVIEWSTYLE, WPARAM(ex as usize), LPARAM(ex as isize));
    apply_lv_theme(lv, theme);
    for (idx, (name, w)) in cols.iter().enumerate() {
        let mut nw = to_wide(name);
        let col = LVCOLUMNW {
            mask: LVCF_FMT | LVCF_WIDTH | LVCF_TEXT,
            fmt: LVCFMT_LEFT,
            cx: *w,
            pszText: PWSTR(nw.as_mut_ptr()),
            ..Default::default()
        };
        SendMessageW(
            lv,
            LVM_INSERTCOLUMNW,
            WPARAM(idx),
            LPARAM((&col as *const LVCOLUMNW) as isize),
        );
    }
    lv
}

pub unsafe fn apply_lv_theme(lv: HWND, theme: &ThemeResources) {
    SendMessageW(lv, LVM_SETBKCOLOR, WPARAM(0), LPARAM(theme.palette.surface_bg.0 as isize));
    SendMessageW(
        lv,
        LVM_SETTEXTBKCOLOR,
        WPARAM(0),
        LPARAM(theme.palette.surface_bg.0 as isize),
    );
    SendMessageW(
        lv,
        LVM_SETTEXTCOLOR,
        WPARAM(0),
        LPARAM(theme.palette.text_primary.0 as isize),
    );
}

pub unsafe fn insert_lv_row(lv: HWND, row: usize, cells: &[&str]) {
    let mut first = to_wide(cells.first().copied().unwrap_or(""));
    let item = LVITEMW {
        mask: LVIF_TEXT,
        iItem: row as i32,
        iSubItem: 0,
        pszText: PWSTR(first.as_mut_ptr()),
        ..Default::default()
    };
    SendMessageW(lv, LVM_INSERTITEMW, WPARAM(0), LPARAM((&item as *const LVITEMW) as isize));
    for (col, val) in cells.iter().enumerate().skip(1) {
        let mut cw = to_wide(val);
        let sub = LVITEMW {
            mask: LVIF_TEXT,
            iItem: row as i32,
            iSubItem: col as i32,
            pszText: PWSTR(cw.as_mut_ptr()),
            ..Default::default()
        };
        SendMessageW(lv, LVM_SETITEMTEXTW, WPARAM(row), LPARAM((&sub as *const LVITEMW) as isize));
    }
}

pub fn set_check(hwnd: HWND, checked: bool) {
    unsafe {
        SendMessageW(hwnd, 0x00F1, WPARAM(if checked { 1 } else { 0 }), LPARAM(0)); // BM_SETCHECK
    }
}

pub fn is_checked(hwnd: HWND) -> bool {
    unsafe { SendMessageW(hwnd, 0x00F0, WPARAM(0), LPARAM(0)).0 == 1 } // BM_GETCHECK
}

pub struct PagesHost {
    pub dict_source_filter: HWND,
    pub dict_search: HWND,
    pub dict_rebuild: HWND,
    pub dict_add_phrase: HWND,
    pub dict_list: HWND,
    pub dict_info: HWND,
    pub dict_results: Vec<DictCandidate>,

    pub maint_health_run: HWND,
    pub maint_health_fix: HWND,
    pub maint_health_box: HWND,
    pub maint_import: HWND,
    pub maint_export: HWND,
    pub maint_dedup: HWND,
    pub maint_clean_cache: HWND,
    pub maint_backup_now: HWND,
    pub maint_restore: HWND,
    pub maint_open_bak: HWND,
    pub maint_backup_list: HWND,
    pub maint_summary: HWND,
    pub backup_entries: Vec<BackupEntry>,

    pub habit_lbl_ps: HWND,
    pub habit_page_size: HWND,
    pub habit_user_dict: HWND,
    pub habit_def_chinese: HWND,
    pub habit_inline_preedit: HWND,
    pub habit_lbl_shift: HWND,
    pub habit_shift_l: HWND,
    pub habit_save: HWND,
    pub habit_reload: HWND,
    pub habit_hint: HWND,

    pub sym_lbl_cats: HWND,
    pub sym_cat_list: HWND,
    pub sym_new_name: HWND,
    pub sym_add_cat: HWND,
    pub sym_del_cat: HWND,
    pub sym_lbl_items: HWND,
    pub sym_items_edit: HWND,
    pub sym_apply_cat: HWND,
    pub sym_save: HWND,
    pub sym_categories: Vec<(String, Vec<String>)>,
    pub sym_active_idx: Option<usize>,

    pub dict_himl: HIMAGELIST,
    pub backup_himl: HIMAGELIST,

    pub set_lbl_rime: HWND,
    pub set_rime_dir: HWND,
    pub set_browse_rime: HWND,
    pub set_detect_rime: HWND,
    pub set_open_rime: HWND,
    pub set_lbl_dep: HWND,
    pub set_deployer: HWND,
    pub set_detect_dep: HWND,
    pub set_lbl_bak: HWND,
    pub set_backup_dir: HWND,
    pub set_browse_bak: HWND,
    pub set_lbl_keep: HWND,
    pub set_backup_count: HWND,
    pub set_auto_deploy: HWND,
    pub set_hotkey_en: HWND,
    pub set_hotkey_combo: HWND,
    pub set_hotkey_record: HWND,
    pub set_hotkey_check: HWND,
    pub set_hotkey_status: HWND,
    pub set_autostart: HWND,
    pub set_lbl_theme: HWND,
    pub set_theme: HWND,
    pub set_save: HWND,
    pub set_diag: HWND,
    pub set_update: HWND,
    pub set_open_cfg: HWND,
    pub set_update_lbl: HWND,
}

impl PagesHost {
    pub unsafe fn create(parent: HWND, theme: &ThemeResources) -> Self {
        let dict_source_filter = mk_ctrl(
            parent,
            "COMBOBOX",
            "",
            0,
            WS_CHILD.0 | WS_TABSTOP.0 | WS_VSCROLL.0 | 0x0003,
            ID_DICT_SOURCE_FILTER,
            theme.font_ui,
        );
        let all_dict_w = to_wide("全部词典");
        SendMessageW(
            dict_source_filter,
            0x0143,
            WPARAM(0),
            LPARAM(all_dict_w.as_ptr() as isize),
        );
        SendMessageW(dict_source_filter, 0x014E, WPARAM(0), LPARAM(0));
        let dict_search = mk_edit(parent, "", ID_DICT_SEARCH, 0, theme);
        set_edit_placeholder(dict_search, "输入拼音、简拼首字母或汉字直查...");
        let dict_rebuild = mk_btn(parent, "重建词典索引", ID_DICT_REBUILD, theme);
        let dict_add_phrase = mk_btn(parent, "加入/置顶词库", ID_DICT_ADD_PHRASE, theme);
        let dict_list = mk_listview(
            parent,
            ID_DICT_LIST,
            &[("候选词", 220), ("编码", 220), ("权重", 100), ("来源词典", 220)],
            theme,
        );
        let dict_himl = create_row_height_imagelist(28);
        SendMessageW(
            dict_list,
            LVM_SETIMAGELIST,
            WPARAM(LVSIL_SMALL as usize),
            LPARAM(dict_himl.0),
        );
        let dict_info = mk_label(parent, "输入拼音、简拼首字母或汉字，毫秒直查方案词典。", ID_DICT_INFO, theme);

        let maint_health_run = mk_btn(parent, "运行输入体检", ID_MAINT_HEALTH_RUN, theme);
        let maint_health_fix = mk_btn(parent, "一键安全修复", ID_MAINT_HEALTH_FIX, theme);
        let maint_health_box = mk_edit(parent, "", ID_MAINT_HEALTH_BOX, 0x0844, theme);
        let maint_import = mk_btn(parent, "导入外部词库", ID_MAINT_IMPORT, theme);
        let maint_export = mk_btn(parent, "导出词库", ID_MAINT_EXPORT, theme);
        let maint_dedup = mk_btn(parent, "清理重复词条", ID_MAINT_DEDUP, theme);
        let maint_clean_cache = mk_btn(parent, "清理旧版缓存", ID_MAINT_CLEAN_CACHE, theme);
        let maint_backup_now = mk_btn(parent, "立即备份", ID_MAINT_BACKUP_NOW, theme);
        let maint_restore = mk_btn(parent, "还原选中备份", ID_MAINT_RESTORE, theme);
        let maint_open_bak = mk_btn(parent, "打开备份目录", ID_MAINT_OPEN_BAK_DIR, theme);
        let maint_backup_list = mk_listview(
            parent,
            ID_MAINT_BACKUP_LIST,
            &[("备份文件名", 500), ("大小 (字节)", 140)],
            theme,
        );
        let backup_himl = create_row_height_imagelist(28);
        SendMessageW(
            maint_backup_list,
            LVM_SETIMAGELIST,
            WPARAM(LVSIL_SMALL as usize),
            LPARAM(backup_himl.0),
        );
        let maint_summary = mk_label(parent, "维护与备份就绪。", ID_MAINT_SUMMARY, theme);

        let habit_lbl_ps = mk_label(parent, "每页候选个数 (3-10)：", 0, theme);
        let habit_page_size = mk_edit(parent, "5", ID_HABIT_PAGE_SIZE, 0, theme);
        let habit_user_dict = mk_check(parent, "启用自动调频（记住常用选词顺序）", ID_HABIT_USER_DICT, theme);
        let habit_def_chinese = mk_check(parent, "新会话默认中文输入（修复开机首字英文）", ID_HABIT_DEF_CHINESE, theme);
        let habit_inline_preedit = mk_check(parent, "启用行内预编辑 inline_preedit（修复偶发双退格）", ID_HABIT_INLINE_PREEDIT, theme);
        let habit_lbl_shift = mk_label(parent, "左 Shift 切换策略：", 0, theme);
        let habit_shift_l = mk_ctrl(
            parent,
            "COMBOBOX",
            "",
            0,
            WS_CHILD.0 | WS_TABSTOP.0 | WS_VSCROLL.0 | 0x0003,
            ID_HABIT_SHIFT_L,
            theme.font_ui,
        );
        for opt in [
            "上屏已输入编码并切英文",
            "行内直接输入英文",
            "上屏当前候选词并切英文",
            "不响应左 Shift 键",
        ] {
            let w = to_wide(opt);
            SendMessageW(habit_shift_l, 0x0143, WPARAM(0), LPARAM(w.as_ptr() as isize));
        }
        let habit_save = mk_btn(parent, "保存输入习惯", ID_HABIT_SAVE, theme);
        let habit_reload = mk_btn(parent, "重新读取", ID_HABIT_RELOAD, theme);
        let habit_hint = mk_label(
            parent,
            "提示：所有改动写入 *.custom.yaml 前自动备份，保存后点击部署即可生效。",
            ID_HABIT_HINT,
            theme,
        );

        let sym_lbl_cats = mk_label(parent, "符号分类列表：", 0, theme);
        let sym_cat_list = mk_ctrl(
            parent,
            "LISTBOX",
            "",
            0,
            WS_CHILD.0 | WS_BORDER.0 | WS_VSCROLL.0 | WS_TABSTOP.0 | 0x0001,
            ID_SYM_CAT_LIST,
            theme.font_ui,
        );
        let sym_new_name = mk_edit(parent, "", ID_SYM_NEW_NAME, 0, theme);
        set_edit_placeholder(sym_new_name, "新分类名，如 /xh");
        let sym_add_cat = mk_btn(parent, "+ 新增分类", ID_SYM_ADD_CAT, theme);
        let sym_del_cat = mk_btn(parent, "删除分类", ID_SYM_DEL_CAT, theme);
        let sym_lbl_items = mk_label(parent, "当前分类符号（空格或换行分隔）：", 0, theme);
        let sym_items_edit = mk_edit(parent, "", ID_SYM_ITEMS_EDIT, 0x0044 | WS_VSCROLL.0, theme);
        let sym_apply_cat = mk_btn(parent, "应用到当前分类", ID_SYM_APPLY_CAT, theme);
        let sym_save = mk_btn(parent, "保存 symbols_v.yaml", ID_SYM_SAVE, theme);

        let set_lbl_rime = mk_label(parent, "Rime 用户目录：", 0, theme);
        let set_rime_dir = mk_edit(parent, "", ID_SET_RIME_DIR, 0, theme);
        let set_browse_rime = mk_btn(parent, "浏览...", ID_SET_BROWSE_RIME, theme);
        let set_detect_rime = mk_btn(parent, "自动探测", ID_SET_DETECT_RIME, theme);
        let set_open_rime = mk_btn(parent, "打开目录", ID_SET_OPEN_RIME, theme);
        let set_lbl_dep = mk_label(parent, "WeaselDeployer：", 0, theme);
        let set_deployer = mk_edit(parent, "", ID_SET_DEPLOYER, 0, theme);
        let set_detect_dep = mk_btn(parent, "探测部署器", ID_SET_DETECT_DEPLOYER, theme);
        let set_lbl_bak = mk_label(parent, "自定义备份目录：", 0, theme);
        let set_backup_dir = mk_edit(parent, "", ID_SET_BACKUP_DIR, 0, theme);
        let set_browse_bak = mk_btn(parent, "浏览...", ID_SET_BROWSE_BACKUP, theme);
        let set_lbl_keep = mk_label(parent, "保留备份份数：", 0, theme);
        let set_backup_count = mk_edit(parent, "2", ID_SET_BACKUP_COUNT, 0, theme);
        let set_auto_deploy = mk_check(parent, "保存词库或配置后自动触发重新部署", ID_SET_AUTO_DEPLOY, theme);
        let set_hotkey_en = mk_check(parent, "启用全局热键选词收藏：", ID_SET_HOTKEY_EN, theme);
        let set_hotkey_combo = mk_edit(parent, "Ctrl+Alt+Q", ID_SET_HOTKEY_COMBO, 0, theme);
        let set_hotkey_record = mk_btn(parent, "按键录制", ID_SET_HOTKEY_RECORD, theme);
        let set_hotkey_check = mk_btn(parent, "检测冲突", ID_SET_HOTKEY_CHECK, theme);
        let set_hotkey_status = mk_label(parent, "热键状态：未检测", ID_SET_HOTKEY_STATUS, theme);
        let set_autostart = mk_check(parent, "开机静默启动并驻留系统托盘（极低内存占用）", ID_SET_AUTOSTART, theme);
        let set_lbl_theme = mk_label(parent, "界面配色主题：", 0, theme);
        let set_theme = mk_ctrl(
            parent,
            "COMBOBOX",
            "",
            0,
            WS_CHILD.0 | WS_TABSTOP.0 | WS_VSCROLL.0 | 0x0003,
            ID_SET_THEME,
            theme.font_ui,
        );
        for t in ["浅色 (Light)", "深色 (Dark)", "墨韵 (Ink)"] {
            let w = to_wide(t);
            SendMessageW(set_theme, 0x0143, WPARAM(0), LPARAM(w.as_ptr() as isize));
        }
        let set_save = mk_btn(parent, "保存全部设置", ID_SET_SAVE, theme);
        let set_diag = mk_btn(parent, "打开输入诊断窗", ID_SET_DIAG, theme);
        let set_update = mk_btn(parent, "检查 GitHub 更新", ID_SET_UPDATE, theme);
        let set_open_cfg = mk_btn(parent, "打开设置目录", ID_SET_OPEN_CFG, theme);
        let set_update_lbl = mk_label(
            parent,
            &format!("当前版本：v{}（原生 WinHTTP 更新检查就绪）", env!("CARGO_PKG_VERSION")),
            ID_SET_UPDATE_LBL,
            theme,
        );

        Self {
            dict_source_filter,
            dict_search,
            dict_rebuild,
            dict_add_phrase,
            dict_list,
            dict_info,
            dict_results: Vec::new(),
            maint_health_run,
            maint_health_fix,
            maint_health_box,
            maint_import,
            maint_export,
            maint_dedup,
            maint_clean_cache,
            maint_backup_now,
            maint_restore,
            maint_open_bak,
            maint_backup_list,
            maint_summary,
            backup_entries: Vec::new(),
            habit_lbl_ps,
            habit_page_size,
            habit_user_dict,
            habit_def_chinese,
            habit_inline_preedit,
            habit_lbl_shift,
            habit_shift_l,
            habit_save,
            habit_reload,
            habit_hint,
            sym_lbl_cats,
            sym_cat_list,
            sym_new_name,
            sym_add_cat,
            sym_del_cat,
            sym_lbl_items,
            sym_items_edit,
            sym_apply_cat,
            sym_save,
            sym_categories: Vec::new(),
            sym_active_idx: None,
            dict_himl,
            backup_himl,
            set_lbl_rime,
            set_rime_dir,
            set_browse_rime,
            set_detect_rime,
            set_open_rime,
            set_lbl_dep,
            set_deployer,
            set_detect_dep,
            set_lbl_bak,
            set_backup_dir,
            set_browse_bak,
            set_lbl_keep,
            set_backup_count,
            set_auto_deploy,
            set_hotkey_en,
            set_hotkey_combo,
            set_hotkey_record,
            set_hotkey_check,
            set_hotkey_status,
            set_autostart,
            set_lbl_theme,
            set_theme,
            set_save,
            set_diag,
            set_update,
            set_open_cfg,
            set_update_lbl,
        }
    }

    pub fn controls_for_tab(&self, tab: usize) -> Vec<HWND> {
        match tab {
            1 => vec![
                self.dict_source_filter,
                self.dict_search,
                self.dict_rebuild,
                self.dict_add_phrase,
                self.dict_list,
                self.dict_info,
            ],
            2 => vec![
                self.maint_health_run,
                self.maint_health_fix,
                self.maint_health_box,
                self.maint_import,
                self.maint_export,
                self.maint_dedup,
                self.maint_clean_cache,
                self.maint_backup_now,
                self.maint_restore,
                self.maint_open_bak,
                self.maint_backup_list,
                self.maint_summary,
            ],
            3 => vec![
                self.habit_lbl_ps,
                self.habit_page_size,
                self.habit_user_dict,
                self.habit_def_chinese,
                self.habit_inline_preedit,
                self.habit_lbl_shift,
                self.habit_shift_l,
                self.habit_save,
                self.habit_reload,
                self.habit_hint,
            ],
            4 => vec![
                self.sym_lbl_cats,
                self.sym_cat_list,
                self.sym_new_name,
                self.sym_add_cat,
                self.sym_del_cat,
                self.sym_lbl_items,
                self.sym_items_edit,
                self.sym_apply_cat,
                self.sym_save,
            ],
            5 => vec![
                self.set_lbl_rime,
                self.set_rime_dir,
                self.set_browse_rime,
                self.set_detect_rime,
                self.set_open_rime,
                self.set_lbl_dep,
                self.set_deployer,
                self.set_detect_dep,
                self.set_lbl_bak,
                self.set_backup_dir,
                self.set_browse_bak,
                self.set_lbl_keep,
                self.set_backup_count,
                self.set_auto_deploy,
                self.set_hotkey_en,
                self.set_hotkey_combo,
                self.set_hotkey_record,
                self.set_hotkey_check,
                self.set_hotkey_status,
                self.set_autostart,
                self.set_lbl_theme,
                self.set_theme,
                self.set_save,
                self.set_diag,
                self.set_update,
                self.set_open_cfg,
                self.set_update_lbl,
            ],
            _ => Vec::new(),
        }
    }

    pub unsafe fn set_tab_visible(&self, active_tab: usize) {
        for t in 1..=5 {
            let flag = if t == active_tab { SW_SHOW } else { SW_HIDE };
            for h in self.controls_for_tab(t) {
                let _ = ShowWindow(h, flag);
            }
        }
    }

    pub unsafe fn destroy_imagelists(&mut self) {
        destroy_imagelist(self.dict_himl);
        destroy_imagelist(self.backup_himl);
        self.dict_himl = HIMAGELIST::default();
        self.backup_himl = HIMAGELIST::default();
    }

    pub unsafe fn layout(&self, area: RECT, dpi: u32) {
        let s = |v: i32| (v * dpi as i32 + 48) / 96;
        let x = area.left;
        let y = area.top;
        let w = (area.right - area.left).max(s(460));
        let h = (area.bottom - area.top).max(s(340));

        // Tab 1: 词典中心
        let src_w = s(210);
        let b1 = s(118);
        let b2 = s(124);
        let _ = MoveWindow(self.dict_source_filter, x, y + s(1), src_w, s(220), true);
        let _ = MoveWindow(
            self.dict_search,
            x + src_w + s(8),
            y,
            (w - src_w - b1 - b2 - s(22)).max(s(160)),
            s(28),
            true,
        );
        let _ = MoveWindow(self.dict_rebuild, x + w - b1 - b2 - s(6), y, b1, s(28), true);
        let _ = MoveWindow(self.dict_add_phrase, x + w - b2, y, b2, s(28), true);
        let _ = MoveWindow(self.dict_list, x, y + s(36), w, (h - s(68)).max(s(120)), true);
        let _ = MoveWindow(self.dict_info, x, y + h - s(24), w, s(22), true);
        let d_last = (w - s(560)).max(s(140));
        SendMessageW(self.dict_list, LVM_SETCOLUMNWIDTH, WPARAM(3), LPARAM(d_last as isize));

        // Tab 2: 词库维护
        let _ = MoveWindow(self.maint_health_run, x, y, s(118), s(28), true);
        let _ = MoveWindow(self.maint_health_fix, x + s(126), y, s(118), s(28), true);
        let _ = MoveWindow(
            self.maint_summary,
            x + s(256),
            y + s(5),
            (w - s(256)).max(s(150)),
            s(22),
            true,
        );
        let _ = MoveWindow(self.maint_health_box, x, y + s(36), w, s(108), true);
        let row2 = y + s(154);
        let _ = MoveWindow(self.maint_import, x, row2, s(118), s(28), true);
        let _ = MoveWindow(self.maint_export, x + s(126), row2, s(96), s(28), true);
        let _ = MoveWindow(self.maint_dedup, x + s(230), row2, s(118), s(28), true);
        let _ = MoveWindow(self.maint_clean_cache, x + s(356), row2, s(118), s(28), true);
        let row3 = row2 + s(38);
        let _ = MoveWindow(self.maint_backup_now, x, row3, s(100), s(28), true);
        let _ = MoveWindow(self.maint_restore, x + s(108), row3, s(118), s(28), true);
        let _ = MoveWindow(self.maint_open_bak, x + s(234), row3, s(118), s(28), true);
        let list_y = row3 + s(36);
        let _ = MoveWindow(
            self.maint_backup_list,
            x,
            list_y,
            w,
            (y + h - list_y).max(s(100)),
            true,
        );
        let b_first = (w - s(170)).max(s(260));
        SendMessageW(
            self.maint_backup_list,
            LVM_SETCOLUMNWIDTH,
            WPARAM(0),
            LPARAM(b_first as isize),
        );

        // Tab 3: 输入习惯
        let _ = MoveWindow(self.habit_lbl_ps, x, y + s(8), s(168), s(22), true);
        let _ = MoveWindow(self.habit_page_size, x + s(174), y + s(4), s(84), s(28), true);
        let _ = MoveWindow(self.habit_user_dict, x, y + s(44), s(440), s(24), true);
        let _ = MoveWindow(self.habit_def_chinese, x, y + s(78), s(440), s(24), true);
        let _ = MoveWindow(self.habit_inline_preedit, x, y + s(112), s(480), s(24), true);
        let _ = MoveWindow(self.habit_lbl_shift, x, y + s(152), s(168), s(22), true);
        let _ = MoveWindow(self.habit_shift_l, x + s(174), y + s(148), s(290), s(180), true);
        let _ = MoveWindow(self.habit_save, x, y + s(198), s(134), s(30), true);
        let _ = MoveWindow(self.habit_reload, x + s(144), y + s(198), s(104), s(30), true);
        let _ = MoveWindow(self.habit_hint, x, y + s(244), w, s(24), true);

        // Tab 4: 符号管理
        let cat_w = s(216);
        let _ = MoveWindow(self.sym_lbl_cats, x, y, cat_w, s(22), true);
        let _ = MoveWindow(self.sym_cat_list, x, y + s(26), cat_w, (h - s(104)).max(s(120)), true);
        let _ = MoveWindow(self.sym_new_name, x, y + h - s(70), cat_w, s(28), true);
        let _ = MoveWindow(self.sym_add_cat, x, y + h - s(34), s(104), s(28), true);
        let _ = MoveWindow(self.sym_del_cat, x + s(112), y + h - s(34), s(104), s(28), true);

        let rx = x + cat_w + s(14);
        let rw = (w - cat_w - s(14)).max(s(220));
        let _ = MoveWindow(self.sym_lbl_items, rx, y, rw, s(22), true);
        let _ = MoveWindow(self.sym_items_edit, rx, y + s(26), rw, (h - s(72)).max(s(120)), true);
        let _ = MoveWindow(self.sym_apply_cat, rx, y + h - s(34), s(140), s(28), true);
        let _ = MoveWindow(self.sym_save, rx + s(150), y + h - s(34), s(172), s(28), true);

        // Tab 5: 设置与诊断
        let lw = s(132);
        let ex = x + lw;
        let ew = (w - lw - s(282)).max(s(160));
        let _ = MoveWindow(self.set_lbl_rime, x, y + s(6), lw, s(22), true);
        let _ = MoveWindow(self.set_rime_dir, ex, y + s(2), ew, s(28), true);
        let _ = MoveWindow(self.set_browse_rime, ex + ew + s(8), y + s(2), s(80), s(28), true);
        let _ = MoveWindow(self.set_detect_rime, ex + ew + s(94), y + s(2), s(86), s(28), true);
        let _ = MoveWindow(self.set_open_rime, ex + ew + s(186), y + s(2), s(86), s(28), true);

        let y2 = y + s(38);
        let _ = MoveWindow(self.set_lbl_dep, x, y2 + s(6), lw, s(22), true);
        let _ = MoveWindow(self.set_deployer, ex, y2 + s(2), ew + s(88), s(28), true);
        let _ = MoveWindow(self.set_detect_dep, ex + ew + s(94), y2 + s(2), s(178), s(28), true);

        let y3 = y2 + s(38);
        let _ = MoveWindow(self.set_lbl_bak, x, y3 + s(6), lw, s(22), true);
        let _ = MoveWindow(self.set_backup_dir, ex, y3 + s(2), ew, s(28), true);
        let _ = MoveWindow(self.set_browse_bak, ex + ew + s(8), y3 + s(2), s(80), s(28), true);
        let _ = MoveWindow(self.set_lbl_keep, ex + ew + s(96), y3 + s(6), s(112), s(22), true);
        let _ = MoveWindow(self.set_backup_count, ex + ew + s(212), y3 + s(2), s(60), s(28), true);

        let _ = MoveWindow(self.set_auto_deploy, x, y3 + s(44), s(440), s(24), true);
        let _ = MoveWindow(self.set_hotkey_en, x, y3 + s(78), s(216), s(24), true);
        let _ = MoveWindow(self.set_hotkey_combo, x + s(222), y3 + s(76), s(166), s(28), true);
        let _ = MoveWindow(self.set_hotkey_record, x + s(396), y3 + s(75), s(112), s(28), true);
        let _ = MoveWindow(self.set_hotkey_check, x + s(514), y3 + s(75), s(94), s(28), true);
        let _ = MoveWindow(
            self.set_hotkey_status,
            x + s(222),
            y3 + s(110),
            (w - s(224)).max(s(260)),
            s(22),
            true,
        );
        let _ = MoveWindow(self.set_autostart, x, y3 + s(140), s(480), s(24), true);
        let _ = MoveWindow(self.set_lbl_theme, x, y3 + s(178), lw, s(22), true);
        let _ = MoveWindow(self.set_theme, ex, y3 + s(174), s(190), s(180), true);

        let y4 = y3 + s(220);
        let _ = MoveWindow(self.set_save, x, y4, s(130), s(30), true);
        let _ = MoveWindow(self.set_diag, x + s(140), y4, s(138), s(30), true);
        let _ = MoveWindow(self.set_update, x + s(288), y4, s(148), s(30), true);
        let _ = MoveWindow(self.set_open_cfg, x + s(446), y4, s(128), s(30), true);
        let _ = MoveWindow(self.set_update_lbl, x, y4 + s(42), w, s(24), true);
    }

    pub unsafe fn refresh_dict_sources(&self, sources: &[String], active: &str) {
        SendMessageW(self.dict_source_filter, 0x014B, WPARAM(0), LPARAM(0));
        let all_w = to_wide("全部词典");
        SendMessageW(
            self.dict_source_filter,
            0x0143,
            WPARAM(0),
            LPARAM(all_w.as_ptr() as isize),
        );
        let mut sel = 0usize;
        for (idx, src) in sources.iter().enumerate() {
            let sw = to_wide(src);
            SendMessageW(
                self.dict_source_filter,
                0x0143,
                WPARAM(0),
                LPARAM(sw.as_ptr() as isize),
            );
            if src == active {
                sel = idx + 1;
            }
        }
        SendMessageW(self.dict_source_filter, 0x014E, WPARAM(sel), LPARAM(0));
    }

    pub unsafe fn refresh_dict_results(&mut self, items: Vec<DictCandidate>, info: &str) {
        self.dict_results = items;
        SendMessageW(self.dict_list, LVM_DELETEALLITEMS, WPARAM(0), LPARAM(0));
        for (i, c) in self.dict_results.iter().enumerate() {
            let ws = c.weight.to_string();
            insert_lv_row(self.dict_list, i, &[&c.text, &c.code, &ws, &c.source]);
        }
        set_window_text(self.dict_info, info);
    }

    pub unsafe fn refresh_maintenance(&mut self, issues: &[HealthIssue], backups: Vec<BackupEntry>) {
        if issues.is_empty() {
            set_window_text(
                self.maint_health_box,
                "输入环境体检通过：未发现首字英文、错位 global_ascii 或双退格风险。",
            );
        } else {
            let text = issues
                .iter()
                .enumerate()
                .map(|(i, it)| format!("{}. {}\r\n   {}", i + 1, it.title, it.detail))
                .collect::<Vec<_>>()
                .join("\r\n");
            set_window_text(self.maint_health_box, &text);
        }

        self.backup_entries = backups;
        SendMessageW(self.maint_backup_list, LVM_DELETEALLITEMS, WPARAM(0), LPARAM(0));
        for (i, b) in self.backup_entries.iter().enumerate() {
            let sz = b.size_bytes.to_string();
            insert_lv_row(self.maint_backup_list, i, &[&b.name, &sz]);
        }
    }

    pub unsafe fn load_habits(&self, h: &InputHabits) {
        set_window_text(self.habit_page_size, &h.page_size.to_string());
        set_check(self.habit_user_dict, h.enable_user_dict);
        set_check(self.habit_def_chinese, h.default_chinese);
        set_check(self.habit_inline_preedit, h.inline_preedit);
        let idx = match h.shift_l_mode.as_str() {
            "inline_ascii" => 1,
            "commit_text" => 2,
            "noop" => 3,
            _ => 0,
        };
        SendMessageW(self.habit_shift_l, 0x014E, WPARAM(idx), LPARAM(0)); // CB_SETCURSEL
    }

    pub fn read_habits_form(&self) -> InputHabits {
        let ps = get_window_text(self.habit_page_size)
            .trim()
            .parse::<i32>()
            .unwrap_or(5)
            .clamp(3, 10);
        let shift_idx = unsafe { SendMessageW(self.habit_shift_l, 0x0147, WPARAM(0), LPARAM(0)).0 };
        let shift = match shift_idx {
            1 => "inline_ascii",
            2 => "commit_text",
            3 => "noop",
            _ => "commit_code",
        };
        InputHabits {
            page_size: ps,
            enable_user_dict: is_checked(self.habit_user_dict),
            default_chinese: is_checked(self.habit_def_chinese),
            inline_preedit: is_checked(self.habit_inline_preedit),
            shift_l_mode: shift.to_string(),
        }
    }

    pub unsafe fn load_symbols(&mut self, repo: &SymbolsRepo) {
        self.sym_categories = repo.categories();
        SendMessageW(self.sym_cat_list, 0x0184, WPARAM(0), LPARAM(0));
        for (cat, _) in &self.sym_categories {
            let w = to_wide(cat);
            SendMessageW(self.sym_cat_list, 0x0180, WPARAM(0), LPARAM(w.as_ptr() as isize));
        }
        if !self.sym_categories.is_empty() {
            SendMessageW(self.sym_cat_list, 0x0186, WPARAM(0), LPARAM(0));
            self.sym_active_idx = Some(0);
            let joined = self.sym_categories[0].1.join(" ");
            set_window_text(self.sym_items_edit, &joined);
        } else {
            self.sym_active_idx = None;
            set_window_text(self.sym_items_edit, "");
        }
    }

    pub unsafe fn load_settings(&self, settings: &Settings, detected_deployer: Option<&PathBuf>) {
        set_window_text(self.set_rime_dir, &settings.rime_dir());
        let dep = if settings.deployer_path().is_empty() {
            detected_deployer
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default()
        } else {
            settings.deployer_path()
        };
        set_window_text(self.set_deployer, &dep);
        set_window_text(self.set_backup_dir, &settings.backup_dir());
        set_window_text(self.set_backup_count, &settings.backup_count().to_string());
        set_check(self.set_auto_deploy, settings.auto_deploy());
        set_check(self.set_hotkey_en, settings.hotkey_enabled());
        set_window_text(self.set_hotkey_combo, &settings.hotkey_combo());
        set_check(self.set_autostart, is_autostart_enabled());
        let tidx = match settings.theme().as_str() {
            "dark" => 1,
            "ink" => 2,
            _ => 0,
        };
        SendMessageW(self.set_theme, 0x014E, WPARAM(tidx), LPARAM(0));
    }

    pub unsafe fn apply_theme(&self, theme: &ThemeResources) {
        let ux = if theme.palette.is_dark {
            Some("DarkMode_Explorer")
        } else {
            Some("Explorer")
        };
        apply_lv_theme(self.dict_list, theme);
        apply_lv_theme(self.maint_backup_list, theme);
        set_ux_theme(self.dict_list, ux, None);
        set_ux_theme(self.maint_backup_list, ux, None);

        let checks = [
            self.habit_user_dict,
            self.habit_def_chinese,
            self.habit_inline_preedit,
            self.set_auto_deploy,
            self.set_hotkey_en,
            self.set_autostart,
        ];
        for h in checks {
            SendMessageW(h, 0x0030, WPARAM(theme.font_ui.0 as usize), LPARAM(0));
            if theme.palette.is_dark {
                // Disable UxTheme on checkboxes in dark mode so WM_CTLCOLORSTATIC paints light text
                set_ux_theme(h, Some(""), Some(""));
            } else {
                set_ux_theme(h, None, None);
            }
        }

        for t in 1..=5 {
            for h in self.controls_for_tab(t) {
                SendMessageW(h, 0x0030, WPARAM(theme.font_ui.0 as usize), LPARAM(0));
                if !checks.contains(&h) && h != self.dict_list && h != self.maint_backup_list {
                    set_ux_theme(h, ux, None);
                }
            }
        }
    }
}
