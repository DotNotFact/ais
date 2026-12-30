import unittest
import tempfile
from pathlib import Path

import compare

import numpy as np

from compare import measure, guard_versions, motion_spans, layer_tracks, H, W
from check_opening import inspect


class MotionTest(unittest.TestCase):
    def test_layer_separates_orbit_from_own_motion(self):
        def layer(matrix, parent=None):
            return dict(matrix=matrix,parent=parent,radius=0,alpha=1)
        rows = [dict(frame=0,motion=dict(fan=layer([0,2,-2,0,100,100]),
                                        card=layer([0,2,-2,0,80,140],"fan")))]
        g = dict(rows=rows,previewSha256="test")
        card = layer_tracks(g,"test",1)[0]["card"]
        self.assertEqual(card["screen"],[80,140,2,90])
        self.assertEqual(card["local"],[20,10,1,0])
        with self.assertRaises(ValueError):
            layer_tracks(g,"stale",1)
        rows[0]["frame"] = 1
        with self.assertRaises(ValueError):
            layer_tracks(g,"test",1)

    def test_motion_spans_locate_and_respect_cuts(self):
        x = np.zeros((60,3,4))
        x[0:9] = 100
        x[16:25,1,3] = 3
        x[27:36,0,2] = 1
        x[40:] = 100
        spans = motion_spans(x,9,40)
        self.assertEqual([(s["start"],s["end"],s["row"],s["column"]) for s in spans],
                         [(16,25,2,4),(27,36,1,3)])
        self.assertEqual(motion_spans(x,9,13),[])
        self.assertEqual(motion_spans(x,0,1)[0]["end"],1)

    def test_preflight_rejects_abrupt_light_even_when_reference_matches(self):
        x=self.x.copy()
        x[32]=185
        cuts=[dict(id="first",start=0,end=30),dict(id="second",start=30,end=60)]
        result=inspect(x,x.astype(np.uint8).tobytes(),cuts)
        self.assertIn("abrupt transition",result["scenes"][0]["flags"])
        self.assertEqual(result["status"],"REWORK")

    def test_preflight_is_not_release_evidence(self):
        raw=self.x.astype(np.uint8).tobytes()
        with self.assertRaises(ValueError):
            inspect(self.x,raw[:-1],self.scenes)
        result=inspect(self.x,raw,self.scenes)
        self.assertTrue(result["preflight"])
        self.assertNotIn("previewSha256",result)
        self.assertEqual(inspect(self.x,bytes(len(raw)),self.scenes)["status"],"REWORK")

    def setUp(self):
        self.x = np.zeros((60, H, W), dtype=np.float32)
        for f in range(10, 30):
            x = 4 * (f - 10)
            self.x[f, 22:54, x:x + 21] = 220
        self.scenes = [{"id": "test", "start": 0, "end": 60}]

    def test_identity_still_needs_visual_review(self):
        report = measure(self.x, self.x, self.scenes, 0)
        self.assertEqual(report["status"], "VISUAL_REVIEW")
        self.assertEqual(report["scenes"][0]["drift"], 0)

    def test_phase_shift(self):
        report = measure(self.x, np.roll(self.x, 12, axis=0), self.scenes, 0)
        self.assertEqual(report["scenes"][0]["lag"], 12)
        self.assertEqual(report["status"], "REWORK")

    def test_frozen_motion(self):
        report = measure(self.x, self.x * 0, self.scenes, 0)
        self.assertIn("пропуск", report["scenes"][0]["flags"])

    def test_geometry(self):
        report = measure(self.x, 255 - self.x, self.scenes, 0)
        self.assertIn("композиция", report["scenes"][0]["flags"])

    def test_wrong_duration(self):
        with self.assertRaises(ValueError):
            measure(self.x, self.x[1:], self.scenes, 0)

    def test_regression_below_absolute_limit_blocks_acceptance(self):
        before = measure(self.x, self.x, self.scenes, 0)
        now = measure(self.x, self.x, self.scenes, 0)
        now["scenes"][0]["lag"] = -3
        guard_versions(now, before)
        self.assertEqual(now["status"], "REWORK")
        self.assertEqual(now["scenes"][0]["regressions"], ["ритм"])

    def test_short_regression_hidden_by_scene_average(self):
        before = measure(self.x, self.x, self.scenes, 0)
        now = measure(self.x, self.x, self.scenes, 0)
        # A burst in the middle of an otherwise improved scene.
        for row in before["frames"]:
            row[3] = .04
        before["scenes"][0]["drift"] = .04
        for row in now["frames"][21:30]:
            row[3] = .2
        now["scenes"][0]["drift"] = .03
        guard_versions(now, before)
        self.assertEqual(now["status"], "REWORK")
        self.assertEqual(now["scenes"][0]["localRegression"],
                         dict(start=21, end=30, drift=.2, previous=.04))
        guard_versions(now, now)
        self.assertNotIn("localRegression", now["scenes"][0])

    def test_local_guard_respects_limit_and_margin(self):
        for old, new in [(.04, .055), (.06, .065), (.09, .08)]:
            with self.subTest(old=old, new=new):
                before = measure(self.x, self.x, self.scenes, 0)
                now = measure(self.x, self.x, self.scenes, 0)
                for report, drift in [(before, old), (now, new)]:
                    for row in report["frames"][-9:]:
                        row[3] = drift
                guard_versions(now, before)
                self.assertEqual(now["scenes"][0]["regressions"], [])

    def test_local_guard_never_combines_two_cuts(self):
        cuts = [dict(id="a", start=0, end=30), dict(id="b", start=30, end=60)]
        before = measure(self.x, self.x, cuts, 0)
        now = measure(self.x, self.x, cuts, 0)
        for row in now["frames"][26:34]:
            row[3] = .1
        guard_versions(now, before)
        self.assertEqual(now["status"], "VISUAL_REVIEW")

    def test_matching_version_and_different_cuts(self):
        before = measure(self.x, self.x, self.scenes, 0)
        now = measure(self.x, self.x, self.scenes, 0)
        guard_versions(now, before)
        self.assertEqual(now["scenes"][0]["regressions"], [])
        self.assertEqual(now["status"], "VISUAL_REVIEW")
        before["scenes"][0]["end"] -= 1
        with self.assertRaises(ValueError):
            guard_versions(now, before)

    def test_measure_preserves_unrounded_drift(self):
        film = np.roll(self.x, 3, axis=0)
        scene = measure(self.x, film, self.scenes, 0)["scenes"][0]
        a, b = compare.features(self.x)[2], compare.features(film)[2]
        expected = float(np.linalg.norm(a-b, axis=-1).mean(axis=(1, 2)).mean())
        self.assertNotEqual(expected, round(expected, 4))
        self.assertEqual(scene["driftRaw"], expected)
        self.assertEqual(scene["drift"], round(expected, 4))

    def test_exact_drift_catches_regression_hidden_by_rounding(self):
        before = measure(self.x, self.x, self.scenes, 0)
        now = measure(self.x, self.x, self.scenes, 0)
        for report, drift in [(before, .040001), (now, .045049)]:
            report["scenes"][0].update(drift=round(drift, 4), driftRaw=drift)
        guard_versions(now, before)
        self.assertEqual(now["status"], "REWORK")
        self.assertEqual(now["scenes"][0]["regressions"], ["направление"])

    def test_baseline_must_have_distinct_bytes(self):
        with tempfile.TemporaryDirectory() as tmp:
            files = [Path(tmp)/name for name in ("source", "preview", "old")]
            for path, data in zip(files, (b"source", b"preview", b"old")):
                path.write_bytes(data)
            hashes = compare.input_hashes(*files)
            self.assertEqual(len(set(hashes.values())), 3)
            for original in files[:2]:
                files[2].write_bytes(original.read_bytes())
                with self.assertRaises(ValueError):
                    compare.input_hashes(*files)

    def test_reports_require_matching_inputs(self):
        for key in ("referenceSha256", "directionSha256", "crop", "skip", "fps"):
            before = measure(self.x, self.x, self.scenes, 0)
            now = measure(self.x, self.x, self.scenes, 0)
            before[key] = "different"
            with self.subTest(key=key), self.assertRaises(ValueError):
                guard_versions(now, before)
