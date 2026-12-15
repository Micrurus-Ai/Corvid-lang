"""Record the demo: the starter board, in three beats.

    python scripts/record_board_demo.py --cli PATH_TO_CORVID --out DIR

It makes the board with `corvid new board`, serves it, and drives it in a
headless browser while recording the window (market readiness item 102):

  1. The application calls the model: a goal is typed and becomes cards.
  2. The model calls the application: a card is selected, the assistant is
     asked, and it moves the card through the same action as the button.
  3. A field is renamed in one place, and `corvid check` points at every
     place that breaks.

The model's answers are the recorded ones the starter ships with, and the
recording says so in its corner. No model is called and no key is needed.
Everything shown happened: the third beat is the real output of
`corvid check` on a copy of the starter with the field renamed.

DIR gets `board-demo.webm` and a still of each beat. The run fails if a
beat did not do what the recording says it did.
"""
from __future__ import annotations

import argparse
import html
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory

sys.path.insert(0, str(Path(__file__).resolve().parent))

import measure_actions_against_screenshots as board_harness  # noqa: E402

SIZE = {"width": 1280, "height": 720}
PLANNED = ["Choose a name and a sender address", "Write the first issue", "Build the sign-up page", "Invite the first fifty readers"]
ASKED_ABOUT = "Review the changes"
RENAMED_FROM = "    key id: Int numbered\n    title: String where len_between(1, 80)"
RENAMED_TO = "    key id: Int numbered\n    name: String where len_between(1, 80)"
BEATS = [
    "A task board, written in one Corvid file.",
    "1. The app calls the model: a goal becomes cards.",
    "2. The model calls the app: the assistant uses the same action as the button.",
    "3. Rename a field: every place that breaks is pointed at, before anything runs.",
]
CAPTION = """
(text) => {
  let bar = document.getElementById('demo-caption');
  if (!bar) {
    bar = document.createElement('div');
    bar.id = 'demo-caption';
    bar.style.cssText = 'position:fixed;left:0;right:0;bottom:0;z-index:99999;background:#111;color:#fff;font:600 22px system-ui;padding:16px 28px;letter-spacing:-.01em';
    document.body.appendChild(bar);
  }
  bar.innerHTML = text + '<span style="float:right;font:400 14px system-ui;opacity:.65;padding-top:6px">model answers recorded</span>';
}
"""


def environment() -> dict:
    return {name: value for name, value in os.environ.items() if not name.endswith("_API_KEY") and name not in ("CORVID_ANSWERS", "CORVID_MODEL")}


def renamed_check(cli: Path, home: Path) -> str:
    """What `corvid check` says after `title` is renamed in the Card table and nowhere else."""
    board_harness.corvid(cli, home, "new", "board")
    source = home / "board/src/main.cor"
    text = source.read_text(encoding="utf-8")
    if text.count(RENAMED_FROM) != 1:
        raise RuntimeError("the starter's Card table no longer declares `title` as the recording renames it")
    source.write_text(text.replace(RENAMED_FROM, RENAMED_TO), encoding="utf-8")
    ran = subprocess.run([str(cli), "check", "src/main.cor"], cwd=home / "board", env=environment(), capture_output=True, text=True)
    said = (ran.stdout + ran.stderr).strip()
    if ran.returncode == 0 or "no field named `title`" not in said:
        raise RuntimeError(f"renaming the field was not refused as the recording says:\n{said}")
    return said


def terminal_page(said: str) -> str:
    return (
        "<body style='margin:0;background:#16181d;color:#e6e6e6;font:15px/1.5 ui-monospace,Consolas,monospace;padding:28px 36px 90px'>"
        "<pre style='margin:0 0 18px;color:#9aa4b2'>table Card:\n    key id: Int numbered\n"
        "<span style='color:#ff7b72'>-   title: String where len_between(1, 80) and not_blank</span>\n"
        "<span style='color:#7ee787'>+   name: String where len_between(1, 80) and not_blank</span></pre>"
        "<pre style='margin:0 0 10px;color:#79c0ff'>$ corvid check</pre>"
        f"<pre style='margin:0'>{html.escape(said)}</pre></body>"
    )


def record(cli: Path, out: Path, channel: str | None, pace: float) -> None:
    from playwright.sync_api import sync_playwright

    out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as first, TemporaryDirectory() as second, sync_playwright() as playwright:
        said = renamed_check(cli, Path(second))
        board_harness.corvid(cli, Path(first), "new", "board")
        project = Path(first) / "board"
        board_harness.corvid(cli, project, "migrate", "up")
        board_harness.corvid(cli, project, "run", "src/main.cor", "--target", "interp")
        served = subprocess.Popen([str(cli), "serve", "--dev-sign-in", "--listen", "127.0.0.1:0"], cwd=project, env=environment(), stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        try:
            url = next(line.split("listening on ", 1)[1].strip() for line in served.stdout if line.startswith("corvid serve: listening on "))
            board = board_harness.Board(url)
            browser = playwright.chromium.launch(channel=channel)
            raw = out / "raw"
            context = browser.new_context(viewport=SIZE, record_video_dir=str(raw), record_video_size=SIZE)
            context.add_cookies([{"url": url, "name": name, "value": value, "httpOnly": name == "corvid_session"} for name, value in board.cookies.items()])
            page = context.new_page()
            screen = board_harness.Screen(page)

            def caption(beat: int) -> None:
                page.evaluate(CAPTION, BEATS[beat])

            def hold(seconds: float) -> None:
                page.wait_for_timeout(int(1000 * seconds * pace))

            def top() -> None:
                page.evaluate("window.scrollTo({top: 0, behavior: 'smooth'})")
                hold(0.6)

            page.goto(url + "/")
            caption(0)
            hold(2.5)

            caption(1)
            message = page.locator("[name=message]")
            send = page.get_by_role("button", name="Send")
            message.scroll_into_view_if_needed()
            message.fill("Launch the newsletter")
            hold(1.8)
            send.click()
            screen.settle()
            caption(1)
            top()
            hold(3.0)
            page.screenshot(path=str(out / "beat-1.png"))
            cards = board.cards()
            missing = [title for title in PLANNED if cards.get(title) != "Planned"]
            if missing:
                raise RuntimeError(f"the goal did not become these cards: {missing}")

            caption(2)
            # A card's controls are shown when the card is pointed at.
            asked_about = page.get_by_role("region", name=ASKED_ABOUT, exact=True)
            asked_about.hover()
            asked_about.get_by_role("button", name="Select", exact=True).click()
            screen.settle()
            caption(2)
            hold(1.5)
            message.scroll_into_view_if_needed()
            message.fill("Move this one to Done")
            hold(1.8)
            send.click()
            screen.settle()
            caption(2)
            top()
            hold(3.0)
            page.screenshot(path=str(out / "beat-2.png"))
            if board.cards().get(ASKED_ABOUT) != "Done":
                raise RuntimeError(f"the assistant did not move `{ASKED_ABOUT}` to Done: it is in {board.cards().get(ASKED_ABOUT)}")

            page.set_content(terminal_page(said))
            caption(3)
            hold(5.0)
            page.screenshot(path=str(out / "beat-3.png"))
            video = page.video
            context.close()
            browser.close()
            shutil.move(video.path(), out / "board-demo.webm")
            shutil.rmtree(raw, ignore_errors=True)
        finally:
            served.terminate()


def main(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(description="Record the demo: the starter board, in three beats.")
    parser.add_argument("--cli", type=Path, required=True, help="the corvid command to use")
    parser.add_argument("--out", type=Path, required=True, help="where to write board-demo.webm and a still of each beat")
    parser.add_argument("--channel", help="an installed browser to use (`msedge`, `chrome`) in place of the one Playwright downloads")
    parser.add_argument("--pace", type=float, default=1.0, help="how long each beat is held, as a multiple; a check uses a small one")
    options = parser.parse_args(arguments)
    record(options.cli.resolve(), options.out.resolve(), options.channel, options.pace)
    recorded = options.out / "board-demo.webm"
    stills = [options.out / f"beat-{beat}.png" for beat in (1, 2, 3)]
    if not recorded.is_file() or recorded.stat().st_size < 10_000 or not all(still.is_file() for still in stills):
        print("the recording or one of its stills was not written", file=sys.stderr)
        return 1
    print(f"recorded {recorded} ({recorded.stat().st_size} bytes) and a still of each beat; all three beats did what they say")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
