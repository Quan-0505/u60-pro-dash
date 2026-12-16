#!/usr/bin/env python3
"""Assemble the opt-in split services in a new directory, entirely offline."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent


def read(path):
    data = path.read_bytes()
    try:
        data.decode("utf-8")
    except UnicodeDecodeError:
        return data
    return data.replace(b"\r\n", b"\n")


def write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("xb") as output:
        output.write(data)


def sources(base):
    for item in sorted(base.rglob("*")):
        if item.is_symlink():
            raise ValueError(f"Unexpected symlink in sources: {item}")
        if item.is_file() and "target" not in item.relative_to(base).parts:
            yield item


def portal(out):
    """Use the same period comparison implementation on desktop and web."""
    def asset(name):
        path = HERE / name
        if path.resolve() != path or HERE not in path.parents:
            raise ValueError(f"Unexpected UI source: {name}")
        return read(path)

    def insert(text, marker, value):
        if text.count(marker) != 1:
            raise ValueError(f"Expected exactly one {marker.decode()} placeholder")
        return text.replace(marker, value)

    js = insert(asset("portal/overview.js"), b"    /* @u60-compare */\n",
                asset("console/ui/compare.js"))
    css = asset("portal/overview.css") + b"\n" + asset("console/ui/compare.css")
    for name, marker, content in (
        ("dashboard.js", b"  /* @u60-overview */\n", js + b"\n\n"),
        ("dashboard.css", b"/* @u60-overview */\n", b"\n\n" + css),
        ("index.html", b"    <!-- @u60-overview -->\n", asset("portal/overview.html") + b"\n"),
    ):
        target = out / "zte-agent" / "ui" / name
        target.write_bytes(insert(read(target), marker, content))


def assemble(out, lab):
    # Only these tracked inputs are eligible. Ignore any cached Vite, npm,
    # Cargo or device files in the caller's working directory.
    count = 0
    for line in (HERE / "base.sha256").read_text(encoding="utf-8").splitlines():
        digest, key = line.split("  ", 1)
        path = ROOT / key
        if path.resolve() != path or ROOT not in path.parents:
            raise ValueError(f"Unexpected base path: {key}")
        data = read(path)
        if hashlib.sha256(data).hexdigest() != digest:
            raise ValueError(f"Base file changed: {key}. Check out the matching revision.")
        write(out / key, data)
        count += 1

    # The exact preimage is pinned above. Only changed lines are distributed.
    git_env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    git_env["GIT_CEILING_DIRECTORIES"] = str(out.parent)
    for part in ("core", "screen", "console"):
        patch = read(HERE / "patches" / (part + ".patch"))
        subprocess.run(["git", "apply", "--no-index", "--unidiff-zero", "--whitespace=error", "-"],
                       input=patch, check=True, cwd=out, env=git_env)
    portal(out)
    for path in sources(HERE / "overlay"):
        if path.suffix not in {".rs", ".js", ".html", ".css", ".txt"}:
            raise ValueError(f"Unexpected overlay input: {path}")
        write(out / path.relative_to(HERE / "overlay"), read(path))
    for path in sources(HERE / "observer"):
        if path.suffix in {".rs", ".toml", ".lock"}:
            write(out / path.relative_to(HERE), read(path))
    for folder, model in (("u60-screen", "view.rs"), ("zte-agent", "m5_view.rs")):
        src = out / folder / "src"
        write(src / model, read(out / "observer/view.rs"))
        write(src / "review.rs", read(out / "observer/review.rs"))
    write(out / "zte-agent/src/credential.rs", read(out / "u60-screen/src/credential.rs"))

    # Reuse the checked-in generator. Its input validation covers all five locales.
    catalog = out / "locales/screen.json"
    screen = json.loads(read(catalog))
    overrides = json.loads(read(HERE / "locales/screen.json"))
    if screen.keys() & overrides.keys():
        raise ValueError("Screen translation already present in the base catalog")
    screen.update(overrides)
    catalog.write_bytes((json.dumps(screen, ensure_ascii=False, indent=2) + "\n").encode("utf-8"))
    subprocess.run([sys.executable, "-I", "-B", "-X", "utf8", "scripts/i18n/build.py"],
                   cwd=out, check=True)

    if lab:
        for target, fixture in (
            ("u60-screen/src/app.rs", "screen/screen-fixture.rs"),
            ("u60-screen/src/app.rs", "screen/theme-fixture.rs"),
            ("u60-screen/src/agent/mod.rs", "screen/agent-fixture.rs"),
            ("observer/mirror/src/archive.rs", "rolling.rs"),
        ):
            with (out / target).open("ab") as f:
                f.write(b"\n" + read(HERE / "tests" / fixture))
    return count


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="new directory outside this checkout")
    parser.add_argument("--lab", action="store_true", help="include isolated Linux-only fixtures")
    args = parser.parse_args()
    path = args.output.resolve()
    if path == ROOT or ROOT in path.parents or path.exists() or args.output.is_symlink():
        parser.error("choose a new output directory outside this checkout")
    if not path.parent.is_dir():
        parser.error("create the output parent first")
    with tempfile.TemporaryDirectory(prefix=".u60-", dir=path.parent) as temp:
        staging = Path(temp) / "source"
        n = assemble(staging, args.lab)
        if path.exists():
            raise FileExistsError(path)
        staging.rename(path)
    print(f"Verified {n} base files. Split sources ready at {path}")


if __name__ == "__main__":
    main()
