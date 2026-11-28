"""INI sidecar for user-adjusted display-only pinyin boundaries."""
from __future__ import annotations

import configparser
import hashlib
from pathlib import Path

from src.encoding.code_suggestions import infer_display_code, normalize_display_code, raw_code
from src.repo.phrase_repo import Phrase
from src.service.pinyin_service import PinyinService
from src.utils.encoding import write_text_utf8
from src.service.file_transaction import capture_revision

DISPLAY_INI_FILENAME = "pinyin_display.ini"


class PinyinDisplayStore:
    def __init__(self, rime_dir: str | Path, pinyin: PinyinService) -> None:
        self.path = Path(rime_dir) / DISPLAY_INI_FILENAME
        self._pinyin = pinyin
        self._values: dict[str, tuple[str, str, str]] = {}
        self._inferred: dict[str, str] = {}
        self.load()

    @staticmethod
    def _id(text: str, code: str) -> str:
        value = f"{text}\t{raw_code(code)}".encode("utf-8")
        return hashlib.sha1(value).hexdigest()

    def load(self) -> None:
        self.loaded_revision = capture_revision(self.path)
        self._values = {}
        self._inferred = {}
        self._editor_inferred = {}
        if not self.path.is_file():
            return
        parser = configparser.ConfigParser(interpolation=None)
        parser.read(self.path, encoding="utf-8")
        if capture_revision(self.path) != self.loaded_revision:
            raise RuntimeError(f"读取时拼音显示文件已变化，请重新载入：{self.path}")
        for section in parser.sections():
            text = parser.get(section, "text", fallback="")
            code = parser.get(section, "code", fallback="")
            display = parser.get(section, "display", fallback="")
            if text and raw_code(display) == raw_code(code):
                self._values[self._id(text, code)] = (text, raw_code(code), display)

    def display_for(self, phrase: Phrase) -> str:
        key = self._id(phrase.text, phrase.code)
        saved = self._values.get(key)
        if saved:
            return saved[2]
        if key not in self._inferred:
            self._inferred[key] = infer_display_code(phrase.text, phrase.code, self._pinyin)
        return self._inferred[key]

    def editor_display_for(self, phrase: Phrase) -> str:
        """Prefer a readable syllable display in multi-code maintenance dialogs."""
        key = self._id(phrase.text, phrase.code)
        cached = self._editor_inferred.get(key)
        if cached is not None:
            return cached
        display = self.display_for(phrase)
        if "'" in display:
            self._editor_inferred[key] = display
            return display
        inferred = infer_display_code(phrase.text, phrase.code, self._pinyin)
        result = inferred if "'" in inferred else display
        self._editor_inferred[key] = result
        return result

    def set(self, text: str, code: str, display: str) -> None:
        normalized = normalize_display_code(display)
        stored = raw_code(code)
        key = self._id(text, stored)
        self._inferred.pop(key, None)
        self._editor_inferred.pop(key, None)
        if normalized and raw_code(normalized) == stored and normalized != stored:
            self._values[key] = (text, stored, normalized)
        else:
            self._values.pop(key, None)

    def prune(self, phrases: list[Phrase]) -> None:
        valid = {self._id(p.text, p.code) for p in phrases}
        self._values = {key: value for key, value in self._values.items() if key in valid}
        self._inferred = {key: value for key, value in self._inferred.items() if key in valid}

    def save(self) -> None:
        self.path.parent.mkdir(parents=True, exist_ok=True)
        write_text_utf8(self.path, self.serialized_text())
        self.mark_saved()

    def mark_saved(self) -> None:
        self.loaded_revision = capture_revision(self.path)

    def serialized_text(self) -> str:
        parser = configparser.ConfigParser(interpolation=None)
        for key, (text, code, display) in sorted(self._values.items()):
            parser[f"entry:{key}"] = {"text": text, "code": code, "display": display}
        from io import StringIO
        buffer = StringIO()
        parser.write(buffer)
        return buffer.getvalue().replace("\r\n", "\n")
