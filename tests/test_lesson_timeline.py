import json
from pathlib import Path
import unittest

from tools.lesson_timeline import Invalid, plan

SAMPLE = (Path(__file__).resolve().parents[1] / "examples/tutor-request.json").read_bytes()


class LessonTimeline(unittest.TestCase):
    def test_only_the_opening_changes(self):
        report = plan(SAMPLE)
        self.assertEqual(report["status"], "PREVIEW_ONLY")
        a, b = report["variants"]
        self.assertEqual(a["frames"], 450)
        self.assertEqual(a["tracks"]["scenes"][1:], b["tracks"]["scenes"][1:])
        first, second = [v["tracks"]["subtitles"] for v in (a, b)]
        self.assertNotEqual(first[0]["text"], second[0]["text"])
        self.assertEqual(first[1:], second[1:])
        self.assertEqual([(c["in"], c["out"]) for c in first],
                         [(0, 90), (90, 240), (240, 360), (360, 450)])
        self.assertEqual(a["tracks"]["voice"], [])

    def test_no_subtitles_keeps_the_script_and_variant(self):
        obj = json.loads(SAMPLE)
        for output in obj["outputs"]:
            output["subtitles"] = False
        a, b = [v["tracks"] for v in plan(json.dumps(obj).encode())["variants"]]
        self.assertEqual(a["subtitles"], [])
        self.assertEqual(b["subtitles"], [])
        self.assertNotEqual(a["scenes"][0]["text"], b["scenes"][0]["text"])
        self.assertEqual(a["scenes"][1]["text"], obj["brief"]["phrase"])
        self.assertEqual(a["scenes"][1:], b["scenes"][1:])

    def test_no_bypass_of_request_policy(self):
        for key in ["voice", "body", "face"]:
            obj = json.loads(SAMPLE)
            obj["consent"][key] = True
            with self.assertRaises(Invalid):
                plan(json.dumps(obj).encode())

    def test_gaps_fail_before_planning(self):
        obj = json.loads(SAMPLE)
        obj["brief"]["timing_sec"]["phrase"][0] += 1
        with self.assertRaises(Invalid):
            plan(json.dumps(obj).encode())
