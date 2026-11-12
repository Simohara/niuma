"""Small regressions for the real-window probe; run with python tools/verify/test_accept_rs.py."""
import contextlib
import importlib.util
import io
from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import numpy as np

spec = importlib.util.spec_from_file_location("accept_rs", Path(__file__).with_name("accept-rs.py"))
a = importlib.util.module_from_spec(spec)
spec.loader.exec_module(a)


class AcceptanceTests(unittest.TestCase):
    def frames(self, start=168, to=472, scale=1.5, period=1 / 60):
        frames = []
        for t in np.arange(period, .9, period):
            height = start + (to - start) * a.ease((t - .03) / a.DUR)
            top = round((a.BOTTOM - height) * scale)
            icon = round((a.BOTTOM - height + a.CLOSE[1]) * scale)
            band = np.zeros((round(552 * scale), 8, 3), dtype=np.uint8)
            band[top:round(a.BOTTOM * scale)] = 245
            band[icon:icon + 4, 2:6] = 60
            frames.append((float(t), 1, band, np.zeros((3, 8, 3), dtype=np.int16)))
        return frames

    def analyse(self, frames, start=168, to=472, scale=1.5, period=1 / 60):
        with contextlib.redirect_stdout(io.StringIO()):
            return a.analyse("test", start, to, frames, scale, period, 0)

    def test_known_black_backdrop_and_both_directions(self):
        for scale in (1, 1.5, 2):
            for start, to in ((168, 472), (472, 168)):
                with self.subTest(scale=scale, start=start):
                    result = self.analyse(self.frames(start, to, scale), start, to, scale)
                    self.assertEqual(result["missing"], 0)
                    self.assertEqual(result["backstep"], 0)
                    self.assertLessEqual(result["dev"], 1.5)
                    self.assertEqual(result["drops"], 0)
                    self.assertTrue(result["end_ok"])

    def test_no_icon_or_no_motion_cannot_pass_curve(self):
        self.assertIsNone(a.top_of_icon(np.zeros((828, 8, 3), dtype=np.uint8), 1.5))
        result = self.analyse(self.frames(168, 168))
        self.assertEqual(result["dev"], float("inf"))
        self.assertFalse(result["end_ok"])

    def test_missing_present_and_unobserved_capture_are_distinct(self):
        frames = self.frames()
        del frames[15]
        self.assertEqual(self.analyse(frames)["drops"], 1)
        t, _, band, strip = frames[15]
        frames[15] = t, 2, band, strip
        result = self.analyse(frames)
        self.assertEqual(result["drops"], 0)
        self.assertEqual(result["unseen"], 1)

    def test_held_height_during_fast_motion_is_a_drop(self):
        frames = self.frames()
        t, n, _, strip = frames[15]
        frames[15] = t, n, frames[14][2], strip
        self.assertGreater(self.analyse(frames)["drops"], 0)
        self.assertGreater(self.analyse(frames)["dev"], 1.5)

    def test_quantized_slow_motion_at_high_refresh_is_not_a_drop(self):
        result = self.analyse(self.frames(period=1 / 240), period=1 / 240)
        self.assertEqual(result["drops"], 0)

    def test_pointer_only_update_is_not_a_present(self):
        camera = a.Camera.__new__(a.Camera)
        dup = SimpleNamespace(accumulated_frames=0, latest_frame_ticks=120, performance_frequency=60)
        camera.cam = SimpleNamespace(grab=lambda **_: np.zeros((1, 1, 3)), _duplicator=dup)
        camera.region = (0, 0, 1, 1)
        self.assertIsNone(camera.grab())
        dup.accumulated_frames = 1
        self.assertEqual(camera.grab()[:2], (2, 1))

    def test_no_incoming_frames_returns_instead_of_hanging(self):
        camera = SimpleNamespace(grab=lambda: None)
        with patch.object(a, "SAMPLE", .01), patch.object(a, "click"), patch.object(a.time, "sleep"):
            self.assertEqual(a.morph(None, 1.5, camera, None, 168), [])

    def test_backdrop_is_pumped_and_destroyed_even_on_failure(self):
        hwnd = None
        with self.assertRaisesRegex(RuntimeError, "injected"):
            with a.Backdrop(None, (900, 90, 1560, 918)) as backdrop:
                hwnd = backdrop.hwnd
                self.assertTrue(a.u.IsWindow(hwnd))
                self.assertFalse(a.u.IsHungAppWindow(hwnd))
                a.u.UpdateWindow(hwnd)
                a.ctypes.windll.dwmapi.DwmFlush()
                capture = a.Gdi((900, 90, 901, 91))
                try:
                    self.assertEqual(capture.grab()[0, 0].tolist(), [0, 0, 0])
                finally:
                    capture.close()
                raise RuntimeError("injected")
        self.assertFalse(a.u.IsWindow(hwnd))
        self.assertFalse(backdrop.thread.is_alive())


if __name__ == "__main__":
    unittest.main()
