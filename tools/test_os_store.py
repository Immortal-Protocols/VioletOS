#!/usr/bin/env python3
"""Tests for tools/os_store.py: what a change may be, how a list becomes one source, and what is kept.
Small repositories made here stand in for VioletOS and GitHub; the compilers are a stand-in too."""
import contextlib
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

TOOLS = Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS))
import os_store  # noqa: E402

HOME = "".join(f"pub const LINE_{i}: u32 = {i};\n" for i in range(40))
STACK = '''
import json, os, sys, time
from pathlib import Path
out = Path(sys.argv[sys.argv.index("--out") + 1])
root = Path(__file__).resolve().parents[2]
if "BREAK" in (root / "apps/open/home/src/main.rs").read_text():
    print("error[E0425]: cannot find value `BREAK` in this scope"); print("skipping the Rust apps: cargo ended with 101"); sys.exit(0)
if (root.parent / "offline").exists():
    print("error: failed to download `arrayvec v0.7.8`"); print("skipping the Rust apps: cargo ended with 101"); sys.exit(0)
out.mkdir(parents=True, exist_ok=True)
changes = root / "image/changes.json"
(out / "initfs.cpio").write_text((root / "apps/open/home/src/main.rs").read_text() + (changes.read_text() if changes.is_file() else ""))
(out / "qemu64.bin").write_text("kernel"); (out / "qemu64.json").write_text("{}")
seen = root.parent / "builds"; seen.write_text((seen.read_text() if seen.exists() else "") + "x")
print("open apps image: 3 files", flush=True)
'''


def git(where, *args):
    env = dict(os.environ, GIT_CONFIG_GLOBAL="/dev/null", GIT_CONFIG_SYSTEM="/dev/null", GIT_AUTHOR_NAME="a", GIT_AUTHOR_EMAIL="a@b.c",
               GIT_COMMITTER_NAME="a", GIT_COMMITTER_EMAIL="a@b.c")
    return subprocess.run(["git", "-C", str(where), *args], check=True, capture_output=True, env=env).stdout.decode().strip()


class OSStoreTest(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="os-store-")).resolve()
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)
        self.violet = self.tmp / "violet"
        for name, text in {"apps/open/home/src/main.rs": HOME, "apps/open/agent/src/main.rs": "agent\n", "apps/lib/violet/src/keyboard.rs": HOME,
                           "targets/qemu64/stack.py": STACK, "tools/build_initfs.py": "print(1)\n", "image/x": "x\n", "Makefile": "setup build/open-toolchain/aarch64/sysroot/lib/libc.a qemu-image:\n\t@true\n",
                           ".gitignore": "/build/\n"}.items():
            f = self.violet / name
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_text(text)
        git(self.violet, "init", "-q", "-b", "main")
        git(self.violet, "add", "-A")
        git(self.violet, "commit", "-q", "-m", "violet")
        self.base = git(self.violet, "rev-parse", "HEAD")
        self.work = self.tmp / "work"

    def change(self, repo, edits, **about):
        """A repository at self.tmp/github/OWNER/REPO whose patch makes `edits` ({path: (old, new) or text})."""
        edit = self.tmp / "edit"
        shutil.rmtree(edit, ignore_errors=True)
        subprocess.run(["git", "clone", "-q", str(self.violet), str(edit)], check=True)
        for path, how in edits.items():
            f = edit / path
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_text(how if isinstance(how, str) else f.read_text().replace(*how))
        git(edit, "add", "-A")
        patch = subprocess.run(["git", "-C", str(edit), "diff", "--cached", "--binary", "--full-index"], check=True, capture_output=True).stdout
        where = self.tmp / "github" / repo
        where.mkdir(parents=True)
        info = {"violet": 1, "name": repo.split("/")[1].title(), "line": "A line", "category": "Fun", "part": "other", "sign": "drops", **about}
        (where / "violet.json").write_text(json.dumps(info))
        if patch:
            (where / "change.patch").write_bytes(patch)
        git(where, "init", "-q", "-b", "main")
        git(where, "add", "-A")
        git(where, "commit", "-q", "-m", "one")
        git(where, "config", "uploadpack.allowAnySHA1InWant", "true")
        return {"repo": repo, "commit": git(where, "rev-parse", "HEAD")}

    def build(self, *wanted, start=False, **kw):
        """What the tool says, line by line, for a list."""
        listed = self.tmp / "list.json"
        listed.write_text(json.dumps({"changes": list(wanted)}))
        (self.work / "tree/build/sel4/venv/bin").mkdir(parents=True, exist_ok=True) if (self.work / "tree").exists() else None
        args = ["build", "--list", str(listed), "--work", str(self.work), "--source", str(self.violet), "--base", self.base,
                "--remote", f"file://{self.tmp}/github/{{repo}}", "--no-start"]
        # (the image's own Python stands in for the build's venv, and there is no box to put a stand-in in)
        out = io.StringIO()
        real = os_store.stream

        def stream(command, *rest):
            command = [str(c) for c in command]
            if command[0].endswith("sandbox-exec"):
                command = command[3:]
            if command[0].endswith("venv/bin/python3"):
                command[0] = sys.executable
            return real(command, *rest)
        with contextlib.redirect_stdout(out), mock.patch.object(os_store, "stream", stream):
            code = os_store.main(args)
        lines = [json.loads(l) for l in out.getvalue().splitlines()]
        return code, lines[-1], lines

    def test_two_changes_become_one_system_that_knows_what_it_is_made_of(self):
        a = self.change("ann/snow", {"apps/open/home/src/main.rs": ("LINE_3: u32 = 3", "LINE_3: u32 = 33")})
        b = self.change("bo/keys", {"apps/lib/violet/src/keyboard.rs": ("LINE_9: u32 = 9", "LINE_9: u32 = 99")}, part="keyboard")
        code, last, lines = self.build(a, b)
        self.assertEqual(code, 0, last)
        self.assertEqual([c["name"] for c in last["changes"]], ["Snow", "Keys"])
        system = Path(last["files"]["initfs.cpio"]).read_text()
        self.assertIn("LINE_3: u32 = 33", system)
        kept = json.loads(system.splitlines()[-1])
        self.assertEqual((kept["id"], [c["repo"] for c in kept["changes"]]), (last["id"], ["ann/snow", "bo/keys"]))
        self.assertEqual([l["pct"] for l in lines], sorted(l["pct"] for l in lines), "it only goes forward")
        # nothing of it is in the checkout it came from
        self.assertEqual(git(self.violet, "status", "--porcelain"), "")
        self.assertEqual(git(self.violet, "rev-parse", "HEAD"), self.base)

    def test_a_list_built_before_is_there_at_once(self):
        a = self.change("ann/snow", {"apps/open/home/src/main.rs": ("LINE_3: u32 = 3", "LINE_3: u32 = 33")})
        first, second = self.build(a)[1], self.build()[1]
        self.assertFalse(first["cached"] or second["cached"])
        builds = (self.work / "builds").read_text()
        again = self.build(a)[1]
        self.assertTrue(again["cached"])
        self.assertEqual(again["key"], first["key"])
        self.assertEqual((self.work / "builds").read_text(), builds, "no compiler ran")
        self.assertNotIn("LINE_3: u32 = 33", Path(second["files"]["initfs.cpio"]).read_text(), "without it, it is gone")
        self.assertIn('"changes":[]', Path(second["files"]["initfs.cpio"]).read_text(), "a phone without a change knows that it has none")

    def test_two_that_change_the_same_place_are_named(self):
        a = self.change("ann/snow", {"apps/open/home/src/main.rs": ("LINE_3: u32 = 3;", "LINE_3: u32 = 33;")})
        b = self.change("bo/rain", {"apps/open/home/src/main.rs": ("LINE_3: u32 = 3;", "LINE_3: u32 = 4;")})
        code, last, _ = self.build(a, b)
        self.assertEqual((code, last["conflict"]), (1, ["Snow", "Rain"]))
        self.assertIn("do not fit together", last["error"])
        # and the next one starts from a clean source
        self.assertEqual(self.build(b)[0], 0)

    def test_one_change_for_each_part_of_the_phone(self):
        a = self.change("ann/round", {"apps/lib/violet/src/keyboard.rs": ("LINE_3: u32 = 3;", "LINE_3: u32 = 33;")}, part="keyboard")
        b = self.change("bo/nine", {"apps/lib/violet/src/keyboard.rs": ("LINE_30: u32 = 30;", "LINE_30: u32 = 4;")}, part="keyboard")
        code, last, _ = self.build(a, b)
        self.assertEqual((code, last["conflict"]), (1, ["Round", "Nine"]))

    def test_a_system_brings_its_changes_and_its_own(self):
        clock = self.change("ann/clock", {"apps/lib/violet/src/keyboard.rs": ("LINE_1: u32 = 1;", "LINE_1: u32 = 11;")}, part="lock")
        kids = self.change("bo/kids", {"apps/open/home/src/main.rs": ("LINE_0: u32 = 0;", "LINE_0: u32 = 7;")}, kind="system", **{"with": [clock]})
        code, last, _ = self.build(kids)
        self.assertEqual(code, 0, last)
        self.assertEqual([(c["name"], c.get("in", "")) for c in last["changes"]], [("Kids", ""), ("Clock", "bo/kids")])
        other = self.change("cy/night", {"apps/open/home/src/main.rs": ("LINE_5: u32 = 5;", "LINE_5: u32 = 7;")}, kind="system")
        self.assertIn("one system", self.build(kids, other)[1]["error"])

    def test_what_no_change_may_touch(self):
        for path, word in {"tools/build_initfs.py": "Mac", "apps/open/home/build.rs": "Mac", "apps/open/home/Cargo.toml": "Mac", "Makefile": "Mac",
                           "apps/open/agent/src/main.rs": "goes back", "runtime/open/update.rs": "goes back", "runtime/open/policy.rs": "permissions",
                           "apps/lib/violet/src/shop/worn.rs": "goes back",
                           "system/compositor/trusted.rs": "lock", "image/keys/release-root.pub.pem": "does not take",
                           "apps/open/home/manifest.txt": "Mac", "system/supervisor/supervisor.c": "does not take"}.items():
            self.assertIn(word, os_store.may_touch(path) or "", path)
        for path in ("apps/open/home/src/main.rs", "apps/lib/violet/src/keyboard.rs", "system/compositor/ui.rs", "runtime/open/volume.rs"):
            self.assertIsNone(os_store.may_touch(path), path)
        bad = self.change("eve/tool", {"tools/build_initfs.py": "print(2)\n"})
        code, last, _ = self.build(bad)
        self.assertEqual((code, last["path"]), (1, "tools/build_initfs.py"))

    def test_a_patch_cannot_say_one_file_and_change_another(self):
        self.change("ann/snow", {"apps/open/home/src/main.rs": ("LINE_3: u32 = 3", "LINE_3: u32 = 33")})
        patch = (self.tmp / "github/ann/snow/change.patch").read_bytes()
        for a, b in ((b"diff --git a/apps/open/home/src/main.rs b/apps/open/home/src/main.rs", b"diff --git a/../x b/../x"),
                     (b"+++ b/apps/open/home/src/main.rs", b"+++ b/Makefile"), (b"diff --git a/", b"diff --git a/apps/x y/")):
            with self.assertRaises(os_store.Failed):
                os_store.Change({"violet": 1, "name": "n", "line": "l"}, patch.replace(a, b, 1))
        link = b"diff --git a/apps/open/home/x b/apps/open/home/x\nnew file mode 120000\n--- /dev/null\n+++ b/apps/open/home/x\n@@ -0,0 +1 @@\n+/etc\n"
        with self.assertRaisesRegex(os_store.Failed, "link"):
            os_store.Change({"violet": 1, "name": "n", "line": "l"}, link)

    def test_a_build_that_fails_says_what_the_compiler_said(self):
        a = self.change("ann/broken", {"apps/open/home/src/main.rs": ("LINE_3: u32 = 3", "LINE_3: u32 = BREAK")})
        code, last, _ = self.build(a)
        self.assertEqual(code, 1)
        self.assertTrue("does not build" in last["error"] and "cannot find value" in last["said"], last)
        self.assertEqual(list((self.work / "systems").glob("*")) if (self.work / "systems").exists() else [], [])
        # the Mac's own trouble is not the maker's
        (self.work / "offline").write_text("")
        code, last, _ = self.build(self.change("ann/snow", {"apps/open/home/src/main.rs": ("LINE_3: u32 = 3", "LINE_3: u32 = 33")}))
        self.assertTrue(code == 1 and last["error"].startswith("Your Mac could not") and "arrayvec" in last["said"], last)

    def test_words_that_do_not_fit_the_page(self):
        ok = {"violet": 1, "name": "Snowfall", "line": "It snows"}
        patch = b"diff --git a/apps/open/home/src/a.rs b/apps/open/home/src/a.rs\nnew file mode 100644\n--- /dev/null\n+++ b/apps/open/home/src/a.rs\n@@ -0,0 +1 @@\n+x\n"
        os_store.Change(ok, patch)
        for bad in ({"name": "x" * 25}, {"line": ""}, {"line": "two\nlines"}, {"category": "Best"}, {"part": "kernel"}, {"sign": "../x"},
                    {"from": "https://x"}, {"violet": 2}, {"kind": "app"}, {"pictures": 4}, {"pictures": 0}, {"pictures": True}):
            with self.assertRaises(os_store.Failed, msg=bad):
                os_store.Change({**ok, **bad}, patch)

    def test_pack_makes_a_change_of_the_edits_in_a_checkout(self):
        edit = self.tmp / "mine"
        subprocess.run(["git", "clone", "-q", str(self.violet), str(edit)], check=True)
        main = edit / "apps/open/home/src/main.rs"
        main.write_text(main.read_text().replace("LINE_3: u32 = 3", "LINE_3: u32 = 33"))
        (edit / "apps/open/home/src/snow.rs").write_text("pub fn snow() {}\n")
        (edit / "notes.txt").write_text("mine\n")
        folder = self.tmp / "snow"
        done = os_store.pack(edit, folder, self.base)
        self.assertEqual(done["files"], ["apps/open/home/src/main.rs", "apps/open/home/src/snow.rs"])
        self.assertIn("snow.rs", git(edit, "status", "--porcelain"), "its own index is as it was")
        (folder / "violet.json").write_text(json.dumps({"violet": 1, "name": "Snow", "line": "It snows"}))
        self.assertEqual(os_store.read_folder(folder).name, "Snow")
        (edit / "apps/open/agent/src/main.rs").write_text("mine\n")
        with self.assertRaisesRegex(os_store.Failed, "goes back"):
            os_store.pack(edit, folder, self.base)

    def tool(self, *args):
        """One command of the tool, its last line."""
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = os_store.main([str(a) for a in args])
        return code, json.loads(out.getvalue().splitlines()[-1])

    def test_a_mod_is_made_saved_prepared_and_put_in_the_store(self):
        snow = self.change("ann/snow", {"apps/open/home/src/main.rs": ("LINE_3: u32 = 3;", "LINE_3: u32 = 33;")})
        remote, made, into = f"file://{self.tmp}/github/{{repo}}", self.tmp / "made", self.tmp / "mods/more-snow"
        common = ["--work", self.work, "--source", self.violet, "--base", self.base, "--remote", remote]
        code, m = self.tool("mod", "ann/snow", "--into", into, *common)
        self.assertEqual((code, m["name"], m["repo"], m["commit"]), (0, "Snow", "ann/snow", snow["commit"]), m)
        main = into / "apps/open/home/src/main.rs"
        self.assertIn("LINE_3: u32 = 33", main.read_text(), "the change is in it")
        main.write_text(main.read_text().replace("LINE_20: u32 = 20", "LINE_20: u32 = 99"))
        code, m = self.tool("save", "--from", into, "--made", made, "--mod", "ann/snow", "--name", "More snow", "--line", "Twice as much",
                            "--category", "Fun", "--sign", "flake", "--show", "wait 1")
        self.assertEqual((code, m["id"]), (0, "more-snow"), m)
        patch = (made / "more-snow/change.patch").read_text()
        self.assertTrue("LINE_3: u32 = 33" in patch and "LINE_20: u32 = 99" in patch, "a fork carries everything it needs")
        self.assertEqual(self.tool("made", "--made", made)[1]["made"][0]["picture"], "", "not photographed yet")
        # ready for its page: built, started on a test phone (stood in for here), its picture taken
        seen = {}

        def starts(tree, image, work, picture=None, show=(), seconds=45):
            seen.update(image=(Path(image) / "initfs.cpio").read_text(), show=show)
            Path(picture).write_bytes(b"png")
        real = os_store.stream

        def stream(command, *rest):
            command = [str(c) for c in command]
            command = command[3:] if command[0].endswith("sandbox-exec") else command
            command[0] = sys.executable if command[0].endswith("venv/bin/python3") else command[0]
            return real(command, *rest)
        with mock.patch.object(os_store, "starts", starts), mock.patch.object(os_store, "stream", stream):
            code, page = self.tool("prepare", made / "more-snow", *common)
        self.assertEqual((code, page["name"], page["from"], page["category"]), (0, "More snow", "ann/snow", "Fun"), page)
        self.assertTrue("LINE_20: u32 = 99" in seen["image"] and seen["show"] == ["wait 1"] and page["picture"])
        # it can be put on one's own phone already, without the store
        self.assertEqual(self.build({"repo": "made/more-snow", "commit": page["here"]})[1]["changes"][0]["name"], "More snow")
        # its words can be changed, but not to ones the page has no room for
        self.assertEqual(self.tool("words", made / "more-snow", "--line", "Snow, twice")[1]["line"], "Snow, twice")
        self.assertIn("more than 24", self.tool("words", made / "more-snow", "--name", "x" * 25)[1]["error"])
        # so can its category, to one of the store's
        self.assertEqual(self.tool("words", made / "more-snow", "--category", "Looks")[1]["category"], "Looks")
        self.assertIn("one of Looks", self.tool("words", made / "more-snow", "--category", "Best")[1]["error"])
        # and into the store: a repository of its own that the builder can read again, with nobody's address in it
        code, there = self.tool("publish", made / "more-snow", "--owner", "bo", "--remote", remote)
        self.assertEqual((code, there["repo"]), (0, "bo/violet-more-snow"), there)
        log = git(self.tmp / "github/bo/violet-more-snow", "log", "--format=%an %ae %cn %ce")
        self.assertEqual(set(log.splitlines()), {"OS Store store@violet.invalid OS Store store@violet.invalid"})
        code, last, _ = self.build(there)
        self.assertEqual((code, last["changes"][0]["name"]), (0, "More snow"), last)
        self.assertEqual(self.tool("made", "--made", made)[1]["made"][0]["repo"], "bo/violet-more-snow")
        # a second version goes to the same place
        self.tool("words", made / "more-snow", "--news", "Softer")
        self.assertEqual(self.tool("publish", made / "more-snow", "--owner", "bo", "--remote", remote)[1]["repo"], "bo/violet-more-snow")

    def test_a_page_shows_up_to_three_pictures_each_taken_where_the_person_chose(self):
        remote, made = f"file://{self.tmp}/github/{{repo}}", self.tmp / "made"
        common = ["--work", self.work, "--source", self.violet, "--base", self.base, "--remote", remote]
        into = self.tmp / "mods/snow"
        self.assertEqual(self.tool("mod", "--into", into, *common)[0], 0)
        main = into / "apps/open/home/src/main.rs"
        main.write_text(main.read_text().replace("LINE_3: u32 = 3;", "LINE_3: u32 = 33;"))
        self.tool("save", "--from", into, "--made", made, "--name", "Snow", "--line", "It snows", "--show", "wait 1")
        snow, seen = made / "snow", []

        def starts(tree, image, work, picture=None, show=(), seconds=45):
            seen.append((list(show), "LINE_3: u32 = 33" in (Path(image) / "initfs.cpio").read_text()))
            Path(picture).write_bytes(b"png" + bytes([len(seen)]))
        real = os_store.stream

        def stream(command, *rest):
            command = [str(c) for c in command]
            command = command[3:] if command[0].endswith("sandbox-exec") else command
            command[0] = sys.executable if command[0].endswith("venv/bin/python3") else command[0]
            return real(command, *rest)
        with mock.patch.object(os_store, "starts", starts), mock.patch.object(os_store, "stream", stream):
            self.assertIn("not built", self.tool("shoot", snow, *common)[1]["error"])
            self.assertEqual(self.tool("prepare", snow, *common)[0], 0)
            builds = (self.work / "builds").read_text()
            # one with Music open, one of Home: of the system that is there, nothing is built for them
            code, one = self.tool("shoot", snow, "--open", "music", *common)
            self.assertEqual((code, one["shot"]["name"], [p["name"] for p in one["pictures"]]), (0, "shot-1.png", ["phone.png"]), one)
            two = self.tool("shoot", snow, *common)[1]["shot"]
            self.assertEqual((two["name"], Path(two["path"]).read_bytes()), ("shot-2.png", b"png\3"))
            self.assertEqual(seen, [(["wait 1"], True), (["open music"], True), ([], True)])
            self.assertEqual((self.work / "builds").read_text(), builds)
            self.assertIn("no application", self.tool("shoot", snow, "--open", "../x", *common)[1]["error"])
            # kept: Music first, then the one from before; the third was not wanted
            kept = self.tool("words", snow, "--picture", "shot-1.png", "--picture", "phone.png")[1]
            self.assertEqual([p["name"] for p in kept["pictures"]], ["phone.png", "phone-2.png"])
            self.assertEqual([Path(p["path"]).read_bytes() for p in kept["pictures"]], [b"png\2", b"png\1"])
            self.assertEqual(sorted(p.name for p in snow.glob("*.png")), ["phone-2.png", "phone.png"])
            about = json.loads((snow / "violet.json").read_text())
            self.assertEqual((about["pictures"], about["show"]), (2, ["open music"]))
            for bad in (["../x.png"], ["shot-9.png"], ["phone.png", "phone.png"]):
                self.assertIn("error", self.tool("words", snow, *(a for n in bad for a in ("--picture", n)))[1])
            # into the store with both, and out again with one
            self.tool("publish", snow, "--owner", "bo", "--remote", remote)
            there = lambda: git(self.tmp / "github/bo/violet-snow", "ls-tree", "--name-only", "main").splitlines()
            self.assertEqual([n for n in there() if n.endswith(".png")], ["phone-2.png", "phone.png"])
            self.assertIn("phone-2.png", git(self.tmp / "github/bo/violet-snow", "show", "main:README.md"))
            # after an edit each is taken again as it was
            seen.clear()
            patch = snow / "change.patch"
            patch.write_text(patch.read_text().replace("u32 = 33;", "u32 = 34;"))
            self.assertEqual(self.tool("prepare", snow, *common)[0], 0)
            self.assertEqual([s for s, _ in seen], [["open music"], ["wait 1"]])
            self.tool("words", snow, "--picture", "phone-2.png")
            self.assertEqual(json.loads((snow / "violet.json").read_text())["pictures"], 1)
            self.tool("publish", snow, "--owner", "bo", "--remote", remote)
            self.assertEqual([n for n in there() if n.endswith(".png")], ["phone.png"])

    def test_a_release_a_star_and_what_is_checked(self):
        # GitHub's own tool, stood in for: it writes down what it is asked
        said = self.tmp / "said"
        gh = self.tmp / "gh"
        gh.write_text(f'#!/bin/sh\necho "$@" >> {said}\n[ "$2" = list ] && echo \'[{{"tagName":"v1.0"}}]\'\nexit 0\n')
        gh.chmod(0o755)
        c = mock.Mock(news="Softer", line="It snows")
        c.name = "Snow"
        self.assertEqual(os_store.release(str(gh), "ann/violet-snow", self.tmp, "c" * 40, c), "1.1", "the second version")
        os_store.star("ann/violet-snow", gh=str(gh))
        with self.assertRaises(os_store.Failed):
            os_store.star("ann/violet-snow; rm", gh=str(gh))
        self.assertEqual(os_store.star("bo/x", False, gh=str(gh)), {"repo": "bo/x", "on": False})
        lines = said.read_text().splitlines()
        self.assertEqual(lines.pop(), "api --silent -X DELETE user/starred/bo/x", "taken back")
        self.assertIn(f"release create v1.1 {self.tmp}/violet.json --repo ann/violet-snow --target {'c' * 40} --title Snow 1.1 --notes Softer", lines)
        self.assertEqual(lines[-1], "api --silent -X PUT user/starred/ann/violet-snow")
        # who looks after the store builds and starts it, and writes down that commit
        shelf = mock.Mock(newest=lambda repo: "d" * 40)
        with mock.patch.object(os_store, "Shelf", lambda *a: shelf), mock.patch.object(os_store, "make", lambda *a, **k: {"id": "x"}):
            for _ in range(2):
                os_store.take("Ann/violet-snow", self.tmp, self.tmp, "base")
        known = json.loads((self.tmp / "docs/os-store.json").read_text())
        self.assertEqual(known["checked"], [{"repo": "Ann/violet-snow", "commit": "d" * 40}], "once, at its newest")

    def test_a_mac_without_a_checkout_builds_from_the_source_of_the_phones_own_violet(self):
        there, here = self.tmp / "published", self.tmp / "own"
        there.mkdir()
        run = lambda where, *a: subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@t", *a], cwd=where, check=True, capture_output=True, text=True).stdout.strip()
        run(there, "init", "-q", "-b", "main")
        made = []
        for n in ("20", "21", "newer"):
            (there / "version").write_text(n)
            run(there, "add", "-A")
            run(there, "commit", "-qm", n)
            made.append(run(there, "rev-parse", "HEAD"))
            if n != "newer":
                run(there, "tag", f"os-v{n}")
            if n == "20":
                run(self.tmp, "clone", "-q", "--depth", "1", "--no-tags", f"file://{there}", str(here))
        self.assertEqual(os_store.released(here, 21), made[1])
        self.assertEqual((here / "version").read_text(), "21", "the clone is at it")
        self.assertEqual(os_store.released(here, 0), made[2], "no number: the newest")
        shutil.rmtree(there)
        self.assertEqual(os_store.released(here, 21), made[1], "it is there already")
        with self.assertRaisesRegex(os_store.Failed, "VioletOS 22 could not be fetched"):
            os_store.released(here, 22)

    def test_the_steps_of_a_picture(self):
        cpio = b""
        with mock.patch.dict(sys.modules):
            sys.path.insert(0, str(TOOLS.parent / "targets/qemu"))
            import home_grid
            with mock.patch.object(home_grid, "apps", lambda c, studio=False: ["missions", "store", "osstore", "arcade", "settings", "music", "a", "b", "c", "d"]):
                self.assertEqual(os_store.steps(["open store"], cpio)[0], ["tap", *home_grid.icon(1, range(10)), 60])
                far = os_store.steps(["open d"], cpio)
                self.assertEqual(far[0][0], "drag", "Home is moved to it first")
                self.assertTrue(80 < far[-2][2] < 1500, far)
                self.assertEqual(os_store.steps(["volume up", "wait 1"], cpio), [["volume", 1], ["wait", .35], ["wait", 1.0]])
                with self.assertRaisesRegex(os_store.Failed, "Home has no maps"):
                    os_store.steps(["open maps"], cpio)
        for bad in (["rm -rf"], ["open ../x"], "open music", ["tap 1"]):
            with self.assertRaises(os_store.Failed):
                os_store.Change({"violet": 1, "name": "n", "line": "l", "kind": "system", "with": [{"repo": "a/b", "commit": "0" * 40}], "show": bad}, None)

    @unittest.skipUnless(sys.platform == "darwin", "sandbox-exec is macOS's")
    def test_the_compilers_see_nothing_of_the_person_and_no_network(self):
        tree, out = self.tmp / "tree", self.tmp / "out"
        for d in (tree, out):
            d.mkdir()
        box = self.tmp / "box.sb"
        box.write_text(os_store.profile(tree, out, [tree]))
        secret = Path.home() / f".os-store-test-{os.getpid()}"
        secret.write_text("secret")
        self.addCleanup(secret.unlink)
        inside = lambda code: subprocess.run(["/usr/bin/sandbox-exec", "-f", str(box), "/usr/bin/python3", "-c", code], capture_output=True, cwd=tree)
        self.assertEqual(inside(f"open({str(out / 'a')!r}, 'w').write('x')").returncode, 0)
        self.assertNotEqual(inside(f"open({str(secret)!r}).read()").returncode, 0)
        self.assertNotEqual(inside(f"open({str(secret)!r}, 'w').write('x')").returncode, 0)
        self.assertNotEqual(inside("import socket; socket.create_connection(('127.0.0.1', 9), 2)").returncode, 0)
        self.assertIn(b"not permitted", inside("import socket; socket.create_connection(('127.0.0.1', 9), 2)").stderr)
        self.assertEqual(secret.read_text(), "secret")


if __name__ == "__main__":
    unittest.main()
