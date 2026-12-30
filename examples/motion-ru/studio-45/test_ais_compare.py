"""Numerical tests for AIS motion reports. No media files are created."""
import unittest
import numpy as np
from ais_compare import flashes, measure, motion, peak, summarize
from ais_timing import WINDOWS


class MotionTest(unittest.TestCase):
    def test_signed_math_and_half_open_motion(self):
        frames = np.array([[255, 0], [0, 255], [0, 255], [1, 254]], dtype=np.uint8)
        mad, _, _ = measure(frames)
        self.assertEqual(mad, [0.0, 255.0, 0.0, 1.0])
        self.assertEqual(list(motion(mad, 1.0)), [[1, 2], [3, 4]])
        self.assertEqual(peak(mad, 0, len(mad))["to"], 1)

    def test_flash_and_dark_pulse(self):
        for pulse, direction in ((250, "light"), (0, "dark")):
            data = measure([[100], [pulse], [105]])
            events = list(flashes(*data, 5, 0.4))
            self.assertEqual(len(events), 1)
            self.assertEqual(events[0]["direction"], direction)
            self.assertEqual(events[0]["frame"], 1)

    def test_static_cut_fade_motion_and_sustained_light_are_not_single_flashes(self):
        for frames in ([[0],[0],[0]], [[0],[255],[255]], [[0],[128],[255]],
                       [[0],[100],[90]], [[0],[255],[255],[0]],
                       [[0,255],[255,0],[0,255]]):
            self.assertEqual(list(flashes(*measure(frames), 5, 0.4)), [])

    def test_overlap_includes_boundary_but_not_following_cut(self):
        frames = [[0]]*190 + [[100]] + [[255]]*(1350-191)
        report = summarize(frames, WINDOWS)
        self.assertEqual(report["overlaps"]["intro/net"]["peak"]["to"], 190)
        self.assertEqual(report["peak"]["to"], 191)
        self.assertEqual(report["active_transitions"], 2)

    def test_rejects_mismatched_or_short_inputs(self):
        with self.assertRaises(ValueError):
            measure([[0], [0, 0], [0]])
        with self.assertRaises(ValueError):
            summarize([[0], [0], [0]], WINDOWS)


if __name__ == "__main__":
    unittest.main()
