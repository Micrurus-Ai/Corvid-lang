"""A live page's optional fields, in a real browser, on both servers.

One record with an optional text, number, choice and truth is edited in
place on a page that keeps it in browser memory, and posted by a form to a
route. On `corvid serve` and on the server `corvid build --target=server`
builds, this checks in a browser:

- each optional field's control keeps its label, is not `required`, and
  starts empty when the field holds nothing: a text box, a number field
  with the rule's `min` and `max`, and a list whose first option is empty;
- a person who empties a control leaves the field holding nothing, and the
  preview shows nothing for it;
- a value the rule refuses, typed by a person, is refused with the rule's
  sentence in the page's alert, and the record keeps its last value;
- a number that is not finished, `40e`, is refused too, and does not empty the
  field;
- an assistant's whole record is accepted or refused exactly as the posted
  form accepts or refuses the same values, with the same sentence: `null`
  is an empty control, which the form reads as `None`.

Readiness item 257. The page's HTML on both servers is held by
`crates/corvid-cli/tests/a_live_page_holds_an_optional_field.rs`.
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


PROGRAM = (Path(__file__).resolve().parents[1]
           / "crates/corvid-cli/tests/a_live_page_holds_an_optional_field.rs").read_text(encoding="utf-8")
# The test's program, so the browser and the test check one program.
PROGRAM = PROGRAM.split('const PROFILES: &str = r#"', 1)[1].split('"#;', 1)[0]

TOOL_SHIM = """Object.defineProperty(document, 'modelContext', {value: {
    registerTool(tool) { (window.tools ??= new Map()).set(tool.name, tool); }
}})"""

GOOD = {"name": "Ada", "note": "call back", "age": 150, "shade": "Dark", "pinned": False}
EMPTY = {"name": "Ada", "note": None, "age": None, "shade": None, "pinned": None}

# Each record an assistant sends, and the field a posted form refuses in
# it, or None when the form accepts it.
CASES = [
    (EMPTY, None),
    (GOOD, None),
    (dict(GOOD, note="x", age=0, shade="Light", pinned=True), None),
    # An empty text is not here: a form cannot send one to an optional
    # field, whose empty control is `None`.
    (dict(EMPTY, note="x" * 81), "note"),
    (dict(EMPTY, age=151), "age"),
    (dict(EMPTY, age=-1), "age"),
    (dict(EMPTY, shade="Grey"), "shade"),
    (dict(EMPTY, name=""), "name"),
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


def form_text(record):
    """The text a browser posts for `record`: an empty control for `None`."""
    def text(value):
        if value is None:
            return ""
        if isinstance(value, bool):
            return "true" if value else "false"
        return str(value)
    return urlencode({name: text(value) for name, value in record.items()})


def post_form(url, record):
    request = Request(url + "/profiles", data=form_text(record).encode(),
                      headers={"Content-Type": "application/x-www-form-urlencoded"})
    try:
        with urlopen(request, timeout=10) as response:
            return response.status, response.read().decode()
    except HTTPError as error:
        return error.code, json.loads(error.read().decode())


def check(browser, url, server):
    page = browser.new_page()
    page.add_init_script(TOOL_SHIM)
    page.goto(url + "/")
    page.wait_for_function("() => window.tools?.has('update_profile')")
    editor = page.locator("[data-local-selection]")
    alert = editor.locator(":scope > [role=alert]")
    preview = editor.locator(":scope > [data-local-preview]")

    # Each optional control keeps its label, is not required, and starts
    # empty when the field holds nothing.
    note = page.get_by_role("textbox", name="Note")
    age = page.get_by_role("spinbutton", name="Age")
    shade = page.get_by_role("combobox", name="Shade")
    pinned = page.get_by_role("combobox", name="Pinned")
    for control in (note, age, shade, pinned):
        expect(control).to_be_enabled()
        assert control.evaluate("node => !node.required"), f"{server}: an optional control is required"
    expect(note).to_have_value("")
    expect(age).to_have_value("36")
    expect(age).to_have_attribute("min", "0")
    expect(age).to_have_attribute("max", "150")
    expect(shade).to_have_value("")
    expect(pinned).to_have_value("")
    expect(preview).to_have_text("Ada: ")

    # A person types a note, then empties it: the field holds nothing again.
    note.fill("call back")
    expect(preview).to_have_text("Ada: call back")
    note.fill("")
    expect(preview).to_have_text("Ada: ")
    expect(alert).to_have_text("")

    # A person's value the rule refuses is told the rule's sentence, and the
    # record keeps its last value.
    age.fill("151")
    expect(alert).to_have_text("Age: Write an age from 0 to 150")
    age.fill("")
    expect(alert).to_have_text("")

    # A number that is not finished is no empty field: it is refused, and
    # the last number is kept while it is typed.
    age.fill("40")
    expect(alert).to_have_text("")
    age.press("End")
    age.press_sequentially("e")
    expect(alert).to_have_text("Age: Write an age from 0 to 150")
    assert age.evaluate("node => node.validity.badInput"), f"{server}: what was typed is gone"
    note.fill("call back")
    expect(age).to_have_value("40")
    expect(alert).to_have_text("")

    # An assistant's record, and the same values posted by a form: one
    # decision and one sentence.
    for record, refused_field in CASES:
        answer = page.evaluate("""async v => {
            try { await tools.get('update_profile').execute(v); return {ok: true}; }
            catch (error) { return {ok: false, message: error.message}; } }""", record)
        status, body = post_form(url, record)
        if refused_field is None:
            assert answer == {"ok": True}, f"{server}: the live page refuses {record}: {answer}"
            assert status == 200, f"{server}: the form refuses {record}: {status} {body}"
        else:
            assert status == 400, f"{server}: the form accepts {record}: {status} {body}"
            entry = body["refused"][0]
            assert entry["path"] == refused_field, f"{server}: {record}: {body}"
            expected = f"{entry['label']}: {entry['message']}"
            assert answer == {"ok": False, "message": expected}, \
                f"{server}: {record}: the live page says {answer}, the form {expected!r}"
    # The last accepted record is still held: the refused ones changed nothing.
    page.evaluate("v => tools.get('update_profile').execute(v)", GOOD)
    expect(note).to_have_value("call back")
    expect(age).to_have_value("150")
    expect(shade).to_have_value("Dark")
    expect(pinned).to_have_value("false")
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
    print("a live page's optional fields: controls, empty as nothing, refusals and the posted form agree on both servers")


if __name__ == "__main__":
    main()
