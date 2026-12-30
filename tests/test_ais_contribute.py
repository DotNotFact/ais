"""Offline checks for fork policy. No real accounts, network, git repo or credentials."""
import contextlib
import io
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
import ais_contribute as c


class Contribution(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        before = Path.cwd()
        self.addCleanup(os.chdir, before)
        os.chdir(tmp.name)
        Path("первый файл.md").write_text("Демо", encoding="utf-8")
        self.branch = "task/17-ais"
        self.origin = "git@github.com:tester/ais.git"
        self.repo = {"full_name":"tester/ais", "fork":True, "parent":{"full_name":c.UPSTREAM},
                     "permissions":{"push":True}}
        self.issue = {"state":"open", "number":17, "title":"Storage picker"}
        self.status = ""
        self.staged = ""
        self.extra = ""
        self.calls = []
        self.remote = "a" * 40
        stack = contextlib.ExitStack()
        self.addCleanup(stack.close)
        stack.enter_context(contextlib.redirect_stdout(io.StringIO()))
        stack.enter_context(patch.object(c, "run", self.command))
        stack.enter_context(patch.object(c, "api", self.read_api))

    def read_api(self, endpoint):
        return {"user":{"login":"tester"}, "repos/tester/ais":self.repo,
                "repos/DotNotFact/ais/issues/17":self.issue}[endpoint]

    def command(self, *args):
        self.calls.append(args)
        if args[:2] == ("git","remote"):
            return self.origin
        if args[:2] == ("git","branch"):
            return self.branch
        if args[:2] == ("git","status"):
            return self.status
        if args[:2] == ("git","ls-remote"):
            return self.remote + "\trefs/heads/task/17-ais"
        if args[:2] == ("git","rev-parse"):
            return {"--show-prefix":"", "--is-inside-work-tree":"true", "HEAD":"a"*40}[args[2]]
        if args[:3] == ("git","diff","--cached") and "--name-only" in args:
            return self.staged
        if args[:3] == ("git","--literal-pathspecs","add"):
            self.staged = "\0".join(args[4:]) + "\0" + self.extra
        return ""

    def go(self, *argv):
        c.execute(c.parse(argv))

    def test_explicit_fork_no_clone(self):
        self.go("fork")
        self.assertEqual(self.calls,[("gh","repo","fork",c.UPSTREAM,"--clone=false","--remote=false")])

    def test_explicit_issue(self):
        self.go("issue","--title","Новая","--body","Тест")
        self.assertEqual(self.calls[0][:5], ("gh","issue","create","--repo",c.UPSTREAM))

    def test_branch_from_upstream(self):
        self.go("start","17")
        self.assertEqual(self.calls[-2:], [
            ("git","fetch","--no-tags","https://github.com/DotNotFact/ais.git","refs/heads/main"),
            ("git","switch","-c","task/17-ais","FETCH_HEAD")])

    def test_dirty_worktree(self):
        self.status = " M README.md"
        for name in ("start","push"):
            with self.assertRaises(c.Refusal):
                self.go(name,"17")
        self.assertFalse(any(x[1] in ("push","fetch","switch") for x in self.calls))

    def test_origin_validator(self):
        for self.origin in ("https://github.com/tester/ais.git\nhttps://github.com/tester/ais.git",
                            "https://github.com.evil.example/tester/ais", "git@github.com:other/ais.git",
                            "https://token@github.com/tester/ais", "https://github.com/tester/ais-fake"):
            with self.assertRaises(c.Refusal):
                self.go("push","17")
        self.assertFalse(any(x[1]=="push" for x in self.calls))

    def test_fork_must_have_parent(self):
        self.repo["parent"] = {"full_name":"unrelated/project"}
        with self.assertRaises(c.Refusal):
            self.go("start","17")

    def test_no_pr_or_closed_issue(self):
        for value in ({"pull_request":{}},{"state":"closed"}):
            self.issue = {"state":"open", "number":17, **value}
            with self.assertRaises(c.Refusal):
                self.go("start","17")

    def test_no_main_or_arbitrary_branch(self):
        for self.branch in ("main","task/2-ais","master",""):
            with self.assertRaises(c.Refusal):
                self.go("push","17")

    def test_equivalent_working_directory_spelling(self):
        # Windows runner TEMP can use a short 8.3 name. Model an equivalent
        # spelling on every platform without requiring 8.3 support on the disk.
        parent = Path.cwd()
        (parent / "nested").mkdir()
        with patch.object(Path, "cwd", return_value=parent / "nested" / ".."):
            self.assertEqual(c.safe_path("первый файл.md"), "первый файл.md")
            with self.assertRaises(c.Refusal):
                c.safe_path("../первый файл.md")

    def test_single_file_checkpoint(self):
        self.go("checkpoint","17","-m","Первый шаг","--push","--","первый файл.md")
        self.assertIn(("git","--literal-pathspecs","add","--","первый файл.md"),self.calls)
        self.assertIn(("git","commit","-m","Первый шаг (#17)"),self.calls)
        self.assertEqual(self.calls[-1],("git","push","--no-follow-tags","-u","origin",
                                        "refs/heads/task/17-ais:refs/heads/task/17-ais"))

    def test_local_checkpoint_does_not_push(self):
        self.go("checkpoint","17","-m","test","первый файл.md")
        self.assertFalse(any(x[1]=="push" for x in self.calls))

    def test_unrelated_index(self):
        for self.staged,self.extra in (("x\0",""),("","other\0")):
            with self.assertRaises(c.Refusal):
                self.go("checkpoint","17","-m","test","первый файл.md")
        self.assertFalse(any(x[1]=="commit" for x in self.calls))

    def test_refuse_private_or_binary(self):
        for path in (".env", "settings.json", "voice.wav", "file.pem", "preview.mp4", "my-film.html"):
            Path(path).write_text("secret")
            with self.assertRaises(c.Refusal):
                c.safe_path(path)
        for text in (b"\x00",b"-----BEGIN PRIVATE KEY-----",b"ghp_"+b"0"*30):
            Path("code.rs").write_bytes(text)
            with self.assertRaises(c.Refusal):
                c.safe_path("code.rs")

    def test_no_paths_outside_clone(self):
        for path in (".","..","../test","/absolute",r"C:\file",r"\\host\share","--all",":(glob)*"):
            with self.assertRaises(c.Refusal):
                c.safe_path(path)

    def test_no_symlinks(self):
        try:
            Path("alias").symlink_to("первый файл.md")
        except OSError:
            self.skipTest("symlinks unavailable")
        with self.assertRaises(c.Refusal):
            c.safe_path("alias")

    def test_no_pr_for_stale_remote(self):
        self.remote = "b"*40
        with self.assertRaises(c.Refusal):
            self.go("pr","17","--evidence","tests passed")
        self.assertFalse(any(x[1]=="pr" for x in self.calls))

    def test_pr_targets_owner(self):
        self.go("pr","17","--evidence","tests passed")
        self.assertEqual(self.calls[-1],("gh","pr","create","--repo","DotNotFact/ais","--head",
                         "tester:task/17-ais","--base","main","--title","Storage picker",
                         "--body","Closes #17\n\n## Проверки и ограничения\n\ntests passed"))
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            c.parse(["merge","17"])


class GitDiagnostic(unittest.TestCase):
    def test_errors_distinguish_local_shell_and_login_without_leaking_details(self):
        for command, message, expected in [
            (("git", "push"), "NtCreateDirectoryObject 0xC0000022: Authentication failed", "sh.exe"),
            (("gh", "api"), "Requires authentication (HTTP 401)", "gh auth status"),
            (("git", "push"), "rejected (non-fast-forward)", "fetch"),
            (("gh", "api"), "forbidden (HTTP 403)", "403"),
            (("git", "push"), "other error", "состояние ветки"),
        ]:
            with self.subTest(message=message):
                result = c.subprocess.CompletedProcess(command, 1, "", message+" PRIVATE_VALUE")
                with patch.object(c.subprocess, "run", return_value=result), self.assertRaises(c.Refusal) as failure:
                    c.run(*command)
                self.assertIn(expected, str(failure.exception))
                self.assertNotIn("PRIVATE_VALUE", str(failure.exception))

    def test_timeout_does_not_repeat_or_echo_arguments(self):
        timeout = c.subprocess.TimeoutExpired(["gh", "issue", "PRIVATE_VALUE"], 180)
        with patch.object(c.subprocess, "run", side_effect=timeout) as invoke:
            with self.assertRaises(c.Refusal) as failure:
                c.run("gh", "issue", "PRIVATE_VALUE")
            invoke.assert_called_once()
            self.assertNotIn("PRIVATE_VALUE", str(failure.exception))


if __name__ == "__main__":
    unittest.main()
