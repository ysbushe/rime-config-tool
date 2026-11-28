"""符号表配置页（SymbolsConfigWidget）。

分类（左侧）+ 符号条目（右侧）CRUD。
字段由 FieldMap 决定（分类键来自 symbols:）。
写回前经 BackupService 备份。
"""
from __future__ import annotations

from PySide6.QtCore import Qt, Signal
from PySide6.QtWidgets import (
    QAbstractItemView,
    QDialog,
    QDialogButtonBox,
    QHBoxLayout,
    QInputDialog,
    QLabel,
    QListWidget,
    QListWidgetItem,
    QMessageBox,
    QPushButton,
    QSplitter,
    QTableWidget,
    QTableWidgetItem,
    QVBoxLayout,
    QWidget,
)

from src.repo.symbols_repo import SymbolsRepo
from src.service.backup_service import BackupService
from src.service.deploy_service import DeployService
from src.service.file_transaction import FileTransactionConflict, capture_revision
from src.settings import Settings
from src.ui.delete_confirm_dialog import confirm_delete


class SymbolsConfigWidget(QWidget):
    """symbols_v.yaml 可视化管理界面。"""

    def __init__(self, repo: SymbolsRepo, backup: BackupService,
                 settings: Settings | None = None,
                 deploy: DeployService | None = None,
                 deploy_request=None,
                 write_guard=None,
                 parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self._repo = repo
        self._backup = backup
        self._settings = settings
        self._deploy = deploy
        self._deploy_request = deploy_request
        self._write_guard = write_guard
        self._current_category = ""
        self._dirty = False
        self._pending_deployment = None
        self._categories_signature: tuple[str, ...] = ()
        self._build_ui()
        self.refresh_categories(force=True)

    # ------------------------------------------------------------------ #
    def _build_ui(self) -> None:
        root = QVBoxLayout(self)
        root.setContentsMargins(22, 18, 22, 14)
        root.setSpacing(12)

        page_header = QWidget(self)
        page_header.setObjectName("PageHeader")
        header_layout = QHBoxLayout(page_header)
        header_layout.setContentsMargins(0, 0, 0, 0)
        titles = QVBoxLayout()
        titles.setSpacing(3)
        title = QLabel("符号管理", page_header)
        title.setObjectName("PageTitle")
        subtitle = QLabel("维护 symbols_v.yaml 中的分类和符号候选", page_header)
        subtitle.setObjectName("PageSubtitle")
        titles.addWidget(title)
        titles.addWidget(subtitle)
        header_layout.addLayout(titles)
        header_layout.addStretch(1)
        self._btn_add_sym = QPushButton("+ 新增符号", page_header)
        self._btn_add_sym.setObjectName("Primary")
        self._btn_add_sym.clicked.connect(self._on_add_symbol)
        header_layout.addWidget(self._btn_add_sym)
        root.addWidget(page_header)

        workspace = QSplitter(Qt.Orientation.Horizontal, self)
        workspace.setObjectName("LibraryWorkspace")
        workspace.setChildrenCollapsible(False)
        workspace.setHandleWidth(8)

        # 左侧分类
        left_widget = QWidget(workspace)
        left_widget.setObjectName("GroupColumn")
        left = QVBoxLayout(left_widget)
        left.setContentsMargins(12, 12, 8, 12)
        category_title = QLabel("分类", left_widget)
        category_title.setObjectName("GroupTitle")
        left.addWidget(category_title)
        self._cats = QListWidget(left_widget)
        self._cats.setObjectName("CategoryList")
        self._cats.currentItemChanged.connect(self._on_category_changed)
        left.addWidget(self._cats)
        cat_actions = QHBoxLayout()
        self._btn_add_cat = QPushButton("+ 分类")
        self._btn_del_cat = QPushButton("删除")
        self._btn_del_cat.setObjectName("Danger")
        self._btn_add_cat.clicked.connect(self._on_add_category)
        self._btn_del_cat.clicked.connect(self._on_del_category)
        cat_actions.addWidget(self._btn_add_cat)
        cat_actions.addWidget(self._btn_del_cat)
        left.addLayout(cat_actions)
        workspace.addWidget(left_widget)

        # 右侧符号
        right_widget = QWidget(workspace)
        right_widget.setObjectName("TableWorkspace")
        right = QVBoxLayout(right_widget)
        right.setContentsMargins(8, 12, 12, 12)
        self._cat_title = QLabel("符号条目")
        self._cat_title.setObjectName("WorkspaceTitle")
        right.addWidget(self._cat_title)

        self._table = QTableWidget(0, 2)
        self._table.setHorizontalHeaderLabels(["符号", "操作"])
        self._table.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
        self._table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self._table.cellClicked.connect(self._on_table_clicked)
        self._table.verticalHeader().setVisible(False)
        self._table.horizontalHeader().setStretchLastSection(True)
        self._table.setColumnWidth(0, 200)
        right.addWidget(self._table, 1)
        workspace.addWidget(right_widget)
        workspace.setStretchFactor(0, 0)
        workspace.setStretchFactor(1, 1)
        workspace.setSizes([220, 820])
        root.addWidget(workspace, 1)

        footer = QWidget(self)
        footer.setObjectName("PageActionBar")
        sym_actions = QHBoxLayout(footer)
        sym_actions.setContentsMargins(10, 7, 8, 7)
        self._status = QLabel("")
        self._status.setObjectName("WorkspaceStatus")
        self._status.setProperty("role", "info")
        sym_actions.addWidget(self._status, 1)
        self._btn_save = QPushButton("保存符号表")
        self._btn_save.setObjectName("Primary")
        self._btn_save.clicked.connect(self._on_save)
        self._btn_save.setEnabled(False)
        sym_actions.addWidget(self._btn_save)
        root.addWidget(footer)

    # ------------------------------------------------------------------ #
    def refresh_categories(self, force: bool = False) -> None:
        categories = tuple(self._repo.categories())
        if not force and categories == self._categories_signature:
            return
        previous = self._current_category
        self._cats.blockSignals(True)
        try:
            self._cats.clear()
            for category in categories:
                self._cats.addItem(category)
            if categories:
                self._cats.setCurrentRow(categories.index(previous) if previous in categories else 0)
        finally:
            self._cats.blockSignals(False)
        self._categories_signature = categories
        if self._cats.currentItem() is not None:
            self._on_category_changed(self._cats.currentItem(), None)

    def _on_category_changed(self, current: QListWidgetItem, _prev) -> None:
        if current is None:
            return
        self._current_category = current.text()
        self._cat_title.setText(f"符号条目 · {self._current_category}")
        self._refresh_symbols()

    def _refresh_symbols(self) -> None:
        symbols = self._repo.get_symbols(self._current_category) if self._current_category else []
        # A text action avoids creating one QWidget per row, which is noticeably
        # lighter for large symbol tables.
        self._table.setUpdatesEnabled(False)
        try:
            self._table.clearContents()
            self._table.setRowCount(len(symbols))
            for row, sym in enumerate(symbols):
                self._table.setItem(row, 0, QTableWidgetItem(sym))
                action = QTableWidgetItem("删除")
                action.setTextAlignment(Qt.AlignmentFlag.AlignCenter)
                action.setForeground(Qt.GlobalColor.darkRed)
                self._table.setItem(row, 1, action)
        finally:
            self._table.setUpdatesEnabled(True)

    def _on_table_clicked(self, row: int, column: int) -> None:
        if column != 1:
            return
        item = self._table.item(row, 0)
        if item is not None:
            self._on_del_symbol(item.text())

    # ------------------------------------------------------------------ #
    def _on_add_category(self) -> None:
        name, ok = QInputDialog.getText(self, "新建分类", "分类键（如 /fh）：")
        if ok and name.strip():
            self._repo.add_category(name.strip())
            self.refresh_categories(force=True)
            self._mark_dirty()

    def _on_del_category(self) -> None:
        if not self._current_category:
            return
        if not confirm_delete(
            self,
            "删除分类",
            f"确认删除分类「{self._current_category}」及其全部符号？",
        ):
            return
        self._repo.remove_category(self._current_category)
        self.refresh_categories(force=True)
        self._mark_dirty()

    def _on_add_symbol(self) -> None:
        if not self._current_category:
            QMessageBox.information(self, "提示", "请先选择分类。")
            return
        sym, ok = QInputDialog.getText(self, "新增符号", "符号字符：")
        if ok and sym.strip():
            self._repo.add_symbol(self._current_category, sym.strip())
            self._refresh_symbols()
            self._mark_dirty()

    def _on_del_symbol(self, sym: str) -> None:
        if not self._current_category:
            return
        if not confirm_delete(
            self,
            "删除符号",
            f"确认删除分类「{self._current_category}」中的符号「{sym}」？\n"
            "（删除后仍需点『保存符号表』才会写盘）",
        ):
            return
        self._repo.remove_symbol(self._current_category, sym)
        self._refresh_symbols()
        self._mark_dirty()

    def _mark_dirty(self) -> None:
        self._dirty = True
        self._btn_save.setEnabled(True)
        self._status.setText("● 有未保存的修改（点『保存符号表』写盘）")

    def _on_save(self) -> None:
        if not self._dirty:
            return
        try:
            if self._write_guard is not None and not self._write_guard():
                raise RuntimeError("当前输入方案已变化，请等待页面切换后重试")
            backup = self._backup.backup("symbols_v.yaml")
            if self._repo.path.is_file() and backup is None:
                raise RuntimeError("符号表备份失败，已停止保存")
            self._repo.save()
        except Exception as exc:
            QMessageBox.warning(self, "保存失败", f"写入符号表失败：{exc}")
            return
        self._dirty = False
        self._btn_save.setEnabled(False)
        try:
            message = self._deploy_message()
        except Exception as exc:
            self._pending_deployment = None
            message = f"尚未确认应用。无法启动部署：{exc}"
        self._status.setText(f"已保存。{message}")

    def _deploy_message(self) -> str:
        if self._settings is None or self._deploy is None:
            return ""
        if self._settings.sandbox_mode:
            return "沙盒模式，未触发真实部署。"
        if not self._settings.auto_deploy:
            return "尚未应用。未开启自动部署。"
        if self._deploy_request is not None:
            self._pending_deployment = (self._repo.path, capture_revision(self._repo.path))
            if self._deploy_request():
                return "已提交后台部署，等待结果。"
            self._pending_deployment = None
            return "尚未应用，未能提交后台部署。"
        ok, msg = self._deploy.deploy()
        return f"已完成自动部署：{msg}" if ok else f"尚未确认应用。部署提示：{msg}"

    def show_deployment_result(self, ok: bool, message: str) -> None:
        pending = self._pending_deployment
        if pending is None:
            return
        self._pending_deployment = None
        try:
            current = (self._repo.path, capture_revision(self._repo.path))
        except (OSError, FileTransactionConflict):
            current = None
        if current != pending:
            self._status.setText("符号文件已变化，尚未确认当前文件应用。请重新部署。")
        else:
            text = message if message.startswith("已保存") else (
                f"已保存并完成部署：{message}" if ok else f"已保存，尚未确认应用。{message}")
            if self._dirty:
                text += " 另有未保存修改。"
            self._status.setText(text)

    def reattach(self, repo: SymbolsRepo, backup: BackupService) -> None:
        self._pending_deployment = None
        self._repo = repo
        self._backup = backup
        self._current_category = ""
        self._dirty = False
        self._btn_save.setEnabled(False)
        self._categories_signature = ()
        self.refresh_categories(force=True)
