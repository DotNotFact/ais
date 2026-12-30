"""Offline behavior of the review-only model index."""
import contextlib
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from tools import discover as d


class ModelIndex(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.tag = "text-to-speech"

    def update(self, char, *tags):
        def fetch(tag):
            return [dict(id="sample/speaker", pipeline_tag=tag, sha=char * 40, tags=list(tags))]
        return d.snapshot(self.tag, True, fetch, self.root)

    def test_exact_metadata_filters_do_not_infer_missing_rights(self):
        row = self.update("a", "language:RU", "style:warm", "license:mit")["candidates"][0]
        self.assertTrue(d.matches(row, "SPEAK", "ru", "WARM", "MIT"))
        self.assertFalse(d.matches(row, "sample", "ru", "war", "mit"))
        self.assertFalse(d.matches(row, "sample", "ru", "warm", "it"))
        self.assertFalse(d.matches(dict(repo="sample/mit"), license_id="mit"))
        self.assertFalse(d.matches(dict(repo="sample/ru"), language="ru"))

    def test_history_is_pinned_bounded_and_keeps_its_own_date(self):
        first = self.update("a", "ru", "license:mit")
        self.update("b", "en")
        again = self.update("b", "en")
        self.assertEqual(len(again["previous"]), 1)
        old = again["previous"][0]
        self.assertEqual(old["seen"], first["fetched"])
        self.assertEqual(old["revision"], "a" * 40)
        self.assertTrue(d.matches(old, language="ru", license_id="mit"))
        self.update("c", "de")
        offline = d.snapshot(self.tag, cache=self.root)
        self.assertEqual(offline["source"], "cache")
        self.assertEqual([x["revision"] for x in offline["previous"]], ["b" * 40])
        self.assertEqual(offline["candidates"][0]["revision"], "c" * 40)

    def test_corrupt_refresh_preserves_cache_and_unknown_metadata_is_not_a_match(self):
        first = self.update("a", "ru")
        previous = (self.root / (self.tag + ".json")).read_bytes()
        for bad in [self.update("z", "ru"), self.update("c", None)]:
            self.assertEqual(bad["source"], "cache")
            self.assertEqual(bad["fetched"], first["fetched"])
            self.assertEqual((self.root / (self.tag + ".json")).read_bytes(), previous)
        self.assertFalse(d.matches(first["candidates"][0], license_id="mit"))

    def test_corrupt_cache_is_unavailable_without_crash(self):
        path = self.root / (self.tag + ".json")
        self.update("a", "ru")
        original = json.loads(path.read_bytes())
        for data in [None, dict(original, fetched="unknown"), dict(original, candidates=None),
                     dict(original, previous=[None]), dict(original, candidates=[{"repo":"../x"}]),
                     dict(original, candidates=[dict(repo="ok/x", licenses="mit")])]:
            path.write_text(json.dumps(data), encoding="utf8")
            self.assertEqual(d.snapshot(self.tag, cache=self.root)["source"], "unavailable")

    def test_cli_separates_historical_matches_and_omits_unclassified_templates(self):
        self.update("a", "ru", "warm", "license:mit")
        self.update("b", "en", "warm", "license:mit")
        lookup = d.snapshot

        def offline(tag, refresh):
            self.assertEqual(tag, self.tag)
            self.assertFalse(refresh)
            return lookup(tag, cache=self.root)

        args = ["discover", "voice", "--language", "ru", "--license", "MIT", "--style", "warm"]
        out = io.TextIOWrapper(io.BytesIO())
        with (patch("sys.argv", args), patch.object(d, "snapshot", offline),
              contextlib.redirect_stdout(out)):
            self.assertEqual(d.main(), 0)
        data = json.loads(out.buffer.getvalue())
        self.assertEqual(data["status"], "REVIEW_ONLY")
        self.assertEqual(data["shortlist"], [])
        self.assertEqual(data["published_templates"]["source"], "not_applicable")
        self.assertEqual(data["recent"][0]["candidates"], [])
        self.assertEqual(data["recent"][0]["previous"][0]["revision"], "a" * 40)
