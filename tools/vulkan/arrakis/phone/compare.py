"""Compare two or more matched sets of on-phone chase logs, excluding warmup."""
import argparse
import json
import re
from pathlib import Path
from statistics import mean


def samples(directory, name, backend):
    frames = {}
    for part in "abc":
        text = (directory / f"{name}{part}.status").read_text(errors="replace")
        for line in text.splitlines():
            if not line.startswith(f"arrbench: backend={backend} "):
                continue
            pairs = dict(re.findall(r"(\w+)=([-0-9.]+)", line))
            if "heading" not in pairs:
                continue
            row = {k: float(v) for k,v in pairs.items()}
            frame = int(row.pop("frame"))
            if frame in frames and frames[frame] != row:
                raise ValueError(f"ambiguous {name} at frame {frame}")
            if row["state"] != 1 or row["gpu"] != 1 or abs(row["sim_t"] - frame / 60) > .001:
                raise ValueError(f"unexpected game or renderer state at {frame}")
            frames[frame] = row
    if sorted(frames) != list(range(60, 601, 60)):
        raise ValueError(f"incomplete run {name}: {sorted(frames)}")
    return [frames[n] for n in sorted(frames)]


def fps(rows):
    # Every interval measures 60 frames, so weight by elapsed time.
    return round(1 / mean(1 / row["fps"] for row in rows), 3)


def compare(directory, pairs):
    result = {}
    headings = None
    for index, backend in enumerate(("legacy", "vulkan")):
        runs = [samples(directory, pair[index], backend) for pair in pairs]
        for run in runs:
            angles = [row["heading"] for row in run]
            if headings is None:
                headings = angles
            if angles != headings:
                raise ValueError("different steering paths")
        full = [row for run in runs for row in run]
        steady = [row for run in runs for row in run[1:]]
        result[backend] = dict(
            fps_all=fps(full), fps_after_first_60=fps(steady),
            steady_frames=len(steady)*60, all_frames=len(full)*60,
            steady_work_ms=round(mean(r["work_ms"] for r in steady), 3),
            steady_submit_ms=round(mean(r["submit_ms"] for r in steady), 3),
            steady_runs_fps=[fps(run[1:]) for run in runs], runs=runs)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--pair", nargs=2, required=True, action="append",
                        metavar=("LEGACY", "VULKAN"))
    args = parser.parse_args()
    print(json.dumps(compare(args.directory, args.pair), indent=2))
