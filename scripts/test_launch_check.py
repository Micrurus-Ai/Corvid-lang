"""Tests of the launch check's gates that read files.

    python scripts/test_launch_check.py
"""

import io
import os
import subprocess
from unittest.mock import patch
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import launch_check  # noqa: E402

# The tests of the gate that runs the book's programs are run with these:
# CI runs this file, and ran no step for theirs.
from test_book_runs import BookRuns  # noqa: E402, F401

FENCE = "`" * 3

TEST_SOURCE = """
const GUARDED_CHAPTERS: &[&str] = &[
    "README.md",
    "docs/book/04-syntax.md",
];
"""


def repository(pages: dict[str, str], list_text: str) -> Path:
    root = Path(tempfile.mkdtemp())
    files = dict(pages)
    files[launch_check.LIST] = list_text
    files[launch_check.SNIPPET_TEST] = TEST_SOURCE
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    return root


PROGRAM = f"{FENCE}corvid\nagent main() -> Int:\n    return 1\n{FENCE}\n"
CLEAN_LIST = "### Wrong results (before anything else)\n\n- [x] **1. Fixed.**\n\n### Broken features\n\n- [ ] **5. Still open.**\n"


class WrongResults(unittest.TestCase):
    def test_an_open_item_under_the_heading_fails_the_gate(self):
        text = "### Wrong results\n\n- [x] **1. Fixed.**\n- [ ] **2. Sums are wrong.**\n\n### Other\n\n- [ ] **9. Elsewhere.**\n"
        self.assertEqual(launch_check.open_wrong_results(text), ["**2. Sums are wrong.**"])
        gate = launch_check.gate_wrong_results(repository({}, text))
        self.assertFalse(gate.passed)
        self.assertIn("Sums are wrong", gate.detail)

    def test_open_items_elsewhere_do_not(self):
        self.assertTrue(launch_check.gate_wrong_results(repository({}, CLEAN_LIST)).passed)

    def test_a_list_without_the_heading_fails_and_says_nothing_was_checked(self):
        gate = launch_check.gate_wrong_results(repository({}, "### Renamed\n\n- [ ] **1. Open.**\n"))
        self.assertFalse(gate.passed)
        self.assertIn("nothing was checked", gate.detail)


class KnownLimits(unittest.TestCase):
    LIMIT = '### Wrong results\n\n### Known limits at launch\n\n- [ ] **7. Money abroad.** Stated in `docs/reference/decimal.md`: "not written as CLDR says yet"\n- [x] **8. Done.**\n'

    def test_a_limit_said_on_its_page_passes(self):
        gate = launch_check.gate_known_limits(repository({"docs/reference/decimal.md": "Some pairs are not written as CLDR says yet.\n"}, self.LIMIT))
        self.assertTrue(gate.passed, gate.detail)
        self.assertIn("1 limits", gate.detail)

    def test_a_page_that_stopped_saying_it_fails(self):
        gate = launch_check.gate_known_limits(repository({"docs/reference/decimal.md": "Money is written as each locale writes it.\n"}, self.LIMIT))
        self.assertFalse(gate.passed)
        self.assertIn("does not say", gate.detail)

    def test_a_page_that_is_not_there_fails(self):
        gate = launch_check.gate_known_limits(repository({}, self.LIMIT))
        self.assertFalse(gate.passed)
        self.assertIn("does not exist", gate.detail)

    def test_a_limit_that_names_no_page_fails(self):
        gate = launch_check.gate_known_limits(repository({}, "### Known limits at launch\n\n- [ ] **7. Money abroad.**\n"))
        self.assertFalse(gate.passed)
        self.assertIn("Stated in", gate.detail)

    def test_a_known_limit_is_not_counted_as_an_open_wrong_result(self):
        self.assertEqual(launch_check.open_wrong_results(self.LIMIT), [])

    def test_a_list_with_no_known_limit_passes_and_says_so(self):
        gate = launch_check.gate_known_limits(repository({}, CLEAN_LIST))
        self.assertTrue(gate.passed)
        self.assertIn("names no known limit", gate.detail)


class PagesInTheTest(unittest.TestCase):
    def test_a_page_with_examples_outside_the_test_fails_the_gate(self):
        root = repository(
            {
                "README.md": PROGRAM,
                "docs/book/04-syntax.md": PROGRAM,
                "docs/book/21-new-chapter.md": PROGRAM + PROGRAM.replace("corvid\n", "corvid interp\n", 1) + PROGRAM.replace("corvid\n", "corvid in library\n", 1),
                "docs/reference/tables.md": PROGRAM,
            },
            CLEAN_LIST,
        )
        gate = launch_check.gate_pages_in_the_test(root)
        self.assertFalse(gate.passed)
        # A whole program, an interpreter example and an excerpt compiled
        # after a hidden context are each a claim that the block compiles.
        self.assertIn("2 pages with 4 examples", gate.detail)
        self.assertIn("docs/book/21-new-chapter.md (3)", gate.detail)
        self.assertIn("docs/reference/tables.md (1)", gate.detail)
        self.assertNotIn("04-syntax", gate.detail)

    def test_fragments_and_design_history_are_not_counted(self):
        fragment = f"{FENCE}corvid-fragment\napprove Refund(1)\n{FENCE}\n"
        root = repository(
            {
                "README.md": PROGRAM,
                "docs/book/04-syntax.md": PROGRAM,
                "docs/book/22-only-fragments.md": fragment,
                "docs/proposals/an-idea.md": PROGRAM,
                "dev-log/2026-12-10-entry.md": PROGRAM,
            },
            CLEAN_LIST,
        )
        gate = launch_check.gate_pages_in_the_test(root)
        self.assertTrue(gate.passed, gate.detail)


FRONT_PAGE = """# Corvid

## What you get

**AI is part of the language.** A prompt is a typed function. Ask for a `Priority` and you get one.

**Replay.** `corvid replay` runs it again. "Cannot reproduce" stops being an answer.

## The same feature, two ways

| | Typical stack | Corvid |
| --- | --- | --- |
| AI output | A string you parse | A typed value |

## Status

Not a claim. Nor is this.
"""

A_TEST = "crates/x/tests/prompts.rs"
INVENTORY = f"""# Claims

| Claim | Evidence |
| --- | --- |
| A prompt is a typed function. | `{A_TEST}::a_prompt_returns_its_type` |
| Ask for a `Priority` and you get one. | `{A_TEST}::a_prompt_returns_its_type`; `{A_TEST}::an_enum_is_decoded` |
| `corvid replay` runs it again. | `{A_TEST}::replay_runs_again` |
| "Cannot reproduce" stops being an answer. | rhetoric: follows from the row above |
| AI output: A typed value | `{A_TEST}::a_prompt_returns_its_type` |
"""
TESTS = "#[test]\nfn a_prompt_returns_its_type() {}\n#[test]\nfn an_enum_is_decoded() {}\nfn replay_runs_again() {}\n"


def front_page(inventory: str = INVENTORY, tests: str = TESTS, readme: str = FRONT_PAGE) -> Path:
    return repository({"README.md": readme, launch_check.CLAIMS: inventory, A_TEST: tests}, CLEAN_LIST)


class FrontPageClaims(unittest.TestCase):
    def test_the_claims_are_each_sentence_after_a_lead_and_each_row_of_the_table(self):
        self.assertEqual(
            launch_check.front_page_claims(FRONT_PAGE),
            [
                "A prompt is a typed function.",
                "Ask for a `Priority` and you get one.",
                "`corvid replay` runs it again.",
                '"Cannot reproduce" stops being an answer.',
                "AI output: A typed value",
            ],
        )

    def test_claims_that_each_name_a_test_that_exists_pass(self):
        gate = launch_check.gate_front_page_claims(front_page())
        self.assertTrue(gate.passed, gate.detail)
        self.assertIn("4 claims name tests that exist; marked as rhetoric: 1", gate.detail)

    def test_a_claim_with_no_row_fails(self):
        gate = launch_check.gate_front_page_claims(front_page(readme=FRONT_PAGE.replace("**Replay.**", "**Replay.** Every run is kept forever.")))
        self.assertFalse(gate.passed)
        self.assertIn("no row in docs/launch/front-page-claims.md for: Every run is kept forever.", gate.detail)

    def test_a_row_the_readme_no_longer_says_fails(self):
        gate = launch_check.gate_front_page_claims(front_page(readme=FRONT_PAGE.replace(" A prompt is a typed function.", "")))
        self.assertFalse(gate.passed)
        self.assertIn("has a row the README no longer says: A prompt is a typed function.", gate.detail)

    def test_evidence_that_names_a_test_that_is_not_there_fails(self):
        gate = launch_check.gate_front_page_claims(front_page(tests=TESTS.replace("fn an_enum_is_decoded", "fn an_enum_decodes")))
        self.assertFalse(gate.passed)
        self.assertIn("has no test `an_enum_is_decoded`, for: Ask for a `Priority` and you get one.", gate.detail)
        gate = launch_check.gate_front_page_claims(front_page(inventory=INVENTORY.replace(A_TEST + "::replay", "crates/gone.rs::replay")))
        self.assertIn("`crates/gone.rs` does not exist", gate.detail)

    def test_a_row_with_no_evidence_or_an_unexplained_rhetoric_mark_fails(self):
        gate = launch_check.gate_front_page_claims(front_page(inventory=INVENTORY.replace("rhetoric: follows from the row above", "rhetoric:")))
        self.assertIn("marked rhetoric with no reason", gate.detail)
        gate = launch_check.gate_front_page_claims(front_page(inventory=INVENTORY.replace(f"`{A_TEST}::replay_runs_again`", "see the docs")))
        self.assertIn("`see the docs` does not name a test", gate.detail)

    def test_a_front_page_with_no_claims_fails_and_says_nothing_was_checked(self):
        gate = launch_check.gate_front_page_claims(front_page(readme="# Corvid\n\n## Renamed\n\n**Lead.** A claim.\n"))
        self.assertFalse(gate.passed)
        self.assertIn("nothing was checked", gate.detail)


WORKS = f"""# What works today

| Area | Today | Where it runs | Evidence |
| --- | --- | --- | --- |
| Typed prompts | Works | interpreter and native | `{A_TEST}::a_prompt_returns_its_type` |
| Replay | Preview | interpreter | `{A_TEST}::replay_runs_again`; `{A_TEST}::an_enum_is_decoded` |
| A look declared in source | Not yet | nowhere | not built: decided as worth doing after launch |
"""


def what_works(page: str = WORKS, tests: str = TESTS) -> Path:
    return repository({launch_check.WORKS_TODAY: page, A_TEST: tests}, CLEAN_LIST)


class WhatWorksToday(unittest.TestCase):
    def test_rows_that_each_name_a_test_that_exists_pass(self):
        gate = launch_check.gate_what_works_today(what_works())
        self.assertTrue(gate.passed, gate.detail)
        self.assertIn("2 rows name tests that exist; marked not built: 1", gate.detail)

    def test_a_row_whose_test_is_gone_fails(self):
        gate = launch_check.gate_what_works_today(what_works(tests=TESTS.replace("fn replay_runs_again", "fn replay_runs")))
        self.assertFalse(gate.passed)
        self.assertIn("has no test `replay_runs_again`, for: Replay", gate.detail)

    def test_a_standing_that_is_not_one_of_the_three_fails(self):
        gate = launch_check.gate_what_works_today(what_works(page=WORKS.replace("| Preview |", "| Mostly |")))
        self.assertFalse(gate.passed)
        self.assertIn("`Mostly` does not start with one of Works, Preview, Not yet, for: Replay", gate.detail)

    def test_only_what_is_not_built_may_go_without_a_test(self):
        claimed = launch_check.gate_what_works_today(what_works(page=WORKS.replace("| Not yet | nowhere |", "| Works | nowhere |")))
        self.assertFalse(claimed.passed)
        self.assertIn("marked not built but its standing is `Works`", claimed.detail)
        unexplained = launch_check.gate_what_works_today(what_works(page=WORKS.replace("not built: decided as worth doing after launch", "not built:")))
        self.assertIn("no word on where that was decided", unexplained.detail)
        rhetoric = launch_check.gate_what_works_today(what_works(page=WORKS.replace(f"`{A_TEST}::a_prompt_returns_its_type`", "rhetoric: it just does")))
        self.assertIn("marked rhetoric, which a line about what works cannot be", rhetoric.detail)

    def test_a_missing_page_or_table_fails_and_says_nothing_was_checked(self):
        for page in ({}, {launch_check.WORKS_TODAY: "# What works today\n\nEverything.\n"}):
            gate = launch_check.gate_what_works_today(repository(page, CLEAN_LIST))
            self.assertFalse(gate.passed)
            self.assertIn("nothing was checked", gate.detail)


UNDO_ROW = f"| Undoing a change (`POST /__activity/<id>/undo`) | Works | `corvid serve`, `corvid build --target=server` | `{A_TEST}::replay_runs_again` |\n"
CLI_PAGE = "docs/reference/cli.md"


def built_server_pages(pages: dict[str, str], works: str = WORKS + UNDO_ROW) -> Path:
    return repository({launch_check.WORKS_TODAY: works, A_TEST: TESTS, **pages}, CLEAN_LIST)


class BuiltServerPages(unittest.TestCase):
    def test_pages_that_say_what_the_page_of_what_works_says_pass(self):
        said = "### Built servers\n\nA change is undone at `POST /__activity/<id>/undo`, as under `corvid serve`. Start it with `./target/server/shop_server`.\n"
        gate = launch_check.gate_built_server_pages(built_server_pages({CLI_PAGE: said}))
        self.assertTrue(gate.passed, gate.detail)
        self.assertIn("1 things", gate.detail)

    def test_a_page_that_says_a_built_server_lacks_what_works_on_one_fails_and_is_shown(self):
        # The CLI reference said this while the page of what works, and a
        # test, said a built server serves undo (2026-12-27).
        said = "### Built servers\n\n- a run receipt is given as `corvid serve` gives it. `POST /__activity/<id>/undo` is not served. A grant is refused;\n"
        gate = launch_check.gate_built_server_pages(built_server_pages({CLI_PAGE: said}))
        self.assertFalse(gate.passed)
        self.assertIn(f"{CLI_PAGE}:3: says `POST /__activity/<id>/undo` is not there", gate.detail)
        self.assertIn("`POST /__activity/<id>/undo` is not served.", gate.detail)

    def test_the_same_sentence_about_something_else_is_not_about_a_built_server(self):
        said = "## Wasm\n\n`POST /__activity/<id>/undo` is not served by the browser bundle.\n"
        gate = launch_check.gate_built_server_pages(built_server_pages({CLI_PAGE: said}))
        self.assertTrue(gate.passed, gate.detail)

    def test_a_rule_a_feature_has_is_not_a_missing_feature(self):
        said = "A built server refuses to start unless it is told what to keep, and only its person may ask at `POST /__activity/<id>/undo`.\n"
        gate = launch_check.gate_built_server_pages(built_server_pages({"docs/guides/auth.md": said}))
        self.assertTrue(gate.passed, gate.detail)

    def test_a_server_file_the_build_does_not_write_fails(self):
        # The Python guide named the built server `target/server/main`.
        said = "Run `./target/server/main`, or read `target/server/Cargo.toml` and `target/server/src/main.rs`.\n"
        gate = launch_check.gate_built_server_pages(built_server_pages({"docs/guides/ffi-python.md": said}))
        self.assertFalse(gate.passed)
        self.assertIn("docs/guides/ffi-python.md:1: `target/server/main` is not a file the build writes", gate.detail)
        self.assertEqual(1, gate.detail.count("is not a file the build writes"))

    def test_a_page_of_what_works_that_names_nothing_on_a_built_server_says_nothing_was_checked(self):
        gate = launch_check.gate_built_server_pages(built_server_pages({}, works=WORKS))
        self.assertFalse(gate.passed)
        self.assertIn("nothing was checked", gate.detail)

    def test_the_committed_pages_agree(self):
        gate = launch_check.gate_built_server_pages(Path(__file__).resolve().parent.parent)
        self.assertTrue(gate.passed, gate.detail)


BOARD_SOURCE = """# The board.
table Card:
    key id: Int numbered
    title: String

prompt plan(goal: String) -> List<Card>:
    "Break this goal into tasks: {goal}"

action move_card(card: Int) -> Card:
    return Card.get(card)
"""
EXCERPT = f"""
Part of the board, as it is written:

{FENCE}corvid-fragment
table Card:
    key id: Int numbered

action move_card(card: Int) -> Card:
    return Card.get(card)
{FENCE}

[The whole file]({launch_check.BOARD}) is 7 lines.
"""


def with_the_board(root: Path, excerpt: str = EXCERPT, board: str = BOARD_SOURCE) -> Path:
    """`root` with the board starter, the script that counts its lines
    (the repository's own) and the README's excerpt of it."""
    with (root / "README.md").open("a", encoding="utf-8") as readme:
        readme.write(excerpt)
    counter = Path(__file__).resolve().parent.parent / launch_check.BOARD_LINE_COUNTER
    for name, text in {launch_check.BOARD: board, launch_check.BOARD_LINE_COUNTER: counter.read_text(encoding="utf-8")}.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text, encoding="utf-8")
    return root


class FrontPageExcerpt(unittest.TestCase):
    def test_lines_of_the_board_in_the_boards_order_pass(self):
        gate = launch_check.gate_front_page_excerpt(with_the_board(front_page()))
        self.assertTrue(gate.passed, gate.detail)
        self.assertIn("4 lines shown, each in the starter in order; 7 lines in all", gate.detail)

    def test_a_line_the_board_no_longer_has_fails_and_is_shown(self):
        renamed = BOARD_SOURCE.replace("action move_card(card: Int)", "action move_card(which: Int)")
        gate = launch_check.gate_front_page_excerpt(with_the_board(front_page(), board=renamed))
        self.assertFalse(gate.passed)
        self.assertIn("does not have at all:\naction move_card(card: Int) -> Card:", gate.detail)

    def test_lines_out_of_the_boards_order_fail(self):
        swapped = EXCERPT.replace("table Card:\n    key id: Int numbered\n\naction move_card(card: Int) -> Card:\n    return Card.get(card)", "action move_card(card: Int) -> Card:\n    return Card.get(card)\n\ntable Card:")
        gate = launch_check.gate_front_page_excerpt(with_the_board(front_page(), excerpt=swapped))
        self.assertFalse(gate.passed)
        self.assertIn("after the lines shown before it:\ntable Card:", gate.detail)

    def test_a_length_the_board_does_not_have_fails_with_both_numbers(self):
        longer = BOARD_SOURCE + "\ncalc one() -> Int:\n    return 1\n"
        gate = launch_check.gate_front_page_excerpt(with_the_board(front_page(), board=longer))
        self.assertFalse(gate.passed)
        self.assertIn("says the board is 7 lines", gate.detail)
        self.assertIn("counts 9", gate.detail)

    def test_no_excerpt_or_no_length_fails_and_says_what_was_not_checked(self):
        for excerpt, said in (("", "nothing was checked"), (EXCERPT.replace(" is 7 lines.", "."), "its length was not checked")):
            gate = launch_check.gate_front_page_excerpt(with_the_board(front_page(), excerpt=excerpt))
            self.assertFalse(gate.passed)
            self.assertIn(said, gate.detail)

    def test_the_length_given_for_the_usual_way_is_the_counted_length(self):
        def board_with(said: str) -> Path:
            root = with_the_board(front_page(), excerpt=EXCERPT + f"\nThe usual way is {said}.\n")
            counter = launch_check.board_line_counter(root)
            for name in counter.USUAL:
                path = root / "benches/comparisons/board_composer/typescript" / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text("// a comment does not count\nexport const one = 1;\nexport const two = 2;\n", encoding="utf-8")
            return root

        gate = launch_check.gate_front_page_excerpt(board_with("14 lines of TypeScript in seven files"))
        self.assertTrue(gate.passed, gate.detail)
        for said in ("15 lines of TypeScript in seven files", "14 lines of TypeScript in six files"):
            gate = launch_check.gate_front_page_excerpt(board_with(said))
            self.assertFalse(gate.passed)
            self.assertIn("counts 14 lines in seven files", gate.detail)


ERRORS = """# Error codes

`Yes` in the Help column means the code can show a fix on a `help:` line, for some or all of what you might write.

## E00xx: Lexer and parser

| Code | Error | Meaning | Help |
| --- | --- | --- | --- |
| `E0001` | `LexErrorKind::UnterminatedString` | A string was never closed. | No |
| `E0002` | `LexErrorKind::TabIndentation` | A tab was used for indentation. | Yes |

## W01xx: Warnings: effects and replay

| Code | Error | Meaning | Help |
| --- | --- | --- | --- |
| `W0101` | `TypeWarningKind::Example` | A warning, with a `\\|` in its meaning. | Yes |

## Retired codes

| Code | Was | What it refused |
| --- | --- | --- |
| `E0062` | `ParseErrorKind::MockOfModuleMember` | Gone. |
"""


def error_reference(page: str) -> Path:
    return repository({launch_check.ERROR_REFERENCE: page}, CLEAN_LIST)


class ErrorCodesWithAFix(unittest.TestCase):
    def test_the_count_is_read_from_the_rows_and_retired_codes_are_left_out(self):
        gate = launch_check.gate_error_codes_with_a_fix(error_reference(ERRORS))
        self.assertTrue(gate.passed, gate.detail)
        self.assertIn("2 of 3 error and warning codes can show a fix", gate.detail)

    def test_a_row_that_says_neither_yes_nor_no_fails_by_code(self):
        gate = launch_check.gate_error_codes_with_a_fix(error_reference(ERRORS.replace("indentation. | Yes", "indentation. | Maybe")))
        self.assertFalse(gate.passed)
        self.assertIn("`E0002`", gate.detail)

    def test_a_missing_page_or_table_fails_and_says_nothing_was_counted(self):
        for root in (repository({}, CLEAN_LIST), error_reference("# Error codes\n")):
            gate = launch_check.gate_error_codes_with_a_fix(root)
            self.assertFalse(gate.passed)
            self.assertIn("nothing was counted", gate.detail)

    def test_the_committed_page_is_counted_and_carries_no_total_of_its_own(self):
        page = (launch_check.REPO / launch_check.ERROR_REFERENCE).read_text(encoding="utf-8")
        gate = launch_check.gate_error_codes_with_a_fix(launch_check.REPO)
        self.assertTrue(gate.passed, gate.detail)
        with_a_fix, total = gate.detail.split(" error and warning")[0].split(" of ")
        self.assertFalse(f"{with_a_fix} of {total}" in page, f"{launch_check.ERROR_REFERENCE} carries the total {with_a_fix} of {total}")


class OnAPullRequest(unittest.TestCase):
    def test_a_page_added_outside_the_test_fails_the_pull_request_gates(self):
        root = with_the_board(front_page())
        (root / launch_check.WORKS_TODAY).parent.mkdir(parents=True, exist_ok=True)
        (root / launch_check.WORKS_TODAY).write_text(WORKS + UNDO_ROW, encoding="utf-8")
        self.assertTrue(all(gate.passed for gate in launch_check.run_on_a_pull_request(root)))
        (root / "docs/reference/new-page.md").write_text(PROGRAM, encoding="utf-8")
        gates = launch_check.run_on_a_pull_request(root)
        self.assertEqual([gate.passed for gate in gates], [False, True, True, True, True, True])
        self.assertIn("docs/reference/new-page.md (1)", gates[0].detail)


class Ran:
    def __init__(self, returncode: int, stdout: str = "", stderr: str = ""):
        self.returncode, self.stdout, self.stderr = returncode, stdout, stderr


class Playground(unittest.TestCase):
    def test_playground_respects_the_build_tools_on_path(self):
        def run_command(command, **options):
            self.assertEqual(options.get("executable"), "tools/" + command[0])
            return Ran(0)

        with patch("shutil.which", side_effect=lambda name: "tools/" + name):
            launch_check.gate_playground(Path("checkout"), False, run_command)

    def test_every_step_is_run_in_order_and_the_browser_is_told_where_the_playground_is(self):
        seen = []

        def run_command(command, cwd, env, **_):
            seen.append((command, Path(cwd).name, env["PLAYGROUND_DIR"]))
            return Ran(0)

        gate = launch_check.gate_playground(Path("checkout"), skip=False, run_command=run_command)
        self.assertTrue(gate.passed)
        self.assertEqual([command[:2] for command, _, _ in seen], [["bash", "scripts/build_playground.sh"], ["node", "scripts/check_playground_bindings.mjs"], ["node", "scripts/check_playground_page.mjs"], ["npx", "playwright"]])
        self.assertEqual(seen[3][1], "test")
        built = seen[0][0][2]
        self.assertTrue(all(command[2] == built for command, _, _ in seen[:3]))
        self.assertTrue(all(told == built for _, _, told in seen))

    def test_a_step_that_fails_stops_the_gate_and_is_named(self):
        ran = []

        def run_command(command, **_):
            ran.append(command[1])
            return Ran(1, "54 examples\n", "`tables` reads 1 error") if "check_playground_page" in command[1] else Ran(0)

        gate = launch_check.gate_playground(Path("checkout"), skip=False, run_command=run_command)
        self.assertFalse(gate.passed)
        self.assertIn("could not check what the page shows for every example", gate.detail)
        self.assertIn("`tables` reads 1 error", gate.detail)
        self.assertEqual(len(ran), 3, "the browser was opened after an earlier step failed")

    def test_a_tool_that_is_not_installed_fails_the_gate_by_name(self):
        def run_command(command, **_):
            raise FileNotFoundError(command[0])

        gate = launch_check.gate_playground(Path("checkout"), skip=False, run_command=run_command)
        self.assertFalse(gate.passed)
        self.assertIn("`bash` is not installed", gate.detail)

    def test_a_step_that_hangs_is_stopped_and_fails_the_gate_by_name(self):
        given = {}

        def run_command(command, timeout, **_):
            given["timeout"] = timeout
            if command[0] == "npx":
                raise launch_check.subprocess.TimeoutExpired(command, timeout)
            return Ran(0)

        gate = launch_check.gate_playground(Path("checkout"), skip=False, run_command=run_command)
        self.assertFalse(gate.passed)
        self.assertEqual(given["timeout"], launch_check.PLAYGROUND_STEP_SECONDS)
        self.assertIn("could not use the playground in a headless browser", gate.detail)
        self.assertIn("did not finish in 20 minutes", gate.detail)

    def test_the_release_and_the_pull_request_job_use_the_same_node_and_cannot_hang_for_hours(self):
        ci = (launch_check.REPO / ".github/workflows/ci.yml").read_text(encoding="utf-8")
        release = (launch_check.REPO / ".github/workflows/release.yml").read_text(encoding="utf-8")
        playground_job = ci.split("  browser-typechecker-wasm:")[1].split("  python-features:")[0]
        launch_job = release.split("  launch-check:")[1].split("  checksums:")[0]
        for job in (playground_job, launch_job):
            self.assertIn("node-version: '20'", job)
            self.assertIn("timeout-minutes:", job)

    def test_a_playground_that_was_not_checked_is_not_a_pass(self):
        gate = launch_check.gate_playground(Path("checkout"), skip=True)
        self.assertFalse(gate.passed)
        self.assertIn("not run", gate.detail)

    def test_the_gate_and_the_pull_request_job_run_the_same_steps(self):
        workflow = (launch_check.REPO / ".github/workflows/ci.yml").read_text(encoding="utf-8")
        for _, command, where in launch_check.playground_steps("playground"):
            self.assertIn(" ".join(command), workflow, f"CI does not run `{' '.join(command)}`")
            if where != ".":
                self.assertIn(f"working-directory: {where}", workflow)

    def test_no_gate_is_waived(self):
        source = (launch_check.REPO / "scripts/launch_check.py").read_text(encoding="utf-8")
        self.assertNotIn("waived=True", source.split("def run(")[1].split("def run_on_a_pull_request")[0])


class Report(unittest.TestCase):
    def test_a_gate_that_did_not_run_is_not_a_pass(self):
        gate = launch_check.gate_cargo_test("every example compiles", ["-p", "x"], skip=True)
        self.assertFalse(gate.passed)
        self.assertIn("not run", gate.detail)

    def test_the_report_counts_what_does_not_pass(self):
        said = launch_check.report([launch_check.Gate("one", True), launch_check.Gate("two", False, "why")])
        self.assertIn("  ok    one", said)
        self.assertIn("  FAIL  two", said)
        self.assertIn("        why", said)
        self.assertTrue(said.endswith("1 of 2 gates do not pass"))
        self.assertTrue(launch_check.report([launch_check.Gate("one", True)]).endswith("every gate passes"))

    def test_a_waived_gate_is_shown_as_waived_and_never_as_passing(self):
        said = launch_check.report([launch_check.Gate("one", True), launch_check.Gate("two", True, "by the owner", waived=True)])
        self.assertIn("  WAIVED  two", said)
        self.assertNotIn("ok    two", said)
        self.assertTrue(said.endswith("every gate that is held passes; 1 waived"))


class LaunchScript(unittest.TestCase):
    def test_missing_checkout(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(launch_check, "REPO", Path(tmp)), \
                patch("sys.stderr", new_callable=io.StringIO) as error:
            self.assertEqual(1, launch_check.main(["--on-a-pull-request"]))
            self.assertIn("Corvid repository", error.getvalue())

    def test_default_reports_book_result_and_returns_its_status(self):
        ok = launch_check.Gate("passed", True, "")
        with patch.object(launch_check, "example_gates", return_value=[ok]), \
                patch.object(launch_check, "gate_cargo_test", return_value=ok), \
                patch.object(launch_check, "gate_playground", return_value=ok), \
                patch.object(launch_check, "gate_what_works_today", return_value=ok), \
                patch.object(launch_check, "gate_front_page_excerpt", return_value=ok), \
                patch.object(launch_check, "gate_book_runs") as book:
            for status in (1, 0):
                book.return_value = launch_check.Gate("book", status == 0, "checked")
                with patch("sys.stdout", new_callable=io.StringIO) as out:
                    self.assertEqual(status, launch_check.main([]))
                    self.assertIn("checked", out.getvalue())

    def test_the_book_programs_run_alone_with_the_corvid_given(self):
        with patch.object(launch_check, "check_book_examples") as book, \
                patch.object(launch_check, "run") as everything, \
                patch.object(launch_check, "run_on_a_pull_request") as pull_request:
            for status in (1, 0):
                book.return_value = launch_check.Gate("book programs run offline", status == 0, "a.md:3: refused")
                with patch("sys.stdout", new_callable=io.StringIO) as out:
                    self.assertEqual(status, launch_check.main(["--book-programs-with", "target/debug/corvid"]))
                    self.assertIn("a.md:3: refused", out.getvalue())
            book.assert_called_with(launch_check.REPO, Path("target/debug/corvid").resolve())
            everything.assert_not_called()
            pull_request.assert_not_called()

    def test_every_pull_request_runs_the_book_programs_with_the_corvid_it_builds(self):
        # A book example broken by a change merged and stopped the
        # v0.2.7-beta.1 release: only the release ran the book's programs.
        workflow = (launch_check.REPO / ".github/workflows/ci.yml").read_text(encoding="utf-8")
        run = "python3 scripts/launch_check.py --book-programs-with target/debug/corvid"
        self.assertIn(run, workflow)
        before = workflow.split(run)[0]
        self.assertIn("cargo build -q -p corvid-cli --bin corvid", before, "the step runs before corvid is built")


class ExamplePrograms(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.cli = self.root / "corvid"
        self.exceptions = {"palette": ("scripts/verify_picker_package.py", "E0335", "is not locked")}
        setup = self.root / "scripts/verify_picker_package.py"
        setup.parent.mkdir()
        setup.touch()

    def example(self, name):
        source = self.root / "examples" / name / "src/main.cor"
        source.parent.mkdir(parents=True)
        source.write_text("", encoding="utf-8")
        return source

    def compile_examples(self, outcomes):
        def check(command, **kwargs):
            self.assertEqual(command[:2], [self.cli, "check"])
            source = command[2]
            self.assertEqual(kwargs["cwd"], source.parent.parent)
            self.assertEqual(kwargs["stdin"], subprocess.DEVNULL)
            self.assertNotIn("OPENAI_API_KEY", kwargs["env"])
            return outcomes[source.parent.parent.name]

        with patch.dict(os.environ, {"OPENAI_API_KEY": "not-a-real-key"}), \
                patch.object(launch_check.subprocess, "run", side_effect=check) as compiler:
            gate = launch_check.check_example_programs(self.root, self.cli, self.exceptions)
        return gate, compiler.call_count

    def test_all_examples_are_discovered_and_a_setup_exception_is_reported(self):
        for name in ("ordinary", "new_application", "palette"):
            self.example(name)
        success = subprocess.CompletedProcess([], 0, "ok", "")
        locked = subprocess.CompletedProcess([], 1, "", "[E0335] error: package import is not locked")
        gate, count = self.compile_examples({"ordinary": success, "new_application": success, "palette": locked})
        self.assertTrue(gate.passed, gate.detail)
        self.assertEqual(count, 3)
        self.assertIn("2 compiled", gate.detail)
        self.assertIn("palette", gate.detail)
        self.assertIn("scripts/verify_picker_package.py", gate.detail)

    def test_a_new_broken_example_is_not_silently_skipped(self):
        for name in ("ordinary", "new_application", "palette"):
            self.example(name)
        success = subprocess.CompletedProcess([], 0, "ok", "")
        error = subprocess.CompletedProcess([], 1, "", "unknown type")
        locked = subprocess.CompletedProcess([], 1, "", "[E0335] error: package import is not locked")
        gate, count = self.compile_examples({"ordinary": success, "new_application": error, "palette": locked})
        self.assertFalse(gate.passed)
        self.assertEqual(count, 3)
        self.assertIn("new_application", gate.detail)
        self.assertIn("unknown type", gate.detail)

    def test_an_unexpected_failure_in_the_setup_example_still_fails(self):
        self.example("ordinary")
        self.example("palette")
        success = subprocess.CompletedProcess([], 0, "ok", "")
        error = subprocess.CompletedProcess([], 1, "", "syntax error")
        gate, _ = self.compile_examples({"ordinary": success, "palette": error})
        self.assertFalse(gate.passed)
        self.assertIn("syntax error", gate.detail)

    def test_a_missing_setup_script_fails_the_gate(self):
        self.example("ordinary")
        self.example("palette")
        (self.root / self.exceptions["palette"][0]).unlink()
        success = subprocess.CompletedProcess([], 0, "ok", "")
        gate, count = self.compile_examples({"ordinary": success})
        self.assertEqual(count, 1)
        self.assertFalse(gate.passed)
        self.assertIn("missing setup script", gate.detail)

    def test_a_timed_out_compiler_is_not_treated_as_the_expected_setup_failure(self):
        self.example("palette")
        with patch.object(launch_check.subprocess, "run", side_effect=subprocess.TimeoutExpired("corvid", 60)):
            gate = launch_check.check_example_programs(self.root, self.cli, self.exceptions)
        self.assertFalse(gate.passed)
        self.assertIn("timed out", gate.detail)

    def test_stale_setup_exception_is_not_a_permanent_exemption(self):
        self.example("ordinary")
        self.example("palette")
        success = subprocess.CompletedProcess([], 0, "ok", "")
        gate, _ = self.compile_examples({"ordinary": success, "palette": success})
        self.assertFalse(gate.passed)
        self.assertIn("no longer requires setup", gate.detail)

    def test_a_missing_example_is_not_silently_waived(self):
        self.example("ordinary")
        success = subprocess.CompletedProcess([], 0, "ok", "")
        gate, _ = self.compile_examples({"ordinary": success})
        self.assertFalse(gate.passed)
        self.assertIn("palette", gate.detail)

    def test_nothing_discovered_is_not_a_pass(self):
        self.exceptions.clear()
        gate, count = self.compile_examples({})
        self.assertFalse(gate.passed)
        self.assertEqual(count, 0)

    def test_every_pull_request_checks_example_programs_with_its_corvid(self):
        workflow = (launch_check.REPO / ".github/workflows/ci.yml").read_text(encoding="utf-8")
        run = "python3 scripts/launch_check.py --example-programs-with target/debug/corvid"
        self.assertIn(run, workflow)
        self.assertIn("cargo build -q -p corvid-cli --bin corvid", workflow.split(run)[0])

    def test_the_example_gate_controls_the_exit_status(self):
        with patch.object(launch_check, "check_example_programs", create=True) as examples:
            for status in (1, 0):
                examples.return_value = launch_check.Gate("example programs compile", status == 0, "new_application: refused")
                with patch("sys.stdout", new_callable=io.StringIO) as out:
                    self.assertEqual(status, launch_check.main(["--example-programs-with", "target/debug/corvid"]))
                    self.assertIn("new_application: refused", out.getvalue())



if __name__ == "__main__":
    unittest.main()
