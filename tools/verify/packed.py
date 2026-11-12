"""Runs a packed niuma.exe for real and checks its first run, in a scratch folder and a private instance.

    python tools/verify/packed.py <packed.exe> <niuma.exe it was packed from>

Checks: the first run leaves the original program, byte for byte, under the packed file's name, with
no `.new` or `.old` beside it, and starts it with the same arguments; a damaged file and a folder
that cannot be written to both fail with the message box and change nothing.
"""
import ctypes
import ctypes.wintypes as wt
import getpass
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

packed, program = (Path(arg).read_bytes() for arg in sys.argv[1:3])
user32 = ctypes.windll.user32
scratch = Path(tempfile.mkdtemp(prefix="niuma-packed-"))
environment = {**os.environ, "APPDATA": str(scratch / "appdata"), "NIUMA_INSTANCE": f".packed{os.getpid()}"}


def processes(exe):
    """Process id and command line of everything running from `exe`."""
    query = f"Get-CimInstance Win32_Process | Where-Object ExecutablePath -eq '{exe}' | ForEach-Object {{ \"$($_.ProcessId)`t$($_.CommandLine)\" }}"
    lines = subprocess.run(["pwsh", "-NoProfile", "-Command", query], capture_output=True, text=True, check=True).stdout
    return [line.split("\t", 1) for line in lines.splitlines() if line.strip()]


def stop(exe):
    for pid, _ in processes(exe):
        subprocess.run(["taskkill", "/F", "/PID", pid], capture_output=True)
    time.sleep(0.5)


def dialog_of(pid):
    """The title of the message box the process shows, if it shows one."""
    found = []

    @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def each(window, _):
        owner = wt.DWORD()
        user32.GetWindowThreadProcessId(window, ctypes.byref(owner))
        name = ctypes.create_unicode_buffer(64)
        user32.GetClassNameW(window, name, 64)
        if owner.value == pid and name.value == "#32770":
            title = ctypes.create_unicode_buffer(64)
            user32.GetWindowTextW(window, title, 64)
            found.append(title.value)
        return True

    user32.EnumWindows(each, 0)
    return found[0] if found else None


def fails(folder, content):
    """Runs `content` as niuma.exe in `folder`; it must show the message box and leave the folder as it was."""
    exe = folder / "niuma.exe"
    before = sorted(path.name for path in folder.iterdir())
    process = subprocess.Popen([str(exe)], env=environment)
    try:
        for _ in range(50):
            time.sleep(0.1)
            if dialog_of(process.pid):
                break
        assert dialog_of(process.pid) == "牛马鼓励器", "no message box"
    finally:
        process.kill()
        process.wait()
    assert exe.read_bytes() == content and sorted(path.name for path in folder.iterdir()) == before, "the folder changed"


try:
    (scratch / "appdata").mkdir()

    folder = scratch / "first run"
    folder.mkdir()
    exe = folder / "niuma.exe"
    exe.write_bytes(packed)
    subprocess.Popen([str(exe), "--some", "argument with spaces"], env=environment).wait(timeout=30)
    time.sleep(3)
    running = processes(exe)
    try:
        assert exe.read_bytes() == program, "the restored program differs"
        assert len(running) == 1 and running[0][1].endswith('--some "argument with spaces"'), running
        assert sorted(path.name for path in folder.iterdir()) == ["niuma.exe"], list(folder.iterdir())
    finally:
        stop(exe)
    print("first run: restored byte for byte, arguments kept, nothing left behind")

    folder = scratch / "damaged"
    folder.mkdir()
    damaged = bytearray(packed)
    damaged[len(damaged) * 3 // 4] ^= 0x55
    (folder / "niuma.exe").write_bytes(damaged)
    fails(folder, bytes(damaged))
    print("damaged file: message box, nothing changed")

    folder = scratch / "locked"
    folder.mkdir()
    (folder / "niuma.exe").write_bytes(packed)
    deny = [f"{getpass.getuser()}:(WD,AD,DC)"]
    subprocess.run(["icacls", str(folder), "/deny", *deny], check=True, capture_output=True)
    try:
        fails(folder, packed)
    finally:
        subprocess.run(["icacls", str(folder), "/remove:d", getpass.getuser()], check=True, capture_output=True)
    print("folder without write access: message box, nothing changed")
finally:
    shutil.rmtree(scratch, ignore_errors=True)
