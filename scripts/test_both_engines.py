"""Offline checks for the both-engines check: how two runs are compared,
and that its lists may only shrink. No program is run."""
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import both_engines


def run(status=0, stdout="1\n", stderr="", events=None):
    return {"status": status, "stdout": stdout, "stderr": stderr, "events": events}


class Comparing(unittest.TestCase):
    def test_the_same_answer_status_and_trace_is_agreement(self):
        events = [{"kind": "run_started", "agent": "main"}]
        self.assertIsNone(both_engines.difference(run(events=events), run(events=list(events))))

    def test_a_different_answer_status_or_event_is_named(self):
        kind = lambda *runs: both_engines.difference(*runs)[0]
        self.assertEqual("they print different answers", kind(run(stdout="1\n"), run(stdout="2\n")))
        self.assertEqual("they end differently: the interpreter with 1, native code with 0", kind(run(status=1, stderr="error: stopped"), run()))
        self.assertEqual("their traces differ at event 1: the interpreter recorded `a`, native code `b`", kind(run(events=[{"kind": "a"}]), run(events=[{"kind": "b"}])))
        self.assertEqual("their traces differ at event 2: the interpreter recorded `b`, native code nothing",
                         kind(run(events=[{"kind": "a"}, {"kind": "b"}]), run(events=[{"kind": "a"}])))
        self.assertEqual("their traces differ at event 1: a `a` that differs in `result`",
                         kind(run(events=[{"kind": "a", "result": 1}]), run(events=[{"kind": "a", "result": 2}])))
        # A trace is compared where both record one; a program that makes a
        # call must have one on both.
        self.assertIsNone(both_engines.difference(run(events=[{"kind": "run_started"}, {"kind": "run_completed"}]), run()))
        self.assertEqual("native code records no trace", kind(run(events=[{"kind": "run_started"}, {"kind": "llm_call"}]), run()))
        # What each gave is beside the kind, for whoever reads the failure.
        self.assertIn("'1\\n'", both_engines.difference(run(stdout="1\n"), run(stdout="2\n"))[1])

    def test_two_stops_are_compared_by_what_each_says(self):
        interpreter = run(status=1, stdout="", stderr="error: `split` needs a separator\n --> main.cor:2:12\n")
        self.assertIsNone(both_engines.difference(interpreter, run(status=1, stdout="", stderr="↻ building\ncorvid: runtime error: `split` needs a separator\n")))
        self.assertEqual("they stop with different words: the interpreter with ``split` needs a separator`, native code with `split requires a separator`",
                         both_engines.difference(interpreter, run(status=1, stdout="", stderr="corvid: split requires a separator\n"))[0])

    def test_a_stop_is_read_without_the_engines_own_prefix(self):
        self.assertEqual("import `./std/db` could not be found", both_engines.last_words("[E0330] error: import `./std/db` could not be found\n   ╭─[src/main.cor:1:1]\n2 error(s) found.\n"))
        self.assertEqual("database `shop`: no file", both_engines.last_words("corvid: database `shop`: no file\n"))
        self.assertEqual("division by zero", both_engines.last_words("↻ building\ncorvid: runtime error: division by zero\n"))

    def test_the_line_that_says_test_switches_are_on_is_not_what_a_run_stopped_for(self):
        on = "corvid: test switches are on: CORVID_TEST_MOCK_LLM (a stand-in answers every model call). Not for production.\n"
        self.assertEqual("division by zero", both_engines.last_words(on + "corvid: runtime error: division by zero\n"))
        self.assertEqual("import `./std/db` could not be found", both_engines.last_words(on + "[E0330] error: import `./std/db` could not be found\n"))
        self.assertEqual("", both_engines.last_words(on))

    def test_a_trace_is_compared_without_times_ids_and_paths(self):
        with tempfile.TemporaryDirectory() as tmp:
            for engine, moment in (("interpreter", 1), ("native", 2)):
                folder = Path(tmp) / engine
                (folder / "target/trace").mkdir(parents=True)
                (folder / "target/trace/run.jsonl").write_text("\n".join(json.dumps(event) for event in [
                    {"kind": "schema_header", "writer": engine, "source_path": "main.cor"},
                    {"kind": "seed_read", "ts_ms": moment, "run_id": f"run-{moment}", "value": moment},
                    {"kind": "tool_call", "ts_ms": moment, "run_id": f"run-{moment}", "tool": "read", "args": [f"{folder}/note.txt"]},
                    {"kind": "tool_result", "tool": "time_now", "result": f"2026-12-27T07:25:0{moment}.611137640Z"},
                ]), encoding="utf-8")
            first = both_engines.trace_events(Path(tmp) / "interpreter")
            second = both_engines.trace_events(Path(tmp) / "native")
            self.assertEqual(first, second)
            self.assertEqual(first, [{"kind": "seed_read"}, {"kind": "tool_call", "tool": "read", "args": ["<project>/note.txt"]},
                                     {"kind": "tool_result", "tool": "time_now", "result": "<moment>"}])
            # The trace is taken, so the next engine's run is read alone.
            self.assertIsNone(both_engines.trace_events(Path(tmp) / "interpreter"))

    def test_a_refusal_is_held_without_its_line(self):
        said = "error: `--target=native` refused: program calls tool `f` - pass a library (in `main`, line 3). Run without `--target` to fall back to the interpreter."
        reason = both_engines.PLACE.sub("", both_engines.one_line(both_engines.REFUSED.search(said)[1]))
        self.assertEqual(reason, "program calls tool `f` - pass a library")


class Lists(unittest.TestCase):
    def complaints(self, results, **lists):
        with tempfile.TemporaryDirectory() as tmp:
            for name, text in lists.items():
                (Path(tmp) / f"{name}.txt").write_text(text, encoding="utf-8")
            with patch.object(both_engines, "LISTS", Path(tmp)):
                return both_engines.complaints(results)

    def test_lists_that_say_what_happens_pass(self):
        results = {"a.cor": ("agree", ""), "b.cor": ("refused", "calls a tool"), "c.cor": ("no answer", "needs a key"), "d.cor": ("differ", "printed 1, 2")}
        self.assertEqual([], self.complaints(results, native_refusals="# why\nb.cor: calls a tool\n", no_answer="c.cor: needs a key\n",
                                             known_differences="d.cor: printed 1, 2\n"))

    def test_a_new_refusal_difference_or_program_with_no_answer_fails(self):
        for outcome, said in (("refused", "native_refusals.txt"), ("no answer", "no_answer.txt"), ("differ", "known_differences.txt")):
            problems = self.complaints({"new.cor": (outcome, "why")})
            self.assertEqual(1, len(problems), outcome)
            self.assertIn(said, problems[0])
            self.assertIn("new.cor: why", problems[0])

    def test_a_line_that_no_longer_holds_fails_so_a_list_only_shrinks(self):
        listed = "gone.cor: calls a tool\nfixed.cor: calls a tool\n"
        problems = self.complaints({"fixed.cor": ("agree", "")}, native_refusals=listed)
        self.assertEqual(2, len(problems))
        self.assertIn("the engines agree on it. Remove the line.", problems[0])
        self.assertIn("there is no such program. Remove the line.", problems[1])

    def test_a_program_refused_or_differing_in_another_way_fails(self):
        problems = self.complaints({"b.cor": ("refused", "holds a stream")}, native_refusals="b.cor: calls a tool\n")
        self.assertEqual(1, len(problems))
        self.assertIn("b.cor: holds a stream", problems[0])
        problems = self.complaints({"d.cor": ("differ", "they print different answers")}, known_differences="d.cor: native code records no trace\n")
        self.assertEqual(1, len(problems))
        self.assertIn("d.cor: they print different answers", problems[0])


class Finding(unittest.TestCase):
    def test_the_books_programs_are_the_ones_the_books_own_check_runs(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "docs/book").mkdir(parents=True)
            (root / "docs/book/01-start.md").write_text(
                "Prose\n```corvid\nagent main() -> Int:\n    return 1\n```\n"
                "```corvid\nserver s:\n    route GET \"/\" -> json Int:\n        return 1\n```\n"
                "```corvid-fragment\nagent main()\n```\n"
                "```corvid\nagent main(name: String) -> String:\n    return name\n```\n", encoding="utf-8")
            (root / "examples/shop/src").mkdir(parents=True)
            (root / "examples/shop/corvid.toml").write_text("", encoding="utf-8")
            (root / "examples/shop/src/main.cor").write_text("agent main(n: Int, name: String) -> Int:\n    return n\n", encoding="utf-8")
            (root / "examples/shop/src/helpers.cor").write_text("agent helper() -> Int:\n    return 1\n", encoding="utf-8")
            (root / "examples/alone.cor").write_text("agent main() -> Int:\n    return 1\n", encoding="utf-8")
            programs, others = both_engines.every_program(root)
            self.assertEqual([program.name for program in programs],
                             ["docs/book/01-start.md program 1", "docs/book/01-start.md program 3", "examples/alone.cor", "examples/shop/src/main.cor"])
            self.assertEqual(2, others)
            folder = root / "laid-out"
            folder.mkdir()
            (root / "std").mkdir()
            (root / "std/rag.cor").write_text("", encoding="utf-8")
            home = folder / "examples/shop"
            self.assertEqual((home, "src/main.cor", ["1", "example"]), programs[3].lay_out("corvid", folder, {}))
            self.assertTrue((home / "corvid.toml").is_file() and (home / "src/helpers.cor").is_file())
            # An example reaches the standard modules by a path from itself.
            self.assertTrue((home / "../../std/rag.cor").is_file())


if __name__ == "__main__":
    unittest.main()
