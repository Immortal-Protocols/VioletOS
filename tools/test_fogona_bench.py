#!/usr/bin/env python3
"""Host unit tests for tools/fogona_bench.py (hardware safety, 120 Hz cadence, delta math)."""
from __future__ import annotations

import sys
from pathlib import Path
import unittest

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import fogona_bench as fb  # noqa: E402


class TestHardwareSafety(unittest.TestCase):
    def test_only_0x04100000_allowed(self) -> None:
        self.assertEqual(fb.assert_safe_location("0x04100000"), "0x04100000")
        self.assertEqual(fb.assert_safe_location("4100000"), "0x04100000")
        for bad in ("0x05100000", "0x01100000", "0x02100000", "", None):
            with self.assertRaises(ValueError):
                fb.assert_safe_location(bad)

    def test_fastboot_blocks_other_serials_and_flash(self) -> None:
        fb.assert_safe_fastboot_cmd(["fastboot", "-s", "ZL8326SLQF", "boot", "boot.img"])
        with self.assertRaises(ValueError):
            fb.assert_safe_fastboot_cmd(["fastboot", "-s", "ZL8326V44M", "boot", "boot.img"])
        for op in ("flash", "erase", "format", "oem", "flashing", "set_active"):
            with self.assertRaises(ValueError):
                fb.assert_safe_fastboot_cmd(["fastboot", "-s", "ZL8326SLQF", op, "boot_a", "boot.img"])

    def test_perf_bench_opt_in_build_flag(self) -> None:
        cmd_on = fb.build_fogona_cmd(Path("/repo"), Path("/out"), perf_bench=True)
        cmd_off = fb.build_fogona_cmd(Path("/repo"), Path("/out"), perf_bench=False)
        self.assertIn("--perf-bench", cmd_on)
        self.assertNotIn("--perf-bench", cmd_off)


class TestGestureCadenceAndScaling(unittest.TestCase):
    def test_120hz_drag_cadence_and_bounds(self) -> None:
        steps = fb.make_line_gesture_120hz(180, 650, 180, 220, duration_ms=500, hold_end_ms=100)
        self.assertEqual(steps[0], (0, 360, 1300, 1))
        # Move intervals must match 8333 us (120 Hz)
        self.assertTrue(all(dt == fb.HZ120_DT_US for dt, *_ in steps[1:-2]))
        # Hold interval then release down=0
        self.assertEqual(steps[-2], (100000, 360, 440, 1))
        self.assertEqual(steps[-1], (fb.HZ120_DT_US, 360, 440, 0))
        self.assertGreaterEqual(len(steps), 60)

    def test_cancelled_close_polyline(self) -> None:
        steps = fb.make_poly_gesture_120hz([(180, 796, 0), (180, 580, 167), (180, 790, 167)])
        self.assertEqual(steps[0][3], 1)
        self.assertEqual(steps[-1], (fb.HZ120_DT_US, 360, 1580, 0))
        min_y = min(py for _, _, py, d in steps if d == 1)
        self.assertEqual(min_y, 1160)


class TestPerfDeltaAndLogParsing(unittest.TestCase):
    def _sample_snap(self, cntvct: int, touch_to_flip_cnt: int = 0, touch_to_flip_sum: int = 0, hist: list[int] | None = None, core_win: int = 1000, core_busy: int = 100) -> dict:
        return {
            "cntvct_now": cntvct,
            "cntfrq": 19_200_000,
            "num_cores": 8,
            "tk_ticks": 100,
            "usb_polls": 200,
            "usb_ep0_err": 0,
            "touch_irqs": 10,
            "touch_ring_wr": 20,
            "touch_ok": 20,
            "touch_err": 0,
            "little_mhz": 1516,
            "big_mhz": 2016,
            "big_temp_mc": 35000,
            "little_temp_mc": 34000,
            "disp": {
                "flips_all": 50,
                "irqs_all": 50,
                "zc_flips": 0,
                "gpu_blits": 10,
                "beam_none": 0,
                "beam_late": 0,
                "beam_forced": 0,
                "scan": 2,
                "budget_frames": 25,
                "budget_over": 1,
                "budget_us_sum": 125_000,
                "clean_count": 25,
                "clean_us_sum": 50_000,
                "clean_us_max": 3200,
                "clean_hist": [0, 0, 5, 15, 5, 0, 0, 0],
                "gpu_blit_count": 10,
                "gpu_blit_us_sum": 15_000,
                "gpu_blit_us_max": 2200,
                "gpu_blit_hist": [0, 0, 0, 10, 0, 0, 0, 0],
                "cpu_copy_count": 15,
                "cpu_copy_us_sum": 15_000,
                "cpu_copy_us_max": 1800,
                "touch_to_commit_count": touch_to_flip_cnt,
                "touch_to_commit_us_sum": touch_to_flip_sum // 2,
                "touch_to_commit_us_max": 10000,
                "touch_to_commit_hist": [0, 0, 0, touch_to_flip_cnt, 0, 0, 0, 0],
                "touch_to_flip_count": touch_to_flip_cnt,
                "touch_to_flip_us_sum": touch_to_flip_sum,
                "touch_to_flip_us_max": 20000,
                "touch_to_flip_hist": hist or [0] * 8,
                "vsync_flip_count": touch_to_flip_cnt,
                "vsync_flip_us_sum": touch_to_flip_sum // 2,
                "vsync_flip_us_max": 12000,
            },
            "gpu": {
                "ops": 10,
                "blit_count": 10,
                "blit_us_sum": 12_000,
                "blit_us_max": 2000,
                "submit_count": 0,
                "wait_count": 10,
                "wait_us_sum": 10_000,
                "wait_us_max": 1900,
                "irq_count": 0,
                "yield_count": 200,
                "faults": 0,
            },
            "core_runs": [10] * 8,
            "core_window": [core_win] * 8,
            "core_busy": [core_busy] * 8,
        }

    def test_perf_delta_wrap_and_hist_percentiles(self) -> None:
        s0 = self._sample_snap(100_000, touch_to_flip_cnt=10, touch_to_flip_sum=0xFFFF_FE00, hist=[0, 0, 0, 0, 0, 0, 0, 0], core_win=1000, core_busy=100)
        s1 = self._sample_snap(19_300_000, touch_to_flip_cnt=30, touch_to_flip_sum=0x0003_D090 - 0x200, hist=[0, 0, 2, 10, 6, 2, 0, 0], core_win=2000, core_busy=350)
        d = fb.compute_perf_delta(s0, s1)
        self.assertAlmostEqual(d["duration_ms"], 1000.0, places=1)
        self.assertEqual(d["cpu"]["cores"][0]["busy_pct"], 25.0)
        t2f = d["display"]["touch_to_flip"]
        self.assertEqual(t2f["count"], 20)
        self.assertEqual(t2f["hist"]["p50_le_us"], 8000)
        self.assertEqual(t2f["hist"]["p95_le_us"], 33000)

    def test_motion_log_parser(self) -> None:
        lines = [
            "home: drag stages 40 frames, move/draw avg 1.20 max 2.40 ms, glaze avg 0.80 max 1.10 ms, show avg 4.50 max 8.90 ms",
            "close: movement 24 frames in 380 ms, first after 12 ms (waited for the app 0 ms), gap avg 16.5 max 17.8 ms, over 20 ms 0, draw avg 3.2 max 4.1 ms",
            "close: longest gap at frame 12 of 24, let go at 8 after 10 ms still (after it: over 20 ms 0, longest 17.2 ms), display held 0.0 ms, hand-over 1.2 ms, landed in its tile, which gave 2.1 %",
            "close: stages half avg 1.1 max 2.3 ms, clean 24x avg 0.9 ms, disp_ipc 24x avg 3.4 ms, compose 24x avg 2.1 ms, beam_wait 2x avg 4.2 ms",
        ]
        m = fb.parse_motion_metrics(lines)
        self.assertEqual(m["close"]["frames"], 24.0)
        self.assertTrue(m["close"]["landed_in_tile"])
        self.assertIn("home_drag_stages", m)
        self.assertIn("stages_line", m["close"])

    def test_diff_log_lines_circular_wrap_with_truncated_head(self) -> None:
        before = ["old line 1", "home: pull 1", "home: coast 2", "home: shown"]
        after = ["trunc line 1 tail", "home: coast 2", "home: shown", "home: drag 3"]
        self.assertEqual(fb.diff_log_lines(before, after), ["home: drag 3"])
        self.assertEqual(fb.diff_log_lines(before, before), [])


if __name__ == "__main__":
    unittest.main()
