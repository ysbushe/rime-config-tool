from PySide6.QtTest import QSignalSpy
from PySide6.QtWidgets import QWidget

from src.ui.navigation_shell import NavigationShell


def test_navigation_shell_keeps_sidebar_and_stack_in_sync(qapp):
    shell = NavigationShell()
    first = QWidget()
    second = QWidget()
    shell.addTab(first, "个人词库")
    shell.addTab(second, "设置与维护")
    changed = QSignalSpy(shell.currentChanged)

    shell.setCurrentIndex(1)

    assert shell.currentIndex() == 1
    assert shell._sidebar.currentRow() == 1
    assert shell.widget(1) is second
    assert changed.count() == 1


def test_navigation_shell_replaces_lazy_page_at_stable_index(qapp):
    shell = NavigationShell()
    shell.addTab(QWidget(), "个人词库")
    placeholder = QWidget()
    shell.addTab(placeholder, "设置与维护")
    replacement = QWidget()
    shell.setCurrentIndex(1)

    shell.blockSignals(True)
    shell.removeTab(1)
    shell.insertTab(1, replacement, "设置与维护")
    shell.setCurrentIndex(1)
    shell.blockSignals(False)

    assert shell.currentIndex() == 1
    assert shell.widget(1) is replacement
    assert shell._sidebar.item(1).text() == "设置与维护"


def test_navigation_shell_renders_uniform_icons_across_themes(qapp):
    from src.ui.theme import apply_theme

    shell = NavigationShell()
    titles = ("词库工作台", "词典中心", "词库维护", "输入习惯", "符号管理", "设置")
    for title in titles:
        shell.addTab(QWidget(), title)

    for theme_name in ("light", "dark", "ink"):
        apply_theme(theme_name)
        shell.refresh_theme_icons()
        for index in range(len(titles)):
            icon = shell._sidebar.item(index).icon()
            assert not icon.isNull()
            assert not icon.pixmap(18, 18).isNull()
