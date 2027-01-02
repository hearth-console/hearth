#!/usr/bin/env python3
"""What a check reads from the repository: prints its digest, or removes the rest.

The files of a check are those of its crates and of all that these depend on here, every
manifest of Cargo, and those that match a pattern. With no crate, they are all the files but
those that match the pattern of the unrelated ones.
"""

import argparse
import hashlib
import re
import subprocess
import tomllib
from collections.abc import Iterator
from pathlib import Path, PurePosixPath


def tracked() -> dict[str, str]:
    """The path of each tracked file, with its mode and the digest of its content."""
    listing = subprocess.run(
        ["git", "ls-files", "--stage", "-z"], check=True, capture_output=True, text=True
    ).stdout
    entries = (entry.split("\t", 1) for entry in listing.split("\0") if entry)
    return {path: content for content, path in entries}


def tables_of_dependencies(manifest: dict, tested: bool) -> Iterator[dict]:
    kinds = ["dependencies", "build-dependencies"] + ["dev-dependencies"] * tested
    for table in (manifest, *manifest.get("target", {}).values()):
        for kind in kinds:
            yield table.get(kind, {})


def crates_with_dependencies(names: list[str], files: dict[str, str]) -> set[str]:
    """The directories of these crates of the workspace, and of those their tests are built with."""
    manifests = {
        str(PurePosixPath(path).parent): tomllib.loads(Path(path).read_text())
        for path in files
        if PurePosixPath(path).name == "Cargo.toml"
    }
    shared = manifests["."]["workspace"]["dependencies"]
    directories = {
        manifest["package"]["name"]: directory
        for directory, manifest in manifests.items()
        if "package" in manifest
    }
    found: set[str] = set()
    tested = {directories[name] for name in names}
    left = list(tested)
    while left:
        directory = left.pop()
        if directory in found:
            continue
        found.add(directory)
        for table in tables_of_dependencies(manifests[directory], directory in tested):
            for key, dependency in table.items():
                if not isinstance(dependency, dict):
                    continue
                if dependency.get("workspace"):
                    dependency = shared[key]
                if isinstance(dependency, dict) and "path" in dependency:
                    left.append(directories[dependency.get("package", key)])
    return found


def read_by_check(args: argparse.Namespace, files: dict[str, str]) -> set[str]:
    if not args.crates:
        unrelated = re.compile(args.unrelated)
        return {path for path in files if not unrelated.search(path)}
    directories = crates_with_dependencies(args.crates, files)
    patterns = [re.compile(pattern) for pattern in args.files.split()]
    return {
        path
        for path in files
        if not directories.isdisjoint(map(str, PurePosixPath(path).parents))
        or PurePosixPath(path).name == "Cargo.toml"
        or any(pattern.search(path) for pattern in patterns)
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["digest", "remove-others"])
    parser.add_argument("--crates", type=str.split, default=[])
    parser.add_argument("--files", default="", help="regular expressions, one per line")
    parser.add_argument("--unrelated", default="^$", help="a regular expression")
    args = parser.parse_args()

    files = tracked()
    read = read_by_check(args, files)
    if args.action == "digest":
        lines = "".join(f"{files[path]}\t{path}\n" for path in sorted(read))
        print(hashlib.sha256(lines.encode()).hexdigest())
        return
    for path in files.keys() - read:
        # Cargo looks for the targets of every crate of the workspace, built or not.
        if not path.endswith(".rs"):
            Path(path).unlink()


if __name__ == "__main__":
    main()
