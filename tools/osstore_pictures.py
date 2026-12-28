#!/usr/bin/env python3
"""The pictures the OS Store brings itself, for what comes with the phone (apps/open/osstore/src/ships.rs): 468 by 1040, as many dots as
its page showed them with once (234 points wide; it is 204 now). They are the applications' own drawings, 720 by 1600, never a photograph of a screen.

    tools/osstore_pictures.py DIR        # makes those DIR has a file for, and says which are still stand-ins
    tools/osstore_pictures.py --line     # makes ships/line.png anew, once the phone's own line is drawn another way, and puts it on every picture that has one

DIR/NAME.ppm (or .png), 720 by 1600, one for each:

    rough, loop, crayon, pebble, thread  Home with each icon set. Home draws them:
                                         cd apps && HOME_ICONS=DIR cargo test --release -p home home_with_each_icon_set
    hill, slim      the control center open over Home, from side to side and slim (`fp.control` = slim). The top edge draws these and
    side, thumb     Violet as she comes with the side key out of the side, and open at one's thumb (`fp.violet` = thumb), over rough.ppm:
    below           pulled up from the glass's lower edge (`fp.violet` = below)
    called, stays   what is at the side while she listens, called from somewhere else: nothing, or her drop at the power key (`fp.side` = stays):
                                         cd apps && TOPEDGE_STORE=DIR cargo test --release -p topedge what_the_os_store_shows
    volside, volcard  the volume as its keys are pressed: beside them, and in a card at the camera (`fp.volume` = card), with the above
    black, smoke    the menu over a word that is taken, black and like smoke (`fp.textmenu` = smoke). Notes draws these and
    ownkeys, roundkeys  the keyboard under a note, the phone's own and the rounder one (`fp.keyboard` = round):
                                         cd apps && NOTES_STORE=DIR cargo test --release -p faceplate-notes what_the_os_store_shows

The phone's own line (time, camera, charge) is Display's and in none of them; it is put on from ships/line.png, the same on every picture, so
that they differ in nothing else: yours and theirs, and Time Machine, show them in the place of each other. The open control center has no such
line, and where Violet says a word at the top edge the time and the charge step aside for it (apps/open/topedge/src/main.rs `band`).

Until an application can draw one, it is a stand-in from the canvas (companion/mac/taste/os-store/v20): ships/stand-in/NAME.png. When this has
made the real one, the stand-in goes, and ships.rs is told."""
from __future__ import annotations

import sys
from pathlib import Path

from PIL import Image, ImageDraw

REPO = Path(__file__).resolve().parent.parent
SRC = REPO / "apps/open/osstore/src"
SHIPS = SRC / "ships"
CODE = SRC / "ships.rs"
SIZE = (468, 1040)
#: The file an application writes, the picture it becomes, and whether the phone's own line stands on it.
WHAT = {
    "rough": ("home", True), "loop": ("loop", True), "crayon": ("crayon", True), "pebble": ("pebble", True), "thread": ("thread", True),
    "hill": ("hill", False), "slim": ("slim", False), "side": ("side", False), "thumb": ("thumb", True), "below": ("below", True), "called": ("called", False), "stays": ("stays", False),
    "black": ("black", True), "smoke": ("smoke", True), "volside": ("volside", True), "volcard": ("volcard", False),
    "ownkeys": ("ownkeys", True), "roundkeys": ("roundkeys", True),
}


def phones_line() -> None:
    """The time, Wi-Fi and the charge out of Display's own letters and signs, where it puts them (system/compositor/status_band.rs), and the drop
    round the camera as it was; and that line on every picture here that has one."""
    atlas = (REPO / "system/compositor/faceplate-band.alpha").read_bytes()
    assert atlas[:4] == b"FBA7", "faceplate-band.alpha has another layout: see status_band.rs"
    w, h, wifi_w, wifi_h, lte_w, none_w, bolt_w, bolt_h, small_w, small_h = atlas[4:14]
    half = lambda i: int.from_bytes(atlas[i:i + 2], "little")
    figures = 60
    wifi = figures + 11 * w * h
    small = wifi + wifi_w * wifi_h + (lte_w + none_w) * h + bolt_w * bolt_h
    inset, middle = 48, 44
    old = Image.open(SHIPS / "line.png").convert("L")
    line = Image.new("L", old.size, 255)
    line.paste(old.crop((280, 0, 440, old.height)), (280, 0))

    def sign(at: int, size: tuple[int, int], x: int, y: int, ink: int = 0) -> None:
        line.paste(ink, (x, y), Image.frombytes("L", size, atlas[at:at + size[0] * size[1]]))

    # (each figure as wide as it is, 10: the colon)
    pen = inset * 16
    for n in (1, 4, 10, 0, 2):
        sign(figures + n * w * h, (w, h), (pen + 8) // 16, middle - 20)
        pen += half(16 + 2 * n)
    # the charge is a body with its figure in it (drawn four times as large, for its corners)
    charge, (wide, high), at = 62, (54, 26), 720 - inset - 54
    body = Image.new("L", (4 * wide, 4 * high), 255)
    ImageDraw.Draw(body).rounded_rectangle((0, 0, 4 * wide - 1, 4 * high - 1), 38, fill=0)
    empty = Image.new("L", body.size, round(255 * (1 - 0.40)))
    empty.paste(0, (0, 0, round(4 * wide * charge / 100), 4 * high))
    whole = Image.composite(Image.new("L", body.size, 255), empty, body)
    line.paste(whole.resize((wide, high), Image.LANCZOS), (at, middle - high // 2))
    said = [charge // 10, charge % 10]
    pen = (at * 2 + wide) * 8 - sum(half(38 + 2 * n) for n in said) // 2
    for n in said:
        sign(small + n * small_w * small_h, (small_w, small_h), (pen + 8) // 16, middle - small_h // 2, 255)
        pen += half(38 + 2 * n)
    sign(wifi, (wifi_w, wifi_h), at - 20 - wifi_w, middle - 12)
    line.save(SHIPS / "line.png", optimize=True)
    # (under the line there is only ground, so a picture that is as large as it will be can take it as well)
    high = round(line.height * SIZE[0] / line.width)
    small_line = line.resize((SIZE[0], high), Image.LANCZOS)
    for to, has in WHAT.values():
        if has and (SHIPS / f"{to}.png").is_file():
            im = Image.open(SHIPS / f"{to}.png").convert("L")
            im.paste(small_line, (0, 0))
            im.save(SHIPS / f"{to}.png", optimize=True)
            print(f"{to}.png has it")


def picture(path: Path, line: bool) -> Image.Image:
    im = Image.open(path).convert("L")  # (nothing on any of them has a colour)
    if im.size != (720, 1600):
        raise SystemExit(f"{path}: {im.size[0]} by {im.size[1]}, not 720 by 1600")
    if line:
        im.paste(Image.open(SHIPS / "line.png").convert("L"), (0, 0))
    return im.resize(SIZE, Image.LANCZOS)


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    if sys.argv[1] == "--line":
        return phones_line()
    folder = Path(sys.argv[1])
    for name, (to, line) in WHAT.items():
        made = next((folder / f"{name}{e}" for e in (".ppm", ".png") if (folder / f"{name}{e}").is_file()), None)
        if not made:
            continue
        out = SHIPS / f"{to}.png"
        picture(made, line).save(out, optimize=True)
        print(f"{to}.png: {out.stat().st_size} bytes")
        stand_in = SHIPS / "stand-in" / f"{to}.png"
        if stand_in.is_file():
            stand_in.unlink()
            CODE.write_text(CODE.read_text().replace(f"ships/stand-in/{to}.png", f"ships/{to}.png"))
    left = sorted(p.stem for p in (SHIPS / "stand-in").glob("*.png"))
    print("stand-ins left: " + ", ".join(left) if left else "none of them is a stand-in")


if __name__ == "__main__":
    main()
