from __future__ import annotations

from functools import lru_cache
import importlib.util
from pathlib import Path
import random
import re
import unicodedata

from pypinyin.constants import PINYIN_DICT

from src.service.pinyin_splitter import PinyinCodeSplitter
from src.service.pinyin_syllables import SYLLABLES


def _legacy_syllables():
    return {normalized for readings in PINYIN_DICT.values() for reading in readings.split(",")
            if (normalized := "".join(char for char in unicodedata.normalize("NFD", reading.lower())
                                     if not unicodedata.combining(char) and char.isalpha()))}


def _legacy(code, syllables):
    value = re.sub(r"[^a-z]", "", (code or "").lower())
    if not value:
        return []
    @lru_cache(maxsize=None)
    def split(index):
        if index == len(value):
            return ()
        for end in range(min(len(value), index + 6), index, -1):
            part = value[index:end]
            if part in syllables:
                tail = split(end)
                if tail is not None:
                    return (part,) + tail
        return None
    result = split(0)
    return list(result) if result and len(result) > 1 else []


def test_generated_data_matches_all_source_readings_and_is_reproducible():
    assert SYLLABLES == _legacy_syllables()
    root = Path(__file__).resolve().parents[1]
    spec = importlib.util.spec_from_file_location("generate_syllables", root / "scripts/generate_pinyin_syllables.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    assert module.generated_text() == (root / "src/service/pinyin_syllables.py").read_text(encoding="utf-8")


def test_splitter_equals_legacy_for_dictionary_readings_and_ambiguous_codes():
    syllables = _legacy_syllables()
    splitter = PinyinCodeSplitter()
    cases = [None, "", "123!?", "xi'an", "xian", "xiangxing", "zhongguo", "hái",
             "nü", "lüe", "nv", "u:e", "ce shi", "CE-SHI123", "xianan", "shangan", "qwerty", "中文"]
    cases += sorted({reading for readings in PINYIN_DICT.values() for reading in readings.split(",")})
    randomizer = random.Random(20261010)
    units = sorted(syllables)
    cases += ["".join(randomizer.choices(units, k=randomizer.randint(1, 5))) for _ in range(2500)]
    for code in cases:
        assert splitter.split_pinyin_code(code) == _legacy(code, syllables), code


def test_gui_pinyin_generation_and_unavailable_semantics_are_preserved():
    from src.service.pinyin_service import PinyinService
    service = PinyinService()
    assert service.available
    assert service.get_full_pinyin("银行") == "yinhang"
    assert service.get_pinyin_units("测试ABC") == ["ce", "shi", "abc"]
    service.available = False
    assert service.split_pinyin_code("xiangxing") == []
    assert service.get_full_pinyin("测试") == ""
