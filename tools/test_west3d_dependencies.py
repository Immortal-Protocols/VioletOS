import importlib.util
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location("west3d_build", Path(__file__).with_name("west3d_build.py"))
recipe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(recipe)


class WestDependencies(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        self.fixed = self.root / "fixed engine"
        self.toolchain = self.root / "shipped toolchain"
        self.entry = self.file(self.fixed / "dead-west/app.c")
        self.header = self.file(self.fixed / "include/game.h")
        self.system = self.file(self.toolchain / "sysroot/include/stdio.h")
        self.depfile = self.fixed / "app.d"

    def file(self, path):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("/* source */")
        return path

    def escaped(self, path):
        return str(path).replace("\\", "\\\\").replace("$", "$$").replace(" ", "\\ ").replace("#", "\\#")

    def rule(self, paths):
        self.depfile.write_text("app.o: " + " \\\n ".join(self.escaped(p) for p in paths) + "\n")

    def test_only_fixed_and_shipped_inputs_pass_with_spaces(self):
        self.rule([Path("dead-west/app.c"), Path("include/game.h"), self.system])
        self.assertEqual(recipe.validate_dependencies(self.depfile, self.fixed, self.toolchain), [self.entry, self.header, self.system])

    def test_workspace_header_is_refused(self):
        outside = self.file(self.root / "approved workspace/untracked.h")
        self.rule([self.entry, outside])
        with self.assertRaisesRegex(ValueError, "uncaptured dependency"):
            recipe.validate_dependencies(self.depfile, self.fixed, self.toolchain)

    def test_sibling_prefix_and_link_escapes_are_refused(self):
        outside = self.file(self.root / "fixed engine-other/untracked.h")
        link = self.fixed / "include/link.h"
        link.symlink_to(outside)
        for candidate in [outside, link, Path("../fixed engine-other/untracked.h")]:
            self.rule([self.entry, candidate])
            with self.assertRaisesRegex(ValueError, "uncaptured dependency"):
                recipe.validate_dependencies(self.depfile, self.fixed, self.toolchain)

    def test_escaped_hash_and_dollar_remain_literal_paths(self):
        special = self.file(self.fixed / "include/cost$1#part.h")
        self.rule([self.entry, special])
        self.assertEqual(recipe.validate_dependencies(self.depfile, self.fixed, self.toolchain), [self.entry, special])

    def test_missing_entry_missing_file_and_invalid_rule_are_refused(self):
        self.rule([self.header])
        with self.assertRaisesRegex(ValueError, "omit"):
            recipe.validate_dependencies(self.depfile, self.fixed, self.toolchain)
        self.rule([self.entry, self.fixed / "missing.h"])
        with self.assertRaises(FileNotFoundError):
            recipe.validate_dependencies(self.depfile, self.fixed, self.toolchain)
        for bad in ["wrong.o: dead-west/app.c", "app.o: $(HOME)/file.h", "app.o: dead-west/app.c #comment", "app.o: path\\"]:
            self.depfile.write_text(bad)
            with self.assertRaises(ValueError):
                recipe.dependency_paths(self.depfile)


if __name__ == "__main__":
    unittest.main()
