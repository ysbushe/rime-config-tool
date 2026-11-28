from src.service.system_dictionary_index import (
    DictionaryCandidate,
    cleanup_legacy_index_cache,
    legacy_index_cache_files,
)


def test_dictionary_candidate_fields() -> None:
    item = DictionaryCandidate("示例", "shili", "rime_frost", 100, 1.2)
    assert item.text == "示例"
    assert item.code == "shili"
    assert item.source == "rime_frost"
    assert item.weight == 100
    assert item.quality == 1.2


def test_legacy_index_cache_cleanup_preserves_active_indexes(tmp_path) -> None:
    legacy_main = tmp_path / "system_dictionary_index.sqlite"
    legacy_wal = tmp_path / "system_dictionary_index.sqlite-wal"
    legacy_main.write_bytes(b"a" * 2048)
    legacy_wal.write_bytes(b"b" * 512)

    active_dir = tmp_path / "indexes"
    active_dir.mkdir()
    active_file = active_dir / "wanxiang.sqlite"
    active_file.write_bytes(b"active")

    found = legacy_index_cache_files(tmp_path)
    assert set(found) == {legacy_main, legacy_wal}

    removed, freed = cleanup_legacy_index_cache(tmp_path)
    assert removed == 2
    assert freed == 2560
    assert not legacy_main.exists()
    assert not legacy_wal.exists()
    assert active_file.exists()
    assert legacy_index_cache_files(tmp_path) == []
