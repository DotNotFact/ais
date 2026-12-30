"""Small timing regressions. Use python -B ais_timing.py for the MP4 check."""
import unittest
from ais_timing import HERE, audit, source_windows

# Synthetic probe metadata; the label only pins the report's video field.
VIDEO = "fixture.mp4"


class Timing(unittest.TestCase):
    def setUp(self):
        self.source = (HERE / "master.cjs").read_text(encoding="utf-8")
        self.data = dict(streams=[dict(time_base="1/15360", avg_frame_rate="30/1",
                                       duration_ts=691200, nb_frames="1350")],
                         frames=[dict(pts=i * 512, duration=512) for i in range(1350)])

    def test_strict_boundaries_and_last_frame(self):
        result = audit(self.source, self.data, VIDEO, trace=True)
        self.assertEqual(result["video"], VIDEO)
        self.assertEqual([x["frames"] for x in result["overlaps"].values()], [30, 47, 24, 60, 17, 26])
        trace = result["trace"]
        self.assertEqual(trace[159]["layers"], ["intro"])
        self.assertEqual(trace[160]["layers"], ["intro", "net"])
        self.assertNotIn("scene", trace[450]["layers"])
        self.assertIn("scene", trace[451]["layers"])
        self.assertEqual(trace[950]["layers"], ["editor", "glow", "tree"])
        self.assertEqual(trace[-1]["pts"], 690688)

    def test_interior_drift_or_missing_timestamp(self):
        for value in (None, 511 * 512, 512 * 512 + 1):
            self.data["frames"][512]["pts"] = value
            with self.assertRaisesRegex(ValueError, "frame 512"):
                audit(self.source, self.data, VIDEO)

    def test_final_duration_and_truncation(self):
        self.data["frames"][-1]["duration"] = 511
        with self.assertRaisesRegex(ValueError, "frame 1349"):
            audit(self.source, self.data, VIDEO)
        self.data["frames"].pop()
        with self.assertRaisesRegex(ValueError, "1350"):
            audit(self.source, self.data, VIDEO)

    def test_full_dispatch_required(self):
        for old, new in (("tree(b-28", "tree(b-80"),
                         ("c.reset();", "return; c.reset();"),
                         ("ease(b,51.25,54.1)", "ease(b,51.25,55.1)"),
                         ("ease(b,59,62.66)", "ease(b,58,62.66)"),
                         ("-W*ease(b,62.66,64)", "0"),
                         ("editor(b)\n if", "editor(b);return;\n if"),
                         ("b<10.1", "b<10.1001")):
            with self.subTest(change=new):
                changed = self.source.replace(old, new)
                self.assertNotEqual(changed, self.source)
                with self.assertRaisesRegex(ValueError, "master: draw"):
                    source_windows(changed)

    def test_dispatch_whitespace_and_tree_variant(self):
        expected = source_windows(self.source)
        spaced = self.source.replace("tree(b-28", "tree ( b - 28 ")
        self.assertEqual(source_windows(spaced), expected)
        alternate = HERE / "master-tree.cjs"
        if alternate.exists():
            self.assertEqual(source_windows(alternate.read_text(encoding="utf-8")), expected)

    def test_edit_changes(self):
        for old, new in (("b>24&&", "b>24.1&&"), ("b<10.1", "b<9"),
                         ("f<1350", "f<1349"), ("t/.625", "t/.62")):
            with self.assertRaisesRegex(ValueError, "master"):
                source_windows(self.source.replace(old, new))


if __name__ == "__main__":
    unittest.main()
