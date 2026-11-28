"""拼音服务（PinyinService）。

封装 pypinyin：
    - get_full_pinyin：无声调全拼（用于「生成全拼」）
    - get_pinyin_units：逐字/英文分段拼音

启动期不直接导入 pypinyin（避免主进程常驻加载 49MB 词典）；
优先通过可空闲退出的 data_engine_host 子进程转换，缺失通道时按需延迟导入。
"""
from __future__ import annotations

from collections import OrderedDict
import importlib.util

from src.service.pinyin_splitter import PinyinCodeSplitter
from src.utils.logger import get_logger

logger = get_logger(__name__)

_CACHE_LIMIT = 256


class PinyinService:
    """本地默认全拼能力封装（离线、不依赖云）。"""

    def __init__(self, data_engine_client=None) -> None:
        self._data_engine_client = data_engine_client
        self._pinyin = None
        self._style = None
        self._syllables: set[str] | None = None
        self._local_checked = False
        self._full_cache: OrderedDict[str, str] = OrderedDict()
        self._units_cache: OrderedDict[str, list[str]] = OrderedDict()
        self.available = importlib.util.find_spec("pypinyin") is not None
        if not self.available:
            logger.warning("pypinyin 不可用，拼音能力降级。")

    def _ensure_local_pypinyin(self) -> bool:
        if self._local_checked:
            return self._pinyin is not None
        self._local_checked = True
        try:
            from pypinyin import Style, pinyin  # type: ignore

            self._pinyin = pinyin
            self._style = Style
            self.available = True
            return True
        except Exception as exc:
            logger.warning("pypinyin 不可用，拼音能力降级：%s", exc)
            self.available = False
            return False

    def _cache_get(self, cache: OrderedDict, key: str):
        if key not in cache:
            return None
        cache.move_to_end(key)
        return cache[key]

    def _cache_put(self, cache: OrderedDict, key: str, value) -> None:
        cache[key] = value
        cache.move_to_end(key)
        while len(cache) > _CACHE_LIMIT:
            cache.popitem(last=False)

    def _remote_convert(self, text: str, mode: str) -> dict | None:
        client = self._data_engine_client
        if client is None or not self.available:
            return None
        try:
            return client.request("pinyin_convert", {"text": text, "mode": mode})
        except Exception as exc:
            logger.debug("子进程拼音转换失败，回退本地延迟加载：%s", exc)
            return None

    def split_pinyin_code(self, code: str) -> list[str]:
        """Split a continuous pinyin code when every segment is a known syllable."""
        if not self.available:
            return []
        return PinyinCodeSplitter().split_pinyin_code(code)

    # ------------------------------------------------------------------ #
    def get_full_pinyin(self, text: str) -> str:
        """无声调全拼，拼接为连续字符串（如 '银行' -> 'yinhang'）。"""
        if not self.available or not text:
            return ""
        cached = self._cache_get(self._full_cache, text)
        if cached is not None:
            return cached
        remote = self._remote_convert(text, "full")
        if remote is not None and "full" in remote:
            value = str(remote["full"])
            self._cache_put(self._full_cache, text, value)
            return value
        if not self._ensure_local_pypinyin():
            return ""
        try:
            result = self._pinyin(
                text, style=self._style.NORMAL, heteronym=False
            )
            value = "".join("".join(chars) for chars in (result or []))
            self._cache_put(self._full_cache, text, value)
            return value
        except Exception as exc:
            logger.warning("生成全拼失败：%s", exc)
            return ""

    def get_pinyin_units(self, text: str) -> list[str]:
        """Return readable units, preserving ASCII runs for mixed phrases."""
        if not text:
            return []
        cached = self._cache_get(self._units_cache, text)
        if cached is not None:
            return list(cached)
        if self.available:
            remote = self._remote_convert(text, "units")
            if remote is not None and isinstance(remote.get("units"), list):
                units = [str(item) for item in remote["units"] if str(item)]
                self._cache_put(self._units_cache, text, units)
                return list(units)
            if self._ensure_local_pypinyin():
                try:
                    result = self._pinyin(
                        text, style=self._style.NORMAL, heteronym=False
                    )
                    units = [
                        "".join(chars).strip().lower()
                        for chars in (result or [])
                        if "".join(chars).strip()
                    ]
                    self._cache_put(self._units_cache, text, units)
                    return list(units)
                except Exception:
                    pass
        units: list[str] = []
        ascii_run = ""

        def flush_ascii() -> None:
            nonlocal ascii_run
            if ascii_run:
                units.append(ascii_run.lower())
                ascii_run = ""

        for char in text.strip():
            if char.isascii() and char.isalnum():
                ascii_run += char
                continue
            flush_ascii()
            if char.isspace():
                continue
            if self.available and self._ensure_local_pypinyin():
                try:
                    result = self._pinyin(
                        char, style=self._style.NORMAL, heteronym=False
                    )
                    value = "".join(result[0]) if result else ""
                    if value and value != char:
                        units.append(value.lower())
                        continue
                except Exception:
                    pass
            units.append(char.lower())
        flush_ascii()
        cleaned = [unit for unit in units if unit]
        self._cache_put(self._units_cache, text, cleaned)
        return list(cleaned)
