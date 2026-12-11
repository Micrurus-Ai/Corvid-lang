"""The launch check (docs/proposals/launch-check.md).

Run from the repository:

    python scripts/launch_check.py

It prints each gate with `ok` or `FAIL` and why, and exits non-zero if any
gate does not pass. A gate that cannot pass yet fails by name; none is
skipped quietly. `--skip-tests` leaves out the gates that run cargo,
and says so: a gate that did not run is not a pass.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]

LIST = "docs/launch/market-readiness.md"
SNIPPET_TEST = "crates/corvid-driver/tests/book_snippets_compile.rs"

# The pages a reader learns from: an example on any of them is a claim
# that it works. Design history (proposals, the dev-log, learnings,
# internals, archives) is not held to this.
READER_PAGES = ["README.md", "docs/book", "docs/guides", "docs/recipes", "docs/reference", "docs/migration"]

# A block that claims to compile: a whole program (`corvid`, `corvid
# interp`), or an excerpt compiled after its page's hidden context
# (`corvid in NAME`). A `corvid-fragment` makes no such claim.
COMPILED_FENCE = re.compile(r"^```corvid( interp| in \S+)?\s*$")


@dataclass
class Gate:
    name: str
    passed: bool
    detail: str = ""


def open_wrong_results(list_text: str) -> list[str]:
    """The open items under the list's "Wrong results" heading."""
    section: list[str] = []
    inside = False
    for line in list_text.splitlines():
        if line.startswith("#"):
            inside = line.lstrip("#").strip().lower().startswith("wrong results")
            continue
        if inside and line.startswith("- [ ]"):
            section.append(line[5:].strip()[:80])
    return section


def has_wrong_results_heading(list_text: str) -> bool:
    return any(line.startswith("#") and line.lstrip("#").strip().lower().startswith("wrong results") for line in list_text.splitlines())


def guarded_pages(test_source: str) -> set[str]:
    """The pages the snippet test compiles, from its `GUARDED_CHAPTERS`."""
    start = test_source.index("const GUARDED_CHAPTERS")
    end = test_source.index("];", start)
    return set(re.findall(r'"([^"]+\.md)"', test_source[start:end]))


def pages_with_examples(root: Path) -> dict[str, int]:
    """Each reader page under `root` with whole-program examples, and how many."""
    found: dict[str, int] = {}
    for entry in READER_PAGES:
        path = root / entry
        pages = [path] if path.is_file() else sorted(path.rglob("*.md")) if path.is_dir() else []
        for page in pages:
            count = sum(1 for line in page.read_text(encoding="utf-8").splitlines() if COMPILED_FENCE.match(line))
            if count:
                found[page.relative_to(root).as_posix()] = count
    return found


def gate_wrong_results(root: Path) -> Gate:
    name = 'no open item under "Wrong results"'
    text = (root / LIST).read_text(encoding="utf-8")
    if not has_wrong_results_heading(text):
        return Gate(name, False, f'{LIST} has no "Wrong results" heading, so nothing was checked')
    still_open = open_wrong_results(text)
    if still_open:
        return Gate(name, False, f"{len(still_open)} open: " + "; ".join(still_open))
    return Gate(name, True)


def gate_pages_in_the_test(root: Path) -> Gate:
    name = "every page with examples is in the test that compiles them"
    guarded = guarded_pages((root / SNIPPET_TEST).read_text(encoding="utf-8"))
    outside = {page: count for page, count in pages_with_examples(root).items() if page not in guarded}
    if outside:
        examples = sum(outside.values())
        listed = ", ".join(f"{page} ({count})" for page, count in sorted(outside.items()))
        return Gate(name, False, f"{len(outside)} pages with {examples} examples are outside {SNIPPET_TEST}: {listed}")
    return Gate(name, True, f"{len(guarded)} pages are compiled")


def gate_cargo_test(name: str, arguments: list[str], skip: bool) -> Gate:
    if skip:
        return Gate(name, False, "not run (--skip-tests); a gate that did not run is not a pass")
    ran = subprocess.run(["cargo", "test", "--locked", *arguments], cwd=REPO, capture_output=True, text=True)
    if ran.returncode != 0:
        tail = "\n".join((ran.stdout + ran.stderr).strip().splitlines()[-12:])
        return Gate(name, False, "cargo test " + " ".join(arguments) + " failed:\n" + tail)
    return Gate(name, True)


def not_built(name: str, why: str) -> Gate:
    return Gate(name, False, why)


def run(root: Path, skip_tests: bool) -> list[Gate]:
    return [
        gate_wrong_results(root),
        gate_pages_in_the_test(root),
        gate_cargo_test("every example in the checked pages compiles", ["-p", "corvid-driver", "--test", "book_snippets_compile"], skip_tests),
        gate_cargo_test("every tour topic plays to the end", ["-p", "corvid-cli", "--test", "tour_plays"], skip_tests),
        # Two claims on the front page. The lead example is run with the
        # README's own commands and its replies compared with the ones the
        # README prints, a stand-in answering for the model the README says
        # it needs. The one-minute start (`corvid new`, `corvid run`) is
        # run with every provider key removed.
        gate_cargo_test(
            "the README's example runs as written, and a new project runs with no key",
            ["-p", "corvid-cli", "--test", "readme_example_runs", "--test", "first_run_offline"],
            skip_tests,
        ),
        not_built(
            "every claim on the front page has evidence",
            "docs/meta/launch-claim-audit.md was written for the old front page; this gate is not built yet (launch check, slice 4)",
        ),
        not_built("the playground loads its examples", "the playground is not built (market readiness, item 48)"),
    ]


def report(gates: list[Gate]) -> str:
    lines = []
    for gate in gates:
        lines.append(f"  {'ok  ' if gate.passed else 'FAIL'}  {gate.name}")
        for line in gate.detail.splitlines():
            lines.append(f"        {line}")
    failed = sum(1 for gate in gates if not gate.passed)
    lines.append("")
    lines.append("every gate passes" if failed == 0 else f"{failed} of {len(gates)} gates do not pass")
    return "\n".join(lines)


def main(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(description="The launch check: is everything we say true, and does everything we show work?")
    parser.add_argument("--skip-tests", action="store_true", help="do not run the gates that run cargo; they are then reported as not passing")
    options = parser.parse_args(arguments)
    gates = run(REPO, options.skip_tests)
    print(report(gates))
    return 0 if all(gate.passed for gate in gates) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
