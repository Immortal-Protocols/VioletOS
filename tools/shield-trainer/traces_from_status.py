"""Rebuild Sentinel record traces from the windows a companion scored.

    python3 tools/shield-trainer/traces_from_status.py OUT_DIR LABEL STATUS.json [STATUS.json ...]

`companion_sim.py --status` and targets/qemu/test_shield.py (build/shield/last-status.json)
keep every scored window as text. This turns the windows of each process back
into the record lines the Sentinel sent (`t_ms pid app sha8 kind flags idle_s
detail target`), one file per process: OUT_DIR/benign/LABEL-APP-N.log for the
demo's ordinary apps and OUT_DIR/attack/... for photosync and themes.

The Mac's Violet Agent keeps the same windows from a real phone in
`shield-verdicts.jsonl` (one JSON row per scored window, with `boot_id`,
`pid`, `app` and `window`). That file is personal data, so it is not
converted to files here: `collect.py ingest --source handset` reads it
through `from_verdicts` and scrubs the result before anything is written
(docs/shield-data.md).

What is exact: the events, their order, their spacing inside one window,
paths, hosts, byte counts and the cross-app mark. What is rebuilt:
- A window shows the newest 16 events, so consecutive windows of a process
  overlap; each is placed where it continues the one before (`_shift`). If
  none fits (the process did more than 16 things between two scores), the
  next window starts after a gap, timed by when the two were scored.
- A window shows consecutive sends as one running total. A send that grew
  between two windows becomes one more send of the difference.
- An event's background flag is that of the first window that showed it.
- A send's target is the TCP connection before it (a send before any
  connection, the first TCP connection's). A connection is taken to be UDP
  (the runtime reports sends only for TCP, guard.rs `flush_tx`) when its
  port is not 80 or 443 and its host is an address or a STUN server: the
  Agent's direct path. A process none of whose windows shows a TCP
  connection keeps an empty target on its sends, which the phone never
  records: 715 of the 3,082 sends in targets/qemu/shield-traces/handset,
  all in Agent traces whose windows show only their STUN and UDP probes.
- Records a window never shows (EXIT, SHIELD_HIT, FROZEN, SCORE) are missing.

Complete traces are better when you can run the emulator: `companion_sim.py
--record` writes every record, and targets/qemu/test_shield_enforce.py saves its
run as build/shield/qemu-traces/enforce-last.log.
"""
from __future__ import annotations

import json
import re
import sys
from datetime import datetime
from pathlib import Path

ATTACK = {"photosync", "themes"}
LINE = re.compile(r"\[\+(\d+)ms\] (\S+) (.*?)((?: CROSS_APP=1)?)((?: SOCKS5_SEEN=[01])?)$")
FLAG_BG, FLAG_CROSS, FLAG_NEW, FLAG_DEV, FLAG_UDP = 1, 2, 4, 16, 32
ADDRESS = re.compile(r"[0-9.]+|\[[0-9a-fA-F:.]+\]")


def parse(text: str):
    """(sha8, flags, idle_s, [(dt_ms, kind, detail, cross)]) of one window's text."""
    head = text.splitlines()[0]
    fields = dict(part.split("=", 1) for part in head.split())
    events = []
    for line in text.splitlines()[2:]:
        m = LINE.match(line)
        if m:
            events.append((int(m.group(1)), m.group(2), m.group(3), bool(m.group(4))))
    flags = (FLAG_BG if fields["BG"] == "1" else 0) | (FLAG_NEW if fields["NEW_HASH"] == "1" else 0) \
        | (FLAG_DEV if fields["DEV_PUSH"] == "1" else 0)
    return fields["SHA"], flags, int(fields["USER_IDLE"].rstrip("s")), events


def _bytes(detail: str):
    return int(detail[:-1]) if detail.endswith("B") and detail[:-1].isdigit() else None


def udp(target: str) -> bool:
    host, _, port = target.rpartition(":")
    return port not in ("80", "443") and (bool(ADDRESS.fullmatch(host)) or host.lower().startswith("stun"))


def _same(old, new, last: bool) -> bool:
    if old[1] != new[1] or old[3] != new[3]:
        return False
    if old[1] == "SOCK_TX":
        a, b = _bytes(old[2]), _bytes(new[2])
        return a == b or (last and a is not None and b is not None and b > a)
    return old[2] == new[2]


def _shift(prev, cur) -> int:
    """The smallest s for which prev[s:] is how `cur` starts (the same events,
    the same spacing; the last of them may be a send that grew); len(prev) if none."""
    for s in range(len(prev)):
        n = len(prev) - s
        if n > len(cur):
            continue
        if all(_same(prev[s + j], cur[j], j == n - 1) and cur[j][0] - cur[0][0] == prev[s + j][0] - prev[s][0]
               for j in range(n)):
            return s
    return len(prev)


def trace(windows, pid: int, name: str, start_ms: int = 1000):
    """Record tuples (t_ms, pid, app, sha8, kind, flags, idle_s, detail, target)
    for one process from its windows, oldest first, and how many gaps were
    bridged. `windows` are parse() results, optionally with a fifth item: when
    the window was scored, in ms."""
    out = []
    prev, prev_abs, prev_seen = [], [], None
    last_abs, tcp, gaps = start_ms, "", 0
    for w in windows:
        sha, flags, idle, events = w[:4]
        seen = w[4] if len(w) > 4 else None
        if not events:
            continue
        s = _shift(prev, events)
        n = len(prev) - s
        if n:
            base = prev_abs[s] - events[0][0]
            if prev[-1][1] == "SOCK_TX":
                grown = _bytes(events[n - 1][2]) - _bytes(prev[-1][2])
                if grown > 0:
                    out.append((prev_abs[-1], pid, name, sha, "SOCK_TX", flags, idle, f"{grown}B", tcp))
        elif prev:
            gaps += 1
            later = (seen - prev_seen) - (events[-1][0] - events[0][0]) if seen is not None and prev_seen is not None else 0
            base = last_abs + max(1, later) - events[0][0]
        else:
            base = start_ms
        new_abs = [base + e[0] for e in events]
        for (_, kind, detail, cross), t in zip(events[n:], new_abs[n:]):
            f = flags | (FLAG_CROSS if cross else 0)
            target = ""
            if kind == "SOCK_CONN":
                target = detail
                if udp(detail):
                    f |= FLAG_UDP
                else:
                    tcp = detail
            elif kind == "SOCK_TX":
                target = tcp
            out.append((t, pid, name, sha, kind, f, idle, detail, target))
        prev, prev_abs, prev_seen = events, new_abs, seen
        last_abs = max(last_abs, new_abs[-1])
    # A send seen before any connection goes to the first TCP connection.
    first = next((r[8] for r in out if r[4] == "SOCK_CONN" and not r[5] & FLAG_UDP), "")
    return [r if r[4] != "SOCK_TX" or r[8] else r[:8] + (first,) for r in out], gaps


def _ms(stamp: str) -> int:
    return int(datetime.fromisoformat(stamp.replace("Z", "+00:00")).timestamp() * 1000)


def from_verdicts(path: Path):
    """({boot_id: records}, gaps) from a Violet Agent shield-verdicts.jsonl:
    every process of one boot rebuilt from its windows (`trace`), started at
    the time its first window was scored."""
    boots: dict[str, dict] = {}
    for line in Path(path).read_text(errors="replace").splitlines():
        try:
            d = json.loads(line)
            boot, pid, app, window, stamp = str(d["boot_id"]), int(d["pid"]), str(d["app"]), d["window"], _ms(d["time"])
            w = parse(window)
        except (ValueError, KeyError, TypeError, AttributeError, IndexError):
            continue
        if not boot:
            continue
        b = boots.setdefault(boot, {"first": stamp, "runs": {}})
        b["runs"].setdefault((pid, app, w[0]), []).append(w + (stamp,))
    out, gaps = {}, 0
    for boot, b in boots.items():
        records = []
        for (pid, app, _), windows in b["runs"].items():
            recs, g = trace(windows, pid, app, 1000 + windows[0][4] - b["first"])
            records += recs
            gaps += g
        out[boot] = sorted(records, key=lambda r: r[0])
    return out, gaps


def main():
    out, label, files = Path(sys.argv[1]), sys.argv[2], sys.argv[3:]
    seen, count = set(), {}
    for path in files:
        runs = {}
        for d in sorted(json.loads(Path(path).read_text()).get("decisions", []), key=lambda d: d["time"]):
            if d.get("window") and d.get("pid"):
                runs.setdefault((d["pid"], d["app"]), []).append(parse(d["window"]))
        for (pid, app), windows in sorted(runs.items()):
            lines = ["\t".join(str(v) for v in r) for r in trace(windows, 100, app)[0]]
            body = "\n".join(lines) + "\n"
            if len(lines) < 2 or body in seen:
                continue
            seen.add(body)
            n = count[app] = count.get(app, 0) + 1
            folder = out / ("attack" if app in ATTACK else "benign")
            folder.mkdir(parents=True, exist_ok=True)
            (folder / f"{label}-{app}-{n}.log").write_text(body)
            print(f"{folder.name}/{label}-{app}-{n}.log: {len(lines)} records")


if __name__ == "__main__":
    main()
