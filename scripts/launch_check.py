"""The launch check (docs/proposals/launch-check.md).

Run from the repository:

    python scripts/launch_check.py

It prints each gate with `ok` or `FAIL` and why, and exits non-zero if any
gate does not pass. A gate that cannot pass yet fails by name; none is
skipped quietly. `--skip-tests` leaves out the gates that run tests or build the playground,
and says so: a gate that did not run is not a pass.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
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
    # Not held for this release, by a decision recorded in `detail`. It
    # does not stop the release and is never shown as passing.
    waived: bool = False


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


# A known limit is a wrong result the owner has agreed to ship with,
# because it is said where a reader meets it. Its line on the list names
# that page and quotes the words that say it.
KNOWN_LIMITS_HEADING = "known limits at launch"
STATED_IN = re.compile(r'Stated in `([^`]+)`: "([^"]+)"')


def known_limits(list_text: str) -> list[str]:
    """The open items under the list's "Known limits at launch" heading."""
    section: list[str] = []
    inside = False
    for line in list_text.splitlines():
        if line.startswith("#"):
            inside = line.lstrip("#").strip().lower().startswith(KNOWN_LIMITS_HEADING)
            continue
        if inside and line.startswith("- [ ]"):
            section.append(line[5:].strip())
    return section


def gate_known_limits(root: Path) -> Gate:
    name = "every known limit at launch is stated on the page its line names"
    limits = known_limits((root / LIST).read_text(encoding="utf-8"))
    if not limits:
        return Gate(name, True, "the list names no known limit")
    problems = []
    for limit in limits:
        said = STATED_IN.findall(limit)
        if not said:
            problems.append(f'{limit[:80]}: its line has no `Stated in `page`: "words"`')
            continue
        for page, words in said:
            path = root / page
            if not path.is_file():
                problems.append(f"{limit[:80]}: {page} does not exist")
            elif words not in path.read_text(encoding="utf-8"):
                problems.append(f'{limit[:80]}: {page} does not say "{words}"')
    if problems:
        return Gate(name, False, f"{len(problems)} of {len(limits)} limits:\n" + "\n".join(problems))
    return Gate(name, True, f"{len(limits)} limits, each said on its page")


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
    ran = subprocess.run(["cargo", "test", "--locked", *arguments], cwd=REPO, capture_output=True, encoding="utf-8", errors="replace")
    if ran.returncode != 0:
        tail = "\n".join((ran.stdout + ran.stderr).strip().splitlines()[-12:])
        return Gate(name, False, "cargo test " + " ".join(arguments) + " failed:\n" + tail)
    return Gate(name, True)


CLAIMS = "docs/launch/front-page-claims.md"
WHY_HEADING = "## What you get"
TABLE_HEADING = "## The same feature, two ways"

# Where one sentence ends and the next begins: after a full stop, before a
# capital, a quotation mark or a code span.
SENTENCE_BREAK = re.compile(r'(?<=[.!?])\s+(?=[A-Z"`])')


def section(text: str, heading: str) -> list[str]:
    """The lines under `heading`, up to the next heading of the same level."""
    lines = text.splitlines()
    if heading not in lines:
        return []
    start = lines.index(heading) + 1
    level = heading.split(" ")[0]
    end = next((at for at in range(start, len(lines)) if lines[at].startswith(level + " ")), len(lines))
    return lines[start:end]


def table_rows(lines: list[str]) -> list[list[str]]:
    """The cells of each row of a Markdown table, without its header. A
    `\\|` is a pipe inside a cell, not the edge of one."""
    rows = [[cell.strip() for cell in re.split(r"(?<!\\)\|", line.strip().strip("|"))] for line in lines if line.strip().startswith("|")]
    return [row for row in rows[1:] if not all(set(cell) <= set("-: ") for cell in row)]


def front_page_claims(readme: str) -> list[str]:
    """What the front page claims: each sentence under "What you get"
    after its paragraph's bold lead, and each row of the
    comparison table as `Label: what Corvid does`."""
    claims: list[str] = []
    for line in section(readme, WHY_HEADING):
        lead = re.match(r"\*\*[^*]+\*\*\s+", line)
        if lead:
            claims.extend(sentence.strip() for sentence in SENTENCE_BREAK.split(line[lead.end() :].strip()) if sentence.strip())
    for row in table_rows(section(readme, TABLE_HEADING)):
        if len(row) >= 3:
            claims.append(f"{row[0]}: {row[-1]}")
    return claims


def claim_inventory(text: str) -> dict[str, str]:
    """Each claim in the inventory and what is offered as its evidence."""
    return {row[0]: row[1] for row in table_rows(text.splitlines()) if len(row) == 2}


def evidence_problem(root: Path, evidence: str) -> str | None:
    """Why `evidence` does not stand, or None. Evidence is one or more
    tests, `path::test_name` separated by `;`, each of which must exist.
    A sentence that states no fact is marked `rhetoric:` with the claims
    it rests on."""
    if evidence.startswith("rhetoric:"):
        return None if evidence[len("rhetoric:") :].strip() else "marked rhetoric with no reason"
    tests = [entry.strip().strip("`") for entry in evidence.split(";") if entry.strip()]
    if not tests:
        return "no evidence"
    for entry in tests:
        path, _, name = entry.partition("::")
        if not name:
            return f"`{entry}` does not name a test (`path::test_name`)"
        if not (root / path).is_file():
            return f"`{path}` does not exist"
        if not re.search(rf"\bfn\s+{re.escape(name)}\b", (root / path).read_text(encoding="utf-8")):
            return f"`{path}` has no test `{name}`"
    return None


def gate_front_page_claims(root: Path) -> Gate:
    name = "every claim on the front page has evidence"
    claims = front_page_claims((root / "README.md").read_text(encoding="utf-8"))
    if not claims:
        return Gate(name, False, f'README.md has no claims under "{WHY_HEADING[3:]}" or "{TABLE_HEADING[3:]}", so nothing was checked')
    inventory_path = root / CLAIMS
    inventory = claim_inventory(inventory_path.read_text(encoding="utf-8")) if inventory_path.is_file() else {}
    problems = []
    for claim in claims:
        if claim not in inventory:
            problems.append(f"no row in {CLAIMS} for: {claim}")
        else:
            problem = evidence_problem(root, inventory[claim])
            if problem:
                problems.append(f"{problem}, for: {claim}")
    problems.extend(f"{CLAIMS} has a row the README no longer says: {claim}" for claim in inventory if claim not in claims)
    if problems:
        return Gate(name, False, f"{len(problems)} of {len(claims)} claims:\n" + "\n".join(problems))
    rhetoric = sum(1 for claim in claims if inventory[claim].startswith("rhetoric:"))
    return Gate(name, True, f"{len(claims) - rhetoric} claims name tests that exist; marked as rhetoric: {rhetoric}")


WORKS_TODAY = "docs/reference/what-works-today.md"
# What a row of that page may say an area is today.
STANDINGS = ("Works", "Preview", "Not yet")


def gate_what_works_today(root: Path) -> Gate:
    """Each row of the page that says what works names its standing and
    a test that exists. A row for something not built has no test to
    name, so it says `not built:` and where that was decided."""
    name = "every line of what works today has evidence"
    page = root / WORKS_TODAY
    if not page.is_file():
        return Gate(name, False, f"{WORKS_TODAY} does not exist, so nothing was checked")
    rows = [row for row in table_rows(page.read_text(encoding="utf-8").splitlines()) if len(row) == 4]
    if not rows:
        return Gate(name, False, f"{WORKS_TODAY} has no table of four columns, so nothing was checked")
    problems = []
    for area, today, _, evidence in rows:
        if not today.startswith(STANDINGS):
            problems.append(f"`{today}` does not start with one of {', '.join(STANDINGS)}, for: {area}")
        if evidence.startswith("not built:"):
            if not today.startswith("Not yet"):
                problems.append(f"marked not built but its standing is `{today}`, for: {area}")
            elif not evidence[len("not built:") :].strip():
                problems.append(f"marked not built with no word on where that was decided, for: {area}")
            continue
        problem = "marked rhetoric, which a line about what works cannot be" if evidence.startswith("rhetoric:") else evidence_problem(root, evidence)
        if problem:
            problems.append(f"{problem}, for: {area}")
    if problems:
        return Gate(name, False, f"{len(problems)} problems in {len(rows)} rows:\n" + "\n".join(problems))
    built = sum(1 for row in rows if not row[3].startswith("not built:"))
    return Gate(name, True, f"{built} rows name tests that exist; marked not built: {len(rows) - built}")


# The pages a developer reads to learn what a built server does: the front
# page, the reference, the guides, the book and each example's own page.
BUILT_SERVER_PAGES = ("README.md", "docs/reference", "docs/guides", "docs/book", "examples")
# How a page names a server made by `corvid build --target server`.
BUILT_SERVER = re.compile(r"built servers?|server build|native server|--target[= ]server", re.IGNORECASE)
# A file a page names under `target/server/`.
SERVER_FILE = re.compile(r"target[/\\]server[/\\]([\w.-]+)")
# What the server build writes there beside the server itself.
SERVER_BUILD_FILES = ("Cargo.toml", "Cargo.lock", "src", "target")
# How a sentence says something is not there, or not there yet. Narrow on
# purpose: "only the flag turns it on" and "it refuses to start unless" are
# rules a feature has, not a feature that is missing.
DENIES = re.compile(
    r"\bnot (yet )?(served|recorded|built|supported|drawn|sent|run|read|given|there)\b"
    r"|\bdoes not (serve|record|run|take|draw|send|read|give|have)\b"
    r"|\brefuses? `|\byet\b|\bcurrently\b|\bfor now\b",
    re.IGNORECASE,
)
CODE_SPAN = re.compile(r"`([^`]+)`")
CLAUSE_BREAK = re.compile(r'(?<=[.!?;])\s+')


def pages_about_the_product(root: Path) -> list[Path]:
    pages: list[Path] = []
    for entry in BUILT_SERVER_PAGES:
        path = root / entry
        if path.is_file():
            pages.append(path)
        elif entry == "examples":
            pages.extend(sorted(path.rglob("README.md")))
        elif path.is_dir():
            pages.extend(sorted(path.rglob("*.md")))
    return pages


def works_on_a_built_server(root: Path) -> dict[str, str]:
    """What the page that says what works says works on a built server:
    each name written as code in a row's first column, with the row. A
    name is an address, a flag, a field or a function (`/__activity`,
    `--dev-sign-in`, `cost_usd`, `form_for`): a plain word such as `min`
    is in too many sentences that are about something else."""
    page = root / WORKS_TODAY
    if not page.is_file():
        return {}
    named: dict[str, str] = {}
    for row in table_rows(page.read_text(encoding="utf-8").splitlines()):
        if len(row) == 4 and row[1].startswith("Works") and BUILT_SERVER.search(row[2]):
            for span in CODE_SPAN.findall(row[0]):
                if len(span) >= 6 and re.search(r"[/_-]", span):
                    named[span] = row[0]
    return named


def gate_built_server_pages(root: Path) -> Gate:
    """The pages agree about a built server, in the two ways five testers
    found them disagreeing. A page names a built server's file as the build
    names it, `<source file's name>_server`. And no page says a built
    server lacks something that the page of what works says works on one:
    a sentence about a built server that names such a thing and says it is
    not served, not recorded, refused, or not there yet is shown, to be
    corrected against a run. It reads words, so it holds the contradictions
    it can name and not every one: a sentence that names no address, flag,
    field or function of a row is not seen."""
    name = "the pages agree about what a built server does"
    works = works_on_a_built_server(root)
    if not works:
        return Gate(name, False, f"{WORKS_TODAY} names nothing that works on a built server, so nothing was checked")
    problems = []
    for page in pages_about_the_product(root):
        where = page.relative_to(root).as_posix()
        heading_is_about_one = False
        for number, line in enumerate(page.read_text(encoding="utf-8").splitlines(), 1):
            for found in SERVER_FILE.finditer(line):
                file = found.group(1).rstrip(".")
                if file not in SERVER_BUILD_FILES and not re.fullmatch(r"\w+_server(\.exe)?", file):
                    problems.append(f"{where}:{number}: `target/server/{file}` is not a file the build writes; the server is `<source file's name>_server`")
            if line.startswith("#"):
                heading_is_about_one = bool(BUILT_SERVER.search(line))
            if where == WORKS_TODAY or line.lstrip().startswith("|"):
                continue
            if not (heading_is_about_one or BUILT_SERVER.search(line)):
                continue
            for clause in CLAUSE_BREAK.split(line):
                if not DENIES.search(clause):
                    continue
                for span, row in works.items():
                    if f"`{span}`" in clause:
                        problems.append(f"{where}:{number}: says `{span}` is not there, in a passage about a built server, and {WORKS_TODAY} says it works on one (\"{row}\"):\n    {clause.strip()}")
    if problems:
        return Gate(name, False, f"{len(problems)} places:\n" + "\n".join(problems))
    return Gate(name, True, f"{len(works)} things {WORKS_TODAY} says work on a built server; no page says one is missing, and each names the server's file as the build does")


ERROR_REFERENCE = "docs/reference/errors.md"


def gate_error_codes_with_a_fix(root: Path) -> Gate:
    """How many error and warning codes can show a fix, counted from the
    error reference's own rows when this check runs. The page carries no
    total: two pull requests that each add a code would each rewrite it
    to the same number, git would merge that without a conflict, and the
    page would be one code short. Each row says `Yes` or `No` for its own
    code, so the rows merge true and the count read from them is true."""
    name = "the error codes that can show a fix are counted"
    page = root / ERROR_REFERENCE
    if not page.is_file():
        return Gate(name, False, f"{ERROR_REFERENCE} does not exist, so nothing was counted")
    rows = [row for row in table_rows(page.read_text(encoding="utf-8").splitlines()) if len(row) == 4 and row[0].startswith(("`E", "`W"))]
    if not rows:
        return Gate(name, False, f"{ERROR_REFERENCE} has no table of codes, so nothing was counted")
    unclear = [row[0] for row in rows if row[3] not in ("Yes", "No")]
    if unclear:
        return Gate(name, False, f"these codes say neither Yes nor No for a fix: {', '.join(unclear)}")
    with_a_fix = sum(1 for row in rows if row[3] == "Yes")
    return Gate(name, True, f"{with_a_fix} of {len(rows)} error and warning codes can show a fix on a `help:` line, read from {ERROR_REFERENCE}")


BOARD = "examples/project_board/src/main.cor"
BOARD_LINE_COUNTER = "benches/comparisons/board_composer/count_lines.py"
EXCERPT_FENCE = "```corvid-fragment"


def board_line_counter(root: Path):
    """The script the comparison with TypeScript counts by, loaded so
    there is one rule for what a line is."""
    import importlib.util

    spec = importlib.util.spec_from_file_location("board_line_counter", root / BOARD_LINE_COUNTER)
    counter = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(counter)
    return counter


USUAL_WAY = re.compile(r"(\d+) lines of TypeScript in (\w+) files")
NUMBER_WORDS = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"]


def gate_front_page_excerpt(root: Path) -> Gate:
    """The front page shows part of the board starter "as it is written".
    Every line it shows is a line of the starter, in the starter's order,
    and the length it gives for the whole file is the file's length. Where
    it gives the length of the same feature in TypeScript, that is the
    counted length too."""
    name = "the front page's excerpt of the board is the board's own code"
    readme = (root / "README.md").read_text(encoding="utf-8").splitlines()
    board = root / BOARD
    if not board.is_file():
        return Gate(name, False, f"{BOARD} does not exist, so nothing was checked")
    opened = next((at for at, line in enumerate(readme) if line.strip() == EXCERPT_FENCE), None)
    if opened is None:
        return Gate(name, False, f"README.md has no {EXCERPT_FENCE} block, so nothing was checked")
    closed = next((at for at in range(opened + 1, len(readme)) if readme[at].strip() == "```"), len(readme))
    shown = [line.rstrip() for line in readme[opened + 1 : closed] if line.strip()]
    if not shown:
        return Gate(name, False, "the README's excerpt of the board is empty, so nothing was checked")
    written = [line.rstrip() for line in board.read_text(encoding="utf-8").splitlines()]
    at = 0
    for line in shown:
        try:
            at = written.index(line, at) + 1
        except ValueError:
            where = "at all" if line not in written else "after the lines shown before it"
            return Gate(name, False, f"the README shows a line {BOARD} does not have {where}:\n{line}")
    said = [re.search(r"is (\d+) lines", line) for line in readme if f"]({BOARD})" in line]
    said = [int(found.group(1)) for found in said if found]
    if not said:
        return Gate(name, False, f"README.md links {BOARD} with no `is N lines` beside it, so its length was not checked")
    counter = board_line_counter(root)
    length = counter.counted(board, "#")
    if said[0] != length:
        return Gate(name, False, f"README.md says the board is {said[0]} lines; {BOARD_LINE_COUNTER} counts {length}")
    usual = USUAL_WAY.search("\n".join(readme))
    if usual:
        files = [root / BOARD_LINE_COUNTER.rsplit("/", 1)[0] / "typescript" / name for name in counter.USUAL]
        missing = [str(path.relative_to(root)) for path in files if not path.is_file()]
        if missing:
            return Gate(name, False, f"the TypeScript the README counts is not all there: {', '.join(missing)}")
        lines = sum(counter.counted(path, "//") for path in files)
        in_words = NUMBER_WORDS[len(files)] if len(files) < len(NUMBER_WORDS) else str(len(files))
        if (int(usual.group(1)), usual.group(2)) != (lines, in_words):
            return Gate(name, False, f"README.md says {usual.group(0)}; {BOARD_LINE_COUNTER} counts {lines} lines in {in_words} files")
    return Gate(name, True, f"{len(shown)} lines shown, each in the starter in order; {length} lines in all")


PLAYGROUND_BROWSER_TEST = "web/playground/test"
# The longest one step of the playground gate may take. The build is the
# slowest, a few minutes from nothing. A step that passes this is hung.
PLAYGROUND_STEP_SECONDS = 20 * 60


def playground_steps(built: str) -> list[tuple[str, list[str], str]]:
    """What it takes to know the playground works, in order: what is done,
    the command, and the directory to run it in. `built` is where the
    playground is put together. CI's playground job runs the same four."""
    return [
        ("build the playground", ["bash", "scripts/build_playground.sh", built], "."),
        ("check every example through the bindings", ["node", "scripts/check_playground_bindings.mjs", built], "."),
        ("check what the page shows for every example", ["node", "scripts/check_playground_page.mjs", built], "."),
        ("use the playground in a headless browser", ["npx", "playwright", "test"], PLAYGROUND_BROWSER_TEST),
    ]


def gate_playground(root: Path, skip: bool, run_command=subprocess.run) -> Gate:
    """The playground is built from this checkout and used: every example
    is checked through the bindings a browser loads, and the page is
    opened in a headless browser, typed in and pressed."""
    name = "the playground is built, and answers when it is used in a browser"
    if skip:
        return Gate(name, False, "not run (--skip-tests); a gate that did not run is not a pass")
    with tempfile.TemporaryDirectory() as built:
        steps = playground_steps(built)
        for what, command, where in steps:
            try:
                ran = run_command(
                    command,
                    executable=shutil.which(command[0]),
                    cwd=root / where,
                    capture_output=True,
                    text=True,
                    env={**os.environ, "PLAYGROUND_DIR": built},
                    timeout=PLAYGROUND_STEP_SECONDS,
                )
            except FileNotFoundError:
                return Gate(name, False, f"could not {what}: `{command[0]}` is not installed")
            except subprocess.TimeoutExpired:
                return Gate(name, False, f"could not {what} (`{' '.join(command)}`): it did not finish in {PLAYGROUND_STEP_SECONDS // 60} minutes and was stopped")
            if ran.returncode != 0:
                tail = "\n".join((ran.stdout + ran.stderr).strip().splitlines()[-12:])
                return Gate(name, False, f"could not {what} (`{' '.join(command)}`):\n{tail}")
    return Gate(name, True, f"{len(steps)} steps, ending in a headless browser")


def gate_book_runs(root: Path, skip: bool) -> Gate:
    name = "book programs run offline"
    if skip:
        return Gate(name, False, "not run (--skip-tests)")
    build = subprocess.run(
        ["cargo", "build", "--locked", "-p", "corvid-cli", "--bin", "corvid", "--message-format=json-render-diagnostics"],
        cwd=root, stdout=subprocess.PIPE, encoding="utf-8",
    )
    if build.returncode == 0:
        for line in build.stdout.splitlines():
            artifact = json.loads(line)
            if artifact.get("executable") and artifact["target"]["name"] == "corvid":
                return check_book_examples(root, Path(artifact["executable"]))
    return Gate(name, False, "could not build corvid for the book examples")


def book_programs(root: Path):
    """Every complete program in the book and the README that a check runs:
    its page, the line it starts on, its source, and the page's text. The
    both-engines check (`both_engines.py`) takes the book's programs from
    here, so a program one check runs the other runs too."""
    from book_runs import programs

    pages = sorted((root / "docs/book").rglob("*.md"))
    if (root / "README.md").is_file():
        pages.append(root / "README.md")
    for page in pages:
        text = page.read_text(encoding="utf-8")
        entries = list(programs(text, COMPILED_FENCE))
        # readme_example_runs checks the lead server against the printed requests.
        if page == root / "README.md" and entries and "server " in entries[0][1]:
            entries = entries[1:]
        for index, (line, body) in enumerate(entries):
            # The driver runs this listing against its loopback HTTP fixture.
            if index == 0 and page.name == "18-talking-to-the-outside-world.md" and "connector users:" in body:
                continue
            yield page, line, body, text


def check_book_examples(root: Path, cli: Path) -> Gate:
    from book_runs import run_example
    from queue import Empty

    failures = []
    count = 0
    for page, line, body, text in book_programs(root):
        count += 1
        try:
            run_example(cli, body, text)
        except (OSError, ValueError, Empty, subprocess.TimeoutExpired) as error:
            failures.append(f"{page.relative_to(root)}:{line}: {str(error) or 'server timed out'}")
    return Gate("book programs run offline", count > 0 and not failures,
                "\n".join(failures) or f"{count} programs found")


# These example projects need local preparation before they can compile.
# Keep the setup script and the expected standalone diagnostic together.
# The full setup script is not run by CI; this gate checks the standalone
# refusal and reports it separately rather than calling it a pass.
EXAMPLE_SETUP = {
    "palette": ("scripts/verify_picker_package.py", "E0335", "corvid://@trial/color-picker/v1.0.0", "is not locked"),
}


def check_example_programs(root: Path, cli: Path, setup_examples=EXAMPLE_SETUP) -> Gate:
    """Check every examples/*/src/main.cor, not a fixed list of applications."""
    name = "example programs compile"
    root = root.resolve()
    cli = cli.resolve()
    sources = sorted(path for path in (root / "examples").glob("*/src/main.cor") if path.is_file())
    if not sources:
        return Gate(name, False, "no example programs were found")

    present = {source.parent.parent.name for source in sources}
    failures = [f"{example}: listed as requiring setup but no entry file exists" for example in sorted(set(setup_examples) - present)]
    prepared = []
    compiled = 0
    with tempfile.TemporaryDirectory() as home:
        # `check` analyzes the source without running it. Also keep user
        # caches, config and provider credentials out of the check.
        env = {key: value for key, value in os.environ.items() if key.upper() in {
            "PATH", "SYSTEMROOT", "WINDIR", "TEMP", "TMP", "TMPDIR", "LANG", "SYSTEMDRIVE",
        }}
        env.update(HOME=home, USERPROFILE=home, XDG_DATA_HOME=home, XDG_CONFIG_HOME=home,
                   XDG_CACHE_HOME=home, APPDATA=home, LOCALAPPDATA=home)
        for source in sources:
            project = source.parent.parent
            relative = source.relative_to(root).as_posix()
            setup = setup_examples.get(project.name)
            if setup and not (root / setup[0]).is_file():
                failures.append(f"{relative}: missing setup script {setup[0]}")
                continue
            try:
                ran = subprocess.run([cli, "check", source], cwd=project, env=env,
                                     stdin=subprocess.DEVNULL, capture_output=True,
                                     encoding="utf-8", errors="replace", timeout=60)
            except (OSError, subprocess.TimeoutExpired) as error:
                failures.append(f"{relative}: {error}")
                continue
            diagnostic = ran.stdout + ran.stderr
            if ran.returncode == 0:
                if setup:
                    failures.append(f"{relative}: no longer requires setup; remove it from EXAMPLE_SETUP")
                else:
                    compiled += 1
            elif setup and ran.returncode == 1 and all(marker in diagnostic for marker in setup[1:]):
                prepared.append(f"{relative}: requires setup; run python3 {setup[0]} --cli {cli}")
            else:
                failures.append(f"{relative}: corvid check exited with {ran.returncode}\n{diagnostic.strip()}")

    detail = "\n".join([f"{compiled} compiled; {len(prepared)} requiring setup (setup not run)", *prepared, *failures])
    return Gate(name, compiled > 0 and not failures, detail)


def example_gates(root: Path, skip_tests: bool) -> list[Gate]:
    return [
        gate_wrong_results(root),
        gate_known_limits(root),
        gate_pages_in_the_test(root),
        gate_cargo_test("every example in the checked pages compiles", ["-p", "corvid-driver", "--test", "book_snippets_compile", "--test", "book_outside_world_pipeline"], skip_tests),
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
        gate_front_page_claims(root),
    ]


def run(root: Path, skip_tests: bool) -> list[Gate]:
    return example_gates(root, skip_tests) + [
        gate_book_runs(root, skip_tests),
        gate_cargo_test("every tour topic plays to the end", ["-p", "corvid-cli", "--test", "tour_plays"], skip_tests),
        gate_what_works_today(root),
        gate_built_server_pages(root),
        gate_front_page_excerpt(root),
        gate_error_codes_with_a_fix(root),
        # Waived for 0.2.2 by the owner (2026-12-11) while the playground
        # was not built; held from the release after it.
        gate_playground(root, skip_tests),
    ]


def run_on_a_pull_request(root: Path) -> list[Gate]:
    """The gates a single change can break without any test failing: a
    page with examples left out of the test that compiles them, a
    front-page claim with no evidence, a known limit whose page no longer
    says it, and a page that says a built server
    lacks what the page of what works says it has. They read files only. The gates
    that run tests are CI jobs already; the book's programs run in their
    own CI step, with the `corvid` that job builds, through
    `--book-programs-with`. The ones about the state of the release (open
    wrong results, the playground) are not a pull request's to pass."""
    return [gate_pages_in_the_test(root), gate_front_page_claims(root), gate_what_works_today(root), gate_built_server_pages(root), gate_front_page_excerpt(root), gate_known_limits(root)]


def report(gates: list[Gate]) -> str:
    lines = []
    for gate in gates:
        lines.append(f"  {'WAIVED' if gate.waived else 'ok  ' if gate.passed else 'FAIL'}  {gate.name}")
        for line in gate.detail.splitlines():
            lines.append(f"        {line}")
    failed = sum(1 for gate in gates if not gate.passed)
    lines.append("")
    waived = sum(1 for gate in gates if gate.waived)
    held = "every gate passes" if waived == 0 else f"every gate that is held passes; {waived} waived"
    lines.append(held if failed == 0 else f"{failed} of {len(gates)} gates do not pass")
    return "\n".join(lines)


def main(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(description="The launch check: is everything we say true, and does everything we show work?")
    parser.add_argument("--skip-tests", action="store_true", help="do not run the gates that run tests or build the playground; they are then reported as not passing")
    parser.add_argument("--on-a-pull-request", action="store_true", help="run only the gates one change can break without failing a test: pages outside the docs test, and front-page claims without evidence")
    parser.add_argument("--book-programs-with", metavar="CORVID", type=Path, help="run only the book's programs, offline, with this corvid; a pull request runs it with the corvid its job builds")
    parser.add_argument("--example-programs-with", metavar="CORVID", type=Path, help="check the example projects offline with this corvid")
    options = parser.parse_args(arguments)
    if not (REPO / LIST).is_file() or not (REPO / "README.md").is_file():
        print("Run this script from a complete Corvid repository.", file=sys.stderr)
        return 1
    if options.book_programs_with:
        gates = [check_book_examples(REPO, options.book_programs_with.resolve())]
    elif options.example_programs_with:
        gates = [check_example_programs(REPO, options.example_programs_with.resolve())]
    elif options.on_a_pull_request:
        gates = run_on_a_pull_request(REPO)
    else:
        gates = run(REPO, options.skip_tests)
    print(report(gates))
    return 0 if all(gate.passed for gate in gates) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
