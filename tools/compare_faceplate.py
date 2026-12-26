#!/usr/bin/env python3
"""Compare captured 720×1600 BGRA scanouts with the selected Faceplate handoff.

For deterministic host renders after a live switch, from the repository root:
  VIOLET_APPEARANCE_CAPTURES="$PWD/build/appearance" cargo test --manifest-path apps/Cargo.toml \
    -p home -p settings -p faceplate-notes -p music --bins live_appearance
  python3 tools/compare_faceplate.py --exact build/appearance/before build/appearance/after
"""
import argparse
from html import escape
import json
from pathlib import Path
import re


def compare_exact(reference, captures):
    """Check a live switch back to the original settings, including every band pixel."""
    expected = {p.name for p in reference.glob("*.bgra")}
    actual = {p.name for p in captures.glob("*.bgra")}
    if not expected or expected != actual:
        raise SystemExit(f"Expected matching nonempty BGRA sets, differing names: {sorted(expected ^ actual)}")
    for name in sorted(expected):
        before = (reference / name).read_bytes()
        after = (captures / name).read_bytes()
        if len(before) != 720 * 1600 * 4 or before != after:
            raise SystemExit(f"{name}: invalid or differing 720×1600 scanouts")
    print(f"Compared {len(expected)} BGRA pairs, all identical")


def compare_edges(reference, native, parts):
    from PIL import ImageColor
    # Use the middle of each measured edge only when the reference shows a flat
    # inside and a different flat outside. Occluded edges are not measurable.
    matched = total = 0
    for part in parts:
        if part["kind"] != "box" or not re.fullmatch(r"rgb\([\d, ]+\)", part.get("fill", "")):
            continue
        fill = ImageColor.getrgb(part["fill"])
        left, top, right, bottom = (round(v * 2) for v in
            (part["x"], part["y"], part["x"] + part["w"], part["y"] + part["h"]))
        mid_x, mid_y = (left + right) // 2, (top + bottom) // 2
        for x, y, dx, dy in ((left, mid_y, 1, 0), (right - 1, mid_y, -1, 0),
                             (mid_x, top, 0, 1), (mid_x, bottom - 1, 0, -1)):
            if not (3 <= x < reference.width - 3 and 3 <= y < reference.height - 3):
                continue
            def sample(image, offset):
                return image.getpixel((x + dx * offset, y + dy * offset))
            outside = sample(reference, -2)
            if outside == fill or sample(reference, -1) != outside or sample(reference, 0) != fill or sample(reference, 1) != fill:
                continue
            total += 1
            matched += any(sample(native, shift - 1) == outside and sample(native, shift) == fill
                           for shift in (-1, 0, 1))
    return matched, total


def timings(folder):
    latest = {}
    suites = [p for p in folder.glob("frame-timings-*.json") if p.stem != "frame-timings-stock"]
    for file in sorted(suites, key=lambda p: p.stat().st_mtime):
        latest.update(json.loads(file.read_text()))
    stock_file = folder / "frame-timings-stock.json"
    stock = json.loads(stock_file.read_text()) if stock_file.exists() else {}
    rows = []
    for name, value in sorted(latest.items()):
        if not isinstance(value, dict):
            continue
        before = stock.get(name, {}).get("mean_compositor_ms")
        before_text = f"{before:.2f} ms" if before is not None else "—"
        rows.append(f'<tr><th>{escape(name.title())}</th><td>{before_text}</td>'
                    f'<td>{value["mean_compositor_ms"]:.2f} ms</td><td>{value["compositions"]}</td>'
                    f'<td>{value["compositions_over_8_ms"]}</td></tr>')
    latency = latest.get("calculator_slop_crossing_ms")
    gesture = ""
    if latency is not None:
        gesture = (f"<p>After crossing the reference’s four logical-pixel gesture threshold, "
                   f"the swipe changed the captured app in {latency:.1f} ms of host wall time. "
                   "The short drag returned to Calculator and the full swipe settled on Home.</p>")
    return ('<section><h2>Emulator gestures</h2>' + gesture +
            '<p>The table measures compositor work over the same bottom-edge input sequence on AArch64 QEMU. '
            'The stock build has its original navigation. The stock Agent opens on its pairing screen. '
            'The Faceplate Agent measurement uses a paired local companion. A dash means there is no measured stock equivalent. '
            'Handset refresh rate and input latency require a physical test.</p>'
            '<table><thead><tr><th>Application</th><th>Main</th><th>Faceplate</th><th>Compositions</th>'
            '<th>Over 8 ms</th></tr></thead><tbody>' + "".join(rows) + '</tbody></table></section>')

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path, help="handoff/screens directory")
    parser.add_argument("captures", type=Path, help="directory containing native .bgra captures")
    parser.add_argument("--exact", action="store_true", help="compare two BGRA directories byte for byte, without Pillow")
    args = parser.parse_args()
    if args.exact:
        return compare_exact(args.reference, args.captures)
    from PIL import Image, ImageChops, ImageDraw, ImageFont
    gallery = []
    records = {}
    font_path = Path(__file__).resolve().parents[1] / "apps/lib/violet/fonts/faceplate/SpaceGrotesk-Medium.ttf"
    font = ImageFont.truetype(str(font_path), 24)
    for raw in sorted(args.captures.glob("*.bgra")):
        scene = raw.stem
        native = Image.frombytes("RGBA", (720, 1600), raw.read_bytes(), "raw", "BGRA").convert("RGB")
        native.save(args.captures / f"{scene}-native.png")
        reference_scene = {"home-device-catalog": "home-bento",
                           "settings-wifi-connected": "settings-wifi"}.get(scene, scene)
        source = args.reference / f"{reference_scene}.png"
        if not source.exists():
            continue
        reference = Image.open(source).convert("RGB")
        assert reference.size == native.size
        difference = ImageChops.difference(reference, native)
        red, green, blue = difference.split()
        identical = ImageChops.lighter(red, ImageChops.lighter(green, blue)).histogram()[0]
        exact = identical * 100 / (720 * 1600)
        info = json.loads(source.with_suffix(".json").read_text())
        matched, total = compare_edges(reference, native, info["parts"])
        records[scene] = dict(equal_pixels_pct=round(exact, 2), matching_edge_probes=matched, measured_edge_probes=total)
        canvas = Image.new("RGB", (1440, 1660), "white")
        canvas.paste(reference, (0, 60))
        canvas.paste(native, (720, 60))
        draw = ImageDraw.Draw(canvas)
        draw.text((24, 14), "Faceplate reference", font=font, fill="black")
        draw.text((744, 14), "VioletOS · QEMU", font=font, fill="black")
        canvas.save(args.captures / f"{scene}-comparison.png")
        canvas.thumbnail((600, 700))
        canvas.save(args.captures / f"{scene}-preview.png")
        gallery.append(f'<figure><a href="{scene}-comparison.png"><img loading="lazy" '
                       f'src="{scene}-preview.png" alt="{escape(scene)} reference and native screen"></a>'
                       f'<figcaption><b>{escape(scene.replace("-", " "))}</b><br>{exact:.1f}% identical pixels · '
                       f'{matched}/{total} measured edges within 1 px</figcaption></figure>')
    (args.captures / "measurements.json").write_text(json.dumps(records, indent=2) + "\n")
    (args.captures / "index.html").write_text("""<!doctype html><html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>Faceplate on VioletOS</title>
<style>*{box-sizing:border-box}body{margin:2rem;background:#dddddb;color:#1e1e1d;font:16px system-ui,sans-serif}
main{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,300px),1fr));gap:1rem}
figure{background:#f1f0ef;border-radius:8px;padding:1rem;margin:0}img{display:block;width:100%;height:auto}
table{border-collapse:collapse;font-variant-numeric:tabular-nums}th,td{text-align:left;padding:.4rem .65rem}section{overflow-x:auto;margin-bottom:2rem}h1{font-weight:500;letter-spacing:-.04em}p{max-width:65ch}figcaption{margin-top:.75rem}a{color:inherit}</style>
<h1>Faceplate on VioletOS</h1><p>The Faceplate 0.12 handoff is on the left and the native AArch64 emulator is on the right. Both use Ash light, Space Grotesk and fine grid dots.
Open a pair to see it at handset resolution. The edge count samples visible flat box boundaries.
The pixel comparison includes the live clock, application data, icon animation and playback position.
“Home device catalog” uses the Moto application's list in QEMU. The regular QEMU build also lists its ABI test applications.
The Maps and Compass captures use a simulated fix at the middle of the bundled Berlin map (Lastbook's map set, the centre of Berlin). Wi-Fi shows the emulator’s networks.
Hotspot and Flight mode are unavailable. The Store includes the five reference entries and the actual installed catalog.</p>"""
        + timings(args.captures) + "<main>" + "\n".join(gallery) + "</main></html>\n")
    print(f"Compared {len(records)} scenes in {args.captures}")


if __name__ == "__main__":
    main()
