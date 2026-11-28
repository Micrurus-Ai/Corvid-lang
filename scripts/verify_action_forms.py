"""Submit generated Corvid action forms through a real browser session."""
import argparse
from contextlib import ExitStack
from http.cookies import SimpleCookie
import os
from pathlib import Path
import secrets
from tempfile import TemporaryDirectory
from urllib.parse import parse_qs

from playwright.sync_api import sync_playwright

from serve_test_session import seed_session, set_role
from verify_reading_list import serve


SOURCE = """import "std:ui" as ui
import "std:ui" use View

identity users:
    provider google
    provisioning:
        first_login: invited
        tenant: fixed("library")
    roles:
        reader: "pages.read"

action read_page(current: Int) -> Int requires permission("pages.read"):
    return current + 1

traces: none

server library:
    route GET "/" -> html:
        return ui.page("Reading", [View(button_for(read_page, 7, "Read one page"))])
"""


def verify(cli, channel):
    with ExitStack() as stack:
        root = Path(stack.enter_context(TemporaryDirectory()))
        (root / "src").mkdir()
        (root / "src/main.cor").write_text(SOURCE, encoding="utf-8")
        secret = secrets.token_hex(32)
        env = dict(os.environ, CORVID_SERVE_DATA_DIR=str(root / "sessions"),
                   CORVID_CSRF_SECRET=secret, CORVID_OAUTH_GOOGLE_CLIENT_ID="test",
                   CORVID_OAUTH_GOOGLE_CLIENT_SECRET="test")
        url = stack.enter_context(serve(cli, root, env))
        auth = root / "sessions/auth.sqlite"
        headers = seed_session(auth, "test-reader", "library", secret)
        set_role(auth, "test-reader", "reader", True)
        browser = stack.enter_context(sync_playwright()).chromium.launch(channel=channel)
        stack.callback(browser.close)
        context = browser.new_context()
        context.add_cookies([{"url": url, "name": k, "value": v.value,
                             "httpOnly": k == "corvid_session"}
                             for k, v in SimpleCookie(headers["Cookie"]).items()])
        page = context.new_page()
        page.goto(url)
        button = page.get_by_role("button", name="Read one page")
        with page.expect_response(lambda r: r.url == url + "/actions/read_page") as answer:
            button.click()
        assert answer.value.status == 303, answer.value.status
        assert parse_qs(answer.value.request.post_data)["corvid_csrf"] == [headers["X-CSRF-Token"]]
        page.wait_for_url(url + "/")
        assert page.url == url + "/"
        # A submitter can override the form target. It must not receive the action token.
        page.route("https://other.invalid/**", lambda r: r.fulfill(status=200, body=""))
        button.evaluate("button => button.formAction = 'https://other.invalid/receive'")
        with page.expect_request("https://other.invalid/receive") as foreign:
            button.click()
        assert not parse_qs(foreign.value.post_data).get("corvid_csrf")
        # No companion cookie means no authorization to submit the action.
        context.clear_cookies(name="corvid_csrf")
        page.goto(url)
        with page.expect_response(lambda r: r.url == url + "/actions/read_page") as denied:
            button.click()
        assert denied.value.status == 403


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", required=True, type=Path)
    parser.add_argument("--channel", default="msedge")
    args = parser.parse_args()
    verify(args.cli.resolve(), args.channel)
