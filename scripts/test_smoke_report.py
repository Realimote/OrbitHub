import unittest

from smoke_report import reports


class SmokeReport(unittest.TestCase):
    def test_last_attempt_and_session_boundaries(self):
        first, second = reports([
            "gpui-window: source=WinTap first_frame_us=42 hook_focus=1/1 consecutive=1 best=1",
            "gpui-window: summary hook_focus=1/2 consecutive=0 best=1",
            "gpui-window: summary hook_focus=0/1 consecutive=0 best=0",
        ])
        self.assertEqual(first["focus"]["attempts"], 2)
        self.assertEqual(first["focus"]["consecutive"], 0)
        self.assertEqual(second["focus"]["best"], 0)
        self.assertEqual(second["latency"], {})

    def test_build_boundaries_and_hook_only_latency(self):
        first, second = reports([
            "build=" + "a" * 64,
            "gpui-window: source=Tray first_frame_us=9999",
            "gpui-window: source=WinTap first_frame_us=20 hook_focus=1/1 consecutive=1 best=1",
            "gpui-window: source=WinSearch first_frame_us=10 hook_focus=2/2 consecutive=2 best=2",
            "gpui-window: return=skipped requested=false",
            "gpui-window: return=skipped requested=true",
            "gpui-window: return=delayed",
            "build=" + "b" * 64,
            "gpui-window: idle_rss_median_bytes=123",
            "gpui-window: summary hook_focus=0/0 consecutive=0 best=0",
        ])
        self.assertEqual(first["focus"]["best"], 2)
        self.assertEqual(first["latency"]["hook"], {"count": 2, "p50_us": 10, "p95_us": 20})
        self.assertEqual(first["latency"]["WinSearch"]["p95_us"], 10)
        self.assertEqual(first["latency"]["WinTap"]["p95_us"], 20)
        self.assertEqual(first["hook_frame_delta"], 0)
        self.assertEqual(first["returns"], {"skipped": 1, "requested_skipped": 1, "delayed": 1})
        self.assertEqual(second["build"], "b" * 64)
        self.assertEqual(second["idle_median_bytes"], [123])
        self.assertEqual(second["latency"], {})

    def test_missing_frames_and_restart_do_not_pool_incomplete_runs(self):
        before, after = reports([
            "build=" + "d" * 64,
            "gpui-window: startup takeover=Enabled",
            "gpui-window: source=WinTap first_frame_us=20",
            "gpui-window: id=2 source=WinSearch focused=true hook_focus=2/2 consecutive=2 best=2",
            "gpui-window: startup takeover=Disabled",
            "gpui-window: source=Tray first_frame_us=33",
            "gpui-window: summary hook_focus=0/0 consecutive=0 best=0 missing_frames=1",
        ])
        self.assertFalse(before["summary_seen"])
        self.assertEqual(before["build"], "d" * 64)
        self.assertEqual(before["hook_frame_delta"], 1)
        self.assertTrue(after["summary_seen"])
        self.assertIsNone(after["build"])
        self.assertEqual(after["hook_frame_delta"], 0)
        self.assertEqual(after["focus"]["missing_frames_all_sources"], 1)
        self.assertEqual(after["latency"], {})

    def test_native_presses_and_suppression_are_independent_of_focus(self):
        report, = reports([
            "gpui-window: native_win_presses=3 t_ms=50",
            "gpui-window: native_win_presses=1 t_ms=90",
            "gpui-window: suppressed=fullscreen source=WinSearch",
            "gpui-window: suppressed=policy source=AltSpace",
            "gpui-window: id=3 suppressed=policy_changed",
        ])
        self.assertEqual(report["routing"], {
            "native_win_presses": 4, "fullscreen": 1, "policy": 1, "policy_changed": 1,
        })
        self.assertEqual(report["focus"], {})
        self.assertIsNone(report["hook_frame_delta"])
        self.assertFalse(report["summary_seen"])

    def test_full_run_uses_all_frames_even_beyond_runtime_window(self):
        report, = reports([
            *(f"gpui-window: source=WinTap first_frame_us={n}" for n in range(1, 102)),
            "gpui-window: summary hook_focus=101/101 consecutive=101 best=101 missing_frames=0 hook_frames=100",
        ])
        self.assertEqual(report["latency"]["hook"], {"count": 101, "p50_us": 51, "p95_us": 96})
        self.assertEqual(report["hook_frame_delta"], 0)

    def test_different_sources_and_paint_are_separate(self):
        report, = reports([
            'search batch \x1b[3mbatch\x1b[0m="local" search_us=3 from_commit_us=120003',
            'search batch batch="files" search_us=7 from_commit_us=250007',
            'first visible file provider=Everything glass=true file_paint_us=259000',
            'first visible file provider=Listary glass=false file_paint_us=280000',
            'unrelated private path',
        ])
        self.assertNotIn("private", str(report))
        self.assertEqual({k: v["p95_us"] for k, v in report["latency"].items()}, {
            "local": 3, "files": 7, "Everything_paint_glass_true": 259000,
            "Listary_paint_glass_false": 280000,
        })
