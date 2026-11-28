"""Reproducible Windows source-only measurements on synthetic isolated data.

Run with the same interpreter for baseline and after. Every run uses a fresh
index and process, but OS file caches are warm (this is not a cold-boot test).
"""
from __future__ import annotations

import argparse
import ctypes as c
from ctypes import wintypes as w
import json
import os
from pathlib import Path
import queue
import subprocess
import sys
import threading
import time

from isolated_gui import ROOT, prepare, guard


class Counters(c.Structure):
    _fields_ = [("cb", w.DWORD), ("PageFaultCount", w.DWORD)] + [
        (name, c.c_size_t) for name in (
            "PeakWorkingSetSize", "WorkingSetSize", "QuotaPeakPagedPoolUsage",
            "QuotaPagedPoolUsage", "QuotaPeakNonPagedPoolUsage",
            "QuotaNonPagedPoolUsage", "PagefileUsage", "PeakPagefileUsage", "PrivateUsage")]


class ProcessEntry(c.Structure):
    _fields_ = [("dwSize", w.DWORD), ("cntUsage", w.DWORD), ("pid", w.DWORD),
                ("heap", c.c_size_t), ("module", w.DWORD), ("threads", w.DWORD),
                ("parent", w.DWORD), ("priority", w.LONG), ("flags", w.DWORD),
                ("exe", w.WCHAR * 260)]


def process_tree(roots: list[int]) -> list[int]:
    """Include Windows venv launcher descendants, not just Popen.pid."""
    kernel = c.WinDLL("kernel32", use_last_error=True)
    kernel.CreateToolhelp32Snapshot.argtypes = [w.DWORD, w.DWORD]
    kernel.CreateToolhelp32Snapshot.restype = w.HANDLE
    kernel.Process32FirstW.argtypes = [w.HANDLE, c.POINTER(ProcessEntry)]
    kernel.Process32NextW.argtypes = [w.HANDLE, c.POINTER(ProcessEntry)]
    kernel.CloseHandle.argtypes = [w.HANDLE]
    snapshot = kernel.CreateToolhelp32Snapshot(2, 0)
    rows = []
    try:
        entry = ProcessEntry()
        entry.dwSize = c.sizeof(entry)
        available = kernel.Process32FirstW(snapshot, c.byref(entry))
        while available:
            rows.append((entry.pid, entry.parent))
            available = kernel.Process32NextW(snapshot, c.byref(entry))
    finally:
        kernel.CloseHandle(snapshot)
    found = set(roots)
    while True:
        children = {pid for pid, parent in rows if parent in found}
        if children <= found:
            return sorted(found)
        found |= children


def stats(pid: int) -> dict:
    kernel = c.WinDLL("kernel32", use_last_error=True)
    psapi = c.WinDLL("psapi", use_last_error=True)
    kernel.OpenProcess.restype = w.HANDLE
    kernel.OpenProcess.argtypes = [w.DWORD, w.BOOL, w.DWORD]
    kernel.CloseHandle.argtypes = [w.HANDLE]
    kernel.GetProcessTimes.argtypes = [w.HANDLE] + [c.POINTER(w.FILETIME)] * 4
    kernel.QueryFullProcessImageNameW.argtypes = [w.HANDLE, w.DWORD, w.LPWSTR, c.POINTER(w.DWORD)]
    psapi.GetProcessMemoryInfo.argtypes = [w.HANDLE, c.POINTER(Counters), w.DWORD]
    handle = kernel.OpenProcess(0x410, False, pid)
    if not handle:
        return {"pid": pid, "unavailable": c.get_last_error()}
    try:
        memory = Counters()
        memory.cb = c.sizeof(memory)
        if not psapi.GetProcessMemoryInfo(handle, c.byref(memory), memory.cb):
            raise c.WinError(c.get_last_error())
        times = [w.FILETIME() for _ in range(4)]
        kernel.GetProcessTimes(handle, *[c.byref(t) for t in times])
        ticks = sum((t.dwHighDateTime << 32) + t.dwLowDateTime for t in times[2:])
        image = c.create_unicode_buffer(32768)
        length = w.DWORD(len(image))
        kernel.QueryFullProcessImageNameW(handle, 0, image, c.byref(length))
        return {"pid": pid, "image": image.value, "private_mib": memory.PrivateUsage / 2**20,
                "working_set_mib": memory.WorkingSetSize / 2**20,
                "peak_working_set_mib": memory.PeakWorkingSetSize / 2**20,
                "peak_private_mib": memory.PeakPagefileUsage / 2**20,
                "cpu_seconds": ticks / 1e7}
    finally:
        kernel.CloseHandle(handle)


def idle_sample(pids: list[int], pump=None, seconds=1.0) -> dict:
    roots = pids
    pids = process_tree(roots)
    before = {pid: stats(pid) for pid in pids}
    deadline = time.perf_counter() + seconds
    while time.perf_counter() < deadline:
        if pump:
            pump()
        time.sleep(0.02)
    # Lazy pages can start a worker during event processing in this window.
    pids = sorted(set(pids) | set(process_tree(roots)))
    after = [stats(pid) for pid in pids]
    for item in after:
        old = before.get(item["pid"], {})
        if "cpu_seconds" in item and "cpu_seconds" in old:
            item["cpu_delta_seconds"] = item["cpu_seconds"] - old["cpu_seconds"]
            item["cpu_percent_one_core"] = item["cpu_delta_seconds"] / seconds * 100
        else:
            item["cpu_delta_unmeasured"] = "process started/exited during sample"
    return {"window_seconds": seconds, "process_count": len(pids), "processes": after}


def host_measure(source: Path, user: Path, mode: str) -> dict:
    prepare(user, source)
    # Redirect reads too: -B alone only disables writes and can still consume
    # adjacent .pyc files with different freshness in the two source trees.
    os.environ["PYTHONPYCACHEPREFIX"] = str(user / "fresh-bytecode")
    module = "src.main" if mode == "entry-data" else "src.service.data_engine_host"
    wrapper = (
        "import runpy,sys,json;sys.argv=['RimeConfig','--data-engine-host'];"
        f"runpy.run_module('{module}',run_name='__main__')"
    )
    # Use a finally block so module-chain evidence survives SystemExit.
    wrapper = "import sys,runpy,json\nsys.argv=['RimeConfig','--data-engine-host']\ntry:\n " + \
        f"runpy.run_module('{module}',run_name='__main__')\nfinally:\n " + \
        "print(json.dumps({'qt_widgets': 'PySide6.QtWidgets' in sys.modules, 'pypinyin': 'pypinyin' in sys.modules}),file=sys.stderr)"
    started = time.perf_counter()
    proc = subprocess.Popen([sys.executable, "-c", wrapper], cwd=source,
                            stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE, text=True, encoding="utf-8", errors="replace")
    incoming = queue.Queue()
    def read():
        for line in proc.stdout:
            incoming.put(line)
    threading.Thread(target=read, daemon=True).start()
    pollution = []
    request_id = 0
    def request(operation, payload=None):
        nonlocal request_id
        request_id += 1
        before = time.perf_counter()
        proc.stdin.write(json.dumps({"version": 1, "id": request_id,
                                    "operation": operation, "payload": payload or {}}) + "\n")
        proc.stdin.flush()
        while True:
            line = incoming.get(timeout=20)
            try:
                result = json.loads(line)
            except json.JSONDecodeError:
                pollution.append(line.strip())
                continue
            if result.get("id") == request_id:
                if not result.get("ok"):
                    raise RuntimeError(result)
                return result["result"], (time.perf_counter() - before) * 1000
    try:
        _, first = request("hello")
        startup = (time.perf_counter() - started) * 1000
        hot = [request("ping")[1] for _ in range(3)]
        idle = idle_sample([proc.pid])
        build_start = time.perf_counter()
        payload = {"index_dir": str(user / "index"), "scheme_id": "rime_frost",
                   "rime_dir": str(user / "Rime"), "roots": [["rime_frost", 1.2]]}
        task, _ = request("start_sharded_index_refresh", payload)
        while True:
            status, _ = request("index_task_status", {"task_id": task["task_id"]})
            if status["status"] in ("completed", "failed", "cancelled"):
                break
            time.sleep(0.01)
        assert status["status"] == "completed", status
        build_ms = (time.perf_counter() - build_start) * 1000
        query = {**payload, "query": "xiangxing", "limit": 20}
        result, first_query = request("sharded_lookup_code", query)
        subsequent = [request("sharded_lookup_code", query)[1] for _ in range(3)]
        task_stats = [stats(pid) for pid in process_tree([proc.pid])]
        returned = idle_sample([proc.pid])
        request("shutdown")
        proc.wait(timeout=10)
        evidence = json.loads(proc.stderr.read().strip().splitlines()[-1])
        return {"mode": mode, "startup_to_ready_ms": startup, "first_ping_ms": first,
                "hot_ping_ms": hot, "idle": idle, "index_build_ms": build_ms,
                "entries": status["report"]["entry_count"], "first_query_ms": first_query,
                "hot_query_ms": subsequent, "candidates": result["candidates"],
                "after_task": task_stats, "returned_idle": returned,
                "module_evidence": evidence, "stdout_pollution": pollution}
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait()


def gui_measure(source: Path, user: Path) -> dict:
    started = time.perf_counter()
    rime = prepare(user, source)
    sys.pycache_prefix = str(user / "fresh-bytecode")
    os.environ["PYTHONPYCACHEPREFIX"] = sys.pycache_prefix
    guard(rime)
    from PySide6.QtWidgets import QApplication
    from src.app_context import AppContext
    from src.settings import Settings
    from src.main import _prewarm_quick_add_dialog
    from src.ui.main_window import MainWindow
    app = QApplication([])
    context = AppContext.build(Settings())
    window = MainWindow(context, background_tasks_enabled=False)
    _prewarm_quick_add_dialog(context)
    def pids():
        # Under the Windows 3.13 venv launcher the immediate parent is the
        # lightweight python.exe stub. Include it as part of this GUI tree.
        return [os.getpid(), os.getppid()] + [client._process.pid for client in (
            context.data_engine_client, context.dictionary_query_client,
            context.index_engine_client) if client._process and client._process.poll() is None]
    def sample():
        return idle_sample(pids(), app.processEvents)
    try:
        window.show()
        app.processEvents()
        startup = (time.perf_counter() - started) * 1000
        startup_sample = sample()
        assert "GUI测试中" in window.windowTitle()
        window.hide()
        tray = sample()
        window.show()
        for tab in (3, 4, 5, 0):
            window._select_tab(tab)
            app.processEvents()
        common = sample()
        window._select_tab(1)
        dictionary = sample()
        before = time.perf_counter()
        snapshot = context.data_engine_client.request("dictionary_snapshot", {"rime_dir": str(rime)})
        first_query = (time.perf_counter() - before) * 1000
        before = time.perf_counter()
        context.data_engine_client.request("dictionary_snapshot", {"rime_dir": str(rime)})
        hot_query = (time.perf_counter() - before) * 1000
        queried = sample()
        window._select_tab(0)
        window.hide()
        returned = sample()
        return {"startup_ms": startup, "startup": startup_sample, "tray_idle": tray,
                "common_pages": common, "dictionary_page": dictionary,
                "dictionary_queried": queried, "first_catalog_ms": first_query,
                "hot_catalog_ms": hot_query, "schemes": snapshot["schemes"],
                "returned_idle": returned,
                "preview": "unmeasured: synthetic fixture has no compiled dictionary/librime DLL"}
    finally:
        window.dispose()
        context.shutdown()
        window.hide()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--source", type=Path, default=ROOT)
    parser.add_argument("--label", required=True)
    parser.add_argument("--child-gui", action="store_true")
    parser.add_argument("--user", type=Path)
    args = parser.parse_args()
    source = args.source.resolve()
    if args.child_gui:
        result = gui_measure(source, args.user)
        print("MEASUREMENT=" + json.dumps(result, ensure_ascii=True), flush=True)
    else:
        records = []
        batch = str(time.time_ns())
        for run in range(3):
            user = ROOT / "Temp" / "upgrade-measurements" / args.label / batch / str(run)
            record = {"run": run, "hosts": [host_measure(source, user / mode, mode)
                                             for mode in ("direct-data", "entry-data")]}
            child = subprocess.run([sys.executable, str(Path(__file__).resolve()),
                                    "--child-gui", "--label", args.label,
                                    "--source", str(source), "--user", str(user / "gui")],
                                   capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=60)
            if child.returncode:
                raise RuntimeError(child.stderr + child.stdout)
            record["gui"] = json.loads(next(line.removeprefix("MEASUREMENT=")
                for line in child.stdout.splitlines() if line.startswith("MEASUREMENT=")))
            records.append(record)
            print(f"{args.label}: completed {run + 1}/3", flush=True)
        output = ROOT / "docs" / f"upgrade-{args.label}-measurements.json"
        output.write_text(json.dumps({"python": sys.version, "source": str(source),
            "data": "synthetic 1400-row dictionary, fresh index per run",
            "cache": "fresh process/index/bytecode prefix; bytecode writes disabled; OS cache not flushed", "runs": records},
            ensure_ascii=False, indent=2), encoding="utf-8")
        print(output)
