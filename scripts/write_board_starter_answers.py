"""Write the recorded answers the board starter ships for its composer.

    python scripts/write_board_starter_answers.py --cli PATH_TO_CORVID

The composer's prompt shows the model the whole board, so a recorded
answer belongs to one exact board. This brings a real board to each state
the starter's README, its tests and its demo film write a message in,
reads the board as the prompt will be given it, and writes the answer a
model gave for that message to `examples/project_board/answers/
next_step.jsonl`.

The answers are the steps live models gave for these messages
(`scripts/try_board_with_a_live_model.py`), written here by hand so the
starter runs with no key. Run this again whenever the prompt's text, the
board's seed or the plan's recorded answer changes; the board's tests fail
until it is.
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

sys.path.insert(0, str(Path(__file__).resolve().parent))

import measure_actions_against_screenshots as board_harness  # noqa: E402
import record_board_demo as beats  # noqa: E402

ANSWERS = Path(__file__).resolve().parent.parent / "examples/project_board/answers/next_step.jsonl"
LAUNCH = "Launch the newsletter"
ADD = "Add a card to book the venue"
MOVE_THIS = "Move this one to Done"
MOVE_FOUR = "Start the first issue and the sign-up page. The name and the release plan are done."
# Said to a live model only, right after a goal is planned: it names one
# card loosely and the rest by where they stand, reading down the Planned
# column. No answer is recorded for it, because which cards those are
# depends on what the model planned.
BY_PLACE = "The release plan's done. I've picked up the next two, and the one after that is finished too."
FOUR = {"Write the first issue": "InProgress", "Build the sign-up page": "InProgress", "Choose a name and a sender address": "Done", "Plan the release": "Done"}
PROMPT = (
    "A person is using a task board. Its cards, and the one they have selected, if any: {board}\n"
    "They write: {message}\n"
    "Answer with one step. Plan when they give a goal to break into cards. Add when they name one new card,\n"
    "with a short title, a label (Feature, Fix, Chore or Research) and an estimate in points from 1 to 13.\n"
    "Move when the message means cards belong in another column: give each card's id and where it goes.\n"
    "Say a short reply only when there is nothing to change on the board."
)


def written(value) -> str:
    """A value as a prompt is given it: compact JSON with its keys in order."""
    return json.dumps(value, separators=(",", ":"), sort_keys=True, ensure_ascii=False)


def variant(of: str, name: str, *fields) -> dict:
    return {"fields": list(fields), "tag": "variant", "type": of, "variant": name}


VENUE = {"label": variant("Label", "Chore"), "points": 2, "title": "Book the venue"}


def move(pairs: list[tuple[int, str]]) -> dict:
    return variant("Step", "Move", [{"card": card, "to": variant("Column", to)} for card, to in pairs])


class Starter:
    """A served starter board, brought to a state with its own actions."""

    def __init__(self, cli: Path, home: Path):
        board_harness.corvid(cli, home, "new", "board")
        self.project = home / "board"
        board_harness.corvid(cli, self.project, "migrate", "up")
        board_harness.corvid(cli, self.project, "run", "src/main.cor", "--target", "interp")
        self.served = subprocess.Popen([str(cli), "serve", "--dev-sign-in", "--listen", "127.0.0.1:0"], cwd=self.project, env=beats.environment(), stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        url = next(line.split("listening on ", 1)[1].strip() for line in self.served.stdout if line.startswith("corvid serve: listening on "))
        self.board = board_harness.Board(url)

    def asked(self, message: str) -> str:
        return PROMPT.format(board=written(self.board.act("read_board", {})), message=written(message))

    def id_of(self, title: str) -> int:
        return next(row["id"] for row in self.board.rows() if row["title"] == title)

    def close(self) -> None:
        self.served.terminate()


def answers(cli: Path) -> list[dict]:
    lines: list[dict] = []

    def record(starter: Starter, message: str, answer: dict) -> None:
        lines.append({"asked": starter.asked(message), "answer": answer})

    def with_and_without_a_selection(starter: Starter) -> None:
        record(starter, MOVE_THIS, move([]))
        seeded = starter.id_of(beats.ASKED_ABOUT)
        starter.board.act("select_card", {"card": seeded})
        record(starter, MOVE_THIS, move([(seeded, "Done")]))

    # A new board, as the README's sentences meet it.
    with TemporaryDirectory() as home:
        starter = Starter(cli, Path(home))
        try:
            record(starter, LAUNCH, variant("Step", "Plan", LAUNCH))
            record(starter, ADD, variant("Step", "Add", VENUE))
            with_and_without_a_selection(starter)
        finally:
            starter.close()

    # After the goal is planned, as the demo meets it.
    with TemporaryDirectory() as home:
        starter = Starter(cli, Path(home))
        try:
            starter.board.act("plan_goal", {"goal": LAUNCH})
            record(starter, MOVE_FOUR, move([(starter.id_of(title), to) for title, to in FOUR.items()]))
            record(starter, ADD, variant("Step", "Add", VENUE))
            with_and_without_a_selection(starter)
        finally:
            starter.close()

    # After the goal is planned and a card added, as the board's test meets it.
    with TemporaryDirectory() as home:
        starter = Starter(cli, Path(home))
        try:
            starter.board.act("plan_goal", {"goal": LAUNCH})
            starter.board.act("add_card", {"title": "Book the venue", "label": "Chore", "points": 2})
            with_and_without_a_selection(starter)
        finally:
            starter.close()
    return lines


def main(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(description="Write the recorded answers the board starter ships for its composer.")
    parser.add_argument("--cli", type=Path, required=True, help="the corvid command to use, built from this checkout")
    options = parser.parse_args(arguments)
    lines = answers(options.cli.resolve())
    ANSWERS.write_text("".join(json.dumps(line, ensure_ascii=False) + "\n" for line in lines), encoding="utf-8")
    print(f"wrote {len(lines)} answers to {ANSWERS}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
