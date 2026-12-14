"""Measure an assistant using a board's declared actions against one using screenshots.

    python scripts/measure_actions_against_screenshots.py --cli PATH_TO_CORVID --scripted

The same tasks, on the board `corvid new board` makes, done once through
the actions the board offers at `/mcp` and once by looking at pictures of
the page and clicking (docs/proposals/measure-actions-against-screenshots.md).
Each run gets a new board, is checked against the board's cards afterwards,
and is written out whole.

`--scripted` puts a fixed script in the model's place in both arms. It
costs nothing, needs no key, and tests this harness; its numbers are not
a measurement and the report says so.

    python scripts/measure_actions_against_screenshots.py --cli PATH_TO_CORVID --model NAME --limit-usd 25 --out DIR --pilot

`--model` calls a billed service. It needs `--limit-usd`, which has no
default, and stops before a call that could pass it. The owner names the
model and the limit before it is run.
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

sys.path.insert(0, str(Path(__file__).resolve().parent))

import measure_model  # noqa: E402
import measure_stand_in  # noqa: E402

ARMS = ("actions", "screenshots")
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

def follow(run: Run, task: Task, conversation, carry_out):
    """Ask the model for its calls, carry each one out, give it the
    results, until it says it is done or the step limit is reached. The
    same loop serves both arms."""
    results = None
    try:
        while True:
            turn = conversation.next(results)
            if "done" in turn:
                run.log.append({"done": turn["done"]})
                return
            results = []
            for call in turn["calls"]:
                if run.steps >= task.step_limit:
                    run.why_not = f"stopped at the limit of {task.step_limit} steps"
                    return
                run.steps += 1
                result = carry_out(call["name"], call["input"])
                results.append(result)
                run.log.append({"call": call["name"], "input": call["input"], "result": {key: ("<picture>" if key == "image" else value) for key, value in result.items()}})
    finally:
        run.model_calls, run.tokens_in, run.tokens_out, run.cost_usd = conversation.calls, conversation.tokens_in, conversation.tokens_out, round(conversation.cost_usd, 6)


def run_with_actions(board: Board, task: Task, create, spend, run: Run):
    """The model is given the tools the board lists and calls them through
    `/mcp`, inside the person's session. A move the board offers with
    `confirm` waits for the person; the harness confirms it as the person
    and counts it."""
    listed = board.mcp("tools/list")["result"]["tools"]
    run.log.append({"tools": [tool["name"] for tool in listed]})

    def carry_out(name: str, given: dict) -> dict:
        answer = board.mcp("tools/call", name=name, arguments=given)
        if "error" in answer:
            return {"json": answer["error"], "error": True}
        result = answer["result"].get("structuredContent", answer["result"])
        if isinstance(result, dict) and result.get("status") == "confirmation_required":
            run.confirmations += 1
            result = {"status": "done", "result": board.confirm(result["confirm"])}
        return {"json": result, "error": bool(answer["result"].get("isError")) or (isinstance(result, dict) and "error" in result)}

    conversation = measure_model.Conversation(create(listed), spend, measure_model.FOR_ACTIONS, measure_model.tools_for_actions(listed), task.instruction, None)
    follow(run, task, conversation, carry_out)


KEYS = {"return": "Enter", "ctrl": "Control", "alt": "Alt", "shift": "Shift", "super": "Meta", "esc": "Escape", "page_down": "PageDown", "page_up": "PageUp", "space": "Space", "tab": "Tab", "backspace": "Backspace", "delete": "Delete", "up": "ArrowUp", "down": "ArrowDown", "left": "ArrowLeft", "right": "ArrowRight"}
BUTTONS = {"left_click": ("left", 1), "right_click": ("right", 1), "middle_click": ("middle", 1), "double_click": ("left", 2), "triple_click": ("left", 3)}


def keys(text: str) -> str:
    """A key or combination as the model names it, as the browser takes it."""
    return "+".join(KEYS.get(part.lower(), part) for part in text.split("+"))


class Screen:
    """The browser window, used as the computer-use tools use a screen:
    look, point, click, scroll, type. Each member tool the model may call
    is carried out here; one the window cannot do is answered as an error."""

    # How long the page must have no request under way and no change to
    # its content before a click or a key is taken to have landed, and the
    # longest to wait for that.
    QUIET_SECONDS = 0.3
    LONGEST_WAIT_SECONDS = 10.0

    def __init__(self, page):
        self.page, self.at = page, (0, 0)
        # The requests under way. A stream the page keeps open (server-sent
        # events, a socket) never ends and is not waited for.
        self.under_way = set()
        page.on("request", lambda request: self.under_way.add(request) if request.resource_type not in ("eventsource", "websocket") else None)
        page.on("requestfinished", self.under_way.discard)
        page.on("requestfailed", self.under_way.discard)

    def do(self, name: str, given: dict) -> dict:
        try:
            return self.carry_out(name, given)
        except Exception as problem:  # the model is told, and may try something else
            return {"text": f"{type(problem).__name__}: {problem}", "error": True}

    def move(self, given: dict, field: str = "coordinate"):
        if given.get(field):
            self.at = (given[field][0], given[field][1])
            self.page.mouse.move(*self.at)

    def settle(self):
        """Wait for what a click or a key set off to land: until no request
        is under way and the page's content has stopped changing, for a
        short while together. A page that changes its content with a
        request of its own never reloads, so waiting for a load is no wait
        at all; this watches the requests and the content themselves."""
        page = self.page
        deadline = time.monotonic() + self.LONGEST_WAIT_SECONDS
        quiet_since, last = None, None
        while time.monotonic() < deadline:
            page.wait_for_timeout(50)
            try:
                now = page.content()
            except Exception:  # the page is between two documents
                now = None
            if not self.under_way and now is not None and now == last:
                quiet_since = quiet_since or time.monotonic()
                if time.monotonic() - quiet_since >= self.QUIET_SECONDS:
                    return
            else:
                quiet_since = None
            last = now

    def carry_out(self, name: str, given: dict) -> dict:
        page = self.page
        if name == "screenshot":
            return {"image": page.screenshot()}
        if name == "zoom":
            x0, y0, x1, y1 = given["region"]
            return {"image": page.screenshot(clip={"x": x0, "y": y0, "width": x1 - x0, "height": y1 - y0})}
        if name in BUTTONS:
            button, count = BUTTONS[name]
            self.move(given)
            held = [KEYS.get(part.lower(), part) for part in given.get("text", "").split("+") if part]
            for key in held:
                page.keyboard.down(key)
            page.mouse.click(*self.at, button=button, click_count=count)
            for key in reversed(held):
                page.keyboard.up(key)
            self.settle()
        elif name == "mouse_move":
            self.move(given)
        elif name == "left_click_drag":
            self.move(given, "start_coordinate")
            page.mouse.down()
            self.move(given)
            page.mouse.up()
            self.settle()
        elif name == "left_mouse_down":
            page.mouse.down()
        elif name == "left_mouse_up":
            page.mouse.up()
            self.settle()
        elif name == "cursor_position":
            return {"text": f"X={self.at[0]}, Y={self.at[1]}"}
        elif name == "scroll":
            self.move(given)
            amount = 100 * int(given["scroll_amount"])
            direction = given["scroll_direction"]
            page.mouse.wheel({"left": -amount, "right": amount}.get(direction, 0), {"up": -amount, "down": amount}.get(direction, 0))
            page.wait_for_timeout(150)
        elif name == "type":
            page.keyboard.type(given["text"])
        elif name == "key":
            for _ in range(int(given.get("repeat", 1))):
                page.keyboard.press(keys(given["text"]))
            self.settle()
        elif name == "hold_key":
            page.keyboard.down(keys(given["text"]))
            page.wait_for_timeout(1000 * min(float(given["duration"]), 5))
            page.keyboard.up(keys(given["text"]))
        elif name == "wait":
            page.wait_for_timeout(1000 * min(float(given["duration"]), 5))
        else:
            return {"text": f"this screen has no `{name}`", "error": True}
        return {"text": "OK"}


def run_with_screenshots(board: Board, task: Task, create, spend, run: Run, browser):
    """The model is given the provider's computer-use tools and a browser
    window showing the board, signed in as the person. It is told nothing
    about the board beyond the instruction."""
    context = browser.new_context(viewport=VIEWPORT)
    try:
        context.add_cookies([{"url": board.url, "name": name, "value": value, "httpOnly": name == "corvid_session"} for name, value in board.cookies.items()])
        page = context.new_page()
        page.goto(board.url + "/")
        conversation = measure_model.Conversation(create(page), spend, measure_model.FOR_SCREENSHOTS, measure_model.TOOLS_FOR_SCREENSHOTS, task.instruction, measure_model.SCREEN_TOOLSET)
        follow(run, task, conversation, Screen(page).do)
    finally:
        context.close()


def targets(task: Task, start: dict[str, str]) -> list[tuple[str, str]]:
    """The moves the task asks for: each card that must change column, and where to."""
    end = task.expect(start)
    return [(title, end[title]) for title in start if end[title] != start[title]]


def scripted(task: Task, start: dict[str, str], arm: str):
    """A stand-in for the provider in one arm: given what the arm has (the
    listed tools, or the page), the function that answers in the model's place."""
    wanted = targets(task, start)
    if arm == "actions":
        return lambda _listed: measure_stand_in.CallsTheActions(lambda rows: [(row, to) for title, to in wanted for row in rows if row["title"] == title])

    def for_page(page):
        def where_is(title: str, to: str):
            card = page.locator("#board-columns section section").filter(has=page.get_by_role("heading", name=title, exact=True))
            # A card shows its buttons when it is pointed at, so the stand-in
            # points at it first, as an assistant working from the screen must.
            card.hover()
            page.wait_for_timeout(250)
            box = card.get_by_role("button", name="Move to " + COLUMN_LABELS[to], exact=True).bounding_box()
            if box is None:
                raise RuntimeError(f"no `Move to {COLUMN_LABELS[to]}` button on the card `{title}`")
            return box["x"] + box["width"] / 2, box["y"] + box["height"] / 2
        return measure_stand_in.ClicksTheScreen(where_is, wanted, VIEWPORT["height"])
    return for_page


# --- checking and reporting -----------------------------------------------------

def judge(task: Task, start: dict[str, str], end: dict[str, str]) -> str:
    """Empty when the board ended as the task asks; otherwise what is wrong.
    A card that moved and should not have is as wrong as one that did not."""
    wanted = task.expect(start)
    wrong = [f"`{title}` is in {end.get(title, 'no column')}, not {column}" for title, column in wanted.items() if end.get(title) != column]
    extra = [f"`{title}` appeared" for title in end if title not in wanted]
    return "; ".join(wrong + extra)


def measure(cli: Path, task: Task, arm: str, model_create, spend, browser) -> Run:
    """One run: a new board, one arm, one task. `model_create` is the
    provider's function, or None to put a script in its place."""
    run = Run(arm, task.name, task.instruction, model_create is None)
    with served_board(cli, task) as board:
        start = board.cards()
        create = scripted(task, start, arm) if model_create is None else (lambda _has: model_create)
        began = time.monotonic()
        try:
            if arm == "actions":
                run_with_actions(board, task, create, spend, run)
            else:
                run_with_screenshots(board, task, create, spend, run, browser)
        except measure_model.LimitReached:
            raise
        except Exception as problem:  # a run that breaks is a run that failed, and is kept
            run.why_not = f"{type(problem).__name__}: {problem}"
        run.seconds = round(time.monotonic() - began, 3)
        if not run.why_not:
            run.why_not = judge(task, start, board.cards())
        run.finished = run.why_not == ""
    return run


def report(runs: list[Run], model: str | None = None, spent_usd: float = 0.0, stopped: str = "") -> str:
    lines = ["# An assistant using declared actions against one using screenshots", ""]
    if model is None:
        lines += ["**Scripted run: not a measurement.** A fixed script stood in for the model in both arms. This shows that the harness works. Its numbers say nothing about an assistant.", ""]
    else:
        lines += [f"Model: `{model}`, the same in both arms. Run on {time.strftime('%Y-%m-%d')}. Spent: ${spent_usd:.2f}. No prompt caching; every token is counted at the full input price.", ""]
    if stopped:
        lines += [f"**Stopped early.** {stopped} The runs below are the ones that finished before that.", ""]
    lines += ["| Task | Arm | Finished | Seconds | Model calls | Steps | Confirmations | Tokens in | Tokens out | Cost (USD) |", "|---|---|---|---|---|---|---|---|---|---|"]
    for task in TASKS:
        for arm in ARMS:
            mine = [run for run in runs if run.task == task.name and run.arm == arm]
            if not mine:
                continue
            mean = lambda pick: round(sum(pick(run) for run in mine) / len(mine), 2)
            lines.append(
                f"| {task.name} | {arm} | {sum(run.finished for run in mine)} of {len(mine)} | {mean(lambda r: r.seconds)} | {mean(lambda r: r.model_calls)} | {mean(lambda r: r.steps)} | "
                f"{mean(lambda r: r.confirmations)} | {mean(lambda r: r.tokens_in)} | {mean(lambda r: r.tokens_out)} | {round(sum(run.cost_usd for run in mine) / len(mine), 4)} |"
            )
    failed = [run for run in runs if not run.finished]
    if failed:
        lines += ["", "Runs that did not finish:", ""] + [f"- {run.task}, {run.arm}: {run.why_not}" for run in failed]
    lines += ["", "The instructions, the same in both arms:", ""] + [f"- {task.name}: \"{task.instruction}\"" for task in TASKS]
    lines += ["", "What each arm is told besides the instruction:", "", f"- actions: \"{measure_model.FOR_ACTIONS}\"", f"- screenshots: \"{measure_model.FOR_SCREENSHOTS}\""]
    lines += ["", "What this does not show: one application, one model, three tasks and one screenshot agent. Each move in the actions arm waits for the person's confirmation, which the harness gives and counts; a click on the page's own button needs none. A different model, screenshot agent or page could do better or worse."]
    return "\n".join(lines) + "\n"


def main(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(description="Measure an assistant using a board's declared actions against one using screenshots.")
    parser.add_argument("--cli", type=Path, required=True, help="the corvid command to use")
    parser.add_argument("--scripted", action="store_true", help="put a fixed script in the model's place; tests the harness, costs nothing")
    parser.add_argument("--model", help="the model for both arms; calls a billed service")
    parser.add_argument("--limit-usd", type=float, help="the most to spend, in US dollars; required with --model, and there is no default")
    parser.add_argument("--pilot", action="store_true", help="one run of the first task in each arm")
    parser.add_argument("--runs", type=int, default=1, help="runs of each task in each arm")
    parser.add_argument("--out", type=Path, help="where to write each run and the report; required with --model")
    parser.add_argument("--channel", help="an installed browser to use (`msedge`, `chrome`) in place of the one Playwright downloads")
    options = parser.parse_args(arguments)
    if options.scripted == bool(options.model):
        parser.error("give --scripted, or --model with --limit-usd and --out; not both, and not neither")
    if options.model:
        if options.limit_usd is None or options.out is None:
            parser.error("--model calls a billed service: say the most it may spend with --limit-usd, and where the runs are kept with --out")
        spend = measure_model.Spend(options.model, options.limit_usd)
        import anthropic  # only a billed run needs the provider's library

        model_create = anthropic.Anthropic().messages.create
    else:
        spend, model_create = measure_model.Spend("scripted", float("inf"), prices=(0.0, 0.0)), None
    from playwright.sync_api import sync_playwright

    plan = [(TASKS[0], arm) for arm in ARMS] if options.pilot else [(task, arm) for _ in range(options.runs) for task in TASKS for arm in ARMS]
    runs, stopped = [], ""
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(channel=options.channel)
        try:
            for task, arm in plan:
                try:
                    run = measure(options.cli.resolve(), task, arm, model_create, spend, browser)
                except measure_model.LimitReached as limit:
                    stopped = f"The spending limit: {limit}."
                    break
                runs.append(run)
                print(f"{'ok  ' if run.finished else 'FAIL'}  {task.name}, {arm}: {run.steps} steps, {run.model_calls} model calls, {run.confirmations} confirmations, {run.seconds}s, ${run.cost_usd} {run.why_not}", flush=True)
        finally:
            browser.close()
    said = report(runs, options.model, spend.spent_usd, stopped)
    with TemporaryDirectory() as scratch:
        out = options.out or Path(scratch)
        out.mkdir(parents=True, exist_ok=True)
        for number, run in enumerate(runs, 1):
            (out / f"run-{number:02}-{run.arm}.json").write_text(json.dumps(asdict(run), indent=2, default=str), encoding="utf-8")
        (out / "results.md").write_text(said, encoding="utf-8")
    print()
    print(said)
    return 0 if runs and all(run.finished for run in runs) and not stopped else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
