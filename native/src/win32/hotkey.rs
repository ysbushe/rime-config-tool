use windows::Win32::Foundation::{GetLastError, ERROR_HOTKEY_ALREADY_REGISTERED, HWND};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedHotkey {
    pub mods: HOT_KEY_MODIFIERS,
    pub vk: u32,
    pub canonical: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyCheckResult {
    Available(String),
    Warning(String),
    Conflict(String),
    Invalid(String),
}

impl HotkeyCheckResult {
    pub fn message(&self) -> &str {
        match self {
            Self::Available(s) | Self::Warning(s) | Self::Conflict(s) | Self::Invalid(s) => s,
        }
    }
}

pub fn parse_hotkey(combo: &str) -> Result<ParsedHotkey, String> {
    let raw = combo.trim();
    if raw.is_empty() {
        return Err("快捷键不能为空".into());
    }

    let mut has_ctrl = false;
    let mut has_alt = false;
    let mut has_shift = false;
    let mut has_win = false;
    let mut main_key: Option<(u32, String)> = None;

    for token in raw.split('+').map(str::trim).filter(|s| !s.is_empty()) {
        match token.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => has_ctrl = true,
            "alt" | "menu" => has_alt = true,
            "shift" => has_shift = true,
            "win" | "super" | "meta" => has_win = true,
            other => {
                if main_key.is_some() {
                    return Err(format!("组合中只能包含一个主键，多余按键：{token}"));
                }
                let parsed = parse_main_vk(other, token)?;
                main_key = Some(parsed);
            }
        }
    }

    let Some((vk, key_label)) = main_key else {
        return Err("请指定一个主键（如 Q、F9、Space、/）".into());
    };

    let is_function_key = (0x70..=0x7B).contains(&vk);
    if !is_function_key && !has_ctrl && !has_alt && !has_shift && !has_win {
        return Err("非 F1-F12 键必须配合至少一个修饰键（Ctrl/Alt/Shift/Win）".into());
    }

    let mut mods = MOD_NOREPEAT;
    let mut parts: Vec<&str> = Vec::new();
    if has_ctrl {
        mods |= MOD_CONTROL;
        parts.push("Ctrl");
    }
    if has_alt {
        mods |= MOD_ALT;
        parts.push("Alt");
    }
    if has_shift {
        mods |= MOD_SHIFT;
        parts.push("Shift");
    }
    if has_win {
        mods |= MOD_WIN;
        parts.push("Win");
    }

    let mut canonical = parts.join("+");
    if !canonical.is_empty() {
        canonical.push('+');
    }
    canonical.push_str(&key_label);

    Ok(ParsedHotkey {
        mods,
        vk,
        canonical,
    })
}

fn parse_main_vk(lower: &str, original: &str) -> Result<(u32, String), String> {
    if lower.len() == 1 {
        let ch = lower.chars().next().unwrap();
        if ch.is_ascii_alphabetic() {
            let up = ch.to_ascii_uppercase();
            return Ok((up as u32, up.to_string()));
        }
        if ch.is_ascii_digit() {
            return Ok((ch as u32, ch.to_string()));
        }
    }

    if let Some(num_str) = lower.strip_prefix('f') {
        if let Ok(n) = num_str.parse::<u32>() {
            if (1..=12).contains(&n) {
                return Ok((0x6F + n, format!("F{n}")));
            }
        }
    }

    if let Some(num_str) = lower.strip_prefix("numpad") {
        if let Ok(n) = num_str.parse::<u32>() {
            if n <= 9 {
                return Ok((0x60 + n, format!("Numpad{n}")));
            }
        }
    }

    match lower {
        "space" => Ok((0x20, "Space".into())),
        "ins" | "insert" => Ok((0x2D, "Insert".into())),
        "del" | "delete" => Ok((0x2E, "Delete".into())),
        "home" => Ok((0x24, "Home".into())),
        "end" => Ok((0x23, "End".into())),
        "pageup" | "pgup" => Ok((0x21, "PageUp".into())),
        "pagedown" | "pgdn" => Ok((0x22, "PageDown".into())),
        "up" => Ok((0x26, "Up".into())),
        "down" => Ok((0x28, "Down".into())),
        "left" => Ok((0x25, "Left".into())),
        "right" => Ok((0x27, "Right".into())),
        "`" | "grave" => Ok((0xC0, "`".into())),
        "-" | "minus" => Ok((0xBD, "-".into())),
        "=" | "equal" => Ok((0xBB, "=".into())),
        "[" => Ok((0xDB, "[".into())),
        "]" => Ok((0xDD, "]".into())),
        "\\" => Ok((0xDC, "\\".into())),
        ";" => Ok((0xBA, ";".into())),
        "'" => Ok((0xDE, "'".into())),
        "," => Ok((0xBC, ",".into())),
        "." => Ok((0xBE, ".".into())),
        "/" => Ok((0xBF, "/".into())),
        _ => Err(format!("不支持的按键：{original}")),
    }
}

pub fn format_hotkey_from_vk(
    vk: u32,
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
) -> Option<String> {
    // Ignore pure modifier keys
    if matches!(
        vk,
        0x10 | 0x11 | 0x12 | 0xA0 | 0xA1 | 0xA2 | 0xA3 | 0xA4 | 0xA5 | 0x5B | 0x5C
    ) {
        return None;
    }

    let key_name: String = match vk {
        0x41..=0x5A | 0x30..=0x39 => (vk as u8 as char).to_string(),
        0x60..=0x69 => format!("Numpad{}", vk - 0x60),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        0x20 => "Space".into(),
        0x2D => "Insert".into(),
        0x2E => "Delete".into(),
        0x24 => "Home".into(),
        0x23 => "End".into(),
        0x21 => "PageUp".into(),
        0x22 => "PageDown".into(),
        0x26 => "Up".into(),
        0x28 => "Down".into(),
        0x25 => "Left".into(),
        0x27 => "Right".into(),
        0xC0 => "`".into(),
        0xBD => "-".into(),
        0xBB => "=".into(),
        0xDB => "[".into(),
        0xDD => "]".into(),
        0xDC => "\\".into(),
        0xBA => ";".into(),
        0xDE => "'".into(),
        0xBC => ",".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        _ => return None,
    };

    let is_fn = (0x70..=0x7B).contains(&vk);
    if !is_fn && !ctrl && !alt && !shift && !win {
        return None;
    }

    let mut parts: Vec<&str> = Vec::new();
    if ctrl {
        parts.push("Ctrl");
    }
    if alt {
        parts.push("Alt");
    }
    if shift {
        parts.push("Shift");
    }
    if win {
        parts.push("Win");
    }
    let mut out = parts.join("+");
    if !out.is_empty() {
        out.push('+');
    }
    out.push_str(&key_name);
    Some(out)
}

fn system_reserved_hint(canonical: &str) -> Option<&'static str> {
    match canonical {
        "Ctrl+C" | "Ctrl+V" | "Ctrl+X" | "Ctrl+A" | "Ctrl+Z" | "Ctrl+Y" | "Ctrl+S" => {
            Some("与通用系统编辑快捷键重合，建议改用 Ctrl+Alt / Ctrl+Shift 组合")
        }
        "Alt+F4" | "Alt+Tab" | "Win+L" | "Win+D" | "Win+E" | "Win+R" => {
            Some("属于 Windows 系统保留组合，极易冲突或无效")
        }
        _ => None,
    }
}

pub fn check_hotkey_conflict(
    combo: &str,
    own_registered_canonical: Option<&str>,
) -> HotkeyCheckResult {
    let parsed = match parse_hotkey(combo) {
        Ok(p) => p,
        Err(msg) => return HotkeyCheckResult::Invalid(msg),
    };

    if let Some(hint) = system_reserved_hint(&parsed.canonical) {
        return HotkeyCheckResult::Warning(format!("注意（{}）：{hint}", parsed.canonical));
    }

    if own_registered_canonical == Some(parsed.canonical.as_str()) {
        return HotkeyCheckResult::Available(format!(
            "当前已生效：{}（本工具正在使用，无冲突）",
            parsed.canonical
        ));
    }

    const PROBE_ID: i32 = 0x7F01;
    let ok = unsafe { RegisterHotKey(HWND::default(), PROBE_ID, parsed.mods, parsed.vk) };
    if ok.is_ok() {
        unsafe {
            let _ = UnregisterHotKey(HWND::default(), PROBE_ID);
        }
        HotkeyCheckResult::Available(format!(
            "可用：{}（未检测到其他程序占用）",
            parsed.canonical
        ))
    } else {
        let err = unsafe { GetLastError() };
        if err == ERROR_HOTKEY_ALREADY_REGISTERED {
            HotkeyCheckResult::Conflict(format!(
                "冲突：{} 已被其他程序或系统占用，请更换组合",
                parsed.canonical
            ))
        } else {
            HotkeyCheckResult::Conflict(format!(
                "不可用：{} 注册探测失败（系统错误 {}）",
                parsed.canonical, err.0
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_hotkey_supports_letters_digits_fn_and_oem() {
        let p1 = parse_hotkey(" shift + ctrl + f9 ").unwrap();
        assert_eq!(p1.canonical, "Ctrl+Shift+F9");
        assert_eq!(p1.vk, 0x78);

        let p2 = parse_hotkey("Ctrl+Alt+/").unwrap();
        assert_eq!(p2.canonical, "Ctrl+Alt+/");
        assert_eq!(p2.vk, 0xBF);

        let p3 = parse_hotkey("F10").unwrap();
        assert_eq!(p3.canonical, "F10");

        assert!(parse_hotkey("Q").is_err());
        assert!(parse_hotkey("Ctrl+Alt+UnknownKey").is_err());
    }

    #[test]
    fn format_hotkey_ignores_lone_modifiers_and_builds_canonical() {
        assert_eq!(format_hotkey_from_vk(0x11, true, false, false, false), None);
        assert_eq!(
            format_hotkey_from_vk(b'Q' as u32, true, true, false, false).as_deref(),
            Some("Ctrl+Alt+Q")
        );
        assert_eq!(
            format_hotkey_from_vk(0x77, false, false, false, false).as_deref(),
            Some("F8")
        );
        assert_eq!(
            format_hotkey_from_vk(0x61, true, false, false, false).as_deref(),
            Some("Ctrl+Numpad1")
        );
    }

    #[test]
    fn hotkey_format_and_parse_roundtrip_consistently() {
        let cases = [
            (b'Q' as u32, true, true, false, false),
            (b'9' as u32, true, false, true, false),
            (0x70, false, false, false, false),
            (0x7B, true, false, false, false),
            (0x65, false, true, false, false),
            (0xBF, true, true, false, false),
            (0x20, true, true, false, false),
        ];
        for (vk, c, a, s, w) in cases {
            let formatted = format_hotkey_from_vk(vk, c, a, s, w).unwrap();
            let parsed = parse_hotkey(&formatted).unwrap();
            assert_eq!(parsed.canonical, formatted);
            assert_eq!(parsed.vk, vk);
        }
    }
}
