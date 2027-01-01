"""Film the starter board: a short, silent introduction in three beats.

    python scripts/record_board_film.py --cli PATH_TO_CORVID --out DIR

It makes the board with `corvid new board`, serves it, and films it the way
a product introduction is filmed: the application in a window on a black
background, in black, white and greys, a title for each beat, a cursor that moves to what it presses,
and a camera that moves in on the part that matters.

  1. A goal is written in the board's composer and becomes cards.
  2. One sentence names four cards and where each belongs; the model
     answers a typed step, and each card moves through the same action as
     its button.
  3. A field is renamed, and `corvid check` points at every place that breaks.

After each of the first two beats the window turns to the program and shows
the lines that did it, taken from the starter's own source as it is filmed:
the prompt that planned the goal, then the typed step the model answers
with and the lines that carry it out.

Then it shows the same feature written the usual way: the files of the
TypeScript version kept in `benches/comparisons/board_composer`, each with
its line count, beside the one Corvid file. The counts are taken as the
film is made, by that comparison's own counting rule, from the files
themselves and from the program being filmed.

Everything shown happened. The window holds the real application, driven
in a real browser; the cursor presses the real controls; the third beat is
the real output of `corvid check` on a copy of the starter with the field
renamed. The model's answers are the recorded ones the starter ships with,
which is what a new project runs on; with `--live MODEL` the board asks that
model as it is filmed, and the four cards its sentence means (one by name,
three by where they stand) are among those the model just planned. The film
says what is shown and nothing about how it was made. The run fails if a
beat did not do what its title says.

The film is drawn one frame at a time, so it is as smooth and as sharp as
the frame rate and size asked for, whatever the machine. `--frames-only`
draws every frame and holds every beat without writing the film, which is
how a check runs it where there is no `ffmpeg`. One part of the page
is left out of shot: the list of what was done in the person's name, which
fills with an entry for every step and means nothing to a viewer. DIR gets
`board-film.mp4`, and a still of each beat. `ffmpeg` must be installed.
"""
from __future__ import annotations

import argparse
import html
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "benches/comparisons/board_composer"))

import count_lines as comparison  # noqa: E402
import measure_actions_against_screenshots as board_harness  # noqa: E402
import record_board_demo as beats  # noqa: E402
import write_board_starter_answers as starter_answers  # noqa: E402

SCREEN = (1920, 1080)
APP = (1480, 960)
BAR = 44
STAGE_CENTRE = (960, 614)
WIDE = {"cx": APP[0] / 2, "cy": (APP[1] + BAR) / 2, "s": 0.84}
# The window stays below this, where the beat's title ends.
BELOW_THE_TITLE = 190
GOAL = "Launch the newsletter"
MOVE = "Move this one to Done"
TITLES = [
    "Write a goal. It becomes cards.",
    "Say where things stand. It runs the same action as the buttons.",
    "Rename a field. The compiler finds every place.",
    "The AI part is a function with a typed answer.",
    "The model picks a typed step. Your actions do the work.",
    "The same feature, the usual way.",
    "Written once. Checked everywhere.",
    "People work on the same board.",
]
WHAT_EACH_IS = {
    "shared/types.ts": "the shapes",
    "server/schemas.ts": "the shapes again, as checks",
    "server/model.ts": "the shapes again, for the model",
    "server/db.ts": "the shapes again, as tables",
    "server/routes.ts": "a route for each action",
    "web/api.ts": "the actions again, for the page",
    "web/Board.tsx": "the page",
}

STAGE = """<!doctype html><html><head><meta charset="utf-8"><style>
html,body{margin:0;width:100%;height:100%;overflow:hidden;background:#0a0a0a;}
body{font-family:Inter,system-ui,sans-serif;color:#ffffff;-webkit-font-smoothing:antialiased}
#title{position:absolute;left:0;right:0;top:62px;text-align:center;font:500 54px/1.15 'EB Garamond',Georgia,serif;letter-spacing:-.012em}
#note{position:absolute;left:0;right:0;bottom:12px;text-align:center;font:500 13px Inter,sans-serif;color:#6f6f6f;letter-spacing:.01em}
#said{position:absolute;left:0;right:0;top:131px;text-align:center;font:500 22px Inter,sans-serif;color:#a8a8a8}
#said b{font-weight:500;color:#ffffff}
#camera{position:absolute;left:0;top:0;transform-origin:0 0;will-change:transform}
#window{width:1480px;border-radius:14px;overflow:hidden;background:#0f0f0f;
  box-shadow:0 0 0 1.5px rgba(255,255,255,.36),0 44px 90px rgba(0,0,0,.7)}
#bar{height:44px;background:#1d1d1d;display:flex;align-items:center;gap:8px;padding:0 16px;box-sizing:border-box;border-bottom:1px solid rgba(255,255,255,.16)}
#bar i{width:12px;height:12px;border-radius:50%;background:#4a4a4a;display:block}
#bar span{margin:0 auto;transform:translateX(-30px);font:500 13px Inter,sans-serif;color:#8a8a8a;background:#0a0a0a;border-radius:7px;padding:5px 64px}
#app{display:block;border:0;width:1480px;height:960px;background:#0a0a0a}
#code{position:absolute;left:0;top:44px;width:1480px;height:960px;background:#0f0f0f;color:#ededed;box-sizing:border-box;padding:34px 56px;
  font:18.5px/1.54 'JetBrains Mono',ui-monospace,monospace;white-space:pre;overflow:hidden}
#code .dim{color:#7f7f7f} #code .gone{color:#7f7f7f;text-decoration:line-through} #code .new{color:#ffffff;font-weight:700} #code .ask{color:#ffffff} #code .bad{color:#ffffff;font-weight:700}
#code .kw{color:#ffffff;font-weight:700} #code .ty{color:#cfcfcf} #code .str{color:#9a9a9a} #code .line{display:block;padding:0 14px;margin:0 -14px}
#code .lit{background:rgba(255,255,255,.09)}
#code .files{font:500 22px/1 Inter,sans-serif;white-space:normal;padding:26px 30px 0}
#code .file{display:flex;align-items:center;gap:22px;height:62px;border-bottom:1px solid rgba(255,255,255,.09)}
#code .file b{font:500 21px 'JetBrains Mono',monospace;width:330px;flex:none;color:#ededed}
#code .file i{font-style:normal;color:#7f7f7f;width:430px;flex:none}
#code .file u{display:block;height:10px;border-radius:5px;background:#ffffff;text-decoration:none}
#code .file em{font:500 21px 'JetBrains Mono',monospace;font-style:normal;color:#ededed;margin-left:auto}
#code .sum{display:flex;align-items:baseline;gap:18px;padding:30px 0 0;font:500 30px Inter,sans-serif;color:#ededed}
#code .sum span{color:#7f7f7f;font-size:22px}
#code .fit{transform-origin:0 0}
#code .one{white-space:normal;height:100%;display:flex;flex-direction:column;align-items:center;justify-content:center;text-align:center;font-family:Inter,sans-serif;margin-top:-30px}
#code .one h2{margin:0;font:500 120px/1 'EB Garamond',Georgia,serif;color:#ffffff;letter-spacing:-.02em}
#code .one p{margin:22px 0 0;font:500 28px Inter,sans-serif;color:#bdbdbd}
#code .one small{display:block;margin-top:34px;font:400 21px/1.5 Inter,sans-serif;color:#7f7f7f;max-width:900px}
#code .caret{display:inline-block;width:10px;height:22px;background:#ffffff;vertical-align:-4px;margin-left:1px}
#cursor,#ripple,#title,#note,#said{pointer-events:none}
#cursor{position:absolute;left:0;top:0;width:28px;height:28px;will-change:transform;filter:drop-shadow(0 2px 3px rgba(0,0,0,.28))}
#ripple{position:absolute;left:0;top:0;width:56px;height:56px;margin:-28px 0 0 -28px;border-radius:50%;background:rgba(255,255,255,.22)}
#card{position:absolute;inset:0;background:#0a0a0a;display:flex;flex-direction:column;align-items:center;justify-content:center;text-align:center}
#card h1{margin:0;font:500 92px/1.08 'EB Garamond',Georgia,serif;letter-spacing:-.02em}
#card p{margin:26px 0 0;font:400 27px/1.4 Inter,sans-serif;color:#9a9a9a}
#card code{display:inline-block;margin-top:46px;font:500 24px 'JetBrains Mono',monospace;background:#161616;color:#ffffff;padding:16px 30px;border-radius:12px;box-shadow:0 0 0 1px rgba(255,255,255,.13)}
</style></head><body>
<div id="title"></div>
<div id="said"></div>
<div id="camera"><div id="window"><div id="bar"><i></i><i></i><i></i><span id="address">Project board</span></div>
<iframe id="app" src="/"></iframe><div id="code"></div></div></div>
<div id="note"></div>
<div id="ripple"></div>
<svg id="cursor" viewBox="0 0 28 28"><path d="M5 3l0 19 5.2-4.6 3.4 7.6 3.2-1.4-3.4-7.5 7-.5z" fill="#ffffff" stroke="#0a0a0a" stroke-width="1.6" stroke-linejoin="round"/></svg>
<div id="card"></div>
<script>
window.film = (s) => {
  const el = (id) => document.getElementById(id);
  el('title').textContent = s.title; el('title').style.opacity = s.titleOpacity;
  el('title').style.transform = `translateY(${(1 - s.titleOpacity) * 10}px)`;
  el('camera').style.transform = `translate(${s.centreX - s.cx * s.s}px, ${s.centreY - s.cy * s.s + s.windowDrop}px) scale(${s.s})`;
  el('camera').style.opacity = s.windowOpacity;
  const code = el('code');
  code.style.opacity = s.codeOpacity; code.style.display = s.codeOpacity > 0 ? 'block' : 'none';
  // The whole of what will be shown (s.codeFit) is measured once, hidden:
  // it is then drawn as large as the window allows and centred in it, and
  // stays put while its lines arrive.
  if (code.dataset.fit !== s.codeFit) {
    code.dataset.fit = s.codeFit; code.dataset.zoom = 1; code.dataset.top = 0; code.dataset.tall = 0; code.dataset.shown = '';
    if (s.codeFit) {
      const was = code.style.display, seen = code.style.visibility;
      code.style.display = 'block'; code.style.visibility = 'hidden';
      const style = getComputedStyle(code);
      const high = code.clientHeight - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom);
      const wide = code.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
      code.innerHTML = '<div class="fit"></div><span class="fit" style="display:inline-block"></span>';
      code.children[0].innerHTML = s.codeFit; code.children[1].innerHTML = s.codeFit;
      // Rows that fill the width (the list of files) keep their columns, so they grow only a little.
      const tall = code.children[0].offsetHeight, across = code.querySelector('.files') ? wide / 1.12 : code.children[1].offsetWidth;
      const zoom = Math.max(1, Math.min(1.32, high / tall, wide / across));
      code.dataset.zoom = zoom; code.dataset.tall = tall; code.dataset.top = Math.max(0, (high - tall * zoom) / 2 / zoom);
      code.innerHTML = ''; code.style.display = was; code.style.visibility = seen;
    }
  }
  const drawn = s.codeFit + '\u0000' + s.code;
  if (code.dataset.shown !== drawn) {
    code.dataset.shown = drawn;
    if (s.codeFit) {
      code.innerHTML = '<div class="fit"></div>';
      const fit = code.firstElementChild;
      fit.style.zoom = code.dataset.zoom; fit.style.marginTop = code.dataset.top + 'px'; fit.style.minHeight = code.dataset.tall + 'px';
      fit.innerHTML = s.code;
    } else { code.innerHTML = s.code; }
  }
  el("said").innerHTML = s.said ? '&ldquo;<b></b>&rdquo;' : ''; if (s.said) el("said").firstElementChild.textContent = s.said; el("said").style.opacity = s.saidOpacity;
  el("note").textContent = s.note; el("note").style.opacity = s.noteOpacity; el("address").textContent = s.address;
  el('cursor').style.transform = `translate(${s.cursorX}px, ${s.cursorY}px)`; el('cursor').style.opacity = s.cursorOpacity;
  el('ripple').style.transform = `translate(${s.rippleX}px, ${s.rippleY}px) scale(${0.35 + s.ripple * 0.9})`;
  el('ripple').style.opacity = s.ripple > 0 && s.ripple < 1 ? 1 - s.ripple : 0;
  el('card').style.opacity = s.cardOpacity; el('card').style.display = s.cardOpacity > 0 ? 'flex' : 'none';
  if (el('card').dataset.shown !== s.card) { el('card').innerHTML = s.card; el('card').dataset.shown = s.card; }
};
</script></body></html>"""

APP_LOOK = "(() => { if (document.getElementById('film-look')) return; const s = document.createElement('style'); s.id = 'film-look'; s.textContent = ':root{--sans:Inter,system-ui,sans-serif} [data-corvid-activity],#move-outcome{display:none}'; document.head.appendChild(s); })()"


def ease(t: float) -> float:
    """Slow in, slow out."""
    return t * t * (3 - 2 * t)


class Film:
    """The stage, its state, and the frames drawn so far."""

    def __init__(self, page, frames: Path, fps: int):
        self.page, self.frames, self.fps, self.count = page, frames, fps, 0
        # Requests under way, so a wait can tell "nothing is happening"
        # from "the answer has not come yet".
        self.under_way = set()
        page.on("request", self.under_way.add)
        page.on("requestfinished", self.under_way.discard)
        page.on("requestfailed", self.under_way.discard)
        self.state = {
            "title": "", "titleOpacity": 0.0, "centreX": STAGE_CENTRE[0], "centreY": STAGE_CENTRE[1], **WIDE,
            "windowOpacity": 0.0, "windowDrop": 40.0, "code": "", "codeOpacity": 0.0, "noteOpacity": 0.0,
            "cursorX": 1180.0, "cursorY": 900.0, "cursorOpacity": 0.0, "rippleX": 0.0, "rippleY": 0.0, "ripple": 0.0,
            "said": "", "saidOpacity": 0.0, "note": "", "codeFit": "", "card": "", "cardOpacity": 1.0, "address": "Project board",
        }

    @property
    def app(self):
        return self.page.frame_locator("#app")

    def draw(self) -> None:
        self.page.evaluate("s => window.film(s)", self.state)
        self.page.screenshot(path=str(self.frames / f"{self.count:05d}.jpg"), type="jpeg", quality=95)
        self.count += 1

    # The opening cards are written, not shown: a headline types itself in,
    # and one is deleted and written again. Quickly, so it reads as a hand
    # at work and never as a wait.

    def headline(self, text: str, shown: int, under: str = "", under_opacity: float = 0.0) -> None:
        """Put `text` on the card with its first `shown` letters written. The rest are there and unseen, so the line keeps its place as it is written."""
        written, to_come = html.escape(text[:shown]), html.escape(text[shown:])
        self.state["card"] = (
            f"<div><h1>{written}<span style='visibility:hidden'>{to_come}</span></h1>"
            f"<p style='opacity:{under_opacity:.3f}'>{html.escape(under) or '&nbsp;'}</p></div>"
        )

    def write_headline(self, text: str, a_second: float = 60, backwards: bool = False) -> None:
        """Write `text` letter by letter, or with `backwards` take it away from its end."""
        frames = max(1, round(len(text) / a_second * self.fps))
        for frame in range(1, frames + 1):
            done = round(len(text) * frame / frames)
            self.headline(text, len(text) - done if backwards else done)
            self.draw()

    def settle_headline(self, text: str, under: str, seconds: float) -> None:
        """The line is written: what stands under it comes in, then both are held."""
        coming = max(1, round(0.3 * self.fps))
        for frame in range(1, coming + 1):
            self.headline(text, len(text), under, ease(frame / coming))
            self.draw()
        self.hold(seconds)

    def take_headline_away(self, text: str, under: str = "") -> None:
        """What stands under the line goes, and the line is taken away from its end, on the same sheet."""
        going = max(1, round(0.12 * self.fps))
        for frame in range(1, going + 1):
            self.headline(text, len(text), under, 1.0 - ease(frame / going))
            self.draw()
        self.write_headline(text, a_second=120, backwards=True)
        self.hold(0.1)

    def hold(self, seconds: float) -> None:
        for _ in range(max(1, round(seconds * self.fps))):
            self.draw()

    def move(self, seconds: float, **to) -> None:
        """Bring the named numbers to their new values over `seconds`, eased; text changes at once."""
        start = {name: self.state[name] for name in to}
        steps = max(1, round(seconds * self.fps))
        for step in range(1, steps + 1):
            for name, end in to.items():
                self.state[name] = end if isinstance(end, str) else start[name] + (end - start[name]) * ease(step / steps)
            self.draw()

    def still(self, path: Path) -> None:
        self.page.evaluate("s => window.film(s)", self.state)
        self.page.screenshot(path=str(path))

    def title(self, text: str) -> None:
        if self.state["titleOpacity"] > 0:
            self.move(0.3, titleOpacity=0.0)
        self.state["title"] = text
        self.move(0.45, titleOpacity=1.0)

    def camera(self, seconds: float, locator=None, scale: float = 1.0) -> None:
        """Look at `locator`'s centre at `scale`, or at the whole window."""
        if locator is None:
            self.move(seconds, noteOpacity=1.0, **WIDE)
            return
        cx, cy = self.aimed(locator)
        # Close in on something low on the page, the window would rise over the
        # title: a notice at the top of the page moves all below it down.
        cy = min(cy, (STAGE_CENTRE[1] - BELOW_THE_TITLE) / scale)
        self.move(seconds, cx=cx, cy=cy, s=scale, noteOpacity=0.0)

    def aimed(self, locator) -> tuple[float, float]:
        """The window's own point under the locator's centre, from where it is drawn now."""
        box = locator.bounding_box()
        s, state = self.state["s"], self.state
        cx = (box["x"] + box["width"] / 2 - (state["centreX"] - state["cx"] * s)) / s
        cy = (box["y"] + box["height"] / 2 - (state["centreY"] - state["cy"] * s)) / s
        return cx, cy

    def point_at(self, locator, seconds: float = 0.7, across: float = 0.5) -> None:
        box = locator.bounding_box()
        self.move(seconds, cursorX=box["x"] + box["width"] * across - 5, cursorY=box["y"] + box["height"] / 2 - 3, cursorOpacity=1.0)

    def press(self, locator, then=None) -> None:
        """The cursor is on `locator`: show the press, and press it. `then` runs once the page has answered, before the next frame."""
        self.state.update(rippleX=self.state["cursorX"] + 5, rippleY=self.state["cursorY"] + 3, ripple=0.0)
        self.move(0.12, ripple=0.4)
        locator.click()
        self.settle()
        if then:
            then()
        self.move(0.24, ripple=1.0)
        self.state["ripple"] = 0.0

    # What the page did is real and is on the page the moment it answers.
    # A viewer cannot see a change that happens between two frames, so the
    # film shows it happening: new cards arrive one after another, and a
    # moved card travels from where it was to where it is.

    @property
    def inside(self):
        """The application's own page, inside the window."""
        return self.page.frames[-1]

    def card(self, title: str):
        return self.app.get_by_role("region", name=title, exact=True)

    def place(self, title: str) -> list[float]:
        """Where a card is drawn in the application's page."""
        return self.card(title).evaluate("e => { const r = e.getBoundingClientRect(); return [r.x, r.y, r.width]; }")

    def not_yet(self, titles: list[str]) -> None:
        for title in titles:
            self.card(title).evaluate("e => { e.style.opacity = '0'; }")

    def arrive(self, titles: list[str], each: float = 0.34) -> None:
        steps = max(1, round(each * self.fps))
        for title in titles:
            card = self.card(title)
            for step in range(1, steps + 1):
                card.evaluate("(e, p) => { e.style.opacity = p; e.style.transform = `translateY(${(1 - p) * 12}px)`; }", ease(step / steps))
                self.draw()
            card.evaluate("e => { e.style.opacity = ''; e.style.transform = ''; }")

    def lift(self, title: str, start: list[float]) -> list[float]:
        """The card is now where it was moved to: put a copy of it back where it was, hide the card, and say where it is."""
        return self.card(title).evaluate(
            """(e, [s, mark]) => {
                const r = e.getBoundingClientRect();
                const copy = e.cloneNode(true);
                copy.dataset.filmTravelling = mark;
                copy.style.cssText += `;position:fixed;margin:0;z-index:9999;left:${s[0]}px;top:${s[1]}px;width:${s[2]}px;box-sizing:border-box;`;
                e.parentNode.appendChild(copy);
                e.dataset.filmHome = mark;
                e.style.visibility = 'hidden';
                return [r.x, r.y, r.width];
            }""",
            [start, title],
        )

    def lift_every_moved(self, was: dict[str, list[float]], carried) -> dict[str, tuple[list[float], list[float]]]:
        """Each card that is drawn elsewhere than it `was`, lifted, with where it goes from and to: the ones the sentence named (`carried`), and the ones that make room for them or close up after them. The named ones are lifted last, so they pass over the others."""
        moved = [title for title, start in was.items() if max(abs(now - then) for now, then in zip(self.place(title)[:2], start[:2])) > 0.5]
        return {title: (was[title], self.lift(title, was[title])) for title in sorted(moved, key=lambda title: title in carried)}

    def travel(self, journeys: dict[str, tuple[list[float], list[float]]], seconds: float = 1.0) -> None:
        """Carry each card's copy from where it was to where it is, lifted off the page on the way, all at the same time, then show the cards themselves."""
        steps = max(1, round(seconds * self.fps))
        for step in range(1, steps + 1):
            t = ease(step / steps)
            placed = []
            for title, (start, end) in journeys.items():
                placed.append([title, start[0] + (end[0] - start[0]) * t, start[1] + (end[1] - start[1]) * t, 4 * t * (1 - t)])
            self.inside.evaluate(
                """(placed) => {
                    for (const [mark, x, y, l] of placed) {
                        const copy = [...document.querySelectorAll('[data-film-travelling]')].find(c => c.dataset.filmTravelling === mark);
                        copy.style.left = x + 'px'; copy.style.top = y + 'px';
                        copy.style.transform = `scale(${1 + l * 0.035})`;
                        copy.style.boxShadow = `0 ${4 + l * 22}px ${10 + l * 40}px rgba(0,0,0,${0.06 + l * 0.16})`;
                    }
                }""",
                placed,
            )
            self.draw()
        self.land(journeys)

    def land(self, journeys: dict[str, tuple[list[float], list[float]]]) -> None:
        """The journey is over: the copies go, and the cards themselves are shown where they are, which must be where each was taken to."""
        self.inside.evaluate("() => { document.querySelectorAll('[data-film-travelling]').forEach(c => c.remove()); document.querySelectorAll('[data-film-home]').forEach(home => { home.style.visibility = ''; delete home.dataset.filmHome; }); }")
        for title, (_, end) in journeys.items():
            place = self.place(title)
            if max(abs(place[0] - end[0]), abs(place[1] - end[1])) > 1:
                raise RuntimeError(f"`{title}` was taken to {end[:2]} and is drawn at {place[:2]}: a viewer sees it jump")

    def carry(self, title: str, journeys: dict[str, tuple[list[float], list[float]]], seconds: float = 1.1) -> None:
        """A person drags a card: its copy goes from where it was to where it is, held by the pointer the whole way, and is set down. The cards that make room for it slide as it comes."""
        copy = self.app.locator(f'[data-film-travelling="{title}"]')
        held = copy.bounding_box()
        grip = (self.state["cursorX"] - held["x"], self.state["cursorY"] - held["y"])
        steps = max(1, round(seconds * self.fps))
        for step in range(0, steps + 1):
            t = ease(step / steps)
            # Lifted as it is picked up, held up while it is carried, and lowered as it is set down.
            lifted = min(1.0, step / max(1, steps * 0.15), (steps - step) / max(1, steps * 0.15))
            self.inside.evaluate(
                """(placed) => {
                    for (const [mark, x, y, l] of placed) {
                        const copy = [...document.querySelectorAll('[data-film-travelling]')].find(c => c.dataset.filmTravelling === mark);
                        copy.style.left = x + 'px'; copy.style.top = y + 'px';
                        if (l === null) continue;
                        copy.style.transform = `scale(${1 + l * 0.03}) rotate(${l * 1.2}deg)`;
                        copy.style.boxShadow = `0 ${4 + l * 20}px ${10 + l * 36}px rgba(0,0,0,${0.06 + l * 0.16})`;
                    }
                }""",
                [[one, start[0] + (end[0] - start[0]) * t, start[1] + (end[1] - start[1]) * t, lifted if one == title else None] for one, (start, end) in journeys.items()],
            )
            now = copy.bounding_box()
            self.state.update(cursorX=now["x"] + grip[0], cursorY=now["y"] + grip[1])
            self.draw()
        self.land(journeys)

    def settle(self) -> None:
        """Wait until no request is under way and the application's page has stopped changing; no frame is drawn meanwhile."""
        app = self.page.frames[-1]
        deadline, quiet_since, last = time.monotonic() + 120, None, None
        while time.monotonic() < deadline:
            self.page.wait_for_timeout(60)
            try:
                now = app.content()
            except Exception:  # between two documents
                now = None
            if not self.under_way and now is not None and now == last:
                quiet_since = quiet_since or time.monotonic()
                if time.monotonic() - quiet_since >= 0.5:
                    break
            else:
                quiet_since = None
            last = now
        app.evaluate(APP_LOOK)

    def show_program(self, title: str, lines: list[str], lit: tuple[int, int], still: Path) -> None:
        """Turn the window to the program: its lines arrive, the ones that matter are picked out, and the window turns back."""
        self.title(title)
        self.state.update(code=program_view(lines, 0, None), codeFit=program_view(lines, len(lines), None), address="board/src/main.cor")
        self.move(0.45, codeOpacity=1.0, noteOpacity=0.0)
        for shown in range(1, len(lines) + 1):
            self.state["code"] = program_view(lines, shown, None)
            self.hold(0.03)
        self.hold(0.35)
        self.state["code"] = program_view(lines, len(lines), lit)
        self.hold(2.0)
        self.still(still)
        self.state["address"] = "Project board"
        self.move(0.45, codeOpacity=0.0, noteOpacity=1.0)

    def show_usual_way(self, usual: dict[str, int], corvid_lines: int, still: Path) -> None:
        """The same feature's files the usual way, one after another with their lengths, then the one Corvid file."""
        self.title(TITLES[5])
        self.state.update(code=files_view(usual, 0, False), codeFit=files_view(usual, len(usual), True), address="the usual way: TypeScript")
        self.move(0.45, codeOpacity=1.0, noteOpacity=0.0)
        for shown in range(1, len(usual) + 1):
            self.state["code"] = files_view(usual, shown, False)
            self.hold(0.2)
        self.hold(0.3)
        self.state["code"] = files_view(usual, len(usual), True)
        self.hold(2.0)
        self.still(still)
        self.move(0.35, codeOpacity=0.0)
        self.title(TITLES[6])
        self.state.update(code=one_file_view(corvid_lines), codeFit="", address="board/src/main.cor")
        self.move(0.45, codeOpacity=1.0)
        self.hold(2.2)
        self.still(still.with_name("one-file.png"))
        self.state["address"] = "Project board"
        self.move(0.45, codeOpacity=0.0, noteOpacity=1.0)

    # The third beat, in its three steps: the Card table is shown, the field
    # is renamed in it, and `corvid check` is run and answers.

    def show_table(self, source_lines: list[str], check_lines: list[str]) -> None:
        self.state["code"] = code_beat(source_lines, -1, check_lines, 0, False)
        self.state["codeFit"] = code_beat(source_lines, 4, check_lines, len(check_lines), True)
        self.state["address"] = "board/src/main.cor"
        self.move(0.5, codeOpacity=1.0, noteOpacity=0.0)
        self.hold(0.6)

    def rename_field(self, source_lines: list[str], check_lines: list[str]) -> None:
        for typed in range(0, 5):
            self.state["code"] = code_beat(source_lines, typed, check_lines, 0, False)
            self.hold(0.16)
        self.hold(0.5)

    def check_renamed(self, source_lines: list[str], check_lines: list[str]) -> None:
        for shown in range(0, len(check_lines) + 1):
            self.state["code"] = code_beat(source_lines, 4, check_lines, shown, True)
            self.hold(0.4 if shown == 0 else 0.09)

    def type_into(self, field, text: str, per_second: float = 24) -> None:
        field.fill("")
        self.state.update(said="", saidOpacity=0.0)
        self.hold(0.25)
        every = max(1, round(self.fps / per_second))
        for typed in range(1, len(text) + 1):
            field.fill(text[:typed])
            self.state["said"] = text[:typed]
            for _ in range(every):
                self.draw()


KEYWORDS = ("prompt", "agent", "action", "choice", "type", "table", "calc", "return", "match", "requires", "try", "else", "atomic", "for", "in", "key", "where")


def coloured(line: str, in_text: bool) -> tuple[str, bool]:
    """One line of Corvid with its words coloured; `in_text` is whether it is inside a prompt's text."""
    if '"""' in line:
        return f"<span class='str'>{html.escape(line)}</span>", not in_text
    if in_text:
        return f"<span class='str'>{html.escape(line)}</span>", True
    out, word, text = [], "", None
    for char in line + " ":
        if text is not None:
            text += char
            if char == '"' and not text.endswith('\\"'):
                out.append(f"<span class='str'>{html.escape(text)}</span>")
                text = None
            continue
        if char.isalnum() or char == "_":
            word += char
            continue
        if word:
            kind = "kw" if word in KEYWORDS else "ty" if word[0].isupper() else ""
            out.append(f"<span class='{kind}'>{word}</span>" if kind else word)
            word = ""
        if char == '"':
            text = char
        else:
            out.append(html.escape(char))
    if text is not None:
        out.append(f"<span class='str'>{html.escape(text)}</span>")
    return "".join(out).rstrip(), False


def paragraphs(source: str, starts: list[str]) -> list[str]:
    """The declarations of `source` that begin with each of `starts`, in that order, as lines with a blank between."""
    blocks = source.split("\n\n")
    lines: list[str] = []
    for start in starts:
        found = next((block for block in blocks if block.startswith(start)), None)
        if found is None:
            raise RuntimeError(f"the starter no longer declares `{start}`, which the film shows")
        lines += ([""] if lines else []) + found.splitlines()
    return lines


def program_view(lines: list[str], shown: int, lit: tuple[int, int] | None) -> str:
    """The first `shown` lines of the program, coloured, with lines `lit[0]..lit[1]` picked out."""
    out, in_text = ["<span class='dim'># src/main.cor</span>"], False
    for number, line in enumerate(lines[:shown]):
        text, in_text = coloured(line, in_text)
        mark = " lit" if lit and lit[0] <= number <= lit[1] else ""
        out.append(f"<span class='line{mark}'>{text or ' '}</span>")
    return "".join(part if part.startswith("<span class='line") else part + "\n" for part in out)


def files_view(usual: dict[str, int], shown: int, summed: bool) -> str:
    """The usual way's files, the first `shown` of them, each with what it is and how long it is."""
    longest = max(usual.values())
    rows = []
    for name, lines in list(usual.items())[:shown]:
        rows.append(f"<div class='file'><b>{html.escape(name)}</b><i>{html.escape(WHAT_EACH_IS[name])}</i><u style='width:{round(380 * lines / longest)}px'></u><em>{lines}</em></div>")
    total = f"<div class='sum'>{sum(usual.values())} lines<span>in {len(usual)} files, for this one feature</span></div>" if summed else ""
    return f"<div class='files'>{''.join(rows)}{total}</div>"


def one_file_view(lines: int) -> str:
    return (
        f"<div class='one'><h2>{lines} lines</h2><p>one Corvid file, for the whole board</p>"
        "<small>It also signs people in, keeps a history with undo, and updates every open page. The usual way's count leaves those out.</small></div>"
    )


def code_beat(source_lines: list[str], typed: int, check_lines: list[str], shown: int, asking: bool) -> str:
    """The editor and terminal of the third beat, with `typed` letters of the new name and `shown` lines of the check."""
    old, new = "title", "name"
    out = []
    for line in source_lines:
        if line.strip().startswith(old + ":"):
            rest = html.escape(line.split(old, 1)[1])
            indent = html.escape(line[: len(line) - len(line.lstrip())])
            if typed < 0:
                out.append(f"{indent}{old}{rest}")
            else:
                caret = "<span class='caret'></span>" if typed < len(new) else ""
                out.append(f"{indent}<span class='new'>{new[:typed]}</span>{caret}{rest}")
        else:
            out.append(html.escape(line))
    text = "<span class='dim'># src/main.cor</span>\n" + "\n".join(out)
    if asking:
        text += "\n\n<span class='ask'>$ corvid check</span>\n"
        text += "\n".join(f"<span class='{'bad' if 'error' in line else 'dim' if not line.strip() else ''}'>{html.escape(line)}</span>" for line in check_lines[:shown])
    return text


def card_table(source: str) -> list[str]:
    """The lines of the program's Card table, which the third beat renames a field in."""
    at = source.index("table Card:")
    return source[at:].split("\n\n", 1)[0].splitlines()[:9]


def first_place(said: str) -> list[str]:
    """Of what `corvid check` said: the first place it points at, whole, and a count of the rest."""
    found = said.count("error:")
    lines = [line.rstrip() for line in said.split("\n[E", 1)[0].splitlines() if line.strip() and "Help:" not in line]
    if found > 1:
        lines += ["", f"... and {found - 1} more places, each named the same way."]
    return lines


def serve_board(cli: Path, home: Path, live: str | None = None) -> tuple[subprocess.Popen, str]:
    """Make the board in `home`, give it its first cards and serve it: the server, to be stopped by the caller, and its address."""
    board_harness.corvid(cli, home, "new", "board")
    project = home / "board"
    board_harness.corvid(cli, project, "migrate", "up")
    board_harness.corvid(cli, project, "run", "src/main.cor", "--target", "interp")
    serving = beats.environment()
    if live:
        # The board asks the model named, with the key this process was given.
        settings = project / "corvid.toml"
        settings.write_text(settings.read_text(encoding="utf-8").replace('answers = "recorded"', 'answers = "live"'), encoding="utf-8")
        serving = dict(os.environ, CORVID_MODEL=live)
        serving.pop("CORVID_ANSWERS", None)
    served = subprocess.Popen([str(cli), "serve", "--dev-sign-in", "--listen", "127.0.0.1:0"], cwd=project, env=serving, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    try:
        url = next(line.split("listening on ", 1)[1].strip() for line in served.stdout if line.startswith("corvid serve: listening on "))
    except BaseException:
        served.terminate()
        raise
    return served, url


def open_stage(playwright, url: str, channel: str | None, scale: float, screen: tuple[int, int] = SCREEN, stage: str = STAGE):
    """Sign a person in to the board at `url` and open the stage in a browser `screen` in size: the browser, the board as that person, and the page."""
    board = board_harness.Board(url)
    browser = playwright.chromium.launch(channel=channel)
    context = browser.new_context(viewport={"width": screen[0], "height": screen[1]}, device_scale_factor=scale, color_scheme="dark")
    context.add_cookies([{"url": url, "name": name, "value": value, "httpOnly": name == "corvid_session"} for name, value in board.cookies.items()])
    page = context.new_page()
    # The stage is served from the application's own address, so the
    # window inside it is the same site and keeps its sign-in.
    page.route(url + "/__film", lambda route: route.fulfill(content_type="text/html", body=stage))
    page.goto(url + "/__film")
    return browser, board, page


def encode_film(frames: Path, fps: int, film_path: Path, screen: tuple[int, int] = SCREEN) -> None:
    """Make the film at `film_path` from the frames drawn, `screen` in size."""
    if shutil.which("ffmpeg") is None:
        raise RuntimeError("the frames are drawn, but `ffmpeg` is not installed to make the film from them; install it, or pass --frames-only to check the beats without a film")
    encoded = subprocess.run(
        ["ffmpeg", "-y", "-loglevel", "error", "-framerate", str(fps), "-i", str(frames / "%05d.jpg"),
         "-vf", f"scale={screen[0]}:{screen[1]}:flags=lanczos", "-c:v", "libx264", "-preset", "slow", "-crf", "16",
         "-pix_fmt", "yuv420p", "-movflags", "+faststart", str(film_path)],
        capture_output=True, text=True,
    )
    if encoded.returncode != 0:
        raise RuntimeError(f"ffmpeg did not write the film:\n{encoded.stderr}")


def record(cli: Path, out: Path, channel: str | None, fps: int, scale: float, encode: bool = True, live: str | None = None) -> int:
    """Film the board into `out`, and say how many frames were drawn. With `encode` off the frames are drawn and every beat is held, and no film is written."""
    from playwright.sync_api import sync_playwright

    out.mkdir(parents=True, exist_ok=True)
    frames = out / "frames"
    shutil.rmtree(frames, ignore_errors=True)
    frames.mkdir()
    with TemporaryDirectory() as first, TemporaryDirectory() as second, sync_playwright() as playwright:
        said = beats.renamed_check(cli, Path(second))
        source = (Path(second) / "board/src/main.cor").read_text(encoding="utf-8").replace(beats.RENAMED_TO, beats.RENAMED_FROM)
        source_lines = card_table(source)
        check_lines = first_place(said)
        planning = paragraphs(source, ["type NewCard:", "prompt plan(", "agent add_planned("])
        stepping = paragraphs(source, ["type CardMove:", "choice Step:", "prompt next_step(", "agent carried_out("])
        # Both sides by the comparison's one rule: a line that is not blank and not only a comment.
        usual = comparison.count()["usual"]
        corvid_lines = sum(1 for line in source.splitlines() if line.strip() and not line.strip().startswith("#"))

        served, url = serve_board(cli, Path(first), live)
        try:
            browser, board, page = open_stage(playwright, url, channel, scale)
            film = Film(page, frames, fps)
            film.settle()
            page.evaluate("document.fonts.ready")
            app = film.app

            # Opening.
            claim, under_claim = "One language for the whole app.", "The screen, the server and the AI, in one Corvid file."
            film.headline(claim, 0)
            film.hold(0.25)
            film.write_headline(claim)
            film.settle_headline(claim, under_claim, 1.1)
            # One sheet: each line is taken away and the next written where it stood.
            film.take_headline_away(claim, under_claim)
            # The longer count is written, taken away, and the shorter one written in its place.
            usual_way, in_corvid = f"{sum(usual.values())} lines the usual way.", f"{corvid_lines} lines in Corvid."
            film.write_headline(usual_way)
            film.hold(0.9)
            film.take_headline_away(usual_way)
            film.write_headline(in_corvid)
            film.settle_headline(in_corvid, "The whole board, in one file.", 1.4)
            film.move(0.6, cardOpacity=0.0, windowOpacity=1.0, windowDrop=0.0, noteOpacity=1.0)
            film.hold(0.3)

            # 1. A goal becomes cards.
            film.title(TITLES[0])
            composer = app.locator("[name=message]")
            send = app.get_by_role("button", name="Send")
            film.camera(0.75, composer, 1.55)
            film.point_at(composer, 0.55, across=0.74)
            film.type_into(composer, GOAL)
            film.hold(0.3)
            film.camera(0.7)
            film.point_at(send, 0.5)
            seeded = set(board.cards())
            planned: list[str] = []

            def the_plan_landed() -> None:
                planned.extend(title for title in board.cards() if title not in seeded)
                film.not_yet(planned)

            film.press(send, then=the_plan_landed)
            film.move(0.3, cursorOpacity=0.0)
            film.arrive(planned, each=0.28)
            film.move(0.3, saidOpacity=0.0)
            film.hold(0.9)
            film.still(out / "beat-1.png")
            film.show_program(TITLES[3], planning, (5, 9), out / "code-1.png")
            cards = board.cards()
            if not 3 <= len(planned) <= 5 or any(cards.get(title) != "Planned" for title in planned):
                raise RuntimeError(f"the goal did not become three to five planned cards, which is what fits the window: {planned}")
            if not live and planned != beats.PLANNED:
                raise RuntimeError(f"the recorded plan is no longer these cards: {beats.PLANNED}; it made {planned}")

            # 2. One sentence moves four cards, each through the action its button uses.
            film.title(TITLES[1])
            film.camera(0.75, composer, 1.55)
            film.point_at(composer, 0.55, across=0.74)
            if live:
                # The model's own cards, said as a person looking at the board
                # says them: one loosely by name, the rest by where they stand.
                four = {"Plan the release": "Done", planned[0]: "InProgress", planned[1]: "InProgress", planned[2]: "Done"}
                said = starter_answers.BY_PLACE
            else:
                four, said = starter_answers.FOUR, starter_answers.MOVE_FOUR
            film.type_into(composer, said, per_second=30)
            film.hold(0.4)
            film.camera(0.7)
            was = {title: film.place(title) for title in board.cards()}
            journeys: dict[str, tuple[list[float], list[float]]] = {}
            film.point_at(send, 0.5)
            film.press(send, then=lambda: journeys.update(film.lift_every_moved(was, four)))
            film.move(0.3, cursorOpacity=0.0)
            film.hold(0.25)
            film.travel(journeys)
            film.move(0.3, saidOpacity=0.0)
            film.hold(1.5)
            film.still(out / "beat-2.png")
            moved = board.cards()
            unclaimed = [title for title in planned if moved.get(title) == "Planned"]
            if unclaimed:
                # Nothing asks the model after this, so a name on the board changes no answer.
                film.title(TITLES[7])
                mine = film.card(unclaimed[0])
                film.point_at(mine, 0.6)
                mine.hover()
                film.settle()
                film.hold(0.7)
                take = mine.get_by_role("button", name="Take", exact=True)
                film.point_at(take, 0.45)
                film.press(take)
                film.hold(1.3)
                film.still(out / "taken.png")
                if mine.locator("[data-corvid-avatar]").count() != 1:
                    raise RuntimeError(f"taking `{unclaimed[0]}` did not make it the person's own")
                # And they start it themselves: the card is dragged to In
                # progress, as the board's own line says it can be. The drag
                # is a real one, on the page; the film shows it being carried.
                film.point_at(mine.get_by_role("heading"), 0.45, across=0.3)
                film.hold(0.2)
                was = {title: film.place(title) for title in board.cards()}
                mine.drag_to(app.get_by_role("region", name="In progress", exact=True))
                film.settle()
                if board.cards().get(unclaimed[0]) != "InProgress":
                    raise RuntimeError(f"dragging `{unclaimed[0]}` to In progress did not move it there: {board.cards()}")
                # A card shows its buttons while the pointer is on it or the
                # keyboard is in it. The browser's own pointer rests on another
                # card and the keyboard in this one: both are taken away, so
                # each card is measured as it will stay.
                page.mouse.move(2, 2)
                film.inside.evaluate("() => document.activeElement?.blur()")
                film.settle()
                film.carry(unclaimed[0], film.lift_every_moved(was, [unclaimed[0]]))
                film.hold(1.0)
                film.still(out / "carried.png")
                film.move(0.3, cursorOpacity=0.0)
            film.show_program(TITLES[4], stepping, (10, 18), out / "code-2.png")
            film.show_usual_way(usual, corvid_lines, out / "usual-way.png")
            astray = {title: moved.get(title) for title, column in four.items() if moved.get(title) != column}
            if astray:
                raise RuntimeError(f"the sentence did not move these cards where it said: {astray}")

            # 3. A renamed field, and every place that breaks.
            film.title(TITLES[2])
            film.show_table(source_lines, check_lines)
            film.rename_field(source_lines, check_lines)
            film.check_renamed(source_lines, check_lines)
            film.hold(2.0)
            film.still(out / "beat-3.png")

            # Closing.
            film.state["card"] = "<h1>Corvid</h1><p>One language for building AI applications, end to end.</p><code>corvid new board</code>"
            film.move(0.6, cardOpacity=1.0)
            film.hold(2.0)
            browser.close()
        finally:
            served.terminate()

    if not encode:
        shutil.rmtree(frames, ignore_errors=True)
        return film.count
    encode_film(frames, fps, out / "board-film.mp4")
    (out / "film.json").write_text(json.dumps({"frames": film.count, "fps": fps, "seconds": round(film.count / fps, 1)}), encoding="utf-8")
    shutil.rmtree(frames, ignore_errors=True)
    return film.count


def main(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(description="Film the starter board: a short, silent introduction in three beats.")
    parser.add_argument("--cli", type=Path, required=True, help="the corvid command to use")
    parser.add_argument("--out", type=Path, required=True, help="where to write board-film.mp4 and a still of each beat")
    parser.add_argument("--channel", help="an installed browser to use (`msedge`, `chrome`) in place of the one Playwright downloads")
    parser.add_argument("--fps", type=int, default=60, help="frames a second; a check uses a small number")
    parser.add_argument("--scale", type=float, default=2.0, help="how many pixels are drawn for each one in the film, before it is sized down; 2 is sharpest")
    parser.add_argument("--live", metavar="MODEL", help="film the board asking this model, as CORVID_MODEL takes it, in place of its recorded answers; needs the provider's key in the environment and makes about four paid calls")
    parser.add_argument("--frames-only", action="store_true", help="draw every frame and hold every beat, and write no film; needs no `ffmpeg`. A check uses it")
    options = parser.parse_args(arguments)
    drawn = record(options.cli.resolve(), options.out.resolve(), options.channel, options.fps, options.scale, encode=not options.frames_only, live=options.live)
    filmed = options.out / "board-film.mp4"
    stills = [options.out / f"beat-{beat}.png" for beat in (1, 2, 3)]
    if options.frames_only:
        if drawn < 10 or not all(still.is_file() for still in stills):
            print("the frames or one of the stills were not drawn", file=sys.stderr)
            return 1
        print(f"drew {drawn} frames and a still of each beat; all three beats did what they say (no film written)")
        return 0
    if not filmed.is_file() or filmed.stat().st_size < 50_000 or not all(still.is_file() for still in stills):
        print("the film or one of its stills was not written", file=sys.stderr)
        return 1
    print(f"filmed {filmed} ({filmed.stat().st_size} bytes) and a still of each beat; all three beats did what they say")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
