"""Backup and restore panel shared by the maintenance page."""
from __future__ import annotations

from datetime import datetime, timedelta
from pathlib import Path
import sys

from PySide6.QtCore import QUrl, Signal
from PySide6.QtGui import QDesktopServices
from PySide6.QtWidgets import (
    QCheckBox,
    QFileDialog,
    QFormLayout,
    QGridLayout,
    QGroupBox,
    QHBoxLayout,
    QInputDialog,
    QLabel,
    QLineEdit,
    QMessageBox,
    QPushButton,
    QWidget,
)

from src.service.backup_service import BackupService
from src.service.managed_files import managed_scheme
from src.ui.click_activated_combo import ClickActivatedComboBox
from src.ui.click_activated_spin import ClickActivatedSpinBox
from src.ui.restore_preview_dialog import RestorePreviewDialog
from src.ui.visible_checkbox import VisibleCheckBox


class BackupPanel(QGroupBox):
    """Manage backup directory, retention policy, manual backup, and restore."""

    backupRestored = Signal(str)

    def __init__(
        self,
        settings,
        backup: BackupService | None = None,
        environment_provider=None,
        parent: QWidget | None = None,
    ) -> None:
        super().__init__("备份与恢复", parent)
        self._settings = settings
        self._environment_provider = environment_provider
        self._backup = backup or BackupService(
            settings.rime_dir,
            getattr(settings, "backup_count", 5),
            getattr(settings, "backup_dir", ""),
        )
        self._backup_versions_signature: tuple[str, str, int] | None = None
        self._pending_backup_settings: dict[str, object] = {}

        self._build_ui()
        self.refresh()

    # ------------------------------------------------------------------ #
    def _scheme_resolution(self):
        return self._environment_provider() if self._environment_provider is not None else None

    def _managed_scheme_files(self):
        resolution = self._scheme_resolution()
        return getattr(resolution, "files", None) or managed_scheme("rime_frost")

    def _current_schema_id(self) -> str:
        resolution = self._scheme_resolution()
        return str(getattr(resolution, "schema_id", "") or "rime_frost")

    def _scheme_backup_policy(self) -> dict[str, object]:
        if hasattr(self._settings, "scheme_backup_policy"):
            return self._settings.scheme_backup_policy(self._current_schema_id())
        return {
            "backup_count": int(getattr(self._settings, "backup_count", 5)),
            "last_backup_at": str(getattr(self._settings, "last_backup_at", "")),
        }

    def _set_scheme_backup_policy(self, **values) -> None:
        if hasattr(self._settings, "set_scheme_backup_policy"):
            self._settings.set_scheme_backup_policy(self._current_schema_id(), **values)
            return
        if "backup_count" in values:
            self._settings.set("backup_count", int(values["backup_count"]))
        if "last_backup_at" in values:
            self._settings.set("last_backup_at", str(values["last_backup_at"]))

    def _active_rime_dir(self) -> Path | None:
        resolution = self._scheme_resolution()
        if resolution is not None and not resolution.writable:
            return None
        path_text = getattr(self._settings, "rime_dir", "")
        if not path_text:
            return None
        path = Path(path_text)
        return path if path.is_dir() else None

    # ------------------------------------------------------------------ #
    def _build_ui(self) -> None:
        backup_form = QFormLayout(self)

        backup_path_row = QHBoxLayout()
        self._backup_path = QLineEdit(self)
        self._backup_path.setReadOnly(True)
        self._btn_backup_browse = QPushButton("自定义…", self)
        self._btn_backup_browse.clicked.connect(self._on_backup_browse)
        self._btn_backup_default = QPushButton("使用默认", self)
        self._btn_backup_default.clicked.connect(self._on_backup_default)
        self._btn_backup_open = QPushButton("打开备份文件夹", self)
        self._btn_backup_open.clicked.connect(self._open_backup_dir)
        self._lbl_next_backup = QLabel(self)
        self._lbl_next_backup.setProperty("role", "info")
        backup_path_row.addWidget(self._backup_path, 1)
        backup_path_row.addWidget(self._btn_backup_browse)
        backup_path_row.addWidget(self._btn_backup_default)
        backup_path_row.addWidget(self._btn_backup_open)
        backup_form.addRow("备份路径：", backup_path_row)

        self._backup_combo = ClickActivatedComboBox(self)
        self._backup_combo.addItems([str(i) for i in range(1, 6)] + ["自定义…"])
        self._backup_combo.currentTextChanged.connect(self._on_backup_changed)
        self._cb_scheduled_backup = VisibleCheckBox("启用定期备份", self)
        self._backup_interval = ClickActivatedSpinBox(self)
        self._backup_interval.setRange(1, 365)
        self._backup_interval.setFixedWidth(88)
        self._cb_backup_cleanup = VisibleCheckBox("自动清理旧备份（保留最近份数）", self)
        self._btn_backup_settings_save = QPushButton("保存备份设置", self)
        self._btn_backup_settings_save.setObjectName("Primary")
        self._btn_backup_settings_save.clicked.connect(self._save_backup_settings)
        self._btn_backup_now = QPushButton("立即备份", self)
        self._btn_backup_now.setObjectName("Primary")
        self._cb_scheduled_backup.toggled.connect(self._on_scheduled_backup_toggled)
        self._backup_interval.valueChanged.connect(self._on_backup_interval_changed)
        self._cb_backup_cleanup.toggled.connect(self._on_backup_cleanup_toggled)
        self._btn_backup_now.clicked.connect(self._on_backup_now)

        self._restore_file = ClickActivatedComboBox(self)
        self._refresh_restore_file_choices()
        self._restore_version = ClickActivatedComboBox(self)
        self._btn_restore = QPushButton("恢复所选备份", self)
        self._btn_restore.setObjectName("Primary")
        self._btn_restore.clicked.connect(self._on_restore_backup)
        self._btn_restore_preview = QPushButton("恢复前比较", self)
        self._btn_restore_preview.clicked.connect(self._preview_restore_backup)
        self._restore_file.currentIndexChanged.connect(self._refresh_backup_versions)

        backup_settings = QWidget(self)
        settings_grid = QGridLayout(backup_settings)
        settings_grid.setContentsMargins(0, 0, 0, 0)
        settings_grid.setHorizontalSpacing(9)
        settings_grid.setVerticalSpacing(7)
        action_width = 112
        for button in (
            self._btn_backup_settings_save,
            self._btn_backup_now,
            self._btn_restore,
            self._btn_restore_preview,
        ):
            button.setFixedWidth(action_width)

        settings_grid.addWidget(QLabel("保留份数：", backup_settings), 0, 0)
        settings_grid.addWidget(self._backup_combo, 0, 1)
        settings_grid.addWidget(self._cb_scheduled_backup, 0, 2)
        settings_grid.addWidget(self._cb_backup_cleanup, 0, 3)
        settings_grid.addWidget(self._btn_backup_settings_save, 0, 5)

        settings_grid.addWidget(QLabel("恢复：", backup_settings), 1, 0)
        settings_grid.addWidget(self._restore_file, 1, 1)
        settings_grid.addWidget(self._restore_version, 1, 2, 1, 2)
        settings_grid.addWidget(self._btn_restore_preview, 1, 4)
        settings_grid.addWidget(self._btn_backup_now, 1, 5)

        settings_grid.addWidget(QLabel("备份周期：", backup_settings), 2, 0)
        settings_grid.addWidget(self._backup_interval, 2, 1)
        settings_grid.addWidget(QLabel("天", backup_settings), 2, 2)
        self._lbl_next_backup.setContentsMargins(20, 0, 0, 0)
        settings_grid.addWidget(self._lbl_next_backup, 2, 3, 1, 2)
        settings_grid.addWidget(self._btn_restore, 2, 5)
        settings_grid.setColumnStretch(3, 1)
        backup_form.addRow(backup_settings)

        self._lbl_backup_status = QLabel(self)
        self._lbl_backup_status.setWordWrap(True)
        self._lbl_backup_status.setProperty("role", "info")
        self._lbl_backup_status.setVisible(False)
        backup_form.addRow(self._lbl_backup_status)

    # ------------------------------------------------------------------ #
    def refresh(self) -> None:
        policy = self._scheme_backup_policy()
        self._backup.keep = policy["backup_count"]
        self._backup.auto_cleanup = bool(getattr(self._settings, "backup_auto_cleanup", True))
        self._backup.backup_dir = getattr(self._settings, "backup_dir", "")
        if self._backup.location_error:
            self._backup_path.setText("备份目录不可用，请选择自定义目录。")
            self._backup_path.setToolTip(self._backup.location_error)
        elif getattr(sys, "frozen", False) and self._backup.using_default_backup_dir:
            self._backup_path.setText(r"默认：用户文档\RIME 配置小工具\Backups")
            self._backup_path.setToolTip(str(self._backup.backup_dir))
        else:
            self._backup_path.setText(str(self._backup.backup_dir))
            self._backup_path.setToolTip("")
        self._btn_backup_default.setEnabled(bool(getattr(self._settings, "backup_dir", "")))
        self._refresh_restore_file_choices()
        self._refresh_backup_versions()

        bc = policy["backup_count"]
        idx = self._backup_combo.findText(str(bc))
        self._backup_combo.blockSignals(True)
        try:
            if idx >= 0:
                self._backup_combo.setCurrentIndex(idx)
            else:
                self._backup_combo.setCurrentText("自定义…")
        finally:
            self._backup_combo.blockSignals(False)

        self._pending_backup_settings = {
            "backup_count": policy["backup_count"],
            "scheduled_backup_enabled": bool(getattr(self._settings, "scheduled_backup_enabled", False)),
            "backup_interval_days": max(1, min(365, int(getattr(self._settings, "backup_interval_days", 7)))),
            "backup_auto_cleanup": bool(getattr(self._settings, "backup_auto_cleanup", True)),
        }
        for control, value in (
            (self._cb_scheduled_backup, self._pending_backup_settings["scheduled_backup_enabled"]),
            (self._backup_interval, self._pending_backup_settings["backup_interval_days"]),
            (self._cb_backup_cleanup, self._pending_backup_settings["backup_auto_cleanup"]),
        ):
            control.blockSignals(True)
            try:
                control.setChecked(value) if isinstance(control, QCheckBox) else control.setValue(value)
            finally:
                control.blockSignals(False)
        self._refresh_next_backup_label()

    def _refresh_next_backup_label(self) -> None:
        pending = self._pending_backup_settings
        if not pending.get("scheduled_backup_enabled", False):
            self._lbl_next_backup.setText("定期备份未启用")
            return
        interval = max(1, int(pending.get("backup_interval_days", 7)))
        try:
            policy = self._scheme_backup_policy()
            base = datetime.fromisoformat(str(policy.get("last_backup_at", "")))
        except ValueError:
            base = datetime.now()
        self._lbl_next_backup.setText(
            "预计下次备份日期：" + (base + timedelta(days=interval)).strftime("%Y-%m-%d")
        )

    def _open_backup_dir(self) -> None:
        try:
            directory = self._backup.backup_dir
        except OSError as exc:
            QMessageBox.warning(self, "备份目录不可用", str(exc))
            return
        if not self._backup.using_default_backup_dir and not directory.is_dir():
            QMessageBox.warning(
                self, "备份目录不可用", f"原备份目录未创建或已失效，请重新选择：{directory}"
            )
            return
        directory.mkdir(parents=True, exist_ok=True)
        QDesktopServices.openUrl(QUrl.fromLocalFile(str(directory)))

    def _on_backup_changed(self, text: str) -> None:
        if text == "自定义…":
            val, ok = QInputDialog.getInt(
                self,
                "备份保留份数",
                "输入 1~365：",
                int(self._pending_backup_settings.get("backup_count", self._settings.backup_count)),
                1,
                365,
            )
            if ok:
                self._pending_backup_settings["backup_count"] = val
            self._backup_combo.blockSignals(True)
            self._backup_combo.setCurrentText(
                str(self._pending_backup_settings.get("backup_count", self._settings.backup_count))
            )
            self._backup_combo.blockSignals(False)
            return
        try:
            self._pending_backup_settings["backup_count"] = int(text)
        except ValueError:
            return

    def _on_scheduled_backup_toggled(self, enabled: bool) -> None:
        self._pending_backup_settings["scheduled_backup_enabled"] = enabled
        self._refresh_next_backup_label()

    def _on_backup_interval_changed(self, value: int) -> None:
        self._pending_backup_settings["backup_interval_days"] = value
        self._refresh_next_backup_label()

    def _on_backup_cleanup_toggled(self, enabled: bool) -> None:
        self._pending_backup_settings["backup_auto_cleanup"] = enabled

    def _save_backup_settings(self) -> None:
        pending = self._pending_backup_settings
        for key in ("scheduled_backup_enabled", "backup_interval_days", "backup_auto_cleanup"):
            self._settings.set(key, pending[key])
        self._set_scheme_backup_policy(backup_count=pending["backup_count"])
        self._backup.keep = int(pending["backup_count"])
        self._backup.auto_cleanup = bool(pending["backup_auto_cleanup"])
        self._lbl_backup_status.setProperty("role", "success")
        self._lbl_backup_status.setVisible(True)
        self._lbl_backup_status.setText(
            "备份设置已保存："
            + (
                f"每 {pending['backup_interval_days']} 天定期备份。"
                if pending["scheduled_backup_enabled"]
                else "已关闭定期备份。"
            )
        )
        self._refresh_next_backup_label()

    def perform_managed_backup(self, scheduled: bool = False) -> tuple[bool, str]:
        """Back up every file managed by this app, including display metadata."""
        resolution = self._scheme_resolution()
        if resolution is not None and not resolution.writable:
            message = f"备份已停止：{resolution.reason}。"
            self._lbl_backup_status.setProperty("role", "error")
            self._lbl_backup_status.setVisible(True)
            self._lbl_backup_status.setText(message)
            return False, message
        policy = self._scheme_backup_policy()
        self._backup.keep = policy["backup_count"]
        self._backup.auto_cleanup = bool(getattr(self._settings, "backup_auto_cleanup", True))
        files = list(self._managed_scheme_files().backup_files())
        report = self._backup.backup_files_report(files)
        saved = sum(path is not None for path in report.saved.values())
        removed = len(report.removed)
        if not saved:
            message = "当前输入方案没有可备份的文件，未创建备份。"
            self._lbl_backup_status.setProperty("role", "warning")
            self._lbl_backup_status.setVisible(True)
            self._lbl_backup_status.setText(message)
            return False, message
        now = datetime.now().isoformat(timespec="seconds")
        self._set_scheme_backup_policy(last_backup_at=now)
        message = f"已备份当前输入方案的 {saved} 个文件。"
        if removed:
            message += f"已清理 {removed} 份旧备份。"
        elif self._backup.auto_cleanup:
            message += "无需清理旧备份。"
        else:
            message += "未启用旧备份清理。"
        self._lbl_backup_status.setProperty("role", "success" if saved else "warning")
        self._lbl_backup_status.setVisible(True)
        self._lbl_backup_status.setText(message if not scheduled else f"定期备份：{message}")
        self._refresh_backup_versions(force=True)
        self._refresh_next_backup_label()
        return True, message

    def _refresh_restore_file_choices(self) -> None:
        if not hasattr(self, "_restore_file"):
            return
        managed = self._managed_scheme_files()
        previous = self._restore_file.currentData()
        choices = (
            (managed.phrase_filename, "个人词库"),
            (managed.group_filename, "词库分组"),
            (managed.schema_filename, "输入方案"),
            (managed.symbols_filename, "符号表"),
            (managed.display_filename, "拼音显示"),
        )
        self._restore_file.blockSignals(True)
        self._restore_file.clear()
        for filename, purpose in choices:
            self._restore_file.addItem(purpose, filename)
        index = self._restore_file.findData(previous)
        self._restore_file.setCurrentIndex(max(0, index))
        self._restore_file.blockSignals(False)

    def _on_backup_now(self) -> None:
        self.perform_managed_backup()

    def _refresh_backup_versions(self, _index: int = -1, force: bool = False) -> None:
        if self._backup.location_error:
            self._restore_version.clear()
            self._btn_restore.setEnabled(False)
            self._btn_restore_preview.setEnabled(False)
            return
        filename = self._restore_file.currentData()
        try:
            modified = self._backup.backup_dir.stat().st_mtime_ns
        except OSError:
            modified = 0
        signature = (str(filename or ""), str(self._backup.backup_dir), modified)
        if not force and signature == self._backup_versions_signature:
            return
        self._backup_versions_signature = signature
        self._restore_version.clear()
        if not filename:
            self._btn_restore.setEnabled(False)
            self._btn_restore_preview.setEnabled(False)
            return
        for path in self._backup.list_backups(str(filename)):
            self._restore_version.addItem(path.name, str(path))
        available = self._restore_version.count() > 0
        self._btn_restore.setEnabled(available)
        self._btn_restore_preview.setEnabled(available)

    def _on_backup_browse(self) -> None:
        directory = QFileDialog.getExistingDirectory(
            self,
            "选择备份目录",
            "" if self._backup.location_error else str(self._backup.backup_dir),
        )
        if directory:
            self._settings.set("backup_dir", directory)
            self._backup.backup_dir = directory
            self.refresh()

    def _on_backup_default(self) -> None:
        self._settings.set("backup_dir", "")
        self._backup.backup_dir = ""
        self.refresh()

    def _on_restore_backup(self) -> None:
        filename = str(self._restore_file.currentData() or "")
        backup_path = str(self._restore_version.currentData() or "")
        if not filename or not backup_path:
            return
        active_dir = self._active_rime_dir()
        if active_dir is None:
            self._lbl_backup_status.setVisible(True)
            self._lbl_backup_status.setText("Rime 目录未确认或不可用，未执行恢复。")
            return
        answer = QMessageBox.question(
            self,
            "恢复备份",
            f"将用所选备份覆盖 {filename}。恢复前会先备份当前文件，是否继续？",
            QMessageBox.StandardButton.Yes | QMessageBox.StandardButton.No,
            QMessageBox.StandardButton.No,
        )
        if answer != QMessageBox.StandardButton.Yes:
            return
        companion_backup = None
        phrase_filename = self._managed_scheme_files().phrase_filename
        display_filename = self._managed_scheme_files().display_filename
        if filename == phrase_filename:
            try:
                selected_mtime = Path(backup_path).stat().st_mtime
                candidates = self._backup.list_backups(display_filename)
                if candidates:
                    nearest = min(
                        candidates,
                        key=lambda path: abs(path.stat().st_mtime - selected_mtime),
                    )
                    if abs(nearest.stat().st_mtime - selected_mtime) <= 5:
                        companion_backup = nearest
            except OSError:
                companion_backup = None
        try:
            saved = self._backup.backup(filename)
            if (active_dir / filename).is_file() and saved is None:
                raise RuntimeError(f"{filename} 备份失败，未执行恢复")
            if filename == phrase_filename:
                saved = self._backup.backup(display_filename)
                if (active_dir / display_filename).is_file() and saved is None:
                    raise RuntimeError(f"{display_filename} 备份失败，未执行恢复")
        except Exception as exc:
            self._lbl_backup_status.setVisible(True)
            self._lbl_backup_status.setText(f"恢复前备份失败：{exc}")
            return
        ok = False
        try:
            ok = self._backup.restore(backup_path, filename)
            if ok and companion_backup is not None:
                companion_ok = self._backup.restore(str(companion_backup), display_filename)
                if not companion_ok:
                    raise RuntimeError("显示拼音文件恢复失败；请重试或核对备份。")
        except Exception as exc:
            self._lbl_backup_status.setVisible(True)
            prefix = f"已恢复 {filename}，但后续恢复失败" if ok else "恢复未完成，请核对文件与备份"
            self._lbl_backup_status.setText(f"{prefix}：{exc}")
            self.backupRestored.emit(self._settings.rime_dir)
            self._refresh_backup_versions(force=True)
            return
        if ok:
            self._lbl_backup_status.setVisible(True)
            self._lbl_backup_status.setText(f"已恢复：{filename}；尚未应用，请重新部署。")
            self.backupRestored.emit(self._settings.rime_dir)
            self._refresh_backup_versions(force=True)
        else:
            self._lbl_backup_status.setVisible(True)
            self._lbl_backup_status.setText("恢复失败：备份文件不存在或无法读取。")

    def _preview_restore_backup(self) -> None:
        filename = str(self._restore_file.currentData() or "")
        backup_value = str(self._restore_version.currentData() or "")
        if not filename or not backup_value:
            return
        current = Path(self._settings.rime_dir) / filename
        backup = Path(backup_value)
        try:
            RestorePreviewDialog(current, backup, filename, self).exec()
        except OSError as exc:
            QMessageBox.warning(self, "无法比较", str(exc))
