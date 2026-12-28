import contextlib
import io
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from tools import ais_eval as ev


class Checks(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        temp = tempfile.TemporaryDirectory(dir=Path.cwd())
        cls.addClassCleanup(temp.cleanup)
        cls.root = Path(temp.name) / "Проект с пробелами"
        cls.root.mkdir()

        def make(name, *args):
            target = cls.root / name
            subprocess.run(["ffmpeg", "-v", "error", "-nostdin", *args,
                            "-metadata", "title=private title", str(target)], check=True)
            return target

        cls.movie = make("private.mp4", "-f", "lavfi", "-i",
                         "testsrc2=size=160x90:rate=30:duration=32.266666",
                         "-f", "lavfi", "-i", "sine=frequency=1000:duration=32.266666:sample_rate=48000,volume=1.8",
                         "-vf", "scale=1920:1080:flags=neighbor", "-c:v", "libx264",
                         "-preset", "ultrafast", "-crf", "28", "-threads", "3", "-c:a", "aac")
        cls.video = make("short.mp4", "-f", "lavfi", "-i", "testsrc2=size=160x90:rate=25:duration=1")
        cls.voice = make("voice.wav", "-f", "lavfi", "-i", "sine=duration=1")
        cls.mute = make("mute.wav", "-f", "lavfi", "-i", "anullsrc=duration=1")

    def test_motion_decode_all(self):
        report = ev.evaluate("motion", self.movie)
        self.assertEqual(report["status"], "TECHNICAL_PASS", report)
        self.assertEqual(report["metrics"]["frames"], 968)
        self.assertEqual(report["metrics"]["cuts_checked"], 8)
        self.assertAlmostEqual(report["metrics"]["lufs"], -16, delta=1)
        self.assertNotIn("private", json.dumps(report))

    def test_bad_cut_each_position(self):
        # Movements inside every scene are valid. A single white frame at each
        # cut must independently break the acceptance gate.
        source = bytearray(ev.PIXELS * ev.FRAMES)
        for start, end in zip((0, *ev.CUTS), (*ev.CUTS, ev.FRAMES)):
            offset = ((start + end) // 2) * ev.PIXELS
            source[offset:offset + 200] = bytes([64]) * 200
        ev.inspect_cuts(source, {})
        for cut in ev.CUTS:
            with self.subTest(cut=cut):
                mutated = source.copy()
                offset = cut * ev.PIXELS
                mutated[offset:offset + ev.PIXELS] = bytes([255]) * ev.PIXELS
                with self.assertRaisesRegex(ev.CheckError, "scene"):
                    ev.inspect_cuts(mutated, {})

    def test_reject_motion_wrong_format_and_mute(self):
        self.assertEqual(ev.evaluate("motion", self.video)["reason"], "motion_format")
        self.assertEqual(ev.evaluate("voice", self.mute)["reason"], "silence")
        self.assertEqual(ev.evaluate("voice", self.video)["reason"], "missing_stream")
        self.assertEqual(ev.evaluate("video", self.voice)["reason"], "missing_stream")

    def test_normal_video_and_voice(self):
        self.assertEqual(ev.evaluate("video", self.video)["metrics"]["frames"], 25)
        self.assertEqual(ev.evaluate("voice", self.voice)["status"], "TECHNICAL_PASS")

    def test_explicit_root_and_no_linked_output(self):
        with self.assertRaises(ev.CheckError):
            ev.location(Path("."), True)
        with self.assertRaises(ev.CheckError):
            ev.location(self.root / "missing", True)
        with tempfile.TemporaryDirectory(dir=self.root) as tmp:
            root = Path(tmp)
            try:
                (root / "data").symlink_to(self.root, target_is_directory=True)
            except OSError:
                self.skipTest("symlinks unavailable")
            with self.assertRaises(ev.CheckError):
                ev.location(root, True)

    def test_local_summary_and_report_validation(self):
        with tempfile.TemporaryDirectory(dir=self.root) as tmp:
            storage = ev.location(Path(tmp), True)
            good = ev.evaluate("video", self.video)
            rid = ev.save(storage, good)
            self.assertEqual(ev.load(storage, rid), good)
            ev.save(storage, ev.evaluate("video", self.voice))
            (storage / ("a" * 32 + ".json")).write_text("{}", encoding="utf-8")
            result = ev.summary(storage)
            self.assertEqual(result["skipped"], 1)
            self.assertEqual(result["video"]["runs"], 2)
            self.assertEqual(result["video"]["technical_pass"], 1)
            self.assertEqual(result["video"]["median_pass"]["frames"], 25)
            with self.assertRaises(ev.CheckError):
                ev.load(storage, "../" + rid)

    def test_private_data_cannot_be_published(self):
        good = ev.evaluate("voice", self.voice)
        with patch.object(ev.subprocess, "run") as gh:
            for bad in [{**good, "prompt": "private text"},
                        {**good, "metrics": {**good["metrics"], "lufs": "secret"}},
                        {**good, "metrics": {**good["metrics"], "lufs": float("nan")}},
                        {**good, "kind": "private"}, {**good, "metrics": {}}]:
                with self.assertRaises(ev.CheckError):
                    ev.publish(bad, "3", True)
            for args in [("3", False), ("0", True), ("--help", True)]:
                with self.assertRaises(ev.CheckError):
                    ev.publish(good, *args)
            gh.assert_not_called()
            ev.publish(good, "3", True)
            gh.assert_called_once()
            command = gh.call_args.args[0]
            self.assertEqual(command[:7], ["gh", "issue", "comment", "3", "--repo", "DotNotFact/ais", "--body"])
            self.assertNotIn("voice.wav", command[-1])

    def test_cli_no_implicit_publish(self):
        with tempfile.TemporaryDirectory(dir=self.root) as tmp, patch.object(ev, "publish") as publish:
            output = io.StringIO()
            with contextlib.redirect_stdout(output):
                self.assertEqual(ev.main(["--root", tmp, "run", "voice", str(self.voice)]), 0)
            publish.assert_not_called()
            run = json.loads(output.getvalue())
            self.assertTrue((Path(tmp) / "data" / "evals" / (run["run_id"] + ".json")).is_file())

    def test_scan_finished_ais_preview_once(self):
        import hashlib
        import shutil
        with tempfile.TemporaryDirectory(dir=self.root) as tmp:
            root = Path(tmp)
            topic = root / "output" / "Videos" / "Ролик"
            job = topic / "film-123"
            job.mkdir(parents=True)
            preview = job / "preview.mp4"
            shutil.copyfile(self.movie, preview)
            marker = {"status": "UNREVIEWED", "errors": [],
                      "previewSha256": hashlib.sha256(preview.read_bytes()).hexdigest()}
            (job / "review-status.json").write_text(json.dumps(marker))
            (root / "data" / "queue").mkdir(parents=True)
            queue = root / "data" / "queue" / "queue.json"
            queue.write_bytes(b"untouched")
            with patch.object(ev, "publish") as publish:
                first = ev.scan(root)
                self.assertEqual(first[0]["status"], "TECHNICAL_PASS", first)
                shutil.copytree(job, topic / "film-124")
                with patch.object(ev, "evaluate") as repeated:
                    second = ev.scan(root)
                    repeated.assert_not_called()
                self.assertEqual([r["state"] for r in second], ["duplicate", "duplicate"])
                self.assertEqual(ev.summary(ev.location(root))["motion"]["runs"], 1)
                publish.assert_not_called()
            self.assertEqual(queue.read_bytes(), b"untouched")

    def test_scan_incomplete_or_changed_marker(self):
        import hashlib
        with tempfile.TemporaryDirectory(dir=self.root) as tmp:
            root = Path(tmp)
            job = root / "output" / "Videos" / "Demo" / "film-1"
            job.mkdir(parents=True)
            preview = job / "preview.mp4"
            preview.write_bytes(b"partial")
            digest = hashlib.sha256(preview.read_bytes()).hexdigest()
            marker = job / "review-status.json"
            with patch.object(ev, "evaluate") as called:
                self.assertEqual(ev.scan(root)[0]["reason"], "not_ready")
                for status, value, errors in (("WRITING", digest, []), ("UNREVIEWED", "0"*64, []),
                                               ("UNREVIEWED", digest, ["failed"])):
                    marker.write_text(json.dumps(dict(status=status, previewSha256=value, errors=errors)))
                    self.assertEqual(ev.scan(root)[0]["state"], "skipped")
                called.assert_not_called()
            marker.write_text(json.dumps(dict(status="UNREVIEWED", previewSha256=digest, errors=[])))

            def change(kind, path):
                path.write_bytes(b"new")
                return {"schema": 1, "kind": kind, "status": "REWORK", "metrics": {}, "reason": "scene"}

            with patch.object(ev, "evaluate", side_effect=change):
                self.assertEqual(ev.scan(root)[0]["reason"], "digest_mismatch")
            self.assertEqual(list(ev.location(root).iterdir()), [])

    def test_scan_only_explicit_video_and_voice(self):
        import hashlib
        import shutil
        with tempfile.TemporaryDirectory(dir=self.root) as tmp:
            root = Path(tmp)
            audio = root / "output" / "Audio" / "Автор"
            video = root / "output" / "Videos" / "Автор"
            audio.mkdir(parents=True)
            video.mkdir(parents=True)
            shutil.copyfile(self.voice, audio / "music.wav")
            shutil.copyfile(self.voice, audio / "voice.wav")
            shutil.copyfile(self.video, video / "video.mp4")
            self.assertEqual(ev.scan(root), [])
            voice = (audio / "voice.wav", hashlib.sha256(self.voice.read_bytes()).hexdigest())
            clip = ((video / "video.mp4").relative_to(root), hashlib.sha256(self.video.read_bytes()).hexdigest())
            result = ev.scan(root, [clip], [voice])
            self.assertEqual([r["status"] for r in result], ["TECHNICAL_PASS"] * 2)
            self.assertEqual(ev.scan(root, [clip], [voice])[0]["state"], "duplicate")
            self.assertEqual(ev.scan(root, [], [(self.voice, voice[1])])[0]["reason"], "outside_root")
            self.assertEqual(ev.scan(root, [], [(voice[0], "1"*64)])[0]["reason"], "digest_mismatch")
            self.assertEqual(ev.summary(ev.location(root))["voice"]["runs"], 1)

    def test_scan_rejects_linked_topic(self):
        with tempfile.TemporaryDirectory(dir=self.root) as tmp:
            root = Path(tmp)
            videos = root / "output" / "Videos"
            videos.mkdir(parents=True)
            try:
                (videos / "linked").symlink_to(self.root, target_is_directory=True)
            except OSError:
                self.skipTest("symlinks unavailable")
            self.assertEqual(ev.scan(root)[0]["reason"], "linked_result")
