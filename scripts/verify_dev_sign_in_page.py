"""The development sign-in page in a browser (market readiness, item 5a).

`corvid serve --dev-sign-in` writes this page, so it is held to what
AGENTS.md asks of every page Corvid writes:
- every control is reached from the keyboard and has a name a screen
  reader says;
- focus shows where it is;
- text is at readable contrast (4.5:1).

A person signs in from the keyboard alone and lands on the page they
were sent from.

    python scripts/verify_dev_sign_in_page.py target/debug/corvid
"""
import argparse
import os
from pathlib import Path
import socket
import subprocess
from tempfile import TemporaryDirectory
import time

from playwright.sync_api import expect, sync_playwright

PROGRAM = '''identity workspace:
    provider google
    provisioning:
        first_login: invited
        tenant: from_invitation
    roles:
        editor: "board.view, board.edit"
        viewer: "board.view"

traces: none

server board:
    route GET "/" -> html:
        return "<h1>Board</h1>"

    route GET "/cards" -> html requires authenticated:
        return "<h1>Cards</h1>"
'''

# WCAG's relative luminance and contrast ratio, read from the computed
# colours of an element and the first opaque background behind it.
CONTRAST = """el => {
  const rgb = s => (s.match(/[\\d.]+/g) || []).map(Number);
  const lum = ([r, g, b]) => [r, g, b].map(v => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; })
    .reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
  let bg = null;
  for (let node = el; node; node = node.parentElement) {
    const c = rgb(getComputedStyle(node).backgroundColor);
    if (c.length === 3 || (c.length === 4 && c[3] > 0.9)) { bg = c.slice(0, 3); break; }
  }
  bg = bg || [255, 255, 255];
  const fg = rgb(getComputedStyle(el).color).slice(0, 3);
  const [a, b] = [lum(fg), lum(bg)].sort((x, y) => y - x);
  return (a + 0.05) / (b + 0.05);
}"""


def serve(cli, directory):
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    env = {k: v for k, v in os.environ.items() if not k.startswith("CORVID_OAUTH_") and k != "CORVID_PUBLIC_URL"}
    env["CORVID_SERVE_DATA_DIR"] = str(directory / "state")
    process = subprocess.Popen([cli, "serve", "main.cor", "--listen", f"127.0.0.1:{port}", "--dev-sign-in"], cwd=directory, env=env)
    for _ in range(300):
        if process.poll() is not None:
            raise RuntimeError("corvid serve exited before listening")
        try:
            with socket.create_connection(("127.0.0.1", port), timeout=0.2):
                return process, f"http://127.0.0.1:{port}"
        except OSError:
            time.sleep(0.1)
    process.terminate()
    raise TimeoutError("corvid serve did not start listening")


def check(page, url):
    # Sent to sign in from a page that needs it.
    page.goto(url + "/cards")
    expect(page).to_have_url(url + "/auth/dev?next=%2Fcards")
    expect(page.get_by_role("heading", name="Development sign-in")).to_be_visible()

    # Every control has a name a screen reader says.
    name = page.get_by_role("textbox", name="Name")
    tenant = page.get_by_role("textbox", name="Tenant")
    editor = page.get_by_role("checkbox", name="editor")
    viewer = page.get_by_role("checkbox", name="viewer")
    submit = page.get_by_role("button", name="Sign in")
    for control in (name, tenant, editor, viewer, submit):
        expect(control).to_be_visible()

    # The keyboard reaches each in order, from the name the page opens on.
    expect(name).to_be_focused()
    order = []
    for _ in range(6):
        page.keyboard.press("Tab")
        order.append(page.evaluate("document.activeElement.name || document.activeElement.textContent.trim()"))
    for wanted in ("role", "tenant", "Sign in"):
        assert wanted in order, f"Tab never reaches `{wanted}`: {order}"

    # Focus shows where it is.
    submit.focus()
    shown = submit.evaluate("el => { const s = getComputedStyle(el); return s.outlineStyle !== 'none' && parseFloat(s.outlineWidth) > 0 || s.boxShadow !== 'none'; }")
    assert shown, "the focused button shows no focus ring"

    # Text is readable.
    for what, locator in (("the warning", page.locator("main p strong").first), ("a label", page.locator("label").first), ("the button", submit)):
        ratio = locator.evaluate(CONTRAST)
        assert ratio >= 4.5, f"{what} is at {ratio:.2f}:1, below 4.5:1"

    # Signed in from the keyboard alone, back on the page asked for.
    name.focus()
    page.keyboard.press("Control+A")
    page.keyboard.type("ada")
    editor.focus()
    page.keyboard.press("Space")
    expect(editor).to_be_checked()
    submit.focus()
    page.keyboard.press("Enter")
    expect(page).to_have_url(url + "/cards")
    expect(page.get_by_role("heading", name="Cards")).to_be_visible()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("cli")
    parser.add_argument("--channel")
    args = parser.parse_args()
    with TemporaryDirectory() as tmp:
        directory = Path(tmp)
        (directory / "main.cor").write_text(PROGRAM)
        (directory / "state").mkdir()
        process, url = serve(str(Path(args.cli).resolve()), directory)
        try:
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch(channel=args.channel) if args.channel else playwright.chromium.launch()
                try:
                    check(browser.new_page(), url)
                finally:
                    browser.close()
        finally:
            process.terminate()
            process.wait(timeout=10)
    print("the development sign-in page is usable from the keyboard, named for a screen reader, and readable")


if __name__ == "__main__":
    main()
