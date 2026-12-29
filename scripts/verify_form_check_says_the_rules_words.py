"""A form's own check says the rule's words, in a real browser, on both servers.

A form drawn by `form_for` keeps the browser's own checks (`min`, `max`,
`minlength`, `required`, `pattern`), and the forms script gives each check
the sentence the server's refusal says for the same text. On `corvid serve`
and on the server `corvid build --target=server` builds, this checks in a
browser that:

- a value the browser refuses is not sent, and the control's
  `validationMessage`, what the browser shows and a screen reader is told,
  is the sentence the server answers when the same text is posted;
- the message goes when the value is corrected, and the form is sent;
- a refused form drawn again says the same sentences.

Readiness item 245. The sentences each control carries, and that each is
the server's, are held on both servers by
`crates/corvid-cli/tests/a_forms_own_check_says_the_rules_words.rs`, whose
program this check serves.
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
        / "crates/corvid-cli/tests/a_forms_own_check_says_the_rules_words.rs").read_text(encoding="utf-8")
# The test's program, so the browser and the test check one program.
PROGRAM = TEST.split('const SHOP: &str = r#"', 1)[1].split('"#;', 1)[0]

GOOD = {"seats": "5", "name": "Ada", "code": "AB", "day": "2027-03-13", "note": "",
        "age": "", "price": "1.50", "pinned": "true", "shade": "Light"}

# Each field, a text the browser refuses there, and how it is put there:
# typed, or for a list, the empty choice left as it is.
TYPED = [
    ("seats", "100"),
    ("seats", ""),
    ("name", "A"),
    ("code", ""),
    # Longer than the rule allows: the browser holds a length too.
    ("code", "ABCDEFGHI"),
    ("note", "x" * 81),
    ("day", ""),
    ("age", "151"),
    ("price", "1.555"),
    ("price", "a lot"),
]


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


def server_says(url, field, text):
    """The sentence the server's refusal says for `field` holding `text`."""
    body = urlencode(dict(GOOD, **{field: text}, corvid_csrf="")).encode()
    request = Request(url + "/orders", data=body, headers={"Content-Type": "application/x-www-form-urlencoded"})
    try:
        with urlopen(request, timeout=10) as response:
            raise AssertionError(f"the server accepts {field}={text!r}: {response.status}")
    except HTTPError as error:
        answer = json.loads(error.read().decode())
    entry = next(entry for entry in answer["refused"] if entry["path"] == field)
    return entry["message"]


def fill_good(page):
    for name, text in GOOD.items():
        control = page.locator(f'form[action="/orders"] [name="{name}"]')
        if control.evaluate("node => node.tagName") == "SELECT":
            control.select_option(text)
        else:
            control.fill(text)


def message(page, name):
    return page.locator(f'form[action="/orders"] [name="{name}"]').evaluate("node => node.validationMessage")


def check(browser, url, server):
    page = browser.new_page()
    page.goto(url + "/form")
    # The forms script has loaded and worded the blank controls.
    page.wait_for_function("""() => document.querySelector('form[action="/orders"] [name="seats"]')
        .validationMessage === 'Write a whole number.'""")
    for field, text in TYPED:
        fill_good(page)
        control = page.locator(f'form[action="/orders"] [name="{field}"]')
        if text:
            # A person types it, key by key, as a number field takes it.
            control.fill("")
            control.press_sequentially(text)
        else:
            control.fill("")
        expected = server_says(url, field, text)
        # The browser refuses it before sending, and says the server's sentence.
        page.locator('form[action="/orders"] button[type="submit"]').click()
        assert page.url == url + "/form", f"{server}: {field}={text!r} was sent"
        said = message(page, field)
        assert said == expected, f"{server}: {field}={text!r}: the browser says {said!r}, the server {expected!r}"
        assert control.evaluate("node => !node.checkValidity()"), f"{server}: {field}={text!r} is held valid"
    # A blank choice that must be made says the server's sentence too.
    page.goto(url + "/form")
    fill_good(page)
    page.locator('form[action="/orders"] [name="shade"]').evaluate("node => { node.value = ''; node.dispatchEvent(new Event('change', {bubbles: true})); }")
    assert message(page, "shade") == server_says(url, "shade", ""), f"{server}: a blank choice: {message(page, 'shade')!r}"

    # Corrected, the message goes and the form is sent.
    fill_good(page)
    for name in GOOD:
        assert message(page, name) == "", f"{server}: {name} still says {message(page, name)!r}"
    with page.expect_navigation() as sent:
        page.locator('form[action="/orders"] button[type="submit"]').click()
    assert sent.value.status == 200, f"{server}: the corrected form is accepted, got {sent.value.status}"
    expect(page.get_by_text("Ada")).to_be_visible()

    # A form the browser lets through (a day the program's own rule refuses)
    # comes back refused, and says the same sentences from there.
    page.goto(url + "/form")
    fill_good(page)
    page.locator('form[action="/orders"] [name="day"]').fill("2027-03-14")
    with page.expect_navigation() as sent:
        page.locator('form[action="/orders"] button[type="submit"]').click()
    assert sent.value.status == 400, f"{server}: the other day is refused, got {sent.value.status}"
    expect(page.locator('[name="day"]')).to_have_value("2027-03-14")
    seats = page.locator('[name="seats"]')
    seats.fill("")
    seats.press_sequentially("100")
    expected = server_says(url, "seats", "100")
    # The script words the check once it has loaded, whenever that is.
    page.wait_for_function("expected => document.querySelector('[name=\"seats\"]').validationMessage === expected", arg=expected)
    page.close()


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
    print("a form's own check: each refusal before sending says the server's sentence, on both servers")


if __name__ == "__main__":
    main()
