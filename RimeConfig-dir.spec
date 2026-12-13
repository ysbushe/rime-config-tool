# -*- mode: python ; coding: utf-8 -*-
import os
import sys

# Resolve native dependencies from the Python/Windows runtime, rather than
# unrelated tools on PATH (e.g. Poppler's incompatible, same-named ICU DLL).
_original_path = os.environ.get('PATH', '')
_system_root = os.environ.get('SystemRoot', r'C:\Windows')
os.environ['PATH'] = os.pathsep.join([
    os.path.dirname(sys.executable), sys.base_prefix,
    os.path.join(_system_root, 'System32'), _system_root,
])

icon_path = os.path.join("assets", "app.ico")
common_datas = [
    ('src\\ui\\application.qss', 'src\\ui'),
    ('src\\ui\\check.svg', 'src\\ui'),
    ('src\\ui\\check-light.svg', 'src\\ui'),
    ('src\\ui\\check-dark.svg', 'src\\ui'),
    ('src\\ui\\check-ink.svg', 'src\\ui'),
    ('src\\ui\\check-disabled.svg', 'src\\ui'),
    ('assets', 'assets'),
]
common_hiddenimports = [
    'src', 'src.config', 'src.utils', 'src.encoding', 'src.repo',
    'src.service', 'src.service.hotkey_backends', 'src.ui', 'pypinyin', 'yaml',
    'encodings.idna', 'stringprep', 'unicodedata',
]
common_excludes = [
    'PySide6.QtWebEngineCore', 'PySide6.QtWebEngineWidgets', 'PySide6.QtWebChannel',
    'PySide6.QtQml', 'PySide6.QtQuick', 'PySide6.QtQuickWidgets',
    'PySide6.Qt3DCore', 'PySide6.Qt3DRender', 'PySide6.Qt3DInput',
    'PySide6.Qt3DLogic', 'PySide6.Qt3DExtras',
    'PySide6.QtMultimedia', 'PySide6.QtMultimediaWidgets',
    'PySide6.QtCharts', 'PySide6.QtDataVisualization', 'PySide6.QtSql',
    'PySide6.QtBluetooth', 'PySide6.QtNfc', 'PySide6.QtPositioning',
    'PySide6.QtSensors', 'PySide6.QtSerialPort', 'PySide6.QtTest',
    'PySide6.QtPdf', 'PySide6.QtPdfWidgets',
    'tkinter', 'unittest', 'pydoc',
]

main_a = Analysis(
    ['src\\main.py'], pathex=[os.getcwd()], binaries=[], datas=common_datas,
    hiddenimports=common_hiddenimports, hookspath=[], hooksconfig={},
    runtime_hooks=[], excludes=common_excludes, noarchive=False, optimize=0,
)
main_pyz = PYZ(main_a.pure)
main_exe = EXE(
    main_pyz, main_a.scripts, [], exclude_binaries=True, name='RimeConfig',
    debug=False, bootloader_ignore_signals=False, strip=False, upx=False,
    console=False, disable_windowed_traceback=False, argv_emulation=False,
    target_arch=None, codesign_identity=None,
    icon=icon_path if os.path.exists(icon_path) else None, entitlements_file=None,
)

diag_a = Analysis(
    ['src\\diagnostics_main.py'], pathex=[os.getcwd()], binaries=[], datas=common_datas,
    hiddenimports=['src', 'src.config', 'src.plugins', 'src.service', 'src.ui'],
    hookspath=[], hooksconfig={}, runtime_hooks=[], excludes=common_excludes, noarchive=False,
    optimize=0,
)
diag_pyz = PYZ(diag_a.pure)
os.environ['PATH'] = _original_path
diag_exe = EXE(
    diag_pyz, diag_a.scripts, [], exclude_binaries=True,
    name='RimeInputDiagnostics', debug=False, bootloader_ignore_signals=False,
    strip=False, upx=False, console=False, disable_windowed_traceback=False,
    argv_emulation=False, target_arch=None, codesign_identity=None,
    icon=icon_path if os.path.exists(icon_path) else None, entitlements_file=None,
)

coll = COLLECT(
    main_exe, diag_exe,
    main_a.binaries, main_a.datas, diag_a.binaries, diag_a.datas,
    strip=False, upx=False, upx_exclude=[], name='RimeConfig',
)
