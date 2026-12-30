#!/usr/bin/env python3
"""The device ABI is what runtime/open/abi.levels records (tools/abi_snapshot.py): an addition needs a new API level, and nothing changes or goes away outside a breaking release."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import abi_snapshot as abi  # noqa: E402

ONE = """pub const API_LEVEL: u32 = 1;
pub const DEV_SYS: &str = "/dev/violet/sys";
pub const EVENT_TEXT: u16 = 8;   // a comment
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Rect {
    pub x: u32, // left
    pub wide: u32,
}
"""
RECORD = abi.update(1, abi.items(ONE, ['"/dev/violet/sys"']), "")


class Shipped(unittest.TestCase):
    def test_the_sources_are_what_the_record_says(self):
        now_level, now = abi.current()
        wrong = abi.differences(now_level, now, *abi.recorded(abi.LEVELS.read_text()))
        self.assertEqual(wrong, [], "raise API_LEVEL in runtime/open/abi.rs, then python3 tools/abi_snapshot.py --update")
        self.assertGreater(len(now), 230)
        for kind in ("const ", "struct ", "device ", "call ", "sys "):
            self.assertTrue(any(item.startswith(kind) for item in now), kind)


class Rules(unittest.TestCase):
    def now(self, source):
        return abi.level(source), abi.items(source, ['"/dev/violet/sys"'])

    def wrong(self, source, record=RECORD):
        return abi.differences(*self.now(source), *abi.recorded(record))

    def test_what_is_read(self):
        self.assertEqual(abi.items(ONE, ['"/dev/violet/sys"']), {
            'const DEV_SYS: &str = "/dev/violet/sys"', "const EVENT_TEXT: u16 = 8",
            "struct Rect { x: u32, wide: u32 }", "device /dev/violet/sys"})
        self.assertEqual(self.wrong(ONE), [])

    def test_an_addition_needs_a_new_level(self):
        more = ONE + "pub const EVENT_MORE: u16 = 9;\n"
        self.assertEqual(self.wrong(more), ["added without a new API level: const EVENT_MORE: u16 = 9"])
        with self.assertRaises(ValueError):
            abi.update(*self.now(more), RECORD)
        raised = more.replace("API_LEVEL: u32 = 1", "API_LEVEL: u32 = 2")
        record = abi.update(*self.now(raised), RECORD)
        self.assertTrue(record.startswith(RECORD))
        self.assertTrue(record.endswith("\nlevel 2\nconst EVENT_MORE: u16 = 9\n"))
        self.assertEqual(self.wrong(raised, record), [])

    def test_a_level_without_a_record_is_wrong(self):
        self.assertEqual(self.wrong(ONE.replace("= 1;", "= 2;")), ["API_LEVEL is 2 and the record ends at level 1"])

    def test_a_change_or_a_removal_is_only_a_breaking_release(self):
        for changed in (ONE.replace("EVENT_TEXT: u16 = 8", "EVENT_TEXT: u16 = 7"), ONE.replace("    pub wide: u32,\n", ""),
                        ONE.replace("pub wide: u32", "pub wide: u64"), ONE.replace('pub const DEV_SYS: &str = "/dev/violet/sys";\n', "")):
            raised = changed.replace("API_LEVEL: u32 = 1", "API_LEVEL: u32 = 2")
            self.assertTrue(any(line.startswith("removed or changed") for line in self.wrong(raised)), changed)
            with self.assertRaises(ValueError):
                abi.update(*self.now(raised), RECORD)
            record = abi.update(*self.now(raised), RECORD, breaking=True)
            self.assertIn("\nlevel 2\nremoved ", record)
            self.assertEqual(self.wrong(raised, record), [])

    def test_system_calls_are_read_from_the_table(self):
        table = '''    Call { name: "getcwd", aarch64: 17, aarch32_name: "getcwd", aarch32: 183, layout: Layout::Same },
    Call { name: "fcntl", aarch64: 25, aarch32_name: "fcntl64", aarch32: 221, layout: Layout::Words },'''
        self.assertEqual(abi.calls(table), {"call getcwd = 17", "call fcntl = 25"})
        # A call taken out of the table, or renumbered, is a removal.
        record = abi.update(1, abi.calls(table), "")
        for changed in (table.splitlines()[0], table.replace("aarch64: 25", "aarch64: 26")):
            wrong = abi.differences(1, abi.calls(changed), *abi.recorded(record))
            self.assertIn("removed or changed (only a breaking release may): call fcntl = 25", wrong)

    def test_public_commands_must_still_be_answered(self):
        source = 'pub const SYS_COMMANDS: &[&str] = &[\n    "api", "home", "top",\n];\n'
        device = '''    pub fn system(&mut self, i: usize, line: &str) -> String {
        match words.next() {
            Some("home") => {
                match words.next() {
                    Some("search") => {}
                }
            }
            Some(verb @ ("api" | "top")) => x,
            Some("power") if y => z,
            _ => e,
        }
    }
'''
        self.assertEqual(abi.answered(device), {"home", "api", "top", "power"})
        self.assertEqual(abi.commands(source, device), {"sys api", "sys home", "sys top"})
        self.assertEqual(abi.items("pub const API_LEVEL: u32 = 1;\n" + source), set(), "the list is recorded word by word")
        with self.assertRaises(ValueError):
            abi.commands(source, device.replace('"api" | "top"', '"api"'))
        with self.assertRaises(ValueError):
            abi.commands(source.replace('"home"', '"search"'), device)

    def test_the_record_is_in_order(self):
        with self.assertRaises(ValueError):
            abi.recorded("level 2\nconst A: u8 = 1\n")
        with self.assertRaises(ValueError):
            abi.recorded("const A: u8 = 1\n")


if __name__ == "__main__":
    unittest.main()
