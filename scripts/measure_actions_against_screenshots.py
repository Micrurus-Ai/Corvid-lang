"""Measure an assistant using a board's declared actions against one using screenshots.

    python scripts/measure_actions_against_screenshots.py --cli PATH_TO_CORVID --scripted

The same tasks, on the board `corvid new board` makes, done once through
the actions the board offers at `/mcp` and once by looking at pictures of
the page and clicking (docs/proposals/measure-actions-against-screenshots.md).
Each run gets a new board, is checked against the board's cards afterwards,
and is written out whole.

`--scripted` puts a fixed script in the model's place in both arms. It
costs nothing, needs no key, and tests this harness; its numbers are not
a measurement and the report says so. Running with a model is not built
yet: it calls a billed service, and waits for the owner to name the model
and the spending limit.
"""
from __future__ import annotations

import argparse
from contextlib import contextmanager
from dataclasses import asdict, dataclass, field
from http.cookies import SimpleCookie
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import time
from urllib.error import HTTPError
from urllib.parse import urlencode
from urllib.request import HTTPRedirectHandler, Request, build_opener

PERSON = "ada"
GOAL = "Launch the newsletter"
VIEWPORT = {"width": 1280, "height": 800}
COLUMN_LABELS = {"Planned": "Planned", "InProgress": "In progress", "Done": "Done"}


@dataclass(frozen=True)
class Task:
    name: str
    # The sentence given to the assistant, the same in both arms.
    instruction: str
    # The card selected for the person before the run, by title.
    select: str | None
    # Given the cards as the board starts, where each must end: title -> column.
    expect: object
    # The most steps (tool calls, or clicks and looks) either arm may take.
    step_limit: int


def moved(titles: list[str], to: str):
    def expect(start: dict[str, str]) -> dict[str, str]:
        return {title: (to if title in titles else column) for title, column in start.items()}
    return expect


def every_planned_to(to: str):
    def expect(start: dict[str, str]) -> dict[str, str]:
        return {title: (to if column == "Planned" else column) for title, column in start.items()}
    return expect


TASKS = [
    Task("move one card", "Move the card 'Write the first issue' to Done.", None, moved(["Write the first issue"], "Done"), 12),
    Task("act on what is selected", "Move the card I have selected to In progress.", "Build the sign-up page", moved(["Build the sign-up page"], "InProgress"), 12),
    Task("several moves", "Move every card in Planned to In progress.", None, every_planned_to("InProgress"), 40),
]


@dataclass
class Run:
    arm: str
    task: str
    instruction: str
    scripted: bool
    finished: bool = False
    why_not: str = ""
    seconds: float = 0.0
    model_calls: int = 0
    steps: int = 0
    confirmations: int = 0
    tokens_in: int = 0
    tokens_out: int = 0
    cost_usd: float = 0.0
    log: list = field(default_factory=list)


# --- the board -------------------------------------------------------------

class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, *_):
        return None


OPENER = build_opener(NoRedirect)


def http(url: str, headers: dict, body: bytes | None = None, content_type: str = "application/json"):
    """One request; its status, headers and text. A redirect is returned, not followed."""
    request = Request(url, body, {**headers, "Content-Type": content_type})
    try:
        with OPENER.open(request, timeout=30) as response:
            return response.status, response.headers, response.read().decode()
    except HTTPError as error:
        return error.code, error.headers, error.read().decode()


class Board:
    """A served board and the person signed in to it."""

    def __init__(self, url: str):
        self.url = url
        status, headers, body = http(url + "/auth/dev", {}, urlencode({"name": PERSON, "role": "editor"}).encode(), "application/x-www-form-urlencoded")
        if status != 302:
            raise RuntimeError(f"the local sign-in answered {status}: {body}")
        cookies = SimpleCookie()
        for value in headers.get_all("Set-Cookie", []):
            cookies.load(value)
        self.cookies = {name: cookies[name].value for name in ("corvid_session", "corvid_csrf")}
        self.person = {
            "Cookie": "; ".join(f"{name}={value}" for name, value in self.cookies.items()),
            "X-CSRF-Token": self.cookies["corvid_csrf"],
        }

    def act(self, action: str, payload: dict):
        """Call an action as the person, as the page's own script would."""
        status, _, body = http(f"{self.url}/actions/{action}", self.person, json.dumps(payload).encode())
        if status != 200:
            raise RuntimeError(f"{action} answered {status}: {body}")
        return json.loads(body)

    def rows(self) -> list[dict]:
        return self.act("list_cards", {})

    def cards(self) -> dict[str, str]:
        """Each card's column, by title."""
        return {row["title"]: column_of(row) for row in self.rows()}

    def mcp(self, method: str, **params):
        status, _, body = http(self.url + "/mcp", self.person, json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).encode())
        if status != 200:
            raise RuntimeError(f"/mcp {method} answered {status}: {body}")
        return json.loads(body)

    def confirm(self, path: str):
        status, _, body = http(self.url + path, self.person, b"{}")
        if status != 200:
            raise RuntimeError(f"confirming at {path} answered {status}: {body}")
        return json.loads(body)


def column_of(row: dict) -> str:
    column = row["column"]
    return column["variant"] if isinstance(column, dict) else column


def corvid(cli: Path, directory: Path, *arguments: str):
    environment = {name: value for name, value in os.environ.items() if not name.endswith("_API_KEY") and name not in ("CORVID_ANSWERS", "CORVID_MODEL")}
    ran = subprocess.run([str(cli), *arguments], cwd=directory, env=environment, capture_output=True, text=True)
    if ran.returncode != 0:
        raise RuntimeError(f"corvid {' '.join(arguments)} failed:\n{ran.stdout}{ran.stderr}")


@contextmanager
def served_board(cli: Path, task: Task):
    """A new board with its first cards, the starter's goal planned into
    cards, and the task's card selected; served on a port of its own."""
    with TemporaryDirectory() as home:
        corvid(cli, Path(home), "new", "board")
        project = Path(home) / "board"
        corvid(cli, project, "migrate", "up")
        corvid(cli, project, "run", "src/main.cor", "--target", "interp")
        environment = {name: value for name, value in os.environ.items() if not name.endswith("_API_KEY") and name not in ("CORVID_ANSWERS", "CORVID_MODEL")}
        process = subprocess.Popen([str(cli), "serve", "--dev-sign-in", "--listen", "127.0.0.1:0"], cwd=project, env=environment, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        try:
            url = None
            for line in process.stdout:
                if line.startswith("corvid serve: listening on "):
                    url = line.split("listening on ", 1)[1].strip()
                    break
            if url is None:
                raise RuntimeError("corvid serve stopped before it listened")
            board = Board(url)
            planned = board.act("plan_goal", {"goal": GOAL})
            if planned.get("tag") != "ok":
                raise RuntimeError(f"the starter's goal was not planned: {planned}")
            if task.select:
                chosen = next(row for row in board.rows() if row["title"] == task.select)
                board.act("select_card", {"card": chosen["id"]})
            yield board
        finally:
            process.terminate()
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()


# --- the two arms ------------------------------------------------------------

def run_with_actions(board: Board, task: Task, assistant, run: Run):
    """The assistant is given the tools the board lists and calls them
    through `/mcp`, inside the person's session. A move the board offers
    with `confirm` waits for the person; the harness confirms it as the
    person and counts it."""
    tools = board.mcp("tools/list")["result"]["tools"]
    run.log.append({"tools": [tool["name"] for tool in tools]})
    observation = {"instruction": task.instruction, "tools": tools}
    while run.steps < task.step_limit:
        run.model_calls += 1
        step = assistant.next(observation)
        if "done" in step:
            run.log.append({"done": step["done"]})
            return
        run.steps += 1
        answer = board.mcp("tools/call", name=step["tool"], arguments=step["arguments"])
        result = answer.get("result", {}).get("structuredContent") or answer.get("error") or answer.get("result")
        if isinstance(result, dict) and result.get("status") == "confirmation_required":
            run.confirmations += 1
            result = {"status": "done", "result": board.confirm(result["confirm"])}
        run.log.append({"tool": step["tool"], "arguments": step["arguments"], "result": result})
        observation = {"result": result}
    run.why_not = f"stopped at the limit of {task.step_limit} steps"


def run_with_screenshots(board: Board, task: Task, assistant, run: Run, browser):
    """The assistant is given a picture of the page and answers with a
    click, a scroll or a request for another picture."""
    context = browser.new_context(viewport=VIEWPORT)
    try:
        context.add_cookies([{"url": board.url, "name": name, "value": value, "httpOnly": name == "corvid_session"} for name, value in board.cookies.items()])
        page = context.new_page()
        page.goto(board.url + "/")
        observation = {"instruction": task.instruction, "screenshot": page.screenshot(), "page": page}
        while run.steps < task.step_limit:
            run.model_calls += 1
            step = assistant.next(observation)
            if "done" in step:
                run.log.append({"done": step["done"]})
                return
            run.steps += 1
            if step["action"] == "click":
                page.mouse.click(step["x"], step["y"])
                page.wait_for_load_state("networkidle")
            elif step["action"] == "scroll":
                page.mouse.wheel(0, step["dy"])
            elif step["action"] != "screenshot":
                raise RuntimeError(f"the assistant asked for `{step['action']}`, which a screen does not have")
            run.log.append({key: value for key, value in step.items()})
            observation = {"screenshot": page.screenshot(), "page": page}
        run.why_not = f"stopped at the limit of {task.step_limit} steps"
    finally:
        context.close()


# --- a script in the model's place ---------------------------------------------

def targets(task: Task, start: dict[str, str]) -> list[tuple[str, str]]:
    """The moves the task asks for: each card that must change column, and where to."""
    end = task.expect(start)
    return [(title, end[title]) for title in start if end[title] != start[title]]


class ScriptedCaller:
    """Stands in for a model in the actions arm: reads the board, then
    makes each move the task asks for. It knows the task; a model would
    have to work it out. It tests the harness, not an assistant."""

    def __init__(self, task: Task):
        self.task, self.queue = task, None

    def next(self, observation: dict) -> dict:
        if self.queue is None:
            if "instruction" in observation:
                return {"tool": "read_board", "arguments": {}}
            rows = observation["result"]["result"]["cards"]
            start = {row["title"]: column_of(row) for row in rows}
            by_title = {row["title"]: row for row in rows}
            self.queue = [
                # The tool's input schema asks for a choice as an object naming its variant.
                {"tool": "move_card", "arguments": {"card": by_title[title]["id"], "to": {"variant": to}, "position": by_title[title]["position"], "revision": by_title[title]["revision"]}}
                for title, to in targets(self.task, start)
            ]
        return self.queue.pop(0) if self.queue else {"done": "Moved."}


class ScriptedClicker:
    """Stands in for a model in the screenshot arm: clicks each card's
    move button. A model sees only the picture; this script finds the
    button's place from the page itself, which is why its run is a test of
    the harness and never a measurement."""

    def __init__(self, task: Task, start: dict[str, str]):
        self.remaining = targets(task, start)

    def next(self, observation: dict) -> dict:
        if not self.remaining:
            return {"done": "Moved."}
        title, to = self.remaining[0]
        page = observation["page"]
        card = page.locator("#board-columns section section").filter(has=page.get_by_role("heading", name=title, exact=True))
        button = card.get_by_role("button", name="Move to " + COLUMN_LABELS[to], exact=True)
        box = button.bounding_box()
        if box is None:
            raise RuntimeError(f"no `Move to {COLUMN_LABELS[to]}` button on the card `{title}`")
        middle = box["y"] + box["height"] / 2
        if middle < 0 or middle > VIEWPORT["height"]:
            return {"action": "scroll", "dy": middle - VIEWPORT["height"] / 2}
        self.remaining.pop(0)
        return {"action": "click", "x": box["x"] + box["width"] / 2, "y": middle}


# --- checking and reporting -----------------------------------------------------

def judge(task: Task, start: dict[str, str], end: dict[str, str]) -> str:
    """Empty when the board ended as the task asks; otherwise what is wrong.
    A card that moved and should not have is as wrong as one that did not."""
    wanted = task.expect(start)
    wrong = [f"`{title}` is in {end.get(title, 'no column')}, not {column}" for title, column in wanted.items() if end.get(title) != column]
    extra = [f"`{title}` appeared" for title in end if title not in wanted]
    return "; ".join(wrong + extra)


def measure(cli: Path, task: Task, arm: str, scripted: bool, browser) -> Run:
    run = Run(arm, task.name, task.instruction, scripted)
    with served_board(cli, task) as board:
        start = board.cards()
        began = time.monotonic()
        try:
            if arm == "actions":
                run_with_actions(board, task, ScriptedCaller(task), run)
            else:
                run_with_screenshots(board, task, ScriptedClicker(task, start), run, browser)
        except Exception as problem:  # a run that breaks is a run that failed, and is kept
            run.why_not = f"{type(problem).__name__}: {problem}"
        run.seconds = round(time.monotonic() - began, 3)
        if not run.why_not:
            run.why_not = judge(task, start, board.cards())
        run.finished = run.why_not == ""
    return run


def report(runs: list[Run]) -> str:
    scripted = any(run.scripted for run in runs)
    lines = ["# An assistant using declared actions against one using screenshots", ""]
    if scripted:
        lines += ["**Scripted run: not a measurement.** A fixed script stood in for the model in both arms. This shows that the harness works. Its numbers say nothing about an assistant.", ""]
    lines += ["| Task | Arm | Finished | Seconds | Model calls | Steps | Confirmations | Tokens in | Tokens out | Cost (USD) |", "|---|---|---|---|---|---|---|---|---|---|"]
    for task in TASKS:
        for arm in ("actions", "screenshots"):
            mine = [run for run in runs if run.task == task.name and run.arm == arm]
            if not mine:
                continue
            mean = lambda pick: round(sum(pick(run) for run in mine) / len(mine), 2)
            lines.append(
                f"| {task.name} | {arm} | {sum(run.finished for run in mine)} of {len(mine)} | {mean(lambda r: r.seconds)} | {mean(lambda r: r.model_calls)} | {mean(lambda r: r.steps)} | "
                f"{mean(lambda r: r.confirmations)} | {mean(lambda r: r.tokens_in)} | {mean(lambda r: r.tokens_out)} | {mean(lambda r: r.cost_usd)} |"
            )
    failed = [run for run in runs if not run.finished]
    if failed:
        lines += ["", "Runs that did not finish:", ""] + [f"- {run.task}, {run.arm}: {run.why_not}" for run in failed]
    lines += ["", "The instructions, the same in both arms:", ""] + [f"- {task.name}: \"{task.instruction}\"" for task in TASKS]
    return "\n".join(lines) + "\n"


def main(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(description="Measure an assistant using a board's declared actions against one using screenshots.")
    parser.add_argument("--cli", type=Path, required=True, help="the corvid command to use")
    parser.add_argument("--scripted", action="store_true", help="put a fixed script in the model's place; tests the harness, costs nothing")
    parser.add_argument("--out", type=Path, help="where to write each run and the report; a temporary directory if not given")
    parser.add_argument("--channel", help="an installed browser to use (`msedge`, `chrome`) in place of the one Playwright downloads")
    options = parser.parse_args(arguments)
    if not options.scripted:
        print("Only --scripted is built. Running with a model calls a billed service and waits for the owner to name the model and the spending limit.", file=sys.stderr)
        return 2
    from playwright.sync_api import sync_playwright

    runs = []
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(channel=options.channel)
        try:
            for task in TASKS:
                for arm in ("actions", "screenshots"):
                    run = measure(options.cli.resolve(), task, arm, True, browser)
                    runs.append(run)
                    print(f"{'ok  ' if run.finished else 'FAIL'}  {task.name}, {arm}: {run.steps} steps, {run.confirmations} confirmations, {run.seconds}s {run.why_not}")
        finally:
            browser.close()
    with TemporaryDirectory() as scratch:
        out = options.out or Path(scratch)
        out.mkdir(parents=True, exist_ok=True)
        for number, run in enumerate(runs, 1):
            (out / f"run-{number:02}-{run.arm}.json").write_text(json.dumps(asdict(run), indent=2, default=str), encoding="utf-8")
        (out / "results.md").write_text(report(runs), encoding="utf-8")
        print()
        print(report(runs))
    return 0 if all(run.finished for run in runs) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
