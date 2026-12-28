"""Offline, disposable AiRoot fixtures. No engines, downloads or native AIS required."""
from pathlib import Path
from unittest.mock import patch
import contextlib
import io
import json
import shutil
import sys
import tempfile
import unittest

BASE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(BASE / "tools"))
import ais_modules as m


class Modules(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        home = Path(temp.name).resolve()
        source = home / "catalog"
        shutil.copytree(BASE / "examples" / "modules", source)
        self.catalog = source / "catalog.json"
        self.key = "ais-motion-brief"
        self.plugin = source / self.key / "plugin.json"
        self.root = home / "Папка AIS"
        self.root.mkdir()
        self.dest = self.root / "data" / "plugins" / self.key
        self.preview = io.StringIO()
        redirect = contextlib.redirect_stdout(self.preview)
        redirect.__enter__()
        self.addCleanup(redirect.__exit__, None, None, None)

    def args(self):
        return [str(self.catalog), "--install", self.key, "--root", str(self.root),
                "--confirm", m.digest(self.catalog.read_bytes())]

    def change(self, fn):
        data = json.loads(self.catalog.read_bytes())
        fn(data["modules"][0])
        self.catalog.write_text(json.dumps(data), encoding="utf-8")

    def rewrite_plugin(self, attrs):
        info = {**json.loads(self.plugin.read_bytes()), **attrs}
        raw = json.dumps(info).encode()
        self.plugin.write_bytes(raw)
        self.change(lambda e:e["files"].update({"plugin.json":{"bytes":len(raw),"sha256":m.digest(raw)}}))

    def test_preview_no_payload_or_write(self):
        with patch.object(m,"payload",side_effect=AssertionError):
            m.main([str(self.catalog)])
        for expected in [self.key, "MIT", "байт", str(self.catalog), m.digest(self.catalog.read_bytes())]:
            self.assertIn(expected, self.preview.getvalue())
        self.assertEqual(list(self.root.iterdir()), [])

    def test_install_original_template(self):
        m.main(self.args())
        self.assertEqual((self.dest / "plugin.json").read_bytes(), self.plugin.read_bytes())
        self.assertTrue((self.dest / "workflows").is_dir())
        self.assertIn("зрителе", (self.dest / "prompts/outline.md").read_text(encoding="utf-8"))
        self.assertEqual(list(self.root.iterdir()), [self.root / "data"])

    def test_requires_confirmation_and_catalogue_pin(self):
        args = self.args()
        for arg in (args[:-2],args[:-1]+["x"],args[:3]):
            with self.assertRaises(m.Invalid):
                m.main(arg)
        self.change(lambda entry:entry.update(license="MIT OR Apache-2.0"))
        with self.assertRaises(m.Invalid):
            m.main(args)
        self.assertEqual(list(self.root.iterdir()), [])

    def test_no_overwrite(self):
        m.main(self.args())
        original = (self.dest / "plugin.json").read_bytes()
        with patch.object(m,"payload",side_effect=AssertionError), self.assertRaises(m.Invalid):
            m.main(self.args())
        self.assertEqual(original, (self.dest / "plugin.json").read_bytes())

    def test_invalid_module_names(self):
        for name in ["..", "C:/AI", "/tmp", "a/b", "aux", "com1", "nul", "x.", "x ", "xx:ads"]:
            self.change(lambda item:item.update(id=name))
            with self.assertRaises(m.Invalid):
                m.main([str(self.catalog)])

    def test_invalid_file_paths(self):
        for path in ["../x.txt", "prompts/../x.md", "prompts/x.py", "workflows/a.json.exe",
                     "workflows/LPT1.json", "prompts/aux.txt", "prompts/a:b.txt", "data/secrets.txt"]:
            item = json.loads((BASE / "examples/modules/catalog.json").read_bytes())
            files = item["modules"][0]["files"]
            files[path] = files["plugin.json"]
            with self.assertRaises(m.Invalid):
                m.validate(item)

    def test_size_and_digest(self):
        original = self.plugin.read_bytes()
        for payload in [original[:-1],original + b"\n",original[:-1]+b"X"]:
            self.plugin.write_bytes(payload)
            with self.assertRaises(m.Invalid):
                m.main(self.args())
        self.assertFalse((self.root / "data").exists())

    def test_untrusted_manifest(self):
        original = self.plugin.read_bytes()
        for fields in [{"key":"other"},{"version":"3"},{"postScript":"x.py"},{"ttsScript":"x"},
                       {"engine":"tts"},{"prompt":"../outline.md"},{"workflow":"workflows/missing.json"}]:
            self.plugin.write_bytes(original)
            self.rewrite_plugin(fields)
            with self.assertRaises(m.Invalid):
                m.main(self.args())
        self.assertFalse((self.root / "data").exists())

    def test_duplicate_keys(self):
        with self.assertRaises(m.Invalid):
            m.parse_json(b'{"key":"a","key":"b"}')

    def test_local_link_guard(self):
        outside = self.root.parent / "outside"
        outside.mkdir()
        try:
            (self.root / "data").symlink_to(outside, target_is_directory=True)
        except OSError:
            self.skipTest("symlinks unavailable")
        with self.assertRaises(m.Invalid):
            m.main(self.args())
        self.assertEqual(list(outside.iterdir()), [])

    def test_no_local_source_link(self):
        outside = self.root.parent / "outside.json"
        self.plugin.rename(outside)
        try:
            self.plugin.symlink_to(outside)
        except OSError:
            self.skipTest("symlinks unavailable")
        with self.assertRaises(m.Invalid):
            m.main(self.args())

    def test_no_script_or_http_sources(self):
        for s in ["http://example.invalid/test.json", "file:///test.json", "https://user@host/test.json",
                  "https://example.invalid/modules.json?token=redacted", "//host/test.json"]:
            with self.assertRaises(m.Invalid):
                m.Source(s)
        with self.assertRaises(m.Invalid):
            m.NoRedirect().redirect_request(None,None,None,None,None,None)

    def test_https_preview_and_install_with_local_responses(self):
        # This reserved hostname is accepted solely by the fake opener below.
        base = "https://example.invalid/ais/"
        requested = []

        def request(target, timeout):
            self.assertEqual(timeout,30)
            self.assertTrue(target.startswith(base))
            requested.append(target)
            response = io.BytesIO((self.catalog.parent / target[len(base):]).read_bytes())
            response.status = 200
            response.geturl = lambda:target
            return response

        with patch.object(m.urllib.request, "build_opener") as fake:
            fake.return_value.open.side_effect = request
            m.main([base+"catalog.json"])
            self.assertEqual(requested,[base+"catalog.json"])
            m.main([base+"catalog.json", *self.args()[1:]])
            self.assertEqual(len(requested),4)
            self.assertTrue((self.dest / "plugin.json").is_file())

    def test_relative_root_refused(self):
        with self.assertRaises(m.Invalid):
            m.destination("relative",self.key)

    def test_bounded_download(self):
        with self.assertRaises(m.Invalid):
            m.bounded(io.BytesIO(b"abc"),2)


if __name__ == "__main__":
    unittest.main()
