# One-shot acceptance run for the Rust widget: starts niuma/target/release/niuma.exe, measures, stops it.
# Order matters: memory is taken twice, untouched and after morphs, because morphing grows it by 5-8 MB.
# Only the pixel regions a check needs are read and nothing is saved, so what is behind the window stays out.
# Usage: python tools/verify/accept-rs.py [morphs, default 6]
#        (build first: cargo build --release in niuma/; needs pip install dxcam opencv-python-headless pillow numpy)
# Exit code: 0 all checks pass, 1 a check failed, 2 a check could not be measured (no DXGI frames).
# Memory and idle CPU are recorded, never a failure.
import ctypes, os, re, shutil, subprocess, sys, tempfile, threading, time
from contextlib import ExitStack
from ctypes import wintypes as wt
import dxcam
import numpy as np
from PIL import ImageGrab

sys.stdout.reconfigure(encoding="utf-8")
u, g, k = ctypes.windll.user32, ctypes.windll.gdi32, ctypes.windll.kernel32
u.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
u.MonitorFromWindow.restype = ctypes.c_void_p
g.CreateDCW.restype = ctypes.c_void_p
g.CreateDCW.argtypes = [ctypes.c_wchar_p, ctypes.c_wchar_p, ctypes.c_void_p, ctypes.c_void_p]
g.GetDeviceCaps.argtypes = [ctypes.c_void_p, ctypes.c_int]
g.DeleteDC.argtypes = [ctypes.c_void_p]
u.GetDC.restype = g.CreateCompatibleDC.restype = g.CreateDIBSection.restype = ctypes.c_void_p
g.CreateCompatibleDC.argtypes = [ctypes.c_void_p]
g.SelectObject.restype = ctypes.c_void_p
g.SelectObject.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
g.DeleteObject.argtypes = [ctypes.c_void_p]
u.ReleaseDC.argtypes = [wt.HWND, ctypes.c_void_p]
g.CreateDIBSection.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_uint, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_uint32]
g.BitBlt.argtypes = [ctypes.c_void_p] + [ctypes.c_int] * 4 + [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_uint32]
u.OpenInputDesktop.restype = ctypes.c_void_p
u.CloseDesktop.argtypes = [ctypes.c_void_p]
u.CreateWindowExW.restype = wt.HWND
u.CreateWindowExW.argtypes = [wt.DWORD, wt.LPCWSTR, wt.LPCWSTR, wt.DWORD,
                             ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int,
                             wt.HWND, wt.HMENU, wt.HINSTANCE, ctypes.c_void_p]
u.SetWindowPos.argtypes = [wt.HWND, wt.HWND] + [ctypes.c_int] * 4 + [wt.UINT]
u.DestroyWindow.argtypes = [wt.HWND]
u.GetMessageW.argtypes = [ctypes.POINTER(wt.MSG), wt.HWND, wt.UINT, wt.UINT]
u.DispatchMessageW.argtypes = [ctypes.POINTER(wt.MSG)]
u.DispatchMessageW.restype = wt.LPARAM
g.GetStockObject.restype = wt.HBRUSH


class WindowClass(ctypes.Structure):
    _fields_ = [("style", wt.UINT), ("proc", ctypes.c_void_p),
                ("class_extra", ctypes.c_int), ("window_extra", ctypes.c_int),
                ("instance", wt.HINSTANCE), ("icon", wt.HICON), ("cursor", wt.HANDLE),
                ("brush", wt.HBRUSH), ("menu", wt.LPCWSTR), ("name", wt.LPCWSTR)]


u.RegisterClassW.argtypes = [ctypes.POINTER(WindowClass)]
u.UnregisterClassW.argtypes = [wt.LPCWSTR, wt.HINSTANCE]
here = os.path.dirname(os.path.abspath(__file__))
# NIUMA_EXE: another build to measure, for when the default one is running and cannot be rebuilt.
EXE = os.environ.get("NIUMA_EXE") or os.path.join(here, "..", "..", "target", "release", "niuma.exe")
# DIP, from niuma/src/widget.rs and renderer.rs: margin around the view, view heights, width, and the top
# of the full-height view (the margin plus 64 of room for the card that floats above the window, ticket 26).
# The window is always 440 x 616 with the view's bottom edge at TOP + PANEL; a window region cuts away
# what the view does not use.
M, MINI, PANEL, W = 40, 168, 472, 360
TOP = M + 64
BOTTOM = TOP + PANEL
# Centre of the button that changes the view, in view coordinates (`buttons()`): 展开 in the mini view,
# 迷你悬窗 in the panel view. Press and release must both land on it.
BUTTON = {MINI: (298, 142), PANEL: (298, 446)}
CLOSE = (323, 19, 17)  # close icon x / y / size from the view top: dark, in the same place in both views
DUR, SAMPLE = 0.5, 0.9  # morph length; seconds of frames recorded per morph


def ease(p):  # power3.inOut as GSAP has it: the quartic
    p = np.clip(p, 0, 1)
    return np.where(p < .5, (2 * p) ** 4 / 2, 1 - (2 * (1 - p)) ** 4 / 2)


def with_position(text):
    """Keep both views on one on-screen bottom anchor; legacy settings can contain bare NaN."""
    if text is None or text.strip() in ("", "{}"):
        return '{"PanelLeft":700,"PanelTop":140,"MiniLeft":700,"MiniTop":444}'
    for key, v in (("PanelLeft", 700), ("PanelTop", 140), ("MiniLeft", 700), ("MiniTop", 444)):
        text, n = re.subn(rf'"{key}"\s*:\s*[^,}}]+', f'"{key}":{v}', text)
        if not n:
            text = re.sub(r"^\s*\{", f'{{"{key}":{v},', text, count=1)
    return text


assert with_position('{"PanelLeft":NaN,"PanelTop":NaN,"X":1}') == '{"MiniTop":444,"MiniLeft":700,"PanelLeft":700,"PanelTop":140,"X":1}'


def window_of(pid):
    found = []

    def each(h, _):
        owner = wt.DWORD()
        u.GetWindowThreadProcessId(h, ctypes.byref(owner))
        if owner.value == pid and u.IsWindowVisible(h):
            found.append(h)
        return True

    u.EnumWindows(ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)(each), 0)
    return found[0] if found else None


def view(hwnd, s):
    """Visible view height in DIP: the window region is the view plus its margins; no region = the whole window."""
    rgn = g.CreateRectRgn(0, 0, 0, 0)
    try:
        if u.GetWindowRgn(hwnd, rgn) in (0, 1):  # ERROR or NULLREGION: no region set
            return PANEL
        b = wt.RECT()
        g.GetRgnBox(rgn, ctypes.byref(b))
        return round((b.bottom - b.top) / s) - 2 * M
    finally:
        g.DeleteObject(rgn)


class Backdrop:
    """Opaque black window immediately below our widget, with a responsive owning thread."""

    def __init__(self, hwnd, rect):
        self.ready = threading.Event()
        self.stop = threading.Event()
        self.hwnd, self.error = None, None
        self.tid = None
        self.thread = threading.Thread(target=self.run, args=(hwnd, rect), daemon=True)
        self.thread.start()
        if not self.ready.wait(5):
            self.close()
            raise RuntimeError("backdrop thread did not start in 5 s")
        if self.error:
            self.close()
            raise self.error

    def run(self, widget, rect):
        self.tid = k.GetCurrentThreadId()
        name = f"NiuMaAcceptBackdrop{self.tid}"
        registered = False
        try:
            x, y, right, bottom = rect
            # SS_BLACKRECT uses the user's COLOR_WINDOWFRAME, which need not be black.
            wc = WindowClass(proc=ctypes.cast(u.DefWindowProcW, ctypes.c_void_p),
                             brush=g.GetStockObject(4), name=name)  # BLACK_BRUSH
            registered = bool(u.RegisterClassW(ctypes.byref(wc)))
            if not registered:
                raise ctypes.WinError()
            # WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, WS_POPUP.
            self.hwnd = u.CreateWindowExW(0x08000080, name, "NiuMa acceptance backdrop",
                                          0x80000000, x, y, right - x, bottom - y, None, None, None, None)
            if not self.hwnd:
                raise ctypes.WinError()
            if not u.SetWindowPos(self.hwnd, widget, x, y, right - x, bottom - y, 0x0050):
                raise ctypes.WinError()
            self.ready.set()
            msg = wt.MSG()
            result = 0
            while not self.stop.is_set() and (result := u.GetMessageW(ctypes.byref(msg), None, 0, 0)) > 0:
                u.TranslateMessage(ctypes.byref(msg))
                u.DispatchMessageW(ctypes.byref(msg))
            if result == -1:
                raise ctypes.WinError()
        except Exception as e:
            self.error = e
        finally:
            if self.hwnd:
                u.DestroyWindow(self.hwnd)
            if registered:
                u.UnregisterClassW(name, None)
            self.ready.set()

    def close(self):
        self.stop.set()
        if self.thread.is_alive() and self.tid is not None:
            u.PostThreadMessageW(self.tid, 0x0012, 0, 0)  # WM_QUIT; destroy on the owning thread.
            self.thread.join(5)
            if self.thread.is_alive():
                raise RuntimeError("backdrop thread did not stop in 5 s")

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()
        if self.error:
            raise self.error


class PMC(ctypes.Structure):  # PROCESS_MEMORY_COUNTERS_EX2
    _fields_ = [("cb", wt.DWORD), ("faults", wt.DWORD)] + [(n, ctypes.c_size_t) for n in (
        "peak_ws", "ws", "qppp", "qpp", "qpnp", "qnp", "pagefile", "peak_pagefile", "private", "private_ws", "shared")]


def memory(handle):
    """(private working set = Task Manager's Memory column, private bytes) in MB."""
    m = PMC(ctypes.sizeof(PMC))
    ctypes.windll.psapi.GetProcessMemoryInfo(ctypes.c_void_p(handle), ctypes.byref(m), m.cb)
    return m.private_ws / 2 ** 20, m.private / 2 ** 20


def cpu_ms(handle):
    t = [wt.FILETIME() for _ in range(4)]
    k.GetProcessTimes(ctypes.c_void_p(handle), *[ctypes.byref(x) for x in t])
    return sum((x.dwHighDateTime << 32 | x.dwLowDateTime) for x in t[2:]) / 1e4


def click(hwnd, s, h):
    x, y = BUTTON[h]
    lp = (int((TOP + PANEL - h + y) * s) << 16) | int((M + x) * s)
    u.PostMessageW(hwnd, 0x0201, 1, lp)  # WM_LBUTTONDOWN, MK_LBUTTON
    u.PostMessageW(hwnd, 0x0202, 0, lp)  # WM_LBUTTONUP


def cleartype(rect, s):
    """Colour-fringe pixels on the mini view's countdown and percent (13 px grey on light; the coloured chip
    is left out): 0 = grayscale AA. GDI reads the composed screen, so ClearType shows; PrintWindow would not."""
    top = rect[1] + (TOP + PANEL - MINI) * s
    fringe = 0
    for x0, y0, x1, y1 in ((120, 132, 244, 152), (280, 91, 340, 109)):
        box = (rect[0] + int((M + x0) * s), int(top + y0 * s),
               rect[0] + int((M + x1) * s), int(top + y1 * s))
        c = np.asarray(ImageGrab.grab(bbox=box, all_screens=True).convert("RGB")).astype(int)
        total = c.sum(axis=2)
        fringe += int(((c.max(axis=2) - c.min(axis=2) > 30) & (total > 60) & (total < 650)).sum())
    return fringe


class Camera:
    """DXGI desktop duplication of the window's monitor: every composed frame with its present time (QPC)."""

    def __init__(self, hwnd, rect):
        mon = u.MonitorFromWindow(hwnd, 2)
        self.cam = None
        for d in range(4):
            for o in range(8):
                try:
                    c = dxcam.create(device_idx=d, output_idx=o)
                except Exception:
                    break
                if (c._output.hmonitor or 0) == mon:
                    self.cam = c
                    break
            if self.cam:
                break
        assert self.cam, "the window's monitor is not among the DXGI outputs"
        dc = g.CreateDCW(None, self.cam._output.devicename, None, None)
        self.period = 1 / g.GetDeviceCaps(dc, 116)  # VREFRESH
        g.DeleteDC(dc)
        o = self.cam._output.desc.DesktopCoordinates
        self.region = (rect[0] - o.left, rect[1] - o.top, rect[2] - o.left, rect[3] - o.top)

    def grab(self, new=True):
        """(present time in s, frames composed since the last grab, frame), or None when no new frame is there."""
        f = self.cam.grab(region=self.region, new_frame_only=new)
        if f is None:
            return None
        dup = self.cam._duplicator
        if dup.accumulated_frames == 0:
            return None  # Pointer-only updates carry a mouse timestamp, not a desktop present time.
        return dup.latest_frame_ticks / dup.performance_frequency, dup.accumulated_frames, f

    def close(self):
        self.cam.release()


class Gdi:
    """BitBlt of the window rectangle from the screen: works with the display off, but has no present time."""

    def __init__(self, rect):
        w, h = rect[2] - rect[0], rect[3] - rect[1]
        self.rect, self.screen = rect, u.GetDC(None)
        self.dc = g.CreateCompatibleDC(self.screen)
        info = (ctypes.c_int32 * 10)(40, w, -h, 1 | 32 << 16)  # BITMAPINFOHEADER: top-down, 32 bpp
        bits = ctypes.c_void_p()
        self.bitmap = g.CreateDIBSection(self.screen, info, 0, ctypes.byref(bits), None, 0)
        self.previous = g.SelectObject(self.dc, self.bitmap)
        self.buf = np.ctypeslib.as_array(ctypes.cast(bits, ctypes.POINTER(ctypes.c_uint8)), shape=(h, w, 4))

    def grab(self):
        g.BitBlt(self.dc, 0, 0, self.buf.shape[1], self.buf.shape[0], self.screen, self.rect[0], self.rect[1], 0x00CC0020)
        g.GdiFlush()
        return self.buf[:, :, 2::-1].copy()

    def close(self):
        g.SelectObject(self.dc, self.previous)
        g.DeleteObject(self.bitmap)
        g.DeleteDC(self.dc)
        u.ReleaseDC(None, self.screen)


def why_no_frames():
    desk = u.OpenInputDesktop(0, False, 0x0100)
    if not desk:
        return "no DXGI frames in 3 s: the session is locked"
    u.CloseDesktop(desk)
    return "no DXGI frames in 3 s: the display is off or asleep (session not locked)"


def morph(hwnd, s, cam, gdi, start):
    """Click once and keep, for each frame of the next SAMPLE seconds, (t, composed, icon band, bottom strip)."""
    x0, x1 = int((M + CLOSE[0] - 2) * s), int((M + CLOSE[0] + CLOSE[2] + 2) * s)
    # The shadow rows from 1 to 6 DIP below the bottom edge, without the outermost 2 DIP.
    # The toggle stays above the bottom edge throughout the morph. Rows inside the edge are no use: the panel's
    # bottom content is clipped by the edge as the view shrinks, so it legitimately passes through them.
    rows = slice(int((BOTTOM + 1) * s), int((BOTTOM + 6) * s))
    cols = slice(int((M + 2) * s), int((M + W - 2) * s))
    frames = []
    if cam:
        deadline = time.perf_counter() + 0.1
        while time.perf_counter() < deadline and cam.grab():
            pass
    t0 = time.perf_counter()
    click(hwnd, s, start)
    while time.perf_counter() - t0 < SAMPLE:
        if cam:
            got = cam.grab()
            if not got:
                continue
            t, n, f = got[0] - t0, got[1], got[2]
        else:
            f = gdi.grab()
            t, n = time.perf_counter() - t0, 1  # shortcut: GDI has no present time, so the grab time; fit not gated
        frames.append((t, n, f[:, x0:x1].copy(), f[rows][:, cols].astype(np.int16)))
    time.sleep(0.3)
    return frames


def top_of_icon(band, s):
    """First dark row below 12 DIP of light widget surface (skip 3 anti-aliased rows).
    The opaque black backdrop cannot supply those light rows, unlike an arbitrary desktop.
    Luminance thresholds tolerate HDR mapping; no desktop pixels participate in this measurement."""
    lo = band.min(axis=(1, 2))
    need = int(12 * s)
    for r in np.nonzero(lo < 110)[0]:
        if r >= need + 3 and (lo[r - need - 3:r - 3] > 150).all():
            return int(r)
    return None


def regular(ts, period):
    """LastPresentTime is when the OS updated the desktop image; it jitters by about +-1 ms while scan-out is
    periodic. Put the frames on the constant-period grid that fits the stamps best (heights play no part)."""
    k = np.r_[0, np.cumsum(np.round(np.diff(ts) / period))]
    slope, origin = np.polyfit(k, ts, 1)
    return origin + slope * k


def analyse(name, start, to, frames, s, period, offset):
    hs, missing = [], 0
    for t, n, band, _ in frames:
        r = top_of_icon(band, s)
        if r is None:
            missing += 1
        else:
            hs.append((t, n, BOTTOM - (r / s - CLOSE[1]) + offset))
    strip = max((int(np.abs(b[3] - a[3]).max()) for a, b in zip(frames, frames[1:])), default=0)
    t = np.array([x[0] for x in hs])
    if period and len(t) > 2:
        t = regular(t, period)
    n = np.array([x[1] for x in hs])
    h = np.array([x[2] for x in hs])
    moving = (np.abs(h - start) > 1.5) & (np.abs(h - to) > 1.5)
    steps = np.diff(h) * np.sign(to - start)
    backstep = max(0.0, float(-steps.min())) if len(steps) else 0.0
    dev, delay = float("inf"), 0.0
    if moving.any():
        delays = np.arange(0, 0.3, 0.00001)
        curves = start + (to - start) * ease((t[moving][None, :] - delays[:, None]) / DUR)
        err = np.abs(curves - h[moving][None, :]).max(axis=1)
        dev, delay = float(err.min()), float(delays[err.argmin()])
    drops, unseen = 0, 0
    if period:
        # A refresh without a new widget frame: two consecutive captures further apart than the frames composed
        # between them explain, or a frame composed for something else while the widget kept its height.
        idx = np.nonzero(moving)[0]
        for a, b in zip(idx, idx[1:]):
            if b == a + 1:
                gap = round((t[b] - t[a]) / period)
                expected = abs((to - start) * (ease((t[b] - delay) / DUR) - ease((t[a] - delay) / DUR)))
                drops += max(0, gap - n[b]) + (gap == 1 and n[b] == 1 and h[b] == h[a] and expected * s > 1)
                unseen += max(0, int(n[b]) - 1)
    span = (t[moving][-1] - t[moving][0]) if moving.any() else 0
    end = h[-1] if len(h) else float("nan")
    print(f"  {name} {start}->{to}: frames {len(frames)}, moving {int(moving.sum())} over {span:.3f}s, icon lost {missing}, "
          f"bottom strip max step {strip}, worst back-step {backstep:.2f} DIP, fit dev {dev:.2f} DIP at delay {delay * 1000:.1f} ms, "
          f"dropped {drops if period else 'n/a'}, capture skipped {unseen if period else 'n/a'}, end {end:.1f}")
    return dict(strip=strip, backstep=backstep, dev=dev, drops=int(drops), unseen=unseen,
                missing=missing, end_ok=abs(end - to) < 1)


def measure(p, runs):
    hwnd = None
    for _ in range(100):
        hwnd = window_of(p.pid)
        if hwnd or p.poll() is not None:
            break
        time.sleep(0.1)
    if not hwnd:
        print(f"FAIL: no window from niuma.exe pid {p.pid}" + (f" (exited with {p.returncode})" if p.poll() is not None else ""))
        return 1
    s = u.GetDpiForWindow(hwnd) / 96
    r = wt.RECT()
    u.GetWindowRect(hwnd, ctypes.byref(r))
    rect = (r.left, r.top, r.right, r.bottom)
    with Backdrop(hwnd, rect), ExitStack() as cleanup:
        return measure_window(p, runs, hwnd, s, rect, cleanup)


def measure_window(p, runs, hwnd, s, rect, cleanup):
    handle = int(p._handle)
    time.sleep(15)
    fresh = memory(handle)
    print(f"pid {p.pid}, scale {s}, window {rect}, start view {view(hwnd, s)}")

    cam, why = None, ""
    try:
        cam = Camera(hwnd, rect)
        cleanup.callback(cam.close)
        t0 = time.perf_counter()
        while not cam.grab(False) and time.perf_counter() - t0 < 3:
            pass
        if time.perf_counter() - t0 >= 3:
            cam, why = None, why_no_frames()
    except Exception as e:  # duplication can be refused outright (secure desktop, remote session)
        cam, why = None, f"no DXGI duplication: {e}"
    if cam:
        print(f"DXGI duplication, refresh {1 / cam.period:.0f} Hz")
    else:
        print(f"{why}; GDI grabs instead: bottom strip and monotonic checked, curve fit and dropped frames not measured")

    gdi = None if cam else Gdi(rect)
    if gdi:
        cleanup.callback(gdi.close)
    fringe = cleartype(rect, s) if view(hwnd, s) == MINI else None
    x0, x1 = int((M + CLOSE[0] - 2) * s), int((M + CLOSE[0] + CLOSE[2] + 2) * s)
    results, offset = [], None
    for i in range(runs):
        start = view(hwnd, s)
        to = MINI if start == PANEL else PANEL
        if offset is None:  # calibrate the icon top -> view top constant on the resting window
            resting = cam.grab(False) if cam else None
            if cam and resting is None:
                print("no DXGI resting frame; switching to GDI")
                cam = None
                gdi = Gdi(rect)
                cleanup.callback(gdi.close)
            f = resting[2] if resting else gdi.grab()
            r0 = top_of_icon(f[:, x0:x1], s)
            if r0 is None:
                print("FAIL: close icon not found on the resting window")
                return 1
            offset = start - (BOTTOM - (r0 / s - CLOSE[1]))
        frames = morph(hwnd, s, cam, gdi, start)
        if cam and (not frames or frames[-1][0] < DUR):
            print("DXGI stopped before the morph settled; switching to GDI (display may have gone off)")
            cam = None
            gdi = Gdi(rect)
            cleanup.callback(gdi.close)
            start = view(hwnd, s)
            to = MINI if start == PANEL else PANEL
            r0 = top_of_icon(gdi.grab()[:, x0:x1], s)
            if r0 is None:
                print("FAIL: close icon not found after DXGI stopped")
                return 1
            offset = start - (BOTTOM - (r0 / s - CLOSE[1]))
            frames = morph(hwnd, s, None, gdi, start)
        if not frames:
            print(f"FAIL: no frames during morph {i + 1}: {why_no_frames()}")
            return 1
        res = analyse(f"#{i + 1}", start, to, frames, s, cam.period if cam else None, offset)
        res["view_ok"] = view(hwnd, s) == to
        results.append(res)
        if fringe is None and to == MINI:
            fringe = cleartype(rect, s)

    time.sleep(15)
    morphed = memory(handle)
    c0 = cpu_ms(handle)
    time.sleep(10)
    idle = cpu_ms(handle) - c0

    worst = lambda key: max(x[key] for x in results)
    ended = sum(x["view_ok"] and x["end_ok"] for x in results)
    checks = [
        ("view", ended == runs, f"{ended}/{runs} morphs ended in the other view"),
        ("bottom", worst("strip") <= 8, f"max frame-to-frame step {worst('strip')} (<= 8)"),
        ("monotonic", worst("backstep") <= 1 / s + 0.01 and worst("missing") == 0,
         f"worst back-step {worst('backstep'):.2f} DIP (<= 1 px), icon lost {worst('missing')}"),
        ("curve", worst("dev") <= 1.5 if cam else None, f"max dev {worst('dev'):.2f} DIP (<= 1.5)" if cam else "not measured"),
        ("frames", (False if worst("drops") else None if worst("unseen") else True) if cam else None,
         f"dropped {sum(x['drops'] for x in results)}, capture skipped {sum(x['unseen'] for x in results)}" if cam else "not measured"),
        ("cleartype", fringe is not None and fringe >= 20, f"{fringe} fringe pixels (>= 20; 0 = grayscale)"),
    ]
    word = {True: "pass", False: "FAIL", None: "SKIP"}
    print(" | ".join(f"{n} {word[ok]}: {d}" for n, ok, d in checks)
          + f" | memory private WS / private bytes: untouched {fresh[0]:.1f} / {fresh[1]:.1f} MB,"
          + f" after morphs {morphed[0]:.1f} / {morphed[1]:.1f} MB | idle CPU {idle:.0f} ms / 10 s ({idle / 100:.2f}% of one core)")
    oks = [ok for _, ok, _ in checks]
    return 1 if False in oks else 2 if None in oks else 0


def main():
    runs = int(sys.argv[1]) if len(sys.argv) > 1 else 6
    if runs < 1:
        print("measurement SKIP: morph count must be positive")
        return 2
    appdata = tempfile.mkdtemp(prefix="niuma-accept-")  # the app must never write the real settings file
    p = None
    try:
        real = os.path.join(os.environ.get("APPDATA", ""), "NiuMaEncourager", "settings.json")
        text = open(real, encoding="utf-8-sig").read() if os.path.isfile(real) else None
        os.makedirs(os.path.join(appdata, "NiuMaEncourager"))
        with open(os.path.join(appdata, "NiuMaEncourager", "settings.json"), "w", encoding="utf-8") as f:
            f.write(with_position(text))
        # NIUMA_INSTANCE keeps other running instances separate from this run.
        p = subprocess.Popen([EXE], env={**os.environ, "APPDATA": appdata, "NIUMA_INSTANCE": f".accept{os.getpid()}"})
        return measure(p, runs)
    except Exception as e:
        print(f"measurement SKIP: {e}")
        return 2
    finally:
        if p is not None:
            if p.poll() is None:
                p.terminate()
            p.wait()
        shutil.rmtree(appdata, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
