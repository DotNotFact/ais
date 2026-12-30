import hashlib
import io
import json
from pathlib import Path
import tempfile
import unittest
import zipfile

from tools import discover as d, stage_weight as w


class Discovery(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)

    def test_tutor_and_dynamic_templates(self):
        goals = d.intent("Реклама репетитора английского")
        self.assertEqual(goals, ["photo","motion","video","voice"])
        for name in ["video_new", "api_new", "3d_new"]:
            (self.root / (name+".json")).touch()
        picks, other = d.local(goals,self.root,None)
        self.assertEqual(other,["video_new"])
        self.assertEqual({x["goal"] for x in picks},set(goals))

    def test_nested_inventory_requires_exact_filename(self):
        path = self.root / "video_test.json"
        def inventory(name):
            m = dict(name=name,directory="vae")
            node = {"properties":{"models":[m,m]}}
            path.write_text(json.dumps({"nodes":[],"definitions":{"subgraphs":[{"nodes":[node]}]}}))
            return d.inventory(path,self.root)
        (self.root/"vae").mkdir()
        (self.root/"vae"/"nvfp4.safetensors").write_bytes(b"x")
        self.assertEqual(inventory("int8.safetensors")["missing"],["vae/int8.safetensors"])
        self.assertEqual(inventory("nvfp4.safetensors")["present_by_name"],1)
        with self.assertRaises(ValueError):
            inventory("../bad")

    def test_metadata_fallback(self):
        def fake(tag):
            return [dict(id="test/model",pipeline_tag=tag,sha="a"*40,tags=["license:mit"]),
                    dict(id="test/tts",pipeline_tag="text-to-speech")]
        tag = "image-to-video"
        self.assertEqual(d.snapshot(tag,False,fake,self.root)["source"],"unavailable")
        first = d.snapshot(tag,True,fake,self.root)
        self.assertEqual(first["source"],"live")
        self.assertEqual(len(first["candidates"]),1)
        old = d.snapshot(tag,True,lambda t:[],self.root)
        self.assertEqual(old["source"],"cache")
        self.assertEqual(first["fetched"],old["fetched"])
        self.assertEqual(old["refresh_error"],"ValueError")

    def test_wheel_is_not_executed(self):
        data = io.BytesIO()
        with zipfile.ZipFile(data,"w") as archive:
            archive.writestr("comfyui_workflow_templates_json/templates/video_demo.json","{}")
            archive.writestr("../bad.py","raise Exception()")
        body = data.getvalue()
        wheel = dict(filename="x-none-any.whl",url="https://files.pythonhosted.org/a",
                     size=len(body),digests={"sha256":hashlib.sha256(body).hexdigest()})
        def read(url,limit=None):
            if limit:
                return body
            return json.dumps(dict(info={"version":"2"},urls=[wheel]))
        self.assertEqual(d.workflow_names(read),[dict(workflow="video_demo",version="2")])
        wheel["digests"]["sha256"] = "0"*64
        with self.assertRaises(ValueError):
            d.workflow_names(read)

    def test_pinned_staging_checks_size_digest_and_no_overwrite(self):
        rev, data = "b"*40, b"fixture"
        sha = hashlib.sha256(data).hexdigest()
        filename = "vae/demo.safetensors"
        info = dict(sha=rev,cardData={"license":"mit"},
                    siblings=[dict(rfilename=filename,size=len(data),lfs={"sha256":sha})])
        plan = w.resolve("demo/test",rev,filename,lambda url:json.dumps(info))
        def fake(**kwargs):
            self.assertEqual(kwargs["revision"],rev)
            self.assertIs(kwargs["token"],False)
            dest = kwargs["local_dir"]/kwargs["filename"]
            dest.parent.mkdir()
            dest.write_bytes(data)
            return dest
        with self.assertRaises(ValueError):
            w.fetch(plan,self.root,"c"*64,fake)
        path = w.fetch(plan,self.root,sha,fake)
        self.assertEqual(path.read_bytes(),data)
        with self.assertRaises(ValueError):
            w.fetch(plan,self.root,sha,fake)
        with self.assertRaisesRegex(ValueError,"SHA-256"):
            w.fetch(dict(plan,sha256="0"*64),self.root,"0"*64,fake)

    def test_no_code_or_unpinned_downloads(self):
        for path in ["../bad.safetensors","x.py","foo.zip","x.exe","a/../x.safetensors"]:
            with self.assertRaises(ValueError):
                w.resolve("demo/test","0"*40,path,lambda url:self.fail(url))
        with self.assertRaises(ValueError):
            w.resolve("demo/test","main","x.safetensors",lambda url:self.fail(url))
