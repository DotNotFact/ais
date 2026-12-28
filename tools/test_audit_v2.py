import unittest

from audit_v2 import ROOT, capabilities, facade_methods, facade_report, inventory, validate, variants


class AuditTests(unittest.TestCase):
    def test_scopes_and_literals(self):
        from surface_inventory import classifications, scan
        src = '\n'.join([
            r'// C:\test "Комментарий"',
            r'#[cfg(test)]',
            r'mod tests { fn example(){ let url = "http://127.0.0.1:8000";',
            r'let x = r#"Строка с } и //"#; } }',
            r'fn main(){ show("Привет"); } // d:\history',
            r'let x = r#"Путь C:\demo"#;',
            r'button.child("Open");',
        ])
        values, tests, comments = scan(src)
        self.assertEqual([n for n,_ in values],[5,6,7])
        hits = list(classifications(src.splitlines(), tests, comments))
        self.assertEqual([(n,k) for n,k,_ in hits],[(1,"comment"),(3,"test"),(5,"comment"),(6,"default?")])
        self.assertEqual(scan(src,True)[0],[])

    def test_port_is_not_source_line(self):
        from surface_inventory import classifications
        rows = list(classifications(["// file.rs:188", "addr = localhost:8088", "listen_port = 8054"],set(),{}))
        self.assertEqual([row[0] for row in rows],[2,3])

    def test_inventory_does_not_export_values(self):
        from surface_inventory import reports
        from pathlib import Path
        import tempfile
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            src = root / "crates/studio-ui/src/lib.rs"
            src.parent.mkdir(parents=True)
            src.write_text(r'let folder = r"C:\Users\private_name\ЛичныеДанные";',encoding="utf8")
            output = reports(root)
            for report in output.values():
                self.assertIn("lib.rs#1",report)
                self.assertNotIn("private_name",report)
                self.assertNotIn("ЛичныеДанные",report)
            self.assertIn("profile",output["vendor-paths.md"])

    def test_facade(self):
        src = (ROOT / "crates/studio-api/src/read.rs").read_text("utf8")
        methods = facade_methods(src)
        self.assertIn("recipes", methods)
        self.assertIn("generate_prompt", methods)
        self.assertNotIn("open_app", methods)
        self.assertNotIn("append_plugins", methods)
        report = facade_report(ROOT)
        recipes = next(line for line in report.splitlines() if line.startswith("| [recipes]"))
        for term in ("Сверить выбор", "UI (", "HTTP ("):
            self.assertIn(term, recipes)
        with self.assertRaises(ValueError):
            facade_methods(src + "\n" + src)

    def test_inventory(self):
        report = inventory(ROOT)
        self.assertIn("## studio-brief", report)
        self.assertIn("[enum Engine]", report)
        self.assertIn("[struct Recipe]", report)
        self.assertIn("ThreeD", capabilities(ROOT))

    def test_rejects_drift(self):
        for names in (["Foo", "New"], [], ["Foo", "Foo"]):
            with self.assertRaises(ValueError):
                validate(names, {"Foo": "foo"})

    def test_requires_unit_variant(self):
        self.assertEqual(variants('pub enum Kind {\n #[serde(rename = "3d")]\n ThreeD,\n}', "Kind"), ["ThreeD"])
        with self.assertRaises(ValueError):
            variants("pub enum Kind {\n Custom(String),\n}", "Kind")
