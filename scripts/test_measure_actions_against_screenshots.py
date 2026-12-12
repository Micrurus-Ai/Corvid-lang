"""Tests of the measure's own rules: how a run is judged, limited, paid for and reported.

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
import measure_model  # noqa: E402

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


def free() -> measure_model.Spend:
    return measure_model.Spend("scripted", float("inf"), prices=(0.0, 0.0))


def asks_forever(*, messages, **_):
    """A provider whose model never says it is done."""
    return {"content": [{"type": "tool_use", "id": f"toolu_{len(messages)}", "name": "read_board", "input": {}}], "stop_reason": "tool_use", "usage": {"input_tokens": 1000, "output_tokens": 100}}


def conversation(create, spend, toolset=None):
    return measure_model.Conversation(create, spend, "system", [], ONE.instruction, toolset)


class Limits(unittest.TestCase):
    def test_a_run_stops_at_the_step_limit_and_says_so(self):
        run, carried = measure.Run("actions", ONE.name, ONE.instruction, True), []
        measure.follow(run, ONE, conversation(asks_forever, free()), lambda name, given: carried.append(name) or {"json": {}})
        self.assertEqual((run.steps, len(carried)), (ONE.step_limit, ONE.step_limit))
        self.assertIn(f"limit of {ONE.step_limit} steps", run.why_not)
        self.assertEqual((run.model_calls, run.tokens_in), (ONE.step_limit + 1, 1000 * (ONE.step_limit + 1)))

    def test_the_spending_limit_stops_before_the_call_that_could_pass_it(self):
        spend = measure_model.Spend("claude-opus-5-5", 0.30)
        talk = conversation(asks_forever, spend)
        with self.assertRaises(measure_model.LimitReached) as stopped:
            results = None
            for _ in range(100):
                talk.next(results)
                results = [{"json": {}}]
        self.assertLessEqual(spend.spent_usd, 0.30)
        self.assertGreater(talk.calls, 0)
        self.assertIn("of the $0.30 limit is spent", str(stopped.exception))
        # What was spent is what the replies reported, at the model's prices.
        self.assertAlmostEqual(spend.spent_usd, talk.calls * (1000 * 4.00 + 100 * 20.00) / 1_000_000)
        self.assertAlmostEqual(talk.cost_usd, spend.spent_usd)

    def test_a_limit_too_small_for_one_call_makes_no_call(self):
        made = []
        talk = conversation(lambda **given: made.append(given) or asks_forever(**given), measure_model.Spend("claude-opus-5-5", 0.01))
        with self.assertRaises(measure_model.LimitReached):
            talk.next(None)
        self.assertEqual(made, [])

    def test_a_model_without_a_recorded_price_and_a_limit_of_nothing_are_refused(self):
        with self.assertRaisesRegex(ValueError, "no price is recorded for `some-model`"):
            measure_model.Spend("some-model", 5.0)
        with self.assertRaisesRegex(ValueError, "more than zero"):
            measure_model.Spend("claude-opus-5-5", 0.0)

    def test_both_arms_have_the_same_tasks_instructions_and_limits(self):
        # One list of tasks serves both arms; there is no second copy to drift.
        self.assertEqual(len({task.name for task in measure.TASKS}), 3)
        self.assertTrue(all(task.step_limit > 0 and task.instruction.endswith(".") for task in measure.TASKS))


class Talking(unittest.TestCase):
    def two_calls(self, **given):
        self.sent.append(given)
        if len(self.sent) == 1:
            blocks = [{"type": "thinking", "thinking": "", "signature": "kept"}] + [{"type": "tool_use", "id": f"toolu_{n}", "name": name, "input": {}, "toolset_name": "computer"} for n, name in enumerate(["screenshot", "left_click"])]
            return {"content": blocks, "stop_reason": "tool_use", "usage": {"input_tokens": 10, "output_tokens": 5, "cache_read_input_tokens": 7}}
        return {"content": [{"type": "text", "text": "Moved the card."}], "stop_reason": "end_turn", "usage": {"input_tokens": 20, "output_tokens": 5}}

    def test_each_call_gets_its_own_result_and_the_history_is_only_added_to(self):
        self.sent = []
        talk = conversation(self.two_calls, free(), "computer")
        turn = talk.next(None)
        self.assertEqual([call["name"] for call in turn["calls"]], ["screenshot", "left_click"])
        first = [dict(message) for message in talk.messages]
        self.assertEqual(talk.next([{"image": b"png"}, {"text": "missed", "error": True}]), {"done": "Moved the card."})
        # The model's own content goes back unchanged, thinking block included.
        self.assertEqual(talk.messages[:2], first)
        self.assertEqual(talk.messages[1]["content"][0], {"type": "thinking", "thinking": "", "signature": "kept"})
        picture, missed = talk.messages[2]["content"]
        self.assertEqual((picture["tool_use_id"], picture["toolset_name"], picture["content"][0]["type"]), ("toolu_0", "computer", "image"))
        self.assertEqual(picture["content"][0]["source"], {"type": "base64", "media_type": "image/png", "data": "cG5n"})
        self.assertEqual((missed["tool_use_id"], missed["toolset_name"], missed["is_error"]), ("toolu_1", "computer", True))
        # Tokens read from a cache are counted as input.
        self.assertEqual((talk.calls, talk.tokens_in, talk.tokens_out), (2, 37, 10))
        self.assertEqual(self.sent[0]["model"], "scripted")
        self.assertEqual(self.sent[0]["max_tokens"], measure_model.MAX_TOKENS)

    def test_a_result_of_a_board_tool_carries_no_toolset_name(self):
        block = conversation(asks_forever, free()).result_block("toolu_1", {"json": {"status": "done"}})
        self.assertNotIn("toolset_name", block)
        self.assertEqual(block["content"], [{"type": "text", "text": '{"status": "done"}'}])

    def test_a_refusal_or_a_cut_off_reply_ends_the_run_with_its_reason(self):
        for stop in ("refusal", "max_tokens"):
            create = lambda **_: {"content": [{"type": "text", "text": "partly"}], "stop_reason": stop, "usage": {"input_tokens": 1, "output_tokens": 1}}
            with self.assertRaisesRegex(measure_model.Refused, f"`{stop}`: partly"):
                conversation(create, free()).next(None)

    def test_the_boards_tools_are_given_with_their_own_descriptions_and_schemas(self):
        listed = [{"name": "move_card", "description": "Move a project card.", "inputSchema": {"type": "object"}}]
        self.assertEqual(measure_model.tools_for_actions(listed), [{"name": "move_card", "description": "Move a project card.", "input_schema": {"type": "object"}}])
        self.assertEqual(measure_model.TOOLS_FOR_SCREENSHOTS, [{"type": "computer_toolset_20260801"}])


class SlowPage:
    """A page whose click sets off a request that takes a while, after
    which its content changes: what a page that updates itself does."""

    def __init__(self, contents: list[str], request_ends_at: int):
        self.contents, self.request_ends_at, self.polls, self.handlers = contents, request_ends_at, 0, {}

    def on(self, event, handler):
        self.handlers[event] = handler

    def wait_for_timeout(self, _):
        self.polls += 1
        if self.polls == self.request_ends_at:
            self.handlers["requestfinished"](self.request)

    def content(self):
        return self.contents[min(self.polls, len(self.contents) - 1)]

    def click(self):
        self.request = type("Request", (), {"resource_type": "fetch"})()
        self.handlers["request"](self.request)


class Settling(unittest.TestCase):
    def setUp(self):
        self.quiet = measure.Screen.QUIET_SECONDS
        measure.Screen.QUIET_SECONDS = 0.0

    def tearDown(self):
        measure.Screen.QUIET_SECONDS = self.quiet

    def test_the_screen_waits_for_the_request_and_then_for_the_content_to_stop_changing(self):
        # The content is unchanged while the request is under way, changes
        # when it ends at the sixth look, and is the same from then on.
        page = SlowPage(["before"] * 6 + ["after"], request_ends_at=6)
        screen = measure.Screen(page)
        page.click()
        screen.settle()
        self.assertEqual(page.content(), "after")
        self.assertGreaterEqual(page.polls, 7, "the screen stopped waiting while the request was under way")

    def test_a_stream_the_page_keeps_open_is_not_waited_for(self):
        page = SlowPage(["same"], request_ends_at=10_000)
        screen = measure.Screen(page)
        page.handlers["request"](type("Request", (), {"resource_type": "eventsource"})())
        screen.settle()
        self.assertLess(page.polls, 10)

    def test_a_page_that_never_goes_quiet_is_given_up_on(self):
        measure.Screen.LONGEST_WAIT_SECONDS, longest = 0.05, measure.Screen.LONGEST_WAIT_SECONDS
        try:
            page = SlowPage([str(number) for number in range(100_000)], request_ends_at=10_000_000)
            measure.Screen(page).settle()
        finally:
            measure.Screen.LONGEST_WAIT_SECONDS = longest


class Reporting(unittest.TestCase):
    def runs(self, scripted):
        ok = measure.Run("actions", ONE.name, ONE.instruction, scripted, finished=True, seconds=1.0, model_calls=3, steps=2, confirmations=1, cost_usd=0.0123)
        failed = measure.Run("screenshots", ONE.name, ONE.instruction, scripted, why_not="stopped at the limit of 12 steps", steps=12)
        return [ok, failed]

    def test_a_scripted_run_is_never_reported_as_a_measurement(self):
        said = measure.report(self.runs(True))
        self.assertIn("Scripted run: not a measurement.", said)
        with_a_model = measure.report(self.runs(False), "claude-opus-5-5", 1.5)
        self.assertNotIn("Scripted run", with_a_model)
        self.assertIn("Model: `claude-opus-5-5`, the same in both arms.", with_a_model)
        self.assertIn("Spent: $1.50.", with_a_model)

    def test_failures_are_reported_beside_successes(self):
        said = measure.report(self.runs(True))
        self.assertIn("| move one card | actions | 1 of 1 |", said)
        self.assertIn("| 0.0123 |", said)
        self.assertIn("| move one card | screenshots | 0 of 1 |", said)
        self.assertIn("- move one card, screenshots: stopped at the limit of 12 steps", said)
        self.assertIn("\"Move the card 'Write the first issue' to Done.\"", said)
        self.assertIn("What this does not show", said)

    def test_a_run_stopped_by_the_limit_says_so_at_the_top(self):
        said = measure.report(self.runs(False), "claude-opus-5-5", 0.3, "The spending limit: stopped.")
        self.assertIn("**Stopped early.** The spending limit: stopped.", said)

    def test_a_model_is_never_run_without_a_stated_limit(self):
        for arguments in (["--cli", "corvid"], ["--cli", "corvid", "--model", "claude-opus-5-5"], ["--cli", "corvid", "--model", "claude-opus-5-5", "--limit-usd", "5"], ["--cli", "corvid", "--scripted", "--model", "claude-opus-5-5"]):
            with contextlib.redirect_stderr(io.StringIO()) as said, self.assertRaises(SystemExit) as stopped:
                measure.main(arguments)
            self.assertEqual(stopped.exception.code, 2, arguments)
            self.assertTrue("--limit-usd" in said.getvalue() or "--scripted" in said.getvalue(), said.getvalue())


class TheWorkflow(unittest.TestCase):
    """The workflow that runs the measure with a real model spends money."""

    def setUp(self):
        self.text = (Path(__file__).resolve().parents[1] / ".github/workflows/measure-actions-against-screenshots.yml").read_text(encoding="utf-8")
        self.triggers = self.text.split("on:", 1)[1].split("permissions:", 1)[0]

    def test_only_a_person_starts_it(self):
        self.assertIn("workflow_dispatch:", self.triggers)
        for other in ("push:", "pull_request:", "schedule:", "workflow_run:", "workflow_call:"):
            self.assertNotIn(other, self.triggers)

    def test_the_model_and_the_limit_are_asked_for_and_have_no_default(self):
        for name in ("model", "limit_usd"):
            asked = self.triggers.split(f"      {name}:", 1)[1].split("      pilot:", 1)[0].split("      limit_usd:", 1)[0]
            self.assertIn("required: true", asked, name)
            self.assertNotIn("default:", asked, name)
        self.assertIn('--limit-usd "$LIMIT_USD"', self.text)

    def test_it_publishes_nothing(self):
        self.assertIn("contents: read", self.text)
        self.assertNotIn("contents: write", self.text)


if __name__ == "__main__":
    unittest.main()
