from __future__ import annotations

from pathlib import Path
from types import SimpleNamespace
from unittest.mock import MagicMock

import pytest

from src.service.file_transaction import FileChange, FileTransactionError, TransactionalFileWriter, capture_revision
from src.ui.main_window import MainWindow


def _window(qapp, app_context):
    return MainWindow(app_context, background_tasks_enabled=False)


def test_save_during_debounce_marks_running_deploy_for_exactly_one_rerun(qapp, app_context):
    window = _window(qapp, app_context)
    manager = window._phrase_manager
    app_context.settings.auto_deploy = True
    coordinator = manager._deploy_coordinator
    coordinator.running = True
    manager._deploy_generation = manager._save_generation
    coordinator._results.put((True, "旧版本部署完成"))
    preview = MagicMock()
    manager._rime_preview_service = preview
    request = MagicMock(return_value=True)
    coordinator.request = request
    completed = MagicMock()
    manager.manualDeploymentCompleted.connect(completed)
    manager._schedule_deploy()
    manager._schedule_deploy()
    assert coordinator.pending
    manager._drain_deploy_results()
    request.assert_called_once_with()
    preview.invalidate_after_deploy.assert_not_called()
    completed.assert_not_called()
    assert not manager._auto_deploy_timer.isActive()
    assert "最新改动" in manager._status.text()
    window.dispose()


def test_save_with_auto_deploy_off_rejects_older_result(qapp, app_context):
    window = _window(qapp, app_context)
    manager = window._phrase_manager
    preview = MagicMock()
    manager._rime_preview_service = preview
    manager._deploy_coordinator.running = True
    manager._deploy_coordinator._results.put((True, "旧版本"))
    manager._schedule_deploy()
    manager._drain_deploy_results()
    preview.invalidate_after_deploy.assert_not_called()
    assert "最新改动尚未应用" in manager._status.text()
    window.dispose()


def test_reattach_discards_old_deploy_result(qapp, app_context):
    window = _window(qapp, app_context)
    manager = window._phrase_manager
    manager._deploy_coordinator.running = True
    manager._deploy_coordinator._results.put((True, "旧目录"))
    preview = MagicMock()
    manager.reattach(app_context.phrase_repo, app_context.group_service,
                     app_context.backup_service, rime_preview_service=preview)
    manager._drain_deploy_results()
    preview.invalidate_after_deploy.assert_not_called()
    window.dispose()


def test_input_habits_requests_latest_files_even_while_busy(qapp, app_context):
    window = _window(qapp, app_context)
    page = window._ensure_input_widget()
    request = MagicMock(return_value=True)
    window._phrase_manager.request_manual_deploy = request
    page._save_changes()
    request.assert_called_once_with(rerun_if_running=True)
    page.activate()
    assert not page._save.isEnabled()
    window.dispose()


def test_input_habits_changed_scheme_cannot_be_reported_applied(qapp, tmp_path):
    from src.service.backup_service import BackupService
    from src.service.rime_patch_service import RimePatchService
    from src.ui.configuration_pages import InputHabitsWidget
    service = RimePatchService(str(tmp_path), BackupService(str(tmp_path)),
                               TransactionalFileWriter(tmp_path / "journal"))
    resolution = SimpleNamespace(schema_id="rime_frost", writable=True, reason="test",
                                  files=SimpleNamespace(display_name="白霜"))
    page = InputHabitsWidget(lambda: service, lambda: resolution, lambda: True)
    page.activate()
    page._save_changes()
    resolution.schema_id = "wanxiang"
    page.show_deployment_result(True, "旧方案已部署")
    assert "旧部署结果不能确认" in page._status.text()
    assert not page._save.isEnabled()


@pytest.mark.parametrize("failure", ["none", "permission"])
def test_workbench_backup_failure_retains_edits_and_stops_save(qapp, app_context, monkeypatch, failure):
    window = _window(qapp, app_context)
    manager = window._phrase_manager
    original = app_context.phrase_repo.path.read_bytes()
    manager._repo.upsert("隔离测试", "geliceshi", 5)
    manager._mark_dirty()
    def backup(filename):
        if failure == "permission":
            raise PermissionError("不可写备份")
        return None
    monkeypatch.setattr(app_context.backup_service, "backup", backup)
    manager._on_save()
    assert app_context.phrase_repo.path.read_bytes() == original
    assert manager.has_unsaved_changes()
    assert "保存失败" in manager._status.text()
    window.dispose()


def test_external_phrase_edit_is_not_overwritten(qapp, app_context):
    window = _window(qapp, app_context)
    manager = window._phrase_manager
    manager._repo.upsert("暂存词", "zancunci", 5)
    manager._mark_dirty()
    external = b"external\text\t9\n"
    manager._repo.path.write_bytes(external)
    manager._on_save()
    assert manager._repo.path.read_bytes() == external
    assert manager.has_unsaved_changes()
    assert "其他程序修改" in manager._status.text()
    window.dispose()


def test_prepared_transaction_conflict_preserves_external_bytes_and_journal(tmp_path, monkeypatch):
    from src.service import file_transaction
    target = tmp_path / "custom_phrase.txt"
    target.write_bytes(b"old")
    writer = TransactionalFileWriter(tmp_path / "journal")
    expected = capture_revision(target)
    real = file_transaction._write_manifest
    def prepare_conflict(path, transaction_id, state, entries, **kwargs):
        real(path, transaction_id, state, entries, **kwargs)
        if state == "prepared":
            target.write_bytes(b"external")
    monkeypatch.setattr(file_transaction, "_write_manifest", prepare_conflict)
    with pytest.raises(FileTransactionError, match="外部修改"):
        writer.commit([FileChange(target, b"new", expected)])
    assert target.read_bytes() == b"external"
    assert list((tmp_path / "journal").glob("*/manifest.json"))
    with pytest.raises(FileTransactionError, match="外部修改"):
        writer.recover_pending()
    assert target.read_bytes() == b"external"


def test_deployer_exit_without_server_is_unverified(tmp_path, monkeypatch):
    from src.service.deploy_service import DeployService
    exe = tmp_path / "WeaselDeployer.exe"
    exe.touch()
    monkeypatch.setattr(DeployService, "_detect", lambda self: str(exe))
    monkeypatch.setattr("src.service.deploy_service.time.sleep", lambda seconds: None)
    service = DeployService()
    ok, message = service._wait_for_server_ready()
    assert not ok
    assert "无法自动确认" in message


def test_import_reports_recovery_deploy_failure():
    from src.service.wanxiang_import import _recovery_message
    text = _recovery_message(RuntimeError("原部署失败"), lambda: (False, "恢复部署超时"))
    assert "已恢复原文件" in text
    assert "恢复后的部署失败或无法验证" in text
    assert "恢复部署超时" in text


def test_prepared_external_payload_survives_repeated_recovery(tmp_path, monkeypatch):
    from src.service import file_transaction
    target = tmp_path / "phrase.txt"
    target.write_bytes(b"old")
    writer = TransactionalFileWriter(tmp_path / "journal")
    expected = capture_revision(target)
    real = file_transaction._write_manifest
    def conflict(path, transaction_id, state, entries, **kwargs):
        real(path, transaction_id, state, entries, **kwargs)
        if state == "prepared":
            target.write_bytes(b"new")
    monkeypatch.setattr(file_transaction, "_write_manifest", conflict)
    with pytest.raises(FileTransactionError):
        writer.commit([FileChange(target, b"new", expected)])
    for _ in range(2):
        with pytest.raises(FileTransactionError):
            writer.recover_pending()
        assert target.read_bytes() == b"new"


def test_migrated_transaction_outside_confirmed_root_is_preserved(tmp_path, monkeypatch):
    import json
    old = tmp_path / "旧用户" / "phrase.txt"
    old.parent.mkdir()
    old.write_bytes(b"external")
    journal = tmp_path / "journal" / "tx"
    journal.mkdir(parents=True)
    (journal / "manifest.json").write_text(json.dumps({
        "state": "applying", "entries": [{"target": str(old)}]}), encoding="utf-8")
    writer = TransactionalFileWriter(tmp_path / "journal")
    assert writer.recover_pending(allowed_root=tmp_path / "当前用户") == []
    assert old.read_bytes() == b"external"
    assert journal.exists()


def test_sidecar_cached_same_size_external_change_is_not_authorized(qapp, app_context):
    import os
    window = _window(qapp, app_context)
    manager = window._phrase_manager
    groups = manager._groups
    groups.add_group("甲组")
    original_revision = groups.loaded_revision
    original_stat = groups.path.stat()
    external = groups.path.read_text(encoding="utf-8").replace("甲组", "乙组")
    groups.path.write_bytes(external.encode("utf-8"))
    os.utime(groups.path, ns=(original_stat.st_atime_ns, original_stat.st_mtime_ns))
    groups.load()
    assert groups.loaded_revision == original_revision
    manager._mark_dirty()
    manager._on_save()
    assert groups.path.read_text(encoding="utf-8") == external
    assert "其他程序修改" in manager._status.text()
    window.dispose()


def test_new_environment_save_reruns_after_old_environment_finishes(qapp, app_context):
    window = _window(qapp, app_context)
    manager = window._phrase_manager
    app_context.settings.auto_deploy = True
    manager._deploy_coordinator.running = True
    manager._deploy_coordinator._results.put((True, "旧环境"))
    manager.reattach(app_context.phrase_repo, app_context.group_service, app_context.backup_service)
    request = MagicMock(return_value=True)
    manager._deploy_coordinator.request = request
    manager._schedule_deploy()
    manager._drain_deploy_results()
    request.assert_called_once_with()
    assert manager._deploy_environment == manager._environment_generation
    window.dispose()


def test_delete_backup_failure_is_visible_and_does_not_modify(qapp, app_context, monkeypatch):
    window = _window(qapp, app_context)
    manager = window._phrase_manager
    phrase = next(item for item in manager._repo.all()
                  if sum(other.text == item.text for other in manager._repo.all()) == 1)
    before = manager._repo.path.read_bytes()
    count = manager._repo.count()
    monkeypatch.setattr("src.ui.phrase_manager.confirm_delete", lambda *args: True)
    monkeypatch.setattr(manager._backup, "backup", lambda name: None)
    manager._on_delete(phrase)
    assert manager._repo.path.read_bytes() == before
    assert manager._repo.count() == count
    assert "保存失败" in manager._status.text()
    assert not manager._auto_deploy_timer.isActive()
    window.dispose()


def test_symbols_shared_deployment_reports_final_failure(qapp, app_context):
    window = _window(qapp, app_context)
    widget = window._ensure_symbols_widget()
    app_context.settings.auto_deploy = True
    widget._deploy_request = lambda: True
    widget._repo.add_category("/upgrade")
    widget._mark_dirty()
    widget._on_save()
    assert "等待结果" in widget._status.text()
    window._phrase_manager.autoDeploymentCompleted.emit(False, "已保存，尚未确认应用。部署超时")
    assert "部署超时" in widget._status.text()
    assert widget._pending_deployment is None
    window.dispose()


def test_symbols_rejects_changed_file_result(qapp, app_context):
    window = _window(qapp, app_context)
    widget = window._ensure_symbols_widget()
    app_context.settings.auto_deploy = True
    widget._deploy_request = lambda: True
    widget._repo.add_category("/upgrade")
    widget._mark_dirty()
    widget._on_save()
    widget._repo.path.write_bytes(b"symbols: {}\n")
    window._phrase_manager.autoDeploymentCompleted.emit(True, "已保存并完成自动部署")
    assert "文件已变化" in widget._status.text()
    window.dispose()


def test_non_file_target_finishes_deployment_as_unverified(qapp, app_context):
    window = _window(qapp, app_context)
    manager = window._phrase_manager
    manager._deploy_file_version = manager._deployment_file_version()
    manager._deploy_coordinator.running = True
    manager._deploy_coordinator._results.put((True, "进程退出"))
    target = manager._repo.path.parent / "symbols_v.yaml"
    target.unlink()
    target.mkdir()
    manager._drain_deploy_results()
    assert "无法确认" in manager._status.text()
    assert manager._deployment_file_version()[0] == "unreadable"
    window.dispose()


def test_unapplied_external_payload_survives_repeated_applying_recovery(tmp_path, monkeypatch):
    from src.service import file_transaction
    target = tmp_path / "phrase.txt"
    target.write_bytes(b"old")
    writer = TransactionalFileWriter(tmp_path / "journal")
    def replace_locked(staged, destination):
        destination.write_bytes(b"new")  # External write; our staged file is unconsumed.
        raise PermissionError("locked")
    monkeypatch.setattr(file_transaction, "_replace_staged", replace_locked)
    with pytest.raises(FileTransactionError, match="外部修改"):
        writer.commit([FileChange(target, b"new", capture_revision(target))])
    for _ in range(2):
        with pytest.raises(FileTransactionError, match="外部修改"):
            writer.recover_pending()
        assert target.read_bytes() == b"new"


def test_saved_symbols_are_not_reported_as_save_failure_when_deploy_request_raises(qapp, app_context):
    window = _window(qapp, app_context)
    widget = window._ensure_symbols_widget()
    app_context.settings.auto_deploy = True
    def unavailable():
        raise RuntimeError("部署请求失败")
    widget._deploy_request = unavailable
    widget._repo.add_category("/upgrade")
    widget._mark_dirty()
    widget._on_save()
    assert not widget._dirty
    assert "已保存" in widget._status.text() and "部署请求失败" in widget._status.text()
    assert "/upgrade" in widget._repo.path.read_text(encoding="utf-8")
    window.dispose()


def test_saved_input_settings_report_deploy_request_failure(qapp, app_context):
    window = _window(qapp, app_context)
    page = window._ensure_input_widget()
    def unavailable():
        raise RuntimeError("部署请求失败")
    page._deploy_request = unavailable
    page._page_size.setValue(7)
    page._save_changes()
    assert "已保存" in page._status.text() and "部署请求失败" in page._status.text()
    assert not page._apply_pending
    assert "7" in (app_context.phrase_repo.path.parent / page.filename).read_text(encoding="utf-8")
    window.dispose()
