"""Tests of the launch check's gates that read files.

    python scripts/test_launch_check.py
"""

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import launch_check  # noqa: E402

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


if __name__ == "__main__":
    unittest.main()
