from __future__ import annotations

import json
import io
from pathlib import Path
import subprocess
import sys

import pytest


@pytest.mark.parametrize("flag", ["--data-engine-host", "--rime-preview-host"])
def test_main_dispatch_does_not_import_gui_or_character_dictionary(flag):
    script = (
        "import sys,runpy,json\n"
        f"sys.argv=['RimeConfig',{flag!r}]\n"
        "try:\n runpy.run_module('src.main',run_name='__main__')\n"
        "finally:\n print(json.dumps({'widgets':'PySide6.QtWidgets' in sys.modules,"
        "'pypinyin':'pypinyin' in sys.modules,'settings':'src.settings' in sys.modules,"
        "'lock':'src.service.single_instance' in sys.modules}),file=sys.stderr)"
    )
    if flag == "--data-engine-host":
        requests = [json.dumps({"version": 1, "id": number, "operation": operation})
                    for number, operation in enumerate(["hello", "not-supported", "shutdown"])]
    else:
        requests = [json.dumps({"command": "preview"}), json.dumps({"command": "shutdown"})]
    result = subprocess.run([sys.executable, "-c", script], input="\n".join(requests) + "\n",
                            cwd=Path(__file__).resolve().parents[1], capture_output=True,
                            encoding="utf-8", errors="replace", timeout=15)
    assert result.returncode == 0, result.stderr
    evidence = json.loads(result.stderr.splitlines()[-1])
    assert evidence == {"widgets": False, "pypinyin": False, "settings": False, "lock": False}
    replies = [json.loads(line) for line in result.stdout.splitlines()]
    if flag == "--data-engine-host":
        assert [reply["ok"] for reply in replies] == [True, False, True]
        assert replies[0]["result"]["protocol_version"] == 1
        assert "不支持" in replies[1]["error"]
    else:
        assert len(replies) == 1 and not replies[0]["ok"]


def test_frozen_and_source_clients_retain_host_dispatch(monkeypatch, tmp_path):
    from src.service.data_engine_service import DataEngineClient
    captured = []
    class Process:
        pid = 1
        stdout = io.StringIO("")
        def poll(self):
            return 0
    def launch(args, **kwargs):
        captured.append(args)
        return Process()
    monkeypatch.setattr("src.service.data_engine_service.subprocess.Popen", launch)
    client = DataEngineClient()
    try:
        monkeypatch.setattr(sys, "frozen", True, raising=False)
        client._ensure_process()
        assert captured[-1] == [sys.executable, "--data-engine-host"]
        monkeypatch.setattr(sys, "frozen", False)
        client._ensure_process()
        assert "src.service.data_engine_host" in captured[-1][-1]
    finally:
        client.close()
