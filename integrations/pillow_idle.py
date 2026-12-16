"""Opt-in bridge for CPython 3.12.2 x64 and Pillow 12.3.0 on Windows.

In an image worker with a block pool already enabled, use
    with offer_idle_cache():
        job = queue.get()
between jobs, only while no thread is doing imaging. Never enable a pool
just for this integration. The monitor cannot supply commands or data.
"""
import ctypes as ct
import os
import sys
import threading
from contextlib import contextmanager
from ctypes import wintypes as wt

import PIL
from PIL import Image


@contextmanager
def offer_idle_cache():
    if (sys.platform != "win32" or sys.implementation.name != "cpython"
            or sys.version_info[:3] != (3, 12, 2) or ct.sizeof(ct.c_void_p) != 8
            or PIL.__version__ != "12.3.0" or not Image.core.get_stats()["blocks_cached"]):
        yield
        return

    kernel = ct.WinDLL("kernel32", use_last_error=True)
    kernel.CreateEventW.argtypes = [ct.c_void_p, wt.BOOL, wt.BOOL, wt.LPCWSTR]
    kernel.CreateEventW.restype = wt.HANDLE
    kernel.WaitForSingleObject.argtypes = [wt.HANDLE, wt.DWORD]
    kernel.SetEvent.argtypes = kernel.CloseHandle.argtypes = [wt.HANDLE]
    kernel.GetProcessTimes.argtypes = [wt.HANDLE] + [ct.POINTER(ct.c_uint64)] * 4
    times = [ct.c_uint64() for _ in range(4)]
    if not kernel.GetProcessTimes(-1, *times):
        yield
        return
    prefix = f"Local\\Aioson.Pillow.12.3.0.{os.getpid()}.{times[0].value}."
    handles = []
    stop = threading.Event()
    thread = None
    try:
        for suffix in ("done", "idle"):
            handle = kernel.CreateEventW(None, False, False, prefix + suffix)
            if not handle:
                yield
                return
            handles.append(handle)
            if ct.get_last_error() == 183:  # An existing event cannot represent this offer.
                yield
                return
        done, idle = handles

        def listen():
            while not stop.is_set():
                status = kernel.WaitForSingleObject(idle, 25)
                if status == 258:
                    continue
                if status == 0 and not stop.is_set() and Image.core.get_stats()["blocks_cached"]:
                    Image.core.clear_cache()
                    if not Image.core.get_stats()["blocks_cached"]:
                        kernel.SetEvent(done)
                return

        thread = threading.Thread(target=listen, daemon=True)
        thread.start()
        yield
    finally:
        stop.set()
        if thread is not None and thread.ident is not None:
            thread.join()
        for handle in reversed(handles):
            kernel.CloseHandle(handle)
