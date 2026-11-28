"""Low-overhead process working-set trimming for tray-idle periods."""
from __future__ import annotations

import ctypes
import gc
import sys


def trim_process_working_set() -> bool:
    """Collect Python garbage and ask Windows to trim paged working set."""
    gc.collect()
    if not sys.platform.startswith("win"):
        return False
    try:
        kernel32 = ctypes.windll.kernel32
        psapi = ctypes.windll.psapi
        kernel32.GetCurrentProcess.restype = ctypes.c_void_p
        psapi.EmptyWorkingSet.argtypes = [ctypes.c_void_p]
        psapi.EmptyWorkingSet.restype = ctypes.c_bool
        handle = kernel32.GetCurrentProcess()
        return bool(psapi.EmptyWorkingSet(handle))
    except Exception:
        return False
