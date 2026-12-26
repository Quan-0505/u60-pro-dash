#!/usr/bin/env python3
"""Fetch and check out pinned appdpi/appdpi upstream source."""
import argparse
import json
import pathlib
import subprocess
import sys


def run(cmd, cwd=None):
    print("+", " ".join(cmd), flush=True)
    subprocess.run(cmd, cwd=cwd, check=True)


def main():
    root = pathlib.Path(__file__).resolve().parents[1]
    meta = json.loads((root / "source/upstream.json").read_text(encoding="utf-8"))

    ap = argparse.ArgumentParser(description="Prepare pinned appdpi upstream source.")
    ap.add_argument("dest", help="Clean destination directory for the cloned source tree")
    ap.add_argument("--repo", default=meta["repository"], help="Upstream Git URL")
    ap.add_argument("--rev", default=meta["revision"], help="Git commit, tag, or branch")
    args = ap.parse_args()

    dest = pathlib.Path(args.dest).resolve()
    if dest.exists():
        print(f"ERROR: destination already exists: {dest}", file=sys.stderr)
        sys.exit(1)
    dest.parent.mkdir(parents=True, exist_ok=True)

    run(["git", "init", str(dest)])
    run(["git", "remote", "add", "origin", args.repo], cwd=dest)
    run(["git", "fetch", "--depth", "1", "origin", args.rev], cwd=dest)
    run(["git", "checkout", "--detach", "FETCH_HEAD"], cwd=dest)

    head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=dest, text=True).strip()
    print(f"PREPARED appdpi source at {dest} ({head})")


if __name__ == "__main__":
    main()
