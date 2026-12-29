#!/usr/bin/env python3
"""The pictures the OS Store brings itself, for what comes with the phone (apps/open/osstore/src/ships.rs): 408 by 907, one dot
for each its page shows them with (204 points wide: `WIDE` there, and a test of it says when the two are no longer the same). They are the applications' own drawings, 720 by 1600, never a photograph of a screen.

    tools/osstore_pictures.py --all [DIR] # ALL of them anew, out of the applications as they are now: every run below in its order (three beside each other at the most), and packed small. With it comes
                                         # DIR/sheet.png, each beside the one from before, and what all of them take before and after. It fails if that is more by a kilobyte (the Mac app carries this source), and if an application draws one less than it should: then every picture is the old one again.
                                         # (In a shell that can build the applications: docs/os-store.md. Some three minutes, once they were built. DIR: a new folder in the temporary ones if none is named.)
    tools/osstore_pictures.py DIR        # makes those DIR has a file for, and says which are still stand-ins
    tools/osstore_pictures.py --line     # makes tools/osstore_line.png anew, once the phone's own line is drawn another way, and puts it on every picture that has one

DIR/NAME.ppm (or .png), 720 by 1600, one for each:

    rough, loop, crayon, pebble, thread  Home with each icon set, and ivory in ivory pages (`fp.pages`). Home draws them:
                                         cd apps && HOME_ICONS=DIR cargo test --release -p home home_with_each_icon_set
    ring, dots, flower, blossom  Home while an app is made, as it is and with each of the others (`fp.work`), with the above
    hill, slim, wave  the control center open over Home, from side to side, slim (`fp.control` = slim) and with a wide wave below (= wave). The top edge draws these and
    side, thumb     Violet as she comes with the side key out of the side, and open at one's thumb (`fp.violet` = thumb), over rough.ppm:
    below           pulled up from the glass's lower edge (`fp.violet` = below)
    plainbutton, litbutton, brimbutton, acrossbutton, turnbutton, daybutton, dropbutton, barebutton, tilebutton, holebutton  a Home with four apps on it and her alone at its foot, in each thing her button can be (`fp.button`), with these
    called, stays   what is at the side while she listens, called from somewhere else: nothing, or her drop at the power key (`fp.side` = stays):
                                         cd apps && TOPEDGE_STORE=DIR cargo test --release -p topedge what_the_os_store_shows
    volside, volcard  the volume as its keys are pressed: beside them, and in a card at the camera (`fp.volume` = card), with the above
    weight, firm    the control center while a finger pulls the volume past its end: it gives, or it stands (`fp.sliders` = firm), with the above
    focus    the page behind the control center out of focus (`fp.behind` = focus); ringfirst: her ring before her word (`fp.herword` = ring), with the above
    black, smoke    the menu over a word that is taken, black and like smoke (`fp.textmenu` = smoke). Notes draws these and
    glass, letter   what stands over a finger that pulls an end of what is taken: a glass, or the letter (`fp.lens` = letter), with these
    plainwords, liquidwords  the word a space will write over the keys, in all of the ink and in the keyboard's own liquid (`fp.words` = liquid), and
    ownkeys, roundkeys, openkeys, blackkeys  the keyboard under a note, the phone's own and the others (`fp.keyboard` = round, open, black):
                                         cd apps && NOTES_STORE=DIR cargo test --release -p faceplate-notes what_the_os_store_shows
    middle, left    talking to Violet, her words in the middle, three lines of them, or from the left (`fp.talk` = column). Violet draws these:
                                         cd apps && AGENT_STORE=DIR cargo test --release -p agent the_words_of_a_talk_can_stand
    bargrey, barink, barbare  the App Store's first page, with its bar grey, black, and none (`fp.storebar` = ink, bare):
                                         cd apps && STORE_BARS=DIR cargo test --release -p store what_the_os_store_shows
    storeall, storewall, storeparts  the OS Store's own first page, as it comes, three across and by part (`fp.osfront` = wall, parts), with the pictures that are here. Once the others are
                                     made anew, these are too: cd apps && OSSTORE_FRONTS=DIR cargo test --release -p osstore what_the_os_store_shows_of_itself

The phone's own line (time, camera, charge) is Display's and in none of them; it is put on from tools/osstore_line.png, the same on every picture, so
that they differ in nothing else: yours and theirs, and Time Machine, show them in the place of each other. The open control center has no such
line, and where Violet says a word at the top edge the time and the charge step aside for it (apps/open/topedge/src/main.rs `band`).

Without a file: plain and both, Home (rough) with the two other batteries in that line (`fp.battery`).

Until an application can draw one, it is a stand-in from the canvas (companion/mac/taste/os-store/v20): ships/stand-in/NAME.png. When this has
made the real one, the stand-in goes, and ships.rs is told.
Then: python3 tools/osstore_pack.py packs them small.
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw

REPO = Path(__file__).resolve().parent.parent
SRC = REPO / "apps/open/osstore/src"
SHIPS = SRC / "ships"
CODE = SRC / "ships.rs"
SIZE = (408, 907)
#: The phone's own line, 720 wide. (It is here and not among the pictures: no application shows it.)
LINE = REPO / "tools/osstore_line.png"
#: The file an application writes, the picture it becomes, and whether the phone's own line stands on it.
WHAT = {
    "rough": ("home", True), "loop": ("loop", True), "crayon": ("crayon", True), "pebble": ("pebble", True), "thread": ("thread", True),
    "hill": ("hill", False), "slim": ("slim", False), "wave": ("wave", False), "side": ("side", False), "thumb": ("thumb", True), "below": ("below", True), "plainbutton": ("plainbutton", True), "litbutton": ("litbutton", True), "dropbutton": ("dropbutton", True), "barebutton": ("barebutton", True), "tilebutton": ("tilebutton", True), "holebutton": ("holebutton", True), "brimbutton": ("brimbutton", True), "acrossbutton": ("acrossbutton", True), "turnbutton": ("turnbutton", True), "daybutton": ("daybutton", True), "called": ("called", False), "stays": ("stays", False),
    "black": ("black", True), "smoke": ("smoke", True), "volside": ("volside", True), "volcard": ("volcard", False),
    "ivory": ("ivory", True), "weight": ("weight", False), "firm": ("firm", False),
    "focus": ("focus", False), "ringfirst": ("ringfirst", False),
    "ownkeys": ("ownkeys", True), "roundkeys": ("roundkeys", True), "openkeys": ("openkeys", True), "blackkeys": ("blackkeys", True), "plainwords": ("plainwords", True), "liquidwords": ("liquidwords", True), "ring": ("ring", True), "dots": ("dots", True), "flower": ("flower", True), "blossom": ("blossom", True),
    "glass": ("glass", True), "letter": ("letter", True), "left": ("left", False), "middle": ("middle", False),
    "bargrey": ("bargrey", True), "barink": ("barink", True), "barbare": ("barbare", True),
    "storeall": ("storeall", True), "storewall": ("storewall", True), "storeparts": ("storeparts", True),
}
#: Who draws them (`--all`): the package, its test, the variable that says where to, and what it writes. A row waits for the one before it: the top edge draws over Home, and the OS Store shows the pictures it is built with.
RUNS = (
    (("home", "home_with_each_icon_set", "HOME_ICONS", "rough loop crayon pebble thread ivory ring dots flower blossom"),
     ("faceplate-notes", "what_the_os_store_shows", "NOTES_STORE", "black smoke glass letter plainwords liquidwords ownkeys roundkeys openkeys blackkeys"),
     ("agent", "the_words_of_a_talk_can_stand", "AGENT_STORE", "left middle"),
     ("store", "what_the_os_store_shows", "STORE_BARS", "bargrey barink barbare")),
    (("topedge", "what_the_os_store_shows", "TOPEDGE_STORE", "hill slim wave side thumb below plainbutton litbutton dropbutton barebutton tilebutton holebutton brimbutton acrossbutton turnbutton daybutton called stays volside volcard weight firm focus ringfirst"),),
    (("osstore", "what_the_os_store_shows_of_itself", "OSSTORE_FRONTS", "storeall storewall storeparts"),),
)
#: Pictures full of small pictures: as they are they take as much room as three others, with fewer tones half of that (`few`).
SMALL = ("storeall", "storewall", "storeparts", "bargrey", "barink", "barbare")


def phones_line() -> None:
    """The time, Wi-Fi and the charge out of Display's own letters and signs, where it puts them (system/compositor/status_band.rs), and the drop
    round the camera as it was; and that line on every picture here that has one."""
    atlas = (REPO / "system/compositor/faceplate-band.alpha").read_bytes()
    assert atlas[:4] == b"FBA7", "faceplate-band.alpha has another layout: see status_band.rs"
    w, h, wifi_w, wifi_h, lte_w, none_w, bolt_w, bolt_h, small_w, small_h = atlas[4:14]
    half = lambda i: int.from_bytes(atlas[i:i + 2], "little")
    figures = 60
    wifi = figures + 11 * w * h
    inset, middle = 48, 44
    old = Image.open(LINE).convert("L")
    line = Image.new("L", old.size, 255)
    line.paste(old.crop((280, 0, 440, old.height)), (280, 0))

    def sign(at: int, size: tuple[int, int], x: int, y: int, ink: int = 0) -> None:
        line.paste(ink, (x, y), Image.frombytes("L", size, atlas[at:at + size[0] * size[1]]))

    # (each figure as wide as it is, 10: the colon)
    pen = inset * 16
    for n in (1, 4, 10, 0, 2):
        sign(figures + n * w * h, (w, h), (pen + 8) // 16, middle - 20)
        pen += half(16 + 2 * n)
    battery(line, "figure")
    sign(wifi, (wifi_w, wifi_h), 720 - inset - 54 - 20 - wifi_w, middle - 12)
    line.save(LINE, optimize=True)
    # (under the line there is only ground, so a picture that is as large as it will be can take it as well)
    high = round(line.height * SIZE[0] / line.width)
    small = lambda line: line.resize((SIZE[0], high), Image.LANCZOS)
    for to, has in WHAT.values():
        if has and (SHIPS / f"{to}.png").is_file():
            im = grey(Image.open(SHIPS / f"{to}.png"))
            lay(im, small(line))
            im.save(SHIPS / f"{to}.png", optimize=True)
            print(f"{to}.png has it")
    batteries(Image.open(SHIPS / "home.png"), line, small)


def batteries(home: Image.Image, line: Image.Image, small) -> None:
    """Home once more with each of the other batteries in that line (`fp.battery`)."""
    for form in ("plain", "both"):
        other = line.copy()
        battery(other, form)
        im = grey(home)
        lay(im, small(other))
        im.resize(SIZE, Image.LANCZOS).save(SHIPS / f"{form}.png", optimize=True)
        print(f"{form}.png: {(SHIPS / f'{form}.png').stat().st_size} bytes")


def battery(line: Image.Image, form: str) -> None:
    """The charge in the line, as Display draws it (status_band.rs `charge`): its figure in it, `plain` without one, or `both`, with a small bolt while it charges."""
    atlas = (REPO / "system/compositor/faceplate-band.alpha").read_bytes()
    w, h, wifi_w, wifi_h, lte_w, none_w, bolt_w, bolt_h, small_w, small_h = atlas[4:14]
    half = lambda i: int.from_bytes(atlas[i:i + 2], "little")
    inset, middle = 48, 44
    bolt = 60 + 11 * w * h + wifi_w * wifi_h + (lte_w + none_w) * h
    small = bolt + bolt_w * bolt_h

    # a body (drawn four times as large, for its corners)
    charge, (wide, high), at = 62, (54, 26), 720 - inset - 54
    line.paste(255, (at - 2, middle - 18, at + wide + 2, middle + 18))
    body = Image.new("L", (4 * wide, 4 * high), 255)
    ImageDraw.Draw(body).rounded_rectangle((0, 0, 4 * wide - 1, 4 * high - 1), 38, fill=0)
    empty = Image.new("L", body.size, round(255 * (1 - 0.40)))
    empty.paste(0, (0, 0, round(4 * wide * charge / 100), 4 * high))
    whole = Image.composite(Image.new("L", body.size, 255), empty, body)
    line.paste(whole.resize((wide, high), Image.LANCZOS), (at, middle - high // 2))
    if form == "plain":
        return
    said = [charge // 10, charge % 10]
    pen = (at * 2 + wide) * 8 - sum(half(38 + 2 * n) for n in said) // 2 - (12 * 8 if form == "both" else 0)
    for n in said:
        first = small + n * small_w * small_h
        line.paste(255, ((pen + 8) // 16, middle - small_h // 2), Image.frombytes("L", (small_w, small_h), atlas[first:first + small_w * small_h]))
        pen += half(38 + 2 * n)
    if form == "both":
        cell = bytes(round(255 * min(max(0.5 - (atlas[bolt + (2 * y + 1) * bolt_w + 2 * x + 1] - 128) / 64, 0), 1)) for y in range(bolt_h // 2) for x in range(bolt_w // 2))
        line.paste(255, (pen // 16, middle - bolt_h // 4), Image.frombytes("L", (bolt_w // 2, bolt_h // 2), cell))


def grey(im: Image.Image) -> Image.Image:
    """Without its colours, where it has none (only what is of ivory has)."""
    im = im.convert("RGB")
    r, g, b = im.split()
    return r if ImageChops.difference(r, b).getextrema()[1] == 0 and ImageChops.difference(r, g).getextrema()[1] == 0 else im


def few(im: Image.Image) -> Image.Image:
    """In a palette: every fourth tone, and from there on where pages and boxes are (232) every one; what has a colour (ivory) has the same tones once more, each the mean of what it had."""
    tones = [round(v / 4) * 4 for v in range(232)] + list(range(232, 256))
    if im.mode == "L":
        return im.point(tones)
    all_ = sorted(set(tones))
    out, sums = bytearray(), {}
    for r, g, b in im.getdata():
        at = all_.index(tones[g]) + (len(all_) if abs(r - b) > 2 else 0)
        out.append(at)
        if at >= len(all_):
            was = sums.setdefault(at, [0, 0, 0, 0])
            sums[at] = [was[0] + r, was[1] + g, was[2] + b, was[3] + 1]
    palette = [c for t in all_ for c in (t, t, t)] + [round(sums[at][c] / sums[at][3]) if at in sums else 0 for at in range(len(all_), 2 * len(all_)) for c in range(3)]
    small = Image.frombytes("P", im.size, bytes(out))
    small.putpalette(palette)
    return small


def lay(im: Image.Image, line: Image.Image) -> None:
    """The phone's own line on the head of a picture, on the ground that is there. (Under it there is only ground.)"""
    # (a page that is a shade darker, or ivory, is that under the line too)
    ground = Image.new(im.mode, line.size, im.getpixel((2, line.height + 2)))
    im.paste(ImageChops.multiply(ground, line.convert(im.mode)), (0, 0))


def picture(path: Path, line: bool) -> Image.Image:
    im = grey(Image.open(path))
    if im.size != (720, 1600):
        raise SystemExit(f"{path}: {im.size[0]} by {im.size[1]}, not 720 by 1600")
    if line:
        lay(im, Image.open(LINE).convert("L"))
    return im.resize(SIZE, Image.LANCZOS)


def drawn(folder: Path, runs: tuple) -> None:
    """The applications of one row of `RUNS` draw theirs, beside each other. One that fails, or draws one less than it should, ends all of it."""
    going = []
    for package, test, where, names in runs:
        for name in names.split():
            (folder / f"{name}.ppm").unlink(missing_ok=True)
        log = open(folder / f"{package}.txt", "w")
        command = ["cargo", "test", "--profile", "host-test", "-p", package, test, "--", "--test-threads=3"]
        going.append((package, names, log, subprocess.Popen(command, cwd=REPO / "apps", env={**os.environ, where: str(folder)}, stdout=log, stderr=subprocess.STDOUT)))
    wrong = []
    for package, names, log, run in going:
        code = run.wait()
        log.close()
        none = [n for n in names.split() if not (folder / f"{n}.ppm").is_file()]
        print(f"{package}: " + (f"{len(names.split())} drawn" if code == 0 and not none else f"exit {code}, not drawn: {' '.join(none) or 'none'}; see {log.name}"), flush=True)
        wrong += [package] if code or none else []
    if wrong:
        raise SystemExit("not made anew: " + ", ".join(wrong))


def sheet(was: dict[str, bytes], to: Path) -> None:
    """Every picture beside the one from before, the old one on the left."""
    import io
    names, (w, h), across, name_high = sorted(p.stem for p in SHIPS.glob("*.png")), (SIZE[0] // 2, SIZE[1] // 2), 5, 22
    page = Image.new("RGB", (across * (2 * w + 26), (len(names) + across - 1) // across * (h + name_high + 14)), (120, 120, 120))
    pen = ImageDraw.Draw(page)
    for n, name in enumerate(names):
        x, y = n % across * (2 * w + 26), n // across * (h + name_high + 14)
        old = Image.open(io.BytesIO(was[name])).convert("RGB") if name in was else None
        new = Image.open(SHIPS / f"{name}.png").convert("RGB")
        for at, im in ((x, old), (x + w + 6, new)):
            if im:
                page.paste(im.resize((w, h), Image.LANCZOS), (at, y + name_high))
        same = old is not None and ImageChops.difference(old, new).getbbox() is None
        pen.text((x + 4, y + 5), f"{name}{'  (the same)' if same else ''}", fill=(255, 255, 255))
    page.save(to)


def everything(folder: Path) -> None:
    folder.mkdir(parents=True, exist_ok=True)
    was = {p.stem: p.read_bytes() for p in SHIPS.glob("*.png")}
    odd = set(WHAT) ^ {n for row in RUNS for run in row for n in run[3].split()}
    if odd:
        raise SystemExit(f"RUNS and WHAT do not name the same pictures: {' '.join(sorted(odd))}")
    pack = [sys.executable, str(REPO / "tools/osstore_pack.py")]
    try:
        for row in RUNS:
            drawn(folder, row)
            makes(folder, {n for run in row for n in run[3].split()})
            # (packed before the next: the OS Store is built with them)
            subprocess.run(pack, check=True)
    except BaseException:
        # (all of them or none)
        for name, png in was.items():
            (SHIPS / f"{name}.png").write_bytes(png)
        print("every picture is the old one again", flush=True)
        raise
    sheet(was, folder / "sheet.png")
    before, after = sum(map(len, was.values())), sum(p.stat().st_size for p in SHIPS.glob("*.png"))
    for p in sorted(SHIPS.glob("*.png")):
        old, new = len(was.get(p.stem, b"")), p.stat().st_size
        print(f"{p.name:16} {old:7} -> {new:7}  {new - old:+6}" + ("  the same" if was.get(p.stem) == p.read_bytes() else ""))
    print(f"all {len(was)} of them: {before} bytes before, {after} after ({after - before:+}). Look at {folder / 'sheet.png'}")
    if after > before + 1024:
        raise SystemExit("they take more than before, and the Mac app carries this source (companion/mac/scripts/test_mac_release_scripts.py)")


def main() -> None:
    if sys.argv[1:2] == ["--all"] and len(sys.argv) <= 3:
        return everything(Path(sys.argv[2]).resolve() if len(sys.argv) == 3 else Path(tempfile.mkdtemp(prefix="osstore-pictures-")))
    if len(sys.argv) != 2 or sys.argv[1] == "--all":
        raise SystemExit(__doc__)
    if sys.argv[1] == "--line":
        return phones_line()
    makes(Path(sys.argv[1]), set(WHAT))


def makes(folder: Path, those: set[str]) -> None:
    for name, (to, line) in WHAT.items():
        if name not in those:
            continue
        made = next((folder / f"{name}{e}" for e in (".ppm", ".png") if (folder / f"{name}{e}").is_file()), None)
        if not made:
            continue
        out = SHIPS / f"{to}.png"
        im = picture(made, line)
        if to in SMALL:
            im = few(im)
        im.save(out, optimize=True)
        print(f"{to}.png: {out.stat().st_size} bytes", flush=True)
        if name == "rough":
            batteries(Image.open(made), Image.open(LINE).convert("L"), lambda line: line)
        stand_in = SHIPS / "stand-in" / f"{to}.png"
        if stand_in.is_file():
            stand_in.unlink()
            CODE.write_text(CODE.read_text().replace(f"ships/stand-in/{to}.png", f"ships/{to}.png"))
    left = sorted(p.stem for p in (SHIPS / "stand-in").glob("*.png"))
    print("stand-ins left: " + ", ".join(left) if left else "none of them is a stand-in", flush=True)


if __name__ == "__main__":
    main()
