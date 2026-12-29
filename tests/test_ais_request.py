import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from tools import ais_request as req

ROOT = Path(__file__).resolve().parents[1]
SAMPLE = (ROOT / "examples/tutor-request.json").read_bytes()


class RequestPreview(unittest.TestCase):
    def test_cli_is_read_only(self):
        with tempfile.TemporaryDirectory() as work:
            for data, code in [(SAMPLE, 0), (b'{"schema_version":2}', 2)]:
                run = subprocess.run([sys.executable, "-B", ROOT / "tools/ais_request.py"],
                                     cwd=work, input=data, capture_output=True, timeout=10)
                self.assertEqual(run.returncode, code, run.stderr)
                if code:
                    self.assertIn(b"schema_version", run.stderr)
                    self.assertFalse(run.stdout)
                else:
                    report = json.loads(run.stdout)
                    self.assertEqual(report["request"], json.loads(SAMPLE))
                    self.assertFalse(report["payment_authorized"])
                    self.assertEqual(report["status"], "PREVIEW_ONLY")
                self.assertEqual(list(Path(work).iterdir()), [])

    def test_rejects_invalid_input(self):
        for data in [b'\xff', b'[]', b'{"a":1,"a":2}', b'{"x":NaN}',
                     b'[' * 2000 + b']' * 2000, b' ' * req.MAX_BYTES + SAMPLE]:
            with self.subTest(data=data[:16]), self.assertRaises(req.Invalid):
                req.preview(data)

    def test_field_errors(self):
        for path, value in [
            ("schema_version", True), ("schema_version", 2), ("nickname", "  "),
            ("nickname", "alias\u202e"), ("request_id", "../target"),
            ("brief.goal", "C:\\temp\\secret"), ("brief.music", "file:///x"),
            ("brief.phrase", "<script>alert(1)</script>"), ("brief.goal", "cmd.exe /c echo"),
            ("brief.narration", "python job.py"), ("brief.extra", "ignored"),
            ("brief.languages", []), ("brief.timing_sec.phrase", [2, 8]),
            ("brief.timing_sec.opening", [False, 3]), ("outputs.0.variant", "B"),
            ("outputs.1.duration_sec", 16), ("outputs.1.resolution", "960x540"),
            ("outputs.1.subtitles", 1), ("consent.voice", True), ("assets", ["image.png"]),
            ("limits.max_gpu_minutes", 11), ("limits.max_variants", 1),
            ("limits.allow_paid", True), ("mode", "presenter"),
        ]:
            with self.subTest(path=path, value=value):
                obj = json.loads(SAMPLE)
                item = obj
                *parents, field = path.split(".")
                for key in parents:
                    item = item[int(key) if key.isdigit() else key]
                item[field] = value
                with self.assertRaises(req.Invalid):
                    req.preview(json.dumps(obj).encode())

    def test_defaults_and_missing_opening(self):
        obj = json.loads(SAMPLE)
        del obj["limits"]["allow_paid"]
        self.assertFalse(req.preview(json.dumps(obj).encode())["request"]["limits"]["allow_paid"])
        del obj["brief"]["opening"]["B"]
        with self.assertRaisesRegex(req.Invalid, "brief.opening"):
            req.preview(json.dumps(obj).encode())

    def test_missing_fields_and_wrong_types(self):
        for section in ("brief", "consent", "limits", "outputs"):
            sample = json.loads(SAMPLE)
            row = sample[section][0] if section == "outputs" else sample[section]
            for key in row:
                for replacement in (None, {}, []):
                    with self.subTest(section=section, key=key, replacement=replacement):
                        obj = json.loads(SAMPLE)
                        target = obj[section][0] if section == "outputs" else obj[section]
                        if replacement is None:
                            if key == "allow_paid":
                                continue
                            del target[key]
                        else:
                            target[key] = replacement
                        with self.assertRaises(req.Invalid):
                            req.preview(json.dumps(obj).encode())

    def test_duplicate_nested_field_and_large_input(self):
        for raw in (SAMPLE.replace(b'"face": false', b'"face": true, "face": false'),
                    SAMPLE.replace(b'"schema_version": 1', b'"schema_version": ' + b'9' * 5000)):
            self.assertNotEqual(raw, SAMPLE)
            with self.assertRaises(req.Invalid):
                req.preview(raw)
