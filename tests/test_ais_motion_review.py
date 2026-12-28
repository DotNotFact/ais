"""Small offline fixtures. No models, queue, reference media or network required."""
import contextlib
import io
import json
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
import ais_motion_review as m


def records(sha):
    rows = [{"id": name, "start": m.CUTS[i], "end": m.CUTS[i+1], "worst": m.CUTS[i],
             "lag": 0, "missing": 0, "blocks": 22.87, "drift": 0.05, "flags": []}
            for i, name in enumerate(m.SCENES)]
    return ({"previewSha256": sha, "status": "UNREVIEWED", "errors": []},
            {"status": "VISUAL_REVIEW", "scenes": rows, "frames": [[0]*4]*968,
             "previewSha256": sha, "referenceSha256": "b"*64, "fps": 30, "skip": 0})


class Evidence(unittest.TestCase):
    def setUp(self):
        self.sha = "a"*64
        self.review, self.metrics = records(self.sha)

    def validate(self):
        return m.validate(self.review, self.metrics, self.sha)[1]

    def test_clean_report_does_not_approve_release(self):
        self.assertEqual(self.validate(), "NEEDS_INDEPENDENT_REVIEW")

    def test_reject_stale_hashes(self):
        for doc in (self.review, self.metrics):
            doc["previewSha256"] = "c"*64
            with self.assertRaises(ValueError):
                self.validate()
            doc["previewSha256"] = self.sha
        with self.assertRaises(ValueError):
            m.validate(self.review, self.metrics, self.sha, "d"*64)

    def test_cut_and_frame_count(self):
        self.metrics["scenes"][4]["end"] += 1
        with self.assertRaises(ValueError):
            self.validate()
        self.metrics["scenes"][4]["end"] -= 1
        self.metrics["frames"].pop()
        with self.assertRaises(ValueError):
            self.validate()

    def test_technical_flags_cannot_hide(self):
        self.metrics["scenes"][4]["drift"] = .1086
        self.assertEqual(self.validate(), "REWORK")
        self.metrics["scenes"][4]["drift"] = .055
        self.metrics["scenes"][4]["regressions"] = ["контраст"]
        self.assertEqual(self.validate(), "REWORK")
        self.metrics["scenes"][4]["regressions"] = []
        self.metrics["status"] = "REWORK"
        self.assertEqual(self.validate(), "REWORK")

    def test_invalid_span_or_worst(self):
        self.metrics["scenes"][0]["worst"] = 75
        with self.assertRaises(ValueError):
            self.validate()
        self.metrics["scenes"][0]["worst"] = 74
        self.metrics["scenes"][0]["spans"] = [{"start": 60, "end": 99}]
        with self.assertRaises(ValueError):
            self.validate()

    def test_job_path_bound(self):
        with tempfile.TemporaryDirectory() as d:
            for topic, job in [("../../", "film-1"), ("AIS", "../film-1"), ("AIS", "film-hack")]:
                with self.assertRaises(ValueError):
                    m.job_path(Path(d), topic, job)
            self.assertFalse(list(Path(d).iterdir()))

    def test_escape_labels(self):
        self.review["status"] = "<img onerror=alert()>"
        findings, verdict = m.validate(self.review, self.metrics, self.sha)
        page = m.page(self.review, self.metrics, findings, verdict, True, "</pre><script>", True)
        self.assertNotIn("<img onerror", page)
        self.assertNotIn("</pre><script>", page)
        self.assertIn("data-f=\"840\"", page)

    @unittest.skipUnless(shutil.which("ffmpeg"), "ffmpeg required")
    def test_real_decode_and_negative_job(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d).resolve()
            p = root / "output" / "Videos" / "Тест AIS" / "film-123"
            (p / "comparison").mkdir(parents=True)
            clip = p / "preview.mp4"
            subprocess.run(["ffmpeg", "-v", "error", "-f", "lavfi", "-i",
                            "testsrc2=size=64x36:rate=30", "-frames:v", "968", "-c:v",
                            "mpeg4", str(clip)], check=True)
            review, metrics = records(m.digest(clip))
            (p / "review-status.json").write_text(json.dumps(review))
            (p / "comparison" / "metrics.json").write_text(json.dumps(metrics))
            with contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(m.run(root, "Тест AIS", "film-123"), 2)
            doc = next(p.glob("review-*/index.html"))
            self.assertIn("REWORK", doc.read_text("utf-8"))
            png = (doc.parent / "cuts.png").read_bytes()
            self.assertEqual(struct.unpack(">II", png[16:24]), (1156, 1742))
            self.assertEqual(m.digest(clip), review["previewSha256"])
            self.assertEqual(len(list(p.rglob("*.mp4"))), 1)


if __name__ == "__main__":
    unittest.main()
