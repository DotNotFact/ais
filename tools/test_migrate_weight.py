"""P03 acceptance on temporary files only, no engine required."""
import errno
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

if __package__:
    from . import migrate_weight as migrate
else:
    import migrate_weight as migrate


class Migration(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        base = Path(temp.name)
        self.old = base / "Прежние веса"
        self.old.mkdir()
        self.profile = base / "Студия"
        self.index = self.profile / "data/models.json"
        self.index.parent.mkdir(parents=True)
        self.source = self.old / "first.gguf"
        self.data = b"fixture-data"
        self.source.write_bytes(self.data)
        self.other = self.old / "second.gguf"
        self.other.write_bytes(b"untouched")
        self.registry = dict(roots={"old": self.old.as_posix()}, metadata={"tag": "keep"},
                             models=[dict(id=name, root="old", path=name+".gguf",
                                          license="fixture", usedBy=["test"])
                                     for name in ("first", "second")])
        self.save()
        self.plan = migrate.plan(self.profile, self.old, "first")

    def save(self):
        self.before = json.dumps(self.registry).encode()
        self.index.write_bytes(self.before)

    def verify_original(self):
        self.assertEqual(self.index.read_bytes(), self.before)
        self.assertEqual(self.source.read_bytes(), self.data)

    def run_copy(self, probe=lambda p: True):
        return migrate.stage(self.profile, self.old, self.plan, probe)

    def test_select_one_external_model(self):
        self.assertFalse((self.profile / "models").exists())
        self.verify_original()

        def probe(candidate):
            self.verify_original()
            return candidate.read_bytes() == self.data

        selected = self.run_copy(probe)
        updated = json.loads(self.index.read_bytes())
        first, second = updated["models"]
        self.assertEqual(updated["metadata"], self.registry["metadata"])
        self.assertEqual(second, self.registry["models"][1])
        self.assertEqual(first["usedBy"], ["test"])
        self.assertEqual(Path(updated["roots"][first["root"]]) / first["path"], selected)
        self.assertEqual(selected.read_bytes(), self.data)
        self.assertEqual(self.source.read_bytes(), self.data)
        self.assertFalse(list(self.profile.rglob("second.gguf")))

    def test_failed_probe_then_retry(self):
        with self.assertRaises(ValueError):
            self.run_copy(lambda _: False)
        self.verify_original()
        self.assertEqual(self.run_copy().read_bytes(), self.data)

    def test_probe_tampering(self):
        def probe(file):
            file.write_bytes(b"changed-data")
            return True

        with self.assertRaises(ValueError):
            self.run_copy(probe)
        self.verify_original()

    def test_out_of_space_and_io_failures(self):
        for code in (errno.ENOSPC, errno.EIO):
            def partial(source, target):
                target.write(source.read(2))
                raise OSError(code, "test failure")

            with patch.object(migrate.shutil, "copyfileobj", partial), self.assertRaises(OSError):
                self.run_copy()
            self.verify_original()

    def test_index_changed_during_probe(self):
        def probe(_):
            self.registry["metadata"]["tag"] = "newer"
            self.save()
            return True

        with self.assertRaises(ValueError):
            self.run_copy(probe)
        self.verify_original()

    def test_insufficient_space_before_copy(self):
        with patch.object(migrate.shutil, "disk_usage") as space, self.assertRaises(OSError):
            space.return_value.free = len(self.data) - 1
            self.run_copy()
        self.verify_original()
        self.assertFalse(list(self.profile.rglob("*.gguf")))

    def test_publish_failure_keeps_previous_index(self):
        with patch.object(migrate.os, "replace", side_effect=PermissionError), self.assertRaises(PermissionError):
            self.run_copy()
        self.verify_original()

    def test_missing_source(self):
        self.source.rename(self.old / "offline.gguf")
        with self.assertRaises(OSError):
            self.run_copy()
        self.assertEqual(self.index.read_bytes(), self.before)

    def test_stale_plan_and_untrusted_path(self):
        self.source.write_bytes(b"changed-data")
        with self.assertRaises(ValueError):
            self.run_copy()
        self.assertFalse((self.profile / "models").exists())
        for unsafe in ("../other.gguf", "C:/outside.gguf", "bad:stream.gguf", "foo.exe"):
            self.registry["models"][0]["path"] = unsafe
            self.save()
            with self.assertRaises(ValueError):
                migrate.plan(self.profile, self.old, "first")


if __name__ == "__main__":
    unittest.main()
