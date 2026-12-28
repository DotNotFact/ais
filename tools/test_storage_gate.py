"""Regression tests for the AIS data root, isolated from the real verify log."""
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


class StorageGateTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="ais-storage-")
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name) / "Хранилище с пробелами"
        self.repo = self.root / "studio"
        self.script = self.repo / "harness" / "verify.ps1"
        self.script.parent.mkdir(parents=True)
        shutil.copyfile(Path(__file__).resolve().parents[1] / "harness" / "verify.ps1", self.script)
        self.queue = self.root / "data" / "queue" / "queue.json"
        self.queue.parent.mkdir(parents=True)

    def verify(self, code, message, *, explicit=True):
        args = ["pwsh", "-NoProfile", "-File", str(self.script), "-Only", "hygiene-gate"]
        if explicit:
            args.extend(["-AiRoot", str(self.root)])
        result = subprocess.run(
            args, cwd=self.repo, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            encoding="utf8", timeout=30, check=False,
        )
        self.assertEqual(result.returncode, code, result.stdout)
        self.assertIn(message, result.stdout)

    def test_explicit_queue_root_without_markdown(self):
        self.queue.write_text('{"items":[]}', encoding="utf8")
        self.verify(0, "PASS hygiene-gate (0 .md")
        self.assertFalse(list(self.root.glob("*.md")))

    def test_implicit_queue_root_without_markdown(self):
        self.queue.write_text('{"items":[]}', encoding="utf8")
        self.verify(0, "PASS hygiene-gate (0 .md", explicit=False)

    def test_unrelated_data_directory_rejected(self):
        self.verify(1, "Некорректный -AiRoot")

    def test_missing_implicit_root_does_not_pass(self):
        self.verify(1, "SKIP hygiene-gate", explicit=False)

    def test_new_storage_rejects_even_old_readme(self):
        self.queue.write_text('{"items":[]}', encoding="utf8")
        (self.root / "README.md").write_text("legacy", encoding="utf8")
        self.verify(1, "неиндексированный .md: README.md")

    def test_old_profile_does_not_need_queue_file(self):
        (self.root / "AGENTS.md").write_text("existing", encoding="utf8")
        self.verify(0, "PASS hygiene-gate (1 .md")
        self.assertFalse(self.queue.exists())


if __name__ == "__main__":
    unittest.main()
