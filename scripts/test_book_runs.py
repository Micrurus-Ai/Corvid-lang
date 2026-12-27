"""Offline checks for the launch script."""
import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import launch_check


class BookRuns(unittest.TestCase):
    def check(self, source, status, stderr=b""):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            book = root / "docs/book"
            book.mkdir(parents=True)
            (book / "chapter.md").write_text(source, encoding="utf-8")
            with patch.dict(os.environ, {"OPENAI_API_KEY": ""}), patch(
                "subprocess.run", return_value=subprocess.CompletedProcess([], status, stdout=b'{"tag":"err","err":"refused"}', stderr=stderr)
            ) as run:
                gate = launch_check.check_book_examples(root, Path("corvid"))
                return gate, run

    def test_a_runtime_failure_fails_the_check_and_names_the_example(self):
        gate, run = self.check("Example\n```corvid\nagent main() -> Int:\n    return 1\n```\n", 1)
        self.assertFalse(gate.passed)
        self.assertIn("chapter.md:2", gate.detail)
        self.assertNotIn("OPENAI_API_KEY", run.call_args.kwargs["env"])

    def test_a_refused_file_read_is_a_failure_even_with_exit_zero(self):
        gate, _ = self.check('```corvid\nagent main() -> Result<String, String>:\n    file = io_read_text("note.txt")?\n    return Ok(file.contents)\n```\n', 0)
        self.assertIn("did not return the note", gate.detail)

    def test_a_fragment_is_not_a_program(self):
        gate, run = self.check("```corvid-fragment\nagent main()\n```\n", 0)
        self.assertFalse(gate.passed)
        run.assert_not_called()

    def test_a_typed_path_value_is_requested_as_a_value_of_its_type(self):
        # `{amount: Int}` was sent as written, spaces and all, and the
        # request was refused as not HTTP (book chapter 12, #1128).
        from book_runs import request_path
        self.assertEqual("/spend/1", request_path("/spend/{amount: Int}"))
        self.assertEqual("/claim/1/at/1", request_path("/claim/{card:Int}/at/{price: Decimal}"))
        self.assertEqual("/notes/example", request_path("/notes/{id}"))
        self.assertEqual("/tags/example", request_path("/tags/{name: String}"))

    def test_each_complete_entry_is_run(self):
        gate, run = self.check("```corvid\nagent main() -> Int:\n    return 1\n```\n" * 2, 0)
        self.assertTrue(gate.passed)
        # Each program is checked for warnings, then run.
        self.assertEqual(4, run.call_count)
        self.assertEqual(["check", "run", "check", "run"], [call.args[0][1] for call in run.call_args_list])

    def test_a_program_corvid_check_warns_about_fails_the_check_and_names_the_warning(self):
        # The first application's own program was warned about (W0702) and
        # the book's check passed it, because a warning exits zero.
        warning = b"[W0702] warning: the pages of server `shelf` do not say their language\n\n1 warning(s).\n"
        gate, _ = self.check("```corvid\nagent main() -> Int:\n    return 1\n```\n", 0, stderr=warning)
        self.assertFalse(gate.passed)
        self.assertIn("chapter.md:1: `corvid check` warns about it: W0702", gate.detail)


if __name__ == "__main__":
    unittest.main()
