"""K07 checks run on local fixtures only. No browser, decoder, font or renderer is launched."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from xml.parsers.expat import ExpatError

from tools import creative_check as check


class EditableSvg(unittest.TestCase):
    def drawing(self, content, view="0 0 120 90"):
        return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{view}">'
                f'<g id="layer">{content}</g></svg>').encode()

    def test_editable_shapes_grouped_separately_from_text(self):
        drawing = self.drawing('<rect x="4" y="2" width="32" height="10" fill="#abc"/>'
                               '<g id="caption"><text x="2" y="20">Текст</text></g>'
                               '<polygon points="0,10 5,0 10,10"/>')
        self.assertEqual(check.inspect_svg(drawing), {"groups": ["layer", "caption"], "shapes": 2})

    def test_viewbox_and_nonempty_group_are_required(self):
        for view in ["", "0 0 0 10", "0 0 1 1e500", "0 -1 NaN 12", "1 2 3", "0 0 3 -2"]:
            with self.subTest(view=view), self.assertRaises(ValueError):
                check.inspect_svg(self.drawing('<circle r="2"/>', view))
        for bad in ["", '<text>no shapes</text>', '<rect/>', '<circle r="-1"/>',
                    '<g id="layer"><circle r="3"/></g>', '<g><circle r="2"/></g>',
                    '<ellipse ry="12"/>', '<polyline points="0,0 0,0"/>', '<line/>']:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                check.inspect_svg(self.drawing(bad))

    def test_active_content_external_resources_and_raster_fail_even_beside_geometry(self):
        for bad in ['<image href="data:image/png;base64,AAAA"/>',
                    '<script>alert(0)</script>', '<foreignObject/>',
                    '<use href="https://example.org/a"/>',
                    '<circle r="3" onload="abc()"/>',
                    '<circle r="3" style="fill:red"/>',
                    '<circle r="3" fill="u&#114;l(https://example.org)"/>',
                    '<circle r="3" xmlns:x="http://www.w3.org/1999/xlink" x:href="image.png"/>',
                    '<circle r="3" xmlns="https://example.org"/>']:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                check.inspect_svg(self.drawing('<circle r="3"/>' + bad))

    def test_processing_instruction_and_dtd_are_rejected(self):
        data = self.drawing('<circle r="3"/>')
        for prefix in [b'<?xml-stylesheet href="remote"?>',
                       b'<!DOCTYPE svg [<!ENTITY x "x">]>']:
            with self.assertRaises(ValueError):
                check.inspect_svg(prefix + data)
        with self.assertRaises(ExpatError):
            check.inspect_svg(data[:-1])


class MotionRuntime(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.files, self.pins = {}, {}
        components = check.runtime_files()
        self.assertEqual({c["id"] for c in components},
                         {"font.segoe", "font.consolas", "font.narrow", "font.arial",
                          "decoder.ffmpeg", "renderer.remotion"})
        for component in components:
            key = component["id"]
            self.files[key] = Path(temp.name) / key
            if key == "renderer.remotion":
                data = json.dumps({"name": "@remotion/renderer", "version": "4.0.550"}).encode()
                version = "4.0.550"
            else:
                data = ("fixture " + key).encode()
                version = "1.0"
            self.files[key].write_bytes(data)
            self.pins[key] = dict(version=version, sha256=hashlib.sha256(data).hexdigest())

    def test_all_files_are_matched_and_known_renderer_is_pinned(self):
        result = check.inspect_motion(self.files, self.pins)
        self.assertEqual(result["versions_by_digest"]["renderer.remotion"], "4.0.550")
        self.assertEqual(len(result["versions_by_digest"]), len(self.files))

    def test_font_or_decoder_change_blocks_the_check(self):
        for key in ["font.segoe", "decoder.ffmpeg"]:
            original = self.files[key].read_bytes()
            self.files[key].write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, key):
                check.inspect_motion(self.files, self.pins)
            self.files[key].write_bytes(original)

    def test_missing_unknown_and_mismatched_runtime_versions_block_the_check(self):
        for key, bad in [("renderer.remotion", "4.0.551"), ("font.arial", "unknown"),
                         ("decoder.ffmpeg", "latest")]:
            pins = {**self.pins, key: dict(self.pins[key], version=bad)}
            with self.assertRaisesRegex(ValueError, key):
                check.inspect_motion(self.files, pins)
        self.pins.pop("font.narrow")
        with self.assertRaisesRegex(ValueError, "font.narrow"):
            check.inspect_motion(self.files, self.pins)

    def test_wrong_package_with_updated_hash_is_rejected(self):
        key = "renderer.remotion"
        data = json.dumps({"name": "other", "version": "4.0.550"}).encode()
        self.files[key].write_bytes(data)
        self.pins[key]["sha256"] = hashlib.sha256(data).hexdigest()
        with self.assertRaisesRegex(ValueError, key):
            check.inspect_motion(self.files, self.pins)
