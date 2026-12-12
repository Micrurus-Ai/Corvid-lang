"""Tests of the measure's own rules: how a run is judged, limited and reported.

    python scripts/test_measure_actions_against_screenshots.py

These need no board, browser or model. The whole harness is exercised by
`measure_actions_against_screenshots.py --scripted`.
"""
import contextlib
import io
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import measure_actions_against_screenshots as measure  # noqa: E402

START = {"Plan the release": "Planned", "Write the first issue": "Planned", "Review the changes": "InProgress"}
ONE, SELECTED, SEVERAL = measure.TASKS


class Judging(unittest.TestCase):
    def test_the_board_the_task_asks_for_is_finished(self):
        end = dict(START, **{"Write the first issue": "Done"})
        self.assertEqual(measure.judge(ONE, START, end), "")

    def test_a_card_left_where_it_was_is_not_finished(self):
        self.assertIn("`Write the first issue` is in Planned, not Done", measure.judge(ONE, START, START))

    def test_moving_a_card_nobody_asked_for_is_not_finished(self):
        end = dict(START, **{"Write the first issue": "Done", "Plan the release": "Done"})
        self.assertIn("`Plan the release` is in Done, not Planned", measure.judge(ONE, START, end))

    def test_a_card_that_is_gone_or_new_is_not_finished(self):
        end = {"Write the first issue": "Done", "Review the changes": "InProgress", "Another": "Planned"}
        said = measure.judge(ONE, START, end)
        self.assertIn("`Plan the release` is in no column", said)
        self.assertIn("`Another` appeared", said)

    def test_every_planned_card_means_every_one_and_no_other(self):
        self.assertEqual(sorted(measure.targets(SEVERAL, START)), [("Plan the release", "InProgress"), ("Write the first issue", "InProgress")])
        self.assertEqual(measure.targets(SEVERAL, {"Review the changes": "InProgress"}), [])


class Forever:
    """An assistant that never says it is done."""

    def next(self, _):
        return {"tool": "read_board", "arguments": {}}


class FakeBoard:
    def __init__(self):
        self.calls = 0

    def mcp(self, method, **_):
        if method == "tools/list":
            return {"result": {"tools": [{"name": "read_board"}]}}
        self.calls += 1
        return {"result": {"structuredContent": {"status": "done", "result": {"cards": []}}}}


class Limits(unittest.TestCase):
    def test_a_run_stops_at_the_step_limit_and_says_so(self):
        board, run = FakeBoard(), measure.Run("actions", ONE.name, ONE.instruction, True)
        measure.run_with_actions(board, ONE, Forever(), run)
        self.assertEqual((run.steps, board.calls), (ONE.step_limit, ONE.step_limit))
        self.assertIn(f"limit of {ONE.step_limit} steps", run.why_not)

    def test_both_arms_have_the_same_tasks_instructions_and_limits(self):
        # One list of tasks serves both arms; there is no second copy to drift.
        self.assertEqual(len({task.name for task in measure.TASKS}), 3)
        self.assertTrue(all(task.step_limit > 0 and task.instruction.endswith(".") for task in measure.TASKS))


class Reporting(unittest.TestCase):
    def runs(self, scripted):
        ok = measure.Run("actions", ONE.name, ONE.instruction, scripted, finished=True, seconds=1.0, model_calls=3, steps=2, confirmations=1)
        failed = measure.Run("screenshots", ONE.name, ONE.instruction, scripted, why_not="stopped at the limit of 12 steps", steps=12)
        return [ok, failed]

    def test_a_scripted_run_is_never_reported_as_a_measurement(self):
        said = measure.report(self.runs(True))
        self.assertIn("Scripted run: not a measurement.", said)
        self.assertNotIn("Scripted run", measure.report(self.runs(False)))

    def test_failures_are_reported_beside_successes(self):
        said = measure.report(self.runs(True))
        self.assertIn("| move one card | actions | 1 of 1 |", said)
        self.assertIn("| move one card | screenshots | 0 of 1 |", said)
        self.assertIn("- move one card, screenshots: stopped at the limit of 12 steps", said)
        self.assertIn("\"Move the card 'Write the first issue' to Done.\"", said)

    def test_nothing_is_run_with_a_model_yet(self):
        with contextlib.redirect_stderr(io.StringIO()) as said:
            self.assertEqual(measure.main(["--cli", "corvid"]), 2)
        self.assertIn("Only --scripted is built", said.getvalue())


if __name__ == "__main__":
    unittest.main()
