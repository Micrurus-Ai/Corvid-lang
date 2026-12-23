#!/usr/bin/env python3
"""Split one crate's tests across several CI runners, by test target.

    python3 scripts/test_shard.py corvid-cli 2 4    # the cargo arguments for shard 2 of 4
    python3 scripts/test_shard.py corvid-cli --check 4

Prints the `cargo test` arguments that run shard K of N: `--test <name>`
for each integration test target in it, and the unit tests (`--bins`, and
`--lib` for a crate that has a library) in shard 0, so they run once. The targets are read from `cargo metadata`, so
every target is in exactly one shard, a new one included, with nothing to
list by hand. `--check N` says so, and fails if it is not.

A target whose source builds a server or a native program takes minutes on
a Windows runner where most take seconds, so those are dealt out first, one
to each shard in turn, and the rest after them. (Readiness item 292: the
whole suite outgrew one runner's time limit.)
"""

import json
import subprocess
import sys
from pathlib import Path

# Words in a test's source that mean it builds a program, which is where
# the time goes.
HEAVY = ("built_server(", "serve_support::built", '"build"', "corvid build")


def package_targets(package):
    """Every target `cargo metadata` lists for `package`."""
    metadata = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"],
            check=True,
            capture_output=True,
            text=True,
        ).stdout
    )
    [found] = [p for p in metadata["packages"] if p["name"] == package]
    return found["targets"]


def targets(package):
    """Each integration test target of `package`, with whether it is heavy."""
    tests = [t for t in package_targets(package) if t["kind"] == ["test"]]
    heavy = lambda t: any(word in Path(t["src_path"]).read_text(encoding="utf-8") for word in HEAVY)
    return [(t["name"], heavy(t)) for t in tests]


def shards(listed, count):
    """The targets in each of `count` shards: heavy ones dealt first."""
    ordered = sorted(listed, key=lambda target: (not target[1], target[0]))
    dealt = [[] for _ in range(count)]
    for index, (name, _) in enumerate(ordered):
        dealt[index % count].append(name)
    return dealt


def main(argv):
    if len(argv) == 3 and argv[1] == "--check":
        listed = targets(argv[0])
        dealt = shards(listed, int(argv[2]))
        placed = [name for shard in dealt for name in shard]
        names = sorted(name for name, _ in listed)
        if sorted(placed) != names or len(placed) != len(set(placed)):
            sys.exit(f"the shards do not hold each of the {len(names)} targets once")
        heavy = sum(1 for _, is_heavy in listed if is_heavy)
        print(f"{len(names)} targets, {heavy} of them building a program, in {len(dealt)} shards of {[len(s) for s in dealt]}")
        return
    if len(argv) != 3:
        sys.exit(__doc__)
    package, shard, count = argv[0], int(argv[1]), int(argv[2])
    if not 0 <= shard < count:
        sys.exit(f"shard {shard} is not one of 0 to {count - 1}")
    chosen = shards(targets(package), count)[shard]
    unit = []
    if shard == 0:
        kinds = {kind for target in package_targets(package) for kind in target["kind"]}
        unit = ["--bins"] + (["--lib"] if kinds & {"lib", "rlib", "proc-macro"} else [])
    arguments = unit + [part for name in chosen for part in ("--test", name)]
    print(" ".join(arguments))


if __name__ == "__main__":
    main(sys.argv[1:])
