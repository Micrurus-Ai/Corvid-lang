"""The React starter, used in a real browser as its README says to run it.

    python scripts/verify_the_starter_in_a_browser.py --cli target/debug/corvid [--channel chrome]

It writes the starter (`corvid generate frontend`) for an app with an input
of each kind, installs both TypeScript packages from this repository as npm
would, and starts `corvid serve` and `npm run dev`'s server at two
addresses. Then it holds what AGENTS.md ("Accessible by default") asks of a
page Corvid writes:

- a form is filled in and sent with the keyboard alone, and the app answers:
  the page reaches the server, which a browser refuses across addresses;
- every control and button has a name a screen reader can say, its own;
- a result and a streamed item arrive in a live region that was on the page
  before them, and a refusal is an alert;
- a box holds its input's rule and says the server's sentence for it: a
  number out of its range, a text too short, an amount left empty or that is
  none, and a whole number the page cannot hold exactly; nothing is sent;
- the page's server passes `/stock` on to the app and keeps `/stockroom`;
- text that is not JSON is said beside its box, which is marked, described
  by the sentence and given focus, and nothing is sent;
- focus is drawn at 3:1 and text at 4.5:1, in light and in dark;
- the page is never wider than a phone's window, a long answer included.

It needs Node, npm and Playwright for Python. No screen reader runs here:
the browser's accessibility tree stands in for one.
"""
import argparse
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from urllib.error import HTTPError
from urllib.request import urlopen

from playwright.sync_api import expect, sync_playwright

from verify_client_package import CLIENT, ROOT, built, packed, run, tools
from verify_page_look import FOCUS, TEXT

REACT = ROOT / "sdk/typescript/react"
APP = ROOT / "sdk/typescript/client/test/inputs.cor"


def free_port() -> int:
    with socket.socket() as held:
        held.bind(("127.0.0.1", 0))
        return held.getsockname()[1]


def answers(address: str, process: subprocess.Popen, log: Path) -> None:
    for _ in range(120):
        if process.poll() is not None:
            break
        try:
            return urlopen(address, timeout=2).close()
        except HTTPError:
            return
        except OSError:
            time.sleep(0.25)
    sys.exit(f"Nothing answers at {address}:\n{log.read_text(encoding='utf-8', errors='replace')}")


def the_form(page, action):
    return page.locator("section", has=page.get_by_role("heading", name=action, exact=True))


def a_form_is_sent_by_keyboard(page):
    form = the_form(page, "order")
    status = form.get_by_role("status")
    assert status.count() == 1 and status.inner_text() == "", "the result's live region must be on the page, empty, before a result"
    sent = []
    page.on("request", lambda request: sent.append(request.post_data_json) if request.url.endswith("/actions/order") else None)
    # Each control in the order Tab reaches it, by the name it is said with.
    form.get_by_role("combobox", name="size", exact=True).focus()
    steps = [
        ("combobox", "size", "L"), ("checkbox", "gift", " "), ("spinbutton", "count", "3"), ("spinbutton", "weight", "1.5"),
        ("textbox", "note", "hello"), ("combobox", "sent-again", ""), ("combobox", "earlier", "S"),
        ("textbox", "tags", '[{"label": "a"}]'), ("textbox", "codes", '{"x": 1}'),
    ]
    for role, name, typed in steps:
        expect(form.get_by_role(role, name=name, exact=True)).to_be_focused()
        page.keyboard.type(typed)
        page.keyboard.press("Tab")
    expect(form.get_by_role("button", name="Run order", exact=True)).to_be_focused()
    page.keyboard.press("Enter")
    expect(status).to_have_text("3")
    assert sent == [{
        "size": {"variant": "Large"}, "gift": True, "count": 3, "weight": 1.5, "note": "hello", "sent-again": None,
        "earlier": {"variant": "Small"}, "tags": [{"label": "a"}], "codes": {"x": 1},
    }], f"the form sent {sent}"


def a_box_that_is_not_json_is_said(page):
    form = the_form(page, "order")
    tags = form.get_by_role("textbox", name="tags", exact=True)
    tags.fill("red, green")
    sent = []
    page.on("request", lambda request: sent.append(request.url) if "/actions/" in request.url else None)
    form.get_by_role("button").press("Enter")
    expect(form.get_by_role("alert")).to_contain_text("This is not JSON")
    expect(tags).to_be_focused()
    expect(tags).to_have_attribute("aria-invalid", "true")
    expect(tags).to_have_accessible_name("tags")
    expect(tags).to_have_accessible_description("This is not JSON. Write a list as [1, 2] and text as \"text\".")
    assert not sent, f"it was sent all the same: {sent}"


def a_refusal_is_an_alert(page):
    form = the_form(page, "find")
    form.get_by_role("combobox", name="size", exact=True).select_option("Small")
    form.get_by_role("textbox", name="price", exact=True).fill("9" * 300)
    form.get_by_role("button", name="Run find", exact=True).press("Enter")
    expect(form.get_by_role("alert")).to_contain_text("400")


def a_box_holds_its_rule(page):
    form = the_form(page, "book")
    sent = []
    page.on("request", lambda request: sent.append(request.post_data_json) if request.url.endswith("/actions/book") else None)
    boxes = {name: form.get_by_label(name, exact=True) for name in ("seats", "who", "fee", "serial")}
    good = {"seats": "3", "who": "Ada", "fee": "12.50", "serial": "9007199254740991"}
    for name, typed in good.items():
        boxes[name].fill(typed)
    send = form.get_by_role("button", name="Run book", exact=True)
    for name, typed, sentence in (
        ("seats", "10", "Write a number between 1 and 9."),
        ("seats", "1.5", "Write a whole number."),
        ("who", "A", "Write text of 2 to 5 characters."),
        ("fee", "a lot", "Write an amount such as 12.50."),
        # Left empty, in the browser's own words.
        ("fee", "", None),
        ("serial", "9007199254740993", "Write a number between -9007199254740991 and 9007199254740991."),
    ):
        box = boxes[name]
        box.fill(typed)
        send.press("Enter")
        said = box.evaluate("box => box.validationMessage")
        assert said and sentence in (None, said), f"`{typed}` in `{name}` is told {said!r}"
        expect(box).to_be_focused()
        box.fill(good[name])
        assert box.evaluate("box => box.validationMessage") == "", f"`{name}` corrected is still refused"
    assert not sent, f"a refused form was sent: {sent}"
    send.press("Enter")
    expect(form.get_by_role("status")).to_have_text("9007199254740991")
    assert sent == [{"seats": 3, "who": "Ada", "fee": "12.50", "serial": 9007199254740991}], f"the form sent {sent}"


def only_corvids_paths_are_passed_on(page):
    asked = "path => fetch(path, { headers: { Accept: 'text/html' } }).then(answer => answer.text())"
    for path in ("/stock", "/stock?from=here"):
        assert page.evaluate(asked, path).strip() == "7", f"{path} is not passed on to the app"
    for path in ("/stockroom", "/authors"):
        assert '<div id="root">' in page.evaluate(asked, path), f"{path}, a page of the developer's own, is passed on to the app"


def a_stream_is_said_as_it_arrives(page):
    form = the_form(page, "watch")
    items = form.get_by_role("list")
    expect(items).to_have_attribute("aria-live", "polite")
    form.get_by_role("textbox", name="tags", exact=True).fill('["a"]')
    form.get_by_role("button", name="Run watch", exact=True).press("Enter")
    expect(items.get_by_role("listitem")).to_have_text("ok")


def it_reads_and_shows_focus(page):
    texts = page.evaluate(TEXT)
    assert len(texts) > 20, "the page drew too little text to judge it by"
    faint = [f"`{text[:40]}` ({tag}) at {ratio:.2f}:1" for ratio, tag, text in texts if ratio < 4.5]
    assert not faint, f"text below 4.5:1: {faint}"
    controls = page.locator("input, select, textarea, button")
    # A key press first, so focus is drawn as it is for a keyboard.
    page.keyboard.press("Tab")
    for control in controls.all():
        control.focus()
        ratio = control.evaluate(FOCUS)
        assert ratio >= 3, f"{control.evaluate('el => el.outerHTML')[:80]} shows focus at {ratio:.2f}:1 (0 is no outline)"


def it_fits_its_window(page):
    wide, shown = page.evaluate("[document.documentElement.scrollWidth, document.documentElement.clientWidth]")
    assert wide <= shown, f"the page is {wide} px wide in a window of {shown} px"


CHECKS = [a_form_is_sent_by_keyboard, a_box_that_is_not_json_is_said, a_box_holds_its_rule, only_corvids_paths_are_passed_on, a_refusal_is_an_alert, a_stream_is_said_as_it_arrives, it_reads_and_shows_focus, it_fits_its_window]


def check(address: str, channel: str) -> list[str]:
    found = []
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(channel=channel)
        for width, scheme in ((375, "light"), (1280, "dark")):
            page = browser.new_page(viewport={"width": width, "height": 800}, color_scheme=scheme)
            page.set_default_timeout(10_000)
            page.goto(address)
            for one in CHECKS:
                said = f"{one.__name__.replace('_', ' ')}, at {width} px in {scheme}"
                try:
                    one(page)
                    print(f"ok: {said}")
                except Exception as wrong:  # every check runs, and each that fails is listed
                    found.append(f"{said}: {wrong}")
        browser.close()
    return found


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", type=Path, required=True, help="the corvid to write the starter with")
    parser.add_argument("--channel", default="chrome", help="the browser: chrome, msedge, or chromium for Playwright's own")
    given = parser.parse_args()
    cli = str(given.cli.resolve())
    npm, node = tools()
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        work = Path(folder).resolve()
        starter = work / "starter"
        shutil.copyfile(APP, work / "main.cor")
        run([cli, "generate", "frontend", "main.cor", "--out", str(starter)], work)
        files = [str(packed(npm, package, built(npm, package, work), work)) for package in (CLIENT, REACT)]
        run([npm, "install", "--no-audit", "--no-fund", *files], starter)
        app, page = free_port(), free_port()
        started = []
        try:
            for name, command, where, port in (
                ("serve", [cli, "serve", "main.cor", "--listen", f"127.0.0.1:{app}"], work, app),
                # What `npm run dev` runs, started by itself so that it can be stopped.
                ("dev", [node, "node_modules/vite/bin/vite.js", "--host", "127.0.0.1", "--port", str(page), "--strictPort"], starter, page),
            ):
                log = work / f"{name}.log"
                with log.open("w") as out:
                    env = {**os.environ, "VITE_CORVID_BACKEND": f"http://127.0.0.1:{app}"}
                    started.append(subprocess.Popen(command, cwd=where, env=env, stdout=out, stderr=subprocess.STDOUT))
                answers(f"http://127.0.0.1:{port}/", started[-1], log)
            found = check(f"http://127.0.0.1:{page}/", given.channel)
        finally:
            for process in started:
                process.kill()
                process.wait()
    if found:
        sys.exit("The starter does not hold:\n  " + "\n  ".join(found))
    print("The starter works in a browser, with the keyboard alone, and can be read")


if __name__ == "__main__":
    main()
