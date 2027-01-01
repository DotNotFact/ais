"""Read-only inventory and portable release acceptance, offline fixtures."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
from types import SimpleNamespace
import stat
from zipfile import ZipFile

if __package__:
    from . import package_portable as packaging
    from . import portable_audit as audit
else:
    import package_portable as packaging
    import portable_audit as audit


class PortableAudit(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(dir=Path(__file__).parent)
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name) / "Студия 01"
        self.root.mkdir()
        self.manifest = self.root.parent / "release.json"

    def put(self, name, data=b"x"):
        file = self.root / name
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_bytes(data)
        return file

    def audit(self, *args, status=0):
        proc = subprocess.run(
            [sys.executable, "-B", str(Path(__file__).with_name("portable_audit.py")), *args],
            capture_output=True, timeout=15, check=False,
        )
        self.assertEqual(proc.returncode, status, proc.stderr + proc.stdout)
        return json.loads(proc.stdout)

    def test_inventory(self):
        destination = self.root.parent / "destination"
        destination.mkdir()
        self.put("ComfyUI/models/a.safetensors", b"first")
        self.put("models/b.gguf", b"first")
        self.put("models/c.onnx", b"other")
        self.put("ComfyUI/app.exe")
        self.put("data/projects.json")
        self.put("profiles/personal.gguf", b"first")
        self.put("output/a.png")
        self.put("output/draft.gguf", b"first")
        self.put("cache/a.ckpt")
        self.put("models/odd.bin", b"first")

        def snapshot():
            return {p: (p.stat().st_mtime_ns, p.read_bytes() if p.is_file() else None)
                    for p in self.root.parent.rglob("*")}

        before = snapshot()
        plan = self.audit("inventory", self.root, "--destination", destination)
        self.assertGreater(plan["destination_free_bytes"], 0)
        self.audit("inventory", self.root, "--destination", self.root / "missing", status=2)
        self.assertEqual(snapshot(), before)
        self.assertGreater(plan["free_bytes"], 0)
        self.assertEqual(plan["bytes"], dict(weights=15, engines=1, personal=6,
                                             output=6, temporary=1, unknown=5))
        self.assertEqual(plan["unknown"], ["models/odd.bin"])
        self.assertEqual(plan["errors"], [])
        self.assertEqual(plan["links"], [])
        self.assertEqual(plan["hardlinks"], [])
        self.assertEqual(len(plan["duplicates"]), 1)
        duplicate = plan["duplicates"][0]
        self.assertEqual(duplicate["bytes"], 5)
        self.assertEqual(duplicate["sha256"], hashlib.sha256(b"first").hexdigest())
        self.assertCountEqual(duplicate["paths"], ["ComfyUI/models/a.safetensors", "models/b.gguf"])
        self.assertCountEqual(plan["external_weights"], [
            dict(path="ComfyUI/models/a.safetensors", bytes=5),
            dict(path="models/b.gguf", bytes=5),
            dict(path="models/c.onnx", bytes=5),
        ])

    def test_hardlink_identity(self):
        st = SimpleNamespace(st_ino=8, st_dev=1, st_size=12)
        report = {}
        with patch.object(audit, "files", return_value=[("a.gguf", st), ("b.gguf", st)]):
            audit.inventory(self.root, report)
        self.assertEqual(report["hardlinks"], [["a.gguf", "b.gguf"]])
        self.assertEqual(report["duplicates"], [])
        self.assertEqual(report["external_weights"], [dict(path="a.gguf", bytes=12)])

    def test_inventory_keeps_weight_path_when_other_alias_is_seen_first(self):
        alias = self.put("legacy.bin", b"copy")
        duplicate = self.put("models/b.gguf", b"copy")
        weight = duplicate.with_name("a.gguf")
        weight_alias = duplicate.with_name("linked.gguf")
        try:
            os.link(alias, weight)
            os.link(weight, weight_alias)
        except OSError as error:
            self.skipTest(f"hard link creation unavailable: {error.strerror}")

        plan = self.audit("inventory", self.root)
        self.assertEqual(plan["bytes"], dict(unknown=4, weights=12))
        self.assertEqual(plan["unknown"], ["legacy.bin"])
        self.assertEqual(plan["hardlinks"], [["legacy.bin", "models/a.gguf"],
                                             ["legacy.bin", "models/linked.gguf"]])
        self.assertEqual(plan["external_weights"], [dict(path="models/a.gguf", bytes=4),
                                                     dict(path="models/b.gguf", bytes=4)])
        self.assertEqual(plan["duplicates"], [dict(sha256=hashlib.sha256(b"copy").hexdigest(),
                                                bytes=4, paths=["models/a.gguf", "models/b.gguf"])])

    def test_reparse_attribute_ignored_before_descent(self):
        self.put("loop/hidden.gguf")
        real = Path.lstat

        def fake(path):
            if path.name == "loop":
                return SimpleNamespace(st_mode=stat.S_IFDIR,
                                       st_file_attributes=stat.FILE_ATTRIBUTE_REPARSE_POINT)
            if path.name == "hidden.gguf":
                self.fail("followed a junction")
            return real(path)

        report = dict(links=[], errors=[])
        with patch.object(Path, "lstat", fake):
            audit.inventory(self.root, report)
        self.assertEqual(report["links"], ["loop"])
        self.assertEqual(report["external_weights"], [])

    def test_junction_or_symlink(self):
        loop = self.root / "loop"
        if os.name == "nt":
            created = subprocess.run(
                ["pwsh", "-NoProfile", "-Command",
                 "New-Item -ItemType Junction -Path $env:AIS_TEST_LOOP -Target $env:AIS_TEST_BASE -ErrorAction Stop"],
                env=dict(os.environ, AIS_TEST_LOOP=str(loop), AIS_TEST_BASE=str(self.root)),
                capture_output=True, timeout=15, check=False,
            )
            if created.returncode:
                self.skipTest("junction creation unavailable")
        else:
            loop.symlink_to(self.root, target_is_directory=True)
        try:
            self.assertEqual(self.audit("inventory", self.root)["links"], ["loop"])
            self.audit("inventory", loop, status=2)
            self.audit("inventory", loop / "loop", status=2)
            self.audit("inventory", self.root, "--destination", loop, status=2)
        finally:
            if os.name == "nt":
                loop.rmdir()
            else:
                loop.unlink()

    def package(self):
        self.put("ais.exe")
        for name, reference in audit.LICENSES.items():
            self.put(name, reference.read_bytes())
        self.put("portable.txt", b"")
        self.put("settings.json", b'{"Models":"./models"}')
        self.pin()

    def pin(self):
        hashes = {p.relative_to(self.root).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest()
                  for p in self.root.rglob("*") if p.is_file()}
        self.manifest.write_text(json.dumps(hashes), encoding="utf8")

    def release(self, status=1):
        return self.audit("release", self.root, self.manifest, status=status)["errors"]

    def test_pinned_license_must_match_source(self):
        self.package()
        self.put("OFL.txt", b"unrelated license")
        self.pin()
        self.assertIn("license", {e["code"] for e in self.release()})

    def test_changed_after_enumeration(self):
        model = self.put("a.gguf", b"first")
        metadata = model.lstat()
        model.write_bytes(b"second")
        with self.assertRaisesRegex(ValueError, "changed"):
            audit.read_file(model, metadata)

    def test_release(self):
        self.package()
        self.assertEqual(self.release(0), [])
        self.put("ais.exe", b"changed")
        self.put("private/family.jpg")
        (self.root / "cache").mkdir()
        self.put("unknown.dll")
        self.put("README.md")
        errors = self.release()
        for code in ("digest", "forbidden", "extra"):
            self.assertIn(code, {e["code"] for e in errors})
        self.pin()
        self.release(2)

    def test_missing_license_and_manifest_traversal(self):
        self.put("ais.exe")
        self.pin()
        self.assertIn("missing", {e["code"] for e in self.release()})
        self.manifest.write_text(json.dumps({"../other": "0"*64}), encoding="utf8")
        self.release(2)

    def test_reject_unsafe_settings_even_if_pinned(self):
        self.package()
        for value in (r'{"path":"D:\\Personal"}', '{"x":["/home/admin"]}',
                      '{"x":"../private"}', '{"api_key":"do-not-echo"}',
                      '{"x":"x","x":"y"}', '{'):
            with self.subTest(value=value):
                self.put("settings.json", value.encode())
                self.pin()
                errors = self.release()
                self.assertIn("config", {e["code"] for e in errors})
                self.assertNotIn("do-not-echo", str(errors))

    def test_build_verified_zip_from_explicit_inputs(self):
        cli = self.put("ais.exe", b"cli")
        ui = self.put("ais-ui.exe", b"ui")
        self.put("settings.json", b'{"api_key":"fixture-secret"}')
        self.put("cache/personal.bin")
        output = self.root.parent / "ais-win-x64.zip"

        report = packaging.build_package(self.root, output)
        self.assertEqual(report["sha256"], hashlib.sha256(output.read_bytes()).hexdigest())
        with ZipFile(output) as package:
            self.assertCountEqual(
                package.namelist(), ["ais.exe", "ais-ui.exe", "LICENSE", "OFL.txt", "portable.txt"]
            )
            self.assertEqual(package.read("portable.txt"), b"")
            for source in (cli, ui, *audit.LICENSES.values()):
                self.assertEqual(package.read(source.name), source.read_bytes())

    def test_bad_build_artifact_fails_without_exposing_zip(self):
        self.put("ais.exe", b"cli")
        self.put("ais-ui.exe", b"")
        output = self.root.parent / "ais-win-x64.zip"
        proc = subprocess.run(
            [sys.executable, "-B", str(Path(__file__).with_name("package_portable.py")),
             "build", self.root, output],
            capture_output=True, timeout=15, check=False,
        )
        self.assertEqual(proc.returncode, 1, proc.stderr)
        self.assertIn(b'"code": "content", "path": "ais-ui.exe"', proc.stderr)
        self.assertFalse(output.exists())

    def test_zip_gate_rejects_bad_archive_using_original_pins(self):
        self.put("ais.exe", b"cli")
        self.put("ais-ui.exe", b"ui")
        output = self.root.parent / "ais-win-x64.zip"
        report = packaging.build_package(self.root, output)
        self.manifest.write_text(json.dumps(report["files"]), encoding="utf-8")
        with ZipFile(output) as package:
            original = {name: package.read(name) for name in package.namelist()}

        cases = [
            ({name: data for name, data in original.items() if name != "ais-ui.exe"}, "inventory"),
            (original | {"settings.json": b'{"api_key":"fixture-secret"}'}, "inventory"),
            (original | {"ais-ui.exe": b"changed"}, '"digest"'),
            (original | {"portable.txt": b" "}, '"digest"'),
        ]
        for index, (files, error) in enumerate(cases):
            with self.subTest(error=error, index=index):
                candidate = self.root.parent / f"candidate-{index}.zip"
                with ZipFile(candidate, "x") as package:
                    for name, contents in files.items():
                        package.writestr(name, contents)
                extracted = self.root.parent / f"extracted-{index}"
                extracted.mkdir()
                with self.assertRaisesRegex(ValueError, error):
                    packaging.verify_archive(candidate, extracted, self.manifest)

    def test_refuse_replaced_release_assets(self):
        self.put("ais.exe", b"cli")
        ui = self.put("ais-ui.exe", b"ui")
        output = self.root.parent / "ais-win-x64.zip"
        report = packaging.build_package(self.root, output)
        self.manifest.write_text(json.dumps(report), encoding="utf-8")
        packaging.verify_package(output, self.manifest, self.root)

        ui.write_bytes(b"replaced UI")
        with self.assertRaisesRegex(ValueError, "ais-ui.exe digest mismatch"):
            packaging.verify_package(output, self.manifest, self.root)

        with ZipFile(output, "w") as unverified:
            unverified.writestr("portable.txt", b"")
        with self.assertRaisesRegex(ValueError, "ZIP digest mismatch"):
            packaging.verify_package(output, self.manifest)


if __name__ == "__main__":
    unittest.main()
