"""Shared dictionary candidate model and Gen-1 cache cleanup helpers."""
from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

from src.config.paths import user_config_dir
from src.utils.logger import get_logger

logger = get_logger(__name__)

_LEGACY_INDEX_NAMES = (
    "system_dictionary_index.sqlite",
    "system_dictionary_index.sqlite-wal",
    "system_dictionary_index.sqlite-shm",
)


@dataclass(frozen=True)
class DictionaryCandidate:
    text: str
    code: str
    source: str
    weight: int | None
    quality: float


def legacy_index_cache_files(config_dir: Path | None = None) -> list[Path]:
    """Return obsolete Gen-1 monolithic index files without touching active v3 indexes."""
    root = Path(config_dir) if config_dir is not None else user_config_dir()
    if not root.is_dir():
        return []
    found: list[Path] = []
    for name in _LEGACY_INDEX_NAMES:
        candidate = root / name
        if candidate.is_file():
            found.append(candidate)
    return found


def cleanup_legacy_index_cache(config_dir: Path | None = None) -> tuple[int, int]:
    """Delete obsolete Gen-1 monolithic index files and return (count, freed_bytes)."""
    removed = 0
    freed = 0
    for path in legacy_index_cache_files(config_dir):
        try:
            size = path.stat().st_size
            path.unlink()
            removed += 1
            freed += size
        except OSError as exc:
            logger.warning("清理旧版索引缓存失败 %s：%s", path, exc)
    return removed, freed
