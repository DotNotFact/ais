"""Offline transcript tests for the catalog-constrained photo rewriter."""
import json
import unittest

from tools import ais_rewrite as rw

KIT = "ais.photo.flux2-klein"
BASE = "model.flux2-klein-4b"


def answer(**changes):
    return json.dumps(dict({"base_id": BASE, "prompt": "Портрет на синем фоне",
                            "adapters": []}, **changes), ensure_ascii=False)


def shipped_catalog():
    return rw.decode((rw.DATA / "catalog.json").read_text("utf8"))


def draft(*answers, kit_id=KIT):
    preset_version = next(kit["version"] for kit in shipped_catalog()["kits"] if kit["id"] == kit_id)
    return dict(schema_version=1, kit_id=kit_id, preset_version=preset_version,
                text="Сохранить лицо", notes="Личная заметка\nВторой абзац", answers=list(answers))


def submit(request):
    return rw.preview(json.dumps(request, ensure_ascii=False).encode())


def fixture():
    # Synthetic local adapter declarations, never used by the shipping preset.
    catalog = shipped_catalog()
    kit = next(k for k in catalog["kits"] if k["id"] == KIT)
    for name in ("left", "right", "other"):
        kit["components"].append(dict(id=name, type="model"))
        kit["rewrite"]["adapters"].append(dict(id=name, base_id=BASE, min_milli=-100,
                                                max_milli=500, conflicts=["right"] if name == "left" else []))
    return catalog


class Rewriter(unittest.TestCase):
    def assert_draft(self, result, request):
        self.assertEqual(result["draft"], {key: request[key] for key in
                         ("kit_id", "preset_version", "text", "notes")})
        self.assertIs(result["execution_allowed"], False)

    def test_preview_preserves_local_notes_and_version_and_stops_at_first_success(self):
        request = draft(answer(), answer(prompt="ignored"))
        report = submit(request)
        self.assert_draft(report, request)
        self.assertEqual(report["status"], "PREVIEW_ONLY")
        self.assertEqual(report["attempts"], 1)
        self.assertEqual(report["plan"], json.loads(answer()))

    def test_other_photo_preset_uses_only_its_own_base(self):
        request = draft(answer(base_id="model.z-image-turbo-6b"), kit_id="ais.photo.z-image-turbo")
        self.assertEqual(submit(request)["status"], "PREVIEW_ONLY")
        request["answers"] = [answer()]
        self.assertEqual(submit(request)["status"], "CORRECTION_REQUIRED")

    def test_one_correction_then_manual_form(self):
        for answers, expected in [
            (["{"], "CORRECTION_REQUIRED"),
            (["{", answer()], "PREVIEW_ONLY"),
            ([answer(base_id="missing"), "not-json"], "MANUAL_FORM"),
        ]:
            request = draft(*answers)
            result = submit(request)
            self.assert_draft(result, request)
            self.assertEqual(result["status"], expected)
            self.assertEqual(result["attempts"], len(answers))
            if expected != "PREVIEW_ONLY":
                self.assertNotIn("plan", result)
        with self.assertRaises(rw.Invalid):
            submit(draft("bad", "bad", answer()))

    def test_user_links_or_stale_presets_need_manual_attention_without_retry(self):
        for field, value in [("kit_id", "invented"), ("kit_id", "ais.svg.editable"),
                             ("preset_version", "1.0.0"), ("preset_version", "2.0.0"),
                             ("text", "скопировать https://site.test")]:
            request = draft(answer())
            request[field] = value
            result = submit(request)
            self.assert_draft(result, request)
            self.assertEqual(result["status"], "MANUAL_FORM")
            self.assertEqual(result["attempts"], 0)
            self.assertNotIn("plan", result)

    def test_model_cannot_supply_a_url_new_id_control_or_alternate_role(self):
        for value in [answer(base_id="model.flux2-vae"), answer(base_id="model.z-image-turbo-6b"),
                      answer(base_id="engine.comfyui"), answer(adapters=[dict(id="new", weight_milli=10)]),
                      answer(notes="сменить"), answer(url="x"), answer(execute=True),
                      answer(prompt="www.example.com"), answer(prompt="домен。рф"),
                      answer(prompt="192.168.10.1"), answer(prompt="ftp:asset"),
                      answer(prompt="https://example.com"), answer(prompt="..\\path"),
                      answer(prompt="powershell get-date"), answer(prompt="file:secret"),
                      answer(prompt="a\u200bb"), answer(prompt=[]), answer(adapters={}),
                      answer().replace("{", '{"base_id":"missing",', 1), "[]", "null", 5]:
            with self.subTest(value=value):
                result = submit(draft(value))
                self.assertEqual(result["status"], "CORRECTION_REQUIRED")
                self.assertNotIn("plan", result)

    def test_context_limit_includes_utf8_bytes_of_original_and_reply(self):
        catalog = fixture()
        request = draft(answer())
        limit = len(request["text"].encode()) + len(request["answers"][0].encode())
        rules = catalog["kits"][0]["rewrite"]
        rules["context_bytes"] = limit
        self.assertEqual(rw.review(request, catalog)["status"], "PREVIEW_ONLY")
        rules["context_bytes"] -= 1
        self.assertEqual(rw.review(request, catalog)["status"], "CORRECTION_REQUIRED")

    def test_weights_types_bounds_duplicates_and_asymmetric_conflicts(self):
        catalog = fixture()

        def verdict(*pairs):
            rows = [dict(id=key, weight_milli=weight) for key, weight in pairs]
            return rw.review(draft(answer(adapters=rows)), catalog)["status"]

        self.assertEqual(verdict(("left", -100), ("other", 500)), "PREVIEW_ONLY")
        for weight in [-101, 501, True, 2.5, None, "20"]:
            self.assertEqual(verdict(("left", weight)), "CORRECTION_REQUIRED")
        for a, b in [("left", "right"), ("right", "left"), ("other", "other")]:
            self.assertEqual(verdict((a, 0), (b, 0)), "CORRECTION_REQUIRED")

    def test_bad_local_base_or_incompatible_adapter_blocks_before_model_answer(self):
        for key in ["base_id", "adapters"]:
            catalog = fixture()
            rules = catalog["kits"][0]["rewrite"]
            if key == "base_id":
                rules[key] = "unknown"
            else:
                rules[key][0]["base_id"] = "different"
            result = rw.review(draft(answer()), catalog)
            self.assertEqual(result["status"], "MANUAL_FORM")
            self.assertEqual(result["attempts"], 0)

    def test_reject_invalid_wire_data(self):
        for raw in [b"\xff", b"[]", b'{"a":1,"a":2}', b"x" * (rw.MAX_BYTES + 1)]:
            with self.assertRaises(rw.Invalid):
                rw.preview(raw)
