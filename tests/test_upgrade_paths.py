from __future__ import annotations

import json
from pathlib import Path

import pytest

from src.config import paths
from src.config.rime_path_detector import RimePathDetector
from src.service.backup_service import BackupService
from src.settings import Settings


def test_isolation_precedes_known_folders(monkeypatch, tmp_path):
    root = tmp_path / "张 三" / "迁移 F 盘"
    monkeypatch.setenv("RIME_CONFIG_USER_ROOT", str(root))
    monkeypatch.setattr(paths, "_known_folder", lambda name: pytest.fail("escaped isolation"))
    assert paths.local_appdata_dir() == root / "Local"
    assert paths.roaming_appdata_dir() == root / "Roaming"
    assert paths.documents_dir() == root / "Documents"
    assert paths.startup_dir() == root / "Startup"
    assert paths.user_config_dir() == root / "Local" / "RimeConfig"


def test_redirected_documents_and_startup(monkeypatch, tmp_path):
    monkeypatch.delenv("RIME_CONFIG_USER_ROOT")
    roaming = tmp_path / "Roaming"
    monkeypatch.setenv("APPDATA", str(roaming))
    folders = {"Documents": tmp_path / "OneDrive 文档", "Startup": tmp_path / "重定向 启动",
               "Roaming": roaming, "Local": tmp_path / "Local"}
    monkeypatch.setattr(paths, "_known_folder", folders.get)
    assert paths.documents_dir() == folders["Documents"]
    assert paths.startup_dir() == folders["Startup"]
    monkeypatch.setattr("src.service.backup_service.sys.frozen", True, raising=False)
    assert BackupService(tmp_path).backup_dir.is_relative_to(folders["Documents"])


def test_explicit_appdata_override_and_legacy_fallback(monkeypatch, tmp_path):
    monkeypatch.delenv("RIME_CONFIG_USER_ROOT")
    monkeypatch.delenv("LOCALAPPDATA")
    monkeypatch.setenv("APPDATA", str(tmp_path / "覆盖 Roaming"))
    monkeypatch.setattr(paths, "_known_folder", lambda name: tmp_path / "真实用户" / name)
    assert paths.user_config_dir() == tmp_path / "覆盖 Roaming" / "RimeConfig"
    assert paths.startup_dir().is_relative_to(tmp_path / "覆盖 Roaming")


def test_missing_environment_known_folder_and_failure(monkeypatch, tmp_path):
    monkeypatch.delenv("RIME_CONFIG_USER_ROOT")
    monkeypatch.delenv("APPDATA")
    monkeypatch.delenv("LOCALAPPDATA")
    monkeypatch.setattr(paths, "_known_folder", lambda name: tmp_path / name)
    assert paths.user_config_dir() == tmp_path / "Local" / "RimeConfig"
    monkeypatch.setattr(paths, "_known_folder", lambda name: None)
    if paths.os.name == "nt":
        with pytest.raises(OSError, match="文档目录"):
            paths.documents_dir()
    with pytest.raises(OSError, match="启动目录"):
        paths.startup_dir()


def test_valid_manual_temp_directory_is_never_redetected(monkeypatch, tmp_path):
    rime = tmp_path / "测试 Rime"
    rime.mkdir()
    settings_file = tmp_path / "settings.json"
    settings_file.write_text(json.dumps({"rime_dir": str(rime)}), encoding="utf-8")
    monkeypatch.setattr("src.settings.settings_path", lambda: settings_file)
    monkeypatch.setattr(RimePathDetector, "detect", lambda self: pytest.fail("manual path redetected"))
    settings = Settings()
    assert settings.rime_dir == str(rime)
    assert settings.is_rime_dir_valid()


def test_stale_configured_path_is_preserved_not_created(monkeypatch, tmp_path):
    stale = tmp_path / "旧 用户" / "Rime"
    settings_file = tmp_path / "settings.json"
    settings_file.write_text(json.dumps({"rime_dir": str(stale)}), encoding="utf-8")
    monkeypatch.setattr("src.settings.settings_path", lambda: settings_file)
    monkeypatch.setattr(RimePathDetector, "detect", lambda self: pytest.fail("silently replaced stale path"))
    settings = Settings()
    assert settings.rime_dir == str(stale)
    assert not settings.is_rime_dir_valid()
    assert "原路径保留" in settings.rime_path_warning
    assert not stale.exists()


def test_detector_refuses_multiple_candidates_and_deduplicates(monkeypatch, tmp_path):
    roaming = tmp_path / "Roaming"
    first, second = roaming / "Rime", tmp_path / "另一个 Rime"
    first.mkdir(parents=True)
    second.mkdir()
    monkeypatch.setattr("src.config.rime_path_detector.roaming_appdata_dir", lambda: roaming)
    monkeypatch.setenv("RIME_USER_DIR", str(second))
    detector = RimePathDetector()
    assert detector.candidates() == [str(first), str(second)]
    assert detector.detect() is None
    monkeypatch.setenv("RIME_USER_DIR", str(first))
    assert detector.detect() == str(first)


def test_foreign_profile_provenance(monkeypatch):
    monkeypatch.setenv("USERPROFILE", "C:/Users/新 用户")
    assert paths.foreign_user_path("C:/Users/旧用户/AppData/Roaming/Rime")
    assert not paths.foreign_user_path("C:/Users/新 用户/AppData/Roaming/Rime")
    assert not paths.foreign_user_path("F:/输入 法/Rime")
    assert not paths.foreign_user_path("G:/输入 法/Rime")


def test_custom_backup_missing_or_unwritable_blocks_write(tmp_path, monkeypatch):
    source = tmp_path / "Rime"
    source.mkdir()
    (source / "custom_phrase.txt").write_bytes(b"original")
    missing = tmp_path / "旧 用户" / "Backups"
    service = BackupService(str(source), backup_dir=str(missing))
    with pytest.raises(OSError, match="自定义备份目录不可用"):
        service.backup("custom_phrase.txt")
    assert not missing.exists()
    custom = tmp_path / "备份"
    custom.mkdir()
    service.backup_dir = str(custom)
    def deny(*args, **kwargs):
        raise PermissionError("模拟不可写")
    monkeypatch.setattr("src.service.backup_service.copy2", deny)
    with pytest.raises(PermissionError, match="不可写"):
        service.backup("custom_phrase.txt")
    assert (source / "custom_phrase.txt").read_bytes() == b"original"


def test_unavailable_startup_does_not_invent_directory(monkeypatch, tmp_path):
    from src.service.autostart import Autostart
    def unavailable():
        raise OSError("启动目录不可用")
    monkeypatch.setattr("src.service.autostart.startup_dir", unavailable)
    service = Autostart()
    target = tmp_path / "RimeConfig.exe"
    target.touch()
    assert not service.enable(str(target))
    assert not service.disable()
    assert "不可用" in service.status().reason


def test_invalid_manual_deployer_does_not_fallback(tmp_path, monkeypatch):
    from types import SimpleNamespace
    from src.service.deploy_service import DeployService
    monkeypatch.setattr(DeployService, "_search_exe", lambda self: pytest.fail("manual target replaced"))
    assert not DeployService(SimpleNamespace(deployer_path=str(tmp_path / "old.exe"))).available


def test_unavailable_documents_keeps_settings_usable_and_blocks_backup(qapp, temp_rime_dir, monkeypatch):
    from src.ui.backup_panel import BackupPanel
    from src.ui.settings_widget import SettingsWidget
    from types import SimpleNamespace
    monkeypatch.setattr("src.service.backup_service.sys.frozen", True, raising=False)
    def unavailable():
        raise OSError("模拟文档目录不可用")
    monkeypatch.setattr("src.service.backup_service.documents_dir", unavailable)
    backup = BackupService(str(temp_rime_dir))
    assert backup.location_error
    assert backup.list_backups("custom_phrase.txt") == []
    with pytest.raises(OSError, match="不可用"):
        backup.backup("custom_phrase.txt")
    settings = Settings()
    settings.rime_dir = str(temp_rime_dir)
    deploy = SimpleNamespace(available=False, deployer_path="", redetect=lambda: None)
    SettingsWidget(settings, SimpleNamespace(enabled=False), deploy, backup=backup)
    panel = BackupPanel(settings, backup=backup)
    assert "不可用" in panel._backup_path.text()
    replacement = temp_rime_dir / "新备份"
    replacement.mkdir()
    backup.backup_dir = str(replacement)
    assert not backup.location_error
    assert backup.backup("custom_phrase.txt") is not None
