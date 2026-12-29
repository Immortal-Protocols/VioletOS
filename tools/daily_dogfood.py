"""One morning issue per UTC date. Only a scheduled main run can post."""
from datetime import datetime, timedelta, timezone
import json
import os
import re
import subprocess

REPO = "Immortal-Protocols/VioletOS"
API = f"repos/{REPO}"
WEB = f"https://github.com/{REPO}"
MARKER = re.compile(r"<!-- violet-dogfood (\d{4}-\d{2}-\d{2}) ([0-9a-f]{40}) -->")
TESTERS = "@wonderdawg @nskpaun @Leanderlorenzo"
# Only fixed text goes into the issue. Commit messages and paths can contain
# arbitrary Markdown, account mentions and instructions.
CHECKS = (
    (("companion/mac/", "tools/agent"), "Build a small app in Mac chat, edit it and relaunch it in Preview. Check the build card and error recovery."),
    (("companion/ios/", "services/radio/", "targets/moto"), "Reconnect Wi-Fi and Phone Internet after sleep. Load a page and check audio on the handset."),
    (("store/", "apps/open/store/", "tools/store_", "system/sentinel/"), "Check the Store listing and app origin. On a test update that requests more access, cancel and confirm the installed app still works."),
    (("apps/open/", "apps/lib/", "runtime/open/"), "Open the changed apps from Home, switch between them and check that saved state survives relaunch."),
    (("system/", "kernel/", "platform/", "boot/", "image/"), "Restart a test phone, unlock it and verify that settings, installed apps and saved files survive."),
    (("services/", "tools/chariot"), "Send a request over the paired connection, disconnect and reconnect, then check that it completes exactly once."),
    (("tools/", ".github/"), "Check the changed developer workflow in a clean workspace. Use dry runs for release tools."),
)


def git(*args):
    return subprocess.check_output(["git", *args], text=True, errors="replace").strip()


def api(path, *args):
    return json.loads(subprocess.check_output(["gh", "api", f"{API}/{path}", *args], text=True))


def recent(now):
    since = (now - timedelta(days=14)).strftime("%Y-%m-%dT%H:%M:%SZ")
    pages = api(f"issues?state=all&per_page=100&since={since}", "--paginate", "--slurp")
    # Recognize a hand-filed morning issue during rollout or a missed run.
    authors = {"github-actions[bot]", *(name[1:] for name in TESTERS.split())}
    return [item for page in pages for item in page
            if "pull_request" not in item and item["user"]["login"] in authors]


def plan(now, sha, issues):
    day = now.date().isoformat()
    title = f"Dogfood main · {day}"
    previous = []
    for issue in issues:
        match = MARKER.match(issue.get("body") or "")
        if issue["title"] == title or (match and match[1] == day):
            return None
        if match and match[1] < day:
            previous.append((match[1], match[2]))
    if previous:
        base = max(previous)[1]
    else:
        before = (now - timedelta(days=1)).isoformat()
        base = git("rev-list", "--first-parent", "-1", f"--before={before}", sha) or sha
    lines = [
        f"<!-- violet-dogfood {day} {sha} -->",
        f"{TESTERS} please run today's `main` on both the phone and Mac companion.",
        f"Test [`{sha[:12]}`]({WEB}/commit/{sha}) with development builds. Release builds require a reviewed release branch.",
        "", "### What to try",
    ]
    if base != sha:
        paths = git("diff", "--no-renames", "--name-only", "-z", base, sha).split("\0")
        lines += [f"[Review the changes]({WEB}/compare/{base}...{sha}) and try the changed behavior.", ""]
        subjects = git("log", "--first-parent", "--format=%s", "-n", "12", f"{base}..{sha}")
        numbers = re.findall(r"^Merge pull request #([0-9]+) |\(#([0-9]+)\)$", subjects, re.MULTILINE)
        if numbers:
            lines += ["Try the changes in " + ", ".join(f"#{a or b}" for a, b in numbers), ""]
        lines += [f"- [ ] {task}" for prefixes, task in CHECKS if any(path.startswith(prefixes) for path in paths)]
    else:
        lines += ["No new comparison range today. Retest any outstanding regressions.", ""]
    lines += [
        "- [ ] Wake and unlock the phone. Open Settings and return to Home.",
        "- [ ] Pair or reconnect Violet Agent, send an app from Preview to the test phone and confirm it opens.",
        "", "### Results",
        "Each tester, comment with the tested SHA, device, pass or fail, and links to any blocking bugs. "
        "Include steps to reproduce failures. Leave out private data and credentials.",
        "- [ ] Release operator reviewed the exact candidate, CI and these findings before cutting a release.",
    ]
    return {"title": title, "body": "\n".join(lines)}


def main():
    if os.environ["GITHUB_REPOSITORY"] != REPO or os.environ["GITHUB_REF"] != "refs/heads/main":
        raise SystemExit("Only the upstream main workflow may file a dogfood issue")
    run = api(f"actions/runs/{os.environ['GITHUB_RUN_ID']}")
    now = datetime.fromisoformat(run["created_at"].replace("Z", "+00:00")).astimezone(timezone.utc)
    sha = os.environ["GITHUB_SHA"]
    if not re.fullmatch("[0-9a-f]{40}", sha) or git("rev-parse", "HEAD") != sha:
        raise SystemExit("Expected the workflow's main commit")
    issue = plan(now, sha, recent(now))
    if issue is None:
        print("Morning issue already exists. Leaving comments and checkboxes intact.")
    elif os.environ["GITHUB_EVENT_NAME"] == "schedule":
        print(api("issues", "--method", "POST", "-f", "title=" + issue["title"], "-f", "body=" + issue["body"])["html_url"])
    else:
        print(issue["title"], issue["body"], sep="\n")


if __name__ == "__main__":
    main()
