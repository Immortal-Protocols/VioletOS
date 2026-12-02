#!/usr/bin/env python3
"""Create two local trial repositories. No GitHub calls or publishing."""
import argparse
from pathlib import Path
import shutil
import subprocess

HERE = Path(__file__).resolve().parent
template = HERE.parents[1] / "agent-workspace/servers/rust-example"
p = argparse.ArgumentParser(description=__doc__)
p.add_argument("directory", type=Path)
args = p.parse_args()
for app, title in (("sketch-feed", "Sketch Feed"), ("scorekeeper", "Scorekeeper")):
    repo = args.directory / app
    repo.mkdir(parents=True, exist_ok=False)
    for dest, text in (("manifest.txt", "caps: net"), ("app.txt", title),
                       ("README.md", f"# {title}\n\nCopy server/ into servers/{app}/ in the trial workspace. "
                        f"Run ./build-server {app} ARCH and ./release with the granted channel. "
                        f"Copy the client files into python/{app}/ and run "
                        f"VIOLET_APP_BASE_URL=<release URL> ./build {app}.")):
        (repo / dest).write_text(text + "\n")
    shutil.copy2(HERE / app / "main.py", repo)
    shutil.copytree(template, repo / "server", ignore=shutil.ignore_patterns("target"))
    if (HERE / app / "app.rs").exists():
        shutil.copy2(HERE / app / "app.rs", repo / "server/src/app.rs")
    subprocess.run(["git", "init", "-q", "-b", "main"], cwd=repo, check=True)
    subprocess.run(["git", "add", "."], cwd=repo, check=True)
    subprocess.run(["git", "-c", "user.name=VioletOS trial", "-c", "user.email=trial@localhost",
                    "commit", "-qm", f"Create {title} trial"], cwd=repo, check=True)
