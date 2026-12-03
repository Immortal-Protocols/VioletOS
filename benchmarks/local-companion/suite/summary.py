"""Print a short table from the suites' JSONL results.

    python3.12 summary.py results.jsonl [more.jsonl ...]
"""
from __future__ import annotations

import json
import math
import statistics
import sys
from pathlib import Path


def percentile(values: list[float], q: float) -> float:
    """Nearest-rank percentile (q in 0..1); 0.0 for nothing."""
    ordered = sorted(values)
    return ordered[max(0, math.ceil(q * len(ordered)) - 1)] if ordered else 0.0


def _table(head: list[str], lines: list[list]) -> None:
    cells = [head] + [[str(c) for c in line] for line in lines]
    widths = [max(len(row[i]) for row in cells) for i in range(len(head))]
    for n, row in enumerate(cells):
        print("  ".join(c.ljust(w) if i == 0 else c.rjust(w) for i, (c, w) in enumerate(zip(row, widths))))
        if n == 0:
            print("  ".join("-" * w for w in widths))


def print_summary(rows: list[dict]) -> None:
    said = set()
    for row in rows:
        for lane, m in row.get("meta", {}).items():
            line = f"{row['suite']} {lane} lane, port {m['port']}: {m['flags']}" if isinstance(m, dict) else ""
            if line and line not in said:
                said.add(line)
                print(line)
    walk = [r for r in rows if r.get("suite") == "walkthrough" and "ask" in r]
    if walk:
        # Rows written before the judge was recorded were all judged by play, or not built.
        judge = lambda r: r.get("judge") or ("play" if r["built"] else "none")
        lines = []
        for split in ("train", "holdout", "all"):
            part = [r for r in walk if split in (r["split"], "all")]
            if not part:
                continue
            built = [r for r in part if r["built"]]
            played = [r for r in built if judge(r) == "play"]
            traced = [r for r in built if judge(r) == "trace"]
            times = [r["total_s"] for r in built]
            lines.append([split, len(part), len(built), len(played), sum(r["hard"] for r in played), sum(r["soft"] for r in played),
                          sum(1 for r in played if not r["hard"]),
                          f"{sum(r.get('runs', False) for r in traced)}/{len(traced)}", len(built) - len(played) - len(traced),
                          f"{statistics.median(times):.0f}" if times else "-", f"{percentile(times, 0.9):.0f}" if times else "-"])
        print("\nWalkthrough (built = the builder said done; played = judged by the ask's own judge, which gives hard, soft and\n"
              "hollow = played but not hard; rust runs = Rust apps, which are only checked to run; unjudged = no way to judge here)")
        _table(["split", "asks", "built", "played", "hard", "soft", "hollow", "rust runs", "unjudged", "median s", "p90 s"], lines)
        hollow = [f"{r['ask']} ({' '.join(r['failed'])})" for r in walk if r["built"] and judge(r) != "none"
                  and not (r["hard"] or (judge(r) == "trace" and r.get("runs")))]
        if hollow:
            print("hollow: " + "; ".join(hollow))
        unbuilt = [f"{r['ask']} ({r.get('error', '')[:60]})" for r in walk if not r["built"]]
        if unbuilt:
            print("no build: " + "; ".join(unbuilt))
        unjudged = [f"{r['ask']} ({r.get('lang', '')} {r.get('error', '')[:60]})".replace(" )", ")") for r in walk
                    if r["built"] and judge(r) == "none"]
        if unjudged:
            print("unjudged: " + "; ".join(unjudged))
    talk = [r for r in rows if r.get("suite") == "talk" and "mode" in r]
    if talk:
        print("\nTalk while building (voice turns sent during one build; latency is time to an answer, waits on 429 included)")
        _table(["mode", "turns", "first try", "429s", "median s", "p90 s", "max s", "build", "build s", "pass"],
               [[r["mode"], r["turns"], r["answered_first_try"], r["rejections"], f"{r['median_s']:.2f}", f"{r['p90_s']:.2f}",
                 f"{r['max_s']:.2f}", "ok" if r["build_ok"] else "FAIL", f"{r['build_s']:.1f}", "yes" if r["pass"] else "NO"]
                for r in talk])
        for r in talk:
            if not r["build_ok"] and r.get("build_detail"):
                print(f"build failed ({r['mode']}): {r['build_detail']}")
    battery = [r for r in rows if "tier" in r and "ok" in r]
    if battery:
        passed = [r for r in battery if r["ok"]]
        print("\nBattery (the 36 specified apps)")
        _table(["apps", "passed", "under target", "median s"],
               [[len(battery), len(passed), sum(r["under_target"] for r in battery),
                 f"{statistics.median(r['total_s'] for r in passed):.1f}" if passed else "-"]])


def main() -> int:
    if len(sys.argv) < 2:
        raise SystemExit(__doc__)
    rows = [json.loads(line) for path in sys.argv[1:] for line in Path(path).read_text().splitlines() if line.strip()]
    print_summary(rows)
    return 0


if __name__ == "__main__":
    sys.exit(main())
