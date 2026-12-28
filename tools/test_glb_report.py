import json
from pathlib import Path
import struct
import tempfile
import unittest
from glb_report import report


class Header(unittest.TestCase):
    def setUp(self):
        tmp=tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.file=Path(tmp.name)/"test.glb"
        self.part=dict(attributes={"POSITION":0},indices=1)
        self.doc=dict(asset=dict(version="2.0"),accessors=[dict(count=4),dict(count=6)],
                      meshes=[dict(primitives=[self.part])])

    def check(self):
        data=json.dumps(self.doc).encode()
        data+=b" "*(-len(data)%4)
        self.file.write_bytes(struct.pack("<4sIII4s",b"glTF",2,20+len(data),len(data),b"JSON")+data)
        return report(self.file,1)

    def test_budget_and_uv(self):
        row=self.check()
        self.assertEqual(row["triangles"],2)
        self.assertIn("over_budget",row["flags"])
        self.assertIn("missing_uv0",row["flags"])
        self.part["attributes"]["TEXCOORD_0"]=2
        self.doc["accessors"].append(dict(count=4))
        self.doc["images"]=[dict(uri="../outside.png")]
        self.assertEqual(self.check()["flags"],["external_resources","over_budget"])

    def test_triangle_strip_and_invalid_index(self):
        self.part.pop("indices")
        self.part["mode"]=5
        self.assertEqual(self.check()["triangles"],2)
        self.part["indices"]=-1
        with self.assertRaises(ValueError):
            self.check()

    def test_bounded_read(self):
        self.file.write_bytes(struct.pack("<4sIII4s",b"glTF",2,20,2**30,b"JSON"))
        with self.assertRaises(ValueError):
            report(self.file,1)

    def test_construct_wire_overlay_does_not_inflate_triangle_budget(self):
        self.doc["meshes"][0]["primitives"].append(dict(self.part,mode=1))
        self.doc["animations"]=[{}]
        row=self.check()
        self.assertEqual((row["guides"],row["animations"],row["triangles"]),(1,1,2))
