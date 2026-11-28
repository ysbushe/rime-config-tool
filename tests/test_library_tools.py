from pathlib import Path

from src.repo.phrase_repo import Phrase
from src.service.library_tools import (
    DuplicateIndex,
    MetadataStore,
    diff_phrase_lines,
    exact_duplicate_groups,
    export_text,
    health_check,
    parse_import_text,
)


def test_duplicate_index_finds_text_and_code_conflicts():
    phrases = [
        Phrase("测试", "ce'shi", 1),
        Phrase("测试", "c's", 2),
        Phrase("甲", "jia", 1),
        Phrase("乙", "jia", 1),
    ]
    index = DuplicateIndex.build(phrases)
    assert set(index.by_text) == {"测试"}
    assert set(index.by_code) == {"jia"}


def test_metadata_is_local_and_roundtrips(monkeypatch, tmp_path):
    import src.service.library_tools as tools
    monkeypatch.setattr(tools, "user_config_dir", lambda: tmp_path / "local")
    store = MetadataStore(tmp_path / "rime")
    store.set_entry("测试", "ce'shi", "备注", ["工作", "工作"])
    store.record("新增", "测试")
    store.save()
    assert store.path.is_relative_to(tmp_path / "local")
    assert not store.path.is_relative_to(tmp_path / "rime")
    reloaded = MetadataStore(tmp_path / "rime")
    assert reloaded.entry("测试", "ce'shi") == {"note": "备注", "tags": ["工作"]}
    assert reloaded.history()[0]["action"] == "新增"


def test_metadata_history_preserves_rollback_snapshot(monkeypatch, tmp_path):
    import src.service.library_tools as tools
    monkeypatch.setattr(tools, "user_config_dir", lambda: tmp_path / "local")
    backup = tmp_path / "backup.bak"
    store = MetadataStore(tmp_path / "rime")
    store.record("删除", "删除一条", backups={"custom_phrase.txt": str(backup)})
    store.save()

    item = MetadataStore(tmp_path / "rime").history()[0]

    assert item["backups"] == {"custom_phrase.txt": str(backup)}


def test_import_export_health_and_diff():
    entries, errors = parse_import_text("甲\tjia\t2\n坏行\n乙,yi,101")
    assert errors == ["第 2 行格式无效"]
    assert [(item.text, item.code, item.weight) for item in entries] == [("甲", "jia", 2), ("乙", "yi", 99)]
    assert "甲\tjia\t2" in export_text(entries)
    assert diff_phrase_lines("甲\tjia\t1\n", "乙\tyi\t1\n") == {
        "新增": ["甲\tjia\t1"], "删除": ["乙\tyi\t1"], "未变": []
    }
    issues = health_check([Phrase("", "", 100), Phrase("", "", 1)])
    assert {item.kind for item in issues} >= {"empty_text", "empty_code", "weight", "exact_duplicate"}

def test_exact_duplicate_groups_are_stable_and_normalize_codes():
    phrases = [
        Phrase("甲", "jia", 2),
        Phrase("中间", "zhongjian", 5),
        Phrase("甲", "ji'a", 9),
        Phrase("乙", "yi", 3),
        Phrase("乙", "yi", 4),
    ]

    groups = exact_duplicate_groups(phrases)

    assert [group.key for group in groups] == [("甲", "jia"), ("乙", "yi")]
    assert groups[0].first_index == 0
    assert [item.weight for item in groups[0].entries] == [2, 9]


def test_input_environment_health_check_detects_ascii_misplaced_and_preedit(tmp_path):
    from src.service.library_tools import input_environment_health_check

    build_dir = tmp_path / "build"
    build_dir.mkdir()
    (build_dir / "rime_frost.schema.yaml").write_text(
        "switches:\n  - name: ascii_mode\n    states: [中文, 英文]\n",
        encoding="utf-8",
    )
    (build_dir / "weasel.yaml").write_text(
        "style:\n  inline_preedit: false\n",
        encoding="utf-8",
    )
    (tmp_path / "rime_frost.custom.yaml").write_text(
        "patch:\n  global_ascii: false\n",
        encoding="utf-8",
    )

    issues = input_environment_health_check(tmp_path, "rime_frost")
    kinds = {item.kind for item in issues}
    assert kinds == {"input_default_ascii", "misplaced_weasel_option", "inline_preedit_false"}

    (tmp_path / "rime_frost.custom.yaml").write_text(
        "patch:\n  switches/@0/reset: 0\n  style/inline_preedit: true\n",
        encoding="utf-8",
    )
    assert input_environment_health_check(tmp_path, "rime_frost") == []
