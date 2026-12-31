"""Generate public mission status for the combined Pages site. Issue text is never part of the feed."""

import datetime
import json
import os
from pathlib import Path
import sys
from urllib.request import Request, urlopen

REPO = "Immortal-Protocols/VioletOS"
API = f"https://api.github.com/repos/{REPO}"


def read_api(url):
    request = Request(url, headers={"Accept": "application/vnd.github+json"})
    if token := os.environ.get("GH_TOKEN"):
        request.add_unredirected_header("Authorization", f"Bearer {token}")
    with urlopen(request, timeout=30) as response:
        return json.load(response), 'rel="next"' in response.headers.get("Link", "")


def validate_snapshot(doc):
    """Keep the issue data boundary when carrying a Pages response into a new site."""
    if (not isinstance(doc, dict) or set(doc) != {"schema_version", "repo", "generated_at", "count", "missions"}
            or doc["schema_version"] != "2.0.0" or doc["repo"] != REPO
            or not isinstance(doc["missions"], list) or type(doc["count"]) is not int
            or doc["count"] != len(doc["missions"])):
        raise ValueError("Invalid Missions envelope")
    datetime.datetime.strptime(doc["generated_at"], "%Y-%m-%dT%H:%M:%SZ")
    seen = set()
    for row in doc["missions"]:
        if (not isinstance(row, dict) or set(row) != {"number", "state"}
                or type(row["number"]) is not int or row["number"] <= 0
                or row["number"] in seen or row["state"] not in ("open", "closed")):
            raise ValueError("Invalid Missions row")
        seen.add(row["number"])


def generate(directory, read=read_api):
    repo, _ = read(API)
    if repo["full_name"] != REPO or repo["private"] is not False or repo["visibility"] != "public":
        raise ValueError("Expected the public VioletOS repository")

    rows = {}
    page = 1
    while True:
        issues, more = read(f"{API}/issues?labels=mission&state=all&per_page=100&page={page}")
        if not isinstance(issues, list):
            raise ValueError("Invalid issue page")
        for issue in issues:
            if ("pull_request" in issue or issue.get("private", False)
                    or issue.get("visibility", "public") != "public"):
                continue
            if not any(
                label["name"].lower() == "mission" for label in issue["labels"]
            ):
                continue
            number, state = issue["number"], issue["state"]
            if (issue["repository_url"] != API or type(number) is not int or number <= 0
                    or state not in ("open", "closed")):
                raise ValueError("Invalid mission issue")
            # Allowlist fields. Never copy arbitrary issue data or interpret Markdown.
            rows.setdefault(number, {"number": number, "state": state})
        if not more:
            break
        page += 1

    # A successful, complete empty listing revokes the last membership too.
    payload = {
        "schema_version": "2.0.0",
        "repo": REPO,
        "count": len(rows),
        "generated_at": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "missions": [rows[n] for n in sorted(rows, reverse=True)],
    }
    directory.mkdir()  # Never upload a pre-existing tree.
    (directory / "missions.json").write_text(json.dumps(payload) + "\n", encoding="utf-8")


if __name__ == "__main__":
    generate(Path(sys.argv[1]))
