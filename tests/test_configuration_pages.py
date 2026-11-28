from __future__ import annotations

from types import SimpleNamespace
from unittest.mock import MagicMock

import pytest
import yaml

from src.service.backup_service import BackupService
from src.service.file_transaction import TransactionalFileWriter
from src.service.rime_patch_service import RimePatchService
from src.ui.configuration_pages import InputHabitsWidget


def _providers(tmp_path, schema_id: str = "wanxiang"):
    (tmp_path / "backups").mkdir(exist_ok=True)
    service = RimePatchService(
        str(tmp_path), BackupService(tmp_path, 3, tmp_path / "backups"),
        TransactionalFileWriter(tmp_path / "transactions"),
    )
    files = SimpleNamespace(display_name="万象拼音" if schema_id == "wanxiang" else "白霜拼音")
    resolution = SimpleNamespace(
        schema_id=schema_id, files=files, writable=True, reason="test",
    )
    return lambda: service, lambda: resolution


def test_input_habits_supports_multiple_paging_pairs_without_ctrl(qapp, tmp_path) -> None:
    service, environment = _providers(tmp_path)
    page = InputHabitsWidget(service, environment)
    page.activate()
    page._paging_brackets.setChecked(True)
    page._paging_comma.setChecked(True)
    page._select_extra.setChecked(True)

    updates = page._updates()
    accepts = {item["accept"] for item in updates["key_binder/bindings/+"]}

    assert {"bracketleft", "bracketright", "comma", "period"} <= accepts
    assert {"semicolon", "apostrophe"} <= accepts
    assert not any("Control" in value or "Ctrl" in value for value in accepts)
    assert page.filename == "wanxiang.custom.yaml"
    assert "wanxiang_english/english_spacing" in updates


def test_input_habits_maps_caps_lock_switch_to_direct_ascii_mode(
    qapp, tmp_path,
) -> None:
    (tmp_path / "wanxiang.custom.yaml").write_text(
        "patch:\n  ascii_composer/good_old_caps_lock: false\n",
        encoding="utf-8",
    )
    service, environment = _providers(tmp_path)
    page = InputHabitsWidget(service, environment)
    page.activate()

    assert page._wx_caps_lock_ascii.isChecked()
    assert page._updates()["ascii_composer/good_old_caps_lock"] is False

    page._wx_caps_lock_ascii.setChecked(False)

    assert page._updates()["ascii_composer/good_old_caps_lock"] is True


def test_caps_lock_ascii_setting_is_off_by_default_and_wanxiang_only(
    qapp, tmp_path,
) -> None:
    service, environment = _providers(tmp_path, schema_id="rime_frost")
    page = InputHabitsWidget(service, environment)
    page.activate()

    assert not page._wx_caps_lock_ascii.isChecked()
    page._wx_caps_lock_ascii.setChecked(True)

    assert "ascii_composer/good_old_caps_lock" not in page._updates()


def test_input_habits_save_and_apply_waits_for_explicit_deploy_result(
    qapp, tmp_path,
) -> None:
    service, environment = _providers(tmp_path)
    deploy = MagicMock(return_value=True)
    page = InputHabitsWidget(service, environment, deploy)
    page.activate()
    page._page_size.setValue(7)

    page._save_changes()

    deploy.assert_called_once_with()
    assert page._apply_pending is True
    assert page._save.isEnabled() is False
    assert "正在应用" in page._status.text()

    (tmp_path / "build").mkdir()
    (tmp_path / "build" / "wanxiang.schema.yaml").write_text(
        "translator:\n  enable_user_dict: true\n", encoding="utf-8",
    )
    page.show_deployment_result(True, "部署完成，算法服务已恢复。")

    assert page._apply_pending is False
    assert page._save.isEnabled() is True
    assert "已保存并完成部署" in page._status.text()


def test_input_habits_reports_saved_but_not_applied_when_deploy_cannot_start(
    qapp, tmp_path,
) -> None:
    service, environment = _providers(tmp_path)
    page = InputHabitsWidget(service, environment, lambda: False)
    page.activate()

    page._save_changes()

    assert page._apply_pending is False
    assert page._save.isEnabled() is True
    assert "已保存，但尚未应用" in page._status.text()


@pytest.mark.parametrize("schema_id", ["rime_frost", "wanxiang"])
@pytest.mark.parametrize("enabled", [False, True])
def test_learning_toggle_round_trip_and_preserves_phrases(
    qapp, tmp_path, schema_id, enabled,
) -> None:
    phrases = tmp_path / "custom_phrase.txt"
    phrases.write_text("手工短语\tceshi\t100\n", encoding="utf-8")
    original = phrases.read_bytes()
    custom = tmp_path / f"{schema_id}.custom.yaml"
    custom.write_text("patch:\n  custom_phrase/initial_quality: 99\n", encoding="utf-8")
    service, environment = _providers(tmp_path, schema_id)
    page = InputHabitsWidget(service, environment)
    page.activate()
    assert page._user_dict.isEnabled()
    page._user_dict.setChecked(enabled)
    page._save_changes()

    patch = yaml.safe_load(custom.read_text(encoding="utf-8"))["patch"]
    assert patch["translator/enable_user_dict"] is enabled
    assert patch["custom_phrase/initial_quality"] == 99
    assert phrases.read_bytes() == original
    page._load()
    assert page._user_dict.isChecked() is enabled


@pytest.mark.parametrize(
    "source, deployed, patch, expected",
    [
        (None, None, {}, True),
        (False, None, {}, False),
        (False, True, {}, True),
        (True, False, {}, False),
        (True, True, {"translator/enable_user_dict": False}, False),
        (False, False, {"translator": {"enable_user_dict": True}}, True),
    ],
)
def test_learning_state_uses_saved_then_deployed_then_source(
    qapp, tmp_path, source, deployed, patch, expected,
) -> None:
    if source is not None:
        (tmp_path / "rime_frost.schema.yaml").write_text(
            yaml.safe_dump({"translator": {"enable_user_dict": source}}), encoding="utf-8",
        )
    if deployed is not None:
        (tmp_path / "build").mkdir()
        (tmp_path / "build" / "rime_frost.schema.yaml").write_text(
            yaml.safe_dump({"translator": {"enable_user_dict": deployed}}), encoding="utf-8",
        )
    (tmp_path / "rime_frost.custom.yaml").write_text(
        yaml.safe_dump({"patch": patch}), encoding="utf-8",
    )
    service, environment = _providers(tmp_path, "rime_frost")
    page = InputHabitsWidget(service, environment)
    page.activate()
    assert page._user_dict.isChecked() is expected


@pytest.mark.parametrize("compiled", [None, "default", True, False])
def test_learning_apply_checks_compiled_value(qapp, tmp_path, compiled) -> None:
    service, environment = _providers(tmp_path, "rime_frost")
    page = InputHabitsWidget(service, environment, lambda: True)
    page.activate()
    page._user_dict.setChecked(False)
    page._save_changes()
    if compiled is not None:
        (tmp_path / "build").mkdir()
        (tmp_path / "build" / "rime_frost.schema.yaml").write_text(
            yaml.safe_dump({} if compiled == "default" else
                           {"translator": {"enable_user_dict": compiled}}), encoding="utf-8",
        )
    page.show_deployment_result(True, "部署器正常退出")
    if compiled is False:
        assert "已保存并完成部署" in page._status.text()
    else:
        assert "尚未确认应用" in page._status.text()


def test_invalid_learning_value_disables_save(qapp, tmp_path) -> None:
    (tmp_path / "wanxiang.custom.yaml").write_text(
        'patch:\n  translator/enable_user_dict: "false"\n', encoding="utf-8",
    )
    service, environment = _providers(tmp_path)
    page = InputHabitsWidget(service, environment)
    page.activate()
    assert not page._save.isEnabled()
    assert "必须是 true 或 false" in page._status.text()


@pytest.mark.parametrize("schema_id", ["rime_frost", "wanxiang"])
def test_saving_other_habits_does_not_enable_disabled_learning(qapp, tmp_path, schema_id):
    (tmp_path / f"{schema_id}.schema.yaml").write_text(
        "translator:\n  enable_user_dict: false\n", encoding="utf-8",
    )
    service, environment = _providers(tmp_path, schema_id)
    page = InputHabitsWidget(service, environment)
    page.activate()
    page._page_size.setValue(7)
    page._save_changes()
    data, _ = service().read(page.filename)
    assert data["patch"]["translator/enable_user_dict"] is False


def _compiled_learning(tmp_path, schema_id, enabled):
    build = tmp_path / "build"
    build.mkdir(exist_ok=True)
    (build / f"{schema_id}.schema.yaml").write_text(
        yaml.safe_dump({"translator": {"enable_user_dict": enabled}}), encoding="utf-8",
    )


@pytest.mark.parametrize("schema_id", ["rime_frost", "wanxiang"])
@pytest.mark.parametrize("enabled", [False, True])
def test_learning_displays_before_pending_and_verified_result(qapp, tmp_path, schema_id, enabled):
    _compiled_learning(tmp_path, schema_id, not enabled)
    service, environment = _providers(tmp_path, schema_id)
    page = InputHabitsWidget(service, environment, lambda: True)
    page.activate()
    assert page._user_dict.text() == "开启自动调频"
    before = "已关闭" if enabled else "已开启"
    after = "已开启" if enabled else "已关闭"
    action = "开启" if enabled else "关闭"
    assert f"当前生效：{before}" in page._user_dict_status.text()

    page._user_dict.setChecked(enabled)
    assert f"当前生效：{before}" in page._user_dict_status.text()
    assert f"待执行：{action}" in page._user_dict_status.text()
    page._save_changes()
    assert f"正在执行：{action}" in page._user_dict_status.text()
    assert f"当前生效：{before}" in page._user_dict_status.text()
    assert not page._user_dict.isEnabled()

    _compiled_learning(tmp_path, schema_id, enabled)
    page.show_deployment_result(True, "算法服务已恢复")
    assert f"当前生效：{after}" in page._user_dict_status.text()
    assert f"执行成功：自动调频{after}" in page._user_dict_status.text()
    assert page._user_dict.isEnabled()

    page._user_dict.setChecked(not enabled)
    assert "执行成功" not in page._user_dict_status.text()
    assert "待执行" in page._user_dict_status.text()


@pytest.mark.parametrize("reported_ok", [False, True])
def test_learning_never_reports_success_on_failed_or_mismatched_deploy(qapp, tmp_path, reported_ok):
    _compiled_learning(tmp_path, "rime_frost", False)
    service, environment = _providers(tmp_path, "rime_frost")
    page = InputHabitsWidget(service, environment, lambda: True)
    page.activate()
    page._user_dict.setChecked(True)
    page._save_changes()
    page.show_deployment_result(reported_ok, "部署失败")
    assert "当前生效：未确认" in page._user_dict_status.text()
    assert "执行未成功或未确认生效" in page._user_dict_status.text()
    assert "执行成功" not in page._user_dict_status.text()
    assert page._user_dict.isEnabled()


def test_learning_separates_saved_intent_from_current_state(qapp, tmp_path):
    _compiled_learning(tmp_path, "rime_frost", False)
    (tmp_path / "rime_frost.custom.yaml").write_text(
        "patch:\n  translator/enable_user_dict: true\n", encoding="utf-8",
    )
    service, environment = _providers(tmp_path, "rime_frost")
    page = InputHabitsWidget(service, environment)
    page.activate()
    assert page._user_dict.isChecked()
    assert "当前生效：已关闭" in page._user_dict_status.text()
    assert "设置目标：开启" in page._user_dict_status.text()
    page._save_changes()
    assert "尚未执行" in page._user_dict_status.text()
    assert "当前生效：已关闭" in page._user_dict_status.text()


def test_learning_refresh_does_not_keep_stale_success(qapp, tmp_path):
    _compiled_learning(tmp_path, "rime_frost", False)
    service, environment = _providers(tmp_path, "rime_frost")
    page = InputHabitsWidget(service, environment, lambda: True)
    page.activate()
    page._save_changes()
    page.show_deployment_result(True, "已完成")
    assert "执行成功" in page._user_dict_status.text()
    _compiled_learning(tmp_path, "rime_frost", True)
    page.activate()
    assert "当前生效：已开启" in page._user_dict_status.text()
    assert "待执行：关闭" in page._user_dict_status.text()
    assert "执行成功" not in page._user_dict_status.text()


def test_learning_save_failure_keeps_current_state_and_reports_no_execution(qapp, tmp_path, monkeypatch):
    _compiled_learning(tmp_path, "rime_frost", False)
    service, environment = _providers(tmp_path, "rime_frost")
    deploy = MagicMock(return_value=True)
    monkeypatch.setattr("src.ui.configuration_pages.QMessageBox.warning", MagicMock())
    page = InputHabitsWidget(service, environment, deploy)
    page.activate()
    page._user_dict.setChecked(True)
    (tmp_path / page.filename).write_text("patch: {}\n", encoding="utf-8")
    page._save_changes()
    deploy.assert_not_called()
    assert "当前生效：已关闭" in page._user_dict_status.text()
    assert "保存失败，未执行切换" in page._user_dict_status.text()


@pytest.mark.parametrize("pending", [False, True])
def test_learning_does_not_show_previous_scheme_state_in_readonly_environment(qapp, tmp_path, pending):
    _compiled_learning(tmp_path, "rime_frost", False)
    service, environment = _providers(tmp_path, "rime_frost")
    page = InputHabitsWidget(service, environment, lambda: True)
    page.activate()
    page._save_changes()
    if not pending:
        page.show_deployment_result(True, "已完成")
        assert "执行成功" in page._user_dict_status.text()
    resolution = environment()
    resolution.schema_id = "unknown"
    resolution.writable = False
    page.activate()
    assert "当前生效：未确认" in page._user_dict_status.text()
    assert "设置目标：待确认" in page._user_dict_status.text()
    assert "执行成功" not in page._user_dict_status.text()
    assert not page._user_dict.isEnabled()


def test_default_chinese_checkbox_writes_and_clears_reset_patch(qapp, tmp_path):
    _compiled_learning(tmp_path, "rime_frost", True)
    service, environment = _providers(tmp_path, "rime_frost")
    page = InputHabitsWidget(service, environment, lambda: True)
    page.activate()
    assert not page._default_chinese.isChecked()

    page._default_chinese.setChecked(True)
    page._save_changes()
    page.show_deployment_result(True, "已完成")
    saved, _ = service().read("rime_frost.custom.yaml")
    assert saved["patch"]["switches/@0/reset"] == 0

    page._default_chinese.setChecked(False)
    page._save_changes()
    saved_after, _ = service().read("rime_frost.custom.yaml")
    assert "switches/@0/reset" not in saved_after["patch"]
