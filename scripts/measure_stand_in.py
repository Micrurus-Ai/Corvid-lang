"""A script that answers as the model's provider does, for the measure of
actions against screenshots.

`--scripted` and the tests put these in the provider's place. Each one
knows the task and makes the right calls, in the Messages API's shape:
`tool_use` blocks, a stop reason and token counts. They test the harness,
the conversation and the spending limit. Their numbers are not a
measurement: a model has to work out what these are told.
"""
from __future__ import annotations

import json


def reply(blocks: list[dict], stop: str, messages: list) -> dict:
    """A reply in the provider's shape. The token counts are a rough count
    of the conversation's size, enough to exercise the accounting."""
    return {
        "content": blocks,
        "stop_reason": stop,
        "usage": {"input_tokens": len(json.dumps(messages, default=str)) // 4, "output_tokens": 40 * max(1, len(blocks))},
    }


def uses(calls: list[tuple[str, dict]], turn: int, toolset: str | None = None) -> list[dict]:
    blocks = []
    for number, (name, given) in enumerate(calls):
        block = {"type": "tool_use", "id": f"toolu_scripted_{turn}_{number}", "name": name, "input": given}
        if toolset:
            block["toolset_name"] = toolset
        blocks.append(block)
    return blocks


class CallsTheActions:
    """Reads the board, then makes every move the task asks for in one turn."""

    def __init__(self, moves_for):
        # `moves_for(rows)` gives the moves as (card row, column to move to).
        self.moves_for, self.turn = moves_for, 0

    def __call__(self, *, messages, **_):
        self.turn += 1
        if self.turn == 1:
            return reply(uses([("read_board", {})], self.turn), "tool_use", messages)
        if self.turn == 2:
            read = json.loads(messages[-1]["content"][0]["content"][0]["text"])
            moves = [
                # The tool's input schema asks for a choice as an object naming its variant.
                ("move_card", {"card": row["id"], "to": {"variant": to}, "position": row["position"], "revision": row["revision"]})
                for row, to in self.moves_for(read["result"]["cards"])
            ]
            if moves:
                return reply(uses(moves, self.turn), "tool_use", messages)
        return reply([{"type": "text", "text": "Moved."}], "end_turn", messages)


class ClicksTheScreen:
    """Looks once, then clicks each card's move button, scrolling to it
    when it is off the screen. A model sees only the picture; this script
    asks the page where a button is, which is one more reason its run is
    not a measurement."""

    def __init__(self, where_is, remaining: list[tuple[str, str]], height: int):
        # `where_is(title, column)` gives the middle of that card's move button, as (x, y).
        self.where_is, self.remaining, self.height, self.turn = where_is, list(remaining), height, 0

    def __call__(self, *, messages, **_):
        self.turn += 1
        if self.turn == 1:
            return reply(uses([("screenshot", {})], self.turn, "computer"), "tool_use", messages)
        if not self.remaining:
            return reply([{"type": "text", "text": "Moved."}], "end_turn", messages)
        title, to = self.remaining[0]
        x, y = self.where_is(title, to)
        if y < 0 or y > self.height:
            clicks = max(1, round(abs(y - self.height / 2) / 100))
            call = ("scroll", {"coordinate": [640, self.height // 2], "scroll_direction": "down" if y > 0 else "up", "scroll_amount": clicks})
        else:
            self.remaining.pop(0)
            call = ("left_click", {"coordinate": [round(x), round(y)]})
        return reply(uses([call], self.turn, "computer"), "tool_use", messages)
