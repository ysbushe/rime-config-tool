"""词库仓储（PhraseRepo）。

负责 custom_phrase.txt 的读写与内存模型维护，严格遵循：
    - 行格式：文本<Tab>编码<Tab>权重（Tab 分隔，禁用空格/逗号分隔）
    - 编码为任意字符串（允许简码 / 缩写 / 英文 id）
    - 权重为整数，越大越靠前；缺省默认 1
    - 同 text+code 冲突：更新为用户确认的权重并标记，不新增重复行
    - 头注释行（以 # 开头）保留，数据区不写注释
"""
from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path
from typing import List, Literal, Optional, Tuple

from src.utils.encoding import read_text_utf8, write_text_utf8
from src.utils.logger import get_logger
from src.service.file_transaction import capture_revision, FileRevision, FileTransactionConflict

logger = get_logger(__name__)

DEFAULT_WEIGHT = 1


@dataclass
class Phrase:
    """单条自定义短语。"""

    text: str
    code: str
    weight: int = DEFAULT_WEIGHT
    is_conflict: bool = False  # 仅 UI 高亮用的瞬时标记

    @property
    def key(self) -> str:
        """条目唯一标识（text + code）。"""
        return f"{self.text}\t{self.code}"

    def to_line(self) -> str:
        """序列化为 RIME 行。"""
        return f"{self.text}\t{self.code}\t{self.weight}"


class PhraseRepo:
    """custom_phrase.txt 仓储。"""

    def __init__(self, path: str, cache: object = None) -> None:
        self.path = Path(path)
        self._header: List[str] = []
        self._entries: List[Phrase] = []
        self._cache = cache  # 可选：CacheService，用于跳过未变化文件的重复解析
        self.loaded_revision = FileRevision.missing()
        self.load()

    def reset(self, path: str, cache: object = None) -> None:
        """Reattach this repository without invoking ``__init__`` externally."""
        self.path = Path(path)
        self._cache = cache
        self._header = []
        self._entries = []
        self.load(force=True)

    # ------------------------------------------------------------------ #
    # 读取
    # ------------------------------------------------------------------ #
    def load(self, force: bool = False) -> None:
        # 命中缓存且已有数据 → 跳过磁盘重解析（减少切换卡顿）
        if not force and self._cache is not None and self._entries \
                and self._cache.is_fresh(self.path):
            logger.info("词库未变化，跳过解析（缓存命中）：%s", self.path)
            return
        self._entries = []
        self._header = []
        # 路径为空或为目录（如未设置 Rime 目录）→ 安全降级为空仓储
        if not self.path.is_file():
            self.loaded_revision = FileRevision.missing()
            logger.info("词库文件不存在或路径无效，初始化空仓储：%s", self.path)
            return
        revision = capture_revision(self.path)
        content = read_text_utf8(self.path)
        if capture_revision(self.path) != revision:
            raise FileTransactionConflict(f"读取时文件已变化，请重新载入：{self.path}")
        self.loaded_revision = revision
        for raw_line in content.splitlines():
            if raw_line.startswith("#"):
                self._header.append(raw_line)
                continue
            if raw_line.strip() == "":
                continue
            parts = raw_line.split("\t")
            text = parts[0]
            code = parts[1] if len(parts) > 1 else ""
            weight = self._parse_weight(parts[2] if len(parts) > 2 else "")
            self._entries.append(Phrase(text=text, code=code, weight=weight))
        logger.info("已载入词库 %d 条：%s", len(self._entries), self.path)

    @staticmethod
    def _parse_weight(raw: str) -> int:
        raw = (raw or "").strip()
        if raw.isdigit():
            return int(raw)
        return DEFAULT_WEIGHT

    # ------------------------------------------------------------------ #
    # 写出（严格 Tab 铁律）
    # ------------------------------------------------------------------ #
    def save(self) -> None:
        # 路径为空或为目录时不写入，避免误写当前目录 / 磁盘根
        if not str(self.path) or self.path.is_dir():
            logger.warning("词库路径无效，跳过写入：%s", self.path)
            return
        if capture_revision(self.path) != self.loaded_revision:
            raise FileTransactionConflict(f"文件已被其他程序修改，本次未写入：{self.path}")
        write_text_utf8(self.path, self.serialized_text())
        self.mark_saved()
        logger.info("已写回词库 %d 条：%s", len(self._entries), self.path)

    def serialized_text(self) -> str:
        lines = [*self._header, *(entry.to_line() for entry in self._entries)]
        return "\n".join(lines) + "\n"

    def mark_saved(self) -> None:
        self.loaded_revision = capture_revision(self.path)
        if self._cache is not None:
            self._cache.update(self.path)

    # ------------------------------------------------------------------ #
    # 查询
    # ------------------------------------------------------------------ #
    def all(self) -> List[Phrase]:
        return list(self._entries)

    def count(self) -> int:
        return len(self._entries)

    def clone_in_memory(self) -> "PhraseRepo":
        """Return a detached editable copy that never writes unless explicitly committed."""
        clone = object.__new__(PhraseRepo)
        clone.path = self.path
        clone._header = list(self._header)
        clone._entries = [
            Phrase(entry.text, entry.code, entry.weight, entry.is_conflict)
            for entry in self._entries
        ]
        clone._cache = None
        clone.loaded_revision = self.loaded_revision
        return clone

    def replace_all(self, entries: List[Phrase]) -> None:
        """Replace the in-memory entries with detached copies; caller decides when to save."""
        self._entries = [
            Phrase(entry.text, entry.code, entry.weight, entry.is_conflict)
            for entry in entries
        ]

    def find(self, text: str, code: str) -> Optional[Phrase]:
        for e in self._entries:
            if e.text == text and e.code == code:
                return e
        return None

    def search(self, keyword: str) -> List[Phrase]:
        kw = (keyword or "").strip().lower()
        if not kw:
            return self.all()
        return [
            e for e in self._entries
            if kw in e.text.lower() or kw in e.code.lower()
        ]

    def sort_by(self, key: str, reverse: bool = False) -> List[Phrase]:
        """返回排序后的副本。key ∈ {weight, code, text, order}。

        order = 文件原始行序（即加入顺序）；reverse=True 时最新加入在前。
        """
        if key == "weight":
            return sorted(self._entries, key=lambda e: e.weight, reverse=reverse)
        if key == "code":
            return sorted(self._entries, key=lambda e: e.code)
        if key == "text":
            return sorted(self._entries, key=lambda e: e.text)
        if key == "order":
            return list(self._entries)[::-1] if reverse else list(self._entries)
        return self.all()

    def candidates_for_code(self, code: str) -> List[Phrase]:
        """Return managed candidates in their effective weight/file order."""
        candidates = [entry for entry in self._entries if entry.code == code]
        return sorted(candidates, key=lambda entry: entry.weight, reverse=True)

    # ------------------------------------------------------------------ #
    # 变更
    # ------------------------------------------------------------------ #
    def upsert(self, text: str, code: str, weight: Optional[int] = None) -> Tuple[Phrase, bool, bool]:
        """新增或更新。

        返回 (phrase, is_new, conflict)：
            - 若不存在 → 新增，is_new=True, conflict=False
            - 若已存在同 text+code → 使用传入权重并标记 conflict，is_new=False
        """
        existing = self.find(text, code)
        if existing is not None:
            if weight is not None:
                existing.weight = max(1, min(99, int(weight)))
            existing.is_conflict = True
            logger.info("冲突：已有相同文本与编码，保留单条并更新权重 → %d",
                        existing.weight)
            return existing, False, True
        w = max(1, min(99, int(weight if weight is not None else DEFAULT_WEIGHT)))
        phrase = Phrase(text=text, code=code, weight=w)
        self._entries.append(phrase)
        return phrase, True, False

    def update_weight(self, text: str, code: str, weight: int) -> bool:
        e = self.find(text, code)
        if e:
            e.weight = weight
            return True
        return False

    def adjust_rank(
            self, text: str, code: str,
            action: Literal["top", "up", "down"]) -> bool:
        """Move one managed candidate while changing the fewest entries possible."""
        selected = self.find(text, code)
        if selected is None:
            return False
        ordered = self.candidates_for_code(code)
        try:
            current_index = ordered.index(selected)
        except ValueError:
            return False
        if action == "top":
            target_index = 0
        elif action == "up":
            target_index = max(0, current_index - 1)
        elif action == "down":
            target_index = min(len(ordered) - 1, current_index + 1)
        else:
            raise ValueError(f"未知排序动作：{action}")
        if target_index == current_index:
            if action == "top" and selected.weight < 99:
                selected.weight = 99
                return True
            if action == "up" and selected.weight < 99:
                selected.weight += 1
                return True
            if action == "down" and selected.weight > 1:
                selected.weight -= 1
                return True
            return False

        target = ordered[target_index]
        if selected.weight != target.weight:
            selected.weight, target.weight = target.weight, selected.weight
        else:
            selected_position = self._entries.index(selected)
            target_position = self._entries.index(target)
            self._entries[selected_position], self._entries[target_position] = (
                self._entries[target_position], self._entries[selected_position]
            )
        return True

    def delete(self, text: str, code: str) -> bool:
        for i, e in enumerate(self._entries):
            if e.text == text and e.code == code:
                self._entries.pop(i)
                return True
        return False

    def replace(self, old_text: str, old_code: str, new_text: str,
                new_code: str, new_weight: int) -> Tuple[Phrase, bool, bool]:
        """编辑：先删旧、再以新值 upsert（复用冲突语义）。"""
        self.delete(old_text, old_code)
        return self.upsert(new_text, new_code, new_weight)
