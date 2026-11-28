"""Windows autostart shortcut management with target validation."""
from __future__ import annotations

import os
import re
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Optional

from src.utils.logger import get_logger
from src.config.paths import startup_dir

logger = get_logger(__name__)

_LINK_NAME = "RimeConfig.lnk"
_AUTOSTART_ARGUMENT = "--autostart"
_STARTUP_APPROVED_KEY = (
    r"Software\Microsoft\Windows\CurrentVersion\Explorer"
    r"\StartupApproved\StartupFolder"
)


@dataclass(frozen=True)
class AutostartStatus:
    """The state of this application's managed startup entry."""

    enabled: bool
    reason: str
    target: str = ""


class Autostart:
    """Manage and validate the Startup-folder entry for this application."""

    def __init__(self) -> None:
        self._path_error = ""
        try:
            self._startup = startup_dir()
            self._link = self._startup / _LINK_NAME
        except OSError as exc:
            self._startup = self._link = None
            self._path_error = str(exc)

    @property
    def enabled(self) -> bool:
        return self.status().enabled

    def status(self, target: Optional[str] = None) -> AutostartStatus:
        """Return whether the managed entry launches the current executable correctly."""
        if self._link is None:
            return AutostartStatus(False, self._path_error)
        expected = self._normalize_target(target or self._current_exe())
        entries = (self._link, self._link.with_suffix(".bat"))
        present = [entry for entry in entries if entry.is_file()]
        if not present:
            return AutostartStatus(False, "未启用")
        if not expected:
            return AutostartStatus(False, "当前不是发布版，无法验证开机自启")

        stale_target = ""
        for entry in present:
            actual, arguments = self._read_entry(entry)
            normalized = self._normalize_target(actual)
            if not normalized:
                continue
            if normalized != expected:
                stale_target = actual
                continue
            if _AUTOSTART_ARGUMENT not in arguments.split():
                return AutostartStatus(False, "自启项缺少最小化启动参数", actual)
            if self._startup_approval_state(entry.name) == "disabled":
                return AutostartStatus(False, "Windows 已禁用此启动项", actual)
            return AutostartStatus(True, "已正确启用", actual)

        if stale_target:
            return AutostartStatus(False, "自启项指向旧程序位置", stale_target)
        return AutostartStatus(False, "自启项无法读取或已损坏")

    def enable(self, target: Optional[str] = None) -> bool:
        if self._link is None or self._startup is None:
            logger.warning(self._path_error)
            return False
        target = target or self._current_exe()
        if not target or not Path(target).is_file():
            logger.warning("自启目标不存在，跳过：%s", target)
            return False
        try:
            self._startup.mkdir(parents=True, exist_ok=True)
            self.disable()
            self._create_shortcut(target, str(self._link))
            entry = self._link if self._link.is_file() else self._link.with_suffix(".bat")
            if not entry.is_file() or not self._set_startup_approval_enabled(entry.name):
                logger.warning("Windows 未确认启用启动项：%s", entry)
                return False
            ok = self.status(target).enabled
            logger.info("启用开机自启：%s result=%s", self._link, ok)
            return ok
        except Exception as exc:
            logger.warning("启用开机自启失败：%s", exc)
            return False

    def repair_if_requested(self, requested: bool, target: Optional[str] = None) -> AutostartStatus:
        """Repair a missing or moved shortcut without overriding Windows disablement."""
        status = self.status(target)
        repairable = {
            "未启用",
            "自启项指向旧程序位置",
            "自启项缺少最小化启动参数",
            "自启项无法读取或已损坏",
        }
        if requested and status.reason in repairable:
            self.enable(target)
            status = self.status(target)
        return status

    def disable(self) -> bool:
        if self._link is None:
            return False
        try:
            for path in (self._link, self._link.with_suffix(".bat")):
                if path.exists():
                    path.unlink()
            logger.info("已禁用开机自启：%s", self._link)
            return True
        except Exception as exc:
            logger.warning("禁用开机自启失败：%s", exc)
            return False

    def _read_entry(self, path: Path) -> tuple[str, str]:
        if path.suffix.lower() == ".bat":
            try:
                text = path.read_text(encoding="utf-8", errors="ignore")
            except OSError:
                return "", ""
            match = re.search(r'start\s+""\s+"([^"]+)"(?:\s+(.+))?', text, re.IGNORECASE)
            return (match.group(1), match.group(2) or "") if match else ("", "")
        try:
            import win32com.client  # type: ignore

            shell = win32com.client.Dispatch("WScript.Shell")
            shortcut = shell.CreateShortCut(str(path))
            return str(shortcut.TargetPath or ""), str(shortcut.Arguments or "")
        except Exception as exc:
            logger.info("读取自启快捷方式失败：%s", exc)
            return "", ""

    @staticmethod
    def _startup_approval_state(entry_name: str) -> str:
        """Return Windows StartupApproved state: enabled, disabled, or unknown."""
        try:
            import winreg

            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, _STARTUP_APPROVED_KEY) as key:
                value, value_type = winreg.QueryValueEx(key, entry_name)
            if value_type != winreg.REG_BINARY or not isinstance(value, bytes) or not value:
                return "unknown"
            return "disabled" if value[0] in (3, 5, 7) else "enabled"
        except FileNotFoundError:
            return "unknown"
        except OSError as exc:
            logger.info("读取 Windows 启动项状态失败：%s", exc)
            return "unknown"

    @staticmethod
    def _set_startup_approval_enabled(entry_name: str) -> bool:
        """Mark an explicitly enabled Startup-folder entry as enabled in Windows."""
        try:
            import winreg

            with winreg.CreateKey(winreg.HKEY_CURRENT_USER, _STARTUP_APPROVED_KEY) as key:
                winreg.SetValueEx(
                    key, entry_name, 0, winreg.REG_BINARY,
                    bytes((2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)),
                )
            return True
        except OSError as exc:
            logger.warning("写入 Windows 启动项状态失败：%s", exc)
            return False

    @staticmethod
    def _normalize_target(target: Optional[str]) -> str:
        if not target:
            return ""
        try:
            return str(Path(target).resolve()).casefold()
        except OSError:
            return str(Path(target).absolute()).casefold()

    @staticmethod
    def _current_exe() -> Optional[str]:
        exe = sys.executable
        return exe if exe and exe.lower().endswith(".exe") else None

    @staticmethod
    def _create_shortcut(target: str, link_path: str) -> None:
        try:
            import win32com.client  # type: ignore

            shell = win32com.client.Dispatch("WScript.Shell")
            shortcut = shell.CreateShortCut(link_path)
            shortcut.TargetPath = target
            shortcut.Arguments = _AUTOSTART_ARGUMENT
            shortcut.WorkingDirectory = os.path.dirname(target)
            shortcut.Description = "RIME 配置小工具"
            shortcut.save()
        except Exception:
            bat_path = Path(link_path).with_suffix(".bat")
            bat_path.write_text(
                f'@echo off\r\nstart "" "{target}" {_AUTOSTART_ARGUMENT}\r\n', encoding="utf-8"
            )
            logger.info("pywin32 不可用，已用 .bat 降级实现自启：%s", bat_path)
