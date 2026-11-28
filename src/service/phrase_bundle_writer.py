"""Persistence boundary for the personal phrase file and its sidecars."""
from __future__ import annotations

from src.repo.phrase_repo import PhraseRepo
from src.service.backup_service import BackupService
from src.service.file_transaction import (
    FileChange,
    TransactionalFileWriter,
    capture_revision,
    FileTransactionConflict,
)
from src.service.group_service import GroupService
from src.service.pinyin_display_store import PinyinDisplayStore
from src.utils.logger import get_logger


logger = get_logger(__name__)


class PhraseBundleWriter:
    """Back up and persist related personal-library files as one unit."""

    def __init__(
        self,
        backup_service: BackupService,
        transaction_writer: TransactionalFileWriter | None = None,
    ) -> None:
        self.backup_service = backup_service
        self.transaction_writer = transaction_writer

    def backup(
        self,
        repo: PhraseRepo,
        groups: GroupService,
        display_store: PinyinDisplayStore,
    ) -> dict[str, str]:
        saved: dict[str, str] = {}
        paths = [repo.path, display_store.path]
        if groups.enabled:
            paths.append(groups.path)
        for source in paths:
            path = self.backup_service.backup(source.name)
            if source.is_file() and path is None:
                raise RuntimeError(f"{source.name} 备份失败，已停止保存")
            if path is not None:
                saved[source.name] = str(path)
        return saved

    def save(
        self,
        repo: PhraseRepo,
        groups: GroupService,
        display_store: PinyinDisplayStore,
        *,
        include_phrase: bool = True,
        include_groups: bool = True,
        include_display: bool = True,
    ) -> None:
        for item, included in ((repo, include_phrase), (groups, include_groups and groups.enabled),
                               (display_store, include_display)):
            if included and capture_revision(item.path) != item.loaded_revision:
                raise FileTransactionConflict(f"文件已被其他程序修改，本次未写入：{item.path}")
        writer = self.transaction_writer
        if writer is None:
            if include_phrase:
                repo.save()
            if include_groups:
                groups.save()
            if include_display:
                display_store.save()
            return

        changes = []
        if include_phrase:
            changes.append(FileChange(
                repo.path,
                repo.serialized_text().encode("utf-8"),
                repo.loaded_revision,
            ))
        if include_groups and groups.enabled:
            changes.append(FileChange(
                groups.path,
                groups.serialized_text().encode("utf-8"),
                groups.loaded_revision,
            ))
        if include_display:
            changes.append(FileChange(
                display_store.path,
                display_store.serialized_text().encode("utf-8"),
                display_store.loaded_revision,
            ))
        if not changes:
            return
        try:
            writer.commit(changes)
        except Exception:
            # Rollback restores bytes atomically, which can change mtime. Allow
            # retry only for the exact original content, never an external edit.
            for item in (repo, groups, display_store):
                if item is groups and not groups.enabled:
                    continue
                current = capture_revision(item.path)
                old = item.loaded_revision
                if current.exists == old.exists and current.sha256 == old.sha256:
                    item.loaded_revision = current
            raise
        if include_phrase:
            repo.mark_saved()
        if include_groups:
            groups.mark_saved()
        if include_display:
            display_store.mark_saved()
