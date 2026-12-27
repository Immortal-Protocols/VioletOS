"""Generate docs/missions.json. Only --publish updates the dedicated review branch."""

import argparse
import datetime
import json
import os
from pathlib import Path
import subprocess

INDEX = Path("docs/missions.json")
BRANCH = "bot/missions-index"
TITLE = "chore(missions): update docs/missions.json index"
BOT_EMAIL = "41898282+github-actions[bot]@users.noreply.github.com"


def run(*args):
    return subprocess.check_output(args, text=True).strip()


def gh(*args):
    return run("gh", *args)


def build(repo, pages):
    """Project the paginated Issues response into the phone's version 1 index."""
    if not isinstance(pages, list) or not pages or not all(isinstance(p, list) for p in pages):
        raise ValueError("Expected paginated GitHub issues")
    missions = {}
    for page in pages:
        for issue in page:
            number = issue["number"]
            if issue.get("pull_request") is not None or number in missions:
                continue
            labels = [label["name"] if isinstance(label, dict) else label
                      for label in issue.get("labels") or []]
            missions[number] = {
                "number": number,
                "title": issue["title"],
                "state": issue["state"],
                "html_url": issue.get("html_url") or f"https://github.com/{repo}/issues/{number}",
                "updated_at": issue["updated_at"],
                "labels": labels,
                "body": issue.get("body") or "",
            }
    return {
        "schema_version": "1.0.0",
        "repo": repo,
        "count": len(missions),
        "generated_at": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "missions": [missions[n] for n in sorted(missions, reverse=True)],
    }


def content(index):
    # GitHub also changes updated_at for comments. Publish the actual timestamps
    # with the next content change, but don't ask for a review just for a clock.
    return {
        **index,
        "generated_at": None,
        "missions": [dict(m, updated_at=None) for m in index["missions"]],
    }


def proposal_tip():
    """Return the exact commit we may replace, or an empty lease for a new branch."""
    remote = run("git", "ls-remote", "--heads", "origin", f"refs/heads/{BRANCH}")
    if not remote:
        return ""
    tip = remote.split()[0]
    run("git", "fetch", "-q", "--depth=2", "origin", tip)
    author = run("git", "log", "-1", "--format=%ae", tip)
    if author != BOT_EMAIL or run("git", "diff", "--name-only", tip + "^", tip) != str(INDEX):
        raise ValueError(f"Unexpected commit on {BRANCH}")
    return tip


def publish(repo, index):
    """Reconcile main, the pending proposal and the latest issues, in that order."""
    owner = repo.split("/")[0]
    pulls = f"repos/{repo}/pulls"
    matches = json.loads(gh("api", f"{pulls}?state=open&base=main&head={owner}:{BRANCH}"))
    pr = matches[0] if matches else None
    current = json.loads(INDEX.read_text(encoding="utf-8"))
    unchanged = content(index) == content(current)
    if unchanged and not pr:
        print("Main already has the current mission data")
        return

    tip = proposal_tip()
    if pr:
        if (pr["head"]["repo"]["full_name"] != repo or pr["user"]["login"] != "github-actions[bot]"
                or pr["head"]["sha"] != tip):
            raise ValueError("Unexpected index PR source or changed branch")
        if unchanged:
            # The issue change was reverted before its proposal was merged.
            gh("api", "-X", "PATCH", f"{pulls}/{pr['number']}", "-f", "state=closed")
            return

    # Leave an open proposal alone when only unrelated files changed on main.
    # A leftover branch with no open PR must be based on this exact main.
    pending = None
    if tip:
        suffix = f":{INDEX}" if pr else ""
        if run("git", "rev-parse", tip + "^" + suffix) == run("git", "rev-parse", "HEAD" + suffix):
            pending = json.loads(run("git", "show", f"{tip}:{INDEX}"))
    if pending is None or content(index) != content(pending):
        INDEX.write_text(json.dumps(index, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
        run("git", "-c", "user.name=github-actions[bot]", "-c", f"user.email={BOT_EMAIL}",
            "commit", "-m", TITLE, "--", str(INDEX))
        # Base one generated commit on clean main each time, including after a
        # squash merge. A concurrent update or deletion fails the exact lease.
        ref = f"refs/heads/{BRANCH}"
        run("git", "push", "-q", f"--force-with-lease={ref}:{tip}", "origin", f"HEAD:{ref}")

    # If PR creation previously failed, retry even if the branch already matches.
    if not pr:
        body = ("Generated from issues labelled `mission`. Please approve the workflow runs "
                "and review the index after the required checks pass.")
        print(gh("pr", "create", "--repo", repo, "--base", "main", "--head", BRANCH,
                 "--title", TITLE, "--body", body))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--publish", action="store_true")
    args = parser.parse_args()
    repository = os.environ["GITHUB_REPOSITORY"]
    pages = gh("api", "--paginate", "--slurp",
               f"repos/{repository}/issues?labels=mission&state=all&per_page=100")
    result = build(repository, json.loads(pages))
    if args.publish:
        publish(repository, result)
    else:
        print(json.dumps(result, indent=2, ensure_ascii=False))
