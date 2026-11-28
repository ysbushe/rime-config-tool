"""Transactional writer for small, explicit Rime custom-file patches."""
from __future__ import annotations

from pathlib import Path
from typing import Any

import yaml

from src.service.backup_service import BackupService
from src.service.file_transaction import (
    FileChange,
    FileTransactionConflict,
    FileRevision,
    TransactionalFileWriter,
    capture_revision,
)


class RimePatchService:
    REMOVE = object()

    def __init__(self, rime_dir: str, backup: BackupService,
                 writer: TransactionalFileWriter) -> None:
        self.root = Path(rime_dir)
        self.backup = backup
        self.writer = writer

    def read(self, filename: str) -> tuple[dict[str, Any], FileRevision]:
        path = self._target(filename)
        revision = capture_revision(path)
        if not revision.exists:
            return {"patch": {}}, revision
        try:
            value = yaml.safe_load(path.read_text(encoding="utf-8-sig")) or {}
        except (OSError, UnicodeError, yaml.YAMLError) as exc:
            raise RuntimeError(f"无法安全解析 {filename}：{exc}") from exc
        if not isinstance(value, dict):
            raise RuntimeError(f"{filename} 顶层结构不是 YAML 映射")
        patch = value.get("patch")
        if patch is None:
            value["patch"] = {}
        elif not isinstance(patch, dict):
            raise RuntimeError(f"{filename} 的 patch 节点不是映射")
        return value, revision

    def user_dict_enabled(self, filename: str, patch: dict | None = None) -> bool:
        """Read saved intent, falling back to deployed schema, then source.

        A custom patch need not contain this option. Rime enables learning by
        default, but an existing schema may explicitly disable it.
        """
        if filename not in {"rime_frost.custom.yaml", "wanxiang.custom.yaml"}:
            raise RuntimeError("不支持此输入方案的自动调频设置")
        if patch is not None:
            if "translator/enable_user_dict" in patch:
                return self._boolean(patch["translator/enable_user_dict"])
            translator = patch.get("translator")
            if isinstance(translator, dict) and "enable_user_dict" in translator:
                return self._boolean(translator["enable_user_dict"])
        schema = filename.replace(".custom.yaml", ".schema.yaml")
        path = self.root / "build" / schema
        if not path.exists() and patch is not None:
            path = self.root / schema
            if not path.exists():
                return True
        try:
            data = yaml.safe_load(path.read_text(encoding="utf-8-sig")) or {}
            return self._boolean(data.get("translator", {}).get("enable_user_dict", True))
        except (OSError, UnicodeError, yaml.YAMLError, AttributeError) as exc:
            raise RuntimeError(f"无法确认自动调频状态（{path.name}）：{exc}") from exc

    @staticmethod
    def _boolean(value: Any) -> bool:
        if not isinstance(value, bool):
            raise RuntimeError("自动调频配置必须是 true 或 false")
        return value

    def save_updates(self, filename: str, updates: dict[str, Any],
                     expected: FileRevision) -> Path:
        path = self._target(filename)
        value, _current = self.read(filename)
        patch = value.setdefault("patch", {})
        for key, item in updates.items():
            if item is self.REMOVE:
                patch.pop(str(key), None)
            else:
                patch[str(key)] = item
        payload = yaml.safe_dump(
            value, allow_unicode=True, sort_keys=False,
            default_flow_style=False, width=4096,
        ).encode("utf-8")
        if capture_revision(path) != expected:
            raise FileTransactionConflict(
                f"文件已被其他程序修改，本次未写入：{path}"
            )
        if expected.exists and self.backup.backup(filename) is None:
            raise RuntimeError(f"{filename} 备份失败，已停止保存")
        self.writer.commit([FileChange(path, payload, expected)])
        return path

    def _target(self, filename: str) -> Path:
        if not self.root.is_dir():
            raise RuntimeError("Rime 目录无效")
        path = (self.root / filename).resolve()
        root = self.root.resolve()
        if path.parent != root:
            raise RuntimeError("拒绝访问 Rime 目录之外的配置文件")
        return path
