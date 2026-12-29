"""What each API level added to the device ABI, and the check that keeps it true.

    python3 tools/abi_snapshot.py                     say what differs, if anything
    python3 tools/abi_snapshot.py --update            record what the new API level adds
    python3 tools/abi_snapshot.py --update --breaking  the same for a breaking release: also what it removes

The device ABI only grows (README "SDK and runtime policies"). This reads it
from the sources:

  const, struct  every constant and #[repr(C)] struct of runtime/open/abi.rs
  device         the name of every /dev/violet device the Open Runtime serves
  call           every Linux system call an AArch64 program can make, by name
                 and number (runtime/arch/linux.rs `CALLS`)
  sys            the public commands of /dev/violet/sys (abi.rs `SYS_COMMANDS`),
                 each of which device.rs `system` must still answer

The record, runtime/open/abi.levels, lists what each level added. `make
test-unit` (tools/test_abi_snapshot.py) fails when the sources and the record
disagree, so an addition needs a new API_LEVEL and a recorded line, and a
change or a removal needs --breaking, which only a breaking release may use.

Not covered: what a call or a command does with its arguments, and its
answer. A call in the table may still answer ENOSYS for some arguments. A
level that changes only those has an empty section, or `note` lines.
"""
import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ABI = ROOT / "runtime/open/abi.rs"
LEVELS = ROOT / "runtime/open/abi.levels"
SERVED = [ROOT / "runtime/open", ROOT / "runtime/arch"]
CALLS = ROOT / "runtime/arch/linux.rs"
SYSTEM = ROOT / "runtime/open/device.rs"
HEAD = """# What each API level added to the device ABI (runtime/open/abi.rs and the
# /dev/violet devices). Written by tools/abi_snapshot.py --update and checked
# by `make test-unit`. Lines are never edited or deleted: a level only adds,
# except a breaking release, which also lists what it removed.
"""


def level(source):
    found = re.search(r"(?m)^pub const API_LEVEL: u32 = (\d+);", source)
    if not found:
        raise ValueError("runtime/open/abi.rs: no `pub const API_LEVEL: u32 = N;`")
    return int(found.group(1))


def items(source, served=()):
    """The ABI as one line a thing: constants, structs with their fields in order, device names."""
    out = set()
    for name, kind, value in re.findall(r"(?m)^pub const (\w+): ([^=;]+?) = ([^;]+);", source):
        if name not in ("API_LEVEL", "SYS_COMMANDS"):
            out.add(f"const {name}: {' '.join(kind.split())} = {' '.join(value.split())}")
    for name, body in re.findall(r"(?ms)^#\[repr\(C\)\]\n(?:#\[[^\n]*\]\n)*pub struct (\w+) \{\n(.*?)^\}", source):
        fields = re.findall(r"(?m)^\s*pub (\w+): ([^,]+),", body)
        out.add(f"struct {name} {{ " + ", ".join(f"{field}: {' '.join(kind.split())}" for field, kind in fields) + " }")
    for text in served:
        out.update(f"device {path}" for path in re.findall(r'"(/dev/violet/[a-z0-9_-]+)"', text))
    return out


def calls(table):
    """The system calls of runtime/arch/linux.rs `CALLS`: `call NAME = NUMBER`, the AArch64 number."""
    return {f"call {name} = {number}" for name, number in re.findall(r'Call \{ name: "(\w+)", aarch64: (\d+),', table)}


def public_commands(source):
    """The words of abi.rs `SYS_COMMANDS`."""
    found = re.search(r"(?s)^pub const SYS_COMMANDS: &\[&str\] = &\[(.*?)\];", source, re.M)
    if not found:
        raise ValueError("runtime/open/abi.rs: no `pub const SYS_COMMANDS: &[&str] = &[...];`")
    return re.findall(r'"([^"]+)"', found.group(1))


def answered(device):
    """The first words device.rs `system` answers: the arms of its outer match."""
    start = device.index("    pub fn system(&mut self, i: usize, line: &str) -> String {")
    body = device[start:device.index("\n    }\n", start)]
    words = set()
    for arm in re.findall(r'(?m)^            Some\((?:\w+ @ )?\(?((?:"[^"]+"(?: \| )?)+)\)?\)', body):
        words.update(re.findall(r'"([^"]+)"', arm))
    return words


def commands(source, device):
    """`sys WORD` for each public command; raises when one is listed and no longer answered."""
    listed, have = public_commands(source), answered(device)
    gone = [word for word in listed if word not in have]
    if gone:
        raise ValueError("abi.rs SYS_COMMANDS lists commands that device.rs `system` does not answer: " + ", ".join(gone))
    return {f"sys {word}" for word in listed}


def recorded(text):
    """(the highest level recorded, the ABI the record adds up to)."""
    top, have = 0, set()
    for line in text.splitlines():
        line = line.strip()
        if not line or line.startswith("#") or line.startswith("note "):
            continue
        if line.startswith("level "):
            number = int(line.split()[1])
            if number != top + 1:
                raise ValueError(f"abi.levels: level {number} follows level {top}")
            top = number
        elif top == 0:
            raise ValueError(f"abi.levels: {line!r} comes before the first level")
        elif line.startswith("removed "):
            have.discard(line[len("removed "):])
        else:
            have.add(line)
    return top, have


def differences(now_level, now, top, have):
    """What is wrong, as lines to print; none when the sources and the record agree."""
    added, gone = sorted(now - have), sorted(have - now)
    out = [f"added without a new API level: {item}" for item in added]
    out += [f"removed or changed (only a breaking release may): {item}" for item in gone]
    if now_level != top:
        out.append(f"API_LEVEL is {now_level} and the record ends at level {top}")
    return out


def current():
    served = [path.read_text() for folder in SERVED for path in sorted(folder.glob("*.rs"))]
    source = ABI.read_text()
    return level(source), items(source, served) | calls(CALLS.read_text()) | commands(source, SYSTEM.read_text())


def update(now_level, now, text, breaking=False, note=None):
    """The record with the new level's section; raises when the change is not one a level may make."""
    top, have = recorded(text)
    added, gone = sorted(now - have), sorted(have - now)
    if now_level == top and not added and not gone:
        return text
    if now_level != top + 1:
        raise ValueError(f"raise API_LEVEL in runtime/open/abi.rs to {top + 1} first (it is {now_level})")
    if gone and not breaking:
        raise ValueError("the ABI only grows; these were removed or changed:\n  " + "\n  ".join(gone))
    lines = [f"level {now_level}"] + ([f"note {note}"] if note else []) + [f"removed {item}" for item in gone] + added
    return (text or HEAD).rstrip("\n") + "\n\n" + "\n".join(lines) + "\n"


def main():
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--update", action="store_true", help="record what the new API level adds")
    p.add_argument("--breaking", action="store_true", help="a breaking release: also record what it removes")
    p.add_argument("--note", help="one line saying what the level adds that this tool does not read")
    a = p.parse_args()
    now_level, now = current()
    text = LEVELS.read_text() if LEVELS.exists() else ""
    if a.update:
        try:
            LEVELS.write_text(update(now_level, now, text, a.breaking, a.note))
        except ValueError as error:
            sys.exit(str(error))
        return 0
    wrong = differences(now_level, now, *recorded(text))
    print("\n".join(wrong) if wrong else f"the device ABI is as recorded, at API level {now_level}")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
