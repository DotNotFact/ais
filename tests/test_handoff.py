import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
import ais_handoff as handoff


class Handoff(unittest.TestCase):
    def test_plans_cover_current_scope(self):
        rows = handoff.criteria(handoff.ROOT)
        self.assertEqual(len(rows), 61)
        self.assertTrue({"Q01", "H15", "C02", "D03", "E07"}.issubset(rows))

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        (self.root / "docs").mkdir()
        for plan in handoff.PLANS:
            (self.root / "docs" / plan).write_text("", "utf8")
        self.source = self.root / "docs" / handoff.PLANS[0]
        self.source.write_text("| Q01 | queue | verify |\n- D01. package\n", "utf8")
        self.git("init", "-q")
        self.git("add", "docs")
        self.commit()
        self.rev = self.git("rev-parse", "HEAD")
        self.path = "docs/" + handoff.PLANS[0]

    def git(self, *args):
        return handoff.git(self.root, *args)

    def commit(self):
        self.git("-c", "user.name=Test", "-c", "user.email=t@example.invalid",
                 "-c", "commit.gpgsign=false", "commit", "-qm", "test")

    def test_recover_first_unverified_step_and_show_changes(self):
        state = [["Q01", self.rev[:10], self.path, "poll"]]
        data = handoff.report(self.root, state, "Q01")
        self.assertFalse(data["dirty"])
        self.assertEqual(data["upstream"], "not_checked")
        self.assertEqual(data["tasks"]["Q01"]["next"], "poll")
        self.assertEqual(data["tasks"]["Q01"]["evidence"]["commit"], self.rev)
        (self.root / "draft.txt").write_text("unfinished", "utf8")
        data = handoff.report(self.root, state)
        self.assertTrue(data["dirty"])
        self.assertEqual(data["tasks"]["D01"]["next"], "package")

    def test_duplicate_or_unknown_task(self):
        with self.assertRaises(ValueError):
            handoff.report(self.root, [], "Q99")
        self.source.write_text("| Q01 | a | b |\n| Q01 | c | d |", "utf8")
        with self.assertRaises(ValueError):
            handoff.criteria(self.root)

    def test_reject_foreign_commit_missing_file_or_escape(self):
        for rev, path in [("HEAD", self.path), (self.rev, "../readme"),
                          (self.rev, "docs/missing.md"), (self.rev, "docs")]:
            with self.assertRaises(ValueError):
                handoff.evidence(self.root, rev, path)
        self.source.write_text("branch", "utf8")
        self.git("add", "docs")
        self.commit()
        future = self.git("rev-parse", "HEAD")
        self.git("switch", "--detach", self.rev)
        with self.assertRaises(ValueError):
            handoff.evidence(self.root, future, self.path)

    def test_artifact_history_and_local_changes_are_distinct(self):
        original = handoff.evidence(self.root, self.rev, self.path)
        self.assertEqual(original["recordedBlob"], original["headBlob"])
        self.assertFalse(original["localChanges"])
        self.source.write_text("changed", "utf8")
        edited = handoff.evidence(self.root, self.rev, self.path)
        self.assertTrue(edited["localChanges"])
        self.assertEqual(edited["recordedBlob"], edited["headBlob"])
        self.git("add", "docs")
        self.commit()
        changed = handoff.evidence(self.root, self.rev, self.path)
        self.assertFalse(changed["localChanges"])
        self.assertNotEqual(changed["recordedBlob"], changed["headBlob"])
        self.source.unlink()
        with self.assertRaises(ValueError):
            handoff.evidence(self.root, self.rev, self.path)

    def test_reject_invalid_handoff_shapes(self):
        for state in (None, {}, "Q01", [["Q01"]], [["Q01", self.rev, self.path, None]],
                      [["Q01", 123, self.path, "step"]]):
            with self.subTest(state=state), self.assertRaises(ValueError):
                handoff.report(self.root, state)
