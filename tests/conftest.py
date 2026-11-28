"""pytest 公共夹具。

- 将项目根加入 sys.path（使 import src.xxx 可用）
- 设置 QT_QPA_PLATFORM=offscreen（无显示环境跑 GUI 构造检查）
- 提供临时 Rime 目录（从 fixtures 拷贝）与 AppContext
"""
from __future__ import annotations

import os
import shutil
import sys
import tempfile
from pathlib import Path

import pytest

# Isolate collection-time loggers/caches as well as fixtures and child workers.
# Keep this before any src import; per-test monkeypatches cannot protect imports.
_ISOLATED_USER = Path(tempfile.mkdtemp(prefix="rimeconfig-tests-"))
for _key, _name in (("LOCALAPPDATA", "Local"), ("APPDATA", "Roaming"),
                    ("USERPROFILE", "User"), ("HOME", "User")):
    os.environ[_key] = str(_ISOLATED_USER / _name)
os.environ["RIME_USER_DIR"] = str(_ISOLATED_USER / "unconfigured-rime")
os.environ["RIME_CONFIG_USER_ROOT"] = str(_ISOLATED_USER)
os.environ["RIME_CONFIG_GUI_TEST"] = "1"


@pytest.fixture(autouse=True)
def isolate_external_services(monkeypatch):
    """No real registry discovery, startup writes or network in this suite.

    Tests of these boundaries install their own explicit mocks afterwards.
    Real child Python hosts and PowerShell parser checks remain available.
    """
    import socket
    from src.config.rime_path_detector import RimePathDetector
    from src.service.autostart import Autostart

    monkeypatch.setattr(RimePathDetector, "_detect_from_registry", lambda self: None)
    monkeypatch.setattr(Autostart, "_startup_approval_state", staticmethod(lambda name: "unknown"))
    monkeypatch.setattr(Autostart, "_set_startup_approval_enabled", staticmethod(lambda name: False))

    def blocked(*args, **kwargs):
        raise RuntimeError("Real network/registry action blocked in isolated tests")

    monkeypatch.setattr(socket.socket, "connect", blocked)
    if sys.platform == "win32":
        import winreg
        monkeypatch.setattr(winreg, "CreateKey", blocked)
        monkeypatch.setattr(winreg, "SetValueEx", blocked)

# 无显示环境：必须在 import PySide6 之前设置
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

FIXTURES = Path(__file__).resolve().parent / "fixtures"

# 参与测试的真实文件名
PHRASE = "sample_custom_phrase.txt"
SCHEMA = "sample_rime_frost.schema.yaml"
SYMBOLS = "sample_symbols_v.yaml"


@pytest.fixture(scope="session")
def qapp():
    """全局 QApplication（offscreen）。"""
    from PySide6.QtWidgets import QApplication

    app = QApplication.instance() or QApplication([])
    yield app
    # 不退出，避免影响其它用例


@pytest.fixture(autouse=True)
def cleanup_qt_widgets():
    """Destroy test top-levels so global repolish does not grow per test."""
    yield
    from PySide6.QtCore import QCoreApplication, QEvent
    from PySide6.QtWidgets import QApplication

    app = QApplication.instance()
    if app is None:
        return
    for widget in tuple(app.topLevelWidgets()):
        dispose = getattr(widget, "dispose", None)
        if callable(dispose):
            try:
                dispose()
            except (RuntimeError, AttributeError):
                pass
        try:
            widget.hide()
            widget.deleteLater()
        except RuntimeError:
            pass
    QCoreApplication.sendPostedEvents(None, QEvent.Type.DeferredDelete)
    app.processEvents()


@pytest.fixture()
def temp_rime_dir(tmp_path) -> Path:
    """构造临时 Rime 目录，拷贝 fixtures 并重命名为真实文件名。"""
    d = tmp_path / "Rime"
    d.mkdir()
    shutil.copy(FIXTURES / PHRASE, d / "custom_phrase.txt")
    shutil.copy(FIXTURES / SCHEMA, d / "rime_frost.schema.yaml")
    shutil.copy(FIXTURES / SYMBOLS, d / "symbols_v.yaml")
    (d / "default.custom.yaml").write_text(
        "patch:\n  schema_list:\n    - schema: rime_frost\n", encoding="utf-8",
    )
    (d / "user.yaml").write_text(
        "var:\n  previously_selected_schema: rime_frost\n", encoding="utf-8",
    )
    return d


@pytest.fixture()
def app_context(temp_rime_dir, monkeypatch):
    """构建指向临时目录的 AppContext。"""
    from src.app_context import AppContext
    from src.settings import Settings

    settings_file = temp_rime_dir.parent / "settings.json"
    monkeypatch.setattr("src.settings.settings_path", lambda: settings_file)
    monkeypatch.setattr("src.app_context.settings_path", lambda: settings_file)
    monkeypatch.setattr("src.service.deploy_service.DeployService._detect", lambda self: None)
    settings = Settings()

    settings.rime_dir = str(temp_rime_dir)
    settings.backup_count = 5
    settings.hotkey_enabled = False
    settings.set("wanxiang_auto_check", False)
    context = AppContext.build(settings)
    yield context
    context.shutdown()


@pytest.fixture()
def phrase_repo(temp_rime_dir):
    from src.repo.phrase_repo import PhraseRepo

    return PhraseRepo(str(temp_rime_dir / "custom_phrase.txt"))


@pytest.fixture()
def backup_service(temp_rime_dir):
    from src.service.backup_service import BackupService

    return BackupService(str(temp_rime_dir), keep=5)
