"""Use the starter board's composer with a real model, and check what it did.

    ANTHROPIC_API_KEY=... python scripts/try_board_with_a_live_model.py --cli PATH_TO_CORVID --model MODEL

The board made by `corvid new board` answers from recorded answers, so its
tests never ask a model. This makes the board, sets `answers = "live"`,
serves it with the model named, and writes a handful of messages in the
composer the way a person would: a goal to plan, cards to add, the selected
card to move, three cards named in one sentence to move to two columns, a
card to move back, and a question. After each it reads the board and
checks that the right thing happened, through the board's own actions.

It calls a paid API: at most one model call for each message here, and one
more for the plan, so about eleven small calls. It prints each message, the
reply and whether the board ended as it should, and fails if one did not.
The key is read by `corvid serve` from the environment and is never
printed.
"""
from __future__ import annotations

import argparse
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

sys.path.insert(0, str(Path(__file__).resolve().parent))

import measure_actions_against_screenshots as board_harness  # noqa: E402
import write_board_starter_answers as starter_answers  # noqa: E402

SEEDED = "Review the changes"


def reply_to(board: board_harness.Board, message: str) -> str:
    return str(board.act("ask", {"message": message}))


def why_no_answer(cli: Path, model: str) -> str:
    """What the model call itself says when asked one message directly.

    The board answers "could not answer" for any failure, as an
    application should to a person. To find a fault, this asks the same
    prompt from a program that does not catch the error, and returns what
    `corvid run` printed. A provider's key never appears in it: Corvid does
    not print keys, and any line holding one of the environment's key
    values is dropped all the same.
    """
    with TemporaryDirectory() as home:
        board_harness.corvid(cli, Path(home), "new", "board")
        project = Path(home) / "board"
        settings = project / "corvid.toml"
        settings.write_text(settings.read_text(encoding="utf-8").replace('answers = "recorded"', 'answers = "live"'), encoding="utf-8")
        source = project / "src/main.cor"
        text = source.read_text(encoding="utf-8")
        start = text.index("agent main() -> String:")
        source.write_text(text[:start] + 'agent main() -> String:\n    step = next_step("Add a card to book the venue", None)\n    return "answered"\n', encoding="utf-8")
        board_harness.corvid(cli, project, "migrate", "up")
        environment = dict(os.environ, CORVID_MODEL=model)
        environment.pop("CORVID_ANSWERS", None)
        ran = subprocess.run([str(cli), "run", "src/main.cor", "--target", "interp"], cwd=project, env=environment, capture_output=True, text=True)
        secrets = [value for name, value in os.environ.items() if name.endswith("_API_KEY") and value]
        lines = [line for line in (ran.stdout + ran.stderr).splitlines() if not any(secret in line for secret in secrets)]
        return "\n".join(lines[-12:])


def try_board(cli: Path, model: str) -> list[tuple[str, str, bool, str]]:
    """Each message, the reply, whether the board ended as it should, and what was looked for."""
    tried: list[tuple[str, str, bool, str]] = []
    with TemporaryDirectory() as home:
        board_harness.corvid(cli, Path(home), "new", "board")
        project = Path(home) / "board"
        board_harness.corvid(cli, project, "migrate", "up")
        board_harness.corvid(cli, project, "run", "src/main.cor", "--target", "interp")
        settings = project / "corvid.toml"
        text = settings.read_text(encoding="utf-8")
        if 'answers = "recorded"' not in text:
            raise RuntimeError("a new board's corvid.toml no longer says `answers = \"recorded\"`")
        settings.write_text(text.replace('answers = "recorded"', 'answers = "live"'), encoding="utf-8")
        environment = dict(os.environ, CORVID_MODEL=model)
        environment.pop("CORVID_ANSWERS", None)
        served = subprocess.Popen([str(cli), "serve", "--dev-sign-in", "--listen", "127.0.0.1:0"], cwd=project, env=environment, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        try:
            url = next(line.split("listening on ", 1)[1].strip() for line in served.stdout if line.startswith("corvid serve: listening on "))
            board = board_harness.Board(url)

            def step(message: str, looked_for: str, held) -> None:
                before = board.cards()
                reply = reply_to(board, message)
                after = board.cards()
                tried.append((message, reply, bool(held(before, after, reply)), looked_for))

            def added(before: dict, after: dict) -> list[str]:
                return [title for title in after if title not in before]

            planned: list[str] = []

            def a_plan(before: dict, after: dict, reply: str) -> bool:
                planned.extend(added(before, after))
                return 3 <= len(planned) <= 6 and all(after[title] == "Planned" for title in planned)

            step("Plan the launch of a weekly newsletter", "three to five new cards, all Planned", a_plan)
            # Cards said by where they stand, not by name: the seeded card heads
            # the Planned column and the planned ones follow it in order.
            step(starter_answers.BY_PLACE, "`Plan the release` is in Done, the first two planned cards are in InProgress and the third is in Done, and no card was added",
                 lambda before, after, reply: len(planned) >= 3 and len(after) == len(before) and after.get("Plan the release") == "Done"
                 and after.get(planned[0]) == "InProgress" and after.get(planned[1]) == "InProgress" and after.get(planned[2]) == "Done")
            step("Add a card to book the venue", "one new card whose title mentions the venue",
                 lambda before, after, reply: len(added(before, after)) == 1 and "venue" in added(before, after)[0].lower())
            step("please add: send the invoices on friday", "one new card about invoices",
                 lambda before, after, reply: len(added(before, after)) == 1 and "invoice" in added(before, after)[0].lower())
            board.act("select_card", {"card": 2})
            step("Move this one to Done", f"`{SEEDED}` is in Done and nothing else changed",
                 lambda before, after, reply: after.get(SEEDED) == "Done" and {t: c for t, c in after.items() if t != SEEDED} == {t: c for t, c in before.items() if t != SEEDED})
            def column_of(cards: dict, word: str) -> str | None:
                return next((column for title, column in cards.items() if word in title.lower()), None)

            step("Start the venue booking and the invoices. The release plan is done.", "the venue and invoices cards are in InProgress, `Plan the release` is in Done, and no card was added",
                 lambda before, after, reply: len(after) == len(before) and column_of(after, "venue") == "InProgress" and column_of(after, "invoice") == "InProgress" and after.get("Plan the release") == "Done")
            step("actually it's not finished, put it back in progress", f"`{SEEDED}` is in InProgress",
                 lambda before, after, reply: before.get(SEEDED) == "Done" and after.get(SEEDED) == "InProgress" and len(after) == len(before))
            step("this is done now", f"`{SEEDED}` is in Done",
                 lambda before, after, reply: before.get(SEEDED) == "InProgress" and after.get(SEEDED) == "Done" and len(after) == len(before))
            step("What is this card about?", "a reply in words, and the board unchanged",
                 lambda before, after, reply: after == before and len(reply.strip()) > 3 and "could not answer" not in reply)
            step("thanks!", "a reply in words, and the board unchanged",
                 lambda before, after, reply: after == before and len(reply.strip()) > 0 and "could not answer" not in reply)
        finally:
            served.terminate()
    return tried


def main(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(description="Use the starter board's composer with a real model, and check what it did.")
    parser.add_argument("--cli", type=Path, required=True, help="the corvid command to use")
    parser.add_argument("--model", required=True, help="the model `corvid serve` asks, as CORVID_MODEL takes it")
    parser.add_argument("--out", type=Path, help="also write the results there, as Markdown")
    options = parser.parse_args(arguments)
    if not any(os.environ.get(name) for name in ("ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY", "GOOGLE_API_KEY")):
        print("no provider key is set, so no model was called", file=sys.stderr)
        return 2
    tried = try_board(options.cli.resolve(), options.model)
    lines = [f"The board's composer with `{options.model}`", "", "| Message | Reply | Looked for | Held |", "|---|---|---|---|"]
    for message, reply, held, looked_for in tried:
        shown = reply.replace("|", "/").replace("\n", " ")
        lines.append(f"| {message} | {shown[:160]} | {looked_for} | {'yes' if held else 'NO'} |")
    failed = [message for message, _, held, _ in tried if not held]
    lines += ["", f"{len(tried) - len(failed)} of {len(tried)} held."]
    if any("could not answer" in reply for _, reply, _, _ in tried):
        lines += ["", "Asked directly, without the board catching the failure, the model call said:", "", "```text", why_no_answer(options.cli.resolve(), options.model), "```"]
    print("\n".join(lines))
    if options.out:
        options.out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
