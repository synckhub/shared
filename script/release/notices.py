#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Print the licences of everything that the app of the repository in whose folder
this runs contains, with its command."""

import json
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path.cwd()
[DESCRIPTION] = ROOT.glob("apps/*/app.json")
ABOUT = json.loads(DESCRIPTION.read_text(encoding="utf-8"))
# As bundle-macos builds it.
IS_LOCAL = os.environ.get("APP_SHARED") == "local"
CODE = ["--config", Path(__file__).parents[2] / ".cargo/local.toml"] if IS_LOCAL else ["--locked"]
FILES = ("licen", "copying", "notice", "unlicense")


def shipped(target):
    """The packages linked into the app and its command, without ours, build tools or
    tests, and where the shared code is that it is built with."""
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", *CODE, "--format-version=1", f"--filter-platform={target}"], cwd=ROOT,
        stderr=subprocess.DEVNULL))
    packages = {package["id"]: package for package in metadata["packages"]}
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    programs = {ABOUT["package"], ABOUT.get("command", {}).get("package")}
    todo = [id for id in metadata["workspace_members"] if packages[id]["name"] in programs]
    seen = set()
    while todo:
        id = todo.pop()
        if id in seen:
            continue
        seen.add(id)
        todo += [dep["pkg"] for dep in nodes[id]["deps"]
                 if any(kind["kind"] is None for kind in dep["dep_kinds"])]
    [shell] = [Path(package["manifest_path"]) for package in packages.values() if package["name"] == "shell"]
    shared = shell.parents[2]
    ours = {id for id in seen if Path(packages[id]["manifest_path"]).parents[1] == shared / "crates"}
    ours.update(metadata["workspace_members"])
    return sorted((packages[id] for id in seen - ours), key=lambda package: package["name"]), shared


def texts(package, shared):
    """The licences in a package. In a repository of many packages they are also
    beside the fonts and data they are for, and at the top."""
    directory = Path(package["manifest_path"]).parent
    paths = [path for path in directory.iterdir() if path.name.lower().startswith(FILES)]
    if not (package["source"] or "").startswith("registry"):
        paths = [path for path in directory.rglob("*")
                 if any(word in path.name.lower() for word in (*FILES, "ofl")) and path.suffix not in (".rs", ".toml")]
        for parent in directory.parents:
            if parent in (ROOT, shared) or any(path.parent in (directory, *directory.parents) for path in paths):
                break
            paths += [path for path in parent.iterdir() if path.name.lower().startswith(FILES)]
            if (parent / ".git").exists():
                break
    return [path.read_text(encoding="utf-8", errors="replace").strip()
            for path in sorted(paths) if path.is_file()]


def main():
    host = next(line.removeprefix("host: ")
                for line in subprocess.check_output(["rustc", "-vV"], text=True).splitlines()
                if line.startswith("host: "))
    users = {}
    print("This app contains the following software and fonts, each under its own licence.\n")
    packages, shared = shipped(os.environ.get("CARGO_BUILD_TARGET", host))
    for package in packages:
        name = f"{package['name']} {package['version']}"
        print(f"{name}: {package['license'] or 'see its licence below'}")
        for text in texts(package, shared):
            users.setdefault(text, []).append(name)
    others = {name: DESCRIPTION.parent / path for name, path in ABOUT["licences"].items()}
    others["Fluent UI System Icons"] = shared / "vendor/fluentui-system-icons/LICENSE"
    for name, path in others.items():
        files = {name: path}
        if path.is_dir():
            files = {f"{name} ({file.name})": file for file in sorted(path.iterdir())
                     if file.suffix != ".ttf" and file.name != "README.md"}
        for name, file in files.items():
            users.setdefault(file.read_text(encoding="utf-8").strip(), []).append(name)
    for text, names in users.items():
        print(f"\n{'=' * 80}\n{', '.join(names)}\n{'=' * 80}\n\n{text}")


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    main()
