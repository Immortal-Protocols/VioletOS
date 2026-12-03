"""Unified benchmark runner for the 36-app VioletOS local companion eval battery."""
from __future__ import annotations

import argparse
import json
import statistics
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(REPO / "companion/mac"))

from catalog import select  # noqa: E402
from judge_py import judge_python  # noqa: E402
from judge_rs import judge_rust  # noqa: E402
from lanes import Lane, add_arguments  # noqa: E402
from violet_builder.harness import build_app_local  # noqa: E402


def run_suite(args) -> int:
    with Lane(args.port, launch=not args.no_launch, environment=args.environment) as lane:
        return _run_suite(args, lane)


def _run_suite(args, lane) -> int:
    apps = select(split=args.split, tier=args.tier, lang=args.lang, name=args.name)
    if args.limit:
        apps = apps[:args.limit]
    work = args.workspace.resolve()
    out_log = args.out.resolve() if args.out else None
    if out_log:
        out_log.parent.mkdir(parents=True, exist_ok=True)
        with out_log.open("a") as f:
            f.write(json.dumps({"suite": "battery", "meta": {"build": lane.meta()}}) + "\n")

    results = []
    print(f"Running {len(apps)} app(s) on port {args.port} (workspace={work})", flush=True)
    for spec in apps:
        def check(w: Path, _name: str, _spec=spec) -> tuple[bool, str]:
            if _spec.lang == "python":
                return judge_python(_spec, w)
            return judge_rust(_spec, w)

        res = build_app_local(
            spec.prompt,
            work,
            port=args.port,
            model=args.model,
            lang=spec.lang,
            forced_name=spec.name,
            forced_title=spec.title,
            seed_code=spec.seed_code,
            max_repairs=args.max_repairs,
            host_python=args.host_python,
            extra_check=check,
        )
        row = {
            "name": spec.name,
            "split": spec.split,
            "tier": spec.tier,
            "lang": spec.lang,
            "target_s": spec.target_s,
            "ok": res.ok,
            "under_target": res.ok and res.total_s <= spec.target_s,
            "total_s": res.total_s,
            "llm_s": getattr(res, "llm_s", 0.0),
            "build_s": getattr(res, "build_s", 0.0),
            "repairs": res.repairs,
            "bytes": getattr(res, "bytes", 0),
            "output_chars": getattr(res, "output_chars", 0),
            "error": res.error[:240],
        }
        results.append(row)
        status = "PASS" if res.ok else "FAIL"
        mark = "✓" if row["under_target"] else ("~" if res.ok else "✗")
        print(
            f"[{mark}] {spec.name:11s} T{spec.tier} {spec.lang:6s} | {status} "
            f"{res.total_s:5.2f}s (llm {row['llm_s']:5.2f}s, build {row['build_s']:4.2f}s, repairs {res.repairs}) "
            f"{'' if res.ok else '-> ' + res.error[:90]}",
            flush=True,
        )
        if out_log:
            with out_log.open("a") as f:
                f.write(json.dumps(row) + "\n")

    passed = [r for r in results if r["ok"]]
    under = [r for r in results if r["under_target"]]
    med = statistics.median([r["total_s"] for r in passed]) if passed else 0.0
    print("\n--- Summary ---")
    print(f"Passed:       {len(passed)}/{len(results)} ({100*len(passed)/max(1,len(results)):.1f}%)")
    print(f"Under target: {len(under)}/{len(results)} (median pass time: {med:.2f}s)")
    return 0 if len(passed) == len(results) else 1


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--workspace", type=Path, default=REPO / "build/agent-workspace")
    ap.add_argument("--port", type=int, default=8080, help="the build lane (started through inkling_launch.py if nothing answers)")
    ap.add_argument("--model", default="flint")
    ap.add_argument("--split", choices=["train", "holdout"], default=None)
    ap.add_argument("--tier", type=int, choices=[1, 2, 3, 4], default=None)
    ap.add_argument("--lang", choices=["python", "rust"], default=None)
    ap.add_argument("--name", default=None)
    ap.add_argument("--limit", type=int, default=None)
    ap.add_argument("--max-repairs", type=int, default=2)
    ap.add_argument("--host-python", default="/opt/homebrew/bin/python3.12")
    ap.add_argument("--out", type=Path, default=None)
    add_arguments(ap)
    return run_suite(ap.parse_args())


if __name__ == "__main__":
    sys.exit(main())
