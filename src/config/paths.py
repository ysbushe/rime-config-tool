"""全局路径常量与用户配置目录解析。

约定：
    - 用户级配置（settings.json / logs）放在 %LOCALAPPDATA%/RimeConfig
    - 备份目录：<rime_dir>/.backup
"""
from __future__ import annotations

import os
import ctypes
from pathlib import Path, PureWindowsPath
from typing import Union
import uuid

APP_NAME = "RimeConfig"
APP_DISPLAY_NAME = "RIME 配置小工具"

# 三大受管文件名
PHRASE_FILENAME = "custom_phrase.txt"
SCHEMA_FILENAME = "rime_frost.schema.yaml"
SYMBOLS_FILENAME = "symbols_v.yaml"

# 分组 sidecar 文件名（基于词库文件名推导）
BACKUP_DIR_NAME = ".backup"
GROUP_SIDECAR_SUFFIX = ".groups.json"

# 默认备份保留份数
DEFAULT_BACKUP_KEEP = 5

_KNOWN_FOLDERS = {
    "Local": "F1B32785-6FBA-4FCF-9D55-7B8E7F157091",
    "Roaming": "3EB685DB-65F9-4CF6-A03A-E3EF65729F3D",
    "Documents": "FDD39AD0-238F-46AF-ADB4-6C85480369C7",
    "Startup": "B97D20BB-F46A-4C97-BA10-5E3608430854",
}


def _known_folder(name: str) -> Path | None:
    """Read the current user's redirected folder; never create a directory."""
    if os.name != "nt":
        return None
    try:
        from ctypes import wintypes
        guid = (ctypes.c_ubyte * 16).from_buffer_copy(uuid.UUID(_KNOWN_FOLDERS[name]).bytes_le)
        result = ctypes.c_wchar_p()
        shell = ctypes.WinDLL("shell32", use_last_error=True)
        ole = ctypes.WinDLL("ole32", use_last_error=True)
        shell.SHGetKnownFolderPath.argtypes = [ctypes.c_void_p, wintypes.DWORD,
                                               wintypes.HANDLE, ctypes.POINTER(ctypes.c_wchar_p)]
        shell.SHGetKnownFolderPath.restype = ctypes.c_long
        ole.CoTaskMemFree.argtypes = [ctypes.c_void_p]
        try:
            status = shell.SHGetKnownFolderPath(ctypes.byref(guid), 0, None, ctypes.byref(result))
            return Path(result.value) if status == 0 and result.value else None
        finally:
            if result:
                ole.CoTaskMemFree(ctypes.cast(result, ctypes.c_void_p))
    except (OSError, ValueError, AttributeError):
        return None


def _isolated_folder(name: str) -> Path | None:
    root = os.environ.get("RIME_CONFIG_USER_ROOT")
    return Path(root) / name if root else None


def foreign_user_path(value: str | Path) -> bool:
    """Recognize a persisted Windows Users path without scanning any profile."""
    parts = PureWindowsPath(str(value)).parts
    current = PureWindowsPath(os.environ.get("USERPROFILE", str(Path.home()))).name
    return bool(len(parts) >= 3 and parts[1].casefold() == "users"
                and current and parts[2].casefold() != current.casefold())


def local_appdata_dir() -> Path | None:
    return _isolated_folder("Local") or (
        Path(os.environ["LOCALAPPDATA"]) if os.environ.get("LOCALAPPDATA")
        else _known_folder("Local"))


def roaming_appdata_dir() -> Path | None:
    return _isolated_folder("Roaming") or (
        Path(os.environ["APPDATA"]) if os.environ.get("APPDATA")
        else _known_folder("Roaming"))


def documents_dir() -> Path:
    path = _isolated_folder("Documents") or _known_folder("Documents")
    if path is not None:
        return path
    if os.name != "nt":
        return Path.home() / "Documents"
    raise OSError("无法识别当前用户的文档目录，请明确指定可用的备份目录。")


def startup_dir() -> Path:
    isolated = _isolated_folder("Startup")
    if isolated is not None:
        return isolated
    roaming = roaming_appdata_dir()
    known_roaming = _known_folder("Roaming")
    # An explicit environment override must not escape into the real profile.
    if os.environ.get("APPDATA") and roaming != known_roaming:
        return roaming / "Microsoft/Windows/Start Menu/Programs/Startup"
    known = _known_folder("Startup")
    if known is not None:
        return known
    if roaming is not None:
        return roaming / "Microsoft/Windows/Start Menu/Programs/Startup"
    raise OSError("无法识别当前用户的启动目录，自启操作不可用。")


def _base_config_dir() -> Path:
    """用户配置基目录：优先 LOCALAPPDATA，回退 APPDATA / 用户主目录。"""
    isolated = _isolated_folder("Local")
    if isolated is not None:
        return isolated / APP_NAME
    for env_key in ("LOCALAPPDATA", "APPDATA"):
        val = os.environ.get(env_key)
        if val:
            return Path(val) / APP_NAME
    known = local_appdata_dir() or roaming_appdata_dir()
    return known / APP_NAME if known else Path.home() / f".{APP_NAME.lower()}"


def user_config_dir() -> Path:
    """返回（并创建）用户配置目录。"""
    p = _base_config_dir()
    p.mkdir(parents=True, exist_ok=True)
    return p


def settings_path() -> Path:
    """settings.json 路径。"""
    return user_config_dir() / "settings.json"


def app_log_path() -> Path:
    """日志文件路径。"""
    return user_config_dir() / "logs" / "app.log"


def input_diagnostics_log_path() -> Path:
    """隐私安全的输入诊断事件日志路径。"""
    return user_config_dir() / "diagnostics" / "input-events.jsonl"


def group_sidecar_path(rime_dir: Union[str, Path], phrase_filename: str = PHRASE_FILENAME) -> Path:
    """分组 sidecar 文件路径，例如 <rime_dir>/custom_phrase.txt.groups.json。"""
    return Path(rime_dir) / f"{phrase_filename}{GROUP_SIDECAR_SUFFIX}"


def backup_dir(rime_dir: Union[str, Path]) -> Path:
    """<rime_dir>/.backup 目录。"""
    return Path(rime_dir) / BACKUP_DIR_NAME
