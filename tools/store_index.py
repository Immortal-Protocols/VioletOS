"""Build the public Store catalogue. Never execute or unpack publisher files."""
import argparse
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import tempfile
import time
from urllib.error import HTTPError
from urllib.parse import quote
from urllib.request import Request, urlopen

from missions_index import read_api, validate_snapshot

ROOT = Path(__file__).resolve().parents[1]
STORE = ROOT / "store"
BASE = "https://immortal-protocols.github.io/VioletOS/store-index.json"
API = "https://api.github.com"
LIMIT = 2 << 20
CAPS = set(re.findall(r'\(Cap::\w+, "([\w-]+)"\)', (ROOT / "system/sentinel/common.rs").read_text()))
RESERVED = {"python", "agent", "home", "store", "settings"}
HEX = re.compile("[0-9a-f]{64}")
DER = {"index": "302a300506032b6570032100", "verdict": "3059301306072a8648ce3d020106082a8648ce3d030107034200"}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def identity(n):
    require(type(n) is int and 0 < n < 2**53, "Invalid numeric identity")
    return n


def public(kind, directory=STORE):
    key = bytes.fromhex((directory / f"{kind}.pub").read_text())
    require(len(key) == (32 if kind == "index" else 65), "Missing or invalid public key")
    return key


def openssl(kind, body, *, signature=None, private=None, directory=STORE):
    """Use the runner's OpenSSL 3+. Private input is never a command argument."""
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        data = root / "data"
        data.write_bytes(body)
        signing = private is not None
        key = root / "key"
        if signing:
            key.write_bytes(private)
        else:
            key.write_bytes(bytes.fromhex(DER[kind]) + public(kind, directory))
            (root / "sig").write_bytes(signature)
        args = ["openssl", "pkeyutl", "-rawin", "-in", str(data), "-inkey", str(key)]
        if kind == "verdict":
            args += ["-digest", "sha256"]
        args += ["-sign"] if signing else ["-verify", "-pubin", "-keyform", "DER", "-sigfile", str(root / "sig")]
        result = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        require(result.returncode == 0, f"{kind} signature failed")
        return result.stdout


def verdict_bytes(doc):
    """Canonical, bounded offline payload shared with no_std Runtime.
    Only decisions are transmitted. Review notes and reasons stay in git.
    """
    reviewed, revoked = doc["reviewed"], doc["revoked"]
    require(len(reviewed) + len(revoked) <= 512, "Too many verdicts")
    out = bytearray(struct.pack("<4sQHH", b"VVT1", identity(doc["sequence"]), len(reviewed), len(revoked)))
    for reviewed_row, rows in [(True, reviewed), (False, revoked)]:
        records = set()
        for row in rows:
            require(("repo_id" in row and "sha256" in row) if reviewed_row else
                    (("repo_id" in row) != ("sha256" in row)), "Invalid verdict scope")
            repo = identity(row["repo_id"]) if "repo_id" in row else 0
            digest = row.get("sha256", "0" * 64)
            require(HEX.fullmatch(digest) and ("sha256" not in row or int(digest, 16)), "Invalid verdict digest")
            require(row.get("date" if reviewed_row else "reason"), "Missing verdict documentation")
            if reviewed_row:
                evidence = row.get("docker") or {}
                require(evidence.get("rebuild_sha256") == digest and
                        HEX.fullmatch(evidence.get("builder_sha256", "")) and
                        re.fullmatch("[0-9a-f]{40}", evidence.get("source_commit", "")) and
                        evidence.get("tag") and identity(evidence.get("owner_id")),
                        "Reviewed requires matching Docker rebuild evidence")
            records.add(struct.pack("<Q", repo) + bytes.fromhex(digest))
        require(len(records) == len(rows), "Duplicate verdict")
        out.extend(b"".join(sorted(records)))
    return bytes(out)


def check_verdicts(value, directory=STORE):
    data = bytes.fromhex(value["body"])
    openssl("verdict", data, signature=bytes.fromhex(value["signature"]), directory=directory)
    magic, seq, nr, nx = struct.unpack("<4sQHH", data[:16])
    require(magic == b"VVT1" and seq and nr + nx <= 512 and len(data) == 16 + 40 * (nr + nx), "Invalid verdicts")
    return seq, data, {data[i:i + 40] for i in range(16 + nr * 40, len(data), 40)}


def bounded(url, size):
    with urlopen(Request(url, headers={"User-Agent": "VioletOS-Store", "Cache-Control": "no-cache"}), timeout=20) as resp:
        data = resp.read(size + 1)
        require(resp.status == 200 and len(data) <= size, "Invalid Pages response")
        return data


def signed_snapshot(bootstrap=False, directory=STORE):
    try:
        body = bounded(BASE, LIMIT)
    except HTTPError as exc:
        if bootstrap and exc.code == 404:
            return None
        raise
    signature = bounded(BASE + ".sig", 64)
    openssl("index", body, signature=signature, directory=directory)
    doc = json.loads(body)
    require(doc["schema_version"] == 1, "Unknown catalogue schema")
    identity(doc["sequence"])
    check_verdicts(doc["verdicts"], directory)
    return doc, body, signature


def previous(bootstrap=False, directory=STORE):
    snapshot = signed_snapshot(bootstrap, directory)
    return snapshot[0] if snapshot else None


def require_fresh(doc, now):
    start, end = doc["generated_at"], doc["expires"]
    require(start < end <= start + 48 * 3600 and start - 300 <= now < end, "Full Store refresh required")


def reuse_store(site, now, directory=STORE):
    """An issue event must not sign, reserialize, renew or enumerate the Store."""
    require((site / "missions.json").is_file(), "Missing Missions feed")
    doc, body, signature = signed_snapshot(directory=directory)
    require_fresh(doc, now)
    # Reject a stale Pages response if main already carries newer decisions.
    decisions = verdict_bytes(json.loads((directory / "verdicts.json").read_text()))
    require(bytes.fromhex(doc["verdicts"]["body"]) == decisions, "Store verdicts need publication")
    (site / "store-index.json").write_bytes(body)
    (site / "store-index.json.sig").write_bytes(signature)


def reuse_missions(site):
    body = bounded(BASE.rsplit("/", 1)[0] + "/missions.json", LIMIT)
    doc = json.loads(body)
    validate_snapshot(doc)
    site.mkdir()
    (site / "missions.json").write_text(json.dumps(doc) + "\n", encoding="utf-8")


def read_range(url, start, length, size):
    require(0 < length <= 2048 and 0 <= start < start + length <= size, "Bad range")
    end = start + length - 1
    request = Request(url, headers={"Range": f"bytes={start}-{end}", "Accept-Encoding": "identity"})
    with urlopen(request, timeout=20) as response:
        if response.status != 206 or response.headers.get("Content-Range") != f"bytes {start}-{end}/{size}":
            raise IOError("GitHub ignored or changed requested range")
        data = response.read(length + 1)
        if len(data) != length:
            raise IOError("Truncated release range")
        return data


def manifest(asset, read):
    size = asset["size"]
    get = lambda pos, count: read(asset["url"], pos, count, size)
    kind = asset["asset"].lower()
    if kind.endswith((".elf", "-violet.py")):
        maximum = (32 if kind.endswith(".elf") else 8) << 20
        require(6 < size <= maximum, "Bad executable size")
        trailer = get(size - 6, 6)
        if trailer[2:] != b"VMF1":
            return [], ""
        length = int.from_bytes(trailer[:2], "little")
        start = size - 6 - length
        require(start > 0, "Bad VMF1 length")
    else:
        require(64 < size <= 512 << 20, "Bad VBDL size")
        head = get(0, 64)
        magic, version, flags, count, ix, ixlen, start, length, ep, eplen, total = struct.unpack("<8s10I", head[:48])
        require(magic == b"VBDL1\0\0\0" and version == 1 and flags in (0, 1) and total == size
                and 0 < count <= 16384 and ix >= 64 and ixlen and ep >= 64 and 0 < eplen <= 512
                and max(ix + ixlen, ep + eplen, start + length) <= min(size, 4 << 20)
                and (not length or start >= 64), "Bad VBDL header")
    require(length <= 2048, "Manifest exceeds Sentinel limit")
    text = get(start, length).decode("utf-8") if length else ""
    caps, why = set(), ""
    for line in text.splitlines():
        key, _, value = line.partition("#")[0].partition(":")
        if key.strip() == "caps":
            caps.update(value.replace(",", " ").split())
        if key.strip() == "why" and not why:
            why = " ".join(value.split())[:96]
    require(caps <= CAPS, "Unknown capability")
    return sorted(caps), why


def reserve(names, repo_id, repo):
    key = str(identity(repo_id))
    if key not in names:
        base = re.sub(r"^violet(os)?-", "", repo.lower())
        base = re.sub("[. ]+", "-", base)
        base = re.sub("[^a-z0-9_-]", "", base)[:12].strip("-_") or "app"
        used = RESERVED.union(names.values())
        candidate = base
        n = 2
        while candidate in used:
            suffix = str(n)
            candidate = base[:12-len(suffix)] + suffix
            n += 1
        names[key] = candidate
    return names[key]


def repositories(api):
    found = {}
    page = 1
    while True:
        doc, more = api(f"{API}/search/repositories?q=topic:violetos&per_page=100&page={page}")
        require(doc["incomplete_results"] is False and doc["total_count"] <= 1000, "Incomplete GitHub search")
        for repo in doc["items"]:
            if repo["private"] is False and repo.get("visibility", "public") == "public":
                found[identity(repo["id"])] = repo
        if not more:
            require(len(found) == doc["total_count"], "Repository set changed during search")
            return [found[k] for k in sorted(found)]
        page += 1
        require(page <= 10, "Incomplete search pagination")


def release_window(api, rid, reviewed, now, stats):
    """Sample downloads once per UTC day using the existing release-list request."""
    refresh = not stats or stats["sampled_at"] // 86400 != now // 86400
    page, more = api(f"{API}/repositories/{rid}/releases?per_page={100 if refresh else 8}")
    if refresh:
        # Match the phone's native download totals. Never count checksums or policies.
        totals = {}
        for r in page:
            if not r["draft"]:
                totals[r["tag_name"]] = sum(a.get("download_count", 0) for a in r["assets"]
                                            if a["name"].lower().endswith((".elf", ".vbdl")))
        stats = dict(sampled_at=now, downloads=totals, truncated=more)
    # The larger statistics sample must never widen the installable release window.
    releases = page[:8]
    tags = {r["tag_name"] for r in releases}
    retained = {r["docker"]["tag"] for r in reviewed if r["repo_id"] == rid} - tags
    sampled = {r["tag_name"]: r for r in page[8:]}
    for tag in sorted(retained):
        release = sampled.get(tag)
        if release is None:
            try:
                release, _ = api(f"{API}/repositories/{rid}/releases/tags/{quote(tag, safe='')}")
            except HTTPError as error:
                if error.code == 404:
                    continue
                raise
        require(release["tag_name"] == tag, "Release tag changed")
        # An upload replacing the reviewed bytes must not inherit a retained slot.
        digests = {"sha256:" + r["sha256"] for r in reviewed
                   if r["repo_id"] == rid and r["docker"]["tag"] == tag}
        keep = [a for a in release["assets"]
                if a.get("digest") in digests or a.get("name") == "violet-install.json"]
        releases.append(dict(release, assets=keep))
    return sorted(releases, key=lambda r: r.get("published_at") or "", reverse=True), stats


def verify_transition(old, verdicts, directory):
    seq, body, blocks = check_verdicts(verdicts, directory)
    if old:
        prev, prior, revoked = check_verdicts(old["verdicts"], directory)
        require(seq >= prev and (seq != prev or body == prior) and revoked <= blocks, "Verdict rollback")


def generate(old, now, verdicts, *, directory=STORE, api=read_api, read=read_range, reviewed=()):
    verify_transition(old, verdicts, directory)
    names = json.loads((directory / "names.json").read_text())
    cached = {}
    prior_stats = {}
    if old:
        for key, value in old["names"].items():
            require(names.setdefault(key, value) == value, "Name reassigned")
        prior_stats = {(a["repo_id"], a["owner_id"]): a.get("statistics") for a in old["apps"]}
        cached = {(a["sha256"], Path(a["asset"]).suffix.lower(), a["size"]): a for app in old["apps"]
                  for a in app["releases"] + app.get("mac_releases", [])}
    require(len(set(names.values())) == len(names) and all(re.fullmatch("[a-z0-9_-]{1,12}", name)
            and name not in RESERVED for name in names.values()), "Invalid or duplicate reserved name")
    apps = []
    for repo in repositories(api):
        rid, owner, slug = repo["id"], repo["owner"]["login"], repo["name"]
        full = f"{owner}/{slug}"
        require(re.fullmatch(r"[\w.-]+/[\w.-]+", full, re.ASCII) and full == repo["full_name"], "Invalid repository")
        owner_id = identity(repo["owner"]["id"])
        releases, stats = release_window(api, rid, reviewed, now, prior_stats.get((rid, owner_id)))
        rows, mac_rows = [], []
        for release in releases:
            if release["draft"] or release["prerelease"]:
                continue
            has_policy = any(a["name"] == "violet-install.json" for a in release["assets"])
            for asset in release["assets"]:
                name, url = asset["name"], asset["browser_download_url"]
                digest = (asset.get("digest") or "").removeprefix("sha256:")
                if not (name.lower().endswith((".vbdl", ".elf", "-violet.py")) and HEX.fullmatch(digest)
                        and asset["digest"] == "sha256:" + digest and url.startswith(f"https://github.com/{full}/releases/download/")):
                    continue
                # A replacement upload can retain its release URL, name and byte count.
                suffix = Path(name).suffix.lower()
                row = dict(tag=release["tag_name"], release_id=identity(release["id"]),
                           published_at=release.get("published_at") or "", has_install_policy=has_policy,
                           asset=name, asset_id=identity(asset["id"]), updated_at=asset.get("updated_at") or "",
                           url=url, size=asset["size"], sha256=digest)
                hit = cached.get((digest, suffix, row["size"]))
                try:
                    if hit:
                        caps, why = hit["caps"], hit["why"]
                    else:
                        caps, why = manifest(row, read)
                except ValueError:
                    continue  # malformed publisher metadata, never invent a preview
                # Old phone readers must never consider Python or oversize ELF offers.
                mac_only = suffix == ".py" or (suffix == ".elf" and row["size"] > 8 << 20)
                target = mac_rows if mac_only else rows
                target.append(dict(row, caps=caps, why=why))
        assigned = reserve(names, rid, slug)
        apps.append(dict(repo_id=rid, owner_id=owner_id, owner=owner, repo=slug,
                         topics=repo.get("topics", []), language=repo.get("language") or "",
                         pushed_at=repo.get("pushed_at") or "", forks=repo.get("forks_count", 0),
                         statistics=stats, mac_releases=mac_rows,
                         name=assigned, title=assigned.replace("-", " ").title(), stars=repo["stargazers_count"],
                         description=" ".join((repo.get("description") or "").split())[:256], releases=rows))
    return dict(schema_version=1, sequence=identity(old["sequence"] + 1 if old else 1), generated_at=now,
                expires=now + 48 * 3600, apps=apps, names=names, verdicts=verdicts)


def build(directory, bootstrap, *, verdicts_only=False, keys=STORE):
    require((directory / "missions.json").is_file(), "Missing Missions feed")
    decisions = json.loads((keys / "verdicts.json").read_text())
    body = verdict_bytes(decisions)
    verdicts = dict(body=body.hex(), signature=(keys / "verdicts.sig").read_text().strip())
    old = previous(bootstrap, keys)
    now = int(time.time())
    if verdicts_only:
        require_fresh(old, now)
        verify_transition(old, verdicts, keys)
        # A verdict update cannot extend the lifetime of the underlying release metadata.
        result = dict(old, sequence=identity(old["sequence"] + 1), verdicts=verdicts)
    else:
        result = generate(old, now, verdicts, directory=keys, reviewed=decisions["reviewed"])
    data = json.dumps(result, separators=(",", ":"), sort_keys=True).encode() + b"\n"
    require(len(data) <= LIMIT, "Catalogue too large")
    (directory / "store-index.json").write_bytes(data)


def sign(directory, private, keys=STORE):
    data = (directory / "store-index.json").read_bytes()
    require((directory / "missions.json").is_file() and len(data) <= LIMIT, "Invalid site")
    check_verdicts(json.loads(data)["verdicts"], keys)
    signature = openssl("index", data, private=private)
    openssl("index", data, signature=signature, directory=keys)
    (directory / "store-index.json.sig").write_bytes(signature)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("command", choices=["build", "reuse-store", "reuse-missions", "update-verdicts", "sign", "verdict-payload"])
    parser.add_argument("path", type=Path)
    parser.add_argument("--bootstrap", action="store_true")
    args = parser.parse_args()
    if args.command == "build":
        build(args.path, args.bootstrap)
    elif args.command == "reuse-store":
        reuse_store(args.path, int(time.time()))
    elif args.command == "reuse-missions":
        reuse_missions(args.path)
    elif args.command == "update-verdicts":
        build(args.path, False, verdicts_only=True)
    elif args.command == "sign":
        sign(args.path, os.environ.pop("STORE_INDEX_KEY").encode())
    else:
        args.path.write_bytes(verdict_bytes(json.loads((STORE / "verdicts.json").read_text())))
