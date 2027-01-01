"""Build the public Store catalogue. Never execute or unpack publisher files."""
import argparse
import hashlib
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


def openssl(kind, body, *, signature=None, private=None, directory=STORE, verify_key=None):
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
            key.write_bytes(bytes.fromhex(DER[kind]) + (public(kind, directory) if verify_key is None else verify_key))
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


def authority_payload(verdicts, key):
    require(len(key) == 32, "Invalid review authority")
    return b"VDA1" + hashlib.sha256(bytes.fromhex(verdicts["body"])).digest() + key


def grant_payload(verdicts, rows):
    require(0 < len(rows) <= 512, "Invalid review count")
    records = set()
    for row in rows:
        digest = row["sha256"]
        require(set(row) == {"repo_id", "sha256", "tag"} and HEX.fullmatch(digest) and int(digest, 16)
                and re.fullmatch(r"[\w-][\w.-]{0,127}", row["tag"], re.ASCII), "Invalid review")
        records.add(struct.pack("<Q", identity(row["repo_id"])) + bytes.fromhex(digest))
    require(len(records) == len(rows), "Duplicate review")
    # Tags only guide discovery. Only exact numeric IDs and digests confer a badge.
    return b"VRA1" + hashlib.sha256(bytes.fromhex(verdicts["body"])).digest() + b"".join(sorted(records))


def check_grants(doc, directory=STORE):
    value = doc.get("delegated")
    if value is None:
        return []
    require(set(value) == {"key", "certificate", "reviews", "signature"}, "Invalid review envelope")
    key = bytes.fromhex(value["key"])
    require(key != public("index", directory), "Reuse of publication key")
    openssl("verdict", authority_payload(doc["verdicts"], key),
            signature=bytes.fromhex(value["certificate"]), directory=directory)
    openssl("index", grant_payload(doc["verdicts"], value["reviews"]),
            signature=bytes.fromhex(value["signature"]), verify_key=key)
    return value["reviews"]


def carry_grants(old, verdicts, incoming, directory=STORE):
    # Advancing the offline decisions invalidates outstanding delegations.
    prior = old.get("delegated") if old and old["verdicts"]["body"] == verdicts["body"] else None
    value = incoming if incoming is not None else prior
    rows = check_grants(dict(verdicts=verdicts, delegated=value), directory)
    if prior and incoming is not None:
        require(prior["key"] == incoming["key"] and all(r in rows for r in prior["reviews"]),
                "Delegated review rollback")
    return value, [dict(row, docker=dict(tag=row["tag"])) for row in rows]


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
    check_grants(doc, directory)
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
    require(0 < length <= 4 << 20 and 0 <= start < start + length <= size, "Bad range")
    end = start + length - 1
    request = Request(url, headers={"Range": f"bytes={start}-{end}", "Accept-Encoding": "identity"})
    with urlopen(request, timeout=20) as response:
        if response.status != 206 or response.headers.get("Content-Range") != f"bytes {start}-{end}/{size}":
            raise IOError("GitHub ignored or changed requested range")
        data = response.read(length + 1)
        if len(data) != length:
            raise IOError("Truncated release range")
        return data


def program(get, offset, length, python=False):
    """Inspect the actual entrypoint, including the program table and loader."""
    head = get(offset, min(64, length))
    if python and head.startswith(b"#!/bin/python3\n"):
        return "python", []
    require(len(head) >= 52 and head[:4] == b"\x7fELF" and head[5] == 1, "Unsupported program")
    wide = head[4] == 2
    kind, machine = struct.unpack_from("<HH", head, 16)
    require(kind in (2, 3) and (head[4], machine) in ((2, 183), (1, 40)), "Unsupported ELF")
    require(not wide or length >= 64, "Short ELF")
    table = struct.unpack_from("<Q" if wide else "<I", head, 32 if wide else 28)[0]
    step, count = struct.unpack_from("<HH", head, 54 if wide else 42)
    require(step >= (56 if wide else 32) and count and table + step * count <= min(length, 65536),
            "Invalid program headers")
    headers = get(offset + table, step * count)
    needs, loads = [], 0
    for at in range(0, len(headers), step):
        if wide:
            typ, flags, start, _, _, size, mem = struct.unpack_from("<II5Q", headers, at)
        else:
            typ, start, _, _, size, mem, flags = struct.unpack_from("<7I", headers, at)
        if typ == 1 and mem:
            loads += 1
            require(size <= mem and start + size <= length and flags & 3 != 3, "Invalid segment")
        if typ == 3:
            loader = b"/lib/ld-musl-" + (b"aarch64" if wide else b"armhf") + b".so.1\0"
            require(not needs and start + size <= min(length, 65536) and size == len(loader)
                    and get(offset + start, size) == loader, "Unsupported loader")
            needs.append("musl")
    require(0 < loads <= 16, "Invalid load segments")
    return "aarch64" if wide else "aarch32", needs


def inspect_asset(asset, read, package=""):
    size = asset["size"]

    def get(pos, count):
        # Bound each request and never unpack or execute the payload.
        require(0 < count <= 4 << 20 and 0 <= pos <= size - count, "Bad asset range")
        return read(asset["url"], pos, count, size)

    name = asset["asset"].lower()
    bundle = name.endswith(".vbdl")
    if not bundle:
        # The Mac companion accepts larger native releases than the phone.
        require(6 < size <= (8 if name.endswith(".py") else 32) << 20, "Bad standalone size")
        trailer = get(size - 6, 6)
        length = int.from_bytes(trailer[:2], "little") if trailer[2:] == b"VMF1" else 0
        start = size - 6 - length if trailer[2:] == b"VMF1" else size
        require(start > 0, "Bad VMF1 length")
        arch, needs = program(get, 0, start, name.endswith(".py"))
        require((arch == "python") == name.endswith(".py"), "Wrong file type")
        # VMF1 is moved into a chunk-aligned prefix. The table stores
        # 32 bytes per payload chunk. Package names are at most 12 bytes.
        chunks = (start + 65535) // 65536
        path = (len("bin/" + package) + 3) & ~3
        prefix = 64 + path + ((length + 3) & ~3) + 16 + path + chunks * 32
        staged = 65536 * (chunks + (prefix + 65535) // 65536)
    else:
        require(64 < size <= 512 << 20, "Bad VBDL size")
        head = get(0, 64)
        magic, version, flags, count, ix, ixlen, start, length, ep, eplen, total = struct.unpack("<8s10I", head[:48])
        end = max(ix + ixlen, ep + eplen, start + length)
        if flags == 1:
            table, n, shift = struct.unpack_from("<III", head, 48)
            end = max(end, table + n)
            payload = (end + 65535) & ~65535
            require(table >= 64 and shift == 16 and size == payload + (n // 32) * 65536
                    and n % 32 == 0, "Bad chunk table")
        require(magic == b"VBDL1\0\0\0" and version == 1 and flags in (0, 1) and total == size
                and 0 < count <= 16384 and ix >= 64 and ixlen and ep >= 64 and 0 < eplen <= 512
                and end <= min(size, 4 << 20) and (not length or start >= 64), "Bad VBDL header")
        entry, index = get(ep, eplen), get(ix, ixlen)
        pos, executable = 0, None
        for _ in range(count):
            require(pos + 16 <= ixlen, "Short bundle index")
            n, kind, mode, offset, span = struct.unpack_from("<HHIII", index, pos)
            pos += 16
            require(0 < n <= 512 and pos + n <= ixlen and b"\0" not in index[pos:pos+n], "Bad bundle path")
            path = index[pos:pos+n]
            require(all(part not in ("", ".", "..") for part in path.decode().split("/")), "Invalid path")
            require(not span or (end <= offset <= size - span and (kind == 2 or offset % 4096 == 0)
                                 and (not flags or offset % 65536 == 0)), "Bad bundle file")
            if path == entry:
                require(executable is None and kind == 1 and mode & 0o111 and span, "Invalid entrypoint")
                executable = offset, span
            pos += (n + 3) & ~3
        require(executable and pos == ixlen, "Missing bundle entrypoint")
        arch, needs = program(get, *executable, python=True)
        staged = size
    require(length <= 2048, "Manifest exceeds Sentinel limit")
    text = get(start, length).decode("utf-8") if length else ""
    caps, why, minimum = set(), "", None
    for line in text.splitlines():
        field = line.partition("#")[0].strip()
        if not field:
            continue
        key, separator, value = field.partition(":")
        require(separator and key.strip(), "Invalid manifest field")
        if key.strip() == "caps":
            caps.update(value.replace(",", " ").split())
        if key.strip() == "why" and not why:
            why = " ".join(value.split())[:96]
        if key.strip() == "min-api":
            require(minimum is None and re.fullmatch("[0-9]+", value.strip()) and int(value) < 2**32,
                    "Invalid API level")
            minimum = int(value)
        if key.strip() == "requires":
            needs.extend(value.replace(",", " ").split())
    require(caps <= CAPS, "Unknown capability")
    require(set(needs) <= {"camera", "bluetooth", "gpu", "phone", "preview", "python", "musl"},
            "Unknown requirement")
    return dict(caps=sorted(caps), why=why, compatibility=dict(
        program=arch, min_api=minimum or 0, requires=sorted(set(needs)), staged_bytes=staged))


def release_policy(release, full, package, read):
    assets = [a for a in release["assets"] if a.get("name") == "violet-install.json"]
    if not assets:
        return None
    require(len(assets) == 1, "Ambiguous policy")
    asset = assets[0]
    size, url = asset["size"], asset["browser_download_url"]
    require(0 < size <= 4096 and url.startswith(f"https://github.com/{full}/releases/download/"),
            "Bad policy asset")
    data = read(url, 0, size, size)
    require(asset.get("digest") == "sha256:" + hashlib.sha256(data).hexdigest(), "Changed policy")
    policy = json.loads(data)
    require(isinstance(policy, dict) and type(policy.get("schema")) is int and policy.get("schema") == 1 and policy.get("package") == package
            and policy.get("update_policy") in ("replace", "fresh-install-only", "credential-migration")
            and type(policy.get("min_api", 0)) is int and 0 <= policy.get("min_api", 0) < 2**32,
            "Invalid policy")
    if policy["update_policy"] == "credential-migration":
        slots = policy.get("credential_slots")
        require(isinstance(slots, list) and 1 <= len(slots) <= 4
                and all(isinstance(s, str) and re.fullmatch("[A-Za-z0-9_-]{1,32}", s) for s in slots)
                and len(set(slots)) == len(slots), "Invalid protected slots")
        parts = release["tag_name"].removeprefix("v").split(".")
        require(len(parts) == 3 and all(re.fullmatch("0|[1-9][0-9]{0,9}", part)
                and int(part) < 2**32 for part in parts), "Invalid protected version")
    return policy, asset["digest"][7:]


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
        totals, history = {}, []
        for r in page:
            if r["draft"]:
                continue
            tag = r["tag_name"]
            counts = [a.get("download_count") for a in r["assets"]
                      if a["name"].lower().endswith((".elf", ".vbdl"))]
            if all(type(n) is int and n >= 0 for n in counts):
                totals[tag] = sum(counts)
            # Dates and short notes keep the Versions page independent of GitHub.
            # History never supplies assets or grants installation.
            history.append(dict(tag=tag, published_at=r.get("published_at") or "",
                                notes=(r.get("body") or "")[:384]))
        stats = dict(sampled_at=now, downloads=totals, truncated=more, history=history)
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


def generate(old, now, verdicts, *, directory=STORE, api=read_api, read=read_range, reviewed=(), selected=None):
    """Build listings. An explicit subset is only an input to a partial refresh."""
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
    for repo in repositories(api) if selected is None else selected:
        rid, owner, slug = repo["id"], repo["owner"]["login"], repo["name"]
        full = f"{owner}/{slug}"
        require(re.fullmatch(r"[\w.-]+/[\w.-]+", full, re.ASCII) and full == repo["full_name"], "Invalid repository")
        owner_id = identity(repo["owner"]["id"])
        releases, stats = release_window(api, rid, reviewed, now, prior_stats.get((rid, owner_id)))
        assigned = reserve(names, rid, slug)
        rows, mac_rows = [], []
        for release in releases:
            tag = release["tag_name"]
            if (release["draft"] or release["prerelease"] or len(tag.encode()) > 128
                    or any(c.isspace() or ord(c) < 32 or ord(c) == 127 for c in tag)
                    or any(part in ("", ".", "..") for part in tag.split("/"))):
                continue
            try:
                policy = release_policy(release, full, assigned, read)
            except ValueError:
                continue
            has_policy = policy is not None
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
                    if hit and "compatibility" in hit:
                        facts = dict(caps=hit["caps"], why=hit["why"], compatibility=hit["compatibility"])
                    else:
                        facts = inspect_asset(row, read, assigned)
                    # A descriptor belongs to this release, never the digest cache.
                    if policy:
                        rule, policy_hash = policy
                        require(rule.get("artifact_sha256") == digest, "Policy mismatch")
                        minimum = facts["compatibility"]["min_api"]
                        require(not minimum or rule.get("min_api", minimum) == minimum, "Conflicting API")
                        row.update(update_policy=rule["update_policy"], policy_sha256=policy_hash,
                                   policy_api=rule.get("min_api", minimum))
                        if rule["update_policy"] == "credential-migration":
                            require(name.lower().endswith(".vbdl") and facts["compatibility"]["program"] != "python"
                                    and "musl" not in facts["compatibility"]["requires"]
                                    and read(url, 12, 4, row["size"]) == struct.pack("<I", 1),
                                    "Protected releases need native bundles")
                except ValueError:
                    continue  # malformed publisher metadata, never invent a preview
                # Old phone readers must never consider Python or oversize ELF offers.
                mac_only = suffix == ".py" or (suffix == ".elf" and row["size"] > 8 << 20)
                target = mac_rows if mac_only else rows
                target.append(dict(row, **facts))
        apps.append(dict(repo_id=rid, owner_id=owner_id, owner=owner, repo=slug,
                         topics=repo.get("topics", []), language=repo.get("language") or "",
                         pushed_at=repo.get("pushed_at") or "", forks=repo.get("forks_count", 0),
                         statistics=stats, mac_releases=mac_rows,
                         name=assigned, title=assigned.replace("-", " ").title(), stars=repo["stargazers_count"],
                         description=" ".join((repo.get("description") or "").split())[:256], releases=rows))
    return dict(schema_version=1, sequence=identity(old["sequence"] + 1 if old else 1), generated_at=now,
                expires=now + 48 * 3600, apps=apps, names=names, verdicts=verdicts)


def catalogue_bytes(result, *, discovery):
    def encode():
        return json.dumps(result, separators=(",", ":"), sort_keys=True).encode() + b"\n"

    data = encode()
    if discovery and len(data) > LIMIT:
        # Optional notes must not crowd out signed releases. Keep the rows
        # for missing counts so readers never mistake partial sums for totals.
        for app in result["apps"]:
            stats = app.get("statistics") or {}
            if "history" in stats:
                stats["history"] = [dict(h, notes="") for h in stats["history"]
                                    if h["tag"] not in stats["downloads"]]
                if not stats["history"]:
                    del stats["history"]
        data = encode()
    require(len(data) <= LIMIT, "Catalogue too large")
    return data


def build(directory, bootstrap, *, verdicts_only=False, keys=STORE, incoming=None):
    require((directory / "missions.json").is_file(), "Missing Missions feed")
    decisions = json.loads((keys / "verdicts.json").read_text())
    body = verdict_bytes(decisions)
    verdicts = dict(body=body.hex(), signature=(keys / "verdicts.sig").read_text().strip())
    old = previous(bootstrap, keys)
    now = int(time.time())
    delegated, extra = carry_grants(old, verdicts, incoming, keys)
    if verdicts_only:
        require_fresh(old, now)
        verify_transition(old, verdicts, keys)
        # A verdict update cannot extend the lifetime of the underlying release metadata.
        result = dict(old, sequence=identity(old["sequence"] + 1), verdicts=verdicts)
    else:
        result = generate(old, now, verdicts, directory=keys, reviewed=decisions["reviewed"] + extra)
    result.pop("delegated", None)
    if delegated:
        result["delegated"] = delegated
    if incoming is not None:
        latest = incoming["reviews"][-1]
        require(any(app["repo_id"] == latest["repo_id"] and r["sha256"] == latest["sha256"]
                    and r["tag"] == latest["tag"] for app in result["apps"] for r in app["releases"]),
                "Reviewed asset missing from fresh catalogue")
    data = catalogue_bytes(result, discovery=not verdicts_only)
    (directory / "store-index.json").write_bytes(data)


def sign(directory, private, keys=STORE):
    data = (directory / "store-index.json").read_bytes()
    require((directory / "missions.json").is_file() and len(data) <= LIMIT, "Invalid site")
    check_verdicts(json.loads(data)["verdicts"], keys)
    check_grants(json.loads(data), keys)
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
        grant = os.environ.get("STORE_GRANT")
        build(args.path, args.bootstrap, incoming=json.loads(grant) if grant else None)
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
