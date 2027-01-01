"""Refresh a bounded batch of public releases using the regular Store verifier."""
from collections import Counter
from datetime import datetime
import json
import os
from pathlib import Path
import sys
import time
from urllib.request import Request, urlopen

import store_index as idx
from store_index import identity, require

BATCH = 6
PER_OWNER = 2


# A single fixed query per tick, even when a developer publishes many times.
# Discovery handles older, unmarked, deleted, replaced and overflow releases.
QUERY = """
query {
  search(type: REPOSITORY, query: "topic:violetos is:public sort:updated-desc", first: 100) {
    nodes {
      ... on Repository {
        databaseId
        owner { ... on User { databaseId } ... on Organization { databaseId } }
        latestRelease {
          databaseId publishedAt isDraft isPrerelease
          releaseAssets(first: 16) { nodes { name } }
        }
      }
    }
  }
}
"""


def recent(now):
    request = Request(f"{idx.API}/graphql", json.dumps({"query": QUERY}).encode(),
                      headers={"Content-Type": "application/json", "User-Agent": "VioletOS-Store"})
    request.add_unredirected_header("Authorization", "Bearer " + os.environ["GH_TOKEN"])
    with urlopen(request, timeout=30) as response:
        data = response.read(idx.LIMIT + 1)
        require(response.status == 200 and len(data) <= idx.LIMIT, "Invalid release search response")
    return candidates(json.loads(data), now)


def candidates(response, now):
    require(not response.get("errors"), "Incomplete release search")
    found = []
    for repo in response["data"]["search"]["nodes"]:
        release = (repo or {}).get("latestRelease")
        if not release or release["isDraft"] or release["isPrerelease"] or not release["publishedAt"]:
            continue
        stamp = datetime.fromisoformat(release["publishedAt"].replace("Z", "+00:00")).timestamp()
        if not 0 <= now - stamp < 900:
            continue
        if not any(a["name"].lower().endswith((".elf", ".vbdl", "-violet.py"))
                   for a in release["releaseAssets"]["nodes"]):
            continue
        found.append((stamp, identity(repo["databaseId"]), identity(repo["owner"]["databaseId"]),
                      identity(release["databaseId"])))
    return [(rid, owner, release) for _, rid, owner, release in sorted(found, reverse=True)]


class Deferred(Exception):
    """The full reconciliation has a larger request budget."""


def limited(call, remaining, deadline):
    def request(*args):
        nonlocal remaining
        if not remaining or time.monotonic() >= deadline:
            raise Deferred()
        remaining -= 1
        return call(*args)
    return request


def refresh(old, now, hints, decisions, *, keys=idx.STORE, api=idx.read_api, read=idx.read_range):
    """Hints contain only numeric repo, owner and release IDs. Never trust a supplied URL or asset."""
    idx.require_fresh(old, now)
    require(now >= old["generated_at"], "Future Store snapshot")
    require(idx.verdict_bytes(decisions).hex() == old["verdicts"]["body"], "Store verdicts need publication")
    _, extra = idx.carry_grants(old, old["verdicts"], None, keys)
    reviewed = decisions["reviewed"] + extra
    apps = {a["repo_id"]: a for a in old["apps"]}
    names = old["names"].copy()
    seen, owners = set(), Counter()
    deadline = time.monotonic() + 120
    attempted = changed = 0
    for rid, owner, release in hints:
        if attempted >= BATCH or time.monotonic() >= deadline:
            break
        prior = apps.get(rid)
        if rid in seen or owners[owner] >= PER_OWNER:
            continue
        if prior and (prior["owner_id"] != owner or any(
                r.get("release_id") == release for r in prior["releases"] + prior.get("mac_releases", []))):
            continue
        seen.add(rid)
        owners[owner] += 1
        attempted += 1
        # Bound work even for a repository with many assets or retained reviews.
        lookup = limited(api, 6, deadline)
        try:
            repo, _ = lookup(f"{idx.API}/repositories/{identity(rid)}")
            if (identity(repo["id"]) != rid or identity(repo["owner"]["id"]) != identity(owner)
                    or repo["private"] is not False or repo["visibility"] != "public"
                    or repo["fork"] is not False or "violetos" not in repo["topics"]):
                continue
            partial = idx.generate(dict(old, names=names), now, old["verdicts"], directory=keys,
                                   api=lookup, read=limited(read, 32, deadline), reviewed=reviewed, selected=[repo])
            app, = partial["apps"]
            # An empty, incomplete or already superseded release cannot remove
            # a listing, reserve a name or force a deployment on this path.
            if not any(r["release_id"] == identity(release) for r in app["releases"] + app["mac_releases"]):
                continue
        except (Deferred, OSError, ValueError, KeyError, TypeError) as error:
            print(f"Deferred repository {rid} to discovery ({type(error).__name__})")
            continue
        names = partial["names"]
        apps[rid] = app
        changed += 1
    print(f"Store release check: {attempted} repositories inspected, {changed} updated")
    if not changed:
        return None
    # Unchanged rows retain the original expiry. Only a full discovery may renew it.
    return dict(old, sequence=identity(old["sequence"] + 1), generated_at=now,
                names=names, apps=[apps[rid] for rid in sorted(apps)])


def build(site, now, *, keys=idx.STORE, search=recent, api=idx.read_api, read=idx.read_range):
    hints = search(now)
    if not hints:
        print("No recent release candidates")
        return False
    old = idx.previous(directory=keys)
    decisions = json.loads((keys / "verdicts.json").read_text())
    result = refresh(old, now, hints, decisions, keys=keys, api=api, read=read)
    if not result:
        return False
    data = idx.catalogue_bytes(result, discovery=False)
    idx.reuse_missions(site)
    (site / "store-index.json").write_bytes(data)
    return True


if __name__ == "__main__":
    changed = build(Path(sys.argv[1]), int(time.time()))
    with open(os.environ["GITHUB_OUTPUT"], "a") as out:
        print("changed=" + ("true" if changed else "false"), file=out)
