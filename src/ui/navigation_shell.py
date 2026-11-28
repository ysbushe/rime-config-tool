"""Stable sidebar navigation shell used by the VNext main window."""
from __future__ import annotations

from PySide6.QtCore import QByteArray, QRectF, QSize, Signal, Qt
from PySide6.QtGui import QIcon, QPainter, QPixmap
from PySide6.QtSvg import QSvgRenderer
from PySide6.QtWidgets import (
    QFrame,
    QLabel,
    QListWidget,
    QListWidgetItem,
    QStackedWidget,
    QVBoxLayout,
    QHBoxLayout,
    QWidget,
)

from src.ui.theme import THEME_TOKENS, current_theme

_NAV_SVG_TEMPLATES: dict[str, str] = {
    "library": (
        '<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 24 24" '
        'fill="none" stroke="{color}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">'
        '<rect x="3" y="4" width="18" height="16" rx="2"/>'
        '<line x1="7" y1="9" x2="17" y2="9"/>'
        '<line x1="7" y1="13" x2="17" y2="13"/>'
        '<line x1="7" y1="17" x2="13" y2="17"/>'
        '</svg>'
    ),
    "dictionaries": (
        '<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 24 24" '
        'fill="none" stroke="{color}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">'
        '<path d="M2 5a2 2 0 0 1 2-2h6a3 3 0 0 1 3 3v14a2 2 0 0 0-2-2H4a2 2 0 0 1-2-2Z"/>'
        '<path d="M22 5a2 2 0 0 0-2-2h-6a3 3 0 0 0-3 3v14a2 2 0 0 1 2-2h7a2 2 0 0 0 2-2Z"/>'
        '</svg>'
    ),
    "maintenance": (
        '<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 24 24" '
        'fill="none" stroke="{color}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">'
        '<path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76Z"/>'
        '</svg>'
    ),
    "input": (
        '<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 24 24" '
        'fill="none" stroke="{color}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">'
        '<rect x="2" y="5" width="20" height="14" rx="2"/>'
        '<line x1="6" y1="9" x2="6.01" y2="9"/>'
        '<line x1="10" y1="9" x2="10.01" y2="9"/>'
        '<line x1="14" y1="9" x2="14.01" y2="9"/>'
        '<line x1="18" y1="9" x2="18.01" y2="9"/>'
        '<line x1="6" y1="13" x2="6.01" y2="13"/>'
        '<line x1="18" y1="13" x2="18.01" y2="13"/>'
        '<line x1="8" y1="16" x2="16" y2="16"/>'
        '</svg>'
    ),
    "symbols": (
        '<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 24 24" '
        'fill="none" stroke="{color}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">'
        '<line x1="4" y1="9" x2="20" y2="9"/>'
        '<line x1="4" y1="15" x2="20" y2="15"/>'
        '<line x1="10" y1="3" x2="8" y2="21"/>'
        '<line x1="16" y1="3" x2="14" y2="21"/>'
        '</svg>'
    ),
    "settings": (
        '<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 24 24" '
        'fill="none" stroke="{color}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">'
        '<line x1="4" y1="6" x2="20" y2="6"/>'
        '<circle cx="9" cy="6" r="2.2"/>'
        '<line x1="4" y1="12" x2="20" y2="12"/>'
        '<circle cx="15" cy="12" r="2.2"/>'
        '<line x1="4" y1="18" x2="20" y2="18"/>'
        '<circle cx="10" cy="18" r="2.2"/>'
        '</svg>'
    ),
}


class NavigationShell(QWidget):
    """Sidebar + stack with the small tab-like API used by MainWindow.

    Keeping this compatibility boundary lets page business code remain stable
    while the application-level information architecture changes.
    """

    currentChanged = Signal(int)

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("Central")
        root = QHBoxLayout(self)
        root.setContentsMargins(0, 0, 0, 0)
        root.setSpacing(0)

        rail = QFrame(self)
        rail.setObjectName("NavigationRail")
        rail.setFixedWidth(204)
        rail_layout = QVBoxLayout(rail)
        rail_layout.setContentsMargins(14, 18, 14, 14)
        rail_layout.setSpacing(10)
        product = QLabel("RIME 配置工具", rail)
        product.setObjectName("NavigationTitle")
        product_note = QLabel("词库与输入方案工作台", rail)
        product_note.setObjectName("NavigationProductNote")
        section = QLabel("工作区", rail)
        section.setObjectName("NavigationSection")
        self._sidebar = QListWidget(rail)
        self._sidebar.setObjectName("Sidebar")
        self._sidebar.setIconSize(QSize(18, 18))
        self._sidebar.setSpacing(3)
        self._sidebar.setHorizontalScrollBarPolicy(
            Qt.ScrollBarPolicy.ScrollBarAlwaysOff
        )
        rail_layout.addWidget(product)
        rail_layout.addWidget(product_note)
        rail_layout.addSpacing(12)
        rail_layout.addWidget(section)
        rail_layout.addWidget(self._sidebar, 1)

        status_row = QWidget(rail)
        status_layout = QHBoxLayout(status_row)
        status_layout.setContentsMargins(0, 0, 0, 0)
        status_layout.setSpacing(7)
        self._connection_dot = QLabel("●", status_row)
        self._connection_dot.setAlignment(
            Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignTop
        )
        self._connection_status = QLabel("正在检查 Rime", status_row)
        self._connection_status.setObjectName("NavigationStatus")
        self._connection_status.setProperty("state", "checking")
        self._connection_status.setWordWrap(True)
        self._connection_dot.setObjectName("NavigationStatusDot")
        self._connection_dot.setProperty("state", "checking")
        status_layout.addWidget(self._connection_dot)
        status_layout.addWidget(self._connection_status, 1)
        rail_layout.addWidget(status_row)

        self._stack = QStackedWidget(self)
        self._stack.setObjectName("WorkspaceStack")
        root.addWidget(rail)
        root.addWidget(self._stack, 1)

        self._sidebar.currentRowChanged.connect(self._stack.setCurrentIndex)
        self._stack.currentChanged.connect(self._sync_current_index)

    def addTab(self, widget: QWidget, title: str) -> int:  # noqa: N802
        return self.insertTab(self.count(), widget, title)

    def insertTab(self, index: int, widget: QWidget, title: str) -> int:  # noqa: N802
        bounded = max(0, min(index, self.count()))
        item = QListWidgetItem(self._navigation_icon(title), title)
        item.setToolTip(title)
        self._sidebar.insertItem(bounded, item)
        result = self._stack.insertWidget(bounded, widget)
        if self._stack.currentIndex() < 0:
            self.setCurrentIndex(0)
        return result

    def removeTab(self, index: int) -> None:  # noqa: N802
        widget = self._stack.widget(index)
        if widget is None:
            return
        self._stack.removeWidget(widget)
        self._sidebar.takeItem(index)

    def setCurrentIndex(self, index: int) -> None:  # noqa: N802
        if 0 <= index < self.count():
            self._stack.setCurrentIndex(index)
            if self._sidebar.currentRow() != index:
                self._sidebar.setCurrentRow(index)

    def currentIndex(self) -> int:  # noqa: N802
        return self._stack.currentIndex()

    def count(self) -> int:
        return self._stack.count()

    def widget(self, index: int) -> QWidget | None:
        return self._stack.widget(index)

    def set_connection_status(self, text: str, state: str = "ready") -> None:
        """Update the persistent environment status without changing pages."""
        clean = str(text).strip()
        if clean.startswith("●"):
            clean = clean[1:].lstrip()
        self._connection_status.setText(clean)
        for widget in (self._connection_status, self._connection_dot):
            widget.setProperty("state", state)
            widget.style().unpolish(widget)
            widget.style().polish(widget)

    def refresh_theme_icons(self) -> None:
        """Re-render sidebar SVG icons to match the active theme palette."""
        for index in range(self._sidebar.count()):
            item = self._sidebar.item(index)
            if item is not None:
                item.setIcon(self._navigation_icon(item.text()))

    def _navigation_icon(self, title: str) -> QIcon:
        key = "library"
        if "工作台" in title:
            key = "library"
        elif "词典" in title:
            key = "dictionaries"
        elif "维护" in title:
            key = "maintenance"
        elif "输入" in title:
            key = "input"
        elif "符号" in title:
            key = "symbols"
        elif "设置" in title:
            key = "settings"
        tokens = THEME_TOKENS.get(current_theme(), THEME_TOKENS["light"])
        svg = _NAV_SVG_TEMPLATES[key]
        icon = QIcon()
        icon.addPixmap(
            self._render_svg_pixmap(svg, tokens["@TEXT_SECONDARY@"]),
            QIcon.Mode.Normal,
            QIcon.State.Off,
        )
        icon.addPixmap(
            self._render_svg_pixmap(svg, tokens["@SELECTION_TEXT@"]),
            QIcon.Mode.Selected,
            QIcon.State.Off,
        )
        icon.addPixmap(
            self._render_svg_pixmap(svg, tokens["@SELECTION_TEXT@"]),
            QIcon.Mode.Selected,
            QIcon.State.On,
        )
        return icon

    @staticmethod
    def _render_svg_pixmap(template: str, color: str, size: int = 18) -> QPixmap:
        pixmap = QPixmap(size, size)
        pixmap.fill(Qt.GlobalColor.transparent)
        renderer = QSvgRenderer(QByteArray(template.format(color=color).encode("utf-8")))
        if renderer.isValid():
            painter = QPainter(pixmap)
            painter.setRenderHint(QPainter.RenderHint.Antialiasing)
            renderer.render(painter, QRectF(0, 0, size, size))
            painter.end()
        return pixmap

    def _sync_current_index(self, index: int) -> None:
        if self._sidebar.currentRow() != index:
            self._sidebar.setCurrentRow(index)
        self.currentChanged.emit(index)
