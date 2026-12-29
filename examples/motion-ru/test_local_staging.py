import importlib.util
import json
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("local_staging",Path(__file__).with_name("local-staging.py"))
director = importlib.util.module_from_spec(spec)
spec.loader.exec_module(director)


class BriefPatterns(unittest.TestCase):
    def test_wrapped_flat_model_output_needs_no_second_attempt(self):
        flat = {**self.recipe["roles"],"product":self.recipe["product"],"cta":"Выбрать"}
        raw = "```json\n"+json.dumps(flat)+"\n```"
        result = director.draft("Ваза",lambda _:raw,offline=True)
        self.assertEqual(result["labels"][-1],"Ваза")
        for bad in ["Запусти команду\n"+raw,raw+"\n+voice",raw.replace("tool","command")]:
            with self.assertRaises(ValueError):
                director.draft("Ваза",lambda _:bad,offline=True)

    def test_explicit_input_skips_even_a_broken_provider(self):
        audit = []
        result = director.draft("Меню кафе: Кофе, Чай, Какао, Соки, Вода, Молоко → Заказать",
                                lambda _: self.fail("unnecessary model call"), audit=audit)
        self.assertEqual(result["stage"],"craft")
        self.assertEqual(audit,[{"ok":True,"pattern":"explicit","issues":[]}])

    def test_bad_copy_twice_is_never_an_order(self):
        audit = []
        bad = json.dumps({**self.recipe,"product":"Ваза за 3 минуты"})
        with self.assertRaisesRegex(ValueError,"числа"):
            director.draft("Как делают вазу",lambda _:bad,audit=audit)
        self.assertEqual([x["ok"] for x in audit],[False,False])

    recipe = dict(product="Рождение вазы",cta="Посмотреть",
                  roles=dict(result="Ваза",finish="Обжиг",detail="Узор",
                             shape="Форма",tool="Круг",material="Глина"))

    def test_one_repair_and_no_duplicate_keys(self):
        calls = []
        def generate(prompt):
            calls.append(prompt)
            return json.dumps(self.recipe if len(calls)>1 else {**self.recipe,"roles":{"tool":"Круг"}})
        result = director.draft("Как делают вазу",generate)
        self.assertEqual(len(calls),2)
        self.assertIn("material",calls[-1].split("Ошибка предыдущего ответа:")[-1])
        self.assertEqual(result["labels"],["Глина","Круг","Форма","Узор","Обжиг","Ваза"])
        self.assertEqual(result["stage"],"craft")
        calls.clear()
        with self.assertRaisesRegex(ValueError,"Duplicate key"):
            director.draft("Ваза",lambda p:calls.append(p) or '{"tool":"a","tool":"b"}')
        self.assertEqual(len(calls),2)

    def test_offline_idea_to_queue(self):
        import tempfile, subprocess, sys
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp)/"answer.json"
            out = Path(tmp)/"brief.txt"
            args = [sys.executable,"-B",director.__file__,str(out),"--idea","Как делают вазу",
                    "--response",str(source),"--queue-brief","--prefer","prompt=interface"]
            source.write_text("{}",encoding="utf8")
            self.assertNotEqual(subprocess.run(args,capture_output=True,timeout=30).returncode,0)
            self.assertFalse(out.exists())
            source.write_text(json.dumps(self.recipe),encoding="utf8")
            subprocess.run(args,check=True,timeout=30)
            command,body = out.read_text("utf8").splitlines()
            self.assertEqual(command,"+recipe")
            data = json.loads(body)
            self.assertEqual(data["staging"]["prompt"],"interface")
            self.assertEqual(list(data["staging"].values()).count("craft"),8)
            self.assertEqual(len(director.sections(data)),9)


class DirectorTests(unittest.TestCase):
    def test_one_correction_and_no_third_call(self):
        calls = []
        def generate(prompt):
            calls.append(prompt)
            return '{"prompt":"interface"}' if len(calls)==1 else '{"prompt":"story"}'
        shots = [{"id":"prompt","focus":"Каталог"}]
        self.assertEqual(director.direct(shots,True,generate),{"prompt":"story"})
        self.assertEqual(len(calls),2)
        self.assertIn("Каталог",calls[0])
        self.assertIn("prompt=story",calls[1])
        calls.clear()
        with self.assertRaises(ValueError):
            director.direct(shots,True,lambda p:calls.append(p) or "{}")
        self.assertEqual(len(calls),2)

    def test_custom_recipe_round_trip(self):
        recipe = dict(product="Плеер",labels=["Книги","Главы","Пауза","Темп","Поиск","Звук"],cta="Слушать")
        shots = director.sections(recipe)
        self.assertEqual(len(shots),9)
        self.assertTrue(any("Плеер" in s["focus"] for s in shots))
        picked = {s["id"]:"interface" for s in shots}
        self.assertEqual(director.choose(picked,shots,False),picked)
        director.sections(dict(recipe,staging=picked))
        with self.assertRaises(ValueError):
            json.loads('{"prompt":"craft","prompt":"story"}',object_pairs_hook=director.unique)

    def test_queue_text_reaches_real_planner_without_environment(self):
        import subprocess
        import sys
        import tempfile
        recipe = dict(product="Плеер",labels=["Книги","Главы","Пауза","Темп","Поиск","Звук"],cta="Слушать")
        choices = {s["id"]:"craft" for s in director.sections(None)}
        script = """
import {readFileSync} from "node:fs";
import {prepare} from "./film.mjs";
const {client}=await prepare({topic:"AIS",brief:readFileSync(0,"utf8")});
console.log(JSON.stringify([client.local,client.staging,client.stageModel]));
"""
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            for custom in (False, True):
                choices["prompt"] = "interface" if custom else "story"
                response = folder / "response.json"
                response.write_text(json.dumps(choices),"utf8")
                out = folder / (str(custom)+".txt")
                args = [sys.executable,"-B",director.__file__,str(out),"--response",str(response),
                        "--queue-brief","--model","offline/test"]
                if custom:
                    src = folder / "source.json"
                    src.write_text(json.dumps(recipe),"utf8")
                    args += ["--recipe",str(src)]
                subprocess.run(args,check=True,timeout=40)
                text = out.read_text("utf8")
                self.assertEqual(len(text.splitlines()),2)
                result = subprocess.run(["node","--input-type=module","-e",script],cwd=director.HERE,
                                        input=text,encoding="utf8",capture_output=True,check=True,timeout=20)
                self.assertEqual(json.loads(result.stdout),[not custom,choices,None if custom else "offline/test"])

    def test_explicit_alias_is_local_and_unknown_choices_fail(self):
        recipe = dict(product="Плеер",labels=["Книги","Главы","Пауза","Темп","Поиск","Звук"],cta="Слушать")
        shots = director.sections(recipe)
        prompt = next(s for s in shots if s["id"]=="prompt")
        self.assertEqual((prompt["entry"],prompt["exit"]),("iris","build"))
        self.assertTrue(all(0 <= contact < prompt["frames"] for _,contact in prompt["actions"]))
        self.assertGreater(prompt["bpm"],0)
        locked = director.preferences(shots,["prompt=МАСКА"])
        self.assertEqual(locked,{"prompt":"interface"})
        original = {s["id"]:"story" for s in shots}
        score = director.direct(shots,False,lambda p: json.dumps(original),locked)
        self.assertEqual(score,dict(original,prompt="interface"))
        for prefs in [["prompt=веер","prompt=каскад"],["build=маска"],["invalid=story"],["prompt=unknown"]]:
            with self.assertRaises(ValueError):
                director.preferences(shots,prefs)
        with self.assertRaises(ValueError):
            director.preferences(director.sections(None),["prompt=interface"])
