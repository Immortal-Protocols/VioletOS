#!/usr/bin/env python3
"""Music's library of mixtapes, every one the reference has, for the phone.

  /usr/bin/python3 tools/locomo_tapes.py [--design REPO] [--commit SHA] [--check]

There are no Locomo recordings to copy (the Locomo Mac application is not on this Mac, and
Locomo's repository keeps its starter songs out of Git). What the reference plays instead is its
own library (os/synth.js `library`): for every genre in the phone's order, the tape built into
the phone that stands in it (Field tape in Lo-Fi Hip-Hop, Night drive in Synth-Pop, Workshop in
Cool Jazz), then the stand-in tapes "for what Locomo makes" (os/genres.js `standIn`): one to three
tapes named by a day, four to six tracks each, at a tempo and in a scale that suit the genre.
Each track is a seed, a tempo, a root, a scale, a number of bars and a density; the same seed
always plays the same piece, so the phone's synthesiser (apps/open/music/src/synth.rs, the same
voices as the reference's Player) plays exactly what the reference plays.

This tool does not compute the tapes again: it runs the reference's own modules with node
(`git show COMMIT:os/genres.js`, `os/synth.js`, `os/data/genre-marks.json` into a scratch folder)
and writes what they hold to apps/open/music/src/tapes_data.rs, in the reference's order.

Ids are stable: the twelve built-in tracks keep the ids the phone has always given them
(faceplate-tape-0 ... 11, so library.json's favourites and plays still find them); a stand-in
track is locomo-GENRE-TAPE-N (its genre and tape in lower case with dashes, N its place on the
tape from 1), which does not move when another genre gains a tape. --check fails if the file on
disk is not what the design gives (for a test or a hook).
"""
import argparse
import glob
import json
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "apps/open/music/src/tapes_data.rs"
DESIGN = Path.home() / "Desktop/CLAUDE CODE/faceplate"
COMMIT = "6c4c3f4"
FILES = ["os/genres.js", "os/synth.js", "os/data/genre-marks.json"]
# the ids the twelve built-in tracks have had since they came to the phone (synth.rs, before)
BUILT_IN = ["Field tape", "Night drive", "Workshop"]
SCALES = {"minor": "MINOR", "dorian": "DORIAN", "major": "MAJOR"}

READ = r"""
import { library } from './os/synth.js';
import { GENRES, standIn, BUILT_IN } from './os/genres.js';
// bars are not kept on a track (only its length, bars x 240 / bpm s): take them from standIn,
// and for the three built-in tapes from the length
const bars = new Map();
GENRES.forEach((g, gi) => standIn(g, gi).forEach(([name, list]) => list.forEach(([title, bpm, root, scale, b], i) => bars.set(`${g.name}|${name}|${i}`, b))));
const out = library.map((t) => ({ name: t.name, genre: t.genre, tracks: t.tracks.map((k, i) => {
  const b = bars.get(`${t.genre}|${t.name}|${i}`) ?? Math.round((k.duration * k.bpm) / 240);
  if (Math.abs((b * 240) / k.bpm - k.duration) > 1e-9) throw new Error(`bars of ${t.name} ${k.title}`);
  return { title: k.title, bpm: k.bpm, root: k.root, scale: k.scale, bars: b, density: k.density, seed: k.seed, id: k.id };
}) }));
console.log(JSON.stringify({ genres: GENRES.map((g) => g.name), builtIn: BUILT_IN, library: out }));
"""


def node():
    """The newest node nvm has (by version number: v9 is older than v22), else the one on PATH."""
    def version(path):
        return tuple(int(n) if n.isdigit() else 0 for n in Path(path).parents[1].name.lstrip("v").split("."))
    found = sorted(glob.glob(str(Path.home() / ".nvm/versions/node/*/bin/node")), key=version)
    return found[-1] if found else shutil.which("node") or sys.exit("locomo_tapes: no node")


def evaluate(design, commit):
    with tempfile.TemporaryDirectory() as tmp:
        for f in FILES:
            text = subprocess.run(["git", "-C", str(design), "show", f"{commit}:{f}"], check=True, capture_output=True).stdout
            dest = Path(tmp, f)
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(text)
        Path(tmp, "package.json").write_text('{"type": "module"}\n')
        Path(tmp, "read.mjs").write_text(READ)
        run = subprocess.run([node(), "read.mjs"], cwd=tmp, check=True, capture_output=True, text=True)
        return json.loads(run.stdout)


def slug(text):
    """Lower case, every run of other characters a dash (as os/genres.js keys a genre)."""
    return re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")


def ids(library):
    """Every track's id, in the library's order."""
    out, built = [], 0
    for tape in library:
        for i, _ in enumerate(tape["tracks"]):
            if tape["name"] in BUILT_IN:
                # the old order: Field tape 0-3, Night drive 4-7, Workshop 8-11
                out.append(f"faceplate-tape-{BUILT_IN.index(tape['name']) * 4 + i}")
                built += 1
            else:
                out.append(f"locomo-{slug(tape['genre'])}-{slug(tape['name'])}-{i + 1}")
    assert built == 12, built
    assert len(set(out)) == len(out), "two tracks with one id"
    return out


def rust_str(text):
    return json.dumps(text, ensure_ascii=False)


def density(value):
    text = repr(float(value))
    return text if "." in text or "e" in text else text + ".0"


def render(data, commit):
    library = data["library"]
    names = ids(library)
    lines = [
        "//! Generated by tools/locomo_tapes.py from the reference's own library (Faceplate",
        f"//! {commit}: os/synth.js `library`, os/genres.js `standIn`). Do not edit; run the tool again.",
        "//!",
        "//! Every genre in the phone's order: its built-in tape first, then the stand-ins for what",
        "//! Locomo makes. A track: its id, tape, genre, title, bpm, root, scale, bars, density, seed.",
        "use crate::synth::{Song, DORIAN, MAJOR, MINOR};",
        "",
        f"pub static SONGS: [Song; {len(names)}] = [",
    ]
    n = 0
    for tape in library:
        for k in tape["tracks"]:
            lines.append(
                f"    Song {{ id: {rust_str(names[n])}, tape: {rust_str(tape['name'])}, genre: {rust_str(tape['genre'])}, "
                f"title: {rust_str(k['title'])}, bpm: {k['bpm']}, root: {k['root']}, scale: &{SCALES[k['scale']]}, "
                f"bars: {k['bars']}, density: {density(k['density'])}, seed: {k['seed']} }},"
            )
            n += 1
    lines.append("];")
    return "\n".join(lines) + "\n"


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--design", default=str(DESIGN))
    ap.add_argument("--commit", default=COMMIT)
    ap.add_argument("--check", action="store_true", help="fail if the file on disk differs")
    args = ap.parse_args()
    data = evaluate(args.design, args.commit)
    text = render(data, args.commit)
    if args.check:
        same = OUT.exists() and OUT.read_text() == text
        print("locomo_tapes: up to date" if same else "locomo_tapes: tapes_data.rs differs from the design")
        sys.exit(0 if same else 1)
    OUT.write_text(text)
    tapes, tracks = len(data["library"]), sum(len(t["tracks"]) for t in data["library"])
    print(f"locomo_tapes: {tapes} tapes, {tracks} tracks in {len(data['genres'])} genres -> {OUT.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
