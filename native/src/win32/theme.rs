use windows::Win32::Foundation::{BOOL, COLORREF, HWND};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    CreateFontW, CreateSolidBrush, DeleteObject, HBRUSH, HFONT, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, FF_SWISS, OUT_DEFAULT_PRECIS,
};

use super::to_wide;

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub is_dark: bool,
    pub app_bg: COLORREF,
    pub sidebar_bg: COLORREF,
    pub surface_bg: COLORREF,
    pub banner_bg: COLORREF,
    pub accent: COLORREF,
    pub accent_pressed: COLORREF,
    pub disabled_bg: COLORREF,
    pub border: COLORREF,
    pub text_primary: COLORREF,
    pub text_secondary: COLORREF,
    pub selection_bg: COLORREF,
    pub selection_text: COLORREF,
}

pub fn palette_for(name: &str) -> ThemePalette {
    match name {
        "dark" => ThemePalette {
            is_dark: true,
            app_bg: rgb(0x14, 0x17, 0x1C),
            sidebar_bg: rgb(0x1A, 0x1E, 0x24),
            surface_bg: rgb(0x22, 0x27, 0x2F),
            banner_bg: rgb(0x3A, 0x2E, 0x18),
            accent: rgb(0x3B, 0x82, 0xF6),
            accent_pressed: rgb(0x25, 0x63, 0xEB),
            disabled_bg: rgb(0x33, 0x39, 0x44),
            border: rgb(0x34, 0x3B, 0x46),
            text_primary: rgb(0xE8, 0xEC, 0xF2),
            text_secondary: rgb(0x98, 0xA2, 0xB3),
            selection_bg: rgb(0x2A, 0x3A, 0x52),
            selection_text: rgb(0xFF, 0xFF, 0xFF),
        },
        "ink" => ThemePalette {
            is_dark: false,
            app_bg: rgb(0xF3, 0xEF, 0xE6),
            sidebar_bg: rgb(0xEA, 0xE3, 0xD5),
            surface_bg: rgb(0xFB, 0xF9, 0xF4),
            banner_bg: rgb(0xF6, 0xEF, 0xE0),
            accent: rgb(0x2F, 0x5D, 0x50),
            accent_pressed: rgb(0x23, 0x48, 0x3E),
            disabled_bg: rgb(0xD8, 0xD1, 0xC2),
            border: rgb(0xD3, 0xCA, 0xB8),
            text_primary: rgb(0x24, 0x22, 0x1E),
            text_secondary: rgb(0x66, 0x5F, 0x54),
            selection_bg: rgb(0xDC, 0xE6, 0xDF),
            selection_text: rgb(0x1E, 0x3E, 0x35),
        },
        _ => ThemePalette {
            is_dark: false,
            app_bg: rgb(0xEA, 0xEF, 0xF5),
            sidebar_bg: rgb(0xF4, 0xF6, 0xF9),
            surface_bg: rgb(0xFF, 0xFF, 0xFF),
            banner_bg: rgb(0xFF, 0xF6, 0xE5),
            accent: rgb(0x1E, 0x6F, 0xD9),
            accent_pressed: rgb(0x16, 0x56, 0xAD),
            disabled_bg: rgb(0xD5, 0xDC, 0xE4),
            border: rgb(0xD5, 0xDC, 0xE4),
            text_primary: rgb(0x1C, 0x24, 0x30),
            text_secondary: rgb(0x5C, 0x6B, 0x7E),
            selection_bg: rgb(0xE6, 0xF0, 0xFC),
            selection_text: rgb(0x14, 0x50, 0xA3),
        },
    }
}

pub struct ThemeResources {
    pub palette: ThemePalette,
    pub brush_app: HBRUSH,
    pub brush_sidebar: HBRUSH,
    pub brush_surface: HBRUSH,
    pub brush_banner: HBRUSH,
    pub brush_selection: HBRUSH,
    pub brush_accent: HBRUSH,
    pub brush_accent_pressed: HBRUSH,
    pub brush_disabled: HBRUSH,
    pub brush_border: HBRUSH,
    pub font_ui: HFONT,
    pub font_ui_bold: HFONT,
    pub font_title: HFONT,
    pub font_mono: HFONT,
}

impl ThemeResources {
    pub fn new(theme_name: &str, dpi: u32) -> Self {
        let palette = palette_for(theme_name);
        let scale = |pt: i32| -((pt * dpi as i32) / 72);
        let face = to_wide("Microsoft YaHei");
        let font_ui = unsafe {
            CreateFontW(
                scale(9),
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
                windows::core::PCWSTR(face.as_ptr()),
            )
        };
        let font_ui_bold = unsafe {
            CreateFontW(
                scale(9),
                0,
                0,
                0,
                600,
                0,
                0,
                0,
                DEFAULT_CHARSET.0 as u32,
                OUT_DEFAULT_PRECIS.0 as u32,
                CLIP_DEFAULT_PRECIS.0 as u32,
                CLEARTYPE_QUALITY.0 as u32,
                (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
                windows::core::PCWSTR(face.as_ptr()),
            )
        };
        let font_title = unsafe {
            CreateFontW(
                scale(13),
                0,
                0,
                0,
                600,
                0,
                0,
                0,
                DEFAULT_CHARSET.0 as u32,
                OUT_DEFAULT_PRECIS.0 as u32,
                CLIP_DEFAULT_PRECIS.0 as u32,
                CLEARTYPE_QUALITY.0 as u32,
                (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
                windows::core::PCWSTR(face.as_ptr()),
            )
        };
        let mono_face = to_wide("Consolas");
        let font_mono = unsafe {
            CreateFontW(
                scale(9),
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
                windows::core::PCWSTR(mono_face.as_ptr()),
            )
        };
        unsafe {
            Self {
                palette,
                brush_app: CreateSolidBrush(palette.app_bg),
                brush_sidebar: CreateSolidBrush(palette.sidebar_bg),
                brush_surface: CreateSolidBrush(palette.surface_bg),
                brush_banner: CreateSolidBrush(palette.banner_bg),
                brush_selection: CreateSolidBrush(palette.selection_bg),
                brush_accent: CreateSolidBrush(palette.accent),
                brush_accent_pressed: CreateSolidBrush(palette.accent_pressed),
                brush_disabled: CreateSolidBrush(palette.disabled_bg),
                brush_border: CreateSolidBrush(palette.border),
                font_ui,
                font_ui_bold,
                font_title,
                font_mono,
            }
        }
    }

    /// 仅更新调色板与画刷，保持已有 HFONT 句柄稳定不销毁，杜绝控件回退为 SYSTEM_FONT。
    pub fn update_palette(&mut self, theme_name: &str) {
        let p = palette_for(theme_name);
        self.palette = p;
        unsafe {
            for b in [
                self.brush_app,
                self.brush_sidebar,
                self.brush_surface,
                self.brush_banner,
                self.brush_selection,
                self.brush_accent,
                self.brush_accent_pressed,
                self.brush_disabled,
                self.brush_border,
            ] {
                let _ = DeleteObject(b);
            }
            self.brush_app = CreateSolidBrush(p.app_bg);
            self.brush_sidebar = CreateSolidBrush(p.sidebar_bg);
            self.brush_surface = CreateSolidBrush(p.surface_bg);
            self.brush_banner = CreateSolidBrush(p.banner_bg);
            self.brush_selection = CreateSolidBrush(p.selection_bg);
            self.brush_accent = CreateSolidBrush(p.accent);
            self.brush_accent_pressed = CreateSolidBrush(p.accent_pressed);
            self.brush_disabled = CreateSolidBrush(p.disabled_bg);
            self.brush_border = CreateSolidBrush(p.border);
        }
    }

    pub fn apply_titlebar(&self, hwnd: HWND) {
        let dark = BOOL::from(self.palette.is_dark);
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&dark as *const BOOL).cast(),
                std::mem::size_of::<BOOL>() as u32,
            );
        }
    }
}

impl Drop for ThemeResources {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.brush_app);
            let _ = DeleteObject(self.brush_sidebar);
            let _ = DeleteObject(self.brush_surface);
            let _ = DeleteObject(self.brush_banner);
            let _ = DeleteObject(self.brush_selection);
            let _ = DeleteObject(self.brush_accent);
            let _ = DeleteObject(self.brush_accent_pressed);
            let _ = DeleteObject(self.brush_disabled);
            let _ = DeleteObject(self.brush_border);
            let _ = DeleteObject(self.font_ui);
            let _ = DeleteObject(self.font_ui_bold);
            let _ = DeleteObject(self.font_title);
            let _ = DeleteObject(self.font_mono);
        }
    }
}
