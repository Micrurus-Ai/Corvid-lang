"""Film the starter board for a feed: two short, silent cuts with captions.

    python scripts/record_board_social.py --cli PATH_TO_CORVID --out DIR --cut linkedin
    python scripts/record_board_social.py --cli PATH_TO_CORVID --out DIR --cut reddit

Both are made the way `record_board_film.py` makes its film, with its
stage, its cursor, its camera and its checks: the board is made with
`corvid new board`, served, and driven in a real browser, and each frame
is drawn one at a time. They differ from that film in size, in what they
show and in where the words stand. And they show the window whole, as a
person using the board sees it, with every card inside it and no line of
the program running off its edge. The camera goes in once, on the
composer while the goal is written in it, and comes back; while cards
move, the whole board is in view.

`--cut linkedin` is a square, 1080 by 1080, for a feed watched without
sound and often on a phone. The words are large and stand above the
window, one idea at a time, each long enough to read, with one word of
each picked out. The board is served to a window 1300 wide, the
narrowest it lays its three columns side by side in. It opens on movement.

  1. One sentence is sent from the board's composer and four cards go to
     their columns.
  2. A card of words: the name of the language.
  3. A goal is written in the composer and becomes cards.
  4. The window turns to the program: the lines that serve the page, an
     action, a table and a prompt, each picked out in turn; the whole
     file from its first line to its last, with its length; then the
     files of the same feature written the usual way, with theirs. Both
     lengths are counted as the film counts them, by the one rule of
     `benches/comparisons/board_composer`.
  5. The action that moves a card, and the line in it that lets an
     assistant use it.
  6. A closing card with the name and where to find it.

The board is driven in the order things happen: the goal first, then the
sentence about the cards it made. The film shows the sentence first. Each
part is drawn once and shown once; `captions.json` says which frames, as
they were drawn, stand where in the film.

`--cut reddit` is 1920 by 1080, for programmers. The words are small and
stand under the window.

  1. The program's Card table.
  2. A field is renamed in it.
  3. `corvid check` answers: the first place it points at, whole, then
     every place it points at.
  4. A closing card with the name and where to find it.

Everything shown happened. The window holds the real application; the
cursor presses the real controls; the lines of the program are read from
the starter as it is filmed; the compiler's answer is the real output of
`corvid check` on a copy of the starter with the field renamed. The run
fails if a goal did not become cards, if the sentence did not move its
four cards where it said, if the board's composer, a column or a card is
not wholly inside the window, if a line of the program runs past the
window's edge, or if the compiler pointed anywhere but the kinds of place
the words under it name: the page and the assistant's steps.

`--frames-only` draws every frame and holds every beat without writing
the film, which is how a check runs it where there is no `ffmpeg`. DIR
gets `corvid-linkedin.mp4` or `corvid-reddit.mp4`, stills of the cut, and
`captions.json`, which says when each line of words is on screen.
`ffmpeg` must be installed to write the film.
"""
from __future__ import annotations

import argparse
import html
import json
from pathlib import Path
import re
import shutil
import sys
from tempfile import TemporaryDirectory

sys.path.insert(0, str(Path(__file__).resolve().parent))

import record_board_film as film  # noqa: E402
from record_board_film import beats, comparison, starter_answers  # noqa: E402

WHERE = "github.com/Micrurus-Ai/Corvid-lang"
GROUND, INK, QUIET = "#121110", "#f3eee2", "#9c9588"
BAR = film.BAR
OUT_OF_SHOT = "out of shot"

# What both cuts change in the film's stage: a dark ground, no note under
# the window, no line repeating what is typed, and long lines of the
# program that may turn at the window's edge and go on under themselves.
COMMON = f"""
html,body{{background:{GROUND}}} body{{color:{INK}}}
#note,#said{{display:none}}
#frame{{position:absolute;inset:0}}
#ring,#mark{{position:absolute;pointer-events:none}}
#title{{color:{INK}}}
#card{{background:{GROUND};color:{INK}}}
#card h1{{font:500 150px/1 'EB Garamond',Georgia,serif;letter-spacing:-.02em;margin:0}}
#card .where{{font:500 30px 'JetBrains Mono',monospace;color:{QUIET};letter-spacing:-.01em}}
#code .wrapped{{white-space:pre-wrap;overflow-wrap:anywhere}}
#code .wrapped .line{{padding-left:calc(14px + 8ch);text-indent:-8ch}}
"""

# The film's stage writes the words as they are. These cuts pick one word
# of a line out: the stage is told which, by the line, and marks it.
PICKED_OUT = """<script>(() => {
  const base = window.film;
  window.film = (s) => {
    base(s);
    const title = document.getElementById('title'), strong = (s.strong || {})[s.title];
    const at = strong ? s.title.indexOf(strong) : -1;
    if (at < 0) return;
    const line = document.createElement('span'), word = document.createElement('b');
    word.textContent = strong;
    line.append(s.title.slice(0, at), word, s.title.slice(at + strong.length));
    title.replaceChildren(line);
  };
})();</script>"""


class Look:
    """How one cut is laid out: the size of the film, of the application's window, and of the part of the film the window fills."""

    def __init__(self, name: str, screen: tuple[int, int], app: tuple[int, int], seen: tuple[float, float, float, float], style: str):
        self.name, self.screen, self.app = name, screen, app
        # The part of the film the window fills, and is seen through when the camera goes in: left, top, width, height.
        self.seen = seen
        self.window = (app[0], app[1] + BAR)
        self.scale = min(seen[2] / self.window[0], seen[3] / self.window[1])
        # The window whole, which is how these cuts show it but for a moment.
        self.whole = {"cx": self.window[0] / 2, "cy": self.window[1] / 2, "s": self.scale}
        self.centre = (seen[0] + seen[2] / 2, seen[1] + seen[3] / 2)
        left, top, width, height = seen
        corner = f"{14 * self.scale:.1f}px"
        sized = f"#window{{width:{app[0]}px;box-shadow:none}} #app,#code{{width:{app[0]}px;height:{app[1]}px}}"
        ring = f"#ring{{left:{left}px;top:{top}px;width:{width}px;height:{height}px;box-sizing:border-box;border-radius:{corner};border:1px solid rgba(243,238,226,.16)}}"
        # The window is seen through a frame of its own size when whole, so that going in on it never covers the words.
        clip = f"#frame{{clip-path:inset({top}px {screen[0] - left - width}px {screen[1] - top - height}px {left}px round {corner})}}"
        self.stage = staged(COMMON + sized + ring + clip + style)


def staged(style: str) -> str:
    """The film's stage with `style` added, the window put in a frame it is seen through, a place for the name, and a word of each line picked out."""
    stage = film.STAGE
    changes = [
        ("</style>", style + "</style>"),
        ('<div id="camera">', '<div id="frame"><div id="camera">'),
        ('<div id="note"></div>', '</div><div id="ring"></div><div id="mark">Corvid</div><div id="note"></div>'),
        ("</body>", PICKED_OUT + "</body>"),
    ]
    for old, new in changes:
        if stage.count(old) != 1:
            raise RuntimeError(f"the film's stage no longer has `{old}` once, which these cuts build on")
        stage = stage.replace(old, new)
    return stage


# The board lays its three columns side by side from 1300 wide, and at that
# width it is as large as the square lets it be shown whole. The window is
# as tall as the square has room for under the words.
SQUARE_APP_WIDE = 1300
SQUARE_SEEN = (30.0, 196.0, 1020.0, 792.0)
LINKEDIN = Look(
    "linkedin", (1080, 1080), (SQUARE_APP_WIDE, round(SQUARE_SEEN[3] * SQUARE_APP_WIDE / SQUARE_SEEN[2]) - BAR), SQUARE_SEEN,
    """
#title{top:18px;height:166px;left:40px;right:40px;display:flex;align-items:center;justify-content:center;
  font:500 66px/1.06 'EB Garamond',Georgia,serif;letter-spacing:0;text-wrap:balance;color:rgba(255,255,255,.8)}
#title b,#card h1.says b{color:#fff;font-weight:700}
#mark{left:0;right:0;bottom:26px;text-align:center;font:500 40px/1 'EB Garamond',Georgia,serif;letter-spacing:-.01em;color:#9c9588}
#code .big{font-size:40px}
#code .files{padding:20px 20px 0}
#code .file{height:90px;gap:28px}
#code .file b{font-size:30px;width:330px}
#code .file i{font-size:21px;width:330px;white-space:nowrap}
#code .file u{height:10px;zoom:.9}
#code .file em{font-size:32px}
#code .sum{font-size:44px;padding-top:36px} #code .sum span{font-size:29px}
#card h1.says{font-size:132px;line-height:1.04;max-width:940px;text-wrap:balance;letter-spacing:0;color:rgba(255,255,255,.8)}
#card h1{font-size:190px}
#card p{margin:30px 0 0;font:500 44px/1.2 'EB Garamond',Georgia,serif;color:#f3eee2;max-width:900px}
#card ul{list-style:none;display:flex;gap:34px;margin:56px 0 0;padding:0;font:500 27px Inter,sans-serif;color:#e7c27a}
#card .try{position:absolute;left:0;right:0;bottom:132px;font:600 34px Inter,sans-serif;color:#fff}
#card .where{position:absolute;left:0;right:0;bottom:76px}
""",
)
REDDIT = Look(
    "reddit", (1920, 1080), film.APP, (294.0, 26.0, 1332.0, 903.6),
    """
#title{top:auto;bottom:50px;font:500 37px/1.2 Inter,sans-serif;letter-spacing:-.012em;color:#ddd6c8}
#mark{display:none}
#card .where{margin-top:44px}
""",
)
LOOKS = {look.name: look for look in (LINKEDIN, REDDIT)}

SAID = {
    "one_language": "This whole app is written in one language.",
    "called": "It's called Corvid.",
    "goal": "Type a goal.",
    "ai": "The AI is part of the language.",
    "parts": "Page, API, database and AI.",
    "same_action": "The button and the assistant use the same action.",
    "promise": "Build the whole app in one language.",
    "try": "Try it in one minute",
    "holds": "One file holds the page, the API, the database and the AI.",
    "rename": "Rename one field.",
    "points": "The compiler points at every place that breaks.",
    "places": "The page. The assistant's steps.",
}
PARTS = ["Interface", "Backend", "Database", "AI"]
# The declarations the square cut picks out, in the order its words name them.
SHOWN_PARTS = ["server project_board:", "action add_card(", "table Card:", "prompt plan("]
# The square cut's parts, in the order the film shows them. They are drawn in the order things happen: the goal before the sentence.
LINKEDIN_ORDER = ["the sentence", "the name", "the goal", "the program"]
# How near the camera goes to the composer while the goal is written, as a multiple of the window shown whole.
NEAR_THE_COMPOSER = 1.7


def picked_out(text: str, strong: str) -> str:
    """`text` as it goes on a card, with `strong` marked in it."""
    before, word, after = text.partition(strong)
    return f"{html.escape(before)}<b>{html.escape(word)}</b>{html.escape(after)}"


def wrapped(view: str, kind: str = "") -> str:
    """A view of the program whose long lines turn at the window's edge and go on under themselves, set in."""
    return f"<div class='wrapped {kind}'>{view}</div>"


class Cut(film.Film):
    """The film's stage laid out for one cut, the words said over it with the frames each is on screen, and the parts it is drawn in."""

    def __init__(self, page, frames: Path, fps: int, look: Look):
        super().__init__(page, frames, fps)
        self.look = look
        self.state.update(centreX=look.centre[0], centreY=look.centre[1], note="", strong={}, **look.whole)
        self.captions: list[dict] = []
        self.read_until = 0
        self.parts: list[tuple[str, int]] = []

    def camera(self, seconds: float, locator=None, scale: float = 1.0) -> None:
        """Show the window whole, or go in on `locator` to `scale` times that, never past the window's edge."""
        if locator is None:
            self.move(seconds, **self.look.whole)
            return
        (cx, cy), near = self.aimed(locator), self.look.scale * scale
        half_wide, half_high = self.look.seen[2] / 2 / near, self.look.seen[3] / 2 / near
        wide, high = self.look.window
        self.move(seconds, cx=min(max(cx, half_wide), wide - half_wide), cy=min(max(cy, half_high), high - half_high), s=near)

    def all_in_the_window(self, what: str) -> None:
        """Fail unless the window is shown whole, and the composer, each column and every card of the board is wholly inside it."""
        if any(abs(self.state[name] - value) > 1e-6 for name, value in self.look.whole.items()):
            raise RuntimeError(f"{what}: the window is not shown whole")
        out = self.inside.evaluate(
            """() => {
                const wide = document.documentElement.clientWidth, high = document.documentElement.clientHeight;
                const parts = [document.querySelector('[name=message]'), ...document.querySelectorAll('[role=region], section')];
                const outside = parts.filter(e => { const r = e.getBoundingClientRect(); return r.width > 0 && (r.left < 0 || r.top < 0 || r.right > wide || r.bottom > high); });
                return outside.map(e => (e.getAttribute('aria-label') || e.getAttribute('name') || e.textContent.trim().slice(0, 40)));
            }"""
        )
        if out:
            raise RuntimeError(f"{what}: these parts of the board are not wholly inside the window: {out}")

    def all_lines_in_the_window(self, what: str) -> None:
        """Fail if a line of what the window shows of the program runs past its right edge."""
        over = self.page.locator("#code").evaluate("e => e.scrollWidth - e.clientWidth")
        if over > 0:
            raise RuntimeError(f"{what}: a line runs {over} px past the window's edge")

    def pointer_away(self) -> None:
        """Take the browser's own pointer off the window, so nothing under it answers to it."""
        self.page.mouse.move(2, 2)
        self.settle()

    def write_in(self, field, text: str, per_second: float) -> None:
        """Write `text` in `field` at `per_second` letters a second, which may be more than one a frame."""
        field.fill("")
        frames = max(1, round(len(text) / per_second * self.fps))
        for frame in range(1, frames + 1):
            field.fill(text[: round(len(text) * frame / frames)])
            self.draw()

    # The words, and how long each line of them is up.

    def read(self) -> None:
        """Hold until the words on screen have been up long enough to read."""
        while self.count < self.read_until:
            self.draw()

    def close(self) -> None:
        """The words on screen go from this frame."""
        if self.captions and "until" not in self.captions[-1]:
            self.captions[-1]["until"] = self.count
        self.read_until = 0

    def said(self, text: str) -> None:
        """Note that `text` is on screen from this frame, and how long it must stay: 0.35 s a word, and 1.6 s at least."""
        self.close()
        self.captions.append({"text": text, "from": self.count})
        self.read_until = self.count + round(max(1.6, 0.35 * len(text.split())) * self.fps)

    def pick_out(self, text: str, strong: str) -> None:
        if strong:
            self.state["strong"] = {**self.state["strong"], text: strong}

    def caption(self, text: str, strong: str = "") -> None:
        """Once the words before it have been read, put `text` in their place, with `strong` picked out in it."""
        self.read()
        self.close()
        self.pick_out(text, strong)
        self.title(text)
        self.said(text)

    def standing(self, text: str, strong: str = "") -> None:
        """`text` is already up as this part begins."""
        self.pick_out(text, strong)
        self.state.update(title=text, titleOpacity=1.0)
        self.said(text)

    # The parts the cut is drawn in, which the film may show in another order.

    def part(self, name: str) -> None:
        """What is drawn from here on is the part called `name`, or is left out of the film."""
        self.read()
        self.close()
        self.parts.append((name, self.count))

    def closing(self, card, text: list[str], seconds: float) -> None:
        """Once the last words have been read, bring up the closing card, then what comes late on it and what comes later, and hold it."""
        self.read()
        self.close()
        self.state["card"] = card(0.0, 0.0)
        self.move(0.5, cardOpacity=1.0)
        self.captions.append({"text": " / ".join(text), "from": self.count})
        last, steps = self.count + round(seconds * self.fps), max(1, round(0.35 * self.fps))
        for coming in (0, 1):
            self.hold(0.5)
            for step in range(1, steps + 1):
                self.state["card"] = card(film.ease(step / steps), 0.0) if coming == 0 else card(1.0, film.ease(step / steps))
                self.draw()
        while self.count < last:
            self.draw()
        self.close()


def linkedin(cut: Cut, board, out: Path, project: Path) -> None:
    source_path = project / "src/main.cor"
    source = source_path.read_text(encoding="utf-8")
    # Both by the comparison's one rule, as the film counts: a line that is not blank and not only a comment.
    counted = comparison.counted(source_path, "#")
    usual = comparison.count()["usual"]
    app = cut.app
    composer = app.locator("[name=message]")
    send = app.get_by_role("button", name="Send")
    the_name = f"<h1 class='says'>{picked_out(SAID['called'], 'Corvid')}</h1>"
    shown_parts = [film.paragraphs(source, [start]) for start in SHOWN_PARTS]
    program = film.paragraphs(source, SHOWN_PARTS)
    program_shown = film.program_view(program, len(program), None)

    # A goal becomes cards. It comes after the card of words, which is taken away as it begins.
    cut.part("the goal")
    cut.state.update(card=the_name, cardOpacity=1.0, windowOpacity=1.0, windowDrop=0.0)
    cut.standing(SAID["goal"], "goal")
    cut.move(0.35, cardOpacity=0.0)
    cut.all_in_the_window("before the goal")
    cut.still(out / "linkedin-board.png")
    cut.hold(0.75)
    # The one time the camera goes in: on the composer, to read what is written in it, and back.
    cut.camera(0.5, composer, NEAR_THE_COMPOSER)
    cut.point_at(composer, 0.3, across=0.6)
    cut.write_in(composer, film.GOAL, per_second=48)
    cut.hold(0.7)
    cut.still(out / "linkedin-goal.png")
    cut.camera(0.5)
    cut.point_at(send, 0.3)
    seeded = set(board.cards())
    planned: list[str] = []

    def the_plan_landed() -> None:
        planned.extend(title for title in board.cards() if title not in seeded)
        cut.not_yet(planned)

    cut.press(send, then=the_plan_landed)
    cut.pointer_away()
    cards = board.cards()
    if not 3 <= len(planned) <= 5 or any(cards.get(title) != "Planned" for title in planned):
        raise RuntimeError(f"the goal did not become three to five planned cards, which is what fits the window: {planned}")
    if planned != beats.PLANNED:
        raise RuntimeError(f"the recorded plan is no longer these cards: {beats.PLANNED}; it made {planned}")
    cut.all_in_the_window("after the goal became cards")
    cut.move(0.2, cursorOpacity=0.0)
    cut.caption(SAID["ai"], "AI")
    cut.arrive(planned, each=0.22)
    cut.hold(0.3)
    cut.still(out / "linkedin-cards.png")
    cut.read()
    cut.close()
    # The window turns to the program, which the part after the next two goes on from.
    cut.state.update(code=program_shown, codeFit=program_shown, address="board/src/main.cor")
    cut.move(0.4, codeOpacity=1.0, titleOpacity=0.0)

    # One sentence moves four cards. The film opens on it, the sentence already written and the pointer on the button.
    cut.part(OUT_OF_SHOT)
    four, sentence = starter_answers.FOUR, starter_answers.MOVE_FOUR
    cut.state.update(codeOpacity=0.0, address="Project board")
    composer.fill(sentence)
    cut.settle()
    cut.point_at(send, 0.1)
    was = {title: cut.place(title) for title in four}
    now: dict[str, list[float]] = {}
    cut.part("the sentence")
    cut.standing(SAID["one_language"], "one language")
    cut.all_in_the_window("with the sentence written")
    cut.still(out / "linkedin-first-frame.png")
    cut.press(send, then=lambda: now.update({title: cut.lift(title, was[title]) for title in four}))
    cut.pointer_away()
    cut.travel({title: (was[title], now[title]) for title in four}, seconds=1.2)
    moved = board.cards()
    astray = {title: moved.get(title) for title, column in four.items() if moved.get(title) != column}
    if astray:
        raise RuntimeError(f"the sentence did not move these cards where it said: {astray}")
    cut.all_in_the_window("after the sentence moved the cards")
    cut.move(0.3, cursorOpacity=0.0)
    cut.hold(0.3)
    cut.still(out / "linkedin-sentence.png")
    cut.read()

    # A card of words.
    cut.part("the name")
    cut.state["card"] = the_name
    cut.move(0.3, cardOpacity=1.0)
    cut.said(SAID["called"])
    cut.hold(2.2)
    cut.still(out / "linkedin-the-name.png")

    # The program, from where the goal's part left the window.
    cut.part(OUT_OF_SHOT)
    cut.state.update(cardOpacity=0.0, codeOpacity=1.0, code=program_shown, codeFit=program_shown, address="board/src/main.cor", titleOpacity=0.0)
    cut.draw()
    cut.all_lines_in_the_window("the four parts of the program")
    cut.part("the program")
    cut.caption(SAID["parts"])
    first = 0
    for number, part in enumerate(shown_parts):
        last = first + len(part) - 1
        cut.state["code"] = film.program_view(program, len(program), (first, last))
        cut.hold(0.95)
        if number == 2:
            cut.still(out / "linkedin-program.png")
        first = last + 2
    cut.read()
    whole = source.rstrip("\n").splitlines()
    cut.state.update(code=wrapped(film.program_view(whole, len(whole), None)), codeFit="")
    cut.caption(f"One file. {counted} lines.", str(counted))
    cut.all_lines_in_the_window("the whole file")
    code = cut.page.locator("#code")
    far = code.evaluate("e => e.scrollHeight - e.clientHeight")
    steps = max(1, round(2.2 * cut.fps))
    for step in range(1, steps + 1):
        code.evaluate("(e, y) => { e.scrollTop = y; }", far * film.ease(step / steps))
        cut.draw()
        if step == steps // 2:
            cut.still(out / "linkedin-whole-file.png")

    # The same feature the usual way: its files and their lengths, as the film shows them.
    cut.read()
    cut.state.update(code=film.files_view(usual, 0, False), codeFit=film.files_view(usual, len(usual), True), address="the usual way: TypeScript")
    cut.draw()
    code.evaluate("e => { e.scrollTop = 0; }")
    cut.caption(f"The usual way: {len(usual)} files, {sum(usual.values())} lines.", str(sum(usual.values())))
    for shown in range(1, len(usual) + 1):
        cut.state["code"] = film.files_view(usual, shown, False)
        cut.hold(0.1)
    cut.state["code"] = film.files_view(usual, len(usual), True)
    cut.hold(1.5)
    cut.all_lines_in_the_window("the usual way's files")
    cut.still(out / "linkedin-usual-way.png")

    # The action that moves a card, and the line in it that lets an assistant use it.
    cut.read()
    action = film.paragraphs(source, ["action move_card("])
    if not action[1].strip().startswith("assistants:"):
        raise RuntimeError(f"the action that moves a card no longer says on its second line what an assistant may do with it: {action[1]}")

    def action_view(lit: tuple[int, int] | None) -> str:
        return wrapped(film.program_view(action, len(action), lit), "big")

    cut.state.update(code=action_view(None), codeFit=action_view(None), address="board/src/main.cor")
    cut.caption(SAID["same_action"], "same action")
    cut.all_lines_in_the_window("the action that moves a card")
    cut.state["code"] = action_view((0, 0))
    cut.hold(1.1)
    cut.state["code"] = action_view((1, 1))
    cut.hold(1.1)
    cut.still(out / "linkedin-same-action.png")

    # The name, and where to find it.
    labels = "".join(f"<li>{html.escape(part)}</li>" for part in PARTS)

    def card(late: float, later: float) -> str:
        return (
            f"<h1>Corvid</h1><p>{html.escape(SAID['promise'])}</p><ul style='opacity:{late:.3f}'>{labels}</ul>"
            f"<div class='try' style='opacity:{later:.3f}'>{html.escape(SAID['try'])}</div><div class='where' style='opacity:{later:.3f}'>{WHERE}</div>"
        )

    cut.closing(card, ["Corvid", SAID["promise"], "  ".join(PARTS), SAID["try"], WHERE], 3.5)
    cut.still(out / "linkedin-closing.png")


def places(said: str, source: str) -> tuple[list[list[str]], set[str]]:
    """Every place `corvid check` pointed at, as its own lines without the empty ones, and the kinds of declaration those places are in."""
    declared = [(number, line) for number, line in enumerate(source.splitlines(), 1) if line and not line[0].isspace() and not line.startswith("#")]
    found, kinds = [], set()
    for place in re.split(r"\n(?=\[E\d+\] error)", said):
        if "error" not in place.splitlines()[0]:
            continue
        at = re.search(r"\[src/main\.cor:(\d+):\d+\]", place)
        if at is None:
            raise RuntimeError(f"`corvid check` named a place this cut cannot read:\n{place}")
        declaration = [line for number, line in declared if number <= int(at.group(1))][-1]
        kinds.add("the page" if "-> View" in declaration else declaration.split(" ", 1)[0])
        kept = [line.rstrip() for line in place.splitlines() if "Help:" not in line and line.strip(" │─╯") and not line.endswith((" error found.", " errors found."))]
        found.append(kept)
    return found, kinds


def places_view(found: list[list[str]], shown: int) -> str:
    """The check's answer with the first `shown` places it pointed at."""
    out = ["<span class='ask'>$ corvid check</span>"]
    for place in found[:shown]:
        out += [f"<span class='{'bad' if 'error' in line else ''}'>{html.escape(line)}</span>" for line in place]
    return "\n".join(out)


def reddit(cut: Cut, board, out: Path, project: Path, cli: Path, spare: Path) -> None:
    said = beats.renamed_check(cli, spare)
    source = (project / "src/main.cor").read_text(encoding="utf-8")
    source_lines, check_lines = film.card_table(source), film.first_place(said)
    found, kinds = places(said, source)
    # The last words say what kinds of place the compiler pointed at. They are true of this answer, or the cut is not made.
    if kinds != {"the page", "agent"} or len(found) != said.count("error:"):
        raise RuntimeError(f"`corvid check` no longer points at the page and at the assistant's steps and nowhere else (it points at: {sorted(kinds)}), which the words under it say:\n{said}")

    # 1. The program's Card table, from the first frame.
    cut.part("the rename")
    cut.state.update(cardOpacity=0.0, windowOpacity=1.0, windowDrop=0.0, codeOpacity=1.0)
    cut.standing(SAID["holds"])
    cut.show_table(source_lines, check_lines)
    cut.hold(1.0)
    cut.still(out / "reddit-table.png")

    # 2. A field is renamed.
    cut.caption(SAID["rename"])
    cut.hold(0.5)
    cut.rename_field(source_lines, check_lines)

    # 3. The compiler answers: the first place whole, then every place.
    cut.caption(SAID["points"])
    cut.check_renamed(source_lines, check_lines)
    cut.all_lines_in_the_window("the first place the compiler points at")
    cut.hold(2.2)
    cut.still(out / "reddit-check.png")
    cut.read()
    cut.state.update(code=places_view(found, 0), codeFit=places_view(found, len(found)))
    cut.caption(SAID["places"])
    for shown in range(1, len(found) + 1):
        cut.state["code"] = places_view(found, shown)
        cut.hold(0.7)
    cut.all_lines_in_the_window("every place the compiler points at")
    cut.hold(4.9)
    cut.still(out / "reddit-places.png")

    # 4. The name, and where to find it.
    cut.closing(lambda late, later: f"<h1>Corvid</h1><div class='where'>{WHERE}</div>", ["Corvid", WHERE], 3.0)
    cut.still(out / "reddit-closing.png")


def assemble(cut: Cut, order: list[str], frames: Path, assembled: Path) -> tuple[list[dict], int]:
    """Put the frames of the cut's parts in `assembled` in the order the film shows them: where each part's frames went, and how many frames the film has."""
    ends = [start for _, start in cut.parts[1:]] + [cut.count]
    drawn = {name: (start, end) for (name, start), end in zip(cut.parts, ends) if name != OUT_OF_SHOT}
    if sorted(drawn) != sorted(order) or len(drawn) != sum(1 for name, _ in cut.parts if name != OUT_OF_SHOT):
        raise RuntimeError(f"the cut drew the parts {[name for name, _ in cut.parts]}, and the film is made of each of {order} once")
    placed, at = [], 0
    for name in order:
        start, end = drawn[name]
        for frame in range(start, end):
            (frames / f"{frame:05d}.jpg").rename(assembled / f"{at + frame - start:05d}.jpg")
        placed.append({"part": name, "drawn": [start, end - 1], "shown": [at, at + end - start - 1]})
        at += end - start
    return placed, at


def record(cli: Path, out: Path, look: Look, channel: str | None, fps: int, scale: float, encode: bool = True) -> dict:
    """Film one cut into `out`, and say what it is made of. With `encode` off the frames are drawn and every beat is held, and no film is written."""
    from playwright.sync_api import sync_playwright

    out.mkdir(parents=True, exist_ok=True)
    frames, assembled = out / "frames", out / "assembled"
    for used in (frames, assembled):
        shutil.rmtree(used, ignore_errors=True)
        used.mkdir()
    with TemporaryDirectory() as first, TemporaryDirectory() as second, sync_playwright() as playwright:
        served, url = film.serve_board(cli, Path(first))
        try:
            browser, board, page = film.open_stage(playwright, url, channel, scale, look.screen, look.stage)
            cut = Cut(page, frames, fps, look)
            cut.settle()
            page.evaluate("document.fonts.ready")
            project = Path(first) / "board"
            if look is LINKEDIN:
                linkedin(cut, board, out, project)
                order = LINKEDIN_ORDER
            else:
                reddit(cut, board, out, project, cli, Path(second))
                order = ["the rename"]
            browser.close()
        finally:
            served.terminate()
    placed, count = assemble(cut, order, frames, assembled)

    def in_film(frame: int) -> float:
        """When, in the film, the frame drawn as `frame` is shown."""
        part = next(part for part in placed if part["drawn"][0] <= frame <= part["drawn"][1] + 1)
        return round((part["shown"][0] + frame - part["drawn"][0]) / fps, 2)

    captions = sorted(({"text": caption["text"], "from": in_film(caption["from"]), "until": in_film(caption["until"])} for caption in cut.captions if caption["until"] > caption["from"]), key=lambda caption: caption["from"])
    made = {"cut": look.name, "frames": count, "fps": fps, "seconds": round(count / fps, 2), "captions": captions, "parts": placed}
    (out / "captions.json").write_text(json.dumps(made, indent=2), encoding="utf-8")
    if encode:
        film.encode_film(assembled, fps, out / f"corvid-{look.name}.mp4", look.screen)
    for used in (frames, assembled):
        shutil.rmtree(used, ignore_errors=True)
    return made


def main(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(description="Film the starter board for a feed: a square cut with large words, or a wide one for programmers.")
    parser.add_argument("--cli", type=Path, required=True, help="the corvid command to use")
    parser.add_argument("--out", type=Path, required=True, help="where to write the film, its stills and captions.json")
    parser.add_argument("--cut", choices=sorted(LOOKS), required=True, help="which cut to film")
    parser.add_argument("--channel", help="an installed browser to use (`msedge`, `chrome`) in place of the one Playwright downloads")
    parser.add_argument("--fps", type=int, default=30, help="frames a second; a check uses a small number")
    parser.add_argument("--scale", type=float, default=2.0, help="how many pixels are drawn for each one in the film, before it is sized down; 2 is sharpest")
    parser.add_argument("--frames-only", action="store_true", help="draw every frame and hold every beat, and write no film; needs no `ffmpeg`. A check uses it")
    options = parser.parse_args(arguments)
    look = LOOKS[options.cut]
    made = record(options.cli.resolve(), options.out.resolve(), look, options.channel, options.fps, options.scale, encode=not options.frames_only)
    for caption in made["captions"]:
        print(f"{caption['from']:6.2f} to {caption['until']:6.2f}  {caption['text']}")
    for part in made["parts"]:
        print(f"frames {part['shown'][0]} to {part['shown'][1]} of the film are `{part['part']}`, drawn as frames {part['drawn'][0]} to {part['drawn'][1]}")
    stills = sorted(options.out.glob(f"{look.name}-*.png"))
    if options.frames_only:
        if made["frames"] < 10 or len(stills) < 3:
            print("the frames or the stills were not drawn", file=sys.stderr)
            return 1
        print(f"drew {made['frames']} frames ({made['seconds']} s at {options.fps} a second) and {len(stills)} stills; every beat did what it says (no film written)")
        return 0
    filmed = options.out / f"corvid-{look.name}.mp4"
    if not filmed.is_file() or filmed.stat().st_size < 50_000 or len(stills) < 3:
        print("the film or its stills were not written", file=sys.stderr)
        return 1
    print(f"filmed {filmed} ({filmed.stat().st_size} bytes, {made['seconds']} s) and {len(stills)} stills; every beat did what it says")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
