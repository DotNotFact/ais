"""Use actual Git objects, a local origin and a simulated GitHub identity."""
import contextlib
import io
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch
from types import SimpleNamespace

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
import ais_contribute as c


class Checkpoint(unittest.TestCase):
    def test_feature_reaches_origin_but_main_does_not_move(self):
        old = Path.cwd()
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {
            "GIT_AUTHOR_NAME": "AIS Test", "GIT_AUTHOR_EMAIL": "test@example.invalid",
            "GIT_COMMITTER_NAME": "AIS Test", "GIT_COMMITTER_EMAIL": "test@example.invalid",
            "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1",
        }), contextlib.redirect_stdout(io.StringIO()):
            os.chdir(temp)
            try:
                git = c.run
                git("git", "init", "-q", "--bare", "-b", "main", "origin.git")
                git("git", "init", "-q", "-b", "main", "work")
                os.chdir("work")
                remote = str(Path("../origin.git").resolve())
                git("git", "remote", "add", "origin", remote)
                git("git", "commit", "--allow-empty", "-m", "base")
                git("git", "push", "origin", "main")
                before = git("git", "rev-parse", "HEAD")
                def local(*args):
                    if args[:3] == ("git", "remote", "get-url"):
                        return "https://github.com/tester/ais.git"
                    if args[:2] == ("git", "fetch"):
                        self.assertEqual(args[3], "https://github.com/DotNotFact/ais.git")
                        return git(*args[:3], remote, *args[4:])
                    self.assertEqual(args[0], "git")
                    return git(*args)
                def metadata(key):
                    return {"user": {"login": "tester"},
                            "repos/tester/ais": {"full_name":"tester/ais","fork":True,
                              "parent":{"full_name":c.UPSTREAM},"permissions":{"push":True}},
                            "repos/DotNotFact/ais/issues/19": {"number":19,"state":"open"}}[key]
                with patch.object(c, "run", local), patch.object(c,"api",metadata):
                    c.execute(SimpleNamespace(action="start",number=19))
                    name = "План ролика.md"
                    # newline='\n' — иначе на Windows write_text (newline=None) переводит
                    # '\n' в os.linesep (CRLF), и git diff --cached --check в checkpoint
                    # считает '\r' концевым пробелом (exit 2) — тест падал на Windows.
                    Path(name).write_text("Первая сцена\n", encoding="utf-8", newline="\n")
                    c.execute(SimpleNamespace(action="checkpoint",number=19,
                                             message="Бриф",files=[name],push=True))
                head = git("git", "rev-parse", "HEAD")
                self.assertNotEqual(before, head)
                self.assertEqual(git("git","--git-dir",remote,"rev-parse","main"),before)
                self.assertEqual(git("git","--git-dir",remote,"rev-parse","task/19-ais"),head)
            finally:
                os.chdir(old)
