import json
from pathlib import Path
import unittest

from tutor_pacing import Invalid, SPOKEN, review

RAW = Path(__file__).with_name("tutor-ad-45.json").read_bytes()


class TutorCut(unittest.TestCase):
    def test_exact_cuts_and_silent_practice_without_answer(self):
        plan = review(RAW)
        self.assertEqual(plan["status"], "PREVIEW_ONLY")
        self.assertEqual(plan["pacing"], "NEEDS_VOICE_TIMES")
        a, b = plan["variants"]
        self.assertNotEqual(a["tracks"]["beats"][0]["text"], b["tracks"]["beats"][0]["text"])
        self.assertEqual(a["tracks"]["beats"][1:], b["tracks"]["beats"][1:])
        for variant in (a, b):
            beats = variant["tracks"]["beats"]
            self.assertEqual([x["in"] for x in beats], [0, 210, 390, 570, 750, 840, 990, 1140])
            self.assertEqual([x["out"] for x in beats], [x["in"] for x in beats[1:]] + [1350])
            self.assertEqual(beats[5]["text"], "")
            self.assertTrue(all(c["out"] <= 840 or c["in"] >= 990
                                for c in variant["tracks"]["subtitles"]))

    def test_long_read_and_overrun_do_not_shift_next_cut(self):
        request = json.loads(RAW)
        request["brief"]["opening"]["A"] = "Прочитайте " * 10
        result = review(json.dumps(request).encode())
        self.assertEqual(result["pacing"], "REWORK")
        self.assertEqual(result["issues"][0]["beat"], "conflict")
        voice = {v: dict.fromkeys(SPOKEN, 40) for v in "AB"}
        self.assertEqual(review(RAW, voice)["pacing"], "TIMING_OK")
        voice["B"]["answer"] = 133
        result = review(RAW, voice)
        self.assertEqual(result["issues"], [{"variant": "B", "beat": "answer", "missing_frames": 1}])
        self.assertEqual(result["variants"][1]["tracks"]["beats"][-1]["in"], 1140)
        voice["B"]["repeat"] = 55
        with self.assertRaises(Invalid):
            review(RAW, voice)

    def test_never_stretch_a_short_order_or_override_consent(self):
        with self.assertRaises(Invalid):
            review((Path(__file__).resolve().parents[1] / "tutor-request.json").read_bytes())
        request = json.loads(RAW)
        request["consent"]["voice"] = True
        with self.assertRaises(Invalid):
            review(json.dumps(request).encode())

class TutorDirection(unittest.TestCase):
    def test_only_the_changed_hook_needs_rebuilding(self):
        a,b = [v["direction"] for v in review(RAW)["variants"]]
        self.assertEqual(a["layout"], b["layout"])
        different = [x["id"] for x,y in zip(a["shots"], b["shots"], strict=True)
                     if x["plan_hash"] != y["plan_hash"]]
        self.assertEqual(different, ["conflict"])
        self.assertEqual(len(a["shots"]), 8)
        self.assertIsNone(a["shots"][5]["exit"][3])
        self.assertEqual(a["shots"][6]["exit"][3], "Monday")

    def test_broken_camera_handoff_rejected(self):
        from tutor_shots import direct
        spec = json.loads(Path(__file__).with_name("tutor-shots.json").read_bytes())
        spec["shots"][2][1] = "desk"
        with self.assertRaisesRegex(ValueError, "move"):
            direct(review(RAW)["variants"][0]["tracks"]["beats"], spec)
