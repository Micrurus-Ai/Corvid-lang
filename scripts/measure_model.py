"""The model in the measure of actions against screenshots: one conversation
with it, what each call cost, and the spending limit.

Used by `measure_actions_against_screenshots.py`. The provider is reached
through one function, `create`, with the Messages API's parameters; the
harness passes the Anthropic SDK's `client.messages.create`, and the tests
and `--scripted` pass a stand-in that answers in the same shape. Nothing
here calls a model on its own.
"""
from __future__ import annotations

import base64
import json

# US dollars per million tokens, input and output, on the Claude API.
# Read on 2026-12-12; check them against the provider's price page before a
# billed run, because a wrong price makes the spending limit wrong.
PRICES = {
    "claude-opus-5-5": (4.00, 20.00),
    "claude-sonnet-5-5": (2.00, 10.00),
    "claude-haiku-5-5": (0.10, 0.50),
    "claude-fable-5-2": (8.00, 40.00),
}

# The most a single reply may be. Both arms get the same.
MAX_TOKENS = 4096
# Room for what one turn adds to the conversation (tool results, a picture)
# when the next call's cost is estimated before it is made.
TURN_GROWTH_TOKENS = 12_000

FOR_ACTIONS = (
    "You are an assistant acting for a person on their project board. You are given tools the board offers. "
    "Use them to do what the person asks, then reply with one short sentence saying what you did. "
    "Each tool's input schema says exactly what to send."
)
FOR_SCREENSHOTS = (
    "You are an assistant acting for a person on their project board. The board is open in a browser window, "
    "which you can see and use through the computer tools. "
    "Do what the person asks, then reply with one short sentence saying what you did."
)


class LimitReached(Exception):
    """The next call could take the total over the spending limit."""


class Refused(Exception):
    """The model ended a turn in a way the run cannot continue from."""


class Spend:
    """What has been spent, and the limit it may not pass."""

    def __init__(self, model: str, limit_usd: float, prices: tuple[float, float] | None = None):
        # `prices` is for a stand-in, which costs nothing; a model's come from PRICES.
        if prices is None and model not in PRICES:
            raise ValueError(f"no price is recorded for `{model}`; add it to PRICES in measure_model.py from the provider's price page")
        if not limit_usd > 0:
            raise ValueError("the spending limit must be more than zero")
        self.model, self.limit_usd, self.spent_usd = model, limit_usd, 0.0
        self.price_in, self.price_out = prices or PRICES[model]

    def cost(self, tokens_in: int, tokens_out: int) -> float:
        return (tokens_in * self.price_in + tokens_out * self.price_out) / 1_000_000

    def before_a_call(self, last_tokens_in: int):
        """Stop before a call whose worst case could pass the limit: the
        conversation so far, grown by a turn, and a reply of full length."""
        worst = self.cost(last_tokens_in + TURN_GROWTH_TOKENS, MAX_TOKENS)
        if self.spent_usd + worst > self.limit_usd:
            raise LimitReached(f"stopped before a call that could cost ${worst:.4f}: ${self.spent_usd:.4f} of the ${self.limit_usd:.2f} limit is spent")

    def after_a_call(self, tokens_in: int, tokens_out: int) -> float:
        cost = self.cost(tokens_in, tokens_out)
        self.spent_usd += cost
        return cost


def plain(block) -> dict:
    """A content block as a dict, whether the SDK's object or already one."""
    return block if isinstance(block, dict) else block.model_dump()


def read(reply, name: str):
    return reply[name] if isinstance(reply, dict) else getattr(reply, name)


class Conversation:
    """One conversation with the model about one task. The history is only
    ever added to, and the model's own content is sent back unchanged."""

    def __init__(self, create, spend: Spend, system: str, tools: list, instruction: str, toolset: str | None):
        self.create, self.spend, self.system, self.tools, self.toolset = create, spend, system, tools, toolset
        self.messages = [{"role": "user", "content": instruction}]
        self.pending: list[str] = []
        self.calls = self.tokens_in = self.tokens_out = 0
        self.cost_usd = 0.0
        self.last_in = 0

    def next(self, results: list | None) -> dict:
        """Give the model the results of its last calls; get its next calls,
        or `done` with what it said."""
        if results is not None:
            self.messages.append({"role": "user", "content": [self.result_block(use, result) for use, result in zip(self.pending, results)]})
        self.spend.before_a_call(self.last_in)
        reply = self.create(model=self.spend.model, max_tokens=MAX_TOKENS, system=self.system, tools=self.tools, messages=self.messages)
        usage = read(reply, "usage")
        used_in = sum(int(read(usage, name) or 0) for name in ("input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens") if has(usage, name))
        used_out = int(read(usage, "output_tokens"))
        self.calls += 1
        self.tokens_in += used_in
        self.tokens_out += used_out
        self.last_in = used_in + used_out
        self.cost_usd += self.spend.after_a_call(used_in, used_out)
        content = read(reply, "content")
        self.messages.append({"role": "assistant", "content": content})
        blocks = [plain(block) for block in content]
        stop = read(reply, "stop_reason")
        said = " ".join(block["text"] for block in blocks if block["type"] == "text").strip()
        if stop == "end_turn":
            return {"done": said}
        if stop != "tool_use":
            raise Refused(f"the model stopped with `{stop}`" + (f": {said}" if said else ""))
        uses = [block for block in blocks if block["type"] == "tool_use"]
        self.pending = [use["id"] for use in uses]
        return {"calls": [{"name": use["name"], "input": use["input"]} for use in uses]}

    def result_block(self, use_id: str, result: dict) -> dict:
        if "image" in result:
            content = [{"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": base64.b64encode(result["image"]).decode()}}]
        else:
            content = [{"type": "text", "text": result["text"] if "text" in result else json.dumps(result.get("json"))}]
        block = {"type": "tool_result", "tool_use_id": use_id, "content": content}
        if result.get("error"):
            block["is_error"] = True
        if self.toolset:
            # A result of a toolset member's call is refused without the toolset's name.
            block["toolset_name"] = self.toolset
        return block


def has(usage, name: str) -> bool:
    return name in usage if isinstance(usage, dict) else getattr(usage, name, None) is not None


def tools_for_actions(listed: list[dict]) -> list[dict]:
    """The board's tools, as `/mcp` lists them, in the form the model is given."""
    return [{"name": tool["name"], "description": tool.get("description", ""), "input_schema": tool["inputSchema"]} for tool in listed]


TOOLS_FOR_SCREENSHOTS = [{"type": "computer_toolset_20260801"}]
SCREEN_TOOLSET = "computer"
