"""Launch the source GUI against synthetic data; never a real Rime installation."""
from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import shutil
import sys

ROOT = Path(__file__).resolve().parents[1]


def prepare(user_root: Path, source_root: Path = ROOT) -> Path:
    user_root = user_root.resolve()
    user_root.mkdir(parents=True, exist_ok=True)
    for key, name in (("LOCALAPPDATA", "Local"), ("APPDATA", "Roaming"),
                      ("USERPROFILE", "User"), ("HOME", "User")):
        os.environ[key] = str(user_root / name)
    os.environ["RIME_CONFIG_USER_ROOT"] = str(user_root)
    os.environ["RIME_CONFIG_GUI_TEST"] = "1"
    os.environ["RIME_CONFIG_INSTANCE_NAMESPACE"] = str(user_root)
    os.environ["PYTHONDONTWRITEBYTECODE"] = "1"
    os.environ["PYTHONIOENCODING"] = "utf-8"
    rime = user_root / "Rime"
    rime.mkdir(exist_ok=True)
    os.environ["RIME_USER_DIR"] = str(rime)
    for sample, target in (("sample_custom_phrase.txt", "custom_phrase.txt"),
                           ("sample_rime_frost.schema.yaml", "rime_frost.schema.yaml"),
                           ("sample_symbols_v.yaml", "symbols_v.yaml")):
        if not (rime / target).exists():
            shutil.copyfile(ROOT / "tests" / "fixtures" / sample, rime / target)
    for filename, content in {
        "default.custom.yaml": "patch:\n  schema_list:\n    - schema: rime_frost\n",
        "user.yaml": "var:\n  previously_selected_schema: rime_frost\n",
        "rime_frost.dict.yaml": "---\nname: rime_frost\nimport_tables:\n  - base\n...\n",
        "base.dict.yaml": "---\nname: base\n...\n" + "".join(
            f"示例{index}\t{code}\t{1000-index}\n"
            for index, code in enumerate(
                ["xiangxing", "xian", "wuti", "ceshi", "zhongguo", "nü", "hái"] * 200)),
    }.items():
        if not (rime / filename).exists():
            (rime / filename).write_text(content, encoding="utf-8")
    config = user_root / "Local" / "RimeConfig"
    config.mkdir(parents=True, exist_ok=True)
    settings = config / "settings.json"
    # Reset unsafe preferences on every launch, retain other test preferences.
    data = json.loads(settings.read_text(encoding="utf-8")) if settings.exists() else {}
    data.update(rime_dir=str(rime), hotkey_enabled=False, autostart=False,
                auto_deploy=False, wanxiang_auto_check=False, wanxiang_auto_update=False,
                scheduled_backup_enabled=False, backup_dir="", sandbox_mode=False)
    settings.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")
    sys.path.insert(0, str(source_root))
    return rime


def guard(rime: Path) -> None:
    """Block real OS actions even if a tester clicks an action in the GUI."""
    import socket
    from src.config.rime_path_detector import RimePathDetector
    from src.service.autostart import Autostart
    from src.service.deploy_service import DeployService
    from src.service.hotkey_manager import HotkeyManager
    from src.service.rime_preview_service import RimePreviewService

    def blocked(*args, **kwargs):
        raise RuntimeError("隔离 GUI 测试：真实联网、注册表与系统操作已阻止")

    socket.socket.connect = blocked
    if sys.platform == "win32":
        import winreg
        winreg.CreateKey = blocked
        winreg.SetValueEx = blocked
    RimePathDetector.detect = lambda self: str(rime)
    if hasattr(RimePathDetector, "candidates"):
        RimePathDetector.candidates = lambda self: [str(rime)]
    RimePathDetector._detect_from_registry = lambda self: None
    DeployService._detect = lambda self: None
    DeployService.deploy = lambda self: (False, "隔离 GUI 测试：未触发真实小狼毫部署。")
    Autostart.enable = lambda *args, **kwargs: False
    Autostart.disable = lambda *args, **kwargs: False
    Autostart._startup_approval_state = staticmethod(lambda name: "unknown")
    HotkeyManager.register = lambda *args, **kwargs: False
    # Synthetic fixture has no compiled dictionary/DLL. Keep real DLL isolated.
    RimePreviewService._rime_dll = lambda self: Path()

    allowed = rime.parent.resolve()
    def safe_target(value):
        if isinstance(value, (str, bytes, os.PathLike)):
            path = Path(os.fsdecode(value)).resolve()
            if path == Path(os.devnull).resolve():
                return
            if not path.is_relative_to(allowed):
                raise PermissionError(f"隔离 GUI 测试禁止写入测试目录之外：{path}")
    def audit(event, args):
        if event == "open":
            _path, mode, flags = args
            if (isinstance(mode, str) and any(char in mode for char in "wax+")) or \
                    (isinstance(flags, int) and flags & (os.O_WRONLY | os.O_RDWR | os.O_CREAT | os.O_TRUNC)):
                safe_target(_path)
        elif event in ("os.remove", "os.rmdir", "os.mkdir"):
            safe_target(args[0])
        elif event in ("os.rename", "os.replace"):
            safe_target(args[0])
            safe_target(args[1])
    sys.dont_write_bytecode = True
    sys.addaudithook(audit)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--user-root", type=Path, default=ROOT / "Temp" / "upgrade-gui")
    args = parser.parse_args()
    guard(prepare(args.user_root))
    from src.main import main
    raise SystemExit(main())
