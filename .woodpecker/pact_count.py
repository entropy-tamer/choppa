#!/usr/bin/env python3
"""Count the crates.io edges of a mirror, for the Sly Pact ratchet.

The pact says: a dependency is served from git.sly.so, never from crates.io.
The ratchet that enforces it has to answer one question -- "how many crates.io
edges are there?" -- and it has to answer it the *same way* every time, or
the baseline it compares against is meaningless.

Two measures exist, and they are not interchangeable:

  lock       the crates.io packages in a committed Cargo.lock. This is the
             evidence of what actually gets compiled, including the
             transitive ones. It only works if the lock is committed.

  manifest  the crates.io dependency *declarations* in the manifests. It is
             coarser -- it cannot see a transitive leak -- but it is
             available for every mirror, it does not move when an unrelated
             dependency is bumped, and it is the measure the repoint work
             actually moves.

A mirror that has a committed lock is measured by the lock; one that has not
is measured by the manifests. Which measure a repo uses is recorded in its
CI config, so the number never silently changes shape.

Usage:
    pact-count.py [--root DIR] [--measure auto|lock|manifest] [--json]
    pact-count.py --root DIR --measure lock --quiet

Exit codes:
    0 = a count was produced
    1 = the requested measure is not available
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

LOCK_SOURCE = re.compile(r'^source\s*=\s*"registry\+', re.M)

# A dependency served from the den names it; one served from crates.io does
# not. That is the whole distinction.
GIT_REF = re.compile(r'git\s*=\s*"https?://git\.sly\.so/kade/')
PATH_REF = re.compile(r'path\s*=')
SECTION = re.compile(r'^\s*\[([^\]]+)\]\s*$')
TABLE_HEADER = re.compile(
    r'^\s*\[(?:target\..*\.)?(?:build-|dev-)?dependencies\.([A-Za-z0-9_-]+)\]\s*$'
)
INLINE = re.compile(r'^\s*([A-Za-z0-9_-]+)\s*=\s*(.*)$')
VERSION_STRING = re.compile(r'^\s*version\s*=\s*"([^"]+)"')

# Directories that hold manifests nobody publishes.
EXCLUDED_PARTS = (
    "fixtures",
    "testdata",
    "testutil",
    "tests",
    "tools",
    "examples",
    "benches",
    "benchmarks",
    "fuzz",
    ".cargo",
    "target",
)


def is_dependency_section(section: str) -> bool:
    """Is this header a dependency section (plain or target-gated)?"""
    if section in ("dependencies", "build-dependencies", "dev-dependencies"):
        return True
    return section.endswith(".dependencies")


def count_lock(root: Path) -> int | None:
    lock = root / "Cargo.lock"
    if not lock.is_file():
        return None
    return len(LOCK_SOURCE.findall(lock.read_text(errors="replace")))


def count_manifests(root: Path) -> int:
    """How many crates.io dependency declarations the manifests make."""
    total = 0
    for path in sorted(root.rglob("Cargo.toml")):
        if any(part in EXCLUDED_PARTS for part in path.relative_to(root).parts[:-1]):
            continue
        total += count_manifest(path.read_text(errors="replace"))
    return total


def count_manifest(text: str) -> int:
    count = 0
    section = ""
    pending_table = False
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        header = SECTION.match(raw)
        if header:
            section = header.group(1)
            pending_table = False
            continue
        if not is_dependency_section(section):
            continue
        if GIT_REF.search(line) or PATH_REF.search(line):
            continue
        table = TABLE_HEADER.match(raw)
        if table:
            pending_table = True
            continue
        if pending_table:
            if VERSION_STRING.match(raw):
                count += 1
                pending_table = False
            continue
        inline = INLINE.match(raw)
        if inline and re.match(r'^\s*"?[0-9]', inline.group(2)):
            count += 1
    return count


def measure_of(root: Path) -> str:
    """Which measure this tree is measured by."""
    return "lock" if (root / "Cargo.lock").is_file() else "manifest"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--root", default=".", help="the tree to measure")
    ap.add_argument("--measure", choices=("auto", "lock", "manifest"), default="auto")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--quiet", action="store_true", help="print the number only")
    args = ap.parse_args()

    root = Path(args.root).resolve()
    measure = args.measure
    if measure == "auto":
        measure = measure_of(root)

    if measure == "lock":
        count = count_lock(root)
        if count is None:
            print(f"no Cargo.lock under {root}", file=sys.stderr)
            return 1
    else:
        count = count_manifests(root)

    if args.quiet:
        print(count)
    elif args.json:
        print(json.dumps({"measure": measure, "count": count, "root": str(root)}))
    else:
        print(f"{measure}: {count}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
