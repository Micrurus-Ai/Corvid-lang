"""A generated form carries its fields' rules to the browser, in a real browser, on both servers.

On `corvid serve` and on the server `corvid build --target=server` builds,
this checks in a browser that:

- the amount a field shows as an example is one its own rule accepts: a
  `Decimal` held to `at_most_places(1)` says "such as 12.5", and typing
  that amount is accepted (readiness item 867);
- a text rule's length is held before anything is sent, counted in
  characters as the server counts them: one more letter than the rule
  allows is refused in the rule's sentence and nothing typed or pasted is
  cut short; twenty emoji fit a field of twenty characters, where a
  `maxlength` of twenty would have cut them to ten; a box of several lines
  is held to its length too, a line end counting as the two characters a
  browser sends for it (readiness item 873), and as the one character the
  page script sends, in a form that script sends itself: one in a region,
  and one on a page with a live connection;
- a refused field is marked: on the form the server draws again, and when
  the page shows the refusal without loading again, the field has
  `aria-invalid`, is described by the sentence shown under it, which the
  browser's accessibility tree gives as its description, and has focus;
  the marks go when the field is changed, and when the form is sent again
  and accepted (readiness item 893).

The page that shows a refusal without loading again is a page with a live
connection, which sends its forms over that connection. Here the
connection is stood in for by one that posts the form to the server, so
the answer the script marks the fields from is the server's own; the
socket itself is not what is checked.

No screen reader runs here: what stands in for one is the browser's
accessibility tree and where focus is.

The page's HTML, and that both servers send the same, is held by
`crates/corvid-cli/tests/a_generated_form_carries_its_rules_to_the_browser.rs`,
whose program this check serves.

    python scripts/verify_a_generated_form_carries_its_rules.py --cli target/debug/corvid
"""
import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import socket
import subprocess
from tempfile import TemporaryDirectory
import time
from urllib.error import HTTPError
from urllib.parse import urlencode
from urllib.request import Request, urlopen

from playwright.sync_api import expect, sync_playwright


TEST = (Path(__file__).resolve().parents[1]
        / "crates/corvid-cli/tests/a_generated_form_carries_its_rules_to_the_browser.rs").read_text(encoding="utf-8")
# The test's program, so the browser and the test check one program.
PROGRAM = TEST.split('const SHOP: &str = r#"', 1)[1].split('"#;', 1)[0]

GOOD = {"tip": "1.5", "fee": "150", "units": "3", "plain": "9.99", "spare": "", "name": "Ada",
        "code": "AB", "title": "Tea", "story": "", "nick": ""}

EMOJI = "\U0001F600"
ROUTE_FORM = 'form[action="/orders"]'
ACTION_FORM = 'form[data-corvid-action="order"]'

# A page's live connection, stood in for: it sends a form's fields to the
# action as the form itself would, and hands back the server's answer.
# `connectionOpen` opens and closes it.
LIVE_STAND_IN = """
window.connectionOpen = true;
window[Symbol.for("corvid.live.v1.page")] = {
    takesActions() { return window.connectionOpen; },
    callIfOpen(action, input) {
        if (!window.connectionOpen) return undefined;
        return fetch("/actions/" + encodeURIComponent(action), {
            method: "POST",
            headers: {"Content-Type": "application/x-www-form-urlencoded"},
            body: input.form,
        });
    },
};
"""


def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


@contextmanager
def started(command, cwd, env, port):
    process = subprocess.Popen(command, cwd=cwd, env=env)
    try:
        for _ in range(300):
            if process.poll() is not None:
                raise RuntimeError(f"{command[0]} exited before it listened")
            try:
                with socket.create_connection(("127.0.0.1", port), timeout=0.2):
                    break
            except OSError:
                time.sleep(0.1)
        else:
            raise TimeoutError(f"{command[0]} did not start listening")
        yield f"http://127.0.0.1:{port}"
    finally:
        process.terminate()
        process.wait(timeout=10)


def server_answers(url, field, text):
    """The status the server answers `field` holding `text` with, and its sentence when it refuses."""
    body = urlencode(dict(GOOD, **{field: text}, corvid_csrf="")).encode()
    request = Request(url + "/orders", data=body, headers={"Content-Type": "application/x-www-form-urlencoded"})
    try:
        with urlopen(request, timeout=10) as response:
            return response.status, None
    except HTTPError as error:
        answer = json.loads(error.read().decode())
        entry = next(entry for entry in answer["refused"] if entry["path"] == field)
        return error.code, entry["message"]


def fill_good(page, form):
    for name, text in GOOD.items():
        page.locator(f'{form} [name="{name}"]').fill(text)


def message(control):
    return control.evaluate("node => node.validationMessage")


def marks(control):
    return control.evaluate("node => [node.getAttribute('aria-invalid'), node.getAttribute('aria-describedby')]")


def is_marked_with(page, control, sentence, where):
    """`control` is marked refused and described by `sentence`, shown on the page."""
    invalid, described_by = marks(control)
    assert invalid == "true", f"{where}: aria-invalid is {invalid!r}"
    assert described_by, f"{where}: the field is described by nothing"
    described = [page.locator(f"[id='{one}']") for one in described_by.split()]
    shown = [one.inner_text().strip() for one in described if one.count() == 1 and one.is_visible()]
    assert sentence in shown, f"{where}: described by {shown!r}, not {sentence!r}"
    # What a screen reader is given as the field's description.
    expect(control).to_have_accessible_description(sentence)


def is_not_marked(control, where):
    invalid, described_by = marks(control)
    assert invalid is None and described_by is None, f"{where}: still marked: {invalid!r}, {described_by!r}"


def check_an_amounts_example(page, url, server):
    """867: the amount a field shows is one its rule accepts."""
    page.goto(url + "/form")
    page.wait_for_function(f"""() => document.querySelector('{ROUTE_FORM} [name="tip"]').validationMessage !== ''""")
    for field, such_as in [("tip", "12.5"), ("fee", "100"), ("units", "12"), ("plain", "12.50")]:
        fill_good(page, ROUTE_FORM)
        control = page.locator(f'{ROUTE_FORM} [name="{field}"]')
        control.fill("")
        control.press_sequentially("12,50")
        status, sentence = server_answers(url, field, "12,50")
        assert (status, sentence) == (400, f"Write an amount such as {such_as}."), f"{server}: {field}: the server says {sentence!r}"
        assert message(control) == sentence, f"{server}: {field}: the browser says {message(control)!r}, the server {sentence!r}"
        # The amount shown is taken by the browser and by the server.
        control.fill(such_as)
        assert message(control) == "", f"{server}: {field}: {such_as} is refused by the browser: {message(control)!r}"
        assert server_answers(url, field, such_as)[0] == 200, f"{server}: {field}: {such_as} is refused by the server"


def check_a_texts_length(page, url, server):
    """873: a text rule's length is held before sending, in the server's characters."""
    page.goto(url + "/form")
    page.wait_for_function(f"""() => document.querySelector('{ROUTE_FORM} [name="tip"]').validationMessage !== ''""")
    assert page.locator("[maxlength]").count() == 0, f"{server}: a control carries maxlength"
    submit = page.locator(f'{ROUTE_FORM} button[type="submit"]')
    # Each field, a text, and whether its rule accepts it.
    cases = [
        ("name", "x" * 20, True),
        ("name", "x" * 21, False),
        ("name", EMOJI * 20, True),
        ("name", EMOJI * 21, False),
        # One emoji is one character: under the least of two, though it
        # is the two UTF-16 units `minlength` counts.
        ("name", EMOJI, False),
        ("code", "", True),
        ("code", "x" * 9, False),
        ("title", "x" * 31, False),
        ("title", EMOJI * 30, True),
        ("nick", EMOJI * 5, True),
        ("nick", "x" * 6, False),
        ("story", "x" * 200, True),
        ("story", "x" * 201, False),
        ("story", EMOJI * 200, True),
        ("story", EMOJI * 201, False),
        # A line end is sent as two characters, and counted as two.
        ("story", "x" * 198 + "\n", True),
        ("story", "x" * 199 + "\n", False),
    ]
    for field, text, accepted in cases:
        fill_good(page, ROUTE_FORM)
        control = page.locator(f'{ROUTE_FORM} [name="{field}"]')
        # Put there whole, as a paste is.
        control.fill(text)
        sent_text = text.replace("\n", "\r\n")
        status, sentence = server_answers(url, field, sent_text)
        what = f"{server}: {field} holding {len(text)} of {text[:1]!r}"
        assert (status == 200) == accepted, f"{what}: the server answers {status}"
        # Nothing typed or pasted is cut short.
        assert control.input_value() == text, f"{what}: the browser holds {len(control.input_value())} characters"
        if accepted:
            assert message(control) == "", f"{what}: the browser refuses what the server accepts: {message(control)!r}"
            assert control.evaluate("node => node.checkValidity()"), f"{what}: held invalid"
        else:
            submit.click()
            assert page.url == url + "/form", f"{what}: was sent"
            assert message(control) == sentence, f"{what}: the browser says {message(control)!r}, the server {sentence!r}"
    # Typed key by key, the twenty-first letter is kept and the rule said.
    fill_good(page, ROUTE_FORM)
    name = page.locator(f'{ROUTE_FORM} [name="name"]')
    name.fill("")
    name.press_sequentially("x" * 21)
    assert name.input_value() == "x" * 21 and message(name) == "Write text of 2 to 20 characters.", f"{server}: typed: {message(name)!r}"


def check_a_refused_form_drawn_again(page, url, server):
    """893, with a reload: the server's refused form marks its fields, and a corrected one is accepted."""
    page.goto(url + "/form")
    fill_good(page, ROUTE_FORM)
    # A fee out of its range: the browser lets it through, the server refuses.
    page.locator(f'{ROUTE_FORM} [name="fee"]').fill("5")
    with page.expect_navigation() as sent:
        page.locator(f'{ROUTE_FORM} button[type="submit"]').click()
    assert sent.value.status == 400, f"{server}: the fee is refused, got {sent.value.status}"
    fee = page.locator('[name="fee"]')
    is_marked_with(page, fee, "Write a number between 100 and 200.", f"{server}: the form drawn again")
    assert fee.evaluate("node => node === document.activeElement"), f"{server}: focus is not on the refused field"
    is_not_marked(page.locator('[name="name"]'), f"{server}: a field that was not refused")
    # Corrected: the mark goes as the field is changed, and the form is accepted.
    fee.fill("150")
    is_not_marked(fee, f"{server}: the fee, corrected")
    with page.expect_navigation() as sent:
        page.locator('button[type="submit"]').click()
    assert sent.value.status == 200, f"{server}: the corrected form is accepted, got {sent.value.status}"


def holds_a_line_end_as_the_script_sends_it(page, send, what):
    """A form the page script sends: 199 letters and a line end are 200 characters, checked and sent."""
    story = page.locator(f'{ACTION_FORM} [name="story"]')
    submit = page.locator(f'{ACTION_FORM} button[type="submit"]')
    story.fill("x" * 199 + "\n")
    assert message(story) == "", f"{what}: the browser refuses what the server accepts: {message(story)!r}"
    assert send() == 200, f"{what}: the server refuses 200 characters"
    story.fill("x" * 200 + "\n")
    assert message(story) != "", f"{what}: 201 characters are let through"
    address = page.url
    submit.click()
    assert page.url == address, f"{what}: 201 characters were sent"
    story.fill("")


def check_a_refusal_shown_without_a_reload(browser, url, server):
    """893, without a reload: the page script marks the fields the server's answer refuses."""
    page = browser.new_page()
    page.add_init_script(LIVE_STAND_IN)
    page.goto(url + "/form")
    page.wait_for_function(f"""() => document.querySelector('{ACTION_FORM} [name="tip"]').validationMessage !== ''""")
    status = page.locator(f"{ACTION_FORM} [data-live-action-status]")
    submit = page.locator(f'{ACTION_FORM} button[type="submit"]')
    fee, name, tip = (page.locator(f'{ACTION_FORM} [name="{field}"]') for field in ("fee", "name", "tip"))
    fee_sentence, name_sentence = "Write a number between 100 and 200.", "Write text of 2 to 20 characters."

    def send():
        with page.expect_response(lambda response: response.url == url + "/actions/order") as answered:
            submit.click()
        return answered.value.status

    # One refused field.
    fill_good(page, ACTION_FORM)
    fee.fill("5")
    assert send() == 400, f"{server}: the fee is refused"
    assert page.url == url + "/form", f"{server}: the page loaded again"
    # The sentence is still said in the form's status line.
    expect(status).to_have_text("Fee: " + fee_sentence)
    assert status.get_attribute("role") == "status", f"{server}: the status line is not a live region"
    is_marked_with(page, fee, fee_sentence, f"{server}: shown without a reload")
    expect(fee).to_be_focused()
    for other in (name, tip):
        is_not_marked(other, f"{server}: a field that was not refused")

    # Two refused fields: the browser's own check is set aside so both are sent.
    page.locator(ACTION_FORM).evaluate("form => { form.noValidate = true; }")
    name.fill("A")
    fee.fill("7")
    assert send() == 400, f"{server}: both are refused"
    is_marked_with(page, fee, fee_sentence, f"{server}: the fee of two")
    is_marked_with(page, name, name_sentence, f"{server}: the name of two")
    # Focus is on the first refused field, in the order of the form.
    expect(fee).to_be_focused()
    assert page.locator(f"{ACTION_FORM} p.corvid-refused").count() == 2, f"{server}: one sentence for each refused field"

    # Changing a field takes its mark and its sentence away; the other keeps its own.
    fee.fill("150")
    is_not_marked(fee, f"{server}: the fee, changed")
    is_marked_with(page, name, name_sentence, f"{server}: the name, not yet changed")
    assert page.locator(f"{ACTION_FORM} p.corvid-refused").count() == 1, f"{server}: the fee's sentence is still shown"

    # Sent again with the name still wrong: marked once, not twice.
    assert send() == 400, f"{server}: the name is still refused"
    is_marked_with(page, name, name_sentence, f"{server}: the name, refused again")
    assert page.locator(f"{ACTION_FORM} p.corvid-refused").count() == 1, f"{server}: the name's sentence is shown twice"
    expect(name).to_be_focused()
    is_not_marked(fee, f"{server}: the fee, accepted this time")

    # Corrected without an event the page hears (a browser filling the
    # field in), sent and accepted: the marks are removed.
    name.evaluate("node => { node.value = 'Ada'; }")
    assert send() == 200, f"{server}: the corrected form is accepted"
    expect(status).to_have_text("Action completed.")
    is_not_marked(name, f"{server}: the name, accepted")
    assert page.locator(f"{ACTION_FORM} p.corvid-refused").count() == 0, f"{server}: a sentence is left on an accepted form"
    page.locator(ACTION_FORM).evaluate("form => { form.noValidate = false; }")
    # The name was corrected with no event, so the page still holds "A" against it: fill it in as a person does.
    fill_good(page, ACTION_FORM)
    holds_a_line_end_as_the_script_sends_it(page, send, f"{server}: on a live page")

    # The connection opens and closes while a form is filled in. Who sends
    # it is asked as it is sent: closed, the browser does, with two
    # characters for a line end.
    def connection(is_open):
        page.evaluate("open => { window.connectionOpen = open; }", is_open)

    story = page.locator(f'{ACTION_FORM} [name="story"]')
    connection(False)
    story.fill("x" * 199 + "\n")
    assert message(story) != "", f"{server}: 201 characters, as the browser sends them, are let through"
    connection(True)
    assert send() == 200, f"{server}: a form refused while the connection was closed is not sent once it is open"
    page.wait_for_function("status => document.querySelector(status).textContent === 'Action completed.'", arg=f"{ACTION_FORM} [data-live-action-status]")
    story.fill("x" * 198 + "\n\n")
    assert message(story) == "", f"{server}: 200 characters are refused with the connection open"
    connection(False)
    submit.click()
    assert message(story) != "" and page.url == url + "/form", f"{server}: 202 characters were sent once the connection closed"
    # A least length: a letter and a line end are three characters then.
    story.evaluate("box => box.setAttribute('data-corvid-pattern', '[\\\\s\\\\S]{3,5}')")
    connection(True)
    story.fill("x\n")
    assert message(story) != "", f"{server}: two characters are let through where three are the least"
    connection(False)
    # The browser's own send of an accepted action is answered with the way back to the page.
    assert send() == 303, f"{server}: three characters, as the browser sends them, are not accepted"
    page.close()


def check_a_refusal_shown_in_a_region(page, url, server):
    """893, in a region that shows its form's result: the refusal is said and the field marked."""
    page.goto(url + "/region")
    page.wait_for_function(f"""() => document.querySelector('{ACTION_FORM} [name="tip"]').validationMessage !== ''""")
    status = page.locator("[data-corvid-form-status]")
    submit = page.locator(f'{ACTION_FORM} button[type="submit"]')
    fee = page.locator(f'{ACTION_FORM} [name="fee"]')
    sentence = "Write a number between 100 and 200."
    fill_good(page, ACTION_FORM)
    fee.fill("5")
    with page.expect_response(lambda response: response.url == url + "/actions/order") as answered:
        submit.click()
    assert answered.value.status == 400, f"{server}: the fee is refused in a region, got {answered.value.status}"
    # The status line says which field and what to write, not only that the request failed.
    expect(status).to_have_text("Fee: " + sentence)
    assert page.url == url + "/region", f"{server}: the page loaded again"
    is_marked_with(page, fee, sentence, f"{server}: in a region")
    expect(fee).to_be_focused()
    fee.fill("150")
    is_not_marked(fee, f"{server}: the fee in a region, changed")
    with page.expect_response(lambda response: response.url == url + "/actions/order") as answered:
        submit.click()
    assert answered.value.status == 200, f"{server}: the corrected form is accepted in a region, got {answered.value.status}"
    expect(page.locator("[data-corvid-form-result]")).to_contain_text("ordered for Ada")

    def send():
        with page.expect_response(lambda response: response.url == url + "/actions/order") as answered:
            submit.click()
        return answered.value.status

    holds_a_line_end_as_the_script_sends_it(page, send, f"{server}: in a region")
    expect(status).to_have_text("")
    assert page.locator("p.corvid-refused").count() == 0, f"{server}: a sentence is left in the region"


def check(browser, url, server):
    page = browser.new_page()
    check_an_amounts_example(page, url, server)
    check_a_texts_length(page, url, server)
    check_a_refused_form_drawn_again(page, url, server)
    check_a_refusal_shown_in_a_region(page, url, server)
    page.close()
    check_a_refusal_shown_without_a_reload(browser, url, server)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cli", type=Path, required=True, help="the corvid binary to serve and build with")
    parser.add_argument("--channel", default="chromium", help="the browser channel to drive")
    args = parser.parse_args()
    cli = str(args.cli.resolve())
    with TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "main.cor").write_text(PROGRAM, encoding="utf-8")
        env = dict(os.environ)
        env.pop("CORVID_RUNTIME_STATICLIB_OVERRIDE", None)
        subprocess.run([cli, "build", "main.cor", "--target=server"], cwd=root, env=env, check=True)
        binary = root / "target/server" / ("main_server.exe" if os.name == "nt" else "main_server")
        with sync_playwright() as playwright:
            browser = playwright.chromium.launch(channel=args.channel)
            try:
                served_port = free_port()
                with started([cli, "serve", "main.cor", "--listen", f"127.0.0.1:{served_port}"], root, env, served_port) as url:
                    check(browser, url, "corvid serve")
                built_port = free_port()
                with started([str(binary)], root, dict(env, CORVID_PORT=str(built_port)), built_port) as url:
                    check(browser, url, "the built server")
            finally:
                browser.close()
    print("a generated form carries its rules: the example, the length and the mark on a refused field, on both servers")


if __name__ == "__main__":
    main()
