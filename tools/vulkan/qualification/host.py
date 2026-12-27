#!/usr/bin/env python3
"""Collect host evidence; never authorizes a production image or talks to USB."""
import argparse
import hashlib
import json
import os
import re
from pathlib import Path
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))
from run_unit_tests import resolve_rustc


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT)


def identity():
    # Include untracked sources, but exclude build products through git's ignore rules.
    names = git("ls-files", "--cached", "--others", "--exclude-standard", "-z")
    digest = hashlib.sha256()
    for name in sorted(set(names.split(b"\0")) - {b""}):
        path = ROOT / os.fsdecode(name)
        digest.update(name + b"\0")
        if path.is_symlink():
            digest.update(os.fsencode(os.readlink(path)))
        elif path.is_file():
            digest.update(path.read_bytes())
        else:
            digest.update(b"<deleted>")
        digest.update(b"\0")
    return {"head": git("rev-parse", "HEAD").decode().strip(),
            "source_sha256": digest.hexdigest(),
            "status": git("status", "--short").decode()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True,
                        help="new directory outside the source tree, or under ignored build/")
    args = parser.parse_args()
    compiler = str(resolve_rustc().resolve())
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    before = identity()
    command = ["bash", "tests/integration/run.sh", "gpu", "--nocapture"]
    report = {"production_status": "NOT QUALIFIED", "scope": "host only; mocked hardware",
              "source_before": before, "command": command,
              "hardware_evidence": "not collected", "host_passed": False}
    started = time.monotonic()
    try:
        with (out / "host.log").open("wb") as log:
            result = subprocess.run(command, cwd=ROOT, stdout=log, stderr=subprocess.STDOUT,
                                    env={**os.environ, "INTEGRATION_OUT": str(out / "integration"),
                                         "QUALIFICATION_RUSTC": compiler,
                                         "HOST_RUSTC": str(Path(__file__).with_name("rustc.py"))},
                                    timeout=600)
        report["exit_code"] = result.returncode
        # A successful filter matching zero tests is not qualification evidence.
        summaries = {}
        for page in ("4k", "64k"):
            log = (out / "integration" / f"run-{page}.log")
            text = log.read_text() if log.exists() else ""
            match = re.search(r"test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored", text)
            required = ["compiler_signature_binds_header_code_and_data_before_gpu_write",
                        "last_client_close_unlinks_scrubs_and_reseeds_even_for_same_program",
                        "shipped_queue_retirement_fault_idle_and_restore_failures_are_closed",
                        "program_upload_snapshots_exact_bytes_and_uses_trusted_identity",
                        "program_upload_rejects_lengths_bad_pointers_wrong_owner_and_target_shape",
                        "program_upload_surfaces_backend_errors_and_accepts_app_pipeline_five"]
            missing = [name for name in required if not re.search(
                r"^test [\w:]+::" + re.escape(name) + r" \.\.\. ok$", text, re.MULTILINE)]
            report.setdefault("missing_required_tests", {})[page] = missing
            summaries[page] = list(map(int, match.groups())) if match and not missing else None
        report["page_results_passed_failed_ignored"] = summaries
        report["source_after"] = identity()
        report["source_stable"] = before == report["source_after"]
        report["host_passed"] = (result.returncode == 0 and report["source_stable"]
                                 and all(v and v[0] > 0 and v[1] == 0 for v in summaries.values()))
    except (subprocess.TimeoutExpired, OSError) as exc:
        report["error"] = str(exc)
    finally:
        report["elapsed_seconds"] = round(time.monotonic() - started, 3)
        (out / "report.json").write_text(json.dumps(report, indent=2) + "\n")
    print(f"Host evidence: {out / 'report.json'}")
    print("Production: NOT QUALIFIED (hardware acceptance remains outstanding)")
    return 0 if report["host_passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
