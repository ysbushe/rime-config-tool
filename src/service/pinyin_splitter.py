"""Encoding segmentation without importing Chinese character/phrase data."""
from __future__ import annotations

from functools import lru_cache
import re

from src.service.pinyin_syllables import SYLLABLES


class PinyinCodeSplitter:
    available = True

    def split_pinyin_code(self, code: str) -> list[str]:
        value = re.sub(r"[^a-z]", "", (code or "").lower())
        if not value:
            return []

        @lru_cache(maxsize=None)
        def split(index: int):
            if index == len(value):
                return ()
            for end in range(min(len(value), index + 6), index, -1):
                part = value[index:end]
                if part in SYLLABLES:
                    tail = split(end)
                    if tail is not None:
                        return (part,) + tail
            return None

        result = split(0)
        return list(result) if result and len(result) > 1 else []
